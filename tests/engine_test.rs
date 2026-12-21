use std::fs;
use std::sync::{Arc, Mutex};

use pi_flow::engine::{
    run_step_verify, run_workflow, WorkflowMode, WorkflowOptions, WorkflowOutcome,
};
use pi_flow::error::FlowError;
use pi_flow::runners::{BoxFuture, PhaseKind, PhaseRequest, PhaseResult, PhaseRunner, RunEvent};
use tempfile::tempdir;
use tokio::sync::mpsc;

#[derive(Clone)]
struct MockRunner {
    calls: Arc<Mutex<Vec<PhaseKind>>>,
    stall_on_step: Option<usize>,
    step_counter: Arc<Mutex<usize>>,
}

impl MockRunner {
    fn new(stall_on_step: Option<usize>) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            stall_on_step,
            step_counter: Arc::new(Mutex::new(0)),
        }
    }

    fn recorded_calls(&self) -> Vec<PhaseKind> {
        self.calls.lock().expect("lock").clone()
    }
}

impl PhaseRunner for MockRunner {
    fn name(&self) -> &str {
        "mock"
    }

    fn run<'a>(
        &'a self,
        req: PhaseRequest,
        events: mpsc::Sender<RunEvent>,
    ) -> BoxFuture<'a, Result<PhaseResult, FlowError>> {
        Box::pin(async move {
            self.calls.lock().expect("lock").push(req.phase);
            let _ = events.send(RunEvent::TextDelta("ok".into())).await;
            let plan_path = req.repo_dir.join("PLAN.md");

            match req.phase {
                PhaseKind::Plan => {
                    fs::write(
                        &plan_path,
                        "## Goal\nTest\n\n- [ ] **T1**: One\n- [ ] **T2**: Two\n- [ ] **T3**: Three\n",
                    )?;
                }
                PhaseKind::Step => {
                    let mut count = self.step_counter.lock().expect("lock");
                    *count += 1;
                    if self.stall_on_step != Some(*count) {
                        let content = fs::read_to_string(&plan_path)?;
                        let updated = content.replacen("- [ ] ", "- [x] ", 1);
                        fs::write(&plan_path, updated)?;
                    }
                }
                PhaseKind::Handoff | PhaseKind::Complete | PhaseKind::Triage => {}
            }

            Ok(PhaseResult {
                exit_code: 0,
                output_text: "ok".into(),
            })
        })
    }
}

#[test]
fn safe_resolve_path_blocks_symlink_escape_via_existing_ancestor() {
    use pi_flow::runners::tools::safe_resolve_path;

    let repo = tempdir().expect("repo tempdir");
    let outside = tempdir().expect("outside tempdir");
    std::os::unix::fs::symlink(outside.path(), repo.path().join("link")).expect("symlink");

    // Existing file behind the symlinked ancestor must be rejected.
    fs::write(outside.path().join("secret.txt"), "secret").expect("write");
    let err = safe_resolve_path(repo.path(), "link/secret.txt").expect_err("must reject");
    assert!(matches!(err, FlowError::PolicyDenied(_)), "got: {err:?}");

    // Missing file under the symlinked ancestor must be rejected too.
    let err = safe_resolve_path(repo.path(), "link/new/file.txt").expect_err("must reject");
    assert!(matches!(err, FlowError::PolicyDenied(_)), "got: {err:?}");

    // Legitimate paths still resolve.
    fs::create_dir_all(repo.path().join("src")).expect("mkdir");
    let ok = safe_resolve_path(repo.path(), "src/new.rs").expect("resolve");
    assert!(ok.starts_with(fs::canonicalize(repo.path()).unwrap()));
}

#[tokio::test]
async fn run_step_verify_reports_success_and_failure_without_gate() {
    let dir = tempdir().expect("tempdir");

    let (ok, err) = run_step_verify(dir.path(), "echo fine", None).await;
    assert!(ok);
    assert!(err.is_empty());

    let (ok, err) = run_step_verify(dir.path(), "echo boom >&2; exit 3", None).await;
    assert!(!ok);
    assert!(err.contains("boom"), "got: {err}");
}

#[tokio::test]
async fn full_cycle_completes_all_steps_and_skips_llm_handoff() {
    let dir = tempdir().expect("tempdir");
    let runner = MockRunner::new(None);
    let opts = WorkflowOptions {
        mode: WorkflowMode::PlanAndLoop,
        goal: Some("Build feature".into()),
        plan_only: false,
        yes: true,
        publish_picot: false,
        run_complete: false,
        max_steps: 10,
        repo_dir: dir.path().to_path_buf(),
        timeout_sec: 10,
        time_budget_sec: None,
        token_budget: None,
    };

    let outcome = run_workflow(opts, &runner, |_| Box::pin(async { Ok(()) }))
        .await
        .expect("workflow should complete");

    assert_eq!(
        outcome,
        WorkflowOutcome::Completed {
            steps_run: 3,
            remaining: 0
        }
    );
    assert_eq!(
        runner.recorded_calls(),
        vec![
            PhaseKind::Plan,
            PhaseKind::Step,
            PhaseKind::Step,
            PhaseKind::Step,
        ]
    );
}

#[tokio::test]
async fn stall_guard_triggers_handoff_and_returns_stalled() {
    let dir = tempdir().expect("tempdir");
    fs::write(
        dir.path().join("PLAN.md"),
        "- [ ] **T1**: One\n- [ ] **T2**: Two\n",
    )
    .expect("write");
    let runner = MockRunner::new(Some(2));
    let opts = WorkflowOptions {
        mode: WorkflowMode::LoopOnly,
        goal: None,
        plan_only: false,
        yes: true,
        publish_picot: false,
        run_complete: false,
        max_steps: 10,
        repo_dir: dir.path().to_path_buf(),
        timeout_sec: 10,
        time_budget_sec: None,
        token_budget: None,
    };

    let err = run_workflow(opts, &runner, |_| Box::pin(async { Ok(()) }))
        .await
        .expect_err("should stall");
    assert!(matches!(err, FlowError::Stalled));
    assert_eq!(
        runner.recorded_calls(),
        vec![PhaseKind::Step, PhaseKind::Step, PhaseKind::Handoff]
    );
}

#[tokio::test]
async fn max_steps_pauses_cleanly_with_remaining_tasks_and_handoff() {
    let dir = tempdir().expect("tempdir");
    fs::write(
        dir.path().join("PLAN.md"),
        "- [ ] **T1**: 1\n- [ ] **T2**: 2\n- [ ] **T3**: 3\n- [ ] **T4**: 4\n",
    )
    .expect("write");
    let runner = MockRunner::new(None);
    let opts = WorkflowOptions {
        mode: WorkflowMode::LoopOnly,
        goal: None,
        plan_only: false,
        yes: true,
        publish_picot: false,
        run_complete: false,
        max_steps: 2,
        repo_dir: dir.path().to_path_buf(),
        timeout_sec: 10,
        time_budget_sec: None,
        token_budget: None,
    };

    let outcome = run_workflow(opts, &runner, |_| Box::pin(async { Ok(()) }))
        .await
        .expect("should pause cleanly");
    assert_eq!(
        outcome,
        WorkflowOutcome::Completed {
            steps_run: 2,
            remaining: 2
        }
    );
    assert_eq!(
        runner.recorded_calls(),
        vec![PhaseKind::Step, PhaseKind::Step, PhaseKind::Handoff]
    );
}

#[tokio::test]
async fn plan_only_and_dry_run_never_invoke_step() {
    let dir = tempdir().expect("tempdir");
    let runner = MockRunner::new(None);

    let plan_only_opts = WorkflowOptions {
        mode: WorkflowMode::PlanAndLoop,
        goal: Some("Only plan".into()),
        plan_only: true,
        yes: true,
        publish_picot: false,
        run_complete: false,
        max_steps: 10,
        repo_dir: dir.path().to_path_buf(),
        timeout_sec: 10,
        time_budget_sec: None,
        token_budget: None,
    };
    let res1 = run_workflow(plan_only_opts, &runner, |_| Box::pin(async { Ok(()) }))
        .await
        .expect("plan only");
    assert_eq!(res1, WorkflowOutcome::PlanOnly { remaining: 3 });
    assert_eq!(runner.recorded_calls(), vec![PhaseKind::Plan]);

    let dry_opts = WorkflowOptions {
        mode: WorkflowMode::DryRun,
        goal: None,
        plan_only: false,
        yes: true,
        publish_picot: false,
        run_complete: false,
        max_steps: 10,
        repo_dir: dir.path().to_path_buf(),
        timeout_sec: 10,
        time_budget_sec: None,
        token_budget: None,
    };
    let res2 = run_workflow(dry_opts, &runner, |_| Box::pin(async { Ok(()) }))
        .await
        .expect("dry run");
    assert_eq!(res2, WorkflowOutcome::DryRun { remaining: 3 });
    assert_eq!(runner.recorded_calls(), vec![PhaseKind::Plan]);
}
