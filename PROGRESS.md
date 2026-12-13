# PROGRESS.md — `pi-flow` v2

## Current State
- **Plan**: `PLAN.md` (Fase 1–5, 17 micro-task: `T1.1` → `T5.2`)
- **Next task**: `T2.1` (Selective Skill Selector `src/context/skills.rs`)
- **Toolchain verificata**: Mac `rustc 1.99.0` / `cargo 1.99.0`; su `platone` Rust non ancora installato (`rustup` da installare o cross-build release).

## Session Log
- **2026-12-13 (T1.6)**: Aggiunto `tests/cli_e2e_test.rs` (parità CLI v1: `--help`, `init`, `config show`, `--plan-only`, `loop`/`LOOP --dry-run`, `loop`, `complete`). Verificato `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (16/16) e `cargo build --release`. Fase 1 completata.
- **2026-12-13 (T1.5)**: Implementati `src/integrations/picot.rs` (HTML5 self-contained, multipart `/api/import`, verifica SHA-256 byte-per-byte), `src/doctor.rs` (`pi-flow doctor`), collegamento `--picot` / `pi-flow picot` in `src/main.rs` e `tests/picot_test.rs`. Verificato `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (15/15).
- **2026-12-13 (T1.4)**: Implementati `src/ui/console.rs` (renderer stream live) e `src/engine/mod.rs` (state machine `PLAN -> STEP LOOP -> HANDOFF -> COMPLETE`, `--dry-run`, `--plan-only`, `--max-steps`, guardia anti-stallo), collegati in `src/main.rs`, più `tests/engine_test.rs` (4/4). Verificato `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (13/13).
- **2026-12-13 (T1.3)**: Implementati `src/engine/plan.rs` (parser `PLAN.md`), `src/runners/mod.rs` (`PhaseRunner`, `RunEvent`, `PhaseKind`), `src/runners/pidev.rs` (`PiDevAdapter` streaming NDJSON con `Stdio::null()` e propagazione exit code) e `tests/pidev_adapter_test.rs`. Verificato `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (9/9).
- **2026-12-13 (T1.2)**: Implementati `src/lib.rs`, `src/config/mod.rs` (struct TOML con `deny_unknown_fields`, merge `global -> project`, `init_project_config`, `pi-flow init` e `pi-flow config show`) e `tests/config_test.rs`. Verificato `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --test config_test` (3/3) + unit (3/3).
- **2026-12-13 (T1.1)**: Archiviati `bin/` e `install.sh` in `legacy/`. Creati `Cargo.toml`, `Cargo.lock`, `Makefile`, `src/main.rs`, `src/error.rs`, `src/prompts.rs` (4 template embedded + override dir). Verificato `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (3/3), `cargo run -- --help`.
- **2026-12-13**: Definita architettura `pi-flow` v2 (Rust single binary, CLI + Daemon `axum`/SQLite/SSE, Harriet policy gate, runner ibrido `pi-dev` + `NativeOpenAiRunner` verso `parmenide`, Selective Skills + Context Packer, PicoT/ph-Sapiens/Cato/Deploy). Architettura pubblicata su PicoT (`http://platone:3030/document/261eb791-c6db-4b93-8c8a-5379ba698aba`). Pronto per implementazione da parte di Hydrogen a partire da `T1.1`.
