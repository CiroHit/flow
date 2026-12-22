# Spec: Add a unit test in `src/engine/plan.rs` verifying that `validate_plan` warns when a task's Verify command contains `make check` or `-D warnings`, ensuring strict whole-repo lint commands are discouraged at plan time.

- **Date**: 2026-12-22 22:21:10 +0000
- **Branch**: flow/add-a-unit-test-in-src-engine-pl-20261222
- **Status**: Completed (1/1 tasks)

## Goal

Add a unit test in `src/engine/plan.rs` verifying that `validate_plan` warns when a task's Verify command contains `make check` or `-D warnings`, ensuring strict whole-repo lint commands are discouraged at plan time.

## Non-Negotiable Constraints

- Test-only change; do NOT modify production logic in `src/engine/plan.rs` (the warning behavior already exists in `validate_plan`).
- Surgical edits only; touch exactly one file.
- Keep tests fast and deterministic; no writes to the user's real `~/.local/state/flow/runs.db`.
- Documentation and comments in English.

## Tasks

- [x] **T1**: Add unit tests in the `mod tests` block of `src/engine/plan.rs` asserting `validate_plan` emits the whole-repo lint warning for a Verify command containing `make check` and for one containing `-D warnings` (e.g. via `parse_plan` on a minimal task markdown, checking the warning text mentions the strict lint guidance); assert no such warning for a clean fast command. | Files: `src/engine/plan.rs` | Verify: `cargo test engine::plan`

## Execution Log

# Progress Log

## Goal
Add a unit test in src/engine/plan.rs verifying that validate_plan warns when a task's Verify command contains 'make check' or '-D warnings', and run cargo test engine::plan.

Next task: done

## T1 — Add unit tests in the `mod tests` block of `src/engine/plan.rs` asserting `validate_plan` emits the whole-repo lint warning for a Verify command containing `make check` and for one containing `-D warnings` (e.g. via `parse_plan` on a minimal task markdown, checking the warning text mentions the strict lint guidance); assert no such warning for a clean fast command. [2026-12-22 22:19:59]
- **Verify**: `cargo test engine::plan` passed (auto-verified by `flow`).
