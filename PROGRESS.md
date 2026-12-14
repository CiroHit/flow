# PROGRESS

Current plan: `flow` v0.3.0 — Lean Async Local-AI Orchestrator, Git Branch Workflow & Agnostic Runners (see `PLAN.md`).

Next task: T4

## T3 — Cablare branch, protocollo crash-safe, `step_thinking` e skip `HANDOFF` LLM in `engine`
- **Verify**: `cargo test --test engine_test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (35/35 passed).
- **Files**: `src/engine/mod.rs`, `src/main.rs`, `src/ui/tui.rs`, `tests/engine_test.rs`.
- **Notes**: `auto_branch` creates `flow/<slug>-<YYYYMMDD>` on `PLAN`, Pre-Step Recovery reconciles/preserves dirty tree, Post-Step Commit commits code changes per verified step, `step_thinking` wired from profile, LLM `HANDOFF` skipped when `!stalled && remaining == 0`.

## T2 — Modulo Git workflow & crash-safe step commits
- **Verify**: `cargo test --test git_workflow_test`, `cargo test` (35/35 passed).
- **Files**: `src/integrations/git.rs`, `src/integrations/mod.rs`, `tests/git_workflow_test.rs`.

## T1 — Config lean, `agy` runner/profile, `step_thinking`, `GitConfig`/`CompleteConfig`
- **Verify**: `cargo test` (34/34 passed), `clippy` 0 warning.
- **Files**: `src/config/mod.rs`, `src/runners/cli.rs`, `src/engine/router.rs`, `tests/config_test.rs`, `tests/router_test.rs`.
