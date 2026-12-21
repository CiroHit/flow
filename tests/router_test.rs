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

    let router = PhaseRouter::from_config(&cfg).expect("router");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "pi-dev");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "pi-dev");
    assert_eq!(router.for_phase(PhaseKind::Triage).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Handoff).name(), "native:local");
    assert_eq!(router.for_phase(PhaseKind::Complete).name(), "native:local");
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
    cfg.active_profile.handoff_runner = "native:missing".into();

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
    profile.plan_runner = "opencode@ollama/qwen3:32b".into();
    profile.step_runner = "agy@claude-opus-4-6".into();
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
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "agy");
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
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "pi-dev");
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
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "pi-dev");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "pi-dev");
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
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "pi-dev");
}
