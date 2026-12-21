use pi_flow::store::{RunParams, RunStore};
use tempfile::tempdir;

#[test]
fn store_migrations_events_pagination_and_interrupted_recovery() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("runs.db");

    // Open twice to verify idempotent migrations
    let store = RunStore::open(&db_path).expect("open 1");
    drop(store);
    let store = RunStore::open(&db_path).expect("open 2");

    let run = store
        .create_run("my-app", "/tmp/my-app", Some("Fix bug"), "full", "running")
        .expect("create run");
    let phase_id = store
        .record_phase_start(&run.id, "plan", "pi-dev")
        .expect("phase start");
    store
        .record_phase_end(phase_id, "completed", 0)
        .expect("phase end");

    store
        .append_event(&run.id, 1, "info", r#"{"msg":"one"}"#)
        .expect("ev1");
    store
        .append_event(&run.id, 2, "info", r#"{"msg":"two"}"#)
        .expect("ev2");
    store
        .append_event(&run.id, 3, "info", r#"{"msg":"three"}"#)
        .expect("ev3");

    let tail = store.list_events_since(&run.id, 1).expect("events since 1");
    assert_eq!(tail.len(), 2);
    assert_eq!(tail[0].seq, 2);
    assert_eq!(tail[1].seq, 3);

    store
        .add_artifact(
            &run.id,
            "picot",
            "http://localhost:3030/document/abc",
            Some("deadbeef"),
        )
        .expect("artifact");
    assert_eq!(store.list_artifacts(&run.id).expect("list").len(), 1);

    let changed = store.mark_running_interrupted().expect("mark interrupted");
    assert_eq!(changed, 1);
    let updated = store.get_run(&run.id).expect("get").expect("exists");
    assert_eq!(updated.status, "interrupted");
}

#[test]
fn store_run_params_and_repair_iterations() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("runs.db");
    let store = RunStore::open(&db_path).expect("open");

    let run = store
        .create_run("my-app", "/tmp/my-app", None, "full", "running")
        .expect("create run");

    // Backward-compatible: unset params read as all-None.
    let params = store
        .get_run_params(&run.id)
        .expect("params")
        .expect("exists");
    assert_eq!(params, RunParams::default());

    let params = RunParams {
        temperature: Some(0.2),
        top_p: Some(0.9),
        max_tokens: Some(4096),
        thinking_token_budget: Some(1024),
        stream: Some(true),
        max_turns: Some(10),
        time_budget_seconds: Some(600),
        token_budget: Some(32_768),
        token_budget_seconds: Some(1200),
    };
    store.set_run_params(&run.id, &params).expect("set params");

    let read = store
        .get_run_params(&run.id)
        .expect("params")
        .expect("exists");
    assert_eq!(read, params);

    let phase_id = store
        .record_phase_start(&run.id, "fix", "pi-dev")
        .expect("phase start");
    store.increment_repair_iterations(phase_id).expect("inc 1");
    store.increment_repair_iterations(phase_id).expect("inc 2");
    let phases = store.list_phases(&run.id).expect("list phases");
    assert_eq!(phases.len(), 1);
    assert_eq!(phases[0].repair_iterations, 2);
}

#[test]
fn store_phase_usage_accumulates() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("runs.db");
    let store = RunStore::open(&db_path).expect("open");

    let run = store
        .create_run(
            "usage-app",
            dir.path().to_str().unwrap(),
            None,
            "full",
            "running",
        )
        .expect("create run");
    let phase_id = store
        .record_phase_start(&run.id, "fix", "pi-dev")
        .expect("phase start");

    store
        .record_phase_usage(phase_id, 100, 40, 25, 10)
        .expect("usage 1");
    store
        .record_phase_usage(phase_id, 200, 60, 75, 5)
        .expect("usage 2");

    let phases = store.list_phases(&run.id).expect("list phases");
    assert_eq!(phases.len(), 1);
    let phase = &phases[0];
    assert_eq!(phase.prompt_tokens, 300);
    assert_eq!(phase.cached_tokens, 100);
    assert_eq!(phase.completion_tokens, 100);
    assert_eq!(phase.reasoning_tokens, 15);
}
