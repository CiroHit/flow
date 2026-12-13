use std::env;

use clap::{Parser, Subcommand};

use pi_flow::config::{
    default_global_config_path, expand_tilde, init_project_config, load_resolved_config,
    setup_global_config, ResolvedConfig,
};
use pi_flow::context::skills::default_skills_root;
use pi_flow::daemon::client::DaemonClient;
use pi_flow::daemon::{serve_daemon, CreateRunRequest};
use pi_flow::doctor::run_doctor;
use pi_flow::engine::router::PhaseRouter;
use pi_flow::engine::{run_workflow_with_router, ContextOptions, WorkflowMode, WorkflowOptions};
use pi_flow::error::{ExitCode, FlowError};
use pi_flow::integrations::cato::CatoGate;
use pi_flow::integrations::memory::MemoryClient;
use pi_flow::integrations::picot::publish_plan_to_picot;
use pi_flow::policy::harriet::HarrietPolicyGate;

#[derive(Debug, Parser)]
#[command(
    name = "flow",
    version,
    about = "Deterministic Rust orchestrator & daemon for local LLM coding workflows",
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

    /// Show remaining tasks in PLAN.md without running agents
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Bypass daemon and run directly in this process
    #[arg(long = "local")]
    pub local: bool,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Resume existing PLAN.md (Step Loop -> Handoff)
    Loop {
        /// Optional max steps limit
        max_steps: Option<usize>,
        #[arg(long)]
        complete: bool,
        #[arg(long = "dry-run")]
        dry_run: bool,
        #[arg(long)]
        local: bool,
    },
    /// Verify/commit (if needed), push, and deploy
    Complete {
        #[arg(long)]
        local: bool,
    },
    /// Publish current PLAN.md (+ PROGRESS.md) to PicoT
    Picot,
    /// Create default global configuration (~/.config/pi-flow/config.toml)
    Setup {
        #[arg(long)]
        force: bool,
    },
    /// Initialize .pi-flow.toml in current repository
    Init {
        #[arg(long)]
        force: bool,
    },
    /// Show resolved configuration
    Config {
        #[command(subcommand)]
        action: Option<ConfigAction>,
    },
    /// Check dependencies, providers, Harriet, and integrations
    Doctor,
    /// Manage background daemon (pi-flowd)
    Daemon {
        #[command(subcommand)]
        action: DaemonAction,
    },
    /// Show recent runs or a specific run status
    Status { run_id: Option<String> },
    /// Stream events from a daemon run
    Attach { run_id: String },
    /// Approve a run waiting after /plan
    Approve { run_id: String },
    /// Cancel a running daemon run
    Cancel { run_id: String },
}

#[derive(Debug, Subcommand)]
pub enum DaemonAction {
    /// Start pi-flowd in foreground
    Start,
    /// Check daemon health
    Status,
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Print resolved configuration as TOML
    Show,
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
        Some(Commands::Setup { force }) => {
            let target = global_path.ok_or_else(|| {
                FlowError::Config("could not determine global config directory".into())
            })?;
            let created = setup_global_config(&target, force)?;
            println!("Created global config: {}", created.display());
            Ok(())
        }
        Some(Commands::Init { force }) => {
            let created = init_project_config(&cwd, force)?;
            println!("Initialized {}", created.display());
            Ok(())
        }
        Some(Commands::Config { .. }) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            let out = toml::to_string_pretty(&resolved)
                .map_err(|e| FlowError::Config(format!("failed to serialize config: {e}")))?;
            println!("{out}");
            Ok(())
        }
        Some(Commands::Doctor) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            run_doctor(&resolved).await
        }
        Some(Commands::Daemon { action }) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            match action {
                DaemonAction::Start => {
                    let db = expand_tilde(&resolved.global.daemon.db_path);
                    serve_daemon(&resolved.global.daemon.bind, &db).await
                }
                DaemonAction::Status => {
                    let client = DaemonClient::new(&resolved.global.daemon.bind)?;
                    if client.is_healthy().await {
                        println!("pi-flowd is running at {}", client.base_url);
                        Ok(())
                    } else {
                        Err(FlowError::Runner(format!(
                            "pi-flowd is not running at {}",
                            client.base_url
                        )))
                    }
                }
            }
        }
        Some(Commands::Status { run_id }) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            let client = DaemonClient::new(&resolved.global.daemon.bind)?;
            if let Some(id) = run_id {
                let d = client.get_run(&id).await?;
                println!(
                    "{} [{}] {} — {:?}",
                    d.run.id, d.run.status, d.run.project, d.run.goal
                );
            } else {
                for r in client.list_runs().await? {
                    println!("{} [{}] {} — {:?}", r.id, r.status, r.project, r.goal);
                }
            }
            Ok(())
        }
        Some(Commands::Attach { run_id }) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            let client = DaemonClient::new(&resolved.global.daemon.bind)?;
            client.stream_events_live(&run_id).await
        }
        Some(Commands::Approve { run_id }) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            let client = DaemonClient::new(&resolved.global.daemon.bind)?;
            let _ = client.approve(&run_id).await?;
            println!("Approved run {run_id}");
            Ok(())
        }
        Some(Commands::Cancel { run_id }) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            let client = DaemonClient::new(&resolved.global.daemon.bind)?;
            let _ = client.cancel(&run_id).await?;
            println!("Cancelled run {run_id}");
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
            complete,
            dry_run,
            local,
        }) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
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
            };
            execute_workflow(opts, &resolved, local).await
        }
        Some(Commands::Complete { local }) => {
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
            let opts = WorkflowOptions {
                mode: WorkflowMode::CompleteOnly,
                goal: None,
                plan_only: false,
                yes: true,
                publish_picot: false,
                run_complete: true,
                max_steps: 1,
                repo_dir: cwd,
                timeout_sec: provider_timeout_sec(&resolved),
            };
            execute_workflow(opts, &resolved, local).await
        }
        None => {
            if cli.args.is_empty() && !cli.resume && !cli.dry_run {
                use clap::CommandFactory;
                Cli::command().print_help().map_err(FlowError::Io)?;
                println!();
                return Ok(());
            }
            let first_lower = cli.args.first().map(|s| s.to_lowercase());
            let resolved = load_resolved_config(global_path.as_deref(), &cwd)?;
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
            };
            execute_workflow(opts, &resolved, cli.local).await
        }
    }
}

async fn execute_workflow(
    opts: WorkflowOptions,
    resolved: &ResolvedConfig,
    local: bool,
) -> Result<(), FlowError> {
    if !local && opts.mode != WorkflowMode::DryRun {
        if let Ok(client) = DaemonClient::new(&resolved.global.daemon.bind) {
            if client.is_healthy().await {
                let mode_str = match opts.mode {
                    WorkflowMode::PlanAndLoop => {
                        if opts.plan_only {
                            "plan"
                        } else {
                            "full"
                        }
                    }
                    WorkflowMode::LoopOnly => "loop",
                    WorkflowMode::CompleteOnly => "complete",
                    WorkflowMode::DryRun => "dry-run",
                };
                let created = client
                    .create_run(&CreateRunRequest {
                        repo_dir: opts.repo_dir.to_string_lossy().to_string(),
                        goal: opts.goal.clone(),
                        mode: mode_str.to_string(),
                        yes: opts.yes,
                        plan_only: opts.plan_only,
                        max_steps: opts.max_steps,
                        publish_picot: opts.publish_picot,
                        run_complete: opts.run_complete,
                    })
                    .await?;
                println!("Submitted to pi-flowd — Run ID: {}", created.run_id);
                return client.stream_events_live(&created.run_id).await;
            }
        }
    }

    let picot_url = resolved.global.integrations.picot.url.clone();
    let proj_name = resolved.project_name.clone();
    let router = PhaseRouter::from_config(resolved)?;
    let ctx_opts = context_options_from(resolved);
    run_workflow_with_router(opts, ctx_opts, &router, move |dir| {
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
    .await
    .map(|_| ())
}

fn provider_timeout_sec(cfg: &ResolvedConfig) -> u64 {
    cfg.global
        .providers
        .values()
        .map(|p| p.timeout_sec)
        .max()
        .unwrap_or(300)
}

fn context_options_from(cfg: &ResolvedConfig) -> ContextOptions {
    let max_prompt_tokens = cfg
        .global
        .providers
        .values()
        .map(|p| p.max_prompt_tokens)
        .min()
        .unwrap_or(28_000);
    ContextOptions {
        max_prompt_tokens,
        max_files_per_step: cfg.active_profile.max_files_per_step,
        max_skills_per_step: cfg.active_profile.max_skills_per_step,
        pinned_skills: cfg.project.pinned_skills.clone(),
        skills_root: default_skills_root(),
        memory_client: Some(MemoryClient {
            ph_enabled: cfg.global.integrations.memory.ph_enabled,
            sapiens_url: Some(cfg.global.integrations.memory.sapiens_url.clone()),
            ..MemoryClient::default()
        }),
        cato_gate: Some(CatoGate::from_config(&cfg.global.integrations.cato)),
        harriet_gate: Some(HarrietPolicyGate::from_config(&cfg.global.harriet)),
        project_config: cfg.project.clone(),
        project_name: cfg.project_name.clone(),
    }
}
