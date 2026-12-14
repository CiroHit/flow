use std::fs;
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use pi_flow::error::FlowError;
use pi_flow::integrations::picot::{publish_analysis_to_picot, publish_plan_to_picot};
use serde_json::json;
use tempfile::tempdir;
use tokio::net::TcpListener;

#[derive(Clone)]
struct MockState {
    uploaded_bytes: Arc<Mutex<Vec<u8>>>,
    uploaded_tags: Arc<Mutex<String>>,
    tamper_version: bool,
}

async fn mock_import(
    State(state): State<MockState>,
    body: Bytes,
) -> (StatusCode, Json<serde_json::Value>) {
    let text = String::from_utf8_lossy(&body);
    if let (Some(start), Some(end)) = (text.find("<!doctype html>"), text.find("</html>")) {
        let html_end = end + "</html>\n".len();
        let slice = &text[start..html_end.min(text.len())];
        *state.uploaded_bytes.lock().expect("lock") = slice.as_bytes().to_vec();
    }
    if let Some(idx) = text.find("name=\"tags\"\r\n\r\n") {
        let rest = &text[idx + "name=\"tags\"\r\n\r\n".len()..];
        if let Some(end) = rest.find("\r\n") {
            *state.uploaded_tags.lock().expect("lock") = rest[..end].to_string();
        }
    }
    (
        StatusCode::OK,
        Json(json!({
            "documentId": "doc-123",
            "versionId": "ver-456",
            "duplicate": false
        })),
    )
}

async fn mock_version(State(state): State<MockState>, Path(_id): Path<String>) -> Vec<u8> {
    let mut bytes = state.uploaded_bytes.lock().expect("lock").clone();
    if state.tamper_version && !bytes.is_empty() {
        bytes[0] ^= 0xff;
    }
    bytes
}

async fn start_mock_picot(tamper_version: bool) -> (String, MockState) {
    let state = MockState {
        uploaded_bytes: Arc::new(Mutex::new(Vec::new())),
        uploaded_tags: Arc::new(Mutex::new(String::new())),
        tamper_version,
    };
    let app = Router::new()
        .route("/api/import", post(mock_import))
        .route("/api/version/{id}", get(mock_version))
        .with_state(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), state)
}

#[tokio::test]
async fn uploads_html_with_tags_and_verifies_sha256() {
    let dir = tempdir().expect("tempdir");
    fs::write(
        dir.path().join("PLAN.md"),
        "## Goal\nTest PicoT\n\n- [ ] **T1**: Do something | Files: `src/main.rs` | Verify: `cargo test`\n",
    )
    .expect("write plan");

    let (base_url, state) = start_mock_picot(false).await;
    let res = publish_plan_to_picot(dir.path(), &base_url, "sunflower")
        .await
        .expect("publish should succeed");

    assert_eq!(res.document_id, "doc-123");
    assert_eq!(res.version_id, "ver-456");
    assert_eq!(res.status, "imported");
    assert_eq!(res.tags, "sunflower, da leggere, plan");
    assert_eq!(
        state.uploaded_tags.lock().expect("lock").as_str(),
        "sunflower, da leggere, plan"
    );

    let html = String::from_utf8(state.uploaded_bytes.lock().expect("lock").clone()).expect("utf8");
    assert!(html.contains("<!doctype html>"));
    assert!(!html.contains("<script"));
}

#[tokio::test]
async fn fails_explicitly_on_sha256_mismatch() {
    let dir = tempdir().expect("tempdir");
    fs::write(dir.path().join("PLAN.md"), "- [ ] **T1**: Task\n").expect("write");

    let (base_url, _) = start_mock_picot(true).await;
    let err = publish_plan_to_picot(dir.path(), &base_url, "sunflower")
        .await
        .expect_err("should fail on hash mismatch");

    assert!(
        matches!(err, FlowError::Integration("picot", msg) if msg.contains("SHA-256 mismatch"))
    );
}

#[tokio::test]
async fn publish_analysis_uploads_escaped_html_with_analysis_tag() {
    let dir = tempdir().expect("tempdir");
    let (base_url, state) = start_mock_picot(false).await;

    let res = publish_analysis_to_picot(
        dir.path(),
        &base_url,
        "sunflower",
        "analizza <script>alert(1)</script> architettura",
        "# Report\n\n- **punto 1**\n- `flow \"test\"`\n\n1. primo step\n\n```bash\nflow \"ok\"\n```\n",
    )
    .await
    .expect("analysis publish should succeed");

    assert_eq!(res.tags, "sunflower, da leggere, analysis");
    assert_eq!(
        state.uploaded_tags.lock().expect("lock").as_str(),
        "sunflower, da leggere, analysis"
    );
    let html = String::from_utf8(state.uploaded_bytes.lock().expect("lock").clone()).expect("utf8");
    assert!(html.contains("<!doctype html>"));
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("<h1>Report</h1>"));
    assert!(html.contains("<li><strong>punto 1</strong></li>"));
    assert!(html.contains("<code>flow &quot;test&quot;</code>"));
    assert!(html.contains("<ol>\n  <li>primo step</li>\n</ol>"));
    assert!(html.contains("<pre><code>flow &quot;ok&quot;\n</code></pre>"));
}
