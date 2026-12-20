# Spec: Create concise, numbered English ADRs in `docs/adr/` (starting at 002, keeping 001 intact, following the 001 template: Status, Date, Context, Decision, Consequences, Scope / Files) documenting flow's major architectural decisions, grounded in actual code inspection:

- **Date**: 2026-12-20 10:12:06 +0000
- **Branch**: flow/document-all-core-architectural-20261220
- **Status**: Completed (4/4 tasks)

## Goal

Create concise, numbered English ADRs in `docs/adr/` (starting at 002, keeping 001 intact, following the 001 template: Status, Date, Context, Decision, Consequences, Scope / Files) documenting flow's major architectural decisions, grounded in actual code inspection:

## Non-Negotiable Constraints

- Do NOT touch application code or configuration files; docs-only changes (new ADR files under `docs/adr/`, and at most a minimal `CONTEXT.md` touch-up).
- Keep `docs/adr/001-*.md` intact (it is a template/record; do not fill in or delete it).
- All ADRs and docs in English; concise; follow the 001 template headings exactly.
- Respect `CONTEXT.md` budget (< 100 lines) and `.flow.toml` `[context]` budgets.
- Prefer surgical `edit` operations over full-file rewrites.
- Ground every ADR in real code inspection (targeted reads/grep of `src/` files) — no invented facts.
- Each task leaves the repo passing; leave `make check` and full test suites to `flow complete`.

## Tasks

- [x] **T1**: Inspect `Cargo.toml`, `src/main.rs`, `src/lib.rs`, `src/engine/mod.rs`, `src/engine/plan.rs`, `src/integrations/git.rs`, and `prompts/*.md` as needed, then write ADR 002 (Rust single-binary CLI, no TUI) and ADR 003 (deterministic PLAN → STEP LOOP → COMPLETE orchestrator with isolated git branches and fail-closed verify gate) using the 001 template. | Files: `docs/adr/002-rust-single-binary-cli-no-tui.md`, `docs/adr/003-deterministic-orchestrator-fail-closed-verify.md` | Verify: `flow context check && test -s docs/adr/002-rust-single-binary-cli-no-tui.md && test -s docs/adr/003-deterministic-orchestrator-fail-closed-verify.md`
- [x] **T2**: Inspect `src/config/mod.rs`, `src/engine/router.rs`, `src/runners/{mod,pidev,cli,native}.rs` and `tests/router_test.rs` as needed, then write ADR 004 (multi-phase profile and workflow routing: local, hybrid, agy, native) and ADR 005 (generic Context Layer: CONTEXT.md, ADR index, glob rules, hard budgets; grounded in `src/context/layer.rs` and `tests/context_layer_test.rs`). | Files: `docs/adr/004-profile-workflow-routing.md`, `docs/adr/005-generic-context-layer.md` | Verify: `flow context check && test -s docs/adr/004-profile-workflow-routing.md && test -s docs/adr/005-generic-context-layer.md`
- [x] **T3**: Inspect `src/context/budget.rs`, `src/context/packer.rs`, `src/runners/usage.rs`, `src/store/{mod.rs,schema.sql}`, `src/benchmark.rs`, `tests/store_test.rs`, `tests/packer_test.rs`, `tests/cli_e2e_test.rs` as needed, then write ADR 006 (dynamic budget from `context_window`, symbol-focused truncation, relevance-ranked file map), ADR 007 (`UsageAdapter` trait + SQLite per-phase token persistence), and ADR 008 (benchmark manifest/CLI and test isolation invariants). | Files: `docs/adr/006-dynamic-budget-and-symbol-truncation.md`, `docs/adr/007-usage-adapter-sqlite-token-persistence.md`, `docs/adr/008-benchmark-and-test-isolation-invariants.md` | Verify: `flow context check && test -s docs/adr/006-dynamic-budget-and-symbol-truncation.md && test -s docs/adr/007-usage-adapter-sqlite-token-persistence.md && test -s docs/adr/008-benchmark-and-test-isolation-invariants.md`
- [x] **T4**: Re-check `CONTEXT.md` against the finalized ADR set and reality (`src/` structure); if and only if it diverges, make a surgical `edit` to align it (keep under 100 lines); ensure ADR index/links are consistent, then run final verification. | Files: `CONTEXT.md` | Verify: `flow context check && awk 'END{print NR}' CONTEXT.md && wc -w docs/adr/00[2-8]*.md`

## Execution Log

# Progress Log

## Goal
Document all core architectural decisions of flow by creating concise, numbered English ADRs in docs/adr/ (starting from 002, keeping 001 intact and using our ADR template: Status, Date, Context, Decision, Consequences, Scope / Files). Keep each task small (max 2-3 ADR files per step). Inspect the codebase to cover every major decision accurately: (1) Rust single-binary CLI architecture without TUI, (2) Deterministic PLAN -> STEP LOOP -> COMPLETE orchestrator with isolated git branches and fail-closed verify gate, (3) Multi-phase profile and workflow routing (local, hybrid, agy, native), (4) Generic Context Layer (CONTEXT.md, ADR index, glob rules, hard budgets), (5) Dynamic context budget from context_window, symbol-focused truncation, and relevance-ranked file map, (6) UsageAdapter pattern and SQLite per-phase token persistence, (7) Benchmark manifest/CLI and test isolation invariants. Update CONTEXT.md concisely only if needed to match reality, keep docs within budget, and verify with flow context check and make check.

Next task: done

## T1 — Inspect `Cargo.toml`, `src/main.rs`, `src/lib.rs`, `src/engine/mod.rs`, `src/engine/plan.rs`, `src/integrations/git.rs`, and `prompts/*.md` as needed, then write ADR 002 (Rust single-binary CLI, no TUI) and ADR 003 (deterministic PLAN → STEP LOOP → COMPLETE orchestrator with isolated git branches and fail-closed verify gate) using the 001 template. [2026-12-20 10:00:15]
- **Verify**: `flow context check && test -s docs/adr/002-rust-single-binary-cli-no-tui.md && test -s docs/adr/003-deterministic-orchestrator-fail-closed-verify.md` passed (auto-verified by `flow`).

## T2 — Inspect `src/config/mod.rs`, `src/engine/router.rs`, `src/runners/{mod,pidev,cli,native}.rs` and `tests/router_test.rs` as needed, then write ADR 004 (multi-phase profile and workflow routing: local, hybrid, agy, native) and ADR 005 (generic Context Layer: CONTEXT.md, ADR index, glob rules, hard budgets; grounded in `src/context/layer.rs` and `tests/context_layer_test.rs`). [2026-12-20 10:03:53]
- **Verify**: `flow context check && test -s docs/adr/004-profile-workflow-routing.md && test -s docs/adr/005-generic-context-layer.md` passed (auto-verified by `flow`).

## T3 — Inspect `src/context/budget.rs`, `src/context/packer.rs`, `src/runners/usage.rs`, `src/store/{mod.rs,schema.sql}`, `src/benchmark.rs`, `tests/store_test.rs`, `tests/packer_test.rs`, `tests/cli_e2e_test.rs` as needed, then write ADR 006 (dynamic budget from `context_window`, symbol-focused truncation, relevance-ranked file map), ADR 007 (`UsageAdapter` trait + SQLite per-phase token persistence), and ADR 008 (benchmark manifest/CLI and test isolation invariants). [2026-12-20 10:09:39]
- **Verify**: `flow context check && test -s docs/adr/006-dynamic-budget-and-symbol-truncation.md && test -s docs/adr/007-usage-adapter-sqlite-token-persistence.md && test -s docs/adr/008-benchmark-and-test-isolation-invariants.md` passed (auto-verified by `flow`).

## T4 — Re-check `CONTEXT.md` against the finalized ADR set and reality (`src/` structure); if and only if it diverges, make a surgical `edit` to align it (keep under 100 lines); ensure ADR index/links are consistent, then run final verification. [2026-12-20 10:12:04]
- **Verify**: `flow context check && awk 'END{print NR}' CONTEXT.md && wc -w docs/adr/00[2-8]*.md` passed (auto-verified by `flow`).
