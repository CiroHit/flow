# Spec: Add a unit test in `tests/config_test.rs` verifying that `ContextConfig` (parsed via `ProjectConfig`/`load_resolved_config`) rejects unknown fields under `[context]` and that defaults are preserved when the `[context]` section is omitted.

- **Date**: 2026-12-20 11:26:37 +0000
- **Branch**: flow/add-a-unit-test-in-tests-config-20261220
- **Status**: Completed (1/1 tasks)

## Goal

Add a unit test in `tests/config_test.rs` verifying that `ContextConfig` (parsed via `ProjectConfig`/`load_resolved_config`) rejects unknown fields under `[context]` and that defaults are preserved when the `[context]` section is omitted.

## Non-Negotiable Constraints

- Change is strictly scoped to `tests/config_test.rs`; no application code or config file modifications.
- Do not create or edit `PROGRESS.md`.
- Prefer surgical `edit` (append new test) over rewriting `tests/config_test.rs`.
- Tests must use `tempdir` only; never touch the user's real `~/.local/state/flow/runs.db` (ADR 008 test isolation invariants).
- `ContextConfig` already has `#[serde(default, deny_unknown_fields)]`; the test must not require any production change.
- All documentation/commit messages in English; `make check` (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`) must pass.

## Tasks

- [x] **T1**: Add a test in `tests/config_test.rs` that (a) fails with `FlowError::Config` mentioning the unknown key when `.flow.toml` contains `[context]` with an unrecognized field, and (b) succeeds with `ContextConfig::default()` values (`file == "CONTEXT.md"`, `adr_dir == "docs/adr"`, `max_lines == 100`, `max_tokens == 2000`, `max_rule_tokens == 400`, `rules` empty, `adr_template` `None`) when `[context]` is omitted. | Files: `tests/config_test.rs` | Verify: `cargo test --test config_test`

## Execution Log

# Progress Log

## Goal
Add a unit test in tests/config_test.rs verifying that ContextConfig rejects unknown fields in [context] and preserves defaults when [context] is omitted. Keep the change strictly scoped to tests/config_test.rs and pass make check.

Next task: done

## T1 — Add a test in `tests/config_test.rs` that (a) fails with `FlowError::Config` mentioning the unknown key when `.flow.toml` contains `[context]` with an unrecognized field, and (b) succeeds with `ContextConfig::default()` values (`file == "CONTEXT.md"`, `adr_dir == "docs/adr"`, `max_lines == 100`, `max_tokens == 2000`, `max_rule_tokens == 400`, `rules` empty, `adr_template` `None`) when `[context]` is omitted. [2026-12-20 11:26:28]
- **Verify**: `cargo test --test config_test` passed (auto-verified by `flow`).
