# Spec: Add a unit test in `src/benchmark.rs` (inside the existing `#[cfg(test)] mod tests`) verifying that `BenchmarkManifest::from_run` computes `uncached_prompt_tokens = prompt_tokens - cached_tokens` for each phase and preserves `repair_iterations` (per-phase and summed in `evaluation.repair_iterations`), then run `cargo test benchmark`.

- **Date**: 2026-12-20 18:51:05 +0000
- **Branch**: flow/add-a-unit-test-in-src-benchmark-20261220
- **Status**: Completed (1/1 tasks)

## Goal

Add a unit test in `src/benchmark.rs` (inside the existing `#[cfg(test)] mod tests`) verifying that `BenchmarkManifest::from_run` computes `uncached_prompt_tokens = prompt_tokens - cached_tokens` for each phase and preserves `repair_iterations` (per-phase and summed in `evaluation.repair_iterations`), then run `cargo test benchmark`.

## Non-Negotiable Constraints

- Do NOT modify application code or configuration files — only add the test in `src/benchmark.rs`.
- Use surgical `edit` operations; do not rewrite files.
- Never write to the user's real `~/.local/state/flow/runs.db`; build `RunRecord`/`PhaseRecord`/`ResolvedConfig` fixtures in memory (ADR 008 test isolation).
- All docs/commits in English; keep tests deterministic and fast.
- Respect task scope: no `lint`, no full suite, no `flow complete` in this task.

## Tasks

- [x] **T1**: Add a unit test `from_run_computes_uncached_tokens_and_preserves_repairs` in the `#[cfg(test)] mod tests` block of `src/benchmark.rs`, building minimal in-memory `RunRecord`, `PhaseRecord` (e.g. prompt_tokens=1000, cached_tokens=250, repair_iterations=3), and `ResolvedConfig` fixtures, asserting `phases[0].uncached_prompt_tokens == 750`, `phases[0].repair_iterations == 3`, `totals.uncached_prompt_tokens == 750`, and `evaluation.repair_iterations == Some(3)`; then run the benchmark tests. | Files: `src/benchmark.rs` | Verify: `cargo test benchmark && cargo fmt --check && cargo clippy --all-targets`

## Execution Log

# Progress Log

## Goal
Add a unit test in src/benchmark.rs verifying that BenchmarkManifest::from_run sets uncached_prompt_tokens = prompt_tokens - cached_tokens and preserves repair_iterations, then run cargo test benchmark.

Next task: done

## T1 — Add a unit test `from_run_computes_uncached_tokens_and_preserves_repairs` in the `#[cfg(test)] mod tests` block of `src/benchmark.rs`, building minimal in-memory `RunRecord`, `PhaseRecord` (e.g. prompt_tokens=1000, cached_tokens=250, repair_iterations=3), and `ResolvedConfig` fixtures, asserting `phases[0].uncached_prompt_tokens == 750`, `phases[0].repair_iterations == 3`, `totals.uncached_prompt_tokens == 750`, and `evaluation.repair_iterations == Some(3)`; then run the benchmark tests. [2026-12-20 18:49:38]
- **Verify**: `cargo test benchmark && cargo fmt --check && cargo clippy --all-targets` passed (auto-verified by `flow`).
