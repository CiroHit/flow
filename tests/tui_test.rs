use std::fs;

use pi_flow::runners::RunEvent;
use pi_flow::ui::tui::{render_ui, TuiInputMode, TuiState, TuiViewMode};
use ratatui::backend::TestBackend;
use ratatui::Terminal;
use tempfile::tempdir;

#[test]
fn tui_renders_plan_tasks_logs_and_view_modes() {
    let dir = tempdir().expect("tempdir");
    fs::write(
        dir.path().join("PLAN.md"),
        "## Goal\nBuild TUI\n\n- [x] **T1**: Done item | Files: `src/a.rs` | Verify: `cargo test`\n- [ ] **T2**: Pending item | Files: `src/b.rs` | Verify: `cargo clippy`\n",
    )
    .expect("write plan");

    let mut state = TuiState::new(
        "sunflower".into(),
        "main".into(),
        "local-fast".into(),
        dir.path().to_path_buf(),
    );
    assert_eq!(state.tasks.len(), 2);
    assert_eq!(state.selected_task, 0);

    state.move_selection(1);
    assert_eq!(state.selected_task, 1);

    state.push_event(RunEvent::Thinking);
    state.push_event(RunEvent::ToolStart {
        tool: "read".into(),
        hint: Some("src/b.rs".into()),
    });
    state.push_event(RunEvent::TextDelta("All good".into()));

    let backend = TestBackend::new(100, 28);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal.draw(|f| render_ui(f, &state)).expect("draw");

    let buf_str: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(buf_str.contains("sunflower"));
    assert!(buf_str.contains("Pending item"));
    assert!(buf_str.contains("src/b.rs"));
    assert!(buf_str.contains("[thinking..."));
    assert!(buf_str.contains("All good"));

    // Verify Thinking alone advances log_scroll and renders immediately
    let mut thinking_only = TuiState::new(
        "sunflower".into(),
        "main".into(),
        "local-fast".into(),
        dir.path().to_path_buf(),
    );
    thinking_only.push_event(RunEvent::Thinking);
    let mut t2 = Terminal::new(TestBackend::new(80, 12)).expect("t2");
    t2.draw(|f| render_ui(f, &thinking_only)).expect("draw2");
    let buf2: String = t2
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(buf2.contains("[thinking..."));

    state.view_mode = TuiViewMode::History;
    state.input_mode = TuiInputMode::PlanGoalInput;
    state.goal_input = "New goal".into();
    terminal
        .draw(|f| render_ui(f, &state))
        .expect("draw history + input");
}
