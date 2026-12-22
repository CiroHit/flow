# Spec: Add a unit test in `src/engine/plan.rs` verifying that `validate_plan` emits an "unsafe path" warning when a task lists a file path containing `..` or an absolute path.

- **Date**: 2026-12-22 22:46:15 +0000
- **Branch**: flow/add-a-unit-test-in-src-engine-pl-20261222
- **Status**: Completed (1/1 tasks)

## Goal

Add a unit test in `src/engine/plan.rs` verifying that `validate_plan` emits an "unsafe path" warning when a task lists a file path containing `..` or an absolute path.

## Non-Negotiable Constraints

- Test-only change; do NOT modify production logic in `src/engine/plan.rs` (the `unsafe path` warning already exists in `validate_plan`).
- Add the test inside the existing `mod tests` block of `src/engine/plan.rs`, following the style of neighboring `validate_plan_*` tests (build a plan via `parse_plan`, call `validate_plan`, assert on warning substrings).
- Keep documentation and comments in English.
- Never write to the user's real `~/.local/state/flow/runs.db` (not applicable here, but keep tests hermetic).

## Tasks

- [x] **T1**: Add a unit test in the `mod tests` block of `src/engine/plan.rs` asserting `validate_plan` produces an `unsafe path` warning for a task file containing `..` (e.g. `src/../secret.rs`) and for an absolute path (e.g. `/etc/passwd`), and that a clean relative path produces no such warning | Files: `src/engine/plan.rs` | Verify: `cargo test engine::plan`

## Execution Log

# Progress Log

## Goal
Add a unit test in src/engine/plan.rs verifying that validate_plan warns when a task has an unsafe path containing '..' or an absolute path, and run cargo test engine::plan.

Next task: done

## T1 — Add a unit test in the `mod tests` block of `src/engine/plan.rs` asserting `validate_plan` produces an `unsafe path` warning for a task file containing `..` (e.g. `src/../secret.rs`) and for an absolute path (e.g. `/etc/passwd`), and that a clean relative path produces no such warning [2026-12-22 22:46:13]
- **Verify**: `cargo test engine::plan` passed (auto-verified by `flow`).
