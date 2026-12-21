use pi_flow::benchmark::{BenchmarkManifest, MANIFEST_SCHEMA_VERSION};
use pi_flow::config::load_resolved_config;
use pi_flow::store::{RunParams, RunStore};
use tempfile::tempdir;

/// Populate a tempdir SQLite store with a run, phases, usage metrics, and
/// repair iterations, then exercise `BenchmarkManifest::from_run` and assert
/// the serialized manifest fields.
#[test]
fn manifest_from_run_populates_store_data() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("runs.db");
    let store = RunStore::open(&db_path).expect("open store");

    let run = store
        .create_run(
            "my-app",
            dir.path().to_str().unwrap(),
            Some("Fix bug"),
            "full",
            "completed",
        )
        .expect("create run");

    // Generation/budget parameters persisted for the run.
    let params = RunParams {
        temperature: Some(0.3),
        top_p: Some(0.95),
        max_tokens: Some(8192),
        thinking_token_budget: Some(2048),
        stream: Some(true),
        max_turns: Some(7),
        time_budget_seconds: Some(300),
        token_budget: Some(65_536),
        token_budget_seconds: Some(900),
    };
    store.set_run_params(&run.id, &params).expect("set params");

    // Phase 1: plan, with usage metrics.
    let plan_id = store
        .record_phase_start(&run.id, "plan", "pi-plan")
        .expect("plan start");
    store
        .record_phase_usage(plan_id, 1200, 400, 300, 50)
        .expect("plan usage");
    store
        .record_phase_end(plan_id, "completed", 0)
        .expect("plan end");

    // Phase 2: fix, with usage metrics and 2 verify->fix repair iterations.
    let fix_id = store
        .record_phase_start(&run.id, "fix", "pi-dev")
        .expect("fix start");
    store
        .record_phase_usage(fix_id, 800, 200, 500, 100)
        .expect("fix usage");
    store.increment_repair_iterations(fix_id).expect("inc 1");
    store.increment_repair_iterations(fix_id).expect("inc 2");
    store
        .record_phase_end(fix_id, "completed", 0)
        .expect("fix end");

    let stored_run = store
        .get_run(&run.id)
        .expect("get run")
        .expect("run exists");
    let phases = store.list_phases(&run.id).expect("list phases");
    let stored_params = store
        .get_run_params(&run.id)
        .expect("params")
        .expect("params exist");

    let cfg = load_resolved_config(None, dir.path()).expect("load config");
    let manifest =
        BenchmarkManifest::from_run(&stored_run, &phases, Some(&stored_params), &cfg, None);

    // Schema and identity fields.
    assert_eq!(manifest.schema_version, MANIFEST_SCHEMA_VERSION);
    assert_eq!(manifest.harness, "flow");
    assert_eq!(manifest.run_id.as_deref(), Some(run.id.as_str()));
    assert_eq!(manifest.project, "my-app");
    assert_eq!(manifest.mode, "full");
    assert_eq!(manifest.status, "completed");
    assert!(manifest.created_at.is_some());

    // Generation params come from the stored RunParams.
    assert_eq!(manifest.generation.temperature, Some(0.3));
    assert_eq!(manifest.generation.top_p, Some(0.95));
    assert_eq!(manifest.generation.max_tokens, Some(8192));
    assert_eq!(manifest.generation.thinking_token_budget, Some(2048));
    assert_eq!(manifest.generation.stream, Some(true));
    assert_eq!(manifest.execution.max_turns, Some(7));

    // Budgets come from stored params: token_budget is the real token budget,
    // not the generation max_tokens (which is 8192 above).
    assert_eq!(manifest.budgets.time_budget_seconds, Some(300));
    assert_eq!(manifest.budgets.token_budget, Some(65_536));

    // Phase telemetry reflects recorded usage and repair iterations.
    assert_eq!(manifest.phases.len(), 2);
    let plan = &manifest.phases[0];
    assert_eq!(plan.name, "plan");
    assert_eq!(plan.runner, "pi-plan");
    assert_eq!(plan.status, "completed");
    assert_eq!(plan.exit_code, Some(0));
    assert_eq!(plan.prompt_tokens, 1200);
    assert_eq!(plan.cached_tokens, 400);
    assert_eq!(plan.uncached_prompt_tokens, 800);
    assert_eq!(plan.completion_tokens, 300);
    assert_eq!(plan.reasoning_tokens, 50);
    assert_eq!(plan.repair_iterations, 0);

    let fix = &manifest.phases[1];
    assert_eq!(fix.name, "fix");
    assert_eq!(fix.repair_iterations, 2);

    // Totals are summed across phases.
    assert_eq!(manifest.totals.prompt_tokens, 2000);
    assert_eq!(manifest.totals.cached_tokens, 600);
    assert_eq!(manifest.totals.uncached_prompt_tokens, 1400);
    assert_eq!(manifest.totals.completion_tokens, 800);
    assert_eq!(manifest.totals.reasoning_tokens, 150);
    assert_eq!(manifest.totals.total_tokens, 2800);

    // Evaluation outcome aggregates repair iterations.
    let evaluation = manifest.evaluation.as_ref().expect("evaluation");
    assert_eq!(evaluation.repair_iterations, Some(2));
    assert_eq!(evaluation.final_status.as_deref(), Some("completed"));

    // Manifest round-trips through JSON.
    let json = manifest.to_json_pretty().expect("serialize");
    let decoded: BenchmarkManifest = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, manifest);
}

/// Without stored params, `from_run` must fall back to defaults.
#[test]
fn manifest_from_run_without_params_uses_defaults() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("runs.db");
    let store = RunStore::open(&db_path).expect("open store");

    let run = store
        .create_run(
            "plain-app",
            dir.path().to_str().unwrap(),
            None,
            "full",
            "running",
        )
        .expect("create run");
    let phase_id = store
        .record_phase_start(&run.id, "verify", "pi-dev")
        .expect("phase start");
    store
        .record_phase_end(phase_id, "completed", 0)
        .expect("phase end");

    let stored_run = store
        .get_run(&run.id)
        .expect("get run")
        .expect("run exists");
    let phases = store.list_phases(&run.id).expect("list phases");
    let params = store.get_run_params(&run.id).expect("params");
    // Row exists, but all fields unset (backward-compatible defaults).
    assert_eq!(params, Some(RunParams::default()));

    let cfg = load_resolved_config(None, dir.path()).expect("load config");
    let manifest = BenchmarkManifest::from_run(&stored_run, &phases, params.as_ref(), &cfg, None);

    assert_eq!(manifest.generation.temperature, None);
    assert_eq!(manifest.generation.max_tokens, None);
    assert_eq!(manifest.budgets.time_budget_seconds, None);
    assert_eq!(manifest.totals.total_tokens, 0);
    assert_eq!(
        manifest.evaluation.as_ref().unwrap().repair_iterations,
        Some(0)
    );
    assert_eq!(manifest.phases[0].repair_iterations, 0);
}
