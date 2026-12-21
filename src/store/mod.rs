use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::FlowError;

const SCHEMA_SQL: &str = include_str!("schema.sql");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunRecord {
    pub id: String,
    pub project: String,
    pub repo_path: String,
    pub goal: Option<String>,
    pub mode: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RunParams {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub max_tokens: Option<i64>,
    pub thinking_token_budget: Option<i64>,
    pub stream: Option<bool>,
    pub max_turns: Option<i64>,
    pub time_budget_seconds: Option<i64>,
    pub token_budget: Option<i64>,
    pub token_budget_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventRecord {
    pub id: i64,
    pub run_id: String,
    pub seq: i64,
    pub kind: String,
    pub payload_json: String,
    pub ts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactRecord {
    pub id: i64,
    pub run_id: String,
    pub kind: String,
    pub url_or_path: String,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhaseRecord {
    pub id: i64,
    pub run_id: String,
    pub name: String,
    pub runner: String,
    pub status: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub exit_code: Option<i32>,
    pub prompt_tokens: i64,
    pub cached_tokens: i64,
    pub completion_tokens: i64,
    pub reasoning_tokens: i64,
    pub repair_iterations: i64,
}

#[derive(Clone)]
pub struct RunStore {
    conn: Arc<Mutex<Connection>>,
}

impl RunStore {
    pub fn open(db_path: &Path) -> Result<Self, FlowError> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)
            .map_err(|e| FlowError::Config(format!("failed to open sqlite db: {e}")))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| FlowError::Config(format!("failed to set WAL mode: {e}")))?;
        conn.execute_batch(SCHEMA_SQL)
            .map_err(|e| FlowError::Config(format!("failed to migrate schema: {e}")))?;
        for col in [
            "prompt_tokens",
            "cached_tokens",
            "completion_tokens",
            "reasoning_tokens",
            "repair_iterations",
        ] {
            let _ = conn.execute(
                &format!("ALTER TABLE phases ADD COLUMN {col} INTEGER NOT NULL DEFAULT 0"),
                [],
            );
        }
        for col in [
            "temperature REAL",
            "top_p REAL",
            "max_tokens INTEGER",
            "thinking_token_budget INTEGER",
            "stream INTEGER",
            "max_turns INTEGER",
            "time_budget_seconds INTEGER",
            "token_budget INTEGER",
            "token_budget_seconds INTEGER",
        ] {
            let _ = conn.execute(&format!("ALTER TABLE runs ADD COLUMN {col}"), []);
        }
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, FlowError> {
        self.conn
            .lock()
            .map_err(|_| FlowError::Runner("sqlite store mutex poisoned".into()))
    }

    pub fn create_run(
        &self,
        project: &str,
        repo_path: &str,
        goal: Option<&str>,
        mode: &str,
        status: &str,
    ) -> Result<RunRecord, FlowError> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO runs (id, project, repo_path, goal, mode, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, project, repo_path, goal, mode, status, now, now],
        )
        .map_err(|e| FlowError::Runner(format!("sqlite insert run: {e}")))?;
        Ok(RunRecord {
            id,
            project: project.to_string(),
            repo_path: repo_path.to_string(),
            goal: goal.map(ToString::to_string),
            mode: mode.to_string(),
            status: status.to_string(),
            created_at: now.clone(),
            updated_at: now,
        })
    }

    pub fn update_run_status(&self, run_id: &str, status: &str) -> Result<(), FlowError> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE runs SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status, now, run_id],
        )
        .map_err(|e| FlowError::Runner(format!("sqlite update run: {e}")))?;
        Ok(())
    }

    pub fn get_run(&self, run_id: &str) -> Result<Option<RunRecord>, FlowError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, project, repo_path, goal, mode, status, created_at, updated_at
                 FROM runs WHERE id = ?1",
            )
            .map_err(|e| FlowError::Runner(format!("sqlite prepare get_run: {e}")))?;
        let mut rows = stmt
            .query(params![run_id])
            .map_err(|e| FlowError::Runner(format!("sqlite query get_run: {e}")))?;
        if let Some(row) = rows
            .next()
            .map_err(|e| FlowError::Runner(format!("sqlite row get_run: {e}")))?
        {
            Ok(Some(RunRecord {
                id: row.get(0).map_err(map_sql)?,
                project: row.get(1).map_err(map_sql)?,
                repo_path: row.get(2).map_err(map_sql)?,
                goal: row.get(3).map_err(map_sql)?,
                mode: row.get(4).map_err(map_sql)?,
                status: row.get(5).map_err(map_sql)?,
                created_at: row.get(6).map_err(map_sql)?,
                updated_at: row.get(7).map_err(map_sql)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn list_runs(&self, limit: usize) -> Result<Vec<RunRecord>, FlowError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, project, repo_path, goal, mode, status, created_at, updated_at
                 FROM runs ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(RunRecord {
                    id: row.get(0)?,
                    project: row.get(1)?,
                    repo_path: row.get(2)?,
                    goal: row.get(3)?,
                    mode: row.get(4)?,
                    status: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            })
            .map_err(map_sql)?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sql)?);
        }
        Ok(out)
    }

    pub fn record_phase_start(
        &self,
        run_id: &str,
        name: &str,
        runner: &str,
    ) -> Result<i64, FlowError> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO phases (run_id, name, runner, status, started_at)
             VALUES (?1, ?2, ?3, 'running', ?4)",
            params![run_id, name, runner, now],
        )
        .map_err(map_sql)?;
        Ok(conn.last_insert_rowid())
    }

    pub fn record_phase_end(
        &self,
        phase_id: i64,
        status: &str,
        exit_code: i32,
    ) -> Result<(), FlowError> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE phases SET status = ?1, finished_at = ?2, exit_code = ?3 WHERE id = ?4",
            params![status, now, exit_code, phase_id],
        )
        .map_err(map_sql)?;
        Ok(())
    }

    pub fn append_event(
        &self,
        run_id: &str,
        seq: i64,
        kind: &str,
        payload_json: &str,
    ) -> Result<(), FlowError> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO events (run_id, seq, kind, payload_json, ts)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![run_id, seq, kind, payload_json, now],
        )
        .map_err(map_sql)?;
        Ok(())
    }

    pub fn list_events_since(
        &self,
        run_id: &str,
        after_seq: i64,
    ) -> Result<Vec<EventRecord>, FlowError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, run_id, seq, kind, payload_json, ts
                 FROM events WHERE run_id = ?1 AND seq > ?2 ORDER BY seq ASC",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![run_id, after_seq], |row| {
                Ok(EventRecord {
                    id: row.get(0)?,
                    run_id: row.get(1)?,
                    seq: row.get(2)?,
                    kind: row.get(3)?,
                    payload_json: row.get(4)?,
                    ts: row.get(5)?,
                })
            })
            .map_err(map_sql)?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sql)?);
        }
        Ok(out)
    }

    pub fn add_artifact(
        &self,
        run_id: &str,
        kind: &str,
        url_or_path: &str,
        sha256: Option<&str>,
    ) -> Result<(), FlowError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO artifacts (run_id, kind, url_or_path, sha256) VALUES (?1, ?2, ?3, ?4)",
            params![run_id, kind, url_or_path, sha256],
        )
        .map_err(map_sql)?;
        Ok(())
    }

    pub fn list_artifacts(&self, run_id: &str) -> Result<Vec<ArtifactRecord>, FlowError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, run_id, kind, url_or_path, sha256 FROM artifacts WHERE run_id = ?1",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![run_id], |row| {
                Ok(ArtifactRecord {
                    id: row.get(0)?,
                    run_id: row.get(1)?,
                    kind: row.get(2)?,
                    url_or_path: row.get(3)?,
                    sha256: row.get(4)?,
                })
            })
            .map_err(map_sql)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sql)?);
        }
        Ok(out)
    }

    pub fn list_phases(&self, run_id: &str) -> Result<Vec<PhaseRecord>, FlowError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, run_id, name, runner, status, started_at, finished_at, exit_code,
                        prompt_tokens, cached_tokens, completion_tokens, reasoning_tokens,
                        repair_iterations
                 FROM phases WHERE run_id = ?1 ORDER BY id ASC",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![run_id], |row| {
                Ok(PhaseRecord {
                    id: row.get(0)?,
                    run_id: row.get(1)?,
                    name: row.get(2)?,
                    runner: row.get(3)?,
                    status: row.get(4)?,
                    started_at: row.get(5)?,
                    finished_at: row.get(6)?,
                    exit_code: row.get(7)?,
                    prompt_tokens: row.get(8)?,
                    cached_tokens: row.get(9)?,
                    completion_tokens: row.get(10)?,
                    reasoning_tokens: row.get(11)?,
                    repair_iterations: row.get(12)?,
                })
            })
            .map_err(map_sql)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sql)?);
        }
        Ok(out)
    }

    pub fn phase_summary(&self, run_id: &str) -> Result<String, FlowError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT name, COUNT(*), SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END)
                 FROM phases WHERE run_id = ?1 GROUP BY name ORDER BY MIN(id)",
            )
            .map_err(map_sql)?;
        let rows = stmt
            .query_map(params![run_id], |row| {
                let name: String = row.get(0)?;
                let total: i64 = row.get(1)?;
                let ok: i64 = row.get(2)?;
                Ok(if total == ok {
                    format!("{name}:{total}")
                } else {
                    format!("{name}:{ok}/{total}")
                })
            })
            .map_err(map_sql)?;
        let mut parts = Vec::new();
        for r in rows {
            parts.push(r.map_err(map_sql)?);
        }
        if let Ok((p, c, o, r)) = conn.query_row(
            "SELECT COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(cached_tokens),0),
                    COALESCE(SUM(completion_tokens),0), COALESCE(SUM(reasoning_tokens),0)
             FROM phases WHERE run_id = ?1",
            params![run_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)? as u64,
                    row.get::<_, i64>(1)? as u64,
                    row.get::<_, i64>(2)? as u64,
                    row.get::<_, i64>(3)? as u64,
                ))
            },
        ) {
            if p + o > 0 {
                parts.push(crate::ui::format_usage_line(p, c, o, r).trim().to_string());
            }
        }
        Ok(parts.join(" "))
    }

    pub fn record_phase_usage(
        &self,
        phase_id: i64,
        prompt_tokens: u64,
        cached_tokens: u64,
        completion_tokens: u64,
        reasoning_tokens: u64,
    ) -> Result<(), FlowError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE phases
             SET prompt_tokens = prompt_tokens + ?1,
                 cached_tokens = cached_tokens + ?2,
                 completion_tokens = completion_tokens + ?3,
                 reasoning_tokens = reasoning_tokens + ?4
             WHERE id = ?5",
            params![
                prompt_tokens as i64,
                cached_tokens as i64,
                completion_tokens as i64,
                reasoning_tokens as i64,
                phase_id
            ],
        )
        .map_err(map_sql)?;
        Ok(())
    }

    pub fn set_run_params(&self, run_id: &str, params: &RunParams) -> Result<(), FlowError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE runs
             SET temperature = ?2,
                 top_p = ?3,
                 max_tokens = ?4,
                 thinking_token_budget = ?5,
                 stream = ?6,
                 max_turns = ?7,
                 time_budget_seconds = ?8,
                 token_budget = ?9,
                 token_budget_seconds = ?10
             WHERE id = ?1",
            params![
                run_id,
                params.temperature,
                params.top_p,
                params.max_tokens,
                params.thinking_token_budget,
                params.stream.map(i64::from),
                params.max_turns,
                params.time_budget_seconds,
                params.token_budget,
                params.token_budget_seconds,
            ],
        )
        .map_err(map_sql)?;
        Ok(())
    }

    pub fn get_run_params(&self, run_id: &str) -> Result<Option<RunParams>, FlowError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT temperature, top_p, max_tokens, thinking_token_budget, stream,
                        max_turns, time_budget_seconds, token_budget, token_budget_seconds
                 FROM runs WHERE id = ?1",
            )
            .map_err(map_sql)?;
        let mut rows = stmt.query(params![run_id]).map_err(map_sql)?;
        if let Some(row) = rows.next().map_err(map_sql)? {
            Ok(Some(RunParams {
                temperature: row.get(0).map_err(map_sql)?,
                top_p: row.get(1).map_err(map_sql)?,
                max_tokens: row.get(2).map_err(map_sql)?,
                thinking_token_budget: row.get(3).map_err(map_sql)?,
                stream: row
                    .get::<_, Option<i64>>(4)
                    .map_err(map_sql)?
                    .map(|v| v != 0),
                max_turns: row.get(5).map_err(map_sql)?,
                time_budget_seconds: row.get(6).map_err(map_sql)?,
                token_budget: row.get(7).map_err(map_sql)?,
                token_budget_seconds: row.get(8).map_err(map_sql)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn increment_repair_iterations(&self, phase_id: i64) -> Result<(), FlowError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE phases SET repair_iterations = repair_iterations + 1 WHERE id = ?1",
            params![phase_id],
        )
        .map_err(map_sql)?;
        Ok(())
    }

    /// Increment `repair_iterations` for the currently running phase of `run_id`
    /// (used when a verify→fix retry is triggered during the step loop).
    pub fn increment_running_phase_repair(&self, run_id: &str) -> Result<(), FlowError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE phases SET repair_iterations = repair_iterations + 1
             WHERE run_id = ?1 AND status = 'running'",
            params![run_id],
        )
        .map_err(map_sql)?;
        Ok(())
    }

    pub fn mark_running_interrupted(&self) -> Result<usize, FlowError> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock_conn()?;
        let changed = conn
            .execute(
                "UPDATE runs SET status = 'interrupted', updated_at = ?1
                 WHERE status IN ('running', 'waiting_approval')",
                params![now],
            )
            .map_err(map_sql)?;
        Ok(changed)
    }
}

fn map_sql(e: rusqlite::Error) -> FlowError {
    FlowError::Runner(format!("sqlite error: {e}"))
}
