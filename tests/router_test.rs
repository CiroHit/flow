use pi_flow::config::{Config, ProjectConfig, ResolvedConfig};
use pi_flow::engine::router::PhaseRouter;
use pi_flow::error::FlowError;
use pi_flow::runners::PhaseKind;

#[test]
fn routes_phases_to_configured_runners() {
    let cfg = ResolvedConfig {
        global: Config::default(),
        project: ProjectConfig::default(),
        active_profile_name: "local-fast".into(),
        active_profile: Config::default().profiles["local-fast"].clone(),
        project_name: "sunflower".into(),
    };

    let router = PhaseRouter::from_config(&cfg).expect("router");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "pi-dev");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "pi-dev");
    assert_eq!(
        router.for_phase(PhaseKind::Triage).name(),
        "native:parmenide"
    );
    assert_eq!(
        router.for_phase(PhaseKind::Handoff).name(),
        "native:parmenide"
    );
    assert_eq!(
        router.for_phase(PhaseKind::Complete).name(),
        "native:parmenide"
    );
}

#[test]
fn rejects_unknown_provider_in_profile() {
    let mut cfg = ResolvedConfig {
        global: Config::default(),
        project: ProjectConfig::default(),
        active_profile_name: "local-fast".into(),
        active_profile: Config::default().profiles["local-fast"].clone(),
        project_name: "sunflower".into(),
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
        active_profile_name: "agy".into(),
        active_profile: global.profiles["agy"].clone(),
        global,
        project: ProjectConfig::default(),
        project_name: "sunflower".into(),
    };

    let router = PhaseRouter::from_config(&cfg).expect("agy router");
    assert_eq!(router.for_phase(PhaseKind::Plan).name(), "agy");
    assert_eq!(router.for_phase(PhaseKind::Step).name(), "agy");
}
