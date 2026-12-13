use pi_flow::store::RunStore;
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
        .create_run(
            "sunflower",
            "/tmp/sunflower",
            Some("Fix bug"),
            "full",
            "running",
        )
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
            "http://platone:3030/document/abc",
            Some("deadbeef"),
        )
        .expect("artifact");
    assert_eq!(store.list_artifacts(&run.id).expect("list").len(), 1);

    let changed = store.mark_running_interrupted().expect("mark interrupted");
    assert_eq!(changed, 1);
    let updated = store.get_run(&run.id).expect("get").expect("exists");
    assert_eq!(updated.status, "interrupted");
}
