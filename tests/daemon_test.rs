use std::fs;
use std::sync::Arc;
use std::time::Duration;

use pi_flow::daemon::client::DaemonClient;
use pi_flow::daemon::{build_router, CreateRunRequest, DaemonState};
use pi_flow::engine::router::PhaseRouter;
use pi_flow::error::FlowError;
use pi_flow::runners::{BoxFuture, PhaseKind, PhaseRequest, PhaseResult, PhaseRunner, RunEvent};
use pi_flow::store::RunStore;
use tempfile::tempdir;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

struct MockDaemonRunner;

impl PhaseRunner for MockDaemonRunner {
    fn name(&self) -> &str {
        "mock-daemon"
    }

    fn run<'a>(
        &'a self,
        req: PhaseRequest,
        events: mpsc::Sender<RunEvent>,
    ) -> BoxFuture<'a, Result<PhaseResult, FlowError>> {
        Box::pin(async move {
            let _ = events.send(RunEvent::TextDelta("step ok".into())).await;
            let plan_path = req.repo_dir.join("PLAN.md");
            match req.phase {
                PhaseKind::Plan => {
                    fs::write(&plan_path, "- [ ] **T1**: First\n")?;
                }
                PhaseKind::Step => {
                    let s = fs::read_to_string(&plan_path)?;
                    fs::write(&plan_path, s.replacen("- [ ] ", "- [x] ", 1))?;
                }
                _ => {}
            }
            Ok(PhaseResult {
                exit_code: 0,
                output_text: "step ok".into(),
            })
        })
    }
}

#[tokio::test]
async fn daemon_waiting_approval_approve_and_sse_stream_to_completed() {
    let dir = tempdir().expect("tempdir");
    let repo = dir.path().join("repo");
    fs::create_dir_all(&repo).expect("mkdir");
    let db_path = dir.path().join("runs.db");
    let store = RunStore::open(&db_path).expect("open store");

    let runner: Arc<dyn PhaseRunner> = Arc::new(MockDaemonRunner);
    let factory = Arc::new(move |_: &std::path::Path| Ok(PhaseRouter::single(runner.clone())));
    let state = DaemonState::new(store.clone(), factory);
    let app = build_router(state);

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = DaemonClient::new(&addr.to_string()).expect("client");
    assert!(client.is_healthy().await);

    let created = client
        .create_run(&CreateRunRequest {
            repo_dir: repo.to_string_lossy().to_string(),
            goal: Some("Daemon test".into()),
            mode: "full".into(),
            yes: false,
            plan_only: false,
            max_steps: 5,
            publish_picot: false,
            run_complete: false,
        })
        .await
        .expect("create run");

    // Poll until waiting_approval
    let mut saw_waiting = false;
    for _ in 0..40 {
        let detail = client.get_run(&created.run_id).await.expect("get_run");
        if detail.run.status == "waiting_approval" {
            saw_waiting = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(saw_waiting, "run should reach waiting_approval");

    client.approve(&created.run_id).await.expect("approve");

    // Stream SSE until run_finished
    let sse_resp = reqwest::get(format!("http://{addr}/runs/{}/events", created.run_id))
        .await
        .expect("sse get");
    assert!(sse_resp.status().is_success());
    let sse_body = sse_resp.text().await.expect("sse text");
    assert!(sse_body.contains("waiting_approval"));
    assert!(sse_body.contains("run_finished"));

    let final_run = store
        .get_run(&created.run_id)
        .expect("get")
        .expect("exists");
    assert_eq!(final_run.status, "completed");
}
