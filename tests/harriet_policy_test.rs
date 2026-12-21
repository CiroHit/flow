use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use pi_flow::engine::run_step_verify;
use pi_flow::error::FlowError;
use pi_flow::policy::harriet::{HarrietPolicyGate, PolicyMode, PolicyOutcome};
use pi_flow::runners::tools::execute_tool_blocking;
use serde_json::json;
use tempfile::tempdir;

fn make_mock_harriet(dir: &std::path::Path, script_body: &str) -> PathBuf {
    let p = dir.join("mock-harriet.sh");
    fs::write(&p, format!("#!/usr/bin/env bash\n{script_body}\n")).expect("write");
    let mut perms = fs::metadata(&p).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&p, perms).expect("chmod");
    p
}

#[test]
fn harriet_gate_handles_allow_deny_rewrite_observe_and_missing_binary() {
    let dir = tempdir().expect("tempdir");

    // 1. allow
    let allow_bin = make_mock_harriet(dir.path(), r#"echo '{"decision":"allow"}'"#);
    let gate_allow = HarrietPolicyGate {
        enabled: true,
        binary: allow_bin,
        mode: PolicyMode::Enforce,
    };
    assert_eq!(
        gate_allow.evaluate_bash(dir.path(), "ls").expect("eval"),
        PolicyOutcome::Allow
    );

    // 2. deny in enforce vs observe
    let deny_bin = make_mock_harriet(
        dir.path(),
        r#"echo '{"decision":"deny","reason":"force push forbidden"}'"#,
    );
    let gate_deny = HarrietPolicyGate {
        enabled: true,
        binary: deny_bin.clone(),
        mode: PolicyMode::Enforce,
    };
    let err = gate_deny
        .enforce_bash(dir.path(), "git push --force")
        .expect_err("must deny");
    assert!(matches!(err, FlowError::PolicyDenied(m) if m.contains("force push forbidden")));

    let gate_observe = HarrietPolicyGate {
        enabled: true,
        binary: deny_bin,
        mode: PolicyMode::Observe,
    };
    assert_eq!(
        gate_observe
            .enforce_bash(dir.path(), "git push --force")
            .expect("observe allows"),
        "git push --force"
    );

    // 3. rewrite executed in run_cmd
    let rewrite_bin = make_mock_harriet(
        dir.path(),
        r#"echo '{"decision":"allow","updatedInput":{"command":"echo REWRITTEN_OK"}}'"#,
    );
    let gate_rewrite = HarrietPolicyGate {
        enabled: true,
        binary: rewrite_bin,
        mode: PolicyMode::Enforce,
    };
    let out = execute_tool_blocking(
        dir.path(),
        "run_cmd",
        &json!({"command": "echo ORIGINAL"}),
        Some(&gate_rewrite),
    )
    .expect("tool should execute rewritten cmd");
    assert!(out.contains("REWRITTEN_OK"));
    assert!(!out.contains("ORIGINAL"));

    // 4. missing binary fail-closed in enforce
    let gate_missing = HarrietPolicyGate {
        enabled: true,
        binary: dir.path().join("does-not-exist"),
        mode: PolicyMode::Enforce,
    };
    let err_missing = gate_missing
        .enforce_bash(dir.path(), "ls")
        .expect_err("fail-closed");
    assert!(matches!(err_missing, FlowError::PolicyDenied(_)));
}

#[tokio::test]
async fn verify_step_is_gated_by_harriet_policy_gate() {
    let dir = tempdir().expect("tempdir");

    // 1. Denied verify fails closed with a policy message.
    let deny_bin = make_mock_harriet(
        dir.path(),
        r#"echo '{"decision":"deny","reason":"verify forbidden"}'"#,
    );
    let gate = HarrietPolicyGate {
        enabled: true,
        binary: deny_bin,
        mode: PolicyMode::Enforce,
    };
    let (verified, err) = run_step_verify(dir.path(), "cargo test", Some(&gate)).await;
    assert!(!verified, "denied verify must not pass");
    assert!(err.contains("policy gate"), "got: {err}");
    assert!(err.contains("verify forbidden"), "got: {err}");

    // 2. Allowed verify runs the command normally.
    let allow_bin = make_mock_harriet(dir.path(), r#"echo '{"decision":"allow"}'"#);
    let gate_allow = HarrietPolicyGate {
        enabled: true,
        binary: allow_bin,
        mode: PolicyMode::Enforce,
    };
    let (verified, err) = run_step_verify(dir.path(), "echo VERIFY_OK", Some(&gate_allow)).await;
    assert!(verified, "allowed verify should run: {err}");
    assert!(err.is_empty());

    // 3. Rewritten verify command is what actually executes.
    let rewrite_bin = make_mock_harriet(
        dir.path(),
        r#"echo '{"decision":"allow","updatedInput":{"command":"echo REWRITTEN_VERIFY"}}'"#,
    );
    let gate_rewrite = HarrietPolicyGate {
        enabled: true,
        binary: rewrite_bin,
        mode: PolicyMode::Enforce,
    };
    // A failing original command must not matter: the rewrite is executed.
    let (verified, _) = run_step_verify(dir.path(), "exit 7", Some(&gate_rewrite)).await;
    assert!(verified, "rewritten verify should pass: ");
}
