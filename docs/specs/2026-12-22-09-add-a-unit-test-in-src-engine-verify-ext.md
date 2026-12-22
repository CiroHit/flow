# Spec: Add a unit test in `src/engine/verify_extract.rs` verifying that short outputs (≤ 24 lines and ≤ 1500 chars) are returned verbatim by `extract_verify_diagnostics`, without truncation markers (`... [key diagnostics] ...`, `... [tail] ...`, `... [truncated]`).

- **Date**: 2026-12-22 13:34:33 +0000
- **Branch**: flow/add-a-unit-test-in-src-engine-ve-20261222
- **Status**: Completed (1/1 tasks)

## Goal

Add a unit test in `src/engine/verify_extract.rs` verifying that short outputs (≤ 24 lines and ≤ 1500 chars) are returned verbatim by `extract_verify_diagnostics`, without truncation markers (`... [key diagnostics] ...`, `... [tail] ...`, `... [truncated]`).

## Non-Negotiable Constraints

- Do not modify `extract_verify_diagnostics` or any other application code; only add a test inside the existing `#[cfg(test)] mod tests`.
- Respect project invariants: tests must not touch the real `~/.local/state/flow/runs.db` (not applicable to this pure-function test, but keep it isolated).
- Documentation/test names in English; use surgical `edit` to append the new test, no file rewrites.
- Keep `make check` green: test must pass under `cargo test`, no clippy violations in the added test.

## Tasks

- [x] **T1**: Add `short_output_returned_verbatim` test in `src/engine/verify_extract.rs` asserting that a ≤24-line, ≤1500-char output is returned unchanged (exact equality after trim) with none of the markers `... [key diagnostics] ...`, `... [tail] ...`, `... [truncated]`; cover both boundary conditions (lines and chars). | Files: `src/engine/verify_extract.rs` | Verify: `cargo test verify_extract`

## Execution Log

# Progress Log

## Goal
Add a unit test in src/engine/verify_extract.rs verifying that short outputs (<= 24 lines and <= 1500 chars) are returned verbatim without truncation markers, and run cargo test verify_extract.

Next task: done

## T1 — Add `short_output_returned_verbatim` test in `src/engine/verify_extract.rs` asserting that a ≤24-line, ≤1500-char output is returned unchanged (exact equality after trim) with none of the markers `... [key diagnostics] ...`, `... [tail] ...`, `... [truncated]`; cover both boundary conditions (lines and chars). [2026-12-22 13:34:29]
- **Verify**: `cargo test verify_extract` passed (auto-verified by `flow`).
