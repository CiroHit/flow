use std::fs;
use std::os::unix::fs::PermissionsExt;

use flow::error::FlowError;
use flow::runners::pidev::PiDevAdapter;
use flow::runners::{PhaseKind, PhaseRequest, PhaseRunner, RunEvent, ToolAccess};
use tempfile::tempdir;
use tokio::sync::mpsc;

#[tokio::test]
async fn streams_ndjson_events_and_handles_non_json_lines() {
    let dir = tempdir().expect("tempdir");
    let script = dir.path().join("mock-pi.sh");
    let dir_path = dir.path().display().to_string();
    fs::write(
        &script,
        format!(
            r#"#!/usr/bin/env bash
echo '{{"type":"turn_start"}}'
echo '{{"type":"message_update","assistantMessageEvent":{{"type":"thinking_delta","delta":"..."}}}}'
echo '{{"type":"tool_execution_start","toolName":"read","args":{{"path":"{dir_path}/src/main.rs"}}}}'
echo '{{"type":"tool_execution_end","toolName":"read","isError":false}}'
echo 'plain debug line'
echo '{{"type":"message_update","assistantMessageEvent":{{"type":"text_delta","delta":"Hello "}}}}'
echo '{{"type":"message_update","assistantMessageEvent":{{"type":"text_delta","delta":"world"}}}}'
"#
        ),
    )
    .expect("write script");
    let mut perms = fs::metadata(&script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).expect("chmod");

    let adapter = PiDevAdapter::new(&script);
    let (tx, mut rx) = mpsc::channel(32);

    let res = adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt: "test".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 10,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("adapter should succeed");

    assert_eq!(res.exit_code, 0);
    assert_eq!(res.output_text, "Hello world");

    let mut events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        events.push(ev);
    }
    assert!(events.contains(&RunEvent::TurnStart));
    assert!(events.contains(&RunEvent::Thinking));
    assert!(events.contains(&RunEvent::ToolStart {
        tool: "read".into(),
        hint: Some("src/main.rs".into())
    }));
    assert!(events.contains(&RunEvent::ToolEnd {
        tool: "read".into(),
        is_error: false
    }));
    assert!(events.contains(&RunEvent::Info("plain debug line".into())));
}

#[tokio::test]
async fn propagates_nonzero_exit_code_and_error_event() {
    let dir = tempdir().expect("tempdir");
    let script = dir.path().join("mock-pi-fail.sh");
    fs::write(
        &script,
        r#"#!/usr/bin/env bash
echo '{"type":"error","message":"boom"}'
exit 7
"#,
    )
    .expect("write script");
    let mut perms = fs::metadata(&script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).expect("chmod");

    let adapter = PiDevAdapter::new(&script);
    let (tx, mut rx) = mpsc::channel(16);

    let err = adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Step,
                prompt: "test".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: false,
                disable_extensions: false,
                disable_mcp: false,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 10,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect_err("should fail");

    assert!(matches!(err, FlowError::Runner(msg) if msg.contains('7')));
    let mut saw_error = false;
    while let Ok(ev) = rx.try_recv() {
        if ev == RunEvent::Error("boom".into()) {
            saw_error = true;
        }
    }
    assert!(saw_error);
}

#[tokio::test]
async fn pidev_adapter_passes_tools_allowlist_flag() {
    let dir = tempdir().expect("tempdir");
    let args_file = dir.path().join("args.txt");
    let script = dir.path().join("pi-mock");
    fs::write(
        &script,
        format!(
            r#"#!/usr/bin/env bash
printf '%s\n' "$@" > "{}"
echo '{{"type":"agent_end","messages":[]}}'
"#,
            args_file.display()
        ),
    )
    .expect("write script");
    let mut perms = fs::metadata(&script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).expect("chmod");

    let adapter = PiDevAdapter::new(&script);
    let (tx, _rx) = mpsc::channel(16);

    adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt: "analyze".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: true,
                disable_extensions: true,
                disable_mcp: true,
                tool_access: ToolAccess::ReadOnly,
                thinking: Some("low".into()),
                timeout_sec: 10,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("should succeed");

    let recorded = fs::read_to_string(&args_file).expect("read args");
    let lines: Vec<&str> = recorded.lines().collect();
    let pos = lines
        .iter()
        .position(|&l| l == "--tools")
        .expect("--tools flag missing");
    assert_eq!(lines.get(pos + 1).copied(), Some("read"));
}

#[tokio::test]
async fn pidev_adapter_emits_single_normalized_usage_event() {
    let dir = tempdir().expect("tempdir");
    let script = dir.path().join("pi-usage-mock");
    fs::write(
        &script,
        r#"#!/usr/bin/env bash
echo '{"type":"message_end","usage":{"input":100,"output":10,"cacheRead":50}}'
echo '{"type":"turn_end","usage":{"input":100,"output":10,"cacheRead":50}}'
echo '{"type":"agent_end","usage":{"input":12400,"output":620,"cacheRead":9800,"thinkingTokens":210}}'
"#,
    )
    .expect("write script");
    let mut perms = fs::metadata(&script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).expect("chmod");

    let adapter = PiDevAdapter::new(&script);
    let (tx, mut rx) = mpsc::channel(16);

    adapter
        .run(
            PhaseRequest {
                phase: PhaseKind::Step,
                prompt: "test".into(),
                repo_dir: dir.path().to_path_buf(),
                skills_dir: None,
                disable_default_skills: true,
                disable_extensions: true,
                disable_mcp: true,
                tool_access: ToolAccess::Full,
                thinking: None,
                timeout_sec: 10,
                max_turns: None,
            },
            tx,
        )
        .await
        .expect("should succeed");

    let mut usage_events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        if matches!(ev, RunEvent::Usage { .. }) {
            usage_events.push(ev);
        }
    }
    // `message_end` usage is emitted normalized (prompt = input + cacheRead),
    // `turn_end` is ignored, and `agent_end` repeats the cumulative final
    // snapshot so it must not produce a second usage event (no double count).
    assert_eq!(
        usage_events,
        vec![RunEvent::Usage {
            prompt_tokens: 150,
            cached_tokens: 50,
            completion_tokens: 10,
            reasoning_tokens: 0,
        }]
    );
}

#[test]
fn preserves_full_command_hint_for_verify_matching() {
    use flow::runners::pidev::parse_ndjson_line_with_repo;
    use flow::ui::console::bash_matches_verify;

    let dir = tempdir().expect("tempdir");
    let long_cmd = "cargo test --test pidev_adapter_test --test native_runner_test -- --nocapture && cargo clippy --all-targets -- -D warnings && cargo fmt --check";
    assert!(long_cmd.len() > 120);

    let line = format!(
        r#"{{"type":"tool_execution_start","toolName":"bash","args":{{"command":"cd {} && {long_cmd}"}}}}"#,
        dir.path().display()
    );
    let ev = parse_ndjson_line_with_repo(&line, Some(dir.path())).expect("event");
    match ev {
        RunEvent::ToolStart { tool, hint } => {
            assert_eq!(tool, "bash");
            let hint = hint.expect("hint");
            assert_eq!(hint, long_cmd);
            assert!(bash_matches_verify(&hint, long_cmd));
        }
        other => panic!("unexpected event: {other:?}"),
    }
}
