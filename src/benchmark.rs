use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::ResolvedConfig;
use crate::error::FlowError;
use crate::store::{PhaseRecord, RunParams, RunRecord};

pub const MANIFEST_SCHEMA_VERSION: &str = "flow.benchmark.manifest/v2";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BenchmarkManifest {
    pub schema_version: String,
    pub harness: String,
    pub harness_version: String,
    pub run_id: Option<String>,
    pub project: String,
    pub mode: String,
    pub status: String,
    pub config_label: Option<String>,
    pub attempt_index: Option<u32>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub execution: ExecutionConfig,
    pub generation: GenerationParams,
    pub tools: ToolsSpec,
    pub budgets: BudgetLimits,
    pub phases: Vec<PhaseTelemetry>,
    pub totals: TokenTotals,
    pub evaluation: Option<EvaluationOutcome>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutionConfig {
    pub profile: Option<String>,
    pub runner: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub max_turns: Option<u32>,
    pub max_steps: Option<u32>,
    pub auto_branch: bool,
    pub auto_commit_step: bool,
    pub harriet_enabled: bool,
    pub ph_enabled: bool,
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GenerationParams {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub max_tokens: Option<u32>,
    pub reasoning_effort: Option<String>,
    pub thinking_token_budget: Option<u32>,
    pub stream: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolsSpec {
    pub exposed: Vec<String>,
    pub allowed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BudgetLimits {
    pub time_budget_seconds: Option<u64>,
    pub token_budget: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhaseTelemetry {
    pub name: String,
    pub runner: String,
    pub status: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub exit_code: Option<i32>,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub uncached_prompt_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
    pub repair_iterations: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TokenTotals {
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub uncached_prompt_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
    pub total_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EvaluationOutcome {
    pub checks_passed: Option<u32>,
    pub checks_total: Option<u32>,
    pub repair_iterations: Option<u32>,
    pub final_status: Option<String>,
}

impl BenchmarkManifest {
    /// Build a manifest from a stored run, its phase records, and resolved config.
    pub fn from_run(
        run: &RunRecord,
        phases: &[PhaseRecord],
        params: Option<&RunParams>,
        cfg: &ResolvedConfig,
        profile_name: Option<&str>,
    ) -> Self {
        let mut telemetry = Vec::with_capacity(phases.len());
        let mut totals = TokenTotals::default();
        let mut repair_total: u64 = 0;

        for p in phases {
            let prompt = p.prompt_tokens.max(0) as u64;
            let cached = p.cached_tokens.max(0) as u64;
            let uncached = prompt.saturating_sub(cached);
            let completion = p.completion_tokens.max(0) as u64;
            let reasoning = p.reasoning_tokens.max(0) as u64;
            let repairs = p.repair_iterations.max(0) as u64;
            repair_total += repairs;

            totals.prompt_tokens += prompt;
            totals.cached_tokens += cached;
            totals.uncached_prompt_tokens += uncached;
            totals.completion_tokens += completion;
            totals.reasoning_tokens += reasoning;

            telemetry.push(PhaseTelemetry {
                name: p.name.clone(),
                runner: p.runner.clone(),
                status: p.status.clone(),
                started_at: p.started_at.clone(),
                finished_at: p.finished_at.clone(),
                exit_code: p.exit_code,
                prompt_tokens: prompt,
                cached_tokens: cached,
                uncached_prompt_tokens: uncached,
                completion_tokens: completion,
                reasoning_tokens: reasoning,
                repair_iterations: repairs,
            });
        }
        totals.total_tokens = totals.prompt_tokens + totals.completion_tokens;

        let default_tools = vec![
            "read_file".to_string(),
            "write_file".to_string(),
            "edit_file".to_string(),
            "run_cmd".to_string(),
        ];

        let effective_profile = profile_name.unwrap_or(&cfg.active_profile_name);
        let step_runner = cfg
            .active_profile
            .runner_for_phase(&cfg.active_profile.step_runner);

        Self {
            schema_version: MANIFEST_SCHEMA_VERSION.to_string(),
            harness: "flow".to_string(),
            harness_version: env!("CARGO_PKG_VERSION").to_string(),
            run_id: Some(run.id.clone()),
            project: run.project.clone(),
            mode: run.mode.clone(),
            status: run.status.clone(),
            config_label: Some(effective_profile.to_string()),
            attempt_index: None,
            created_at: Some(run.created_at.clone()),
            updated_at: Some(run.updated_at.clone()),
            execution: ExecutionConfig {
                profile: Some(effective_profile.to_string()),
                runner: Some(step_runner.to_string()),
                provider: step_runner.split_once(':').map(|(_, p)| p.to_string()),
                model: cfg.active_profile.model.clone(),
                max_turns: params
                    .and_then(|p| p.max_turns)
                    .and_then(|v| u32::try_from(v).ok())
                    .or(Some(20)),
                max_steps: Some(cfg.active_profile.max_steps as u32),
                auto_branch: cfg.project.git.auto_branch,
                auto_commit_step: cfg.project.git.auto_commit_step,
                harriet_enabled: cfg.global.harriet.enabled,
                ph_enabled: cfg.global.integrations.memory.ph_enabled,
                skills: Vec::new(),
            },
            generation: GenerationParams {
                temperature: params.and_then(|p| p.temperature),
                top_p: params.and_then(|p| p.top_p),
                max_tokens: params
                    .and_then(|p| p.max_tokens)
                    .and_then(|v| u32::try_from(v).ok()),
                reasoning_effort: Some(cfg.active_profile.step_thinking.clone()),
                thinking_token_budget: params
                    .and_then(|p| p.thinking_token_budget)
                    .and_then(|v| u32::try_from(v).ok()),
                stream: params.and_then(|p| p.stream),
            },
            tools: ToolsSpec {
                exposed: default_tools.clone(),
                allowed: default_tools,
            },
            budgets: BudgetLimits {
                time_budget_seconds: params
                    .and_then(|p| p.time_budget_seconds)
                    .and_then(|v| u64::try_from(v).ok()),
                token_budget: params
                    .and_then(|p| p.token_budget)
                    .and_then(|v| u64::try_from(v).ok())
                    .or_else(|| cfg.active_profile.max_prompt_tokens.map(|v| v as u64)),
            },
            phases: telemetry,
            totals,
            evaluation: Some(EvaluationOutcome {
                checks_passed: None,
                checks_total: None,
                repair_iterations: u32::try_from(repair_total).ok(),
                final_status: Some(run.status.clone()),
            }),
        }
    }

    /// Canonical example manifest suitable for aligning Flow and Local Harness Bench.
    pub fn example() -> Self {
        Self {
            schema_version: MANIFEST_SCHEMA_VERSION.to_string(),
            harness: "flow".to_string(),
            harness_version: env!("CARGO_PKG_VERSION").to_string(),
            run_id: Some("00000000-0000-0000-0000-000000000000".to_string()),
            project: "scheduler-bench".to_string(),
            mode: "loop".to_string(),
            status: "completed".to_string(),
            config_label: Some("flow-native-verify".to_string()),
            attempt_index: Some(1),
            created_at: Some("2026-12-20T08:00:00Z".to_string()),
            updated_at: Some("2026-12-20T08:01:12Z".to_string()),
            execution: ExecutionConfig {
                profile: Some("bench".to_string()),
                runner: Some("native:local".to_string()),
                provider: Some("splash".to_string()),
                model: Some("Qwen4-35B-A3B UD-Q4_K_M".to_string()),
                max_turns: Some(20),
                max_steps: Some(1),
                auto_branch: false,
                auto_commit_step: false,
                harriet_enabled: false,
                ph_enabled: false,
                skills: Vec::new(),
            },
            generation: GenerationParams {
                temperature: Some(0.6),
                top_p: None,
                max_tokens: Some(16_384),
                reasoning_effort: Some("low".to_string()),
                thinking_token_budget: Some(8_192),
                stream: Some(false),
            },
            tools: ToolsSpec {
                exposed: vec![
                    "read_file".to_string(),
                    "write_file".to_string(),
                    "edit_file".to_string(),
                    "run_cmd".to_string(),
                ],
                allowed: vec![
                    "read_file".to_string(),
                    "write_file".to_string(),
                    "edit_file".to_string(),
                    "run_cmd".to_string(),
                ],
            },
            budgets: BudgetLimits {
                time_budget_seconds: Some(300),
                token_budget: Some(65_536),
            },
            phases: vec![PhaseTelemetry {
                name: "step-1".to_string(),
                runner: "native:local".to_string(),
                status: "completed".to_string(),
                started_at: "2026-12-20T08:00:00Z".to_string(),
                finished_at: Some("2026-12-20T08:01:12Z".to_string()),
                exit_code: Some(0),
                prompt_tokens: 4_096,
                cached_tokens: 512,
                uncached_prompt_tokens: 3_584,
                completion_tokens: 1_240,
                reasoning_tokens: 855,
                repair_iterations: 1,
            }],
            totals: TokenTotals {
                prompt_tokens: 4_096,
                cached_tokens: 512,
                uncached_prompt_tokens: 3_584,
                completion_tokens: 1_240,
                reasoning_tokens: 855,
                total_tokens: 5_336,
            },
            evaluation: Some(EvaluationOutcome {
                checks_passed: Some(18),
                checks_total: Some(18),
                repair_iterations: Some(1),
                final_status: Some("pass".to_string()),
            }),
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, FlowError> {
        serde_json::to_string_pretty(self)
            .map_err(|e| FlowError::Config(format!("failed to serialize benchmark manifest: {e}")))
    }

    pub fn write_to_file(&self, path: &Path) -> Result<(), FlowError> {
        let json = self.to_json_pretty()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(path, format!("{json}\n"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_manifest_roundtrips_json() {
        let m = BenchmarkManifest::example();
        let json = m.to_json_pretty().expect("serialize example");
        let decoded: BenchmarkManifest = serde_json::from_str(&json).expect("deserialize example");
        assert_eq!(decoded.schema_version, MANIFEST_SCHEMA_VERSION);
        assert_eq!(decoded.totals.uncached_prompt_tokens, 3_584);
        assert_eq!(decoded.totals.total_tokens, 5_336);
        assert_eq!(decoded, m);
    }

    #[test]
    fn from_run_computes_uncached_tokens_and_preserves_repairs() {
        use crate::config::{Config, ProfileConfig, ProjectConfig};
        use crate::store::{PhaseRecord, RunRecord};

        let run = RunRecord {
            id: "run-1".to_string(),
            project: "pi-flow".to_string(),
            repo_path: ".".to_string(),
            goal: None,
            mode: "benchmark".to_string(),
            status: "pass".to_string(),
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:01:00Z".to_string(),
        };
        let phases = vec![PhaseRecord {
            id: 1,
            run_id: run.id.clone(),
            name: "step".to_string(),
            runner: "native".to_string(),
            status: "pass".to_string(),
            started_at: "2026-01-01T00:00:01Z".to_string(),
            finished_at: Some("2026-01-01T00:00:02Z".to_string()),
            exit_code: Some(0),
            prompt_tokens: 1000,
            cached_tokens: 250,
            completion_tokens: 100,
            reasoning_tokens: 10,
            repair_iterations: 3,
        }];
        let cfg = ResolvedConfig {
            global: Config::default(),
            project: ProjectConfig::default(),
            active_workflow_name: None,
            active_workflow: None,
            active_profile_name: "local-fast".to_string(),
            active_profile: ProfileConfig::default(),
            project_name: "pi-flow".to_string(),
        };

        let manifest = BenchmarkManifest::from_run(&run, &phases, None, &cfg, None);

        assert_eq!(manifest.phases.len(), 1);
        assert_eq!(manifest.phases[0].uncached_prompt_tokens, 750);
        assert_eq!(manifest.phases[0].repair_iterations, 3);
        assert_eq!(manifest.totals.uncached_prompt_tokens, 750);
        assert_eq!(
            manifest.evaluation.as_ref().unwrap().repair_iterations,
            Some(3)
        );
    }
}
