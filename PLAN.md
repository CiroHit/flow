# Plan: `flow` v0.3.0 — Lean Async Local-AI Orchestrator, Git Branch Workflow & Agnostic Runners

## Goal

Evolvere `flow` (`pi-flow`) verso una v0.3.0 snella, affidabile e agnostica rispetto all'agente AI, ottimizzata per l'uso asincrono con `parmenide` (`Qwen4-35B-A3B` a 128K) o altri tool CLI come `agy`:

1. **Default lean**: spegnere di default `cato` e `sapiens` (restano opt-in da config) e saltare il `HANDOFF` LLM quando tutti i task in `PLAN.md` sono già `[x]`.
2. **Runner agnostico (`pi` opzionale)**: aggiungere il preset `agy` (`agy -p "{prompt}" --mode accept-edits`) in `GenericCliAdapter` + profilo built-in `agy` in `Config::default()`.
3. **Qualità + Velocità asincrona**: `step_thinking` configurabile sul profilo (default `"minimal"` per `local-fast`), abbinato a `--thinking-token-budget 1024` nello script `use-splash-fast.sh` su `parmenide`.
4. **Flusso Git isolato con protocollo di coordinamento crash-safe**:
   - Branch dedicata (`flow/<slug>-<YYYYMMDD>`) creata da `main` al `PLAN` (se `git.auto_branch = true`).
   - Commit automatico dopo ogni step completato (`feat(flow): <Tn> — <titolo>`) con protocollo di riconciliazione in caso di crash/interruzione.
5. **Pipeline `complete` configurabile**:
   - `[complete].steps` configurabile in `.flow.toml` (default: `["verify", "commit", "merge", "push", "deploy", "health"]`).
   - `[git].merge_strategy` configurabile (default `"no-ff"`, supporta `"squash"` e `"ff-only"`).

## Non-Negotiable Constraints & Global Verification Contract

- Stack: Rust (edition 2021), `tokio`, `clap`, `serde`/`toml`, `chrono`, `ratatui`.
- **Nessuna dipendenza crate nuova** (usare solo i crate già presenti in `Cargo.toml`).
- **Compatibilità backward**: `.flow.toml` esistenti (come `sunflower/.flow.toml`) devono continuare a parsare senza errori (`#[serde(default, deny_unknown_fields)]`).
- **Sicurezza Git**: non toccare mai `main` se `verify` fallisce; non committare mai `PLAN.md` o `PROGRESS.md` nei commit applicativi automatici.
- **Gate globale obbligatorio dopo ogni task**:
  `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
- Non marcare `[x]` alcun task finché tutti i test unitari + integrazione sono 100% verdi con 0 warning.

## Protocollo di Coordinamento `PLAN.md` ↔ Git Commit (Crash-Safe)

1. **Invariante**: un task `Tn` è completato quando è `[x]` in `PLAN.md` **e** le sue modifiche sorgente sono committate sulla branch `flow/<slug>` (escludendo `PLAN.md` e `PROGRESS.md`).
2. **Pre-Step Recovery (inizio di ogni step)**:
   - Se `git status --porcelain` è sporco mentre `next_task` è ancora `- [ ]` (run interrotto a metà step): `flow` **non** fa commit parziali, stampa un avviso di ripresa (`Recovered dirty working tree for pending task Tn`) e lascia le modifiche su disco come contesto di ripresa.
   - Se il working tree è sporco ma `PLAN.md` ha già spuntato l'ultimo task completato `Tk` senza commit corrispondente in `git log -n 5 --oneline` (`feat(flow): Tk`): `flow` esegue il commit di riconciliazione per `Tk` prima di iniziare `Tk+1`.
3. **Post-Step Commit (fine di ogni step)**:
   - **Solo** se `after < before` (task `Tn` effettivamente completato e verificato): esegue `git add -A` escludendo `PLAN.md` e `PROGRESS.md`, e se ci sono file in stage crea il commit `feat(flow): <Tn> — <titolo>`.
   - Se `after >= before` (stallo/errore): **nessun commit**; `git log` contiene solo step verificati.

## Micro-Tasks (1 Task = 1 Atomic Commit)

- [x] **T1**: Config lean, `agy` runner/profile, `step_thinking` e `CompleteConfig`/`GitConfig` — in `src/config/mod.rs` impostare `CatoConfig::default().enabled = false`, `MemoryConfig::default().sapiens_url = ""`, aggiungere `ProfileConfig.step_thinking` (default `"minimal"`), estendere `GitConfig` (`auto_branch: bool`, `branch_prefix: String`, `auto_commit_step: bool`, `merge_strategy: String` default `"no-ff"`), aggiungere `CompleteConfig { steps: Vec<String> }` su `ProjectConfig` (default `["verify", "commit", "merge", "push", "deploy", "health"]`), aggiungere profilo built-in `"agy"` in `Config::default()`, aggiungere `GenericCliAdapter::agy()` in `src/runners/cli.rs` e `"agy"` in `src/engine/router.rs`. | Files: `src/config/mod.rs`, `src/runners/cli.rs`, `src/engine/router.rs`, `tests/config_test.rs`, `tests/router_test.rs` | Verify: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
- [x] **T2**: Modulo Git workflow & crash-safe step commits — creare `src/integrations/git.rs` (esportato in `src/integrations/mod.rs`) con: `is_git_repo`, `current_branch`, `ensure_workflow_branch(repo_dir, goal, base_branch, prefix)` (crea `flow/<slug>-<YYYYMMDD>` solo se su base branch, idempotente se già su branch `flow/*`), `has_dirty_code_changes` (ignora `PLAN.md`/`PROGRESS.md`), `commit_code_changes(repo_dir, message)` (esclude `PLAN.md`/`PROGRESS.md`, no-op se nulla in stage), `merge_workflow_branch(repo_dir, base_branch, prefix, strategy)` (`no-ff` | `squash` | `ff-only` + delete branch locale dopo merge riuscito). Scrivere test di integrazione in `tests/git_workflow_test.rs` su repo Git temporaneo. | Files: `src/integrations/git.rs`, `src/integrations/mod.rs`, `tests/git_workflow_test.rs` | Verify: `cargo test --test git_workflow_test && cargo clippy --all-targets -- -D warnings`
- [x] **T3**: Cablare branch, protocollo crash-safe, `step_thinking` e skip `HANDOFF` LLM in `engine` — in `src/engine/mod.rs` (e `src/main.rs`, `src/ui/tui.rs`):
  1. usare `profile.step_thinking` (`"off"` / `"minimal"` / `"low"`) invece di `"off"` hardcoded per `Step`;
  2. in `run_plan_phase`, se `git.auto_branch` e repo Git, chiamare `ensure_workflow_branch`;
  3. in `run_loop_and_handoff`, applicare il protocollo Pre-Step Recovery e Post-Step Commit (`git.auto_commit_step`);
  4. saltare il `HANDOFF` LLM quando `!stalled && remaining == 0` (stampando `=== [3/3] HANDOFF (skipped — all tasks completed) ===`);
  5. aggiornare `tests/engine_test.rs` per coprire skip handoff a `remaining == 0`, handoff su `stalled`, e auto-commit per step. | Files: `src/engine/mod.rs`, `src/main.rs`, `src/ui/tui.rs`, `tests/engine_test.rs` | Verify: `cargo test --test engine_test && cargo fmt --check && cargo clippy --all-targets -- -D warnings`
- [x] **T4**: Pipeline `complete` configurabile (`verify`, `commit`, `merge`, `push`, `deploy`, `health`) — aggiornare `execute_complete_pipeline` in `src/integrations/deploy.rs` per iterare su `project.complete.steps` (con fallback al default se vuoto), supportando ogni step (`verify`, `commit`, `merge` con `git.merge_strategy`, `push` con gate Harriet, `deploy` con gate Harriet, `health`), interrompendo immediatamente se `verify` fallisce (mai toccare `main` su verify rosso). Estendere `tests/deploy_cato_test.rs` con test per ordine configurabile, `commit` + `merge` (`no-ff` e `squash`) e blocco su `verify` fallito. | Files: `src/integrations/deploy.rs`, `tests/deploy_cato_test.rs` | Verify: `cargo test --test deploy_cato_test && cargo fmt --check && cargo clippy --all-targets -- -D warnings`
- [x] **T5**: Versione `0.3.0`, aggiornamento `README.md` / `docs/MANUAL.md` / `sunflower/.flow.toml` (esempio) — aggiornare `Cargo.toml` a `0.3.0`, documentare il profilo `agy`, il flusso Git branch+merge, `[complete].steps`, `merge_strategy` e i default lean in `README.md` e `docs/MANUAL.md`. | Files: `Cargo.toml`, `README.md`, `docs/MANUAL.md` | Verify: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
- [ ] **T6**: Installazione, deploy e aggiornamento `parmenide` — eseguire `make check && make install` su Mac, push su Gitea (`origin main` + tag `v0.3.0`), `git pull && make check && make install` su `platone`, e aggiungere `--thinking-token-budget 1024` a `~/.splash/com.splash.serve.fast.plist` su `parmenide` (senza toccare `com.splash.serve.plist`). | Files: (deploy & remote config) | Verify: `flow --version` → `0.3.0` su Mac e `platone`; `make check` 100% verde su entrambi.

## Final Acceptance Checklist

1. `cargo fmt --check` → exit 0
2. `cargo clippy --all-targets -- -D warnings` → 0 warning
3. `cargo test` → 100% verdi (inclusi `git_workflow_test`, `engine_test`, `deploy_cato_test`, `config_test`, `router_test`)
4. `flow --version` → `flow 0.3.0` su Mac e `platone`
5. `flow config show` mostra `cato.enabled = false`, `sapiens_url = ""`, profilo `agy` disponibile, `step_thinking = "minimal"`, `complete.steps` e `git.merge_strategy = "no-ff"`
6. Su `parmenide`, `~/.splash/com.splash.serve.fast.plist` include `--thinking-token-budget 1024` mentre `com.splash.serve.plist` originale resta invariato.
