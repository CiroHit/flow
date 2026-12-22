# Spec: Close the last two pre-release refinements before publishing `flow`:

- **Date**: 2026-12-22 11:02:13 +0000
- **Branch**: flow/chiudi-le-ultime-due-rifiniture-20261222
- **Status**: Completed (2/2 tasks)

## Goal

Close the last two pre-release refinements before publishing `flow`:

## Non-Negotiable Constraints

- Do NOT modify any Rust logic or application code outside doc-comments in `src/main.rs`.
- Prefer surgical `edit` operations; do NOT rewrite entire files unnecessarily.
- Do NOT duplicate existing ADRs 009–012 or delete historical ADR 004 (already marked `superseded by [ADR 010](010-simplified-config-and-phase-routing.md)`).
- Keep all documentation, ADRs, and commit messages in English.
- Keep `CONTEXT.md` under 100 lines and only edit it if ADR references need alignment.
- Leave global lint/format/full-suite checks (`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`) to `flow complete`.

## Tasks

- [x] **T1**: Replace `(e.g. local-fast, hybrid)` with `(e.g. local-fast, agy)` in all five `--profile` doc-comments in `src/main.rs` (top-level `Cli`, `Commands::Loop`, `Commands::Complete`, `Commands::Analyze`, `Commands::Craft`) to match `Config::default()` (`local-fast`, `agy`); confirm `--workflow` examples (`local, hybrid`) remain valid real workflows from `Config::default()` and change no Rust logic | Files: `src/main.rs` | Verify: `cargo test --bin flow`
- [x] **T2**: Verify `docs/adr/004`, `009`–`012`, and `CONTEXT.md` against the current codebase (all four required topics and ADR 004 supersession are already present without duplication) and add the missing markdown link for ADR 012 in `docs/adr/003-deterministic-orchestrator-fail-closed-verify.md` | Files: `docs/adr/003-deterministic-orchestrator-fail-closed-verify.md` | Verify: `cargo run --quiet -- context check`

## Execution Log

# Progress Log

## Goal
Chiudi le ultime due rifiniture prima della pubblicazione: 1) Help text di --profile (src/main.rs): - Correggi il doc-comment di --profile intorno alla riga 79 dove compare '(e.g. local-fast, hybrid)', perché hybrid è un workflow e non un profilo. - Controlla i profili effettivamente definiti in src/config/mod.rs (Config::default()) e sostituisci l'esempio con nomi di profilo reali e coerenti; controlla al volo che anche --workflow mostri solo esempi di workflow reali. - Non modificare altra logica o altro codice Rust. 2) Aggiornamento ADR in docs/adr/: - Leggi tutti i file presenti in docs/adr/ (incluso l'eventuale ADR 004 citato nell'audit), CONTEXT.md e .flow.toml per rispettare numerazione, lingua, naming e formato già in uso ed evitare duplicati rispetto a quanto potrebbe essere già stato scritto sul branch corrente. - Se qualche ADR esistente è superato dall'architettura attuale, aggiorna il suo stato a Superseded rimandando al nuovo ADR senza cancellare lo storico. - Aggiungi o completa ADR concisi, basati solo sul codice attuale, che documentino: - [hooks] shell generici al posto delle integrazioni personali in-tree (harriet, picot, cato, memory); - modello di configurazione semplificato (profili single-runner, [workflows.*], risoluzione per fase di provider/timeout/budget, default native:local); - contratto semantico ToolAccess::{Full, ReadOnly} e disaccoppiamento di RunControlState dal renderer ANSI (con riconoscimento dei tool nativi per auto-verify); - separazione strutturale CLI/Engine (src/cli/*, src/engine/plan_io.rs) e gate verify/deploy async bounded. - Tocca CONTEXT.md solo se serve allineare riferimenti agli ADR. 3) Verifica: - flow context check && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test.

Next task: done

## T1 — Replace `(e.g. local-fast, hybrid)` with `(e.g. local-fast, agy)` in all five `--profile` doc-comments in `src/main.rs` (top-level `Cli`, `Commands::Loop`, `Commands::Complete`, `Commands::Analyze`, `Commands::Craft`) to match `Config::default()` (`local-fast`, `agy`); confirm `--workflow` examples (`local, hybrid`) remain valid real workflows from `Config::default()` and change no Rust logic [2026-12-22 11:01:47]
- **Verify**: `cargo test --bin flow` passed (auto-verified by `flow`).

## T2 — Verify `docs/adr/004`, `009`–`012`, and `CONTEXT.md` against the current codebase (all four required topics and ADR 004 supersession are already present without duplication) and add the missing markdown link for ADR 012 in `docs/adr/003-deterministic-orchestrator-fail-closed-verify.md` [2026-12-22 11:02:09]
- **Verify**: `cargo run --quiet -- context check` passed (auto-verified by `flow`).
