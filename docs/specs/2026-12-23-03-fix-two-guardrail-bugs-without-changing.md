# Spec: Fix two guardrail bugs without changing any CLI flags or config schema:

- **Date**: 2026-12-23 12:50:06 +0000
- **Branch**: flow/enhance-the-ideas-wishlist-page-20261223
- **Status**: Completed (3/3 tasks)

## Goal

Fix two guardrail bugs without changing any CLI flags or config schema:

## Non-Negotiable Constraints

- No CLI flag or config schema changes.
- Surgical `edit`-style changes only; touch at most the files listed per task.
- Keep `run_cmd`/other-tool hint behavior byte-identical (full untruncated `command`/`path`, newlines → spaces) so verify matching is unchanged.
- Never let tests write to the user's real `~/.local/state/flow/runs.db` (use tempdirs, as existing tests do).
- Documentation/commit messages in English.
- No whole-repo lint/full-suite commands in per-task `Verify:`; leave `make check` to `flow complete`.

## Tasks

- [x] **T1**: Add pure helper `pub fn format_tool_hint(name: &str, args: &Value) -> Option<String>` in `src/runners/native.rs` implementing the read_file offset/limit, grep pattern, and default full command/path rules; replace the inline hint extraction (~line 1264) with a call to it; add `#[cfg(test)]` unit tests covering: read_file pagination produces distinct hints, identical read_file produces equal hints, grep distinguishes patterns, run_cmd preserves the full command (newlines → spaces). | Files: `src/runners/native.rs` | Verify: `cargo test --lib runners::native && cargo check --all-targets`
- [x] **T2**: In `src/engine/mod.rs` step loop, add a guardrail-abort branch inside the `if after >= before` block: when `stats.abort_reason.is_some()`, skip `run_step_verify`/auto-tick entirely; if `attempts_used < MAX_TASK_RETRIES`, increment `retry_state`, call `record_phase_repair`, set `last_verify_failure`/retry feedback explaining the abort reason and instructing the agent to apply edits instead of repeating tool calls, set `retry_on_verify_failure = true`; otherwise append a progress diagnostic via `plan_io::append_progress_diagnostic`, set `handoff_reason` to the abort reason, `stalled = true`, `finish_phase_row(..., "failed", 1)`, and `break`. Ensure the existing `exceeded_turn_cap`/`after >= before` fallbacks do not double-handle the aborted case. | Files: `src/engine/mod.rs` | Verify: `cargo check --all-targets && cargo test --lib`
- [x] **T3**: Add an integration test in `tests/engine_test.rs` using a `MockRunner` variant whose Step phase emits events that trip the tool-call loop guardrail (e.g. 4 identical `read_file` ToolStart/ToolEnd pairs) so `stats.abort_reason` is set, with a task `verify` command that would pass on the unchanged repo; assert the step is not auto-verified and the task stays unticked (`- [ ]`) in PLAN.md and the run ends stalled/failed rather than completed. | Files: `tests/engine_test.rs` | Verify: `cargo test --test engine_test && cargo check --all-targets`

## Execution Log

# Progress Log

## Goal
Fix two guardrail bugs in the native runner and step loop without changing any CLI flags or config schema: 1. In src/runners/native.rs, extract a pure helper pub fn format_tool_hint(name: &str, args: &Value) -> Option<String> and use it when building PlannedCall::Execute hints (replacing the inline hint extraction around line 1264): - For 'read_file', include offset/limit in the hint when present (e.g. 'path (offset=101, limit=100)', 'path (offset=101)', 'path (limit=100)') so paginated reads of different line ranges are distinct to the tool-call loop circuit breaker while identical re-reads still match. - For 'grep', include 'pattern' alongside 'path' when present (e.g. 'pattern @ path' or 'pattern') so different grep queries on the same directory do not look identical. - For 'run_cmd' and all other tools, preserve the existing full untruncated 'command' or 'path' hint (newlines replaced by spaces) so verify matching stays unchanged. 2. In src/engine/mod.rs inside the step loop (around lines 730-895), prevent auto-verify from marking a task done when the step was aborted early by a guardrail (stats.abort_reason.is_some()): - When stats.abort_reason.is_some() and after >= before, skip run_step_verify / auto-ticking PLAN.md completely. attempts_used < MAX_TASK_RETRIES, retry the task (incrementing retry_state and calling record_phase_repair) with feedback explaining the guardrail abort reason and instructing the agent to apply edits instead of repeating tool calls. - Otherwise (turn cap exceeded or retries exhausted), append a progress diagnostic, set handoff_reason to the abort reason, mark stalled = true, finish the phase row as failed, and break out of the step loop. 3. Add focused unit tests in src/runners/native.rs covering format_tool_hint (read_file pagination produces distinct hints, identical read_file produces equal hints, grep distinguishes patterns, run_cmd preserves full command) and an integration test in tests/engine_test.rs verifying that a step aborted by guardrail is NOT auto-verified or ticked done in PLAN.md even when the verify command would pass on the unchanged repo. Verify with cargo test --lib && cargo test --test engine_test && cargo check --all-targets.

Next task: done

## T1 — Add pure helper `pub fn format_tool_hint(name: &str, args: &Value) -> Option<String>` in `src/runners/native.rs` implementing the read_file offset/limit, grep pattern, and default full command/path rules; replace the inline hint extraction (~line 1264) with a call to it; add `#[cfg(test)]` unit tests covering: read_file pagination produces distinct hints, identical read_file produces equal hints, grep distinguishes patterns, run_cmd preserves the full command (newlines → spaces). [2026-12-23 12:33:07]
- **Verify**: `cargo test --lib runners::native && cargo check --all-targets` passed (auto-verified by `flow`).

## T2 — In `src/engine/mod.rs` step loop, add a guardrail-abort branch inside the `if after >= before` block: when `stats.abort_reason.is_some()`, skip `run_step_verify`/auto-tick entirely; if `attempts_used < MAX_TASK_RETRIES`, increment `retry_state`, call `record_phase_repair`, set `last_verify_failure`/retry feedback explaining the abort reason and instructing the agent to apply edits instead of repeating tool calls, set `retry_on_verify_failure = true`; otherwise append a progress diagnostic via `plan_io::append_progress_diagnostic`, set `handoff_reason` to the abort reason, `stalled = true`, `finish_phase_row(..., "failed", 1)`, and `break`. Ensure the existing `exceeded_turn_cap`/`after >= before` fallbacks do not double-handle the aborted case. [2026-12-23 12:36:50]
- **Verify**: `cargo check --all-targets && cargo test --lib` passed (auto-verified by `flow`).

## T3 — Add an integration test in `tests/engine_test.rs` using a `MockRunner` variant whose Step phase emits events that trip the tool-call loop guardrail (e.g. 4 identical `read_file` ToolStart/ToolEnd pairs) so `stats.abort_reason` is set, with a task `verify` command that would pass on the unchanged repo; assert the step is not auto-verified and the task stays unticked (`- [ ]`) in PLAN.md and the run ends stalled/failed rather than completed. [2026-12-23 12:50:01]
- **Verify**: `cargo test --test engine_test && cargo check --all-targets` passed (auto-verified by `flow`).
