use std::path::{Path, PathBuf};

use crate::config::{apply_profile_override, load_resolved_config, timeout_sec_for_phase};
use crate::engine::{WorkflowMode, WorkflowOptions};
use crate::error::FlowError;
use crate::integrations::version::parse_bump_request;
use crate::runners::PhaseKind;

use super::execute_workflow_with_bump;

pub async fn run(
    global_path: Option<&Path>,
    cwd: PathBuf,
    bump: Option<String>,
    yes: bool,
    profile: Option<String>,
) -> Result<(), FlowError> {
    let mut resolved = load_resolved_config(global_path, &cwd)?;
    apply_profile_override(&mut resolved, profile)?;
    let parsed_bump = bump.as_deref().map(parse_bump_request).transpose()?;
    let opts = WorkflowOptions {
        mode: WorkflowMode::CompleteOnly,
        goal: None,
        plan_only: false,
        yes,
        run_complete: true,
        max_steps: 1,
        repo_dir: cwd,
        timeout_sec: timeout_sec_for_phase(&resolved, PhaseKind::Complete),
        time_budget_sec: None,
        token_budget: None,
    };
    execute_workflow_with_bump(opts, &resolved, parsed_bump).await
}
