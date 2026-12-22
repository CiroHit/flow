use pi_flow::config::{Config, ProjectConfig, ResolvedConfig};
use pi_flow::engine::router::PhaseRouter;
use pi_flow::error::FlowError;
use pi_flow::runners::PhaseKind;

#[test]
fn routes_phases_to_configured_runners() {
    let cfg = ResolvedConfig {
        global: Config::default(),
        project: ProjectConfig::default(),
        active_workflow_name: None,
        active_workflow: None,
        active_profile_name: "local-fast".into(),
        active_profile: Config::default().profiles["local-fast"].clone(),
        project_name: "my-app".into(),
    };

    // Single-runner model: every phase resolves the profile's one runner.
    let router = PhaseRouter::from_config(&cfg).expect("router");
    for phase in [
        PhaseKind::Plan,
        PhaseKind::Step,
        PhaseKind::Triage,
        PhaseKind::Handoff,
        PhaseKind::Complete,
    ] {
        assert_eq!(router.for_phase(phase).name(), "native:local", "{phase:?}");
    }
}

#[test]
fn rejects_unknown_provider_in_profile() {
    let mut cfg = ResolvedConfig {
        global: Config::default(),
        project: ProjectConfig::default(),
        active_workflow_name: None,
        active_workflow: None,
        active_profile_name: "local-fast".into(),
        active_profile: Config::default().profiles["local-fast"].clone(),
        project_name: "my-app".into(),
    };
    cfg.active_profile.runner = Some("native:missing".into());

    let err = PhaseRouter::from_config(&cfg)
        .err()
        .expect("must fail on unknown provider");
    assert!(matches!(err, FlowError::Config(m) if m.contains("missing")));
}

#[test]
fn routes_agy_profile_to_agy_cli_adapter() {
    let global = Config::default();
    let cfg = ResolvedConfig {
        active_workflow_name: None,
        active_workflow: None,
        active_profile_name: "agy".into(),
        active_profile: global.profiles["agy"].clone(),
        global,
        project: ProjectConfig::default(),
        project_name: "my-app".into(),
    };

    let router = PhaseRouter::from_config(&cfg).expect("agy router");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "agy");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "agy");
}

#[test]
fn routes_opencode_and_inline_model_specs() {
    let global = Config::default();
    let mut profile = global.profiles["local-fast"].clone();
    profile.runner = Some("opencode@ollama/qwen3:32b".into());
    profile.model = Some("fallback-model".into());

    let cfg = ResolvedConfig {
        active_workflow_name: None,
        active_workflow: None,
        active_profile_name: "custom".into(),
        active_profile: profile,
        global,
        project: ProjectConfig::default(),
        project_name: "my-app".into(),
    };

    let router = PhaseRouter::from_config(&cfg).expect("custom router");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "opencode");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "opencode");
}

#[test]
fn routes_hybrid_workflow_across_distinct_profiles() {
    let global = Config::default();
    let hybrid = global.workflows["hybrid"].clone();
    let cfg = ResolvedConfig {
        active_workflow_name: Some("hybrid".into()),
        active_workflow: Some(hybrid),
        active_profile_name: "local-fast".into(),
        active_profile: global.profiles["local-fast"].clone(),
        global,
        project: ProjectConfig::default(),
        project_name: "my-app".into(),
    };

    let router = PhaseRouter::from_config(&cfg).expect("hybrid router");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "agy");
    // All other phases map to `local-fast`, whose single runner is `native:local`.
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Triage).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Handoff).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Complete).name(), "native:local");
}

#[test]
fn profile_override_under_workflow_replaces_workflow_routing() {
    let global = Config::default();
    let mut resolved = ResolvedConfig {
        active_workflow_name: Some("hybrid".into()),
        active_workflow: Some(global.workflows["hybrid"].clone()),
        active_profile_name: "local-fast".into(),
        active_profile: global.profiles["local-fast"].clone(),
        global,
        project: ProjectConfig::default(),
        project_name: "my-app".into(),
    };

    pi_flow::config::apply_profile_override(&mut resolved, Some("local-fast".into()))
        .expect("override");

    assert!(resolved.active_workflow.is_none());
    assert!(resolved.active_workflow_name.is_none());
    assert_eq!(resolved.project.workflow, None);
    assert_eq!(resolved.project.profile.as_deref(), Some("local-fast"));

    // Router now follows the overridden profile only (hybrid plan was agy).
    let router = PhaseRouter::from_config(&resolved).expect("router after override");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "native:local");
}

#[test]
fn native_runner_receives_project_turn_cap_and_engine_check_stays_aligned() {
    let mut project = ProjectConfig::default();
    assert_eq!(
        pi_flow::config::effective_max_turns_per_step(&project),
        pi_flow::runners::native::DEFAULT_MAX_TOOL_TURNS
    );

    // Below default: project cap wins.
    project.max_turns_per_step = Some(7);
    assert_eq!(pi_flow::config::effective_max_turns_per_step(&project), 7);

    // Above the safety cap: clamped so runner stop and handoff stop stay aligned.
    project.max_turns_per_step = Some(usize::MAX);
    assert_eq!(
        pi_flow::config::effective_max_turns_per_step(&project),
        pi_flow::runners::native::MAX_TOOL_TURNS_SAFETY_CAP
    );

    // Router construction with an explicit project cap still resolves native runners.
    project.max_turns_per_step = Some(30);
    let cfg = ResolvedConfig {
        global: Config::default(),
        project,
        active_workflow_name: None,
        active_workflow: None,
        active_profile_name: "local-fast".into(),
        active_profile: Config::default().profiles["local-fast"].clone(),
        project_name: "my-app".into(),
    };
    let router = PhaseRouter::from_config(&cfg).expect("router with turn cap");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "native:local");
}

#[test]
fn cli_workflow_override_routes_all_phases_to_workflow_profiles() {
    // CLI `--workflow` (apply_workflow_override) beats the file-configured
    // profile and routes every phase through the workflow's per-phase mapping.
    let mut resolved = ResolvedConfig {
        global: Config::default(),
        project: ProjectConfig::default(),
        active_workflow_name: None,
        active_workflow: None,
        active_profile_name: "local-fast".into(),
        active_profile: Config::default().profiles["local-fast"].clone(),
        project_name: "my-app".into(),
    };

    pi_flow::config::apply_workflow_override(&mut resolved, Some("agy".into()))
        .expect("cli workflow override");

    // Default `agy` workflow: plan..handoff -> agy, complete -> local-fast.
    let router = PhaseRouter::from_config(&resolved).expect("router after workflow override");
    for phase in [
        PhaseKind::Plan,
        PhaseKind::Step,
        PhaseKind::Triage,
        PhaseKind::Handoff,
    ] {
        assert_eq!(router.for_phase(phase).name(), "agy", "{phase:?}");
    }
    assert_eq!(router.for_phase(PhaseKind::Complete).name(), "native:local");
    assert_eq!(resolved.project.workflow.as_deref(), Some("agy"));
    assert_eq!(resolved.active_profile_name, "agy");

    // Unknown workflow on the CLI override fails clearly.
    let err = pi_flow::config::apply_workflow_override(&mut resolved, Some("nope".into()))
        .expect_err("unknown workflow");
    assert!(err.to_string().contains("nope"));
}

#[test]
fn cli_phase_profile_overrides_route_plan_and_step_independently() {
    // `--plan-profile` / `--step-profile` rewire single phases of an active
    // workflow without touching the routing of the remaining phases.
    let global = Config::default();
    let mut resolved = ResolvedConfig {
        active_workflow_name: Some("hybrid".into()),
        active_workflow: Some(global.workflows["hybrid"].clone()),
        active_profile_name: "local-fast".into(),
        active_profile: global.profiles["local-fast"].clone(),
        global,
        project: ProjectConfig::default(),
        project_name: "my-app".into(),
    };

    // Baseline hybrid: plan -> agy, all others -> local-fast.
    let router = PhaseRouter::from_config(&resolved).expect("hybrid router");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "agy");

    // `--plan-profile local-fast` rewires only the plan phase.
    pi_flow::config::apply_phase_profile_overrides(
        &mut resolved,
        Some("local-fast".into()),
        None,
    )
    .expect("plan profile override");
    let router = PhaseRouter::from_config(&resolved).expect("router after plan override");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "native:local");

    // Fresh hybrid: `--step-profile agy` rewires the step phase only.
    let global = Config::default();
    let mut resolved = ResolvedConfig {
        active_workflow_name: Some("hybrid".into()),
        active_workflow: Some(global.workflows["hybrid"].clone()),
        active_profile_name: "local-fast".into(),
        active_profile: global.profiles["local-fast"].clone(),
        global,
        project: ProjectConfig::default(),
        project_name: "my-app".into(),
    };
    pi_flow::config::apply_phase_profile_overrides(&mut resolved, None, Some("agy".into()))
        .expect("step profile override");

    let router = PhaseRouter::from_config(&resolved).expect("router after step override");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "agy");
    // Step now follows the agy profile.
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "agy");
    // Triage/Handoff/Complete keep their own workflow mappings (local-fast).
    assert_eq!(router.for_phase(PhaseKind::Triage).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Handoff).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Complete).name(), "native:local");
}

#[test]
fn cli_phase_profile_overrides_without_workflow_route_plan_and_step_independently() {
    let mut global = Config::default();
    let mut opencode_profile = global.profiles["local-fast"].clone();
    opencode_profile.runner = Some("opencode".into());
    global
        .profiles
        .insert("opencode-step".into(), opencode_profile);

    let mut resolved = ResolvedConfig {
        active_workflow_name: None,
        active_workflow: None,
        active_profile_name: "local-fast".into(),
        active_profile: global.profiles["local-fast"].clone(),
        global,
        project: ProjectConfig::default(),
        project_name: "my-app".into(),
    };

    pi_flow::config::apply_phase_profile_overrides(
        &mut resolved,
        Some("agy".into()),
        Some("opencode-step".into()),
    )
    .expect("phase profile overrides without active workflow");

    let router = PhaseRouter::from_config(&resolved).expect("router after phase overrides");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "agy");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "opencode");
    assert_eq!(router.for_phase(PhaseKind::Triage).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Handoff).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Complete).name(), "native:local");
}
