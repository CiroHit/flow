# PROGRESS

Current plan: `flow` v0.3.0 — Lean Async Local-AI Orchestrator, Git Branch Workflow & Agnostic Runners (see `PLAN.md`).

Next task: T3

## T2 — Modulo Git workflow & crash-safe step commits
- **Verify**: `cargo test --test git_workflow_test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (35/35 passed).
- **Files**: `src/integrations/git.rs`, `src/integrations/mod.rs`, `tests/git_workflow_test.rs`.
- **Notes**: `ensure_workflow_branch`, `has_dirty_code_changes`, `commit_code_changes` (excluding `PLAN.md`/`PROGRESS.md`), `last_commit_subjects`, and `merge_workflow_branch` (`no-ff` | `squash` | `ff-only`).

## T1 — Config lean, `agy` runner/profile, `step_thinking`, `GitConfig`/`CompleteConfig`
- **Verify**: `cargo test` (34/34 passed), `clippy` 0 warning.
- **Files**: `src/config/mod.rs`, `src/runners/cli.rs`, `src/engine/router.rs`, `tests/config_test.rs`, `tests/router_test.rs`.
