# Spec: Complete the final 5 pre-release cleanup and decoupling refinements:

- **Date**: 2026-12-22 10:57:48 +0000
- **Branch**: flow/chiudi-gli-ultimi-5-ritocchi-di-20261222
- **Status**: Completed (3/3 tasks)

## Goal

Complete the final 5 pre-release cleanup and decoupling refinements:

## Non-Negotiable Constraints

- Keep `flow` stack-agnostic and zero-bloat; prefer deterministic rules over magic.
- Prefer surgical edits (`edit`) over full-file rewrites.
- Never let tests write to the user's real `~/.local/state/flow/runs.db`.
- Write all documentation, comments, and commit messages in English.
- Keep `CONTEXT.md` concise (under 100 lines).
- Do not modify `src/error.rs`, `src/config/mod.rs`, or `tests/config_test.rs` (out of scope for these 5 items).
- Global format/lint/full-suite checks (`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`) are run during `flow complete`.

## Tasks

- [x] **T1**: Extend `RunControlState` (`src/engine/state.rs`) to recognize native runner tools (`run_cmd` alongside `bash`; `write_file` and `append_file` alongside `edit`/`write`) in `on_tool_start` / `on_tool_end`, add an `on_event(&mut self, ev: &RunEvent)` helper to drive state transitions from the runner event stream, and add unit tests verifying `already_verified` and `edited_after_bash` for both `pi-dev` (`bash`/`edit`/`write`) and native (`run_cmd`/`write_file`/`append_file`) tool sequences. | Files: `src/engine/state.rs` | Verify: `cargo test --lib engine::state`
- [x] **T2**: Decouple `RunControlState` from the console renderer: update `invoke_phase` in `src/engine/mod.rs` to consume incoming `RunEvent`s in an engine-owned task that updates `RunControlState` via `on_event` and optionally forwards events to `spawn_console_renderer`, and remove `RunControlState`/`RenderStats` coupling from `src/ui/console.rs` so `spawn_console_renderer` only handles ANSI rendering and returns `JoinHandle<()>`. | Files: `src/engine/mod.rs`, `src/ui/console.rs` | Verify: `cargo test --lib ui::console && cargo test --test engine_test`
- [x] **T3**: Clean up CLI help text, doctor fix hint, dead policy module, and `CONTEXT.md`: update `Doctor` doc-comment in `src/main.rs` to remove Harriet and replace `agy` examples in `--workflow` / `--profile` / `--plan-profile` / subcommand doc-comments with neutral examples (e.g. `local`, `hybrid`, `local-fast`); change `flow config init` to `flow setup` in `src/doctor.rs`; delete empty `src/policy/mod.rs` and remove `pub mod policy;` from `src/lib.rs`; update `CONTEXT.md` to remove `cato`, `picot`, `memory`, and `src/policy/` (`harriet`) and add `src/cli/` and `src/hooks.rs`. | Files: `src/main.rs`, `src/doctor.rs`, `src/lib.rs`, `src/policy/mod.rs`, `CONTEXT.md` | Verify: `cargo test --lib doctor && cargo test --bin flow`

## Execution Log

# Progress Log

## Goal
Chiudi gli ultimi 5 ritocchi di pulizia e disaccoppiamento prima del release: 1) Disaccoppia davvero RunControlState dal renderer console (src/engine/mod.rs, src/engine/state.rs, src/ui/console.rs): - In invoke_phase, fai aggiornare RunControlState da un consumer nell'engine sugli eventi in arrivo e inoltra opzionalmente gli eventi a spawn_console_renderer, così l'engine non dipende più dal return value del renderer ANSI per turns/token/verify-skip. 2) Riconoscimento tool nativi in RunControlState (src/engine/state.rs): - Estendi on_tool_start / on_tool_end affinché riconoscano anche i tool di NativeOpenAiRunner (run_cmd oltre a bash; write_file e append_file oltre a edit/write), così already_verified e edited_after_bash funzionano correttamente anche su native:*. 3) Pulizia CLI help e doctor hint: - In src/main.rs: aggiorna il doc-comment del subcommand Doctor rimuovendo il riferimento a Harriet, e sostituisci eventuali esempi con agy nei commenti di --workflow / --profile con esempi neutri (es. local / hybrid). - In src/doctor.rs: correggi il fix hint da 'flow config init' a 'flow setup'. 4) Pulizia moduli e CONTEXT.md: - Rimuovi il modulo vuoto src/policy/mod.rs e l'export 'pub mod policy;' in src/lib.rs. - Aggiorna CONTEXT.md rimuovendo i riferimenti a cato, picot, memory e src/policy/ (harriet) e aggiungendo src/cli/ e src/hooks.rs. 5) Test e verifica: - Aggiungi un test unitario in src/engine/state.rs che verifichi already_verified ed edited_after_bash sia con i tool pi-dev (bash/edit/write) sia con i tool nativi (run_cmd/write_file/append_file). - Verifica: cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test.

Next task: done

## T1 — Extend `RunControlState` (`src/engine/state.rs`) to recognize native runner tools (`run_cmd` alongside `bash`; `write_file` and `append_file` alongside `edit`/`write`) in `on_tool_start` / `on_tool_end`, add an `on_event(&mut self, ev: &RunEvent)` helper to drive state transitions from the runner event stream, and add unit tests verifying `already_verified` and `edited_after_bash` for both `pi-dev` (`bash`/`edit`/`write`) and native (`run_cmd`/`write_file`/`append_file`) tool sequences. [2026-12-22 10:56:57]
- **Verify**: `cargo test --lib engine::state` passed (auto-verified by `flow`).

## T2 — Decouple `RunControlState` from the console renderer: update `invoke_phase` in `src/engine/mod.rs` to consume incoming `RunEvent`s in an engine-owned task that updates `RunControlState` via `on_event` and optionally forwards events to `spawn_console_renderer`, and remove `RunControlState`/`RenderStats` coupling from `src/ui/console.rs` so `spawn_console_renderer` only handles ANSI rendering and returns `JoinHandle<()>`. [2026-12-22 10:57:21]
- **Verify**: `cargo test --lib ui::console && cargo test --test engine_test` passed (auto-verified by `flow`).

## T3 — Clean up CLI help text, doctor fix hint, dead policy module, and `CONTEXT.md`: update `Doctor` doc-comment in `src/main.rs` to remove Harriet and replace `agy` examples in `--workflow` / `--profile` / `--plan-profile` / subcommand doc-comments with neutral examples (e.g. `local`, `hybrid`, `local-fast`); change `flow config init` to `flow setup` in `src/doctor.rs`; delete empty `src/policy/mod.rs` and remove `pub mod policy;` from `src/lib.rs`; update `CONTEXT.md` to remove `cato`, `picot`, `memory`, and `src/policy/` (`harriet`) and add `src/cli/` and `src/hooks.rs`. [2026-12-22 10:57:42]
- **Verify**: `cargo test --lib doctor && cargo test --bin flow` passed (auto-verified by `flow`).
