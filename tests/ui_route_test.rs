use std::sync::Arc;

use pi_flow::daemon::{build_router, DaemonState};
use pi_flow::store::RunStore;
use tempfile::tempdir;
use tokio::net::TcpListener;

#[tokio::test]
async fn dashboard_route_serves_html_with_sse_and_controls() {
    let dir = tempdir().expect("tempdir");
    let store = RunStore::open(&dir.path().join("runs.db")).expect("open");
    let state = DaemonState::new(store, DaemonState::default_router_factory());
    let app = build_router(state);

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let res = reqwest::get(format!("http://{addr}/"))
        .await
        .expect("get /");
    assert_eq!(res.status().as_u16(), 200);
    let ct = res
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(ct.contains("text/html"));
    let body = res.text().await.expect("text");
    assert!(body.contains("EventSource"));
    assert!(body.contains("/approve"));
    assert!(body.contains("/cancel"));
    assert!(!body.contains("innerHTML"));
    let _ = Arc::strong_count(&Arc::new(()));
}
