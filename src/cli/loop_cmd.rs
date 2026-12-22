use std::path::{Path, PathBuf};

use crate::config::{
    apply_phase_profile_overrides, apply_profile_override, apply_workflow_override,
    load_resolved_config, timeout_sec_for_phase,
};
use crate::engine::{WorkflowMode, WorkflowOptions};
use crate::error::FlowError;
use crate::runners::PhaseKind;

use super::execute_workflow;

pub struct LoopArgs {
    pub max_steps: Option<usize>,
    pub time_budget: Option<u64>,
    pub token_budget: Option<u64>,
    pub complete: bool,
    pub dry_run: bool,
    pub workflow: Option<String>,
    pub profile: Option<String>,
    pub step_profile: Option<String>,
}

pub async fn run(
    global_path: Option<&Path>,
    cwd: PathBuf,
    args: LoopArgs,
) -> Result<(), FlowError> {
    let mut resolved = load_resolved_config(global_path, &cwd)?;
    apply_workflow_override(&mut resolved, args.workflow)?;
    apply_profile_override(&mut resolved, args.profile)?;
    apply_phase_profile_overrides(&mut resolved, None, args.step_profile)?;
    let opts = WorkflowOptions {
        mode: if args.dry_run {
            WorkflowMode::DryRun
        } else {
            WorkflowMode::LoopOnly
        },
        goal: None,
        plan_only: false,
        yes: true,
        run_complete: args.complete,
        max_steps: args.max_steps.unwrap_or(resolved.active_profile.max_steps),
        repo_dir: cwd,
        timeout_sec: timeout_sec_for_phase(&resolved, PhaseKind::Step),
        time_budget_sec: args.time_budget,
        token_budget: args.token_budget,
    };
    execute_workflow(opts, &resolved).await
}
