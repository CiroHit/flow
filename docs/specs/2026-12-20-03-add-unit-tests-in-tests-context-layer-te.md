# Spec: Add unit tests in `tests/context_layer_test.rs` covering the Context Layer's custom ADR template behavior: `create_adr_file` renders `{{NUMBER}}`, `{{TITLE}}`, `{{DATE}}` placeholders from `ContextConfig::adr_template`, and returns a clear error (`FlowError::Config("ADR template file not found: <path>")`) when `adr_template` points to a missing file.

- **Date**: 2026-12-20 10:37:10 +0000
- **Branch**: flow/add-a-unit-test-in-tests-context-20261220
- **Status**: Completed (1/1 tasks)

## Goal

Add unit tests in `tests/context_layer_test.rs` covering the Context Layer's custom ADR template behavior: `create_adr_file` renders `{{NUMBER}}`, `{{TITLE}}`, `{{DATE}}` placeholders from `ContextConfig::adr_template`, and returns a clear error (`FlowError::Config("ADR template file not found: <path>")`) when `adr_template` points to a missing file.

## Non-Negotiable Constraints

- Strictly scoped change: only `tests/context_layer_test.rs` may be modified; no application code or config changes.
- Existing tests assert `create_adr_file` returns `Ok` path `docs/adr/001-use-context-layer.md` and rely on `adr_template: None` default behavior — do not break them.
- Never write to the real `~/.local/state/flow/runs.db`; use temp dirs like existing tests do.
- Prefer surgical `edit` operations over rewriting full files.
- Must pass `make check` (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).

## Tasks

- [x] **T1**: Add `custom_adr_template_renders_placeholders` test in `tests/context_layer_test.rs`: build a temp repo with a template file containing `{{NUMBER}}`/`{{TITLE}}`/`{{DATE}}`, set `adr_template`, call `create_adr_file`, assert rendered content (001 number, title, YYYY-MM-DD date). Also add `create_adr_file_errors_when_template_missing` asserting the error message names the missing template path. | Files: `tests/context_layer_test.rs` | Verify: `cargo test --test context_layer_test && cargo fmt --check`

## Execution Log

# Progress Log

## Goal
Add a unit test in tests/context_layer_test.rs covering custom adr_template rendering ({{NUMBER}}, {{TITLE}}, {{DATE}}) and verify that create_adr_file errors clearly when adr_template points to a missing file. Keep the change strictly scoped to tests/context_layer_test.rs and pass make check.

Next task: done

## T1 — Add `custom_adr_template_renders_placeholders` test in `tests/context_layer_test.rs`: build a temp repo with a template file containing `{{NUMBER}}`/`{{TITLE}}`/`{{DATE}}`, set `adr_template`, call `create_adr_file`, assert rendered content (001 number, title, YYYY-MM-DD date). Also add `create_adr_file_errors_when_template_missing` asserting the error message names the missing template path. [2026-12-20 10:36:10]
- **Verify**: `cargo test --test context_layer_test && cargo fmt --check` passed (auto-verified by `flow`).
