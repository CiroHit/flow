# Manuale d'uso `flow` (`pi-flow` v2 — Rust Orchestrator & Daemon)

`flow` è il binario unico Rust (`CLI + Daemon`) del progetto `pi-flow`, progettato per far rendere al massimo modelli locali a contesto ridotto (es. `Qwen4-35B` su `parmenide`, LocalAI, oMLX), governando stato, budget token, skill selettive e policy di sicurezza fuori dall'LLM.

---

## 1. Installazione e aggiornamento

```bash
git clone http://platone:3000/gianluca/pi-flow.git
cd pi-flow
make install
```

Installa `~/.local/bin/flow` (verifica con `flow --help` e `flow doctor`).
Per aggiornare:

```bash
cd pi-flow && git pull && make install
```

---

## 2. Configurazione TOML (`config.toml` + `.pi-flow.toml`)

1. **Globale** (`~/.config/pi-flow/config.toml`, override opzionale via `PI_FLOW_CONFIG`):
   - `[daemon]`: `bind` (`127.0.0.1:4711`), `db_path` (`~/.local/state/pi-flow/runs.db`)
   - `[providers.<nome>]`: `base_url`, `model`, `max_prompt_tokens`, `temperature`, `top_p`, `max_tokens`, `reasoning_effort`, `timeout_sec`
   - `[profiles.<nome>]`: routing per fase (`plan_runner`, `step_runner`, `triage_runner`, `handoff_runner`, `complete_runner`), `max_skills_per_step`, `max_files_per_step`, `max_steps`
   - `[harriet]`: `enabled`, `binary`, `mode` (`enforce` | `observe`)
   - `[integrations.{picot,memory,cato}]`: URL PicoT, `ph_enabled` / `sapiens_url`, `cato.block_on_stale`
2. **Per progetto** (`<repo>/.pi-flow.toml`, creabile con `pi-flow init`):
   - `project`, `profile`, `pinned_skills`, `[verify].gate`, `[git].{remote,branch}`, `[deploy].{cmd,health_url}`

---

## 3. Architettura & Protezione Contesto

- **Runner Ibrido**:
  - `pi-dev` (`PiDevAdapter`): streaming NDJSON nativo con isolamento delle skill (`--no-skills --skill <temp-dir>`).
  - `native:<provider>` (`NativeOpenAiRunner`): client Rust OpenAI-compatible con 5 tool sicuri (`read_file`, `list_files`, `git_status`, `git_diff`, `run_cmd`) filtrati da **Harriet**.
  - `opencode`, `codex`, `lens` (`GenericCliAdapter`): adattatori pluggable configurabili nei profili.
- **Context Packer & Selective Skills**: carica solo `pinned_skills` + top-K skill pertinenti (1–3 invece di 31+) e taglia i file per rispettare `max_prompt_tokens`.
- **Guardia anti-stallo**: se uno step non riduce i `- [ ]` in `PLAN.md`, interrompe il loop, esegue `HANDOFF` ed esce con codice `1`.
- **Integrazioni**:
  - **Harriet**: `harriet eval` su comandi `run_cmd`, `git push` e `deploy.cmd` + `harriet doctor`.
  - **PicoT**: pubblicazione HTML5 self-contained con verifica SHA-256 (`--picot` / `pi-flow picot`).
  - **ph / Sapiens**: recupero contesto storico pre-`PLAN` e salvataggio riepilogo post-`COMPLETE`.
  - **Cato**: verifica freschezza documentazione pre-`COMPLETE`.

---

## 4. Riferimento Comandi

| Comando | Effetto |
|---|---|
| `flow setup [--force]` | Crea la configurazione globale di default (`~/.config/pi-flow/config.toml`) |
| `flow init [--force]` | Crea `.pi-flow.toml` nella root del repository |
| `flow config show` | Stampa la configurazione risolta (global + project) |
| `flow doctor` | Verifica `pi`, `harriet`, provider LLM e PicoT |
| `flow "<obiettivo>"` | Ciclo `PLAN → STEP LOOP → HANDOFF` |
| `flow "<obiettivo>" --plan-only [--picot]` | Genera solo `PLAN.md` (e opzionalmente pubblica su PicoT) |
| `flow loop [N]` / `LOOP` / `resume` / `--resume` | Riprende `PLAN.md` esistente + `HANDOFF` |
| `flow picot` | Pubblica su PicoT il `PLAN.md` corrente |
| `flow complete` | Verifica/commit, `git push`, deploy e health check |
| `flow daemon start \| status` | Avvia/controlla `pi-flowd` (HTTP+SSE + Web UI su `/`) |
| `flow status [run-id]` | Elenca i run in SQLite o mostra il dettaglio |
| `flow attach <run-id>` | Stream live eventi SSE di un run del daemon |
| `flow approve <run-id>` / `cancel <run-id>` | Approva un piano in attesa o cancella un run |

Opzioni trasversali: `--yes` (`-y`), `--plan-only`, `--picot`, `--complete`, `--max-steps <N>`, `--dry-run`, `--local`.

---

## 5. Daemon & Web UI

Avvia il daemon in background (service files disponibili in `deploy/pi-flowd.service` per `systemd --user` su `platone` e `deploy/com.gi4nks.pi-flowd.plist` per `launchd` su Mac):

```bash
flow daemon start
```

Apri `http://127.0.0.1:4711/` nel browser per la dashboard live (lista run, log SSE in tempo reale, bottoni **Approve** e **Cancel**, link agli artifact PicoT).

---

## 6. Semantic Versioning & Release

`pi-flow` adotta **Semantic Versioning** (`Cargo.toml` + `CHANGELOG.md` + tag Git `vX.Y.Z`):

```bash
flow --version          # Versione del binario installato
make version            # Versione corrente in Cargo.toml
make release-dry-run    # Anteprima del prossimo bump da Conventional Commits
make release-patch      # Check + bump patch + commit + tag vX.Y.Z
make release-minor      # Check + bump minor + commit + tag vX.Y.Z
make release-auto       # Check + bump automatico da Conventional Commits + tag
make package            # Crea dist/flow-vX.Y.Z-<os>-<arch>.tar.gz + .sha256
```
