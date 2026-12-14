use std::fs;

use pi_flow::config::{init_project_config, load_resolved_config, setup_global_config};
use pi_flow::error::FlowError;
use tempfile::tempdir;

#[test]
fn rejects_unknown_fields_in_global_and_project_toml() {
    let dir = tempdir().expect("tempdir");
    let global_path = dir.path().join("config.toml");
    fs::write(&global_path, "unknown_key = 123\n").expect("write global");

    let err = load_resolved_config(Some(&global_path), dir.path()).expect_err("should fail");
    assert!(matches!(err, FlowError::Config(_)));
    assert!(err.to_string().contains("unknown_key"));

    let valid_global = dir.path().join("valid.toml");
    fs::write(&valid_global, "[harriet]\nenabled = true\n").expect("write valid");
    fs::write(dir.path().join(".flow.toml"), "bogus = true\n").expect("write project");

    let err2 = load_resolved_config(Some(&valid_global), dir.path()).expect_err("should fail");
    assert!(matches!(err2, FlowError::Config(_)));
    assert!(err2.to_string().contains("bogus"));
}

#[test]
fn project_config_overrides_global_profile_and_settings() {
    let dir = tempdir().expect("tempdir");
    let global_path = dir.path().join("config.toml");
    fs::write(
        &global_path,
        r#"
[profiles.custom]
plan_runner = "pi-dev"
step_runner = "pi-dev"
triage_runner = "native:parmenide"
handoff_runner = "native:parmenide"
complete_runner = "native:parmenide"
max_skills_per_step = 2
max_files_per_step = 2
max_steps = 5
"#,
    )
    .expect("write global");

    fs::write(
        dir.path().join(".flow.toml"),
        r#"
project = "sunflower"
profile = "custom"
pinned_skills = ["sunflower-blueprint"]

[verify]
gate = "npm test"
"#,
    )
    .expect("write project");

    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("should load");
    assert_eq!(resolved.project_name, "sunflower");
    assert_eq!(resolved.active_profile_name, "custom");
    assert_eq!(resolved.active_profile.max_steps, 5);
    assert_eq!(resolved.project.pinned_skills, vec!["sunflower-blueprint"]);
    assert_eq!(resolved.project.verify.gate.as_deref(), Some("npm test"));
}

#[test]
fn init_project_config_is_idempotent_unless_forced() {
    let dir = tempdir().expect("tempdir");
    let path = init_project_config(dir.path(), false).expect("first init");
    assert!(path.is_file());
    assert!(path.ends_with(".flow.toml"));

    let err = init_project_config(dir.path(), false).expect_err("second init without force");
    assert!(matches!(err, FlowError::Usage(_)));

    let path2 = init_project_config(dir.path(), true).expect("forced init");
    assert_eq!(path, path2);
}

#[test]
fn setup_global_config_creates_valid_default_and_respects_force() {
    let dir = tempdir().expect("tempdir");
    let cfg_path = dir.path().join("flow").join("config.toml");

    let created = setup_global_config(&cfg_path, false).expect("first setup");
    assert!(created.is_file());
    assert!(dir.path().join("flow").join("prompts").is_dir());

    let err = setup_global_config(&cfg_path, false).expect_err("second setup without force");
    assert!(matches!(err, FlowError::Usage(_)));

    let created2 = setup_global_config(&cfg_path, true).expect("forced setup");
    assert_eq!(created, created2);

    let resolved = load_resolved_config(Some(&cfg_path), dir.path()).expect("should parse");
    assert_eq!(resolved.active_profile_name, "local-fast");
    assert!(!resolved.global.integrations.cato.enabled);
    assert!(resolved.global.integrations.memory.sapiens_url.is_empty());
    assert_eq!(resolved.active_profile.step_thinking, "minimal");
    assert!(resolved.global.profiles.contains_key("agy"));
    assert_eq!(resolved.project.git.merge_strategy, "no-ff");
    assert_eq!(
        resolved.project.complete.steps,
        vec!["verify", "commit", "merge", "push", "deploy", "health"]
    );
}
