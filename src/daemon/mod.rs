pub mod client;
pub mod ui;

use std::collections::HashMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::stream::{self, Stream};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::config::{default_global_config_path, load_resolved_config};
use crate::context::packer::{pack_context, PackRequest};
use crate::context::skills::{
    default_skills_root, scan_skills_dir, select_skills, stage_selected_skills,
};
use crate::engine::plan::PlanDocument;
use crate::engine::router::PhaseRouter;
use crate::error::FlowError;
use crate::integrations::picot::publish_plan_to_picot;
use crate::prompts;
use crate::runners::{PhaseKind, PhaseRequest, RunEvent};
use crate::store::{ArtifactRecord, EventRecord, RunRecord, RunStore};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateRunRequest {
    pub repo_dir: String,
    pub goal: Option<String>,
    pub mode: String,
    pub yes: bool,
    pub plan_only: bool,
    pub max_steps: usize,
    #[serde(default)]
    pub publish_picot: bool,
    #[serde(default)]
    pub run_complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateRunResponse {
    pub run_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunDetailResponse {
    pub run: RunRecord,
    pub artifacts: Vec<ArtifactRecord>,
}

pub type RouterFactory = Arc<dyn Fn(&Path) -> Result<PhaseRouter, FlowError> + Send + Sync>;

#[derive(Clone)]
pub struct DaemonState {
    pub store: RunStore,
    pub broadcasters: Arc<Mutex<HashMap<String, broadcast::Sender<EventRecord>>>>,
    pub approvals: Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>,
    pub cancellations: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
    pub router_factory: RouterFactory,
}

impl DaemonState {
    pub fn new(store: RunStore, router_factory: RouterFactory) -> Self {
        Self {
            store,
            broadcasters: Arc::new(Mutex::new(HashMap::new())),
            approvals: Arc::new(Mutex::new(HashMap::new())),
            cancellations: Arc::new(Mutex::new(HashMap::new())),
            router_factory,
        }
    }

    pub fn default_router_factory() -> RouterFactory {
        Arc::new(|repo_dir: &Path| {
            let global = default_global_config_path();
            let cfg = load_resolved_config(global.as_deref(), repo_dir)?;
            PhaseRouter::from_config(&cfg)
        })
    }

    fn emit(&self, run_id: &str, seq: &AtomicI64, kind: &str, payload: serde_json::Value) {
        let s = seq.fetch_add(1, Ordering::SeqCst) + 1;
        let payload_json = payload.to_string();
        let _ = self.store.append_event(run_id, s, kind, &payload_json);
        let rec = EventRecord {
            id: s,
            run_id: run_id.to_string(),
            seq: s,
            kind: kind.to_string(),
            payload_json,
            ts: chrono::Utc::now().to_rfc3339(),
        };
        if let Ok(map) = self.broadcasters.lock() {
            if let Some(tx) = map.get(run_id) {
                let _ = tx.send(rec);
            }
        }
    }
}

pub fn build_router(state: DaemonState) -> Router {
    Router::new()
        .route("/", get(ui::dashboard_handler))
        .route("/health", get(health_handler))
        .route("/runs", post(create_run_handler).get(list_runs_handler))
        .route("/runs/{id}", get(get_run_handler))
        .route("/runs/{id}/events", get(stream_events_handler))
        .route("/runs/{id}/approve", post(approve_run_handler))
        .route("/runs/{id}/cancel", post(cancel_run_handler))
        .with_state(state)
}

pub async fn serve_daemon(bind_addr: &str, db_path: &Path) -> Result<(), FlowError> {
    let store = RunStore::open(db_path)?;
    let recovered = store.mark_running_interrupted()?;
    if recovered > 0 {
        eprintln!("pi-flowd: marked {recovered} interrupted run(s) from previous session.");
    }
    let state = DaemonState::new(store, DaemonState::default_router_factory());
    let app = build_router(state);
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| FlowError::Runner(format!("daemon bind {bind_addr} failed: {e}")))?;
    println!("pi-flowd listening on http://{bind_addr}");
    axum::serve(listener, app)
        .await
        .map_err(|e| FlowError::Runner(format!("daemon serve error: {e}")))
}

async fn health_handler() -> Json<serde_json::Value> {
    Json(json!({ "ok": true }))
}

async fn list_runs_handler(
    State(state): State<DaemonState>,
) -> Result<Json<Vec<RunRecord>>, (StatusCode, String)> {
    state
        .store
        .list_runs(50)
        .map(Json)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn get_run_handler(
    State(state): State<DaemonState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<RunDetailResponse>, (StatusCode, String)> {
    let run = state
        .store
        .get_run(&id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "run not found".to_string()))?;
    let artifacts = state
        .store
        .list_artifacts(&id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(RunDetailResponse { run, artifacts }))
}

async fn create_run_handler(
    State(state): State<DaemonState>,
    Json(req): Json<CreateRunRequest>,
) -> Result<(StatusCode, Json<CreateRunResponse>), (StatusCode, String)> {
    let repo = PathBuf::from(&req.repo_dir);
    let project = repo
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string());

    let run = state
        .store
        .create_run(
            &project,
            &req.repo_dir,
            req.goal.as_deref(),
            &req.mode,
            "running",
        )
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let (btx, _) = broadcast::channel::<EventRecord>(256);
    if let Ok(mut map) = state.broadcasters.lock() {
        map.insert(run.id.clone(), btx);
    }

    let (ctx, crx) = watch::channel(false);
    if let Ok(mut map) = state.cancellations.lock() {
        map.insert(run.id.clone(), ctx);
    }

    let run_id = run.id.clone();
    let bg_state = state.clone();
    tokio::spawn(async move {
        execute_daemon_run(bg_state, run_id, req, crx).await;
    });

    Ok((
        StatusCode::CREATED,
        Json(CreateRunResponse {
            run_id: run.id,
            status: "running".to_string(),
        }),
    ))
}

async fn approve_run_handler(
    State(state): State<DaemonState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let tx = state
        .approvals
        .lock()
        .map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "lock poisoned".to_string(),
            )
        })?
        .remove(&id);
    if let Some(tx) = tx {
        let _ = tx.send(true);
        Ok(Json(json!({ "ok": true, "approved": true })))
    } else {
        Err((
            StatusCode::CONFLICT,
            "run is not waiting for approval".to_string(),
        ))
    }
}

async fn cancel_run_handler(
    State(state): State<DaemonState>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if let Ok(map) = state.cancellations.lock() {
        if let Some(tx) = map.get(&id) {
            let _ = tx.send(true);
        }
    }
    if let Ok(mut map) = state.approvals.lock() {
        if let Some(tx) = map.remove(&id) {
            let _ = tx.send(false);
        }
    }
    let _ = state.store.update_run_status(&id, "cancelled");
    Ok(Json(json!({ "ok": true, "cancelled": true })))
}

async fn stream_events_handler(
    State(state): State<DaemonState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, (StatusCode, String)> {
    let last_id = headers
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let backlog = state
        .store
        .list_events_since(&id, last_id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let backlog_has_terminal = backlog.iter().any(|ev| ev.kind == "run_finished");
    let rx = if backlog_has_terminal {
        None
    } else {
        state
            .broadcasters
            .lock()
            .ok()
            .and_then(|map| map.get(&id).map(broadcast::Sender::subscribe))
    };

    let backlog_stream = stream::iter(backlog.into_iter().map(|ev| {
        Ok::<Event, Infallible>(
            Event::default()
                .id(ev.seq.to_string())
                .event(ev.kind)
                .data(ev.payload_json),
        )
    }));

    let live_stream = stream::unfold(rx, move |maybe_rx| async move {
        let mut rx = maybe_rx?;
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let is_terminal = ev.kind == "run_finished";
                    let sse_ev = Event::default()
                        .id(ev.seq.to_string())
                        .event(ev.kind)
                        .data(ev.payload_json);
                    let next = if is_terminal { None } else { Some(rx) };
                    return Some((Ok::<Event, Infallible>(sse_ev), next));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });

    let combined = futures::StreamExt::chain(backlog_stream, live_stream);
    Ok(Sse::new(combined).keep_alive(KeepAlive::new().interval(Duration::from_secs(10))))
}

async fn execute_daemon_run(
    state: DaemonState,
    run_id: String,
    req: CreateRunRequest,
    cancel_rx: watch::Receiver<bool>,
) {
    let seq = AtomicI64::new(0);
    let repo_dir = PathBuf::from(&req.repo_dir);
    let router = match (state.router_factory)(&repo_dir) {
        Ok(r) => r,
        Err(e) => {
            state.emit(&run_id, &seq, "error", json!({ "message": e.to_string() }));
            let _ = state.store.update_run_status(&run_id, "failed");
            state.emit(&run_id, &seq, "run_finished", json!({ "status": "failed" }));
            return;
        }
    };

    let res = run_daemon_phases(&state, &run_id, &req, &repo_dir, &router, &seq, &cancel_rx).await;
    let final_status = match res {
        Ok(s) => s,
        Err(e) => {
            state.emit(&run_id, &seq, "error", json!({ "message": e.to_string() }));
            "failed"
        }
    };
    let _ = state.store.update_run_status(&run_id, final_status);
    state.emit(
        &run_id,
        &seq,
        "run_finished",
        json!({ "status": final_status }),
    );
    if let Ok(mut map) = state.broadcasters.lock() {
        map.remove(&run_id);
    }
    if let Ok(mut map) = state.cancellations.lock() {
        map.remove(&run_id);
    }
}

async fn run_daemon_phases(
    state: &DaemonState,
    run_id: &str,
    req: &CreateRunRequest,
    repo_dir: &Path,
    router: &PhaseRouter,
    seq: &AtomicI64,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<&'static str, FlowError> {
    let plan_path = repo_dir.join("PLAN.md");
    let global = default_global_config_path();
    let resolved = load_resolved_config(global.as_deref(), repo_dir).ok();
    let timeout_sec = resolved
        .as_ref()
        .and_then(|c| c.global.providers.values().map(|p| p.timeout_sec).max())
        .unwrap_or(300);
    let max_prompt_tokens = resolved
        .as_ref()
        .and_then(|c| {
            c.global
                .providers
                .values()
                .map(|p| p.max_prompt_tokens)
                .min()
        })
        .unwrap_or(28_000);
    let max_files = resolved
        .as_ref()
        .map(|c| c.active_profile.max_files_per_step)
        .unwrap_or(3);
    let max_skills = resolved
        .as_ref()
        .map(|c| c.active_profile.max_skills_per_step)
        .unwrap_or(3);
    let pinned_skills = resolved
        .as_ref()
        .map(|c| c.project.pinned_skills.clone())
        .unwrap_or_default();
    let all_skills = default_skills_root()
        .and_then(|r| scan_skills_dir(&r).ok())
        .unwrap_or_default();

    if req.mode == "complete" {
        let complete_prompt = prompts::load_prompt("complete")?;
        run_single_phase(
            state,
            run_id,
            router,
            PhaseKind::Complete,
            complete_prompt,
            repo_dir,
            None,
            true,
            timeout_sec,
            seq,
        )
        .await?;
        return Ok("completed");
    }

    if req.mode == "plan" || req.mode == "full" {
        let goal = req.goal.as_deref().unwrap_or("");
        let tpl = prompts::load_prompt("plan")?;
        let prompt = tpl.replace("$@", goal);
        let chosen = select_skills(&all_skills, goal, &pinned_skills, max_skills);
        let staged = stage_selected_skills(&chosen)?;
        run_single_phase(
            state,
            run_id,
            router,
            PhaseKind::Plan,
            prompt,
            repo_dir,
            staged.as_ref().map(|d| d.path().to_path_buf()),
            !all_skills.is_empty(),
            timeout_sec,
            seq,
        )
        .await?;
        drop(staged);

        if req.publish_picot {
            if let Some(cfg) = &resolved {
                match publish_plan_to_picot(
                    repo_dir,
                    &cfg.global.integrations.picot.url,
                    &cfg.project_name,
                )
                .await
                {
                    Ok(pub_res) => {
                        let _ = state.store.add_artifact(
                            run_id,
                            "picot",
                            &pub_res.document_url,
                            Some(&pub_res.sha256),
                        );
                        state.emit(
                            run_id,
                            seq,
                            "artifact",
                            json!({ "kind": "picot", "url": pub_res.document_url }),
                        );
                    }
                    Err(e) => {
                        state.emit(
                            run_id,
                            seq,
                            "error",
                            json!({ "message": format!("picot publish failed: {e}") }),
                        );
                    }
                }
            }
        }

        if req.plan_only {
            return Ok("completed");
        }
        if !req.yes {
            let _ = state.store.update_run_status(run_id, "waiting_approval");
            state.emit(
                run_id,
                seq,
                "waiting_approval",
                json!({ "message": "waiting for POST /runs/{id}/approve" }),
            );
            let (atx, arx) = oneshot::channel();
            if let Ok(mut map) = state.approvals.lock() {
                map.insert(run_id.to_string(), atx);
            }
            let approved = arx.await.unwrap_or(false);
            if !approved || *cancel_rx.borrow() {
                return Ok("cancelled");
            }
            let _ = state.store.update_run_status(run_id, "running");
        }
    }

    if req.mode == "loop" || req.mode == "full" {
        let step_prompt = prompts::load_prompt("step")?;
        for _ in 0..req.max_steps {
            if *cancel_rx.borrow() {
                return Ok("cancelled");
            }
            let doc = PlanDocument::from_file(&plan_path)?;
            let before = doc.count_remaining();
            if before == 0 {
                break;
            }
            let next = doc.next_task();
            let packed = pack_context(&PackRequest {
                base_prompt: &step_prompt,
                repo_dir,
                task: next,
                progress_tail_lines: 25,
                max_prompt_tokens,
                max_files_per_step: max_files,
                extra_context: None,
            });
            let query = next.map(|t| t.title.as_str()).unwrap_or("");
            let chosen = select_skills(&all_skills, query, &pinned_skills, max_skills);
            let staged = stage_selected_skills(&chosen)?;
            run_single_phase(
                state,
                run_id,
                router,
                PhaseKind::Step,
                packed.prompt,
                repo_dir,
                staged.as_ref().map(|d| d.path().to_path_buf()),
                !all_skills.is_empty(),
                timeout_sec,
                seq,
            )
            .await?;
            drop(staged);

            let after = PlanDocument::from_file(&plan_path)?.count_remaining();
            if after >= before {
                let handoff = prompts::load_prompt("handoff")?;
                run_single_phase(
                    state,
                    run_id,
                    router,
                    PhaseKind::Handoff,
                    handoff,
                    repo_dir,
                    None,
                    true,
                    timeout_sec,
                    seq,
                )
                .await?;
                return Err(FlowError::Stalled);
            }
        }
        let handoff = prompts::load_prompt("handoff")?;
        run_single_phase(
            state,
            run_id,
            router,
            PhaseKind::Handoff,
            handoff,
            repo_dir,
            None,
            true,
            timeout_sec,
            seq,
        )
        .await?;

        if req.run_complete && PlanDocument::from_file(&plan_path)?.count_remaining() == 0 {
            let complete_prompt = prompts::load_prompt("complete")?;
            run_single_phase(
                state,
                run_id,
                router,
                PhaseKind::Complete,
                complete_prompt,
                repo_dir,
                None,
                true,
                timeout_sec,
                seq,
            )
            .await?;
        }
    }

    Ok("completed")
}

#[allow(clippy::too_many_arguments)]
async fn run_single_phase(
    state: &DaemonState,
    run_id: &str,
    router: &PhaseRouter,
    phase: PhaseKind,
    prompt: String,
    repo_dir: &Path,
    skills_dir: Option<PathBuf>,
    disable_default_skills: bool,
    timeout_sec: u64,
    seq: &AtomicI64,
) -> Result<(), FlowError> {
    let runner = router.for_phase(phase);
    let phase_id = state
        .store
        .record_phase_start(run_id, &phase.to_string(), runner.name())?;
    state.emit(
        run_id,
        seq,
        "phase_start",
        json!({ "phase": phase.to_string(), "runner": runner.name() }),
    );

    let (tx, mut rx) = mpsc::channel::<RunEvent>(64);
    let req = PhaseRequest {
        phase,
        prompt,
        repo_dir: repo_dir.to_path_buf(),
        skills_dir,
        disable_default_skills,
        timeout_sec,
    };

    let run_fut = runner.run(req, tx);
    tokio::pin!(run_fut);
    let result = loop {
        tokio::select! {
            res = &mut run_fut => break res,
            maybe_ev = rx.recv() => {
                if let Some(ev) = maybe_ev {
                    if let Ok(payload) = serde_json::to_value(&ev) {
                        state.emit(run_id, seq, "runner_event", payload);
                    }
                }
            }
        }
    };
    while let Ok(ev) = rx.try_recv() {
        if let Ok(payload) = serde_json::to_value(&ev) {
            state.emit(run_id, seq, "runner_event", payload);
        }
    }

    match result {
        Ok(r) => {
            let _ = state
                .store
                .record_phase_end(phase_id, "completed", r.exit_code);
            Ok(())
        }
        Err(e) => {
            let _ = state.store.record_phase_end(phase_id, "failed", 1);
            Err(e)
        }
    }
}
