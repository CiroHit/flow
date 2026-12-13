use std::fs;
use std::os::unix::fs::PermissionsExt;

use axum::routing::{get, post};
use axum::{Json, Router};
use pi_flow::integrations::memory::MemoryClient;
use serde_json::json;
use tempfile::tempdir;
use tokio::net::TcpListener;

async fn mock_memories() -> Json<serde_json::Value> {
    Json(json!({
        "memories": [
            { "summary": "Always use prisma generate before deploy" },
            { "summary": "Vinyl module uses Zod validation" }
        ]
    }))
}

#[tokio::test]
async fn fetches_ph_and_sapiens_with_char_budget_and_graceful_offline() {
    let dir = tempdir().expect("tempdir");
    let ph_script = dir.path().join("mock-ph.sh");
    let big_ph = "history_line\n".repeat(400);
    fs::write(
        &ph_script,
        format!("#!/usr/bin/env bash\nprintf '%s' '{big_ph}'\n"),
    )
    .expect("write mock ph");
    let mut perms = fs::metadata(&ph_script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&ph_script, perms).expect("chmod");

    let app = Router::new()
        .route("/api/memories", get(mock_memories))
        .route(
            "/api/memories",
            post(|| async { Json(json!({"ok": true})) }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = MemoryClient {
        ph_binary: ph_script,
        ph_enabled: true,
        sapiens_url: Some(format!("http://{addr}")),
        max_chars: 300,
        timeout_sec: 2,
    };

    let ctx = client
        .fetch_context("sunflower", "fix vinyl")
        .await
        .expect("should return context");
    assert!(ctx.chars().count() <= 300);
    assert!(ctx.contains("[ph]"));

    // Graceful degradation when offline
    let offline = MemoryClient {
        ph_binary: dir.path().join("missing-ph"),
        ph_enabled: true,
        sapiens_url: Some("http://127.0.0.1:9".into()),
        max_chars: 300,
        timeout_sec: 1,
    };
    assert!(offline.fetch_context("sunflower", "fix").await.is_none());
}
