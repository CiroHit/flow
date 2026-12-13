# PLAN.md — `pi-flow` v2 (Rust Orchestrator & Daemon per Modelli Locali)

## Goal
Evolvere `pi-flow` (`http://platone:3000/gianluca/pi-flow.git`) da script Bash a **binario unico Rust** (`CLI + Daemon`) progettato per modelli locali a contesto ridotto (`Qwen4-35B` su `parmenide`, LocalAI, oMLX), con:
- **Harriet** come policy & guardrail engine deterministico (`harriet eval`, `harriet on`, `harriet doctor`)
- **Runner ibrido con routing per fase**: `pi-dev` su `plan`/`step`, runner nativo Rust OpenAI-compatible verso `parmenide` su `triage`/`handoff`/`complete`, più adapter pluggable per `opencode`/`codex`/`lens`
- **Context Packer & Selective Skills**: caricamento di sole 1–3 skill pertinenti e budget token rigoroso per prevenire context-rot
- **Daemon resiliente (`axum` + SQLite + SSE)** con modalità `--local`, pronto per Web UI leggera in Fase 5
- **Integrazioni ecosistema**: Skills (`~/.agents/skills`), PicoT (HTML + SHA-256), `ph`/Sapiens, `cato`, Git & Deploy (`deploy-fast.sh` + health check)

---

## Non-Negotiable Constraints & Global Verification Contract

1. **Toolchain**: Rust stable (`rustc 1.99.0` / `cargo 1.99.0` verificati su Mac; su `platone` predisporre build via `rustup` o artifact release).
2. **Quality Gate obbligatorio al termine di OGNI task**:
   ```bash
   cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
   ```
   Nessun task può essere marcato `[x]` se anche uno solo di questi 3 comandi fallisce o produce warning.
3. **Sicurezza & Error Handling**:
   - Vietato `.unwrap()` / `.expect()` in codice di produzione (`src/**`) su I/O, rete, JSON/TOML parsing o input utente (consentiti solo in `#[cfg(test)]` / `tests/`).
   - Usare `thiserror` / `anyhow` con errori strutturati e codici di uscita CLI coerenti (`0` OK, `1` runtime/stall/policy deny, `2` uso/config invalida).
   - Validazione TOML rigorosa con `#[serde(deny_unknown_fields)]`.
4. **Retrocompatibilità CLI al 100%**:
   Tutti i comandi v1 devono continuare a funzionare identici:
   `pi-flow "<goal>"`, `pi-flow loop [N]`, `pi-flow LOOP`, `pi-flow resume`, `pi-flow --resume`, `pi-flow complete`, `pi-flow picot`, `--yes`/`-y`, `--plan-only`, `--picot`, `--complete`, `--max-steps <N>`, `--dry-run`, `-h`/`--help`.
5. **Isolamento dei test**:
   - I test automatici non devono mai toccare `~/.config`, `~/.pi`, `http://platone:3030`, `parmenide` o repo reali.
   - Usare `tempfile::tempdir()`, server HTTP mock locali (es. `axum` su porta effimera `127.0.0.1:0` o `wiremock`) e script eseguibili mock per `pi`, `harriet`, `ph`, `cato`.
6. **Fallback v1**: spostare gli script Bash/Node v1 in `legacy/` all'inizio di Fase 1 senza cancellarli fino al superamento del gate di Fase 1.

---

## Fase 1 — Fondazione Rust & Parità Funzionale (MVP)

- [x] **T1.1 — Archiviazione v1 & Scaffold Cargo**
  - **Scope**: spostare `bin/` e `install.sh` in `legacy/`; creare `Cargo.toml` (`clap`, `tokio`, `serde`, `serde_json`, `toml`, `reqwest`, `rusqlite`, `sha2`, `thiserror`, `anyhow`, `chrono`, `uuid`, `tracing`, `tracing-subscriber`), `Makefile` (`check`, `test`, `build`, `install`, `package`), `src/main.rs`, `src/error.rs`, `src/prompts.rs` (embedding dei 4 file `prompts/*.md` con `include_str!` + override opzionale da `~/.config/pi-flow/prompts/`).
  - **Files**: `Cargo.toml`, `Makefile`, `src/main.rs`, `src/error.rs`, `src/prompts.rs`, `legacy/*`
  - **Acceptance**: `pi-flow --help` mostra tutti i subcomandi e flag retrocompatibili; `prompts::load_prompt("plan")` carica il template embedded o l'override.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo run -- --help`

- [x] **T1.2 — Configurazione Gerarchica TOML (`config.toml` + `.pi-flow.toml`)**
  - **Scope**: implementare `src/config/mod.rs` con struct tipizzate (`Config`, `DaemonConfig`, `ProviderConfig`, `ProfileConfig`, `HarrietConfig`, `IntegrationsConfig`, `ProjectConfig`) con `#[serde(deny_unknown_fields)]`, merge `global -> project -> env/CLI`, espansione `~`, default sensati per `parmenide` (`192.168.1.106:8002/v1`) e profilo `local-fast`. Aggiungere `pi-flow init` (genera `.pi-flow.toml` nel repo senza sovrascrivere se esiste, salvo `--force`) e `pi-flow config show`.
  - **Files**: `src/config/mod.rs`, `src/main.rs`, `tests/config_test.rs`
  - **Acceptance**: test unitari verificano: (a) chiave sconosciuta rifiutata con errore chiaro, (b) override di `.pi-flow.toml` prevale su `config.toml`, (c) `pi-flow init` idempotente.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test config_test`

- [x] **T1.3 — Parser `PLAN.md` & `PiDevAdapter` (Streaming NDJSON nativo)**
  - **Scope**:
    - `src/engine/plan.rs`: parsing di `PLAN.md` (`count_remaining()`, `next_task()`, `list_tasks()` con stato `done/todo`, id, files, verify).
    - `src/runners/mod.rs`: trait `PhaseRunner` (`async fn run(&self, req: PhaseRequest, events: mpsc::Sender<RunEvent>) -> Result<PhaseResult>`) e enum `RunEvent` (`Thinking`, `ToolStart`, `ToolEnd`, `TextDelta`, `Error`, `Info`).
    - `src/runners/pidev.rs`: esegue `pi -p <prompt> --mode json` con `Stdio::null()` su stdin, legge stdout riga per riga in streaming, emette `RunEvent`, gestisce linee non-JSON senza crash, propaga l'exit code reale di `pi`.
  - **Files**: `src/engine/plan.rs`, `src/runners/mod.rs`, `src/runners/pidev.rs`, `tests/pidev_adapter_test.rs`
  - **Acceptance**: test con eseguibile shell mock che emette eventi NDJSON (`thinking_delta`, `tool_execution_start`, `text_delta`, `error`, non-JSON, exit code 0 e 1) verifica parsing, streaming e propagazione exit code.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test pidev_adapter_test`

- [ ] **T1.4 — Workflow State Machine & Stall Guard**
  - **Scope**: implementare `src/engine/mod.rs` con il ciclo `PLAN -> STEP LOOP -> HANDOFF -> COMPLETE`:
    - Rispetta `--dry-run`, `--plan-only`, `--yes/-y`, `--max-steps`, `--complete`, `loop [N]`/`LOOP`/`resume`/`--resume`, `complete`.
    - **Guardia anti-stallo**: prima e dopo ogni `STEP` conta i `- [ ]`; se `after >= before`, interrompe il loop, esegue comunque `HANDOFF` e ritorna errore `Stalled` (exit code `1`).
    - Stampa live su terminale formattata da `RunEvent` (`[thinking...`, `> [tool]`, testo).
  - **Files**: `src/engine/mod.rs`, `src/ui/console.rs`, `tests/engine_test.rs`
  - **Acceptance**: test con `MockRunner` coprono: (a) ciclo completo 3 step → 0 residui + handoff, (b) stall guard al passo 2 → handoff + exit 1, (c) `--max-steps 2` su 4 task → pausa pulita + handoff, (d) `--plan-only` e `--dry-run` non invocano `STEP`.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test engine_test`

- [ ] **T1.5 — PicoT Publisher Nativo Rust & `pi-flow doctor`**
  - **Scope**:
    - `src/integrations/picot.rs`: genera HTML5 self-contained PicoT-safe (zero `<script>`, CSS inline, `<title>`, `<meta name="description">`) da `PLAN.md` + `PROGRESS.md` + git branch/project; carica via multipart `POST /api/import` con tag `<project>, da leggere, plan`; scarica `/api/version/<versionId>` e verifica **SHA-256 byte-per-byte** (fail esplicito in caso di mismatch).
    - Collegare `--picot` (dopo `/plan`, prima di `--plan-only` e pausa Invio) e `pi-flow picot` standalone.
    - `src/doctor.rs`: `pi-flow doctor` verifica config valida, `pi` nel PATH, `harriet` nel PATH, raggiungibilità HTTP provider LLM e PicoT (output tabellare chiaro con exit 0 se core OK).
  - **Files**: `src/integrations/picot.rs`, `src/doctor.rs`, `tests/picot_test.rs`
  - **Acceptance**: test con server HTTP mock locale verifica upload multipart, tag, SHA-256 match OK e fallimento esplicito su SHA-256 mismatch.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test picot_test`

- [ ] **T1.6 — Gate di Accettazione Fase 1 (Parità v1)**
  - **Scope**: test di integrazione CLI completo (`tests/cli_e2e_test.rs`) che esegue il binario compilato `pi-flow` su un repo temp con mock `pi` e mock PicoT verificando tutte le varianti CLI v1.
  - **Files**: `tests/cli_e2e_test.rs`
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo build --release`

---

## Fase 2 — Context Engine, Selective Skills & Runner Nativo

- [ ] **T2.1 — Selective Skill Selector (`src/context/skills.rs`)**
  - **Scope**: scansiona `~/.agents/skills/*/SKILL.md` leggendo solo il frontmatter YAML (`name`, `description`), calcola rilevanza rispetto a `goal`/task + `pinned_skills` da `.pi-flow.toml`, seleziona al massimo `max_skills_per_step` (default 3) e prepara una `TempDir` contenente solo i symlink delle skill scelte. Integra il passaggio della skill-dir isolata in `PiDevAdapter` (via `--skills-dir` o env/flags supportati da `pi`, verificati contro `pi --help`).
  - **Files**: `src/context/skills.rs`, `src/runners/pidev.rs`, `tests/skills_test.rs`
  - **Acceptance**: su una directory mock con 30 skill, il selector seleziona esattamente `pinned_skills` + top-K pertinenti (<= 3) e la `TempDir` contiene solo quei symlink.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test skills_test`

- [ ] **T2.2 — Context Packer & Token Budget (`src/context/packer.rs`)**
  - **Scope**: stima deterministica dei token (`chars / 3.5` conservativa), estrazione file citati nel task corrente (`Files: ...`), troncamento controllato per singolo file con header/footer line-range se il bundle supera `max_prompt_tokens`, blocco/warning esplicito se il task viola `max_files_per_step`.
  - **Files**: `src/context/packer.rs`, `src/context/mod.rs`, `tests/packer_test.rs`
  - **Acceptance**: test con file grandi verifica che il prompt assemblato non superi mai `max_prompt_tokens` e preservi sempre `PLAN.md` task corrente + `PROGRESS.md` tail.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test packer_test`

- [ ] **T2.3 — Native OpenAI-Compatible Runner (`src/runners/native.rs`)**
  - **Scope**: client Rust verso endpoint OpenAI-compatible (`POST /chat/completions`) con supporto `temperature`, `top_p`, `max_tokens`, `reasoning_effort`, timeout configurabile e retry con backoff su 429/5xx. Tool loop deterministico con massimo `max_tool_turns` e 5 tool sicuri controllati: `read_file`, `list_files`, `git_status`, `git_diff`, `run_cmd` (con path traversal check: mai fuori repo root).
  - **Files**: `src/runners/native.rs`, `src/runners/tools.rs`, `tests/native_runner_test.rs`
  - **Acceptance**: test con mock OpenAI server verifica: (a) risposta diretta, (b) tool call `git_status` -> seconda turn -> risposta finale, (c) blocco path traversal (`../../etc/passwd`), (d) limite `max_tool_turns` anti-loop infinito.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test native_runner_test`

- [ ] **T2.4 — Phase Routing & Gate Fase 2**
  - **Scope**: `src/engine/router.rs` risolve il runner per fase dal profilo attivo (`plan_runner = "pi-dev"`, `step_runner = "pi-dev"`, `triage_runner = "native:parmenide"`, `handoff_runner = "native:parmenide"`, `complete_runner = "native:parmenide"`). Aggiornare `engine/mod.rs` per usare `PhaseRouter` e `ContextPacker`.
  - **Files**: `src/engine/router.rs`, `src/engine/mod.rs`, `tests/router_test.rs`
  - **Acceptance**: test verifica che `PLAN`/`STEP` vadano su `PiDevAdapter` e `HANDOFF`/`COMPLETE` su `NativeOpenAiRunner`, con fallback configurabile.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`

---

## Fase 3 — Harriet Control Plane & Integrazioni Ecosistema

- [ ] **T3.1 — Harriet Policy Gate (`src/policy/harriet.rs`)**
  - **Scope**: wrapper deterministico che invoca `harriet eval --tool <t> --args <a> --event <e>` e parsa il JSON canonico (`decision`, `band`, `actions`, `updatedInput`). Supporta `mode = "enforce"` (blocca su `deny`, applica `updatedInput` su `rewrite`) e `mode = "observe"` (logga soltanto). Integrato in `NativeOpenAiRunner` (`run_cmd`, file write), in `DeployIntegration` (`git push`, `deploy.cmd`) e in `pi-flow doctor` (esegue `harriet doctor`).
  - **Files**: `src/policy/mod.rs`, `src/policy/harriet.rs`, `src/runners/tools.rs`, `src/doctor.rs`, `tests/harriet_policy_test.rs`
  - **Acceptance**: test con script mock `harriet` coprono `allow`, `deny` (blocco + exit non-zero), `rewrite` (comando riscritto eseguito), `observe` (non blocca), e binary mancante (fail-closed se `enabled=true` & `enforce`).
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test harriet_policy_test`

- [ ] **T3.2 — Integrazione Memoria `ph` / Sapiens (`src/integrations/memory.rs`)**
  - **Scope**: pre-`PLAN` interroga `ph` CLI (se disponibile) e/o Sapiens REST (`sapiens_url`) per recuperare al massimo 5 snippet rilevanti al `project` + `goal` (con budget caratteri stretto, es. 2000 char, e timeout breve 3s best-effort: se offline, warning non bloccante). Post-`COMPLETE` salva un riepilogo compatto del ciclo (commit, file toccati, esito).
  - **Files**: `src/integrations/memory.rs`, `src/engine/mod.rs`, `tests/memory_test.rs`
  - **Acceptance**: test con mock HTTP Sapiens + mock `ph` CLI verificano recupero troncato al budget e degradazione elegante su timeout/offline.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test memory_test`

- [ ] **T3.3 — Integrazione Cato & Git/Deploy Provider (`src/integrations/cato.rs`, `src/integrations/deploy.rs`)**
  - **Scope**:
    - `cato.rs`: invoca `cato` check pre-`COMPLETE`; se docs obsolete, emette warning oppure blocca se `block_on_stale = true`.
    - `deploy.rs`: esegue in modo deterministico: (1) se dirty tree, lancia `verify.gate` (se rosso, abort) e committa via runner/template Conventional Commit; (2) `git push` passato da `HarrietPolicyGate`; (3) se `deploy.cmd` configurato, lo esegue passato da `HarrietPolicyGate`; (4) se `deploy.health_url` configurato, fa polling HTTP `200 OK` (con retry/timeout).
  - **Files**: `src/integrations/cato.rs`, `src/integrations/deploy.rs`, `tests/deploy_cato_test.rs`
  - **Acceptance**: test verifica: (a) `verify.gate` fallito blocca push/deploy, (b) `cato` stale con `block_on_stale=true` blocca, (c) health check 500 → errore, 200 → successo.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test deploy_cato_test`

---

## Fase 4 — Daemon Resiliente (`pi-flowd`) & Multi-Agent

- [ ] **T4.1 — Persistenza SQLite (`src/store/mod.rs`)**
  - **Scope**: schema versionato con `rusqlite` (WAL mode) per tabelle `runs` (`id`, `project`, `repo_path`, `goal`, `mode`, `status`, `created_at`, `updated_at`), `phases` (`id`, `run_id`, `name`, `runner`, `status`, `started_at`, `finished_at`, `exit_code`), `events` (`id`, `run_id`, `seq`, `kind`, `payload_json`, `ts`), `artifacts` (`id`, `run_id`, `kind`, `url_or_path`, `sha256`).
  - **Files**: `src/store/mod.rs`, `src/store/schema.sql`, `tests/store_test.rs`
  - **Acceptance**: test verifica migrazioni idempotenti, inserimento/lettura run + paginazione eventi `seq > last_seq`, recovery run `running` marcati `interrupted` al riavvio del daemon.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test store_test`

- [ ] **T4.2 — Daemon HTTP/SSE & Client CLI (`src/daemon/mod.rs`)**
  - **Scope**:
    - Server `axum` su loopback HTTP (`127.0.0.1:4711`) + Unix socket (`daemon.sock`): `GET /health`, `POST /runs`, `GET /runs`, `GET /runs/:id`, `GET /runs/:id/events` (SSE con replay da `Last-Event-ID`), `POST /runs/:id/approve`, `POST /runs/:id/cancel`.
    - Subcomandi CLI: `pi-flow daemon start|stop|status`, `pi-flow status [run-id]`, `pi-flow attach <run-id>`, `pi-flow approve <run-id>`, `pi-flow cancel <run-id>`, flag `--local` per bypassare il daemon.
  - **Files**: `src/daemon/mod.rs`, `src/daemon/client.rs`, `src/main.rs`, `tests/daemon_test.rs`
  - **Acceptance**: test avvia il daemon su porta effimera, lancia un run con pausa post-`PLAN`, verifica stato `waiting_approval`, chiama `POST /runs/:id/approve`, riceve eventi SSE fino a `completed`.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test daemon_test`

- [ ] **T4.3 — Adapter Multi-Agente & Service Files (`systemd` / `launchd`)**
  - **Scope**:
    - `src/runners/cli.rs`: `GenericCliAdapter` configurabile con preset per `opencode`, `codex`, `lens` (usabili in `[profiles.*]`, es. `plan_runner = "codex"`, `step_runner = "pi-dev"`).
    - `deploy/pi-flowd.service` (`systemd --user` per `platone`) e `deploy/com.gi4nks.pi-flowd.plist` (`launchd` per Mac).
  - **Files**: `src/runners/cli.rs`, `deploy/pi-flowd.service`, `deploy/com.gi4nks.pi-flowd.plist`, `tests/cli_adapter_test.rs`
  - **Acceptance**: test con mock CLI verifica invocazione, timeout, cattura stdout/stderr e mapping eventi per `opencode`/`codex`.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test cli_adapter_test`

---

## Fase 5 — Web UI Opzionale & Release

- [ ] **T5.1 — Dashboard Leggera Web UI (`src/daemon/ui.rs`)**
  - **Scope**: singola pagina HTML/CSS/JS minima embedded nel binario, servita su `GET /` dal daemon `axum`: lista run con stato/progetto, pannello log live collegato a `EventSource('/runs/:id/events')`, bottoni **Approve** e **Cancel**, link diretti agli artifact PicoT. Nessun bundler Node richiesto.
  - **Files**: `src/daemon/ui.rs`, `src/daemon/mod.rs`, `tests/ui_route_test.rs`
  - **Acceptance**: `GET /` risponde `200 OK` `text/html`, contiene i controlli di approvazione/cancellazione e si connette agli endpoint API testati in T4.2.
  - **Verify**: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --test ui_route_test`

- [ ] **T5.2 — Documentazione Finale, Packaging & Smoke Test Reale**
  - **Scope**: aggiornare `README.md` e `docs/manual.md` con la nuova architettura Rust, configurazione TOML, `pi-flowd`, `harriet`, `skills`, `picot`, `ph`/`cato`; aggiornare `Makefile` (`install` -> `~/.local/bin/pi-flow`, `package` -> tarball + `.sha256`). Eseguire smoke test finale su Mac (e build/install su `platone` se toolchain Rust installata).
  - **Files**: `README.md`, `docs/manual.md`, `Makefile`
  - **Verify**: `make check && make install && pi-flow --help && pi-flow doctor`

---

## Final Acceptance Checklist (Definition of Done per Hydrogen)

Prima di dichiarare completato il progetto, Hydrogen **DEVE** eseguire e riportare l'esito reale di tutti questi controlli:

1. **Qualità statica e test (0 errori, 0 warning)**:
   - `cargo fmt --check` → exit `0`
   - `cargo clippy --all-targets -- -D warnings` → exit `0`
   - `cargo test` → 100% test verdi (unit + integration + mock HTTP/CLI + daemon SSE)
2. **Audit sicurezza & igiene**:
   - Nessun `.unwrap()`/`.expect()` in `src/` fuori dai moduli `#[cfg(test)]` (verificabile con `rg '\.(unwrap|expect)\(' src/`).
   - Nessun segreto/API key hardcodato; validazione strict TOML (`deny_unknown_fields`) testata.
3. **Retrocompatibilità v1 verificata**:
   - `pi-flow --help`, `pi-flow loop --dry-run`, `pi-flow picot` funzionano con gli stessi flag/alias della v1.
4. **Control plane & Context Diet verificati**:
   - Test automatizzato dimostra che `HarrietPolicyGate` blocca comandi `deny` e riscrive comandi `rewrite`.
   - Test automatizzato dimostra che `SkillSelector` isola 1–3 skill da una directory con 30+ skill e `ContextPacker` rispetta `max_prompt_tokens`.
5. **Daemon resiliente verificato**:
   - Test automatizzato dimostra avvio run → pausa `waiting_approval` → `approve` via HTTP → streaming SSE → persistenza SQLite `completed`.
6. **Build release**:
   - `cargo build --release` → binario unico compilato senza warning.
