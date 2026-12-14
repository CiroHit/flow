use std::fs;
use std::os::unix::fs::PermissionsExt;

use pi_flow::error::FlowError;
use pi_flow::runners::cli::GenericCliAdapter;
use pi_flow::runners::{PhaseKind, PhaseRequest, PhaseRunner, RunEvent};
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
                tools_allowlist: None,
                thinking: None,
                timeout_sec: 5,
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
                tools_allowlist: None,
                thinking: None,
                timeout_sec: 1,
            },
            tx2,
        )
        .await
        .expect_err("should timeout");
    assert!(matches!(err, FlowError::Runner(m) if m.contains("timed out")));
}
