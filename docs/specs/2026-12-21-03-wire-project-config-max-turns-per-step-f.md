# Spec: Wire `project_config.max_turns_per_step` from `.flow.toml` into `PhaseRequest` (new optional field `max_turns: Option<usize>`, default `None`) and have `NativeOpenAiRunner::run` use `req.max_turns.unwrap_or(self.max_tool_turns)` as the tool-loop limit, so per-repo turn caps are enforced inside the native runner too. Add a targeted test proving `req.max_turns` overrides the runner default.

- **Date**: 2026-12-21 18:51:19 +0000
- **Branch**: flow/wire-project-config-max-turns-pe-20261221
- **Status**: Completed (3/3 tasks)

## Goal

Wire `project_config.max_turns_per_step` from `.flow.toml` into `PhaseRequest` (new optional field `max_turns: Option<usize>`, default `None`) and have `NativeOpenAiRunner::run` use `req.max_turns.unwrap_or(self.max_tool_turns)` as the tool-loop limit, so per-repo turn caps are enforced inside the native runner too. Add a targeted test proving `req.max_turns` overrides the runner default.

## Non-Negotiable Constraints

- Surgical `edit` operations only; do not rewrite whole files.
- Do NOT modify `archive/`; no changes to `PROGRESS.md` (flow-managed).
- All documentation, comments, and commit messages in English.
- Adding a required struct field is a breaking change for every `PhaseRequest` literal; all construction sites (src, tests) must compile before proceeding.
- Keep all existing tests passing; never write to the user's real `~/.local/state/flow/runs.db` in tests.
- `flow complete` owns `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and the full test suite — per-task verify commands are fast and targeted only.

## Tasks

- [x] **T1**: Add `max_turns: Option<usize>` field to `PhaseRequest` in `src/runners/mod.rs`, thread per-phase turn cap through `invoke_phase` in `src/engine/mod.rs` (new parameter populated from `ctx_opts.project_config.max_turns_per_step` at each of its call sites), and set `max_turns: None` at the construction site in `src/main.rs` (`run_readonly_prompt`) | Files: `src/runners/mod.rs`, `src/engine/mod.rs`, `src/main.rs` | Verify: `cargo check --all-targets 2>&1 | head -30` (expected: only missing-field errors in `tests/` remain, confirming src is wired)
- [x] **T2**: Update all `PhaseRequest` struct literals in test files to include `max_turns: None` so the test crates compile against the new field | Files: `tests/native_runner_test.rs`, `tests/cli_adapter_test.rs`, `tests/pidev_adapter_test.rs` | Verify: `cargo test --test native_runner_test --test cli_adapter_test --test pidev_adapter_test --no-run`
- [x] **T3**: In `src/runners/native.rs` `NativeOpenAiRunner::run`, use `req.max_turns.unwrap_or(self.max_tool_turns)` as the loop bound and in the `max_tool_turns` exceeded error message; add a targeted test in `tests/native_runner_test.rs` asserting `req.max_turns` overrides the default `max_tool_turns` (e.g. low per-request cap stops `MockMode::InfiniteLoop`, and a `BoundedToolLoop` run with `max_turns: None` still falls back to `max_tool_turns`) | Files: `src/runners/native.rs`, `tests/native_runner_test.rs` | Verify: `cargo test --test native_runner_test && cargo test --lib runners::native`

## Execution Log

# Progress Log

## Goal
Wire project_config.max_turns_per_step into PhaseRequest and NativeOpenAiRunner so per-repo turn caps in .flow.toml are enforced inside the native tool loop too: 1. Add optional max_turns: Option<usize> (default None) to PhaseRequest in src/runners/mod.rs, passing ctx_opts.project_config.max_turns_per_step from src/engine/mod.rs invoke_phase. 2. In src/runners/native.rs NativeOpenAiRunner::run, use req.max_turns.unwrap_or(self.max_tool_turns) as the loop limit. 3. Add a targeted test in tests/native_runner_test.rs verifying that req.max_turns overrides the default max_tool_turns. 4. Keep all existing tests, cargo fmt --check, and cargo clippy --all-targets -- -D warnings green.

Next task: done

## T1 — Add `max_turns: Option<usize>` field to `PhaseRequest` in `src/runners/mod.rs`, thread per-phase turn cap through `invoke_phase` in `src/engine/mod.rs` (new parameter populated from `ctx_opts.project_config.max_turns_per_step` at each of its call sites), and set `max_turns: None` at the construction site in `src/main.rs` (`run_readonly_prompt`) [2026-12-21 18:14:46]
- **Verify**: `cargo check --all-targets 2>&1 | head -30` passed (auto-verified by `flow`).

## T2 — Update all `PhaseRequest` struct literals in test files to include `max_turns: None` so the test crates compile against the new field [2026-12-21 18:15:54]
- **Verify**: `cargo test --test native_runner_test --test cli_adapter_test --test pidev_adapter_test --no-run` passed (auto-verified by `flow`).

## T3 — In `src/runners/native.rs` `NativeOpenAiRunner::run`, use `req.max_turns.unwrap_or(self.max_tool_turns)` as the loop bound and in the `max_tool_turns` exceeded error message; add a targeted test in `tests/native_runner_test.rs` asserting `req.max_turns` overrides the default `max_tool_turns` (e.g. low per-request cap stops `MockMode::InfiniteLoop`, and a `BoundedToolLoop` run with `max_turns: None` still falls back to `max_tool_turns`) [2026-12-21 18:19:09]
- **Verify**: `cargo test --test native_runner_test && cargo test --lib runners::native` passed (auto-verified by `flow`).
