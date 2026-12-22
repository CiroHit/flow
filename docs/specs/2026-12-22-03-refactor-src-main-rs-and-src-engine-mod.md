# Spec: Refactor `src/main.rs` and `src/engine/mod.rs` to separate responsibilities without changing CLI behavior or public APIs:

- **Date**: 2026-12-22 10:37:16 +0000
- **Branch**: flow/rifattorizza-src-main-rs-e-src-e-20261222
- **Status**: Completed (5/5 tasks)

## Goal

Refactor `src/main.rs` and `src/engine/mod.rs` to separate responsibilities without changing CLI behavior or public APIs:

## Non-Negotiable Constraints

- Keep refactoring strictly scoped to `src/main.rs`, `src/engine/mod.rs`, `src/runners/tools.rs` (minimal `pub(crate)` visibility change for `drain_limited` only), newly extracted modules under `src/cli/` and `src/engine/plan_io.rs`, and regression tests in `tests/cli_e2e_test.rs` and `tests/engine_test.rs`.
- Preserve all public APIs of `pi_flow::engine` (including `tick_task_line`, `run_workflow`, `run_workflow_with_router`, `router_from_single`, `run_step_verify`, `WorkflowMode`, `WorkflowOptions`, `ContextOptions`, `WorkflowOutcome`).
- Do not let tests touch the user's real `~/.local/state/flow/runs.db` or `~/.config/flow` (always isolate `HOME`, `XDG_STATE_HOME`, `XDG_CONFIG_HOME`).
- Prefer surgical `edit` operations over full-file rewrites when updating existing files.
- Leave global `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and full `cargo test` to `flow complete`.
- Do not create or edit `PROGRESS.md` during planning.

## Tasks

- [x] **T1**: Create `src/engine/plan_io.rs` extracting `PLAN.md`/`PROGRESS.md` persistence (`tick_task_line`, `ensure_progress_initialized`, `append_progress_entry`, `append_progress_diagnostic`, and thin wrappers for reading/ticking/archiving `PLAN.md`), mark `drain_limited` as `pub(crate)` in `src/runners/tools.rs`, and update `src/engine/mod.rs` to re-export `plan_io::tick_task_line` and call `plan_io` and `crate::runners::tools::drain_limited` instead of duplicating them | Files: `src/engine/plan_io.rs`, `src/engine/mod.rs`, `src/runners/tools.rs` | Verify: `cargo test --lib engine && cargo test --lib runners::tools`
- [x] **T2**: Create `src/cli/` modules (`mod.rs`, `analyze.rs`, `craft.rs`, `context.rs`, `benchmark.rs`, `history.rs`, `config.rs`, `complete.rs`, `loop_cmd.rs`) extracting shared CLI helpers (`write_stdout_line`, `execute_workflow`, `execute_workflow_with_bump`, `context_options_from`, `run_readonly_prompt`) and each subcommand handler verbatim without changing user-facing output or behavior | Files: `src/cli/mod.rs`, `src/cli/analyze.rs`, `src/cli/craft.rs`, `src/cli/context.rs`, `src/cli/benchmark.rs`, `src/cli/history.rs`, `src/cli/config.rs`, `src/cli/complete.rs`, `src/cli/loop_cmd.rs` | Verify: `cargo check --lib`
- [x] **T3**: Refactor `src/main.rs` into a thin entry point declaring `mod cli;`, delegating all `Commands` variants to `src/cli/*`, removing duplicate legacy positional routing (`loop`/`LOOP`/`resume`/`complete`) outside clap `Subcommand` (keeping `--resume`, `--dry-run`, and goal args working), and moving or updating unit tests (`sanitize_crafted_goal` and clap parsing) | Files: `src/main.rs`, `src/cli/mod.rs`, `src/cli/craft.rs` | Verify: `cargo test --bin flow`
- [x] **T4**: Update `tests/cli_e2e_test.rs` to cover the documented clap subcommands (`init`, `config show`, `loop --dry-run`, `loop`, `complete`, `history`, `context check`, `benchmark schema`) without depending on removed legacy positional routing | Files: `tests/cli_e2e_test.rs` | Verify: `cargo test --test cli_e2e_test`
- [x] **T5**: Add regression tests in `tests/engine_test.rs` for `plan_io` persistence (`ensure_progress_initialized`, `append_progress_entry`, `append_progress_diagnostic`, `tick_task_line` on disk) and dirty working tree recovery (reconciled commit when a prior done task is uncommitted, and warning when dirty changes belong to a pending task) | Files: `tests/engine_test.rs` | Verify: `cargo test --test engine_test`

## Execution Log

# Progress Log

## Goal
Rifattorizza src/main.rs e src/engine/mod.rs separando le responsabilità, senza modificare il comportamento CLI né le API pubbliche. 1) Split src/main.rs: - Estrai i sottocomandi analyze, craft, context, benchmark, history, config, complete e loop in moduli dedicati sotto src/cli/ (o src/commands/), lasciando src/main.rs come entry point sottile. - Rimuovi il routing posizionale legacy duplicato fuori dai Subcommand clap, verificando che tutti i sottocomandi documentati continuino a funzionare. 2) Split src/engine/mod.rs: - Estrai la lettura, modifica e archiviazione di PLAN.md e PROGRESS.md in un modulo dedicato (es. src/engine/plan_io.rs o src/engine/state.rs), separando orchestration da persistence. - Rimuovi la duplicazione di drain_limited riusando l'implementazione condivisa in src/runners/tools.rs. - Limita il refactoring esclusivamente a src/main.rs, src/engine/mod.rs e ai nuovi moduli estratti (nessun refactoring fuori perimetro). 3) Test e verifica: - Aggiungi o aggiorna test di regressione per CLI, engine e gestione dello stato (incluso recovery su working tree sporco). - Verifica: cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test.

Next task: done

## T1 — Create `src/engine/plan_io.rs` extracting `PLAN.md`/`PROGRESS.md` persistence (`tick_task_line`, `ensure_progress_initialized`, `append_progress_entry`, `append_progress_diagnostic`, and thin wrappers for reading/ticking/archiving `PLAN.md`), mark `drain_limited` as `pub(crate)` in `src/runners/tools.rs`, and update `src/engine/mod.rs` to re-export `plan_io::tick_task_line` and call `plan_io` and `crate::runners::tools::drain_limited` instead of duplicating them [2026-12-22 10:34:37]
- **Verify**: `cargo test --lib engine && cargo test --lib runners::tools` passed (auto-verified by `flow`).

## T2 — Create `src/cli/` modules (`mod.rs`, `analyze.rs`, `craft.rs`, `context.rs`, `benchmark.rs`, `history.rs`, `config.rs`, `complete.rs`, `loop_cmd.rs`) extracting shared CLI helpers (`write_stdout_line`, `execute_workflow`, `execute_workflow_with_bump`, `context_options_from`, `run_readonly_prompt`) and each subcommand handler verbatim without changing user-facing output or behavior [2026-12-22 10:35:20]
- **Verify**: `cargo check --lib` passed (auto-verified by `flow`).

## T3 — Refactor `src/main.rs` into a thin entry point declaring `mod cli;`, delegating all `Commands` variants to `src/cli/*`, removing duplicate legacy positional routing (`loop`/`LOOP`/`resume`/`complete`) outside clap `Subcommand` (keeping `--resume`, `--dry-run`, and goal args working), and moving or updating unit tests (`sanitize_crafted_goal` and clap parsing) [2026-12-22 10:35:49]
- **Verify**: `cargo test --bin flow` passed (auto-verified by `flow`).

## T4 — Update `tests/cli_e2e_test.rs` to cover the documented clap subcommands (`init`, `config show`, `loop --dry-run`, `loop`, `complete`, `history`, `context check`, `benchmark schema`) without depending on removed legacy positional routing [2026-12-22 10:36:02]
- **Verify**: `cargo test --test cli_e2e_test` passed (auto-verified by `flow`).

## T5 — Add regression tests in `tests/engine_test.rs` for `plan_io` persistence (`ensure_progress_initialized`, `append_progress_entry`, `append_progress_diagnostic`, `tick_task_line` on disk) and dirty working tree recovery (reconciled commit when a prior done task is uncommitted, and warning when dirty changes belong to a pending task) [2026-12-22 10:36:29]
- **Verify**: `cargo test --test engine_test` passed (auto-verified by `flow`).
