# PROGRESS

Current plan: `flow` v0.3.0 — Lean Async Local-AI Orchestrator, Git Branch Workflow & Agnostic Runners (see `PLAN.md`).

Next task: T2

## T1 — Config lean, `agy` runner/profile, `step_thinking`, `GitConfig`/`CompleteConfig`
- **Verify**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warning), `cargo test` (34/34 passed).
- **Files**: `src/config/mod.rs`, `src/runners/cli.rs`, `src/engine/router.rs`, `tests/config_test.rs`, `tests/router_test.rs`.
- **Notes**: `CatoConfig::default().enabled = false`, `MemoryConfig::default().sapiens_url = ""`, `ProfileConfig.step_thinking = "minimal"`, built-in `agy` profile & `GenericCliAdapter::agy()`, `GitConfig` + `CompleteConfig`.
