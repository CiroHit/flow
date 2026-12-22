pub mod plan;
pub mod router;
pub mod state;
pub mod verify_extract;

use std::future::Future;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use crate::config::{effective_max_turns_per_step, ProjectConfig};
use crate::context::packer::{pack_context, PackRequest};
use crate::context::skills::{scan_skills_dir, select_skills, stage_selected_skills};
use crate::engine::plan::{validate_plan, PlanDocument, PlanTask};
use crate::engine::router::PhaseRouter;
use crate::engine::state::RunControlState;
use crate::error::FlowError;
use crate::integrations::cato::{CatoGate, CatoStatus};
use crate::integrations::deploy::execute_complete_pipeline_with_bump;
use crate::integrations::git::{
    commit_code_changes_opts, ensure_workflow_branch, has_dirty_code_changes, is_git_repo,
    last_commit_subjects,
};
use crate::integrations::memory::MemoryClient;
use crate::integrations::version::BumpRequest;
use crate::policy::harriet::HarrietPolicyGate;
use crate::prompts;
use crate::runners::{PhaseKind, PhaseRequest, PhaseRunner, RunEvent, ToolAccess};
use crate::ui::console::{bash_matches_verify, format_task_line, spawn_console_renderer};
use crate::ui::{
    color, format_duration, format_phase_banner, format_subphase_banner, now_timestamp,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowMode {
    PlanAndLoop,
    LoopOnly,
    CompleteOnly,
    DryRun,
}

#[derive(Debug, Clone)]
pub struct WorkflowOptions {
    pub mode: WorkflowMode,
    pub goal: Option<String>,
    pub plan_only: bool,
    pub yes: bool,
    pub publish_picot: bool,
    pub run_complete: bool,
    pub max_steps: usize,
    pub repo_dir: PathBuf,
    pub timeout_sec: u64,
    pub time_budget_sec: Option<u64>,
    pub token_budget: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ContextOptions {
    pub max_prompt_tokens: usize,
    pub max_files_per_step: usize,
    pub max_chars_per_file: Option<usize>,
    pub max_skills_per_step: usize,
    pub pinned_skills: Vec<String>,
    pub skills_root: Option<PathBuf>,
    pub memory_client: Option<MemoryClient>,
    pub cato_gate: Option<CatoGate>,
    pub harriet_gate: Option<HarrietPolicyGate>,
    pub project_config: ProjectConfig,
    pub project_name: String,
    pub step_thinking: String,
    pub bump: Option<BumpRequest>,
    pub usage_totals: Option<std::sync::Arc<std::sync::Mutex<crate::runners::usage::TokenUsage>>>,
    pub time_budget_sec: Option<u64>,
    pub token_budget: Option<u64>,
    /// Optional `run_id` used to record `repair_iterations` (verify→fix retries)
    /// against the running phase in the RunStore.
    pub run_id: Option<String>,
    /// Path to the RunStore SQLite DB (used to record repair iterations).
    pub db_path: Option<std::path::PathBuf>,
}

impl Default for ContextOptions {
    fn default() -> Self {
        Self {
            max_prompt_tokens: 28_000,
            max_files_per_step: 3,
            max_chars_per_file: None,
            max_skills_per_step: 3,
            pinned_skills: Vec::new(),
            skills_root: None,
            memory_client: None,
            cato_gate: None,
            harriet_gate: None,
            project_config: ProjectConfig::default(),
            project_name: "project".to_string(),
            step_thinking: "minimal".to_string(),
            bump: None,
            usage_totals: None,
            time_budget_sec: None,
            token_budget: None,
            run_id: None,
            db_path: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkflowOutcome {
    DryRun { remaining: usize },
    PlanOnly { remaining: usize },
    Completed { steps_run: usize, remaining: usize },
    CompletedWithDeploy { steps_run: usize },
}

pub type PicotFuture<'a> = Pin<Box<dyn Future<Output = Result<(), FlowError>> + Send + 'a>>;

pub async fn run_workflow<F>(
    opts: WorkflowOptions,
    runner: &dyn PhaseRunner,
    on_picot: F,
) -> Result<WorkflowOutcome, FlowError>
where
    F: for<'a> Fn(&'a Path) -> PicotFuture<'a>,
{
    let plan_path = opts.repo_dir.join("PLAN.md");
    let ctx_opts = ContextOptions::default();

    if opts.mode == WorkflowMode::DryRun {
        return handle_dry_run(&opts, &plan_path);
    }

    if opts.mode == WorkflowMode::CompleteOnly {
        run_complete_phase(&opts, &ctx_opts, runner).await?;
        return Ok(WorkflowOutcome::CompletedWithDeploy { steps_run: 0 });
    }

    if opts.mode == WorkflowMode::PlanAndLoop {
        let outcome = run_plan_phase(&opts, &ctx_opts, runner, &plan_path, &on_picot).await?;
        if let Some(early) = outcome {
            return Ok(early);
        }
    }

    run_loop_and_handoff(&opts, &ctx_opts, runner, runner, runner, &plan_path).await
}

pub async fn run_workflow_with_router<F>(
    opts: WorkflowOptions,
    ctx_opts: ContextOptions,
    router: &PhaseRouter,
    on_picot: F,
) -> Result<WorkflowOutcome, FlowError>
where
    F: for<'a> Fn(&'a Path) -> PicotFuture<'a>,
{
    let plan_path = opts.repo_dir.join("PLAN.md");

    if opts.mode == WorkflowMode::DryRun {
        return handle_dry_run(&opts, &plan_path);
    }

    if opts.mode == WorkflowMode::CompleteOnly {
        run_complete_phase(&opts, &ctx_opts, router.for_phase(PhaseKind::Complete)).await?;
        return Ok(WorkflowOutcome::CompletedWithDeploy { steps_run: 0 });
    }

    if opts.mode == WorkflowMode::PlanAndLoop {
        if let Some(early) = run_plan_phase(
            &opts,
            &ctx_opts,
            router.for_phase(PhaseKind::Plan),
            &plan_path,
            &on_picot,
        )
        .await?
        {
            return Ok(early);
        }
    }

    run_loop_and_handoff(
        &opts,
        &ctx_opts,
        router.for_phase(PhaseKind::Step),
        router.for_phase(PhaseKind::Handoff),
        router.for_phase(PhaseKind::Complete),
        &plan_path,
    )
    .await
}

pub fn router_from_single(runner: Arc<dyn PhaseRunner>) -> PhaseRouter {
    PhaseRouter::single(runner)
}

fn handle_dry_run(opts: &WorkflowOptions, plan_path: &Path) -> Result<WorkflowOutcome, FlowError> {
    if !plan_path.is_file() {
        println!("Dry run: no PLAN.md in {}.", opts.repo_dir.display());
        if let Some(goal) = &opts.goal {
            println!("Would run /plan for: {goal}");
        }
        return Ok(WorkflowOutcome::DryRun { remaining: 0 });
    }
    let doc = PlanDocument::from_file(plan_path)?;
    let remaining = doc.count_remaining();
    println!(
        "Dry run: {remaining} unchecked task(s) in PLAN.md (max_steps={}).",
        opts.max_steps
    );
    if let Some(next) = doc.next_task() {
        println!(
            "{} {}",
            color::step("Next:"),
            format_task_line(&next.raw_line)
        );
    }
    Ok(WorkflowOutcome::DryRun { remaining })
}

async fn run_plan_phase<F>(
    opts: &WorkflowOptions,
    ctx_opts: &ContextOptions,
    plan_runner: &dyn PhaseRunner,
    plan_path: &Path,
    on_picot: &F,
) -> Result<Option<WorkflowOutcome>, FlowError>
where
    F: for<'a> Fn(&'a Path) -> PicotFuture<'a>,
{
    let goal = opts.goal.as_deref().ok_or_else(|| {
        FlowError::Usage("provide a goal or use 'loop' with an existing PLAN.md".into())
    })?;
    let mode_label = ctx_opts
        .project_config
        .workflow
        .as_deref()
        .or(ctx_opts.project_config.profile.as_deref())
        .unwrap_or("default");
    println!(
        "{}",
        color::banner(&crate::ui::format_startup_header(
            mode_label,
            &ctx_opts.project_name
        ))
    );
    if ctx_opts.project_config.git.auto_branch && is_git_repo(&opts.repo_dir) {
        let base_branch = ctx_opts
            .project_config
            .git
            .branch
            .as_deref()
            .unwrap_or("main");
        if let Some(branch) = ensure_workflow_branch(
            &opts.repo_dir,
            goal,
            base_branch,
            &ctx_opts.project_config.git.branch_prefix,
        )? {
            println!("{}", color::ok(&format!("✓ Workflow branch: {branch}")));
        }
    }
    println!(
        "{}",
        color::banner(&format_phase_banner("[1/3] PLAN", None))
    );
    let plan_started = Instant::now();
    let template = prompts::load_prompt("plan")?;
    let granularity_hint = if ctx_opts.max_files_per_step <= 3 {
        "fits within a single lean session"
    } else {
        "groups cohesive multi-file changes into fewer, larger tasks up to the file limit"
    };
    let mut prompt = template
        .replace("$@", goal)
        .replace(
            "{{MAX_FILES_PER_STEP}}",
            &ctx_opts.max_files_per_step.max(1).to_string(),
        )
        .replace("{{PLAN_GRANULARITY}}", granularity_hint);
    if let Some(mem) = &ctx_opts.memory_client {
        if let Some(ctx) = mem.fetch_context(&ctx_opts.project_name, goal).await {
            prompt.push_str(&format!("\n\n## Historical Context\n{ctx}"));
        }
    }
    if let Some(ctx_layer) =
        crate::context::layer::load_context_index(&opts.repo_dir, &ctx_opts.project_config.context)
    {
        prompt.push_str(&format!("\n\n## Context Layer\n{ctx_layer}"));
    }
    if let Some(file_map) = repo_file_map(&opts.repo_dir, 120, goal) {
        prompt.push_str(&format!("\n\n## Repository Files\n{file_map}"));
    }

    let (staged_dir, disable_defaults) = stage_skills_for_query(ctx_opts, goal)?;
    let skills_path = staged_dir.as_ref().map(|d| d.path().to_path_buf());
    let stats = invoke_phase(
        plan_runner,
        PhaseKind::Plan,
        prompt.clone(),
        opts,
        skills_path.clone(),
        disable_defaults,
        &ctx_opts.step_thinking,
        ctx_opts.project_config.max_turns_per_step,
    )
    .await?;
    record_usage(ctx_opts, &stats);
    if !plan_path.is_file() {
        eprintln!(
            "{}",
            color::warn("Warning: /plan did not create PLAN.md; retrying once...")
        );
        let retry_prompt = format!(
            "{prompt}\n\nIMPORTANT: Your previous attempt did not write `PLAN.md` to disk. Use the write tool NOW to create `PLAN.md` in the repository root and stop."
        );
        let retry_stats = invoke_phase(
            plan_runner,
            PhaseKind::Plan,
            retry_prompt,
            opts,
            skills_path,
            disable_defaults,
            &ctx_opts.step_thinking,
            ctx_opts.project_config.max_turns_per_step,
        )
        .await?;
        record_usage(ctx_opts, &retry_stats);
    }
    drop(staged_dir);
    println!(
        "{}",
        color::dim(&format!(
            "✓ PLAN finished in {}",
            format_duration(plan_started.elapsed())
        ))
    );

    if !plan_path.is_file() {
        return Err(FlowError::Runner(
            "/plan did not produce PLAN.md in repository".into(),
        ));
    }
    let doc = PlanDocument::from_file(plan_path)?;
    let remaining = doc.count_remaining();
    if remaining == 0 {
        return Err(FlowError::Runner(
            "/plan did not produce unchecked tasks in PLAN.md".into(),
        ));
    }
    ensure_progress_initialized(&opts.repo_dir, goal, &doc);

    println!(
        "{}",
        color::step(&format_subphase_banner(&format!(
            "Generated PLAN.md ({remaining} tasks)"
        )))
    );
    for task in doc.tasks.iter().filter(|t| !t.done) {
        println!("{}", format_task_line(&task.raw_line));
    }
    let gate_warnings = validate_plan(&doc, ctx_opts.max_files_per_step);
    if gate_warnings.is_empty() {
        println!(
            "{}",
            color::ok("✓ Plan Gate: all tasks concrete & verifiable")
        );
    } else {
        for w in &gate_warnings {
            eprintln!("{}", color::warn(&format!("Plan Gate warning: {w}")));
        }
        if ctx_opts
            .project_config
            .plan_gate_mode
            .as_deref()
            .is_some_and(|m| m.eq_ignore_ascii_case("block"))
        {
            return Err(FlowError::PolicyDenied(format!(
                "Plan Gate blocked plan with {} warning(s) (plan_gate_mode = \"block\")",
                gate_warnings.len()
            )));
        }
    }
    println!();

    if opts.publish_picot {
        on_picot(&opts.repo_dir).await?;
        println!();
    }

    if opts.plan_only {
        println!("Plan-only mode: stopping after /plan.");
        return Ok(Some(WorkflowOutcome::PlanOnly { remaining }));
    }

    if !opts.yes {
        print!(
            "{}",
            color::warn("Press Enter to start step loop (or Ctrl+C to abort)... ")
        );
        let _ = io::stdout().flush();
        let mut buf = String::new();
        io::stdin().read_line(&mut buf)?;
    }

    Ok(None)
}

async fn run_loop_and_handoff(
    opts: &WorkflowOptions,
    ctx_opts: &ContextOptions,
    step_runner: &dyn PhaseRunner,
    handoff_runner: &dyn PhaseRunner,
    complete_runner: &dyn PhaseRunner,
    plan_path: &Path,
) -> Result<WorkflowOutcome, FlowError> {
    if !plan_path.is_file() {
        return Err(FlowError::Usage(format!(
            "PLAN.md not found in {}",
            opts.repo_dir.display()
        )));
    }

    let step_prompt = prompts::load_prompt("step")?;
    let handoff_prompt = prompts::load_prompt("handoff")?;
    let mut stalled = false;
    let mut steps_run = 0;
    let mut total_turns = 0usize;
    let mut total_prompt_tokens = 0u64;
    let mut total_cached_tokens = 0u64;
    let mut total_completion_tokens = 0u64;
    let mut total_reasoning_tokens = 0u64;
    let mut total_tools = 0usize;
    let loop_started = Instant::now();
    let mut prev_step_elapsed: Option<Duration> = None;
    let mut last_verify_failure: Option<String> = None;
    let mut retry_state: Option<(String, u8)> = None;
    const MAX_TASK_RETRIES: u8 = 2;

    println!(
        "{}",
        color::banner(&format_phase_banner(
            &format!("[2/3] STEP LOOP (max {})", opts.max_steps),
            None
        ))
    );
    for i in 1..=opts.max_steps {
        if let Some(budget_sec) = ctx_opts.time_budget_sec {
            let elapsed = loop_started.elapsed().as_secs();
            if elapsed > budget_sec {
                eprintln!(
                    "{}",
                    color::warn(&format!(
                        "Time budget exceeded: {elapsed}s elapsed > {budget_sec}s (--time-budget); stopping step loop."
                    ))
                );
                return Err(FlowError::BudgetExceeded(format!(
                    "time budget of {budget_sec}s exceeded ({elapsed}s elapsed)"
                )));
            }
        }
        if let Some(budget_tokens) = ctx_opts.token_budget {
            if let Some(totals) = &ctx_opts.usage_totals {
                let used = totals.lock().map(|u| u.total_tokens()).unwrap_or(0);
                if used > budget_tokens {
                    eprintln!(
                        "{}",
                        color::warn(&format!(
                            "Token budget exceeded: {used} tokens accumulated > {budget_tokens} (--token-budget); stopping step loop."
                        ))
                    );
                    return Err(FlowError::BudgetExceeded(format!(
                        "token budget of {budget_tokens} exceeded ({used} tokens accumulated)"
                    )));
                }
            }
        }
        let doc = PlanDocument::from_file(plan_path)?;
        let before = doc.count_remaining();
        if before == 0 {
            break;
        }
        let step_started = Instant::now();
        let next = doc.next_task();
        if ctx_opts.project_config.git.auto_commit_step
            && is_git_repo(&opts.repo_dir)
            && has_dirty_code_changes(&opts.repo_dir)?
        {
            let subjects = last_commit_subjects(&opts.repo_dir, 5);
            if let Some(last_done) = doc.tasks.iter().rev().find(|t| t.done) {
                let done_id = last_done.id.as_deref().unwrap_or("task");
                let marker = format!("feat(flow): {done_id}");
                if !subjects.iter().any(|s| s.starts_with(&marker)) {
                    let msg = format!("feat(flow): {done_id} — {}", last_done.title);
                    match commit_code_changes_opts(
                        &opts.repo_dir,
                        &msg,
                        ctx_opts.project_config.git.step_no_verify,
                    ) {
                        Ok(Some(sha)) => {
                            println!(
                                "{}",
                                color::ok(&format!("✓ Reconciled commit for {done_id}: {sha}"))
                            );
                        }
                        Ok(None) => {}
                        Err(e) => {
                            eprintln!(
                                "{}",
                                color::warn(&format!(
                                    "Warning: reconciled auto-commit skipped for {done_id}: {e}"
                                ))
                            );
                        }
                    }
                } else if let Some(t) = next {
                    let next_id = t.id.as_deref().unwrap_or("task");
                    eprintln!(
                        "{}",
                        color::warn(&format!(
                            "Recovered dirty working tree for pending task {next_id}"
                        ))
                    );
                }
            } else if let Some(t) = next {
                let next_id = t.id.as_deref().unwrap_or("task");
                eprintln!(
                    "{}",
                    color::warn(&format!(
                        "Recovered dirty working tree for pending task {next_id}"
                    ))
                );
            }
        }

        let prev_note = prev_step_elapsed
            .map(|d| format!(" | prev step: {}", format_duration(d)))
            .unwrap_or_default();
        println!(
            "{}",
            color::step(&format_subphase_banner(&format!(
                "Step {i}/{} (remaining: {before}) [{}]{prev_note}",
                opts.max_steps,
                now_timestamp()
            )))
        );
        if let Some(t) = next {
            println!("{} {}", color::step("Next:"), format_task_line(&t.raw_line));
        }

        let verify_feedback = last_verify_failure.take();
        let step_rules = next.and_then(|t| {
            crate::context::layer::format_step_rules(
                &opts.repo_dir,
                &ctx_opts.project_config.context,
                &t.files,
            )
        });
        let combined_extra = match (step_rules, verify_feedback) {
            (Some(rules), Some(fb)) => Some(format!("{rules}\n\n{fb}")),
            (Some(rules), None) => Some(rules),
            (None, Some(fb)) => Some(fb),
            (None, None) => None,
        };
        let packed = pack_context(&PackRequest {
            base_prompt: &step_prompt,
            repo_dir: &opts.repo_dir,
            task: next,
            progress_tail_lines: 25,
            max_prompt_tokens: ctx_opts.max_prompt_tokens,
            max_files_per_step: ctx_opts.max_files_per_step,
            max_chars_per_file: ctx_opts.max_chars_per_file,
            extra_context: combined_extra.as_deref(),
        });
        for w in &packed.warnings {
            eprintln!("Context warning: {w}");
        }

        let query = next.map(|t| t.title.as_str()).unwrap_or("");
        let (staged_dir, disable_defaults) = stage_skills_for_query(ctx_opts, query)?;
        let skills_path = staged_dir.as_ref().map(|d| d.path().to_path_buf());
        let stats = invoke_phase(
            step_runner,
            PhaseKind::Step,
            packed.prompt,
            opts,
            skills_path,
            disable_defaults,
            &ctx_opts.step_thinking,
            ctx_opts.project_config.max_turns_per_step,
        )
        .await?;
        drop(staged_dir);
        let step_elapsed = step_started.elapsed();
        prev_step_elapsed = Some(step_elapsed);
        steps_run += 1;
        total_turns += stats.turns;
        total_tools += stats.tool_calls;
        total_prompt_tokens += stats.prompt_tokens;
        total_cached_tokens += stats.cached_tokens;
        total_completion_tokens += stats.completion_tokens;
        total_reasoning_tokens += stats.reasoning_tokens;
        record_usage(ctx_opts, &stats);
        println!(
            "{}",
            color::dim(&format!(
                "✓ Step {i} finished in {} ({} turns, {} tools)",
                format_duration(step_elapsed),
                stats.turns,
                stats.tool_calls
            ))
        );

        let max_turns = effective_max_turns_per_step(&ctx_opts.project_config);
        let exceeded_turn_cap = stats.turns > max_turns;
        let mut after = PlanDocument::from_file(plan_path)?.count_remaining();
        let mut retry_on_verify_failure = false;
        if after >= before {
            if let Some(verify_cmd) = next.and_then(|t| t.verify.as_deref()) {
                let already_verified = !stats.edited_after_bash
                    && stats
                        .last_bash_ok_cmd
                        .as_deref()
                        .is_some_and(|c| bash_matches_verify(c, verify_cmd));
                let (verified, err_output) = if already_verified {
                    (true, String::new())
                } else {
                    run_step_verify(&opts.repo_dir, verify_cmd, ctx_opts.harriet_gate.as_ref())
                        .await
                };
                if verified {
                    retry_state = None;
                    if let Ok(raw) = std::fs::read_to_string(plan_path) {
                        let ticked = match next {
                            Some(t) => tick_task_line(&raw, t),
                            None => raw.replacen("- [ ] ", "- [x] ", 1),
                        };
                        let _ = std::fs::write(plan_path, ticked);
                        after = PlanDocument::from_file(plan_path)
                            .map(|d| d.count_remaining())
                            .unwrap_or(after);
                        append_progress_entry(&opts.repo_dir, next, verify_cmd);
                        let status_msg = if already_verified {
                            format!("✓ Verify already passed in step; marked task done in PLAN.md & PROGRESS.md ({verify_cmd})")
                        } else {
                            format!("✓ Auto-verify passed; marked task done in PLAN.md & PROGRESS.md ({verify_cmd})")
                        };
                        println!("{}", color::ok(&status_msg));
                    }
                } else {
                    let task_label = next
                        .and_then(|t| t.id.as_deref())
                        .unwrap_or_else(|| next.map(|t| t.title.as_str()).unwrap_or("task"))
                        .to_string();
                    let attempts_used = match &retry_state {
                        Some((lbl, count)) if lbl == &task_label => *count,
                        _ => 0,
                    };
                    if !err_output.is_empty() {
                        eprintln!(
                            "{}",
                            color::warn(&format!(
                                "Verify failed for '{verify_cmd}':\n{err_output}"
                            ))
                        );
                    } else {
                        eprintln!(
                            "{}",
                            color::warn(&format!(
                                "Task '{task_label}' made no file changes and did not satisfy Verify '{verify_cmd}'."
                            ))
                        );
                    }
                    if !exceeded_turn_cap && attempts_used < MAX_TASK_RETRIES {
                        let next_attempt = attempts_used + 1;
                        retry_state = Some((task_label.clone(), next_attempt));
                        if let (Some(run_id), Some(db_path)) = (&ctx_opts.run_id, &ctx_opts.db_path)
                        {
                            if let Ok(store) = crate::store::RunStore::open(db_path) {
                                let _ = store.increment_running_phase_repair(run_id);
                            }
                        }
                        last_verify_failure = Some(if !err_output.is_empty() {
                            let compact = crate::engine::verify_extract::extract_verify_diagnostics(
                                &err_output,
                                ctx_opts.project_config.verify.error_profile.as_deref(),
                            );
                            format!(
                                "Previous attempt failed Verify `{verify_cmd}`:\n```\n{compact}\n```\nFix the issue and make sure Verify passes."
                            )
                        } else {
                            format!(
                                "Previous attempt made no file changes and did not satisfy Verify `{verify_cmd}`. Read any truncated target files with offset/limit, apply the required edits, and run Verify."
                            )
                        });
                        retry_on_verify_failure = true;
                        eprintln!(
                            "{}",
                            color::warn(&format!(
                                "Retrying task ({next_attempt}/{MAX_TASK_RETRIES}) with error feedback..."
                            ))
                        );
                    }
                }
            }
        }
        if exceeded_turn_cap {
            if after < before {
                eprintln!(
                    "{}",
                    color::warn(&format!(
                        "Step {i} exceeded max_turns_per_step ({} > {max_turns}), but Verify passed; keeping task completed.",
                        stats.turns
                    ))
                );
            } else {
                eprintln!(
                    "{}",
                    color::warn(&format!(
                        "Step {i} exceeded max_turns_per_step ({} > {max_turns}) without passing Verify; stopping and recording handoff.",
                        stats.turns
                    ))
                );
                append_progress_diagnostic(
                    &opts.repo_dir,
                    next,
                    &format!(
                        "Stopped step: turn cap exceeded ({} > max_turns_per_step={max_turns}) without passing Verify. Split this task before resuming.",
                        stats.turns
                    ),
                );
                stalled = true;
                break;
            }
        }
        if retry_on_verify_failure {
            continue;
        }
        if after >= before {
            eprintln!(
                "{}",
                color::warn(&format!(
                    "Warning: task count did not decrease (before={before}, after={after}). Triggering handoff."
                ))
            );
            stalled = true;
            break;
        }

        if ctx_opts.project_config.git.auto_commit_step && is_git_repo(&opts.repo_dir) {
            if let Some(t) = next {
                let task_id = t.id.as_deref().unwrap_or("task");
                let msg = format!("feat(flow): {task_id} — {}", t.title);
                match commit_code_changes_opts(
                    &opts.repo_dir,
                    &msg,
                    ctx_opts.project_config.git.step_no_verify,
                ) {
                    Ok(Some(sha)) => {
                        println!("{}", color::ok(&format!("✓ Committed {task_id}: {sha}")));
                    }
                    Ok(None) => {}
                    Err(e) => {
                        eprintln!(
                            "{}",
                            color::warn(&format!(
                                "Warning: auto-commit skipped for {task_id}: {e}"
                            ))
                        );
                    }
                }
            }
        }
    }

    println!(
        "{}",
        color::dim(&format!(
            "✓ STEP LOOP summary: {steps_run} step(s), {total_turns} turn(s), {total_tools} tool(s) in {}",
            format_duration(loop_started.elapsed())
        ))
    );
    if total_prompt_tokens + total_completion_tokens > 0 {
        println!(
            "{}",
            color::dim(&crate::ui::format_usage_line(
                total_prompt_tokens,
                total_cached_tokens,
                total_completion_tokens,
                total_reasoning_tokens
            ))
        );
    }

    let remaining_before_handoff = PlanDocument::from_file(plan_path)?.count_remaining();
    if !stalled && remaining_before_handoff == 0 {
        println!(
            "{}",
            color::banner(&format_phase_banner(
                "[3/3] HANDOFF",
                Some("skipped — all tasks completed")
            ))
        );
    } else {
        let handoff_prev = prev_step_elapsed.map(|d| format!("prev step: {}", format_duration(d)));
        println!(
            "{}",
            color::banner(&format_phase_banner(
                "[3/3] HANDOFF",
                handoff_prev.as_deref()
            ))
        );
        let handoff_started = Instant::now();
        let handoff_stats = invoke_phase(
            handoff_runner,
            PhaseKind::Handoff,
            handoff_prompt,
            opts,
            None,
            true,
            &ctx_opts.step_thinking,
            ctx_opts.project_config.max_turns_per_step,
        )
        .await?;
        record_usage(ctx_opts, &handoff_stats);
        println!(
            "{}",
            color::dim(&format!(
                "✓ HANDOFF finished in {}",
                format_duration(handoff_started.elapsed())
            ))
        );
    }

    if stalled {
        return Err(FlowError::Stalled);
    }

    let final_remaining = PlanDocument::from_file(plan_path)?.count_remaining();
    if final_remaining == 0 {
        println!(
            "{}",
            color::ok("Done: all tasks completed and handoff recorded in PROGRESS.md.")
        );
        if opts.run_complete {
            run_complete_phase(opts, ctx_opts, complete_runner).await?;
            return Ok(WorkflowOutcome::CompletedWithDeploy { steps_run });
        }
    } else {
        println!(
            "{}",
            color::warn(&format!(
                "Paused after {} step(s) (remaining: {final_remaining}). Resume with: flow loop",
                opts.max_steps
            ))
        );
    }

    Ok(WorkflowOutcome::Completed {
        steps_run,
        remaining: final_remaining,
    })
}

async fn run_complete_phase(
    opts: &WorkflowOptions,
    ctx_opts: &ContextOptions,
    complete_runner: &dyn PhaseRunner,
) -> Result<(), FlowError> {
    println!(
        "{}",
        color::banner(&format_phase_banner(
            "COMPLETE",
            Some("verify + commit + merge + push + deploy + health")
        ))
    );
    let complete_started = Instant::now();
    if let Some(cato) = &ctx_opts.cato_gate {
        if let CatoStatus::StaleWarn(msg) = cato.check_freshness(&opts.repo_dir)? {
            eprintln!(
                "{}",
                color::warn(&format!("Cato warning (stale docs): {msg}"))
            );
        }
    }

    let has_declarative_pipeline = ctx_opts.project_config.verify.gate.is_some()
        || ctx_opts.project_config.deploy.cmd.is_some()
        || ctx_opts.project_config.deploy.health_url.is_some()
        || ctx_opts.project_config.git.remote.is_some();

    if has_declarative_pipeline {
        let cato_noop = CatoGate {
            enabled: false,
            binary: "cato".into(),
            block_on_stale: false,
        };
        let push_enabled = ctx_opts.project_config.git.remote.is_some();
        const MAX_COMPLETE_REPAIRS: usize = 2;
        let mut repair_attempt = 0usize;
        loop {
            let res = execute_complete_pipeline_with_bump(
                &opts.repo_dir,
                &ctx_opts.project_config,
                &cato_noop,
                ctx_opts.harriet_gate.as_ref(),
                push_enabled,
                ctx_opts.bump.clone(),
                opts.goal.as_deref(),
                opts.yes,
            )
            .await;
            match res {
                Ok(()) => break,
                Err(err) => {
                    let err_msg = err.to_string();
                    let is_verify_fail = err_msg.contains("integration error (verify)");
                    if is_verify_fail && repair_attempt < MAX_COMPLETE_REPAIRS {
                        repair_attempt += 1;
                        eprintln!(
                            "{}",
                            color::warn(&format!(
                                "Verify gate failed; attempting targeted auto-repair step ({repair_attempt}/{MAX_COMPLETE_REPAIRS})..."
                            ))
                        );
                        let repair_prompt = format!(
                            "The repository verify gate failed during `flow complete`.\n\
                             Fix ONLY the root cause of the failure below with surgical edits, do NOT alter unrelated files, and stop once fixed.\n\n\
                             Error output:\n```\n{err_msg}\n```\n"
                        );
                        let repair_stats = invoke_phase(
                            complete_runner,
                            PhaseKind::Step,
                            repair_prompt,
                            opts,
                            None,
                            true,
                            &ctx_opts.step_thinking,
                            ctx_opts.project_config.max_turns_per_step,
                        )
                        .await?;
                        record_usage(ctx_opts, &repair_stats);
                    } else {
                        return Err(err);
                    }
                }
            }
        }
    } else {
        let complete_prompt = prompts::load_prompt("complete")?;
        invoke_phase(
            complete_runner,
            PhaseKind::Complete,
            complete_prompt,
            opts,
            None,
            true,
            &ctx_opts.step_thinking,
            ctx_opts.project_config.max_turns_per_step,
        )
        .await?;
    }

    println!(
        "{}",
        color::dim(&format!(
            "✓ COMPLETE finished in {}",
            format_duration(complete_started.elapsed())
        ))
    );

    Ok(())
}

/// Accumulate the token usage of a phase invocation into `ctx_opts.usage_totals`.
fn record_usage(ctx_opts: &ContextOptions, stats: &RunControlState) {
    if let Some(totals) = &ctx_opts.usage_totals {
        if let Ok(mut u) = totals.lock() {
            u.add_assign_counts(
                stats.prompt_tokens,
                stats.cached_tokens,
                stats.completion_tokens,
                stats.reasoning_tokens,
            );
        }
    }
}

fn stage_skills_for_query(
    ctx_opts: &ContextOptions,
    query: &str,
) -> Result<(Option<tempfile::TempDir>, bool), FlowError> {
    let Some(root) = &ctx_opts.skills_root else {
        return Ok((None, false));
    };
    let all_skills = scan_skills_dir(root).unwrap_or_default();
    let chosen = select_skills(
        &all_skills,
        query,
        &ctx_opts.pinned_skills,
        ctx_opts.max_skills_per_step,
    );
    let staged = stage_selected_skills(&chosen)?;
    Ok((staged, true))
}

#[allow(clippy::too_many_arguments)]
async fn invoke_phase(
    runner: &dyn PhaseRunner,
    phase: PhaseKind,
    prompt: String,
    opts: &WorkflowOptions,
    skills_dir: Option<PathBuf>,
    disable_default_skills: bool,
    step_thinking: &str,
    max_turns: Option<usize>,
) -> Result<RunControlState, FlowError> {
    let (tx, rx) = mpsc::channel::<RunEvent>(64);
    let ui_task = spawn_console_renderer(rx);
    let (thinking, disable_extensions, disable_mcp) = match phase {
        PhaseKind::Step => {
            let t = if step_thinking.trim().is_empty() {
                None
            } else {
                Some(step_thinking.to_string())
            };
            (t, true, true)
        }
        PhaseKind::Plan => (None, true, true),
        PhaseKind::Handoff => (Some("off".to_string()), true, true),
        PhaseKind::Triage | PhaseKind::Complete => (None, false, false),
    };
    let req = PhaseRequest {
        phase,
        prompt,
        repo_dir: opts.repo_dir.clone(),
        skills_dir,
        disable_default_skills,
        disable_extensions,
        disable_mcp,
        tool_access: ToolAccess::Full,
        thinking,
        timeout_sec: opts.timeout_sec,
        max_turns,
    };
    let res = runner.run(req, tx).await;
    let stats = ui_task.await.unwrap_or_default();
    res.map(|_| stats)
}

fn append_progress_diagnostic(repo_dir: &Path, task: Option<&PlanTask>, note: &str) {
    use std::io::Write;
    let progress_path = repo_dir.join("PROGRESS.md");
    let label = task
        .map(|t| match &t.id {
            Some(id) => format!("{id} — {}", t.title),
            None => t.title.clone(),
        })
        .unwrap_or_else(|| "Task".to_string());
    let entry = format!(
        "\n## {label} [{}]\n- **Guardrail**: {note}\n",
        now_timestamp()
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&progress_path)
    {
        let _ = f.write_all(entry.as_bytes());
    }
}

/// Ticks the exact PLAN.md line of `task` (matching `- [ ] **<id>**` or the task title
/// when no id is available), leaving every other line — including other unchecked
/// tasks — untouched.
pub fn tick_task_line(plan_raw: &str, task: &PlanTask) -> String {
    let bold_marker = task.id.as_deref().map(|id| format!("**{id}**"));
    let trailing_newline = plan_raw.ends_with('\n');
    let mut out: Vec<String> = Vec::with_capacity(plan_raw.lines().count());
    let mut ticked = false;
    for line in plan_raw.lines() {
        if !ticked {
            let trimmed = line.trim_start();
            if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
                let matches = match bold_marker.as_deref() {
                    Some(marker) => {
                        rest.contains(marker)
                            || rest.starts_with(&format!(
                                "{}:",
                                bold_marker.as_deref().unwrap_or_default().trim_matches('*')
                            ))
                    }
                    None => !task.title.is_empty() && rest.contains(&task.title),
                };
                if matches {
                    let indent_len = line.len() - trimmed.len();
                    out.push(format!("{}- [x] {}", &line[..indent_len], rest));
                    ticked = true;
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    let mut joined = out.join("\n");
    if trailing_newline {
        joined.push('\n');
    }
    joined
}

fn append_progress_entry(repo_dir: &Path, task: Option<&PlanTask>, verify_cmd: &str) {
    use std::io::Write;
    let progress_path = repo_dir.join("PROGRESS.md");
    let label = task
        .map(|t| match &t.id {
            Some(id) => format!("{id} — {}", t.title),
            None => t.title.clone(),
        })
        .unwrap_or_else(|| "Task".to_string());
    let entry = format!(
        "\n## {label} [{}]\n- **Verify**: `{verify_cmd}` passed (auto-verified by `flow`).\n",
        now_timestamp()
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&progress_path)
    {
        let _ = f.write_all(entry.as_bytes());
    }
    if let Ok(plan_raw) = std::fs::read_to_string(repo_dir.join("PLAN.md")) {
        let next_label = plan::parse_plan(&plan_raw)
            .next_task()
            .and_then(|t| t.id.as_deref().map(str::to_string))
            .unwrap_or_else(|| "done".to_string());
        if let Ok(progress_raw) = std::fs::read_to_string(&progress_path) {
            let updated: String = progress_raw
                .lines()
                .map(|line| {
                    if line.starts_with("Next task:") {
                        format!("Next task: {next_label}")
                    } else {
                        line.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            let _ = std::fs::write(&progress_path, updated);
        }
    }
}

fn repo_file_map(repo_dir: &Path, limit: usize, goal: &str) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(["ls-files"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let files: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "PLAN.md" && *l != "PROGRESS.md")
        .collect();
    if files.is_empty() {
        return None;
    }
    let ranked = crate::context::packer::rank_repo_files(&files, goal);
    let shown: Vec<&str> = ranked.iter().copied().take(limit).collect();
    let mut text = shown.join("\n");
    if files.len() > limit {
        text.push_str(&format!("\n... ({} more files)", files.len() - limit));
    }
    Some(text)
}

fn ensure_progress_initialized(repo_dir: &Path, goal: &str, doc: &PlanDocument) {
    let progress_path = repo_dir.join("PROGRESS.md");
    if progress_path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&progress_path) {
            if !raw.trim().is_empty() {
                return;
            }
        }
    }
    let next_id = doc
        .next_task()
        .and_then(|t| t.id.as_deref())
        .unwrap_or("T1");
    let clean_goal = goal.split_whitespace().collect::<Vec<_>>().join(" ");
    let body = format!("# Progress Log\n\n## Goal\n{clean_goal}\n\nNext task: {next_id}\n");
    let _ = std::fs::write(&progress_path, body);
}

/// Maximum bytes retained from each of stdout and stderr of the verify
/// command before truncation.
const VERIFY_OUTPUT_CAP: usize = 32 * 1024;

/// Wall-clock timeout for verify commands run by [`run_step_verify`].
const VERIFY_TIMEOUT: Duration = Duration::from_secs(300);

/// Run a verify command with an explicit timeout and capped output.
///
/// When a [`HarrietPolicyGate`] is active the command is gated through it
/// first (deny/rewrite semantics, same as the `run_cmd` tool); a denied
/// verify fails closed. The child is spawned via `tokio::process::Command`
/// with `kill_on_drop`, and stdout/stderr are drained concurrently on the
/// Tokio runtime, each capped at [`VERIFY_OUTPUT_CAP`] bytes.
///
/// Returns `(verified, error_tail)` where `error_tail` is empty on success
/// and otherwise the (capped) combined output or failure reason.
pub async fn run_step_verify(
    repo_dir: &Path,
    cmd: &str,
    gate: Option<&HarrietPolicyGate>,
) -> (bool, String) {
    // Gate through the policy engine first when active.
    let effective_cmd = match gate {
        Some(g) => match g.enforce_bash(repo_dir, cmd) {
            Ok(c) => c,
            Err(e) => return (false, format!("verify blocked by policy gate: {e}")),
        },
        None => cmd.to_string(),
    };

    use tokio::io::{AsyncRead, AsyncReadExt};

    async fn drain_limited<R>(mut pipe: Option<R>, cap: usize) -> Vec<u8>
    where
        R: AsyncRead + Unpin,
    {
        let mut buf = Vec::new();
        if let Some(ref mut p) = pipe {
            let _ = p.take(cap as u64).read_to_end(&mut buf).await;
        }
        buf
    }

    let mut child = match tokio::process::Command::new("sh")
        .arg("-c")
        .arg(&effective_cmd)
        .current_dir(repo_dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return (false, format!("failed to spawn verify command: {e}")),
    };

    let stdout_fut = drain_limited(child.stdout.take(), VERIFY_OUTPUT_CAP);
    let stderr_fut = drain_limited(child.stderr.take(), VERIFY_OUTPUT_CAP);
    let wait_fut = child.wait();

    let joined = async { (stdout_fut.await, stderr_fut.await, wait_fut.await) };
    let (stdout, stderr, status) = match tokio::time::timeout(VERIFY_TIMEOUT, joined).await {
        Ok(res) => res,
        Err(_elapsed) => {
            return (
                false,
                format!(
                    "verify command timed out after {}s",
                    VERIFY_TIMEOUT.as_secs()
                ),
            )
        }
    };
    let status = match status {
        Ok(s) => s,
        Err(e) => return (false, format!("failed to wait for verify command: {e}")),
    };

    if status.success() {
        return (true, String::new());
    }

    let stdout = String::from_utf8_lossy(&stdout);
    let stderr = String::from_utf8_lossy(&stderr);
    let combined = format!("{stdout}\n{stderr}");
    let trimmed = combined.trim();
    let tail: String = if trimmed.len() > 1500 {
        trimmed
            .chars()
            .rev()
            .take(1500)
            .collect::<String>()
            .chars()
            .rev()
            .collect()
    } else {
        trimmed.to_string()
    };
    (false, tail)
}
