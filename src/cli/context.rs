use std::path::Path;

use clap::Subcommand;

use crate::config::load_resolved_config;
use crate::error::FlowError;
use crate::ui::color;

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

pub fn run(global_path: Option<&Path>, action: ContextAction) -> Result<(), FlowError> {
    let repo_dir = std::env::current_dir()?;
    let cfg = load_resolved_config(global_path, &repo_dir)?;
    match action {
        ContextAction::Init { force } => {
            let path = crate::context::layer::init_context_skeleton(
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
            let report = crate::context::layer::check_context_layer(
                &repo_dir,
                &cfg.project.context,
                &repo_files,
            );
            if report.context_exists {
                println!(
                    "Context: `{}` ({} lines, ~{} tokens, {} ADRs)",
                    cfg.project.context.file, report.lines, report.approx_tokens, report.adr_count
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
            let path =
                crate::context::layer::create_adr_file(&repo_dir, &cfg.project.context, &title)?;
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
            let prompt = crate::context::layer::build_context_sync_prompt(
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
