pub mod plan;

use std::future::Future;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;

use tokio::sync::mpsc;

use crate::engine::plan::PlanDocument;
use crate::error::FlowError;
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

    if opts.mode == WorkflowMode::DryRun {
        if !plan_path.is_file() {
            println!("Dry run: no PLAN.md in {}.", opts.repo_dir.display());
            if let Some(goal) = &opts.goal {
                println!("Would run /plan for: {goal}");
            }
            return Ok(WorkflowOutcome::DryRun { remaining: 0 });
        }
        let doc = PlanDocument::from_file(&plan_path)?;
        let remaining = doc.count_remaining();
        println!(
            "Dry run: {remaining} unchecked task(s) in PLAN.md (max_steps={}).",
            opts.max_steps
        );
        if let Some(next) = doc.next_task() {
            println!("Next: {}", next.raw_line.trim());
        }
        return Ok(WorkflowOutcome::DryRun { remaining });
    }

    if opts.mode == WorkflowMode::CompleteOnly {
        println!("=== COMPLETE (commit + push + deploy) ===");
        let prompt = prompts::load_prompt("complete")?;
        invoke_phase(runner, PhaseKind::Complete, prompt, &opts).await?;
        return Ok(WorkflowOutcome::CompletedWithDeploy { steps_run: 0 });
    }

    if opts.mode == WorkflowMode::PlanAndLoop {
        let goal = opts.goal.as_deref().ok_or_else(|| {
            FlowError::Usage("provide a goal or use 'loop' with an existing PLAN.md".into())
        })?;
        println!("=== [1/3] PLAN ===");
        let template = prompts::load_prompt("plan")?;
        let prompt = template.replace("$@", goal);
        invoke_phase(runner, PhaseKind::Plan, prompt, &opts).await?;

        if !plan_path.is_file() {
            return Err(FlowError::Runner(
                "/plan did not produce PLAN.md in repository".into(),
            ));
        }
        let doc = PlanDocument::from_file(&plan_path)?;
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
            return Ok(WorkflowOutcome::PlanOnly { remaining });
        }

        if !opts.yes {
            print!("Press Enter to start step loop (or Ctrl+C to abort)... ");
            let _ = io::stdout().flush();
            let mut buf = String::new();
            io::stdin().read_line(&mut buf)?;
        }
    }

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

    println!("=== [2/3] STEP LOOP (max {}) ===", opts.max_steps);
    for i in 1..=opts.max_steps {
        let doc = PlanDocument::from_file(&plan_path)?;
        let before = doc.count_remaining();
        if before == 0 {
            break;
        }
        println!("--- Step {i}/{} (remaining: {before}) ---", opts.max_steps);
        if let Some(next) = doc.next_task() {
            println!("Next: {}", next.raw_line.trim());
        }

        invoke_phase(runner, PhaseKind::Step, step_prompt.clone(), &opts).await?;
        steps_run += 1;

        let after = PlanDocument::from_file(&plan_path)?.count_remaining();
        if after >= before {
            eprintln!(
                "Warning: task count did not decrease (before={before}, after={after}). Triggering handoff."
            );
            stalled = true;
            break;
        }
    }

    println!("=== [3/3] HANDOFF ===");
    invoke_phase(runner, PhaseKind::Handoff, handoff_prompt, &opts).await?;

    if stalled {
        return Err(FlowError::Stalled);
    }

    let final_remaining = PlanDocument::from_file(&plan_path)?.count_remaining();
    if final_remaining == 0 {
        println!("Done: all tasks completed and handoff recorded in PROGRESS.md.");
        if opts.run_complete {
            println!("=== [4/4] COMPLETE (push + deploy) ===");
            let complete_prompt = prompts::load_prompt("complete")?;
            invoke_phase(runner, PhaseKind::Complete, complete_prompt, &opts).await?;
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
) -> Result<(), FlowError> {
    let (tx, rx) = mpsc::channel::<RunEvent>(64);
    let ui_task = spawn_console_renderer(rx);
    let req = PhaseRequest {
        phase,
        prompt,
        repo_dir: opts.repo_dir.clone(),
        skills_dir: None,
        timeout_sec: opts.timeout_sec,
    };
    let res = runner.run(req, tx).await;
    let _ = ui_task.await;
    res.map(|_| ())
}
