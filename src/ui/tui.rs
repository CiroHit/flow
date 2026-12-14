use std::io::{self, Stdout};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::{Frame, Terminal};
use tokio::sync::mpsc;

use crate::config::{expand_tilde, ResolvedConfig};
use crate::context::packer::{pack_context, PackRequest};
use crate::context::skills::{
    default_skills_root, scan_skills_dir, select_skills, stage_selected_skills,
};
use crate::engine::plan::{PlanDocument, PlanTask};
use crate::engine::router::PhaseRouter;
use crate::error::FlowError;
use crate::integrations::cato::{CatoGate, CatoStatus};
use crate::integrations::deploy::{poll_health_url, run_deploy_cmd, run_git_push, run_verify_gate};
use crate::integrations::picot::{detect_git_branch, publish_plan_to_picot};
use crate::policy::harriet::HarrietPolicyGate;
use crate::prompts;
use crate::runners::{PhaseKind, PhaseRequest, RunEvent};
use crate::store::{RunRecord, RunStore};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuiViewMode {
    Tasks,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TuiInputMode {
    Normal,
    PlanGoalInput,
}

#[derive(Debug, Clone)]
pub enum TuiMsg {
    Runner(RunEvent),
    Status(String),
    RefreshPlan,
    Finished(Result<String, String>),
}

pub struct TuiState {
    pub project: String,
    pub branch: String,
    pub profile: String,
    pub repo_dir: PathBuf,
    pub tasks: Vec<PlanTask>,
    pub selected_task: usize,
    pub history: Vec<RunRecord>,
    pub view_mode: TuiViewMode,
    pub input_mode: TuiInputMode,
    pub goal_input: String,
    pub logs: Vec<String>,
    pub log_scroll: usize,
    pub auto_follow: bool,
    pub status: String,
    pub running: bool,
    thinking_active: bool,
    last_turn_at: Option<Instant>,
}

impl TuiState {
    pub fn new(project: String, branch: String, profile: String, repo_dir: PathBuf) -> Self {
        let mut s = Self {
            project,
            branch,
            profile,
            repo_dir,
            tasks: Vec::new(),
            selected_task: 0,
            history: Vec::new(),
            view_mode: TuiViewMode::Tasks,
            input_mode: TuiInputMode::Normal,
            goal_input: String::new(),
            logs: vec!["flow TUI pronta. Premi [p] Plan, [l] Loop, [s] Step, [c] Complete, [o] PicoT, [r] History, [q] Quit.".to_string()],
            log_scroll: 0,
            auto_follow: true,
            status: "Idle".to_string(),
            running: false,
            thinking_active: false,
            last_turn_at: None,
        };
        s.refresh_plan();
        s
    }

    pub fn refresh_plan(&mut self) {
        let plan_path = self.repo_dir.join("PLAN.md");
        if plan_path.is_file() {
            if let Ok(doc) = PlanDocument::from_file(&plan_path) {
                self.tasks = doc.tasks;
                if self.selected_task >= self.tasks.len() && !self.tasks.is_empty() {
                    self.selected_task = self.tasks.len() - 1;
                }
                return;
            }
        }
        self.tasks.clear();
        self.selected_task = 0;
    }

    pub fn refresh_history(&mut self, store: Option<&RunStore>) {
        if let Some(st) = store {
            if let Ok(runs) = st.list_runs(30) {
                self.history = runs;
            }
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.tasks.is_empty() {
            self.selected_task = 0;
            return;
        }
        let len = self.tasks.len() as isize;
        let next = (self.selected_task as isize + delta).clamp(0, len - 1);
        self.selected_task = next as usize;
    }

    pub fn scroll_logs(&mut self, delta: isize) {
        let max_scroll = self.logs.len().saturating_sub(1) as isize;
        let next = (self.log_scroll as isize + delta).clamp(0, max_scroll);
        self.log_scroll = next as usize;
        self.auto_follow = self.log_scroll >= max_scroll as usize;
    }

    pub fn push_log(&mut self, line: impl Into<String>) {
        self.thinking_active = false;
        self.logs.push(line.into());
        if self.auto_follow {
            self.log_scroll = self.logs.len().saturating_sub(1);
        }
    }

    pub fn push_event(&mut self, ev: RunEvent) {
        match ev {
            RunEvent::TurnStart => {
                let now = Instant::now();
                let prev = self.last_turn_at.map(|t| now.saturating_duration_since(t));
                self.last_turn_at = Some(now);
                self.push_log(crate::ui::format_turn_banner(prev));
            }
            RunEvent::Thinking => {
                if !self.thinking_active {
                    self.logs.push("[thinking...".to_string());
                    self.thinking_active = true;
                    if self.auto_follow {
                        self.log_scroll = self.logs.len().saturating_sub(1);
                    }
                } else if let Some(last) = self.logs.last_mut() {
                    if last.len() < 80 {
                        last.push('.');
                    }
                }
            }
            RunEvent::ToolStart { tool, hint } => {
                let msg = match hint {
                    Some(h) => format!("> [{tool}] ({h})"),
                    None => format!("> [{tool}]"),
                };
                self.push_log(msg);
            }
            RunEvent::ToolEnd { tool, is_error } => {
                if is_error {
                    self.push_log(format!("  ! [{tool}] error"));
                }
            }
            RunEvent::TextDelta(delta) => {
                self.thinking_active = false;
                for (idx, part) in delta.split('\n').enumerate() {
                    if idx == 0 {
                        if let Some(last) = self.logs.last_mut() {
                            if !last.starts_with("> [") && !last.starts_with("[thinking") {
                                last.push_str(part);
                                continue;
                            }
                        }
                    }
                    if !part.is_empty() || idx > 0 {
                        self.logs.push(part.to_string());
                    }
                }
                self.log_scroll = self.logs.len().saturating_sub(1);
            }
            RunEvent::Error(err) => self.push_log(format!("[error] {err}")),
            RunEvent::Info(info) => self.push_log(info),
        }
    }
}

pub fn render_ui(f: &mut Frame<'_>, state: &TuiState) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(if state.input_mode == TuiInputMode::PlanGoalInput {
                3
            } else {
                2
            }),
        ])
        .split(f.area());

    let done = state.tasks.iter().filter(|t| t.done).count();
    let total = state.tasks.len();
    let header_line = Line::from(vec![
        Span::styled(
            format!(" flow v{} ", env!("CARGO_PKG_VERSION")),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            "| {} ({}) | profile: {} | tasks: {done}/{total} | ",
            state.project, state.branch, state.profile
        )),
        Span::styled(
            &state.status,
            Style::default()
                .fg(if state.running {
                    Color::Yellow
                } else {
                    Color::Green
                })
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    let header = Paragraph::new(header_line)
        .block(Block::default().borders(Borders::ALL).title("Orchestrator"));
    f.render_widget(header, chunks[0]);

    let main_cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
        .split(chunks[1]);

    if state.view_mode == TuiViewMode::Tasks {
        let left_rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(5), Constraint::Length(5)])
            .split(main_cols[0]);

        let items: Vec<ListItem> = if state.tasks.is_empty() {
            vec![ListItem::new("Nessun PLAN.md (premi [p] per creare)")]
        } else {
            state
                .tasks
                .iter()
                .map(|t| {
                    let badge = if t.done { "[x]" } else { "[ ]" };
                    let id = t.id.as_deref().unwrap_or("");
                    let style = if t.done {
                        Style::default().fg(Color::Green)
                    } else {
                        Style::default().fg(Color::Yellow)
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{badge} {id} "), style),
                        Span::raw(&t.title),
                    ]))
                })
                .collect()
        };
        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title("PLAN.md"))
            .highlight_style(
                Style::default()
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            );
        let mut lstate = ListState::default();
        if !state.tasks.is_empty() {
            lstate.select(Some(state.selected_task));
        }
        f.render_stateful_widget(list, left_rows[0], &mut lstate);

        let detail_txt = state
            .tasks
            .get(state.selected_task)
            .map(|t| {
                let files = if t.files.is_empty() {
                    "-".to_string()
                } else {
                    t.files.join(", ")
                };
                let verify = t.verify.as_deref().unwrap_or("-");
                format!("Files: {files}\nVerify: {verify}")
            })
            .unwrap_or_else(|| "Nessun task selezionato".to_string());
        let detail = Paragraph::new(detail_txt)
            .wrap(Wrap { trim: true })
            .block(Block::default().borders(Borders::ALL).title("Dettaglio"));
        f.render_widget(detail, left_rows[1]);
    } else {
        let items: Vec<ListItem> = if state.history.is_empty() {
            vec![ListItem::new("Nessun run registrato in SQLite.")]
        } else {
            state
                .history
                .iter()
                .map(|r| {
                    ListItem::new(format!(
                        "[{}] {} — {}",
                        r.status,
                        r.mode,
                        r.goal.as_deref().unwrap_or(&r.project)
                    ))
                })
                .collect()
        };
        let hist = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .title("Storico Run (SQLite)"),
        );
        f.render_widget(hist, main_cols[0]);
    }

    let inner_height = main_cols[1].height.saturating_sub(2) as usize;
    let inner_width = main_cols[1].width.saturating_sub(2).max(1);
    let total_logs = state.logs.len();
    let end = if state.auto_follow {
        total_logs
    } else {
        (state.log_scroll + 1).min(total_logs)
    };
    let start = end.saturating_sub(inner_height.max(1));
    let log_lines: Vec<Line> = state.logs[start..end]
        .iter()
        .map(|l| {
            let style = if l.starts_with("===") {
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else if l.starts_with('✓') {
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD)
            } else if l.starts_with('✗') || l.starts_with("[error]") || l.starts_with("  !") {
                Style::default().fg(Color::Red).add_modifier(Modifier::BOLD)
            } else if l.starts_with("> [") {
                Style::default().fg(Color::Cyan)
            } else if l.starts_with("[thinking") {
                Style::default().fg(Color::DarkGray)
            } else if l.starts_with("-> ") || l.starts_with("Cato warn") {
                Style::default().fg(Color::Yellow)
            } else {
                Style::default()
            };
            Line::from(Span::styled(l.as_str(), style))
        })
        .collect();
    let visual_lines: usize = state.logs[start..end]
        .iter()
        .map(|l| l.chars().count().max(1).div_ceil(inner_width as usize))
        .sum();
    let scroll_y = visual_lines.saturating_sub(inner_height) as u16;
    let logs = Paragraph::new(log_lines)
        .wrap(Wrap { trim: false })
        .scroll((scroll_y, 0))
        .block(Block::default().borders(Borders::ALL).title("Live Output"));
    f.render_widget(logs, main_cols[1]);

    if state.input_mode == TuiInputMode::PlanGoalInput {
        let input = Paragraph::new(format!("Obiettivo: {}_", state.goal_input)).block(
            Block::default()
                .borders(Borders::ALL)
                .title("Nuovo /plan (Invio per avviare, Esc per annullare)"),
        );
        f.render_widget(input, chunks[2]);
    } else {
        let footer = Paragraph::new(
            " [p]Plan [l]Loop [s]Step [c]Complete [o]PicoT [r]History [↑↓]Task [PgUp/Dn]Log [q]Quit",
        )
        .style(Style::default().fg(Color::Gray));
        f.render_widget(footer, chunks[2]);
    }
}

struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl TerminalGuard {
    fn enter() -> Result<Self, FlowError> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        let backend = CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend)?;
        Ok(Self { terminal })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(self.terminal.backend_mut(), LeaveAlternateScreen);
        let _ = self.terminal.show_cursor();
    }
}

pub async fn run_tui(resolved: ResolvedConfig, repo_dir: PathBuf) -> Result<(), FlowError> {
    let branch = detect_git_branch(&repo_dir);
    let db_path = expand_tilde(&resolved.global.state.db_path);
    let store = RunStore::open(&db_path).ok();

    let mut state = TuiState::new(
        resolved.project_name.clone(),
        branch,
        resolved.active_profile_name.clone(),
        repo_dir.clone(),
    );
    state.refresh_history(store.as_ref());

    let mut guard = TerminalGuard::enter()?;
    let (tx, mut rx) = mpsc::channel::<TuiMsg>(128);

    loop {
        while let Ok(msg) = rx.try_recv() {
            match msg {
                TuiMsg::Runner(ev) => state.push_event(ev),
                TuiMsg::Status(s) => state.status = s,
                TuiMsg::RefreshPlan => state.refresh_plan(),
                TuiMsg::Finished(res) => {
                    state.running = false;
                    state.refresh_plan();
                    state.refresh_history(store.as_ref());
                    match res {
                        Ok(summary) => {
                            state.status = "Done".to_string();
                            state.push_log(format!("✓ {summary}"));
                        }
                        Err(e) => {
                            state.status = "Error".to_string();
                            state.push_log(format!("✗ {e}"));
                        }
                    }
                }
            }
        }

        guard.terminal.draw(|f| render_ui(f, &state))?;

        if event::poll(Duration::from_millis(50))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match state.input_mode {
                    TuiInputMode::PlanGoalInput => match key.code {
                        KeyCode::Esc => {
                            state.input_mode = TuiInputMode::Normal;
                            state.goal_input.clear();
                        }
                        KeyCode::Backspace => {
                            state.goal_input.pop();
                        }
                        KeyCode::Enter => {
                            let goal = state.goal_input.trim().to_string();
                            state.input_mode = TuiInputMode::Normal;
                            state.goal_input.clear();
                            if !goal.is_empty() && !state.running {
                                state.running = true;
                                state.status = "Running: PLAN".to_string();
                                state.push_log(format!("=== PLAN: {goal} ==="));
                                spawn_tui_action(
                                    TuiAction::Plan(goal),
                                    resolved.clone(),
                                    repo_dir.clone(),
                                    store.clone(),
                                    tx.clone(),
                                );
                            }
                        }
                        KeyCode::Char(c) => state.goal_input.push(c),
                        _ => {}
                    },
                    TuiInputMode::Normal => match key.code {
                        KeyCode::Char('q') => break,
                        KeyCode::Up | KeyCode::Char('k') => state.move_selection(-1),
                        KeyCode::Down | KeyCode::Char('j') => state.move_selection(1),
                        KeyCode::PageUp => state.scroll_logs(-10),
                        KeyCode::PageDown => state.scroll_logs(10),
                        KeyCode::Char('r') => {
                            state.view_mode = match state.view_mode {
                                TuiViewMode::Tasks => {
                                    state.refresh_history(store.as_ref());
                                    TuiViewMode::History
                                }
                                TuiViewMode::History => {
                                    state.refresh_plan();
                                    TuiViewMode::Tasks
                                }
                            };
                        }
                        KeyCode::Char('p') if !state.running => {
                            state.input_mode = TuiInputMode::PlanGoalInput;
                            state.goal_input.clear();
                        }
                        KeyCode::Char('l') if !state.running => {
                            state.running = true;
                            state.status = "Running: LOOP".to_string();
                            state.push_log("=== STEP LOOP ===");
                            spawn_tui_action(
                                TuiAction::Loop,
                                resolved.clone(),
                                repo_dir.clone(),
                                store.clone(),
                                tx.clone(),
                            );
                        }
                        KeyCode::Char('s') if !state.running => {
                            state.running = true;
                            state.status = "Running: STEP".to_string();
                            state.push_log("=== SINGLE STEP ===");
                            spawn_tui_action(
                                TuiAction::SingleStep,
                                resolved.clone(),
                                repo_dir.clone(),
                                store.clone(),
                                tx.clone(),
                            );
                        }
                        KeyCode::Char('c') if !state.running => {
                            state.running = true;
                            state.status = "Running: COMPLETE".to_string();
                            state.push_log("=== COMPLETE ===");
                            spawn_tui_action(
                                TuiAction::Complete,
                                resolved.clone(),
                                repo_dir.clone(),
                                store.clone(),
                                tx.clone(),
                            );
                        }
                        KeyCode::Char('o') if !state.running => {
                            state.running = true;
                            state.status = "Publishing PicoT...".to_string();
                            spawn_tui_action(
                                TuiAction::Picot,
                                resolved.clone(),
                                repo_dir.clone(),
                                store.clone(),
                                tx.clone(),
                            );
                        }
                        _ => {}
                    },
                }
            }
        }
    }

    Ok(())
}

enum TuiAction {
    Plan(String),
    Loop,
    SingleStep,
    Complete,
    Picot,
}

fn spawn_tui_action(
    action: TuiAction,
    resolved: ResolvedConfig,
    repo_dir: PathBuf,
    store: Option<RunStore>,
    tx: mpsc::Sender<TuiMsg>,
) {
    tokio::spawn(async move {
        let res = execute_tui_action(action, &resolved, &repo_dir, store.as_ref(), &tx).await;
        let msg = match res {
            Ok(s) => Ok(s),
            Err(e) => Err(e.to_string()),
        };
        let _ = tx.send(TuiMsg::Finished(msg)).await;
    });
}

async fn execute_tui_action(
    action: TuiAction,
    resolved: &ResolvedConfig,
    repo_dir: &Path,
    store: Option<&RunStore>,
    tx: &mpsc::Sender<TuiMsg>,
) -> Result<String, FlowError> {
    let router = PhaseRouter::from_config(resolved)?;
    let timeout_sec = resolved
        .global
        .providers
        .values()
        .map(|p| p.timeout_sec)
        .max()
        .unwrap_or(0);
    let max_prompt_tokens = resolved
        .global
        .providers
        .values()
        .map(|p| p.max_prompt_tokens)
        .min()
        .unwrap_or(28_000);
    let all_skills = default_skills_root()
        .and_then(|r| scan_skills_dir(&r).ok())
        .unwrap_or_default();

    match action {
        TuiAction::Picot => {
            let pub_res = publish_plan_to_picot(
                repo_dir,
                &resolved.global.integrations.picot.url,
                &resolved.project_name,
            )
            .await?;
            Ok(format!(
                "PicoT: {} ({})",
                pub_res.document_url, pub_res.tags
            ))
        }
        TuiAction::Plan(goal) => {
            let _ = tx
                .send(TuiMsg::Runner(RunEvent::Info(format!(
                    "-> Avvio PLAN con {}...",
                    router.for_phase(PhaseKind::Plan).name()
                ))))
                .await;
            let run_id = store
                .and_then(|s| {
                    s.create_run(
                        &resolved.project_name,
                        &repo_dir.to_string_lossy(),
                        Some(&goal),
                        "plan",
                        "running",
                    )
                    .ok()
                })
                .map(|r| r.id);
            let tpl = prompts::load_prompt("plan")?;
            let prompt = tpl.replace("$@", &goal);
            let chosen = select_skills(
                &all_skills,
                &goal,
                &resolved.project.pinned_skills,
                resolved.active_profile.max_skills_per_step,
            );
            let staged = stage_selected_skills(&chosen)?;
            let out = run_phase_to_tui(
                &router,
                PhaseKind::Plan,
                prompt,
                repo_dir,
                staged.as_ref().map(|d| d.path().to_path_buf()),
                !all_skills.is_empty(),
                timeout_sec,
                tx,
            )
            .await;
            if let (Some(st), Some(id)) = (store, run_id.as_deref()) {
                let _ = st.update_run_status(id, if out.is_ok() { "completed" } else { "failed" });
            }
            out?;
            Ok("Piano generato in PLAN.md".to_string())
        }
        TuiAction::SingleStep | TuiAction::Loop => {
            let max_steps = if matches!(action, TuiAction::SingleStep) {
                1
            } else {
                resolved.active_profile.max_steps
            };
            let plan_path = repo_dir.join("PLAN.md");
            let step_prompt = prompts::load_prompt("step")?;
            let mut ran = 0;
            let mut stalled = false;
            for i in 1..=max_steps {
                let doc = PlanDocument::from_file(&plan_path)?;
                let before = doc.count_remaining();
                if before == 0 {
                    if i == 1 {
                        let _ = tx
                            .send(TuiMsg::Runner(RunEvent::Info(
                                "Tutti i task in PLAN.md sono già completati (0 rimasti); passo a HANDOFF."
                                    .into(),
                            )))
                            .await;
                    }
                    break;
                }
                let next = doc.next_task();
                let _ = tx
                    .send(TuiMsg::Status(format!(
                        "Step {i}/{max_steps} (rem: {before})"
                    )))
                    .await;
                let _ = tx
                    .send(TuiMsg::Runner(RunEvent::Info(format!(
                        "-> Step {i}/{max_steps} con {}: {}",
                        router.for_phase(PhaseKind::Step).name(),
                        next.map(|t| t.title.as_str()).unwrap_or("-")
                    ))))
                    .await;
                let packed = pack_context(&PackRequest {
                    base_prompt: &step_prompt,
                    repo_dir,
                    task: next,
                    progress_tail_lines: 25,
                    max_prompt_tokens,
                    max_files_per_step: resolved.active_profile.max_files_per_step,
                    extra_context: None,
                });
                let query = next.map(|t| t.title.as_str()).unwrap_or("");
                let chosen = select_skills(
                    &all_skills,
                    query,
                    &resolved.project.pinned_skills,
                    resolved.active_profile.max_skills_per_step,
                );
                let staged = stage_selected_skills(&chosen)?;
                run_phase_to_tui(
                    &router,
                    PhaseKind::Step,
                    packed.prompt,
                    repo_dir,
                    staged.as_ref().map(|d| d.path().to_path_buf()),
                    !all_skills.is_empty(),
                    timeout_sec,
                    tx,
                )
                .await?;
                drop(staged);
                ran += 1;
                let _ = tx.send(TuiMsg::RefreshPlan).await;
                let after = PlanDocument::from_file(&plan_path)?.count_remaining();
                if after >= before {
                    stalled = true;
                    break;
                }
            }
            let _ = tx.send(TuiMsg::Status("Running: HANDOFF".into())).await;
            let _ = tx
                .send(TuiMsg::Runner(RunEvent::Info(format!(
                    "-> Avvio HANDOFF con {}...",
                    router.for_phase(PhaseKind::Handoff).name()
                ))))
                .await;
            let handoff_prompt = prompts::load_prompt("handoff")?;
            run_phase_to_tui(
                &router,
                PhaseKind::Handoff,
                handoff_prompt,
                repo_dir,
                None,
                true,
                timeout_sec,
                tx,
            )
            .await?;
            if stalled {
                return Err(FlowError::Stalled);
            }
            Ok(format!("Completati {ran} step + handoff"))
        }
        TuiAction::Complete => {
            let cato = CatoGate::from_config(&resolved.global.integrations.cato);
            if let CatoStatus::StaleWarn(msg) = cato.check_freshness(repo_dir)? {
                let _ = tx
                    .send(TuiMsg::Runner(RunEvent::Info(format!("Cato warn: {msg}"))))
                    .await;
            }
            let has_pipeline = resolved.project.verify.gate.is_some()
                || resolved.project.deploy.cmd.is_some()
                || resolved.project.deploy.health_url.is_some();
            if has_pipeline {
                let harriet = HarrietPolicyGate::from_config(&resolved.global.harriet);
                if let Some(gate) = &resolved.project.verify.gate {
                    let _ = tx
                        .send(TuiMsg::Runner(RunEvent::Info(format!("> [verify] {gate}"))))
                        .await;
                    run_verify_gate(repo_dir, gate)?;
                    let _ = tx
                        .send(TuiMsg::Runner(RunEvent::Info("✓ verify gate OK".into())))
                        .await;
                }
                if let Some(remote) = &resolved.project.git.remote {
                    let branch = resolved.project.git.branch.as_deref().unwrap_or("main");
                    let _ = tx
                        .send(TuiMsg::Runner(RunEvent::Info(format!(
                            "> [git push] {remote} {branch}"
                        ))))
                        .await;
                    run_git_push(repo_dir, remote, branch, Some(&harriet))?;
                    let _ = tx
                        .send(TuiMsg::Runner(RunEvent::Info("✓ git push OK".into())))
                        .await;
                }
                if let Some(cmd) = &resolved.project.deploy.cmd {
                    let _ = tx
                        .send(TuiMsg::Runner(RunEvent::Info(format!("> [deploy] {cmd}"))))
                        .await;
                    run_deploy_cmd(repo_dir, cmd, Some(&harriet))?;
                    let _ = tx
                        .send(TuiMsg::Runner(RunEvent::Info("✓ deploy OK".into())))
                        .await;
                }
                if let Some(url) = &resolved.project.deploy.health_url {
                    let _ = tx
                        .send(TuiMsg::Runner(RunEvent::Info(format!("> [health] {url}"))))
                        .await;
                    poll_health_url(url, 3, 200).await?;
                    let _ = tx
                        .send(TuiMsg::Runner(RunEvent::Info("✓ health OK".into())))
                        .await;
                }
            } else {
                let cp = prompts::load_prompt("complete")?;
                run_phase_to_tui(
                    &router,
                    PhaseKind::Complete,
                    cp,
                    repo_dir,
                    None,
                    true,
                    timeout_sec,
                    tx,
                )
                .await?;
            }
            Ok("Complete / deploy terminato".to_string())
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_phase_to_tui(
    router: &PhaseRouter,
    phase: PhaseKind,
    prompt: String,
    repo_dir: &Path,
    skills_dir: Option<PathBuf>,
    disable_default_skills: bool,
    timeout_sec: u64,
    tui_tx: &mpsc::Sender<TuiMsg>,
) -> Result<(), FlowError> {
    let (ev_tx, mut ev_rx) = mpsc::channel::<RunEvent>(64);
    let forward_tx = tui_tx.clone();
    let fwd = tokio::spawn(async move {
        while let Some(ev) = ev_rx.recv().await {
            let _ = forward_tx.send(TuiMsg::Runner(ev)).await;
        }
    });
    let (thinking, disable_extensions, disable_mcp) = match phase {
        PhaseKind::Step => (Some("minimal".to_string()), true, true),
        PhaseKind::Handoff => (Some("off".to_string()), true, true),
        PhaseKind::Plan | PhaseKind::Triage | PhaseKind::Complete => (None, false, false),
    };
    let runner = router.for_phase(phase);
    let res = runner
        .run(
            PhaseRequest {
                phase,
                prompt,
                repo_dir: repo_dir.to_path_buf(),
                skills_dir,
                disable_default_skills,
                disable_extensions,
                disable_mcp,
                tools_allowlist: None,
                thinking,
                timeout_sec,
            },
            ev_tx,
        )
        .await;
    let _ = fwd.await;
    res.map(|_| ())
}
