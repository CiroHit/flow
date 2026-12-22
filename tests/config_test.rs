use std::fs;

use pi_flow::config::{
    apply_profile_override, effective_max_turns_per_step, init_project_config,
    load_resolved_config, max_prompt_tokens_for_phase, provider_for_phase, setup_global_config,
    timeout_sec_for_phase, upgrade_global_config, ContextConfig, HookMode,
};
use pi_flow::runners::PhaseKind;

#[test]
fn hooks_config_defaults_parsing_and_unknown_field_rejection() {
    let dir = tempdir().expect("tempdir");
    let global_path = dir.path().join("config.toml");
    fs::write(&global_path, "").expect("write global");

    // (a) When [hooks] is omitted, all hooks default to unconfigured (silent).
    fs::write(dir.path().join(".flow.toml"), "project = \"hooks\"\n").expect("write project");
    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("should load");
    assert_eq!(resolved.global.hooks, Default::default());
    for hook in [
        &resolved.global.hooks.pre_exec,
        &resolved.global.hooks.post_plan,
        &resolved.global.hooks.pre_complete,
        &resolved.global.hooks.memory_cmd,
    ] {
        assert!(!hook.is_configured(), "unconfigured hook must stay silent");
    }

    // (b) A configured [hooks] section is parsed with per-hook settings.
    fs::write(
        &global_path,
        r#"
[hooks.pre_exec]
command = "flow-policy check"
mode = "enforce"
timeout_sec = 5
max_output_bytes = 4096
fail_open = false

[hooks.post_plan]
command = "notify plan"
mode = "observe"

[hooks.pre_complete]
command = "echo done"

[hooks.memory_cmd]
command = "flow memory"
mode = "observe"
"#,
    )
    .expect("write global hooks");
    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("should load hooks");
    assert!(resolved.global.hooks.pre_exec.is_configured());
    assert_eq!(resolved.global.hooks.pre_exec.timeout_sec, 5);
    assert_eq!(resolved.global.hooks.pre_exec.max_output_bytes, 4096);
    assert!(!resolved.global.hooks.pre_exec.fail_open);
    assert_eq!(resolved.global.hooks.post_plan.mode, HookMode::Observe);
    assert_eq!(resolved.global.hooks.pre_exec.mode, HookMode::Enforce);

    // (c) Unknown fields inside [hooks.*] must fail with an actionable error.
    fs::write(
        &global_path,
        "[hooks.pre_exec]\ncommand = \"x\"\nbogus_field = true\n",
    )
    .expect("write bad hooks");
    let err = load_resolved_config(Some(&global_path), dir.path()).expect_err("must reject");
    assert!(matches!(err, FlowError::Config(_)));
    assert!(err.to_string().contains("bogus_field"), "got: {err}");
}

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
    fs::write(&valid_global, "").expect("write valid");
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
runner = "pi-dev"
max_skills_per_step = 2
max_files_per_step = 2
max_steps = 5
"#,
    )
    .expect("write global");

    fs::write(
        dir.path().join(".flow.toml"),
        r#"
project = "my-app"
profile = "custom"
pinned_skills = ["app-blueprint"]

[verify]
gate = "npm test"
"#,
    )
    .expect("write project");

    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("should load");
    assert_eq!(resolved.project_name, "my-app");
    assert_eq!(resolved.active_profile_name, "custom");
    assert_eq!(resolved.active_profile.max_steps, 5);
    assert_eq!(resolved.project.pinned_skills, vec!["app-blueprint"]);
    assert_eq!(resolved.project.verify.gate.as_deref(), Some("npm test"));
}

#[test]
fn context_config_rejects_unknown_fields_and_defaults_when_omitted() {
    let dir = tempdir().expect("tempdir");
    let global_path = dir.path().join("config.toml");
    fs::write(&global_path, "").expect("write global");

    // (a) Unknown field inside [context] must fail with FlowError::Config mentioning the key.
    fs::write(
        dir.path().join(".flow.toml"),
        "[context]\nsome_unknown_field = true\n",
    )
    .expect("write project");

    let err = load_resolved_config(Some(&global_path), dir.path()).expect_err("should fail");
    assert!(matches!(err, FlowError::Config(_)));
    assert!(err.to_string().contains("some_unknown_field"));

    // (b) When [context] is omitted, defaults are used.
    fs::write(dir.path().join(".flow.toml"), "project = \"defaults\"\n").expect("rewrite");
    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("should load");
    let defaults = ContextConfig::default();
    assert_eq!(resolved.project.context, defaults);
    assert_eq!(resolved.project.context.file, "CONTEXT.md");
    assert_eq!(resolved.project.context.adr_dir, "docs/adr");
    assert_eq!(resolved.project.context.max_lines, 100);
    assert_eq!(resolved.project.context.max_tokens, 2000);
    assert_eq!(resolved.project.context.max_rule_tokens, 400);
    assert!(resolved.project.context.rules.is_empty());
    assert_eq!(resolved.project.context.adr_template, None);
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
    assert_eq!(resolved.active_profile.step_thinking, "minimal");
    assert!(resolved.global.profiles.contains_key("agy"));
    assert_eq!(resolved.project.git.merge_strategy, "no-ff");
    assert_eq!(
        resolved.project.complete.steps,
        vec!["verify", "archive", "commit", "merge", "push", "deploy", "health"]
    );
}

#[test]
fn upgrade_global_config_preserves_custom_providers_and_profiles() {
    let dir = tempdir().expect("tempdir");
    let cfg_path = dir.path().join("flow").join("config.toml");
    fs::create_dir_all(cfg_path.parent().unwrap()).expect("mkdir");
    fs::write(
        &cfg_path,
        r#"
[providers.parmenide]
type = "openai-compat"
base_url = "http://192.168.1.106:8002/v1"
model = "unsloth/Qwen4-35B-A3B-GGUF:UD-Q4_K_M"
context_window = 131072
max_prompt_tokens = 28000

[profiles.local-fast]
runner = "pi-dev"
max_files_per_step = 3
"#,
    )
    .expect("write legacy config");

    let (_path, notes) = upgrade_global_config(&cfg_path).expect("upgrade");
    assert!(notes.iter().any(|n| n.contains("agy")));

    let resolved = load_resolved_config(Some(&cfg_path), dir.path()).expect("reload");
    assert!(resolved.global.providers.contains_key("parmenide"));
    assert_eq!(
        resolved.global.providers["parmenide"].base_url,
        "http://192.168.1.106:8002/v1"
    );
    assert!(resolved.global.profiles.contains_key("agy"));
    assert!(resolved.global.workflows.contains_key("local"));
    assert!(resolved.global.workflows.contains_key("hybrid"));
    assert!(resolved.global.workflows.contains_key("agy"));
    assert_eq!(resolved.active_profile_name, "local-fast");
}

#[test]
fn upgrade_global_config_rejects_legacy_sections_with_actionable_error() {
    let dir = tempdir().expect("tempdir");
    let cfg_path = dir.path().join("flow").join("config.toml");
    fs::create_dir_all(cfg_path.parent().unwrap()).expect("mkdir");

    for legacy in [
        "[harriet]\nenabled = true\n",
        "[integrations.picot]\nurl = \"http://x\"\n",
    ] {
        fs::write(&cfg_path, legacy).expect("write legacy config");
        let err = upgrade_global_config(&cfg_path).expect_err("legacy section must fail");
        let msg = err.to_string();
        assert!(matches!(err, FlowError::Config(_)));
        assert!(
            msg.contains("[hooks]"),
            "error should point to [hooks]: {msg}"
        );
        // File must be left untouched so no user settings are lost.
        assert_eq!(fs::read_to_string(&cfg_path).expect("read"), legacy);
    }
}

#[test]
fn complete_only_provider_does_not_override_plan_and_step_limits() {
    // Regression guard for the `used_provider` semantics: a provider configured
    // only for the `complete` phase (here `slow`) must never override the
    // timeout/prompt-token limits of phases served by other profiles.
    let dir = tempdir().expect("tempdir");
    let global_path = dir.path().join("config.toml");
    fs::write(
        &global_path,
        r#"
[providers.slow]
base_url = "http://slow:8000/v1"
model = "slow-model"
timeout_sec = 999
max_prompt_tokens = 99_999

[providers.fast]
base_url = "http://fast:8000/v1"
model = "fast-model"
timeout_sec = 42
max_prompt_tokens = 3_000

[profiles.plan-fast]
runner = "native:fast"

[profiles.step-fast]
runner = "native:fast"

[profiles.complete-slow]
runner = "native:slow"

[workflows.split]
plan = "plan-fast"
step = "step-fast"
triage = "step-fast"
handoff = "step-fast"
complete = "complete-slow"
"#,
    )
    .expect("write global");
    fs::write(
        dir.path().join(".flow.toml"),
        "project = \"split\"\nworkflow = \"split\"\n",
    )
    .expect("write project");

    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("load");
    assert!(resolved.active_workflow.is_some());

    // plan/step (and triage/handoff) resolve to the `fast` provider only.
    for phase in [
        PhaseKind::Plan,
        PhaseKind::Step,
        PhaseKind::Triage,
        PhaseKind::Handoff,
    ] {
        let provider = provider_for_phase(&resolved, phase).expect("phase provider");
        assert_eq!(
            provider.model, "fast-model",
            "phase {phase:?} must use fast"
        );
        assert_eq!(timeout_sec_for_phase(&resolved, phase), 42);
        assert_eq!(max_prompt_tokens_for_phase(&resolved, phase), 3_000);
    }

    // The `complete` phase keeps its own provider; it stays isolated.
    assert_eq!(
        provider_for_phase(&resolved, PhaseKind::Complete)
            .expect("complete provider")
            .model,
        "slow-model"
    );
    assert_eq!(timeout_sec_for_phase(&resolved, PhaseKind::Complete), 999);
    assert_eq!(
        max_prompt_tokens_for_phase(&resolved, PhaseKind::Complete),
        99_999
    );
}

#[test]
fn profile_override_under_workflow_clears_workflow_and_scopes_provider_limits() {
    let dir = tempdir().expect("tempdir");
    let global_path = dir.path().join("config.toml");
    fs::write(
        &global_path,
        r#"
[providers.slow]
base_url = "http://slow:8000/v1"
model = "slow-model"
timeout_sec = 600
max_prompt_tokens = 16000

[providers.fast]
base_url = "http://fast:8000/v1"
model = "fast-model"
timeout_sec = 60
max_prompt_tokens = 4000

[profiles.pi-plan]
runner = "native:slow"

[profiles.pi-step]
runner = "native:fast"

[workflows.hybrid]
plan = "pi-plan"
step = "pi-step"
triage = "pi-step"
handoff = "pi-step"
complete = "pi-step"
"#,
    )
    .expect("write global");
    fs::write(
        dir.path().join(".flow.toml"),
        "project = \"t\"\nworkflow = \"hybrid\"\n",
    )
    .expect("write project");

    let mut resolved = load_resolved_config(Some(&global_path), dir.path()).expect("load");
    assert!(resolved.active_workflow.is_some());

    // Workflow active: the plan phase is served by `native:slow` (pi-plan
    // profile), even though `fast` exists in the same config.
    assert_eq!(timeout_sec_for_phase(&resolved, PhaseKind::Plan), 600);
    assert_eq!(
        max_prompt_tokens_for_phase(&resolved, PhaseKind::Plan),
        16_000
    );

    // CLI profile override under an active workflow clears the workflow and
    // updates project fields so the banner reflects the real profile.
    apply_profile_override(&mut resolved, Some("pi-step".into())).expect("override");
    assert!(resolved.active_workflow.is_none());
    assert!(resolved.active_workflow_name.is_none());
    assert_eq!(resolved.active_profile_name, "pi-step");
    assert_eq!(resolved.project.workflow, None);
    assert_eq!(resolved.project.profile.as_deref(), Some("pi-step"));

    // Provider limits now come only from the single runner of the new profile.
    assert_eq!(timeout_sec_for_phase(&resolved, PhaseKind::Step), 60);
    assert_eq!(
        max_prompt_tokens_for_phase(&resolved, PhaseKind::Step),
        4_000
    );

    // Unknown profile still fails.
    let err =
        apply_profile_override(&mut resolved, Some("nope".into())).expect_err("unknown profile");
    assert!(err.to_string().contains("nope"));
}

#[test]
fn effective_max_turns_per_step_resolves_overrides_below_and_above_default() {
    let dir = tempdir().expect("tempdir");
    let global_path = dir.path().join("config.toml");
    fs::write(&global_path, "").expect("write global");

    // Below the default 25: the project override wins.
    fs::write(
        dir.path().join(".flow.toml"),
        "project = \"turns\"\nmax_turns_per_step = 2\n",
    )
    .expect("write project");
    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("load low cap");
    assert_eq!(resolved.project.max_turns_per_step, Some(2));
    assert_eq!(effective_max_turns_per_step(&resolved.project), 2);

    // Above the default 25: still honored (clamped only by the safety cap).
    fs::write(
        dir.path().join(".flow.toml"),
        "project = \"turns\"\nmax_turns_per_step = 30\n",
    )
    .expect("rewrite project");
    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("load high cap");
    assert_eq!(resolved.project.max_turns_per_step, Some(30));
    assert_eq!(effective_max_turns_per_step(&resolved.project), 30);

    // Omitted: falls back to the default 25.
    fs::write(dir.path().join(".flow.toml"), "project = \"turns\"\n").expect("rewrite project");
    let resolved = load_resolved_config(Some(&global_path), dir.path()).expect("load default");
    assert_eq!(resolved.project.max_turns_per_step, None);
    assert_eq!(effective_max_turns_per_step(&resolved.project), 25);
}
