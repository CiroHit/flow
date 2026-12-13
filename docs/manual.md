# Manuale d'uso `flow` (Rust Orchestrator & TUI)

`flow` è il **binario unico Rust** (`CLI + TUI`) progettato per far rendere al massimo modelli locali a contesto ridotto (es. `Qwen4-35B` su `parmenide`, LocalAI, oMLX), governando stato, budget token, skill selettive e policy di sicurezza fuori dall'LLM.

---

## 1. Installazione e aggiornamento

```bash
git clone http://platone:3000/gianluca/pi-flow.git
cd pi-flow
make install
```

Installa `~/.local/bin/flow` (verifica con `flow --help` e `flow doctor`).

---

## 2. Configurazione TOML (`config.toml` + `.flow.toml`)

1. **Globale** (`~/.config/flow/config.toml`, creabile con `flow setup`, override via `FLOW_CONFIG`):
   - `[state]`: `db_path` (`~/.local/state/flow/runs.db`)
   - `[providers.<nome>]`: `base_url`, `model`, `max_prompt_tokens`, `temperature`, `top_p`, `max_tokens`, `reasoning_effort`, `timeout_sec`
   - `[profiles.<nome>]`: routing per fase (`plan_runner`, `step_runner`, `triage_runner`, `handoff_runner`, `complete_runner`), `max_skills_per_step`, `max_files_per_step`, `max_steps`
   - `[harriet]`: `enabled`, `binary`, `mode` (`enforce` | `observe`)
   - `[integrations.{picot,memory,cato}]`: URL PicoT, `ph_enabled` / `sapiens_url`, `cato.block_on_stale`
2. **Per progetto** (`<repo>/.flow.toml`, creabile con `flow init`, con fallback in lettura a `.pi-flow.toml`):
   - `project`, `profile`, `pinned_skills`, `[verify].gate`, `[git].{remote,branch}`, `[deploy].{cmd,health_url}`

---

## 3. TUI Interattiva (`flow tui`)

Lancia `flow tui` nella root di qualsiasi progetto per lavorare da terminale/SSH con vista divisa:
- **Sinistra (`PLAN.md`)**: lista navigabile (`↑`/`↓` o `j`/`k`) dei micro-task con `Files:` e `Verify:`, oppure storico run (`r`).
- **Destra (`Live Output`)**: stream live di thinking, tool call e testo, scrollabile (`PgUp`/`PgDn`).
- **Tasti rapidi**: `p` Nuovo Plan · `l` Avvia Loop · `s` Singolo Step · `c` Complete/Deploy · `o` Pubblica PicoT · `r` Storico SQLite · `q` Esci.

---

## 4. Riferimento Comandi

| Comando | Effetto |
|---|---|
| `flow setup [--force]` | Crea `~/.config/flow/config.toml` e le directory di default |
| `flow init [--force]` | Crea `.flow.toml` nella root del repository |
| `flow config show` | Stampa la configurazione risolta (global + project) |
| `flow doctor` | Verifica `pi`, `harriet`, provider LLM e PicoT |
| `flow tui` | Avvia la TUI interattiva `ratatui` |
| `flow "<obiettivo>"` | Ciclo `PLAN → STEP LOOP → HANDOFF` |
| `flow "<obiettivo>" --plan-only [--picot]` | Genera solo `PLAN.md` (e opzionalmente pubblica su PicoT) |
| `flow loop [N]` / `LOOP` / `resume` / `--resume` | Riprende `PLAN.md` esistente + `HANDOFF` |
| `flow picot` | Pubblica su PicoT il `PLAN.md` corrente (SHA-256) |
| `flow complete` | Gate verifica, Cato, `git push`, deploy e health check |
| `flow history` | Mostra gli ultimi run salvati in SQLite |

Opzioni trasversali: `--yes` (`-y`), `--plan-only`, `--picot`, `--complete`, `--max-steps <N>`, `--dry-run`.

---

## 5. Semantic Versioning & Release

```bash
flow --version          # Versione del binario installato
make version            # Versione corrente in Cargo.toml
make release-dry-run    # Anteprima del prossimo bump da Conventional Commits
make release-patch      # Check + bump patch + commit + tag vX.Y.Z
make release-minor      # Check + bump minor + commit + tag vX.Y.Z
make release-auto       # Check + bump automatico da Conventional Commits + tag
make package            # Crea dist/flow-vX.Y.Z-<os>-<arch>.tar.gz + .sha256
```
