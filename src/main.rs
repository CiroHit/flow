pub mod error;
pub mod prompts;

use clap::{Parser, Subcommand};

use crate::error::ExitCode;

#[derive(Debug, Parser)]
#[command(
    name = "pi-flow",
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
    /// Initialize .pi-flow.toml in current repository
    Init {
        #[arg(long)]
        force: bool,
    },
    /// Show resolved configuration
    Config,
    /// Check dependencies, providers, Harriet, and integrations
    Doctor,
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

async fn dispatch(cli: Cli) -> Result<(), error::FlowError> {
    match cli.command {
        Some(Commands::Init { .. }) => {
            Err(error::FlowError::Usage("not implemented yet (T1.2)".into()))
        }
        Some(Commands::Config) => Err(error::FlowError::Usage("not implemented yet (T1.2)".into())),
        Some(Commands::Doctor) => Err(error::FlowError::Usage("not implemented yet (T1.5)".into())),
        Some(Commands::Picot) => Err(error::FlowError::Usage("not implemented yet (T1.5)".into())),
        Some(Commands::Loop { .. }) | Some(Commands::Complete { .. }) | None => {
            if !cli.args.is_empty() || cli.resume || cli.dry_run {
                let _ = prompts::load_prompt("plan")?;
                return Err(error::FlowError::Usage(
                    "workflow engine coming in T1.4".into(),
                ));
            }
            use clap::CommandFactory;
            Cli::command().print_help().map_err(error::FlowError::Io)?;
            println!();
            Ok(())
        }
    }
}
