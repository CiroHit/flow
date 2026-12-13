pub mod plan;
pub mod router;

use std::future::Future;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use tokio::sync::mpsc;

use crate::context::packer::{pack_context, PackRequest};
use crate::context::skills::{scan_skills_dir, select_skills, stage_selected_skills};
use crate::engine::plan::PlanDocument;
use crate::engine::router::PhaseRouter;
use crate::error::FlowError;
use crate::integrations::memory::MemoryClient;
use crate::prompts;
use crate::runners::{PhaseKind, PhaseRequest, PhaseRunner, RunEvent};
use crate::ui::console::spawn_console_renderer;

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
}

#[derive(Debug, Clone)]
pub struct ContextOptions {
    pub max_prompt_tokens: usize,
    pub max_files_per_step: usize,
    pub max_skills_per_step: usize,
    pub pinned_skills: Vec<String>,
    pub skills_root: Option<PathBuf>,
    pub memory_client: Option<MemoryClient>,
    pub project_name: String,
}

impl Default for ContextOptions {
    fn default() -> Self {
        Self {
            max_prompt_tokens: 28_000,
            max_files_per_step: 3,
            max_skills_per_step: 3,
            pinned_skills: Vec::new(),
            skills_root: None,
            memory_client: None,
            project_name: "project".to_string(),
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
        println!("=== COMPLETE (commit + push + deploy) ===");
        let prompt = prompts::load_prompt("complete")?;
        invoke_phase(runner, PhaseKind::Complete, prompt, &opts, None).await?;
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
        println!("=== COMPLETE (commit + push + deploy) ===");
        let prompt = prompts::load_prompt("complete")?;
        invoke_phase(
            router.for_phase(PhaseKind::Complete),
            PhaseKind::Complete,
            prompt,
            &opts,
            None,
        )
        .await?;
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
        println!("Next: {}", next.raw_line.trim());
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
    println!("=== [1/3] PLAN ===");
    let template = prompts::load_prompt("plan")?;
    let mut prompt = template.replace("$@", goal);
    if let Some(mem) = &ctx_opts.memory_client {
        if let Some(ctx) = mem.fetch_context(&ctx_opts.project_name, goal).await {
            prompt.push_str(&format!("\n\n## Historical Context\n{ctx}"));
        }
    }
    invoke_phase(plan_runner, PhaseKind::Plan, prompt, opts, None).await?;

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

    println!("\n--- Generated PLAN.md ({remaining} tasks) ---");
    for task in doc.tasks.iter().filter(|t| !t.done) {
        println!("{}", task.raw_line);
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
        print!("Press Enter to start step loop (or Ctrl+C to abort)... ");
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
    let all_skills = match &ctx_opts.skills_root {
        Some(root) => scan_skills_dir(root).unwrap_or_default(),
        None => Vec::new(),
    };

    let mut stalled = false;
    let mut steps_run = 0;

    println!("=== [2/3] STEP LOOP (max {}) ===", opts.max_steps);
    for i in 1..=opts.max_steps {
        let doc = PlanDocument::from_file(plan_path)?;
        let before = doc.count_remaining();
        if before == 0 {
            break;
        }
        println!("--- Step {i}/{} (remaining: {before}) ---", opts.max_steps);
        let next = doc.next_task();
        if let Some(t) = next {
            println!("Next: {}", t.raw_line.trim());
        }

        let packed = pack_context(&PackRequest {
            base_prompt: &step_prompt,
            repo_dir: &opts.repo_dir,
            task: next,
            progress_tail_lines: 25,
            max_prompt_tokens: ctx_opts.max_prompt_tokens,
            max_files_per_step: ctx_opts.max_files_per_step,
            extra_context: None,
        });
        for w in &packed.warnings {
            eprintln!("Context warning: {w}");
        }

        let staged_dir = if !all_skills.is_empty() {
            let query = next.map(|t| t.title.as_str()).unwrap_or("");
            let chosen = select_skills(
                &all_skills,
                query,
                &ctx_opts.pinned_skills,
                ctx_opts.max_skills_per_step,
            );
            stage_selected_skills(&chosen)?
        } else {
            None
        };

        let skills_path = staged_dir.as_ref().map(|d| d.path().to_path_buf());
        invoke_phase(
            step_runner,
            PhaseKind::Step,
            packed.prompt,
            opts,
            skills_path,
        )
        .await?;
        drop(staged_dir);
        steps_run += 1;

        let after = PlanDocument::from_file(plan_path)?.count_remaining();
        if after >= before {
            eprintln!(
                "Warning: task count did not decrease (before={before}, after={after}). Triggering handoff."
            );
            stalled = true;
            break;
        }
    }

    println!("=== [3/3] HANDOFF ===");
    invoke_phase(
        handoff_runner,
        PhaseKind::Handoff,
        handoff_prompt,
        opts,
        None,
    )
    .await?;

    if stalled {
        return Err(FlowError::Stalled);
    }

    let final_remaining = PlanDocument::from_file(plan_path)?.count_remaining();
    if final_remaining == 0 {
        println!("Done: all tasks completed and handoff recorded in PROGRESS.md.");
        if opts.run_complete {
            println!("=== [4/4] COMPLETE (push + deploy) ===");
            let complete_prompt = prompts::load_prompt("complete")?;
            invoke_phase(
                complete_runner,
                PhaseKind::Complete,
                complete_prompt,
                opts,
                None,
            )
            .await?;
            return Ok(WorkflowOutcome::CompletedWithDeploy { steps_run });
        }
    } else {
        println!(
            "Paused after {} step(s) (remaining: {final_remaining}). Resume with: pi-flow loop",
            opts.max_steps
        );
    }

    Ok(WorkflowOutcome::Completed {
        steps_run,
        remaining: final_remaining,
    })
}

async fn invoke_phase(
    runner: &dyn PhaseRunner,
    phase: PhaseKind,
    prompt: String,
    opts: &WorkflowOptions,
    skills_dir: Option<PathBuf>,
) -> Result<(), FlowError> {
    let (tx, rx) = mpsc::channel::<RunEvent>(64);
    let ui_task = spawn_console_renderer(rx);
    let req = PhaseRequest {
        phase,
        prompt,
        repo_dir: opts.repo_dir.clone(),
        skills_dir,
        timeout_sec: opts.timeout_sec,
    };
    let res = runner.run(req, tx).await;
    let _ = ui_task.await;
    res.map(|_| ())
}
