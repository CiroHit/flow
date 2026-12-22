use std::fs;
use std::os::unix::fs::PermissionsExt;

use axum::http::StatusCode;
use axum::routing::get;
use axum::Router;
use pi_flow::config::ProjectConfig;
use pi_flow::error::FlowError;
use pi_flow::integrations::cato::{CatoGate, CatoStatus};
use pi_flow::integrations::deploy::{execute_complete_pipeline, poll_health_url};
use pi_flow::integrations::git::{current_branch, ensure_workflow_branch};
use std::process::Command;
use tempfile::tempdir;
use tokio::net::TcpListener;

#[tokio::test]
async fn verify_gate_failure_aborts_before_deploy() {
    let dir = tempdir().expect("tempdir");
    let marker = dir.path().join("deployed.marker");
    let mut project = ProjectConfig::default();
    project.verify.gate = Some("exit 1".into());
    project.deploy.cmd = Some(format!("touch {}", marker.display()));

    let cato = CatoGate {
        enabled: false,
        binary: "cato".into(),
        block_on_stale: false,
    };

    let err = execute_complete_pipeline(dir.path(), &project, &cato, None, false)
        .await
        .expect_err("gate failure must abort");
    assert!(matches!(err, FlowError::Integration("verify", _)));
    assert!(!marker.exists());
}

#[test]
fn cato_stale_blocks_only_when_configured() {
    let dir = tempdir().expect("tempdir");
    let mock_cato = dir.path().join("mock-cato.sh");
    fs::write(
        &mock_cato,
        "#!/usr/bin/env bash\necho 'docs stale'\nexit 2\n",
    )
    .expect("write");
    let mut perms = fs::metadata(&mock_cato).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&mock_cato, perms).expect("chmod");

    let warn_gate = CatoGate {
        enabled: true,
        binary: mock_cato.clone(),
        block_on_stale: false,
    };
    assert_eq!(
        warn_gate.check_freshness(dir.path()).expect("unconfigured"),
        CatoStatus::Disabled
    );

    fs::write(dir.path().join(".agent-config.json"), "{}").expect("write config");
    assert!(matches!(
        warn_gate.check_freshness(dir.path()).expect("warn"),
        CatoStatus::StaleWarn(_)
    ));

    let block_gate = CatoGate {
        enabled: true,
        binary: mock_cato,
        block_on_stale: true,
    };
    let err = block_gate
        .check_freshness(dir.path())
        .expect_err("must block");
    assert!(matches!(err, FlowError::Integration("cato", _)));
}

#[tokio::test]
async fn health_poll_succeeds_on_200_and_fails_on_500() {
    let app_ok = Router::new().route("/health", get(|| async { StatusCode::OK }));
    let l1 = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let a1 = l1.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(l1, app_ok).await;
    });
    poll_health_url(&format!("http://{a1}/health"), 1, 10)
        .await
        .expect("200 should pass");

    let app_err = Router::new().route(
        "/health",
        get(|| async { StatusCode::INTERNAL_SERVER_ERROR }),
    );
    let l2 = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let a2 = l2.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(l2, app_err).await;
    });
    let err = poll_health_url(&format!("http://{a2}/health"), 1, 10)
        .await
        .expect_err("500 must fail");
    assert!(matches!(err, FlowError::Integration("health", _)));
}

#[tokio::test]
async fn complete_pipeline_commits_and_merges_and_aborts_before_merge_on_verify_fail() {
    let dir = tempdir().expect("tempdir");
    assert!(Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["init", "-b", "main"])
        .status()
        .expect("git init")
        .success());
    assert!(Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["config", "user.email", "t@example.com"])
        .status()
        .expect("email")
        .success());
    assert!(Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["config", "user.name", "T"])
        .status()
        .expect("name")
        .success());
    fs::write(dir.path().join("README.md"), "base\n").expect("write");
    assert!(Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["add", "README.md"])
        .status()
        .expect("add")
        .success());
    assert!(Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args(["commit", "-m", "chore: base"])
        .status()
        .expect("commit")
        .success());

    let branch = ensure_workflow_branch(dir.path(), "Complete Test", "main", "flow/")
        .expect("branch")
        .expect("created");
    fs::write(dir.path().join("feature.txt"), "ok\n").expect("write feature");

    let cato = CatoGate {
        enabled: false,
        binary: "cato".into(),
        block_on_stale: false,
    };

    // Failing verify must abort before commit/merge and stay on workflow branch
    let mut bad_project = ProjectConfig::default();
    bad_project.verify.gate = Some("exit 1".into());
    bad_project.complete.steps = vec!["verify".into(), "commit".into(), "merge".into()];
    let err = execute_complete_pipeline(dir.path(), &bad_project, &cato, None, false)
        .await
        .expect_err("verify fail must abort");
    assert!(matches!(err, FlowError::Integration("verify", _)));
    assert_eq!(
        current_branch(dir.path()).expect("cur").as_deref(),
        Some(branch.as_str())
    );

    // Passing verify runs commit + merge into main
    let mut good_project = ProjectConfig::default();
    good_project.verify.gate = Some("true".into());
    good_project.complete.steps = vec!["verify".into(), "commit".into(), "merge".into()];
    execute_complete_pipeline(dir.path(), &good_project, &cato, None, false)
        .await
        .expect("complete should succeed");
    assert_eq!(
        current_branch(dir.path()).expect("main").as_deref(),
        Some("main")
    );
    assert!(dir.path().join("feature.txt").is_file());
}

fn init_repo_with_flow_branch(dir: &std::path::Path) -> String {
    for args in [
        vec!["init", "-b", "main"],
        vec!["config", "user.email", "t@example.com"],
        vec!["config", "user.name", "T"],
    ] {
        assert!(Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(&args)
            .status()
            .expect("git")
            .success());
    }
    fs::write(dir.join("README.md"), "base\n").expect("write");
    for args in [
        vec!["add", "README.md"],
        vec!["commit", "-m", "chore: base"],
    ] {
        assert!(Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(&args)
            .status()
            .expect("git")
            .success());
    }
    ensure_workflow_branch(dir, "Push Test", "main", "flow/")
        .expect("branch")
        .expect("created")
}

fn remote_refs(remote: &std::path::Path) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(remote)
        .args(["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        .output()
        .expect("for-each-ref");
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[tokio::test]
async fn push_step_pushes_current_flow_branch_when_merge_not_configured() {
    let dir = tempdir().expect("tempdir");
    let remote_dir = tempdir().expect("tempdir");
    assert!(Command::new("git")
        .arg("-C")
        .arg(remote_dir.path())
        .args(["init", "--bare", "-b", "main"])
        .status()
        .expect("bare init")
        .success());
    let branch = init_repo_with_flow_branch(dir.path());
    fs::write(dir.path().join("feature.txt"), "ok\n").expect("write");
    for args in [
        vec!["add", "feature.txt"],
        vec!["commit", "-m", "feat: feature"],
    ] {
        assert!(Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(&args)
            .status()
            .expect("git")
            .success());
    }
    assert!(Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args([
            "remote",
            "add",
            "origin",
            remote_dir.path().to_str().unwrap()
        ])
        .status()
        .expect("remote add")
        .success());

    let cato = CatoGate {
        enabled: false,
        binary: "cato".into(),
        block_on_stale: false,
    };
    let mut project = ProjectConfig::default();
    project.complete.steps = vec!["push".into()];
    execute_complete_pipeline(dir.path(), &project, &cato, None, true)
        .await
        .expect("push should succeed");
    assert!(remote_refs(remote_dir.path()).contains(branch.as_str()));
}

#[tokio::test]
async fn push_step_pushes_configured_branch_when_merge_configured() {
    let dir = tempdir().expect("tempdir");
    let remote_dir = tempdir().expect("tempdir");
    assert!(Command::new("git")
        .arg("-C")
        .arg(remote_dir.path())
        .args(["init", "--bare", "-b", "main"])
        .status()
        .expect("bare init")
        .success());
    let branch = init_repo_with_flow_branch(dir.path());
    fs::write(dir.path().join("feature.txt"), "ok\n").expect("write");
    for args in [
        vec!["add", "feature.txt"],
        vec!["commit", "-m", "feat: feature"],
    ] {
        assert!(Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(&args)
            .status()
            .expect("git")
            .success());
    }
    assert!(Command::new("git")
        .arg("-C")
        .arg(dir.path())
        .args([
            "remote",
            "add",
            "origin",
            remote_dir.path().to_str().unwrap()
        ])
        .status()
        .expect("remote add")
        .success());

    let cato = CatoGate {
        enabled: false,
        binary: "cato".into(),
        block_on_stale: false,
    };
    let mut project = ProjectConfig::default();
    project.complete.steps = vec!["merge".into(), "push".into()];
    execute_complete_pipeline(dir.path(), &project, &cato, None, true)
        .await
        .expect("merge+push should succeed");
    // merge switched us to main; the configured branch (main) is pushed
    let refs = remote_refs(remote_dir.path());
    assert!(refs.contains("main"));
    assert!(!refs.contains(branch.as_str()));
}

// --- T12: deploy.rs hardening tests (bounded timeout, output cap, error variants) ---

fn disabled_cato() -> CatoGate {
    CatoGate {
        enabled: false,
        binary: "cato".into(),
        block_on_stale: false,
    }
}

#[tokio::test]
async fn verify_gate_huge_stdout_is_capped_in_error() {
    let dir = tempdir().expect("tempdir");
    let mut project = ProjectConfig::default();
    // Emit ~1 MiB of stdout then fail; the bounded helper caps captured
    // output per stream, so the error message must stay far below 1 MiB.
    project.verify.gate =
        Some("head -c 1048576 /dev/zero | tr '\\0' 'x'; exit 1".to_string());

    let err = execute_complete_pipeline(dir.path(), &project, &disabled_cato(), None, false)
        .await
        .expect_err("gate must fail");
    match err {
        FlowError::Integration("verify", msg) => {
            assert!(
                msg.len() < 100_000,
                "stdout must be capped, got {} bytes", // bounded by 32 KiB cap + overhead
                msg.len()
            );
            assert!(msg.contains('x'), "capped stdout should be in the message");
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
}

#[tokio::test]
async fn deploy_failure_reports_deploy_error_variant() {
    let dir = tempdir().expect("tempdir");
    let mut project = ProjectConfig::default();
    project.deploy.cmd = Some("echo boom >&2; exit 7".to_string());

    let err = execute_complete_pipeline(dir.path(), &project, &disabled_cato(), None, false)
        .await
        .expect_err("deploy must fail");
    match err {
        FlowError::Integration("deploy", msg) => {
            assert!(msg.contains("exit 7"), "exit code missing: {msg}");
            assert!(msg.contains("boom"), "stderr missing: {msg}");
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
}

/// Under a paused tokio clock the bounded 120s timeout fires virtually in
/// ~0s, proving the timeout path kills a long-running command (real
/// `sleep 30`) and surfaces the runner timeout error instead of hanging.
#[tokio::test(start_paused = true)]
async fn timeout_kills_long_running_verify_gate() {
    let dir = tempdir().expect("tempdir");
    let marker = dir.path().join("killed.marker");
    let mut project = ProjectConfig::default();
    project.verify.gate = Some(format!("sleep 30; touch {}", marker.display()));

    // Under the paused clock the bounded 120s timeout fires virtually, so
    // this completes in ~0s of real time; the guard is only a safety net
    // against a hang (virtual-time guard, fires after the inner timeout).
    let guard = tokio::time::timeout(std::time::Duration::from_secs(200), async {
        execute_complete_pipeline(dir.path(), &project, &disabled_cato(), None, false).await
    })
    .await
    .expect("inner timeout must fire before the outer guard");

    match guard {
        Err(FlowError::Runner(msg)) => {
            assert!(msg.contains("timed out"), "unexpected timeout msg: {msg}");
        }
        other => panic!("expected Runner timeout error, got {other:?}"),
    }
    // The killed child must never have reached the `touch` step.
    assert!(!marker.exists(), "killed command must not continue");
}

/// A short multi-second command must complete normally under the bounded
/// helper (no spurious timeout/kill) using a real (unpaused) clock.
#[tokio::test]
async fn short_sleeping_verify_gate_completes_within_timeout() {
    let dir = tempdir().expect("tempdir");
    let marker = dir.path().join("done.marker");
    let mut project = ProjectConfig::default();
    project.verify.gate = Some(format!("sleep 2 && touch {}", marker.display()));

    // Gate passes and the default pipeline steps complete without issue.
    execute_complete_pipeline(dir.path(), &project, &disabled_cato(), None, false)
        .await
        .expect("pipeline should succeed");
    assert!(marker.exists(), "sleeping gate should have completed");
}
