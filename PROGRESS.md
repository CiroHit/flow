# PROGRESS

Current plan: `flow` v0.3.0 — Lean Async Local-AI Orchestrator, Git Branch Workflow & Agnostic Runners (see `PLAN.md`).

Next task: T5

## T4 — Pipeline `complete` configurabile (`verify`, `commit`, `merge`, `push`, `deploy`, `health`)
- **Verify**: `cargo test --test deploy_cato_test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (36/36 passed).
- **Files**: `src/integrations/deploy.rs`, `tests/deploy_cato_test.rs`.
- **Notes**: `execute_complete_pipeline` iterates `project.complete.steps`, supports `commit` and `merge` (`no-ff` | `squash` | `ff-only`), and aborts before `commit`/`merge` if `verify` fails.

## T3 — Cablare branch, protocollo crash-safe, `step_thinking` e skip `HANDOFF` LLM in `engine`
- **Verify**: `cargo test --test engine_test`, `cargo test` (35/35 passed).
- **Files**: `src/engine/mod.rs`, `src/main.rs`, `src/ui/tui.rs`, `tests/engine_test.rs`.

## T2 — Modulo Git workflow & crash-safe step commits
- **Verify**: `cargo test --test git_workflow_test`, `cargo test` (35/35 passed).
- **Files**: `src/integrations/git.rs`, `src/integrations/mod.rs`, `tests/git_workflow_test.rs`.

## T1 — Config lean, `agy` runner/profile, `step_thinking`, `GitConfig`/`CompleteConfig`
- **Verify**: `cargo test` (34/34 passed), `clippy` 0 warning.
- **Files**: `src/config/mod.rs`, `src/runners/cli.rs`, `src/engine/router.rs`, `tests/config_test.rs`, `tests/router_test.rs`.
