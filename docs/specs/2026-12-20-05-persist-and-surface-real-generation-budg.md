# Spec: Persist and surface real generation/budget parameters (temperature, top_p, max_tokens, thinking_token_budget, stream, max_turns, time_budget_seconds) and per-phase `repair_iterations` through RunStore into `BenchmarkManifest::from_run`; add `--time-budget <SECONDS>` / `--token-budget <TOKENS>` CLI flags to `flow` / `flow loop` with clean enforcement in the engine loop; ensure deterministic static prompt prefixes for KV/prompt caching; and add integration tests over a real SQLite RunStore. All verified via `make check`.

- **Date**: 2026-12-20 18:33:00 +0000
- **Branch**: flow/implement-the-v0-16-x-benchmark-20261220
- **Status**: Completed (6/6 tasks)

## Goal

Persist and surface real generation/budget parameters (temperature, top_p, max_tokens, thinking_token_budget, stream, max_turns, time_budget_seconds) and per-phase `repair_iterations` through RunStore into `BenchmarkManifest::from_run`; add `--time-budget <SECONDS>` / `--token-budget <TOKENS>` CLI flags to `flow` / `flow loop` with clean enforcement in the engine loop; ensure deterministic static prompt prefixes for KV/prompt caching; and add integration tests over a real SQLite RunStore. All verified via `make check`.

## Non-Negotiable Constraints

- Rust; pass `make check` (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).
- Keep `flow` stack-agnostic, zero-bloat; prefer deterministic rules over magic; docs/ADRs/commits in English.
- Never let tests write to the user's real `~/.local/state/flow/runs.db` (use tempdir DBs, per ADR 008).
- Prefer surgical `edit` operations over rewriting full files; each micro-task touches at most 1-3 files.
- Do not modify `archive/`; ESM-style cleanliness and Conventional Commits apply.
- Additive schema changes only (new nullable columns / migration-safe `CREATE TABLE IF NOT EXISTS` + ALTER guards); no breaking changes to existing manifest fields.

## Tasks

- [x] **T1**: Extend SQLite store: add run-level generation/budget parameter columns (temperature, top_p, max_tokens, thinking_token_budget, stream, max_turns, time_budget_seconds, token_budget_seconds) and a per-phase `repair_iterations` column to `phases`; add setter/getter methods on `RunStore` (`set_run_params`, `increment_repair_iterations`) with backward-compatible reads. | Files: `src/store/schema.sql`, `src/store/mod.rs` | Verify: `cargo test store_test && cargo clippy -p pi-flow --all-targets -- -D warnings`
- [x] **T2**: Populate generation/budget params and `repair_iterations` in `BenchmarkManifest::from_run` from `RunRecord`/`PhaseRecord` (wire new store fields into `PhaseTelemetry`/manifest output; keep `MANIFEST_SCHEMA_VERSION` bump if fields change). | Files: `src/benchmark.rs`, `src/store/mod.rs` | Verify: `cargo test benchmark && cargo clippy --all-targets -- -D warnings`
- [x] **T3**: Add `--time-budget <SECONDS>` and `--token-budget <TOKENS>` CLI flags to `flow` (plan) and `flow loop` in clap; thread them into `WorkflowOptions`/`ContextOptions`. | Files: `src/main.rs`, `src/engine/mod.rs` | Verify: `cargo check --all-targets && cargo test cli_e2e_test`
- [x] **T4**: Enforce budgets cleanly in the engine loop: stop the STEP LOOP with a clear status/message when elapsed time exceeds `--time-budget` or accumulated tokens (via `TokenUsage` accumulator) exceed `--token-budget`; record `repair_iterations` in RunStore when verify→fix retries occur. | Files: `src/engine/mod.rs`, `src/runners/usage.rs` | Verify: `cargo test engine_test && cargo clippy --all-targets -- -D warnings`
- [x] **T5**: Ensure prompt assembly keeps a deterministic static prefix (system prompt, tool schemas, static repo context) strictly before variable task/error sections so KV/prompt caching is maximized; document ordering in code comments. | Files: `src/prompts.rs`, `src/runners/tools.rs` | Verify: `cargo test prompts 2>/dev/null; cargo test && cargo clippy --all-targets -- -D warnings`
- [x] **T6**: Add integration tests in `tests/` exercising `BenchmarkManifest::from_run` against a real SQLite `RunStore` (tempdir DB) populated with runs, phases, usage metrics, and repair iterations; assert serialized manifest fields. | Files: `tests/benchmark_manifest_test.rs`, `tests/store_test.rs` | Verify: `cargo test benchmark_manifest_test && cargo test store_test`

## Execution Log

# Progress Log

## Goal
Implement the v0.16.x benchmark and caching improvements in pi-flow: 1. Persist and surface real generation/budget parameters (temperature, top_p, max_tokens, thinking_token_budget, stream, max_turns, time_budget_seconds) in RunStore and populate them in BenchmarkManifest::from_run (src/benchmark.rs, src/store/mod.rs). 2. Track repair_iterations per phase/step in RunStore when verify->fix retries occur, and populate EvaluationOutcome.repair_iterations in BenchmarkManifest::from_run. 3. Add --time-budget <SECONDS> and --token-budget <TOKENS> CLI flags to flow / flow loop and enforce them cleanly in the engine loop. 4. Ensure prompt assembly keeps a deterministic static prefix (system prompt, tool schemas, static repo context) before variable task/error sections to maximize KV/prompt caching. 5. Add integration tests in tests/ covering BenchmarkManifest::from_run with a real SQLite RunStore populated with phases and usage metrics. 6. Run make check (cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test) until all checks pass.

Next task: done

## T1 — Extend SQLite store: add run-level generation/budget parameter columns (temperature, top_p, max_tokens, thinking_token_budget, stream, max_turns, time_budget_seconds, token_budget_seconds) and a per-phase `repair_iterations` column to `phases`; add setter/getter methods on `RunStore` (`set_run_params`, `increment_repair_iterations`) with backward-compatible reads. [2026-12-20 17:57:13]
- **Verify**: `cargo test store_test && cargo clippy -p pi-flow --all-targets -- -D warnings` passed (auto-verified by `flow`).

## T2 — Populate generation/budget params and `repair_iterations` in `BenchmarkManifest::from_run` from `RunRecord`/`PhaseRecord` (wire new store fields into `PhaseTelemetry`/manifest output; keep `MANIFEST_SCHEMA_VERSION` bump if fields change). [2026-12-20 18:02:53]
- **Verify**: `cargo test benchmark && cargo clippy --all-targets -- -D warnings` passed (auto-verified by `flow`).

## T3 — Add `--time-budget <SECONDS>` and `--token-budget <TOKENS>` CLI flags to `flow` (plan) and `flow loop` in clap; thread them into `WorkflowOptions`/`ContextOptions`. [2026-12-20 18:10:01]
- **Verify**: `cargo check --all-targets && cargo test cli_e2e_test` passed (auto-verified by `flow`).

## T4 — Enforce budgets cleanly in the engine loop: stop the STEP LOOP with a clear status/message when elapsed time exceeds `--time-budget` or accumulated tokens (via `TokenUsage` accumulator) exceed `--token-budget`; record `repair_iterations` in RunStore when verify→fix retries occur. [2026-12-20 18:20:25]
- **Verify**: `cargo test engine_test && cargo clippy --all-targets -- -D warnings` passed (auto-verified by `flow`).

## T5 — Ensure prompt assembly keeps a deterministic static prefix (system prompt, tool schemas, static repo context) strictly before variable task/error sections so KV/prompt caching is maximized; document ordering in code comments. [2026-12-20 18:23:32]
- **Verify**: `cargo test prompts 2>/dev/null; cargo test && cargo clippy --all-targets -- -D warnings` passed (auto-verified by `flow`).

## T6 — Add integration tests in `tests/` exercising `BenchmarkManifest::from_run` against a real SQLite `RunStore` (tempdir DB) populated with runs, phases, usage metrics, and repair iterations; assert serialized manifest fields. [2026-12-20 18:32:23]
- **Verify**: `cargo test benchmark_manifest_test && cargo test store_test` passed (auto-verified by `flow`).
