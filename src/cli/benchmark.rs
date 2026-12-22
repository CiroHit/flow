use std::path::{Path, PathBuf};

use clap::Subcommand;

use crate::benchmark::BenchmarkManifest;
use crate::config::{expand_tilde, load_resolved_config};
use crate::error::FlowError;
use crate::store::RunStore;

use super::write_stdout_line;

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
        out: Option<PathBuf>,
    },
}

pub fn run(
    global_path: Option<&Path>,
    cwd: &Path,
    action: BenchmarkAction,
) -> Result<(), FlowError> {
    match action {
        BenchmarkAction::Schema => {
            write_stdout_line(&BenchmarkManifest::example().to_json_pretty()?)?;
            Ok(())
        }
        BenchmarkAction::Manifest {
            run_id,
            profile,
            out,
        } => {
            let resolved = load_resolved_config(global_path, cwd)?;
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
    }
}
