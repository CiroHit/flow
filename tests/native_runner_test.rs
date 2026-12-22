use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use pi_flow::config::ProviderConfig;
use pi_flow::error::FlowError;
use pi_flow::runners::native::NativeOpenAiRunner;
use pi_flow::runners::tools::{execute_tool, safe_resolve_path};
use pi_flow::runners::{PhaseKind, PhaseRequest, PhaseRunner, ToolAccess};
use serde_json::{json, Value};
use tempfile::tempdir;
use tokio::net::TcpListener;
use tokio::sync::mpsc;

#[derive(Clone)]
struct MockServerState {
    turn: Arc<AtomicUsize>,
    mode: MockMode,
    /// For `MockMode::BoundedToolLoop`: number of tool-call turns emitted
    /// before the final text response.
    loop_total: usize,
    last_body: Arc<tokio::sync::Mutex<Option<Value>>>,
}

#[derive(Clone, Copy)]
enum MockMode {
    Direct,
    ToolThenFinal,
    InfiniteLoop,
    DisallowedToolThenFinal,
    BoundedToolLoop,
}

async fn chat_completions(
    State(state): State<MockServerState>,
    Json(body): Json<Value>,
) -> Json<Value> {
    *state.last_body.lock().await = Some(body);
    let t = state.turn.fetch_add(1, Ordering::SeqCst);
    match state.mode {
        MockMode::Direct => Json(json!({
            "choices": [{
                "message": { "role": "assistant", "content": "Direct answer OK" }
            }]
        })),
        MockMode::ToolThenFinal => {
            if t == 0 {
                Json(json!({
                    "choices": [{
                        "message": {
                            "role": "assistant",
                            "content": "",
                            "tool_calls": [{
                                "id": "call_1",
                                "type": "function",
                                "function": { "name": "git_status", "arguments": "{}" }
                            }]
                        }
                    }]
                }))
            } else {
                Json(json!({
                    "choices": [{
                        "message": { "role": "assistant", "content": "Checked status OK" }
                    }]
                }))
            }
        }
        MockMode::DisallowedToolThenFinal => {
            if t == 0 {
                Json(json!({
                    "choices": [{
                        "message": {
                            "role": "assistant",
                            "content": "",
                            "tool_calls": [{
                                "id": "call_denied",
                                "type": "function",
                                "function": { "name": "write_file", "arguments": "{\"path\":\"PROGRESS.md\",\"content\":\"x\"}" }
                            }]
                        }
                    }]
                }))
            } else {
                Json(json!({
                    "choices": [{
                        "message": { "role": "assistant", "content": "Done without write" }
                    }]
                }))
            }
        }
        MockMode::InfiniteLoop => Json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [{
                        "id": "call_loop",
                        "type": "function",
                        "function": { "name": "list_files", "arguments": "{\"path\":\".\"}" }
                    }]
                }
            }]
        })),
        MockMode::BoundedToolLoop => {
            if t < state.loop_total {
                Json(json!({
                    "choices": [{
                        "message": {
                            "role": "assistant",
                            "content": "",
                            "tool_calls": [{
                                "id": "call_bounded",
                                "type": "function",
                                "function": { "name": "list_files", "arguments": "{\"path\":\".\"}" }
                            }]
                        }
                    }]
                }))
            } else {
                Json(json!({
                    "choices": [{
                        "message": { "role": "assistant", "content": "Bounded loop finished OK" }
                    }]
                }))
            }
        }
    }
}

async fn spawn_mock_openai(mode: MockMode) -> (String, Arc<tokio::sync::Mutex<Option<Value>>>) {
    let (url, state) = spawn_mock_openai_with_state(mode, 0).await;
    (url, state.last_body)
}

async fn spawn_mock_openai_with_state(
    mode: MockMode,
    loop_total: usize,
) -> (String, MockServerState) {
    let state = MockServerState {
        turn: Arc::new(AtomicUsize::new(0)),
        mode,
        loop_total,
        last_body: Arc::new(tokio::sync::Mutex::new(None)),
    };
    let app = Router::new()
        .route("/chat/completions", post(chat_completions))
        .with_state(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), state)
}

#[tokio::test]
async fn native_runner_direct_response_and_tool_loop_and_max_turns() {
    let dir = tempdir().expect("tempdir");

    // 1. Direct response
    let (url1, _cap1) = spawn_mock_openai(MockMode::Direct).await;
    let mut cfg1 = ProviderConfig::default_local();
    cfg1.base_url = url1;
    let runner1 = NativeOpenAiRunner::new("native:mock", cfg1);
    let (tx1, _rx1) = mpsc::channel(16);
    let res1 = runner1
        .run(
            PhaseRequest {
                phase: PhaseKind::Handoff,
                prompt: "summarize".into(),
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
            tx1,
        )
        .await
        .expect("direct should succeed");
    assert_eq!(res1.output_text, "Direct answer OK");

    // 2. Tool call -> second turn -> final
    let (url2, _cap2) = spawn_mock_openai(MockMode::ToolThenFinal).await;
    let mut cfg2 = ProviderConfig::default_local();
    cfg2.base_url = url2;
    let runner2 = NativeOpenAiRunner::new("native:mock", cfg2);
    let (tx2, _rx2) = mpsc::channel(16);
    let res2 = runner2
        .run(
            PhaseRequest {
                phase: PhaseKind::Triage,
                prompt: "check".into(),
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
            tx2,
        )
        .await
        .expect("tool loop should succeed");
    assert_eq!(res2.output_text, "Checked status OK");

    // 3. Infinite loop stops at max_tool_turns
    let (url3, _cap3) = spawn_mock_openai(MockMode::InfiniteLoop).await;
    let mut cfg3 = ProviderConfig::default_local();
    cfg3.base_url = url3;
    let mut runner3 = NativeOpenAiRunner::new("native:mock", cfg3);
    runner3.max_tool_turns = 2;
    let (tx3, _rx3) = mpsc::channel(16);
    let err3 = runner3
        .run(
            PhaseRequest {
                phase: PhaseKind::Step,
                prompt: "loop".into(),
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
            tx3,
        )
        .await
        .expect_err("should hit max_tool_turns");
    assert!(matches!(err3, FlowError::Runner(m) if m.contains("max_tool_turns")));
}

#[tokio::test]
async fn allowlist_filters_advertised_tools_and_blocks_dispatch() {
    let dir = tempdir().expect("tempdir");
    let (url, cap) = spawn_mock_openai(MockMode::DisallowedToolThenFinal).await;
    let mut cfg = ProviderConfig::default_local();
    cfg.base_url = url;
    let runner = NativeOpenAiRunner::new("native:mock", cfg);
    let (tx, _rx) = mpsc::channel(16);
    let res = runner
        .run(
            PhaseRequest {
                phase: PhaseKind::Step,
                prompt: "go".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::ReadOnly,
                thinking: None,
                timeout_sec: 5,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("allowlisted run should succeed");
    assert_eq!(res.output_text, "Done without write");

    // Disallowed tool must not have been executed.
    assert!(!dir.path().join("PROGRESS.md").exists());

    // Disallowed tool must not have been advertised in the request body.
    let body = cap.lock().await.clone().expect("request captured");
    let tools = body
        .get("tools")
        .and_then(Value::as_array)
        .expect("tools array");
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t.pointer("/function/name").and_then(Value::as_str))
        .collect();
    assert!(
        names.contains(&"read_file"),
        "read_file should be advertised"
    );
    assert!(
        !names.contains(&"write_file"),
        "write_file must not be advertised when not allowlisted"
    );
}

#[tokio::test]
async fn bounded_cap_via_with_max_turns_stops_infinite_loop() {
    let dir = tempdir().expect("tempdir");
    let (url, _body) = spawn_mock_openai(MockMode::InfiniteLoop).await;
    let mut cfg = ProviderConfig::default_local();
    cfg.base_url = url;
    // Low cap (< 25) applied through the additive builder API.
    let runner = NativeOpenAiRunner::new("native:mock", cfg).with_max_turns(Some(2));
    let (tx, _rx) = mpsc::channel(16);
    let err = runner
        .run(
            PhaseRequest {
                phase: PhaseKind::Step,
                prompt: "loop".into(),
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
        .expect_err("cap of 2 must stop the infinite tool loop");
    assert!(matches!(err, FlowError::Runner(m) if m.contains("max_tool_turns")));
}

#[tokio::test]
async fn request_max_turns_overrides_runner_default() {
    let dir = tempdir().expect("tempdir");

    // 1. Low per-request cap stops an InfiniteLoop even with a high runner cap.
    let (url1, _body1) = spawn_mock_openai(MockMode::InfiniteLoop).await;
    let mut cfg1 = ProviderConfig::default_local();
    cfg1.base_url = url1;
    let runner1 = NativeOpenAiRunner::new("native:mock", cfg1).with_max_turns(Some(30));
    let (tx1, _rx1) = mpsc::channel(16);
    let err1 = runner1
        .run(
            PhaseRequest {
                phase: PhaseKind::Step,
                prompt: "loop".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 15,
                max_turns: Some(2),
            },
            tx1,
        )
        .await
        .expect_err("per-request cap of 2 must stop the infinite tool loop");
    assert!(
        matches!(&err1, FlowError::Runner(m) if m.contains("max_tool_turns (2)")),
        "error must report the per-request cap, got: {err1:?}"
    );

    // 2. max_turns: None falls back to the runner's max_tool_turns: a run
    // with 3 tool-call turns exceeds the default runner cap of 2 and errors.
    let (url2, state2) = spawn_mock_openai_with_state(MockMode::BoundedToolLoop, 3).await;
    let mut cfg2 = ProviderConfig::default_local();
    cfg2.base_url = url2;
    let mut runner2 = NativeOpenAiRunner::new("native:mock", cfg2);
    runner2.max_tool_turns = 2;
    let (tx2, _rx2) = mpsc::channel(16);
    let err2 = runner2
        .run(
            PhaseRequest {
                phase: PhaseKind::Step,
                prompt: "bounded".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 15,
                max_turns: None,
            },
            tx2,
        )
        .await
        .expect_err("max_turns None must fall back to max_tool_turns");
    assert!(
        matches!(&err2, FlowError::Runner(m) if m.contains("max_tool_turns (2)")),
        "fallback error must report max_tool_turns, got: {err2:?}"
    );
    // The runner cap was actually used: exactly 2 mock turns were served.
    assert_eq!(state2.turn.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn high_cap_via_with_max_turns_allows_more_than_25_tool_loop_turns() {
    let dir = tempdir().expect("tempdir");
    // Mock emits 27 tool-call turns (> 25 default cap) then a final text.
    let loop_turns = 27usize;
    let (url, state) = spawn_mock_openai_with_state(MockMode::BoundedToolLoop, loop_turns).await;
    let mut cfg = ProviderConfig::default_local();
    cfg.base_url = url;
    let runner = NativeOpenAiRunner::new("native:mock", cfg).with_max_turns(Some(30));
    let (tx, mut rx) = mpsc::channel(16);
    // Drain events so sends never block once the buffer fills over 27+ turns.
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let res = runner
        .run(
            PhaseRequest {
                phase: PhaseKind::Step,
                prompt: "many turns".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 15,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("cap of 30 must allow > 25 tool-loop turns");
    assert_eq!(res.output_text, "Bounded loop finished OK");
    // The server saw every tool turn plus the final response: > 25 turns.
    assert!(
        state.turn.load(Ordering::SeqCst) > 25,
        "expected more than 25 mock turns, got {}",
        state.turn.load(Ordering::SeqCst)
    );
}

#[test]
fn tool_allowed_respects_tool_access_contract() {
    use pi_flow::runners::native::{filter_tool_definitions, tool_allowed};

    // Full access allows everything
    assert!(tool_allowed(ToolAccess::Full, "anything"));
    assert!(tool_allowed(ToolAccess::Full, "write_file"));
    assert!(tool_allowed(ToolAccess::Full, "run_cmd"));

    // ReadOnly access only allows read-only tools
    assert!(tool_allowed(ToolAccess::ReadOnly, "read_file"));
    assert!(tool_allowed(ToolAccess::ReadOnly, "list_files"));
    assert!(tool_allowed(ToolAccess::ReadOnly, "git_status"));
    assert!(tool_allowed(ToolAccess::ReadOnly, "git_diff"));
    assert!(!tool_allowed(ToolAccess::ReadOnly, "write_file"));
    assert!(!tool_allowed(ToolAccess::ReadOnly, "append_file"));
    assert!(!tool_allowed(ToolAccess::ReadOnly, "run_cmd"));

    let defs = json!([
        { "type": "function", "function": { "name": "read_file" } },
        { "type": "function", "function": { "name": "write_file" } }
    ]);
    let filtered = filter_tool_definitions(defs.clone(), ToolAccess::Full);
    assert_eq!(filtered, defs);
    let filtered = filter_tool_definitions(defs, ToolAccess::ReadOnly);
    let names: Vec<&str> = filtered
        .as_array()
        .expect("array")
        .iter()
        .filter_map(|t| t.pointer("/function/name").and_then(Value::as_str))
        .collect();
    assert_eq!(names, vec!["read_file"]);
}

#[test]
fn rejects_path_traversal_outside_repo() {
    let dir = tempdir().expect("tempdir");
    let err = safe_resolve_path(dir.path(), "../../etc/passwd").expect_err("must reject");
    assert!(matches!(err, FlowError::PolicyDenied(_)));
}

#[test]
fn write_and_append_file_tools_work_and_block_traversal() {
    let dir = tempdir().expect("tempdir");
    let w = execute_tool(
        dir.path(),
        "write_file",
        &json!({"path": "PROGRESS.md", "content": "line1\n"}),
    )
    .expect("write");
    assert!(w.contains("wrote"));
    let a = execute_tool(
        dir.path(),
        "append_file",
        &json!({"path": "PROGRESS.md", "content": "line2\n"}),
    )
    .expect("append");
    assert!(a.contains("appended"));
    let content = std::fs::read_to_string(dir.path().join("PROGRESS.md")).expect("read");
    assert_eq!(content, "line1\nline2\n");

    let err = execute_tool(
        dir.path(),
        "write_file",
        &json!({"path": "../escape.txt", "content": "bad"}),
    )
    .expect_err("must reject traversal");
    assert!(matches!(err, FlowError::PolicyDenied(_)));
}
