# Spec: Align the Cargo package/crate name with the `flow` binary (`pi-flow` -> `flow`), remove the unused `sha2` dependency and regenerate `Cargo.lock`, update active documentation (`README.md`, `docs/manual.md`, and ADR 002), and replace the hardcoded release tag (`v0.20.0`) in GitHub Releases install commands with an explicit `<latest-tag>` placeholder.

- **Date**: 2026-12-22 11:20:44 +0000
- **Branch**: flow/allinea-il-nome-del-package-crat-20261222
- **Status**: Completed (4/4 tasks)

## Goal

Align the Cargo package/crate name with the `flow` binary (`pi-flow` -> `flow`), remove the unused `sha2` dependency and regenerate `Cargo.lock`, update active documentation (`README.md`, `docs/manual.md`, and ADR 002), and replace the hardcoded release tag (`v0.20.0`) in GitHub Releases install commands with an explicit `<latest-tag>` placeholder.

## Non-Negotiable Constraints

- Do NOT modify the local folder path, git remote URLs (`origin`/`github`), historical files under `docs/specs/`, or intentional legacy config/prompt fallbacks (`src/config/mod.rs` for `pi-flow/config.toml` and `.pi-flow.toml`, `src/prompts.rs` for `pi-flow/prompts/`, `PI_FLOW_CONFIG`).
- Do NOT touch `Makefile`, `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `tests/cli_e2e_test.rs`, or `CONTEXT.md` — already verified clean of `pi-flow`/`pi_flow` package references.
- Do NOT replace `v0.20.0` with `v1.0.0` or any specific release tag; use `VERSION="<latest-tag>" # replace with the latest release tag from GitHub Releases`.
- Note: `src/store/mod.rs` and `src/store/schema.sql` contain `sha256` identifiers (column/field names), which are unrelated to the `sha2` crate and must remain untouched. `src/benchmark.rs` lines 342/372 contain test fixture strings `"pi-flow"` — leave untouched and note in the final summary.
- Prefer surgical `edit` changes over full-file rewrites.
- Write documentation and comments in English.
- Do NOT run `cargo clippy --all-targets -- -D warnings` or `make check` in per-task `Verify:` commands; leave full lint/format/test suite checks to `flow complete`.

## Tasks

- [x] **T1**: Rename `[package] name` from `"pi-flow"` to `"flow"` and remove `sha2 = "0.10"` in `Cargo.toml`, regenerate `Cargo.lock`, and update `pi_flow::` imports in `src/main.rs` and the doc comment in `src/error.rs` to `flow` | Files: `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/error.rs` | Verify: `cargo check --lib --bins`
- [x] **T2**: Update `pi_flow::` references to `flow::` in config, context, git, packer, skills, store, and benchmark manifest tests | Files: `tests/benchmark_manifest_test.rs`, `tests/config_test.rs`, `tests/context_layer_test.rs`, `tests/git_workflow_test.rs`, `tests/packer_test.rs`, `tests/skills_test.rs`, `tests/store_test.rs` | Verify: `cargo test --test benchmark_manifest_test --test config_test --test context_layer_test --test git_workflow_test --test packer_test --test skills_test --test store_test`
- [x] **T3**: Update `pi_flow::` references to `flow::` in engine, router, and runner tests | Files: `tests/cli_adapter_test.rs`, `tests/engine_test.rs`, `tests/native_runner_test.rs`, `tests/pidev_adapter_test.rs`, `tests/router_test.rs` | Verify: `cargo test --test cli_adapter_test --test engine_test --test native_runner_test --test pidev_adapter_test --test router_test`
- [x] **T4**: Remove the `Binary vs. crate name` note in `README.md`, replace `VERSION="v0.20.0"` with `VERSION="<latest-tag>" # replace with the latest release tag from GitHub Releases`, update active `pi-flow` crate references to `flow` in `docs/manual.md` (keeping legacy fallback notes intact) and `docs/adr/002-rust-single-binary-cli-no-tui.md` | Files: `README.md`, `docs/manual.md`, `docs/adr/002-rust-single-binary-cli-no-tui.md` | Verify: `flow context check && ! git grep -n "pi_flow" src/ tests/ && ! git grep -n '^sha2[[:space:]]*=' Cargo.toml && ! git grep -n 'v0\.20\.0' README.md docs/manual.md`

## Execution Log

# Progress Log

## Goal
Allinea il nome del package/crate al binario flow, rimuovi la dipendenza inutilizzata sha2, aggiorna la documentazione e fai un patch version bump: 1) Rename del crate (pi-flow -> flow): - In Cargo.toml cambia [package] name da 'pi-flow' a 'flow' (mantenendo coerenti [[bin]] e l'eventuale sezione [lib] senza introdurre discrepanze tra package, lib e binary). - Aggiorna tutti i riferimenti Rust da 'pi_flow' a 'flow' in src/, tests/ e in eventuali doc-test o commenti di codice. - Controlla Makefile, .github/workflows/ci.yml, .github/workflows/release.yml e tests/cli_e2e_test.rs per eventuali riferimenti al vecchio nome package 'pi-flow' (es. flag -p pi-flow o percorsi di build) e allineali a 'flow'. - Vincolo: NON modificare il path della cartella locale, gli URL dei remote git (origin/github), lo storico in docs/specs/ o eventuali fallback config legacy (.pi-flow.toml, PI_FLOW_CONFIG) se ancora intenzionalmente gestiti nel codice; limitati a segnalarli nel riepilogo se presenti. 2) Rimozione dipendenza inutilizzata sha2: - Verifica con 'git grep -n sha2 src/ tests/' che non esistano riferimenti residui. - Rimuovi sha2 da Cargo.toml e rigenera Cargo.lock. 3) Aggiornamento documentazione: - In README.md, docs/manual.md e CONTEXT.md rimuovi le note/spiegazioni sul disallineamento 'Binary vs. crate name' (flow vs pi-flow) e allinea eventuali riferimenti attivi al nuovo nome package/crate 'flow'. - Controlla docs/adr/ solo se un ADR attivo dichiara ancora il crate come 'pi-flow' e aggiornalo in modo minimale e coerente. Non riscrivere file storici in docs/specs/. 4) Patch version bump: - Leggi la versione attuale in Cargo.toml e incrementa solo il numero di patch (x.y.z -> x.y.(z+1)). - Rigenera/allinea Cargo.lock e verifica se la versione e' hardcoded altrove nel repo (es. test o docs) aggiornandola solo dove effettivamente gestita come versione corrente. 5) Verifica finale: - Controlla con git grep che non restino riferimenti errati a 'pi_flow' in src/ e tests/ ne' a 'sha2' in Cargo.toml/src/tests. - Esegui: flow context check && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test (senza warning su sha2 o dipendenze inutilizzate).

Next task: done

## T1 — Rename `[package] name` from `"pi-flow"` to `"flow"` and remove `sha2 = "0.10"` in `Cargo.toml`, regenerate `Cargo.lock`, and update `pi_flow::` imports in `src/main.rs` and the doc comment in `src/error.rs` to `flow` [2026-12-22 11:19:43]
- **Verify**: `cargo check --lib --bins` passed (auto-verified by `flow`).

## T2 — Update `pi_flow::` references to `flow::` in config, context, git, packer, skills, store, and benchmark manifest tests [2026-12-22 11:20:05]
- **Verify**: `cargo test --test benchmark_manifest_test --test config_test --test context_layer_test --test git_workflow_test --test packer_test --test skills_test --test store_test` passed (auto-verified by `flow`).

## T3 — Update `pi_flow::` references to `flow::` in engine, router, and runner tests [2026-12-22 11:20:23]
- **Verify**: `cargo test --test cli_adapter_test --test engine_test --test native_runner_test --test pidev_adapter_test --test router_test` passed (auto-verified by `flow`).

## T4 — Remove the `Binary vs. crate name` note in `README.md`, replace `VERSION="v0.20.0"` with `VERSION="<latest-tag>" # replace with the latest release tag from GitHub Releases`, update active `pi-flow` crate references to `flow` in `docs/manual.md` (keeping legacy fallback notes intact) and `docs/adr/002-rust-single-binary-cli-no-tui.md` [2026-12-22 11:20:35]
- **Verify**: `flow context check && ! git grep -n "pi_flow" src/ tests/ && ! git grep -n '^sha2[[:space:]]*=' Cargo.toml && ! git grep -n 'v0\.20\.0' README.md docs/manual.md` passed (auto-verified by `flow`).
