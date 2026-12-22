use std::path::Path;

use crate::config::{expand_tilde, load_resolved_config};
use crate::error::FlowError;
use crate::store::RunStore;

use super::write_stdout_line;

pub fn run(global_path: Option<&Path>, cwd: &Path) -> Result<(), FlowError> {
    let resolved = load_resolved_config(global_path, cwd)?;
    let db_path = expand_tilde(&resolved.global.state.db_path);
    let store = RunStore::open(&db_path)?;
    let entries = store.list_runs_with_summaries(20)?;
    if entries.is_empty() {
        write_stdout_line(&format!("No runs recorded in {}.", db_path.display()))?;
    } else {
        for entry in entries {
            let r = entry.run;
            let metrics = if entry.phase_summary.is_empty() {
                String::new()
            } else {
                format!(" ({})", entry.phase_summary)
            };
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
