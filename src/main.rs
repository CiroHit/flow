use std::env;

use clap::{Parser, Subcommand};

use pi_flow::benchmark::BenchmarkManifest;
use pi_flow::config::{
    apply_profile_override, default_global_config_path, expand_tilde, init_project_config,
    load_resolved_config, provider_prompt_tokens, provider_timeout_sec, setup_global_config,
    upgrade_global_config, used_provider, ResolvedConfig,
};
use pi_flow::context::skills::default_skills_root;
use pi_flow::doctor::run_doctor;
use pi_flow::engine::plan::archive_plan_to_spec;
use pi_flow::engine::router::PhaseRouter;
use pi_flow::engine::{run_workflow_with_router, ContextOptions, WorkflowMode, WorkflowOptions};
use pi_flow::error::{ExitCode, FlowError};
use pi_flow::integrations::cato::CatoGate;
use pi_flow::integrations::memory::MemoryClient;
use pi_flow::integrations::picot::{publish_analysis_to_picot, publish_plan_to_picot};
use pi_flow::integrations::version::{parse_bump_request, BumpRequest};
use pi_flow::policy::harriet::HarrietPolicyGate;
use pi_flow::prompts::load_prompt;
use pi_flow::runners::{PhaseKind, PhaseRequest, ToolAccess};
use pi_flow::store::{RunParams, RunStore};
use pi_flow::ui::console::spawn_console_renderer;
use pi_flow::ui::{color, format_duration, format_phase_banner, format_subphase_banner};

/// Write a line to stdout, tolerating a closed pipe (e.g. `flow history | head`)
/// instead of panicking on BrokenPipe.
fn write_stdout_line(line: &str) -> Result<(), FlowError> {
    use std::io::Write;
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    match writeln!(handle, "{line}") {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(FlowError::Io(e)),
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "flow",
    version,
    about = "Deterministic Rust orchestrator for local LLM coding workflows",
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Goal string, or legacy positional command ('loop', 'LOOP', 'resume', 'complete', 'picot')
    pub args: Vec<String>,

    /// Skip confirmation pause after /plan
    #[arg(short = 'y', long = "yes")]
    pub yes: bool,

    /// Skip /plan and resume existing PLAN.md
    #[arg(long = "resume")]
    pub resume: bool,

    /// Run only /plan and stop
    #[arg(long = "plan-only")]
    pub plan_only: bool,

    /// Publish generated PLAN.md as HTML to PicoT after /plan
    #[arg(long = "picot")]
    pub picot: bool,

    /// Also run /complete (push + deploy) after handoff
    #[arg(long = "complete")]
    pub complete: bool,

    /// Max micro-tasks per run (default: 10)
    #[arg(long = "max-steps", value_name = "N")]
    pub max_steps: Option<usize>,

    /// Time budget for the run in seconds
    #[arg(long = "time-budget", value_name = "SECONDS")]
    pub time_budget: Option<u64>,

    /// Token budget for the run
    #[arg(long = "token-budget", value_name = "TOKENS")]
    pub token_budget: Option<u64>,

    /// Show remaining tasks in PLAN.md without running agents
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Optional SemVer bump during complete ('auto', 'patch', 'minor', 'major', 'skip')
    #[arg(long = "bump", value_name = "LEVEL", num_args = 0..=1, default_missing_value = "auto")]
    pub bump: Option<String>,

    /// Override workflow name from config (e.g. local, hybrid, agy)
    #[arg(short = 'w', long = "workflow", value_name = "NAME")]
    pub workflow: Option<String>,

    /// Override profile name from config (e.g. local-fast, agy)
    #[arg(long = "profile", value_name = "NAME")]
    pub profile: Option<String>,

    /// Override only the PLAN phase profile (e.g. agy)
    #[arg(long = "plan-profile", value_name = "NAME")]
    pub plan_profile: Option<String>,

    /// Override only the STEP phase profile and its sizing limits (e.g. local-fast)
    #[arg(long = "step-profile", value_name = "NAME")]
    pub step_profile: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Resume existing PLAN.md (Step Loop -> Handoff)
    Loop {
        /// Optional max steps limit
        max_steps: Option<usize>,
        /// Time budget for the loop in seconds
        #[arg(long = "time-budget", value_name = "SECONDS")]
        time_budget: Option<u64>,
        /// Token budget for the loop
        #[arg(long = "token-budget", value_name = "TOKENS")]
        token_budget: Option<u64>,
        #[arg(long)]
        complete: bool,
        #[arg(long = "dry-run")]
        dry_run: bool,
        /// Override workflow name (e.g. local, hybrid, agy)
        #[arg(short = 'w', long = "workflow", value_name = "NAME")]
        workflow: Option<String>,
        /// Override profile name (e.g. local-fast, agy)
        #[arg(long)]
        profile: Option<String>,
        /// Override only the STEP phase profile and its sizing limits
        #[arg(long = "step-profile", value_name = "NAME")]
        step_profile: Option<String>,
    },
    /// Verify/commit (if needed), push, and deploy
    Complete {
        /// Optional SemVer bump ('auto', 'patch', 'minor', 'major', 'skip')
        #[arg(long = "bump", value_name = "LEVEL", num_args = 0..=1, default_missing_value = "auto")]
        bump: Option<String>,
        /// Accept automatic bump even when commit signals are ambiguous
        #[arg(short = 'y', long = "yes")]
        yes: bool,
        /// Override profile name (e.g. local-fast, agy)
        #[arg(long)]
        profile: Option<String>,
    },
    /// Publish current PLAN.md (+ PROGRESS.md) to PicoT
    Picot,
    /// Create or upgrade global configuration (~/.config/flow/config.toml)
    Setup {
        /// Overwrite existing config.toml from scratch
        #[arg(long)]
        force: bool,
        /// Upgrade existing config.toml in-place preserving custom providers/profiles
        #[arg(long)]
        upgrade: bool,
    },
    /// Initialize .flow.toml in current repository
    Init {
        #[arg(long)]
        force: bool,
    },
    /// Show resolved configuration
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
    /// Manage repository context layer (CONTEXT.md, ADRs, and .flow.toml rules)
    Context {
        #[command(subcommand)]
        action: ContextAction,
    },
    /// Check dependencies, providers, Harriet, and integrations
    Doctor,
    /// Show recent runs from local SQLite store
    History,
    /// Run a strict read-only analysis of the current project
    Analyze {
        /// Analysis question or focus area
        query: String,
        /// Publish the analysis report as HTML to PicoT
        #[arg(long)]
        picot: bool,
        /// Write the Markdown report to a local file
        #[arg(long)]
        out: Option<std::path::PathBuf>,
        /// Override profile name (e.g. local-fast, agy)
        #[arg(long)]
        profile: Option<String>,
    },
    /// Refine a vague idea via 1-shot Q&A into a precise flow goal
    Craft {
        /// Initial rough idea or feature request
        idea: String,
        /// Override profile name (e.g. local-fast, agy)
        #[arg(long)]
        profile: Option<String>,
    },
    /// Archive PLAN.md and PROGRESS.md into docs/specs/YYYY-MM-DD-<slug>.md
    Archive {
        /// Keep PLAN.md and PROGRESS.md after archiving
        #[arg(long)]
        keep: bool,
    },
    /// Export benchmark manifest JSON or print the canonical schema example
    Benchmark {
        #[command(subcommand)]
        action: BenchmarkAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum BenchmarkAction {
    /// Print the canonical example manifest JSON (flow.benchmark.manifest/v1)
    Schema,
    /// Export a JSON manifest for a recorded run (defaults to latest run)
    Manifest {
        /// Specific run ID to export (defaults to most recent run)
        #[arg(long)]
        run_id: Option<String>,
        /// Optional profile name to record in the manifest
        #[arg(long)]
        profile: Option<String>,
        /// Write JSON manifest to a file instead of stdout
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Print resolved configuration as TOML
    Show {
        /// Preview resolved configuration for a specific workflow
        #[arg(short = 'w', long = "workflow", value_name = "NAME")]
        workflow: Option<String>,
        /// Preview resolved configuration for a specific profile
        #[arg(long)]
        profile: Option<String>,
    },
    /// Upgrade global ~/.config/flow/config.toml in-place preserving custom settings
    Upgrade,
}

#[derive(Debug, Subcommand)]
pub enum ContextAction {
    /// Create a compact CONTEXT.md skeleton in the current repository
    Init {
        #[arg(long)]
        force: bool,
    },
    /// Check context layer budgets, referenced rule files, and dead globs
    Check,
    /// Create the next numbered ADR in docs/adr/
    Adr {
        /// Short title of the architectural decision
        title: String,
    },
    /// Generate a diff-driven replace-don't-append prompt to sync CONTEXT.md
    Sync,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let code = run(cli).await;
    std::process::exit(code as i32);
}

async fn run(cli: Cli) -> ExitCode {
    if let Err(err) = dispatch(cli).await {
        eprintln!("Error: {err}");
        return err.exit_code();
    }
    ExitCode::Ok
}

async fn dispatch(cli: Cli) -> Result<(), FlowError> {
    let cwd = env::current_dir()?;
    let global_path = default_global_config_path();

    match cli.command {
        Some(Commands::Setup { force, upgrade }) => {
            let target = global_path.ok_or_else(|| {
                FlowError::Config("could not determine global config directory".into())
            })?;
            if upgrade {
                let (path, notes) = upgrade_global_config(&target)?;
                println!("Upgraded global config: {}", path.display());
                for note in notes {
                    println!("  - {note}");
                }
            } else {
                let created = setup_global_config(&target, force)?;
                println!("Created global config: {}", created.display());
            }
            Ok(())
        }
        Some(Commands::Init { force }) => {
            let created = init_project_config(&cwd, force)?;
            println!("Initialized {}", created.display());
            Ok(())
        }
        Some(Commands::Context { action }) => {
            let repo_dir = std::env::current_dir()?;
            let cfg = load_resolved_config(global_path.as_deref(), &repo_dir)?;
            match action {
                ContextAction::Init { force } => {
                    let path = pi_flow::context::layer::init_context_skeleton(
                        &repo_dir,
                        &cfg.project.context,
                        force,
                    )?;
                    println!("{}", color::ok(&format!("Created {}", path.display())));
                    Ok(())
                }
                ContextAction::Check => {
                    let repo_files: Vec<String> = std::process::Command::new("git")
                        .arg("-C")
                        .arg(&repo_dir)
                        .args(["ls-files"])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| {
                            String::from_utf8_lossy(&o.stdout)
                                .lines()
                                .map(str::to_string)
                                .collect()
                        })
                        .unwrap_or_default();
                    let report = pi_flow::context::layer::check_context_layer(
                        &repo_dir,
                        &cfg.project.context,
                        &repo_files,
                    );
                    if report.context_exists {
                        println!(
                            "Context: `{}` ({} lines, ~{} tokens, {} ADRs)",
                            cfg.project.context.file,
                            report.lines,
                            report.approx_tokens,
                            report.adr_count
                        );
                    }
                    for w in &report.warnings {
                        eprintln!("{}", color::warn(&format!("warn: {w}")));
                    }
                    for e in &report.errors {
                        eprintln!("{}", color::err(&format!("error: {e}")));
                    }
                    if !report.is_ok() {
                        return Err(FlowError::Config(format!(
                            "context check failed with {} error(s)",
                            report.errors.len()
                        )));
                    }
                    println!("{}", color::ok("Context layer check passed."));
                    Ok(())
                }
                ContextAction::Adr { title } => {
                    let path = pi_flow::context::layer::create_adr_file(
                        &repo_dir,
                        &cfg.project.context,
                        &title,
                    )?;
                    println!("{}", color::ok(&format!("Created {}", path.display())));
                    Ok(())
                }
                ContextAction::Sync => {
                    let diff_stat = std::process::Command::new("git")
                        .arg("-C")
                        .arg(&repo_dir)
                        .args(["diff", "--stat", "HEAD~3..HEAD"])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                        .unwrap_or_default();
                    let recent_commits = std::process::Command::new("git")
                        .arg("-C")
                        .arg(&repo_dir)
                        .args(["log", "-n", "5", "--oneline"])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                        .unwrap_or_default();
                    let prompt = pi_flow::context::layer::build_context_sync_prompt(
                        &repo_dir,
                        &cfg.project.context,
                        &diff_stat,
                        &recent_commits,
                    );
                    println!("{prompt}");
                    Ok(())
                }
            }
        }
        Some(Commands::Config { action }) => match action {
            Some(ConfigAction::Upgrade) => {
                let target = global_path.ok_or_else(|| {
                    FlowError::Config("could not determine global config directory".into())
                })?;
                let (path, notes) = upgrade_global_config(&target)?;
                println!("Upgraded global config: {}", path.display());
                for note in notes {
                    println!("  - {note}");
                }
                Ok(())
            }
            Some(ConfigAction::Show { workflow, profile }) => {
                let mut resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
                apply_workflow_override(&mut resolved, workflow)?;
                apply_profile_override(&mut resolved, profile)?;
                let out = toml::to_string_pretty(&resolved)
                    .map_err(|e| FlowError::Config(format!("failed to serialize config: {e}")))?;
                println!("{out}");
                Ok(())
            }
            None => {
                let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
                let out = toml::to_string_pretty(&resolved)
                    .map_err(|e| FlowError::Config(format!("failed to serialize config: {e}")))?;
                println!("{out}");
                Ok(())
            }
        },
        Some(Commands::Doctor) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            run_doctor(&resolved).await
        }
        Some(Commands::History) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            let db_path = expand_tilde(&resolved.global.state.db_path);
            let store = RunStore::open(&db_path)?;
            let runs = store.list_runs(20)?;
            if runs.is_empty() {
                write_stdout_line(&format!("No runs recorded in {}.", db_path.display()))?;
            } else {
                for r in runs {
                    let metrics = store
                        .phase_summary(&r.id)
                        .ok()
                        .filter(|s| !s.is_empty())
                        .map(|s| format!(" ({s})"))
                        .unwrap_or_default();
                    let goal = r
                        .goal
                        .as_deref()
                        .map(|g| g.split_whitespace().collect::<Vec<_>>().join(" "))
                        .unwrap_or_else(|| "-".to_string());
                    let short_goal = if goal.chars().count() > 90 {
                        format!("{}...", goal.chars().take(87).collect::<String>())
                    } else {
                        goal
                    };
                    write_stdout_line(&format!(
                        "{} [{}]{metrics} {} — {short_goal}",
                        r.id, r.status, r.project
                    ))?;
                }
            }
            Ok(())
        }
        Some(Commands::Benchmark { action }) => match action {
            BenchmarkAction::Schema => {
                write_stdout_line(&BenchmarkManifest::example().to_json_pretty()?)?;
                Ok(())
            }
            BenchmarkAction::Manifest {
                run_id,
                profile,
                out,
            } => {
                let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
                let db_path = expand_tilde(&resolved.global.state.db_path);
                let store = RunStore::open(&db_path)?;
                let run = match run_id {
                    Some(id) => store
                        .get_run(&id)?
                        .ok_or_else(|| FlowError::Config(format!("run not found: {id}")))?,
                    None => store
                        .list_runs(1)?
                        .into_iter()
                        .next()
                        .ok_or_else(|| FlowError::Config("no runs recorded in store".into()))?,
                };
                let phases = store.list_phases(&run.id)?;
                let params = store.get_run_params(&run.id)?;
                let manifest = BenchmarkManifest::from_run(
                    &run,
                    &phases,
                    params.as_ref(),
                    &resolved,
                    profile.as_deref(),
                );
                if let Some(path) = out {
                    manifest.write_to_file(&path)?;
                    write_stdout_line(&format!("Wrote benchmark manifest: {}", path.display()))?;
                } else {
                    write_stdout_line(&manifest.to_json_pretty()?)?;
                }
                Ok(())
            }
        },
        Some(Commands::Analyze {
            query,
            picot,
            out,
            profile,
        }) => {
            let mut resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            apply_profile_override(&mut resolved, profile)?;
            let router = PhaseRouter::from_config(&resolved)?;
            let template = load_prompt("analyze")?;
            let prompt = template.replace("$@", &query);

            let started = std::time::Instant::now();
            println!(
                "{}",
                color::banner(&pi_flow::ui::format_startup_header(
                    &resolved.active_profile_name,
                    &resolved.project_name
                ))
            );
            println!(
                "{}",
                color::banner(&format_phase_banner(
                    "ANALYZE",
                    Some(&format!(
                        "read-only | profile: {}",
                        resolved.active_profile_name
                    ))
                ))
            );
            let output_text =
                run_readonly_prompt(&router, &cwd, prompt, provider_timeout_sec(&resolved)).await?;

            println!(
                "\n{}",
                color::dim(&format!(
                    "✓ ANALYZE finished in {}",
                    format_duration(started.elapsed())
                ))
            );

            if let Some(path) = out {
                std::fs::write(&path, &output_text)?;
                println!(
                    "{}",
                    color::ok(&format!("✓ Saved analysis to {}", path.display()))
                );
            }

            if picot {
                let res = publish_analysis_to_picot(
                    &cwd,
                    &resolved.global.integrations.picot.url,
                    &resolved.project_name,
                    &query,
                    &output_text,
                )
                .await?;
                println!(
                    "{}",
                    color::ok(&format!("✓ PicoT Analysis URL: {}", res.document_url))
                );
                println!(
                    "{}",
                    color::dim(&format!(
                        "  Tags: {} ({}, sha256={} verified)",
                        res.tags,
                        res.status,
                        &res.sha256[..12.min(res.sha256.len())]
                    ))
                );
            }

            Ok(())
        }
        Some(Commands::Craft { idea, profile }) => {
            use std::io::{self, Write};

            let mut resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            apply_profile_override(&mut resolved, profile)?;
            let router = PhaseRouter::from_config(&resolved)?;
            let timeout_sec = provider_timeout_sec(&resolved);

            let q_started = std::time::Instant::now();
            println!(
                "{}",
                color::banner(&format_phase_banner(
                    "CRAFT [1/2] Context & Questions",
                    Some(&format!(
                        "read-only | profile: {}",
                        resolved.active_profile_name
                    ))
                ))
            );
            let q_prompt = load_prompt("craft_questions")?.replace("$@", &idea);
            let questions = run_readonly_prompt(&router, &cwd, q_prompt, timeout_sec).await?;
            println!(
                "\n{}",
                color::dim(&format!(
                    "✓ Questions ready in {}",
                    format_duration(q_started.elapsed())
                ))
            );

            println!("{}", color::step(&format_subphase_banner("Your Answers")));
            print!("Answers (e.g. \"1A, 2B\" or Enter for recommended): ");
            io::stdout().flush().map_err(FlowError::Io)?;
            let mut answers = String::new();
            io::stdin().read_line(&mut answers).map_err(FlowError::Io)?;
            let answers = if answers.trim().is_empty() {
                "Accept all recommended options (A).".to_string()
            } else {
                answers.trim().to_string()
            };

            let s_started = std::time::Instant::now();
            println!(
                "{}",
                color::banner(&format_phase_banner("CRAFT [2/2] Goal Synthesis", None))
            );
            let s_prompt = load_prompt("craft_synthesize")?
                .replace("$IDEA", &idea)
                .replace("$QUESTIONS", questions.trim())
                .replace("$ANSWERS", &answers);
            let raw_goal = run_readonly_prompt(&router, &cwd, s_prompt, timeout_sec).await?;
            let goal = sanitize_crafted_goal(&raw_goal);
            if goal.is_empty() {
                return Err(FlowError::Usage(
                    "craft did not produce a non-empty goal".into(),
                ));
            }
            println!(
                "\n{}",
                color::dim(&format!(
                    "✓ Synthesized in {}",
                    format_duration(s_started.elapsed())
                ))
            );

            println!("{}", color::step(&format_subphase_banner("Ready Goal")));
            println!("  flow \"{goal}\"\n");
            print!("Start this workflow now? [y/N]: ");
            io::stdout().flush().map_err(FlowError::Io)?;
            let mut confirm = String::new();
            io::stdin().read_line(&mut confirm).map_err(FlowError::Io)?;
            let c = confirm.trim().to_lowercase();
            if matches!(c.as_str(), "y" | "yes") {
                let opts = WorkflowOptions {
                    mode: WorkflowMode::PlanAndLoop,
                    goal: Some(goal),
                    plan_only: false,
                    yes: false,
                    publish_picot: false,
                    run_complete: false,
                    max_steps: resolved.active_profile.max_steps,
                    repo_dir: cwd,
                    timeout_sec,
                    time_budget_sec: None,
                    token_budget: None,
                };
                execute_workflow(opts, &resolved).await?;
            }

            Ok(())
        }
        Some(Commands::Archive { keep }) => {
            match archive_plan_to_spec(&cwd, keep)? {
                Some(spec_path) => {
                    let rel = spec_path.strip_prefix(&cwd).unwrap_or(&spec_path);
                    println!(
                        "{}",
                        color::ok(&format!("✓ Archived specification: {}", rel.display()))
                    );
                }
                None => {
                    println!("{}", color::dim("No PLAN.md found to archive."));
                }
            }
            Ok(())
        }
        Some(Commands::Picot) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            let res = publish_plan_to_picot(
                &cwd,
                &resolved.global.integrations.picot.url,
                &resolved.project_name,
            )
            .await?;
            println!("PicoT Plan URL: {}", res.document_url);
            println!(
                "Tags: {} ({}, sha256={} verified)",
                res.tags,
                res.status,
                &res.sha256[..12.min(res.sha256.len())]
            );
            Ok(())
        }
        Some(Commands::Loop {
            max_steps,
            time_budget,
            token_budget,
            complete,
            dry_run,
            workflow,
            profile,
            step_profile,
        }) => {
            let mut resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            apply_workflow_override(&mut resolved, workflow)?;
            apply_profile_override(&mut resolved, profile)?;
            apply_phase_profile_overrides(&mut resolved, None, step_profile)?;
            let opts = WorkflowOptions {
                mode: if dry_run {
                    WorkflowMode::DryRun
                } else {
                    WorkflowMode::LoopOnly
                },
                goal: None,
                plan_only: false,
                yes: true,
                publish_picot: false,
                run_complete: complete,
                max_steps: max_steps.unwrap_or(resolved.active_profile.max_steps),
                repo_dir: cwd,
                timeout_sec: provider_timeout_sec(&resolved),
                time_budget_sec: time_budget,
                token_budget,
            };
            execute_workflow(opts, &resolved).await
        }
        Some(Commands::Complete { bump, yes, profile }) => {
            let mut resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            apply_profile_override(&mut resolved, profile)?;
            let parsed_bump = bump.as_deref().map(parse_bump_request).transpose()?;
            let opts = WorkflowOptions {
                mode: WorkflowMode::CompleteOnly,
                goal: None,
                plan_only: false,
                yes,
                publish_picot: false,
                run_complete: true,
                max_steps: 1,
                repo_dir: cwd,
                timeout_sec: provider_timeout_sec(&resolved),
                time_budget_sec: None,
                token_budget: None,
            };
            execute_workflow_with_bump(opts, &resolved, parsed_bump).await
        }
        None => {
            if cli.args.is_empty() && !cli.resume && !cli.dry_run {
                use clap::CommandFactory;
                Cli::command().print_help().map_err(FlowError::Io)?;
                println!();
                return Ok(());
            }
            let first_lower = cli.args.first().map(|s| s.to_lowercase());
            let mut resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            apply_workflow_override(&mut resolved, cli.workflow.clone())?;
            apply_profile_override(&mut resolved, cli.profile.clone())?;
            apply_phase_profile_overrides(
                &mut resolved,
                cli.plan_profile.clone(),
                cli.step_profile.clone(),
            )?;
            if first_lower.as_deref() == Some("picot") && cli.args.len() == 1 {
                let res = publish_plan_to_picot(
                    &cwd,
                    &resolved.global.integrations.picot.url,
                    &resolved.project_name,
                )
                .await?;
                println!("PicoT Plan URL: {}", res.document_url);
                println!(
                    "Tags: {} ({}, sha256={} verified)",
                    res.tags,
                    res.status,
                    &res.sha256[..12.min(res.sha256.len())]
                );
                return Ok(());
            }

            let (mode, goal, max_steps) = if first_lower.as_deref() == Some("complete") {
                (WorkflowMode::CompleteOnly, None, 1)
            } else if cli.dry_run {
                let g = if matches!(first_lower.as_deref(), Some("loop" | "resume")) {
                    None
                } else {
                    Some(cli.args.join(" ")).filter(|s| !s.is_empty())
                };
                (
                    WorkflowMode::DryRun,
                    g,
                    cli.max_steps.unwrap_or(resolved.active_profile.max_steps),
                )
            } else if cli.resume || matches!(first_lower.as_deref(), Some("loop" | "resume")) {
                let positional_max = cli.args.get(1).and_then(|s| s.parse::<usize>().ok());
                (
                    WorkflowMode::LoopOnly,
                    None,
                    cli.max_steps
                        .or(positional_max)
                        .unwrap_or(resolved.active_profile.max_steps),
                )
            } else {
                let g = cli.args.join(" ");
                (
                    WorkflowMode::PlanAndLoop,
                    if g.is_empty() { None } else { Some(g) },
                    cli.max_steps.unwrap_or(resolved.active_profile.max_steps),
                )
            };

            let opts = WorkflowOptions {
                mode,
                goal,
                plan_only: cli.plan_only,
                yes: cli.yes,
                publish_picot: cli.picot || resolved.global.integrations.picot.auto_publish_plan,
                run_complete: cli.complete,
                max_steps,
                repo_dir: cwd,
                timeout_sec: provider_timeout_sec(&resolved),
                time_budget_sec: cli.time_budget,
                token_budget: cli.token_budget,
            };
            let parsed_bump = cli.bump.as_deref().map(parse_bump_request).transpose()?;
            execute_workflow_with_bump(opts, &resolved, parsed_bump).await
        }
    }
}

async fn execute_workflow(
    opts: WorkflowOptions,
    resolved: &ResolvedConfig,
) -> Result<(), FlowError> {
    execute_workflow_with_bump(opts, resolved, None).await
}

async fn execute_workflow_with_bump(
    opts: WorkflowOptions,
    resolved: &ResolvedConfig,
    bump: Option<BumpRequest>,
) -> Result<(), FlowError> {
    let picot_url = resolved.global.integrations.picot.url.clone();
    let proj_name = resolved.project_name.clone();
    let router = PhaseRouter::from_config(resolved)?;
    let mut ctx_opts = context_options_from(resolved);
    ctx_opts.bump = bump;
    ctx_opts.time_budget_sec = opts.time_budget_sec;
    ctx_opts.token_budget = opts.token_budget;

    let mode_label = match opts.mode {
        WorkflowMode::PlanAndLoop => "plan_and_loop",
        WorkflowMode::LoopOnly => "loop",
        WorkflowMode::CompleteOnly => "complete",
        WorkflowMode::DryRun => "dry_run",
    };
    let db_path = expand_tilde(&resolved.global.state.db_path);
    let store = RunStore::open(&db_path).ok();
    let run_id = store
        .as_ref()
        .and_then(|s| {
            s.create_run(
                &proj_name,
                &opts.repo_dir.display().to_string(),
                opts.goal.as_deref(),
                mode_label,
                "running",
            )
            .ok()
        })
        .map(|r| r.id);

    if let (Some(s), Some(id)) = (store.as_ref(), run_id.as_deref()) {
        let provider = used_provider(resolved);
        let run_params = RunParams {
            temperature: provider.map(|p| p.temperature as f64),
            top_p: provider.map(|p| p.top_p as f64),
            max_tokens: provider.map(|p| p.max_tokens as i64),
            thinking_token_budget: None,
            stream: None,
            max_turns: Some(resolved.active_profile.max_steps as i64),
            time_budget_seconds: opts.time_budget_sec.map(|v| v as i64),
            token_budget: opts.token_budget.map(|v| v as i64),
            token_budget_seconds: None,
        };
        let _ = s.set_run_params(id, &run_params);
    }

    let phase_id = match (store.as_ref(), run_id.as_deref()) {
        (Some(s), Some(id)) => s
            .record_phase_start(id, mode_label, &resolved.active_profile_name)
            .ok(),
        _ => None,
    };

    let usage_totals = std::sync::Arc::new(std::sync::Mutex::new(
        pi_flow::runners::usage::TokenUsage::default(),
    ));
    ctx_opts.usage_totals = Some(std::sync::Arc::clone(&usage_totals));
    ctx_opts.run_id = run_id.clone();
    ctx_opts.db_path = Some(db_path.clone());

    let res = run_workflow_with_router(opts, ctx_opts, &router, move |dir| {
        let url = picot_url.clone();
        let proj = proj_name.clone();
        Box::pin(async move {
            let res = publish_plan_to_picot(dir, &url, &proj).await?;
            println!("PicoT Plan URL: {}", res.document_url);
            println!(
                "Tags: {} ({}, sha256={} verified)",
                res.tags,
                res.status,
                &res.sha256[..12.min(res.sha256.len())]
            );
            Ok(())
        })
    })
    .await;

    if let (Some(s), Some(id)) = (store.as_ref(), run_id.as_deref()) {
        let final_status = match &res {
            Ok(_) => "completed",
            Err(FlowError::Stalled) => "stalled",
            Err(err) => {
                let seq = s
                    .list_events_since(id, 0)
                    .map(|v| v.last().map(|e| e.seq + 1).unwrap_or(1))
                    .unwrap_or(1);
                let payload = serde_json::json!({ "error": err.to_string() }).to_string();
                let _ = s.append_event(id, seq, "run_failed", &payload);
                "failed"
            }
        };
        let _ = s.update_run_status(id, final_status);
        if let Some(pid) = phase_id {
            if let Ok(u) = usage_totals.lock() {
                if !u.is_empty() {
                    let _ = s.record_phase_usage(
                        pid,
                        u.prompt_tokens,
                        u.cached_tokens,
                        u.completion_tokens,
                        u.reasoning_tokens,
                    );
                }
            }
            let exit_code = if res.is_ok() { 0 } else { 1 };
            let _ = s.record_phase_end(pid, final_status, exit_code);
        }
    }

    res.map(|_| ())
}

fn context_options_from(cfg: &ResolvedConfig) -> ContextOptions {
    let provider_prompt_tokens = provider_prompt_tokens(cfg);
    let budget = cfg
        .active_profile
        .context_window
        .map(pi_flow::context::budget::ContextBudget::for_window);
    let max_prompt_tokens = cfg
        .active_profile
        .max_prompt_tokens
        .or(budget.map(|b| b.max_prompt_tokens))
        .unwrap_or(provider_prompt_tokens);
    let max_files_per_step = match budget {
        Some(b)
            if cfg.active_profile.max_files_per_step
                == pi_flow::config::DEFAULT_MAX_FILES_PER_STEP =>
        {
            b.max_files_per_step
        }
        _ => cfg.active_profile.max_files_per_step,
    };
    let max_chars_per_file = cfg
        .active_profile
        .max_chars_per_file
        .or(budget.map(|b| b.max_chars_per_file));
    ContextOptions {
        max_prompt_tokens,
        max_files_per_step,
        max_chars_per_file,
        max_skills_per_step: cfg.active_profile.max_skills_per_step,
        pinned_skills: cfg.project.pinned_skills.clone(),
        skills_root: default_skills_root(),
        memory_client: Some(MemoryClient {
            ph_enabled: cfg.global.integrations.memory.ph_enabled,
            ..MemoryClient::default()
        }),
        cato_gate: Some(CatoGate::from_config(&cfg.global.integrations.cato)),
        harriet_gate: Some(HarrietPolicyGate::from_config(&cfg.global.harriet)),
        project_config: cfg.project.clone(),
        project_name: cfg.project_name.clone(),
        step_thinking: cfg.active_profile.step_thinking.clone(),
        bump: None,
        usage_totals: None,
        time_budget_sec: None,
        token_budget: None,
        run_id: None,
        db_path: None,
    }
}

fn apply_workflow_override(
    resolved: &mut ResolvedConfig,
    workflow: Option<String>,
) -> Result<(), FlowError> {
    if let Some(wf_name) = workflow {
        let wf = resolved
            .global
            .workflows
            .get(&wf_name)
            .cloned()
            .ok_or_else(|| FlowError::Config(format!("unknown workflow '{wf_name}' in config")))?;
        let step_prof = resolved
            .global
            .profiles
            .get(&wf.step)
            .cloned()
            .ok_or_else(|| {
                FlowError::Config(format!(
                    "unknown step profile '{}' in workflow '{wf_name}'",
                    wf.step
                ))
            })?;
        resolved.active_profile_name = wf.step.clone();
        resolved.active_profile = step_prof;
        resolved.active_workflow_name = Some(wf_name.clone());
        resolved.active_workflow = Some(wf);
        resolved.project.workflow = Some(wf_name);
    }
    Ok(())
}

fn runner_with_profile_model(runner: &str, model: Option<&str>) -> String {
    if runner.contains('@') || runner.starts_with("native:") {
        return runner.to_string();
    }
    match model.map(str::trim).filter(|m| !m.is_empty()) {
        Some(m) => format!("{runner}@{m}"),
        None => runner.to_string(),
    }
}

fn apply_phase_profile_overrides(
    resolved: &mut ResolvedConfig,
    plan_profile: Option<String>,
    step_profile: Option<String>,
) -> Result<(), FlowError> {
    if let Some(plan_name) = plan_profile {
        let prof = resolved.global.profiles.get(&plan_name).ok_or_else(|| {
            FlowError::Config(format!("unknown plan profile '{plan_name}' in config"))
        })?;
        resolved.active_profile.plan_runner =
            runner_with_profile_model(&prof.plan_runner, prof.model.as_deref());
        if let Some(wf) = resolved.active_workflow.as_mut() {
            wf.plan = plan_name.clone();
        }
    }
    if let Some(step_name) = step_profile {
        let prof = resolved
            .global
            .profiles
            .get(&step_name)
            .cloned()
            .ok_or_else(|| {
                FlowError::Config(format!("unknown step profile '{step_name}' in config"))
            })?;
        resolved.active_profile.step_runner =
            runner_with_profile_model(&prof.step_runner, prof.model.as_deref());
        resolved.active_profile.max_files_per_step = prof.max_files_per_step;
        resolved.active_profile.max_skills_per_step = prof.max_skills_per_step;
        resolved.active_profile.max_steps = prof.max_steps;
        resolved.active_profile.max_prompt_tokens = prof.max_prompt_tokens;
        resolved.active_profile.max_chars_per_file = prof.max_chars_per_file;
        resolved.active_profile.context_window = prof.context_window;
        resolved.active_profile.step_thinking = prof.step_thinking;
        if let Some(wf) = resolved.active_workflow.as_mut() {
            wf.step = step_name.clone();
        }
    }
    Ok(())
}

async fn run_readonly_prompt(
    router: &PhaseRouter,
    repo_dir: &std::path::Path,
    prompt: String,
    timeout_sec: u64,
) -> Result<String, FlowError> {
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    let render_handle = spawn_console_renderer(rx);
    let result = router
        .for_phase(PhaseKind::Plan)
        .run(
            PhaseRequest {
                phase: PhaseKind::Plan,
                prompt,
                repo_dir: repo_dir.to_path_buf(),
                skills_dir: None,
                disable_default_skills: true,
                disable_extensions: true,
                disable_mcp: true,
                tool_access: ToolAccess::ReadOnly,
                tools_allowlist: Some("read,grep,find,ls".to_string()),
                thinking: Some("low".to_string()),
                timeout_sec,
                max_turns: None,
            },
            tx,
        )
        .await?;
    let _ = render_handle.await;
    Ok(result.output_text)
}

fn sanitize_crafted_goal(raw: &str) -> String {
    let collapsed = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("```"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut s = collapsed.trim().to_string();
    if let Some(rest) = s.strip_prefix("flow ") {
        s = rest.trim().to_string();
    }
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('`') && s.ends_with('`') && s.len() >= 2)
    {
        s = s[1..s.len() - 1].trim().to_string();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::sanitize_crafted_goal;

    #[test]
    fn sanitize_strips_flow_prefix_quotes_and_fences() {
        assert_eq!(
            sanitize_crafted_goal("```bash\nflow \"Add CSV export in RecipesClient\"\n```"),
            "Add CSV export in RecipesClient"
        );
        assert_eq!(
            sanitize_crafted_goal("Add unit tests\nin tests/recipes.test.ts"),
            "Add unit tests in tests/recipes.test.ts"
        );
    }

    #[test]
    fn cli_parses_top_level_profile_override() {
        use clap::Parser;
        let cli = super::Cli::try_parse_from([
            "flow",
            "--profile",
            "agy",
            "--plan-profile",
            "agy",
            "--step-profile",
            "local-fast",
            "test goal",
        ])
        .unwrap();
        assert_eq!(cli.profile.as_deref(), Some("agy"));
        assert_eq!(cli.plan_profile.as_deref(), Some("agy"));
        assert_eq!(cli.step_profile.as_deref(), Some("local-fast"));
        assert_eq!(cli.args, vec!["test goal"]);
    }
}
