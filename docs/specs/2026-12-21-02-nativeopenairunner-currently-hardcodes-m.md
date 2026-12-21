# Spec: `NativeOpenAiRunner` currently hardcodes `max_tool_turns: 25` in `NativeOpenAiRunner::new`

- **Date**: 2026-12-21 12:50:53 +0000
- **Branch**: flow/in-pi-flow-collega-nativeopenair-20261221
- **Status**: Completed (3/3 tasks)

## Goal

`NativeOpenAiRunner` currently hardcodes `max_tool_turns: 25` in `NativeOpenAiRunner::new`

## Non-Negotiable Constraints

- Surgical `edit` operations only; do not rewrite whole files.
- Keep `PhaseRunner` trait, `PhaseRequest`, and `PhaseResult` signatures unchanged; add only
  additive builder/constructor APIs (no breaking signature changes).
- `NativeOpenAiRunner::new(name, provider)` must keep working exactly as today (default 25).
- Engine stop-and-handoff check (`src/engine/mod.rs` ~L614) must remain consistent with the cap
  passed to the runner (single source of truth; no double/incoherent failures; PLAN.md never
  corrupted; diagnostics go to PROGRESS.md).
- Keep flow stack-agnostic and zero-bloat; tests must never touch the real
  `~/.local/state/flow/runs.db` (ADR 008).
- Docs/ADRs/commit messages in English.
- Final gate (run by `flow complete`): `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.

## Tasks

- [x] **T1**: Add additive turn-cap API to the native runner: introduce a builder method (e.g. `NativeOpenAiRunner::with_max_turns(cap: usize) -> Self`) plus a small helper/const resolving the effective cap from an `Option<usize>` (project value clamped to a safety max, default 25 when omitted); keep `new()` behavior and the existing `pub max_tool_turns` field untouched for backward compatibility; add unit tests covering cap resolution (< 25 and > 25 values and the `None` default) | Files: `src/runners/native.rs` | Verify: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test native_runner_test`
- [x] **T2**: Migrate the call-site: in `PhaseRouter::resolve_runner_with_model` (`src/engine/router.rs`) read `cfg.project.max_turns_per_step` (falling back to global config resolution path if present) and apply it to the constructed `NativeOpenAiRunner` via the new T1 API; confirm the engine end-of-step check in `src/engine/mod.rs` (~L614) derives from the same effective value (factor out a shared resolver in `src/config/mod.rs` if needed) so runner stop and handoff stop stay aligned; update `tests/router_test.rs` accordingly | Files: `src/engine/router.rs`, `src/config/mod.rs`, `src/engine/mod.rs` | Verify: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test router_test`
- [x] **T3**: Add integration coverage in `tests/native_runner_test.rs` for the mocked OpenAI server: a runner configured with a low cap (< 25, e.g. 2 via the new API) on `MockMode::InfiniteLoop` stops with the `max_tool_turns` error, and a high cap (> 25, e.g. 30) allows more than 25 mocked tool-loop turns before finishing (extend the mock server with a loop mode that emits N turns then final text); assert the engine-level config path resolves overrides both below and above 25 via `tests/config_test.rs` if config resolution helpers changed | Files: `tests/native_runner_test.rs`, `tests/config_test.rs` | Verify: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test --test native_runner_test && cargo test --test config_test`

## Execution Log

# Progress Log

## Goal
In pi-flow, collega NativeOpenAiRunner al valore effettivo di max_turns_per_step (non solo al default hardcoded 25). 1) Config / runner wiring: - In src/config/mod.rs e/o src/engine/mod.rs: esponi/passa il cap effettivo di turni per step (considerando config globale, .flow.toml e override CLI se presente) ai runner nativi anziché lasciare un limite fisso a 25 in src/runners/native.rs. - In src/runners/native.rs: usa max_turns_per_step come default/override per max_tool_turns, mantenendo la retrocompatibilità con i caller esistenti e rispettando eventuali limiti di sicurezza. 2) Stop-and-handoff & coerenza: - Verifica che il controllo a fine step in src/engine/mod.rs resti allineato con il cap passato al runner (niente doppi fallimenti incoerenti o corruzione di PLAN.md; la diagnostica resta su PROGRESS.md). 3) Test e verifica: - Aggiungi/aggiorna test unitari o di integrazione che coprano override di max_turns_per_step (sia < 25 che > 25) con NativeOpenAiRunner. - Esegui cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test.

Next task: done

## T1 — Add additive turn-cap API to the native runner: introduce a builder method (e.g. `NativeOpenAiRunner::with_max_turns(cap: usize) -> Self`) plus a small helper/const resolving the effective cap from an `Option<usize>` (project value clamped to a safety max, default 25 when omitted); keep `new()` behavior and the existing `pub max_tool_turns` field untouched for backward compatibility; add unit tests covering cap resolution (< 25 and > 25 values and the `None` default) [2026-12-21 10:51:35]
- **Verify**: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test native_runner_test` passed (auto-verified by `flow`).

## T2 — Migrate the call-site: in `PhaseRouter::resolve_runner_with_model` (`src/engine/router.rs`) read `cfg.project.max_turns_per_step` (falling back to global config resolution path if present) and apply it to the constructed `NativeOpenAiRunner` via the new T1 API; confirm the engine end-of-step check in `src/engine/mod.rs` (~L614) derives from the same effective value (factor out a shared resolver in `src/config/mod.rs` if needed) so runner stop and handoff stop stay aligned; update `tests/router_test.rs` accordingly [2026-12-21 10:57:44]
- **Verify**: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test router_test` passed (auto-verified by `flow`).

## T3 — Add integration coverage in `tests/native_runner_test.rs` for the mocked OpenAI server: a runner configured with a low cap (< 25, e.g. 2 via the new API) on `MockMode::InfiniteLoop` stops with the `max_tool_turns` error, and a high cap (> 25, e.g. 30) allows more than 25 mocked tool-loop turns before finishing (extend the mock server with a loop mode that emits N turns then final text); assert the engine-level config path resolves overrides both below and above 25 via `tests/config_test.rs` if config resolution helpers changed [2026-12-21 11:21:39]
- **Verify**: `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test --test native_runner_test && cargo test --test config_test` passed (auto-verified by `flow`).
