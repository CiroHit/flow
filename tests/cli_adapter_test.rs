use std::fs;
use std::os::unix::fs::PermissionsExt;

use pi_flow::error::FlowError;
use pi_flow::runners::cli::GenericCliAdapter;
use pi_flow::runners::{PhaseKind, PhaseRequest, PhaseRunner, RunEvent, ToolAccess};
use tempfile::tempdir;
use tokio::sync::mpsc;

#[tokio::test]
async fn generic_cli_adapter_captures_output_and_errors_and_timeout() {
    let dir = tempdir().expect("tempdir");
    let ok_script = dir.path().join("mock-codex.sh");
    fs::write(
        &ok_script,
        "#!/usr/bin/env bash\necho \"ARG1=$1\"\necho \"ARG2=$2\"\necho \"warn stderr\" >&2\n",
    )
    .expect("write");
    let mut perms = fs::metadata(&ok_script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&ok_script, perms).expect("chmod");

    let mut adapter = GenericCliAdapter::codex();
    adapter.binary = ok_script;

    let (tx, mut rx) = mpsc::channel(16);
    let res = adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt: "hello-prompt".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 5,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("should succeed");

    assert!(res.output_text.contains("ARG1=exec"));
    assert!(res.output_text.contains("ARG2=hello-prompt"));

    let mut saw_err = false;
    while let Ok(ev) = rx.try_recv() {
        if ev == RunEvent::Error("warn stderr".into()) {
            saw_err = true;
        }
    }
    assert!(saw_err);

    // Timeout test
    let slow_script = dir.path().join("slow.sh");
    fs::write(&slow_script, "#!/usr/bin/env bash\nsleep 5\n").expect("write");
    let mut perms2 = fs::metadata(&slow_script).expect("meta").permissions();
    perms2.set_mode(0o755);
    fs::set_permissions(&slow_script, perms2).expect("chmod");

    let mut slow_adapter = GenericCliAdapter::opencode();
    slow_adapter.binary = slow_script;
    let (tx2, _rx2) = mpsc::channel(8);
    let err = slow_adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt: "x".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 1,
                max_turns: None,
            },
            tx2,
        )
        .await
        .expect_err("should timeout");
    assert!(matches!(err, FlowError::Runner(m) if m.contains("timed out")));
}

fn write_echo_script(dir: &std::path::Path) -> std::path::PathBuf {
    let script = dir.join("echo-args.sh");
    fs::write(
        &script,
        "#!/usr/bin/env bash\nfor a in \"$@\"; do echo \"ARG=$a\"; done\n",
    )
    .expect("write");
    let mut perms = fs::metadata(&script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).expect("chmod");
    script
}

#[tokio::test]
async fn generic_cli_adapter_omits_skip_permissions_in_readonly_allowlist_mode() {
    let dir = tempdir().expect("tempdir");
    let script = write_echo_script(dir.path());

    let mut adapter = GenericCliAdapter::agy();
    adapter.binary = script;

    let (tx, _rx) = mpsc::channel(16);
    let res = adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt: "readonly-prompt".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: true,
                disable_extensions: true,
                disable_mcp: true,
                tool_access: ToolAccess::ReadOnly,
                thinking: Some("low".into()),
                timeout_sec: 5,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("should succeed");

    assert!(res.output_text.contains("ARG=-p"));
    assert!(res.output_text.contains("ARG=readonly-prompt"));
    assert!(
        !res.output_text.contains("--dangerously-skip-permissions"),
        "read-only mode must not pass --dangerously-skip-permissions"
    );
}

#[tokio::test]
async fn generic_cli_adapter_skip_permissions_requires_explicit_opt_in() {
    let dir = tempdir().expect("tempdir");
    let script = write_echo_script(dir.path());

    // Default: opt-out — even in full-access mode the flag is never passed.
    let mut adapter = GenericCliAdapter::agy();
    adapter.binary = script.clone();

    let (tx, _rx) = mpsc::channel(16);
    let res = adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt: "full-prompt".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 5,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("should succeed");

    assert!(
        !res.output_text.contains("--dangerously-skip-permissions"),
        "skip-permissions must be opt-in, not default"
    );

    // Explicit opt-in: the flag is passed in full-access mode.
    let mut opt_in = GenericCliAdapter::agy().with_allow_skip_permissions(true);
    opt_in.binary = script;

    let (tx, _rx) = mpsc::channel(16);
    let res = opt_in
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt: "full-prompt".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 5,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("should succeed");

    assert!(res
        .output_text
        .contains("ARG=--dangerously-skip-permissions"));
}

#[tokio::test]
async fn generic_cli_adapter_reports_unsupported_params() {
    let dir = tempdir().expect("tempdir");
    let script = write_echo_script(dir.path());

    let mut adapter = GenericCliAdapter::agy();
    adapter.binary = script;

    let (tx, mut rx) = mpsc::channel(16);
    adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt: "p".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: Some(dir.path().to_path_buf()),
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: Some("low".into()),
                timeout_sec: 5,
                max_turns: Some(10),
            },
            tx,
        )
        .await
        .expect("should succeed");

    let mut saw_notice = false;
    while let Ok(ev) = rx.try_recv() {
        if let RunEvent::Info(msg) = ev {
            if msg.contains("max_turns") && msg.contains("skills_dir") && msg.contains("thinking") {
                saw_notice = true;
            }
        }
    }
    assert!(
        saw_notice,
        "unsupported params must be transparently reported"
    );
}
