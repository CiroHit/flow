use std::fs;
use std::os::unix::fs::PermissionsExt;

use axum::http::StatusCode;
use axum::routing::get;
use axum::Router;
use pi_flow::config::ProjectConfig;
use pi_flow::error::FlowError;
use pi_flow::integrations::cato::{CatoGate, CatoStatus};
use pi_flow::integrations::deploy::{execute_complete_pipeline, poll_health_url};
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
