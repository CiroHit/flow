# Repository Context

> Keep this file short (under 100 lines). Link detailed rules from `.flow.toml` `[context.rules]`.

## Architecture
- `src/config/` — TOML config resolution (`config.toml` + `.flow.toml`, `ContextConfig`, `ProfileConfig`, `WorkflowConfig`).
- `src/context/` — `budget.rs` (dynamic sizing from `context_window`), `layer.rs` (`CONTEXT.md`, ADRs, glob rules, `check`), `packer.rs` (symbol-focused truncation, ranked file map), `skills.rs`.
- `src/engine/` — Orchestrator (`plan`, `step loop`, `handoff`, `complete`, auto-repair on verify failure, `plan.rs` parser).
- `src/runners/` — `pidev.rs`, `cli.rs`, `native.rs`, `usage.rs` (`UsageAdapter` trait for token usage parsing).
- `src/store/` — SQLite run/phase/event store with token usage columns.
- `src/ui/` — ANSI CLI output, compact mobile-friendly banners, `format_usage_line`.

## Shared Helpers (Reuse First)
- `src/runners/usage.rs` — `UsageAdapter` trait and `TokenUsage` accumulator.
- `src/context/layer.rs` — `load_context_index`, `format_step_rules`, `check_context_layer`, `create_adr_file`, `build_context_sync_prompt`.
- `src/ui/mod.rs` — `format_startup_header`, `format_phase_banner`, `format_turn_banner`, `format_usage_line`.

## Domain Invariants
- Keep `flow` stack-agnostic and zero-bloat; prefer deterministic rules over magic.
- Always pass `make check` (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).
- Write all documentation, ADRs, and commit messages in English.
- Never let tests write to the user's real `~/.local/state/flow/runs.db`.
