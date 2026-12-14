# Manuale d'uso `flow` v0.3.0 (Lean Async Local-AI Orchestrator)

`flow` è il **binario unico Rust** (`CLI + TUI`) pensato per usare modelli locali (es. `Qwen4-35B-A3B` su `parmenide`) o agenti esterni (`pi`, `agy`, `codex`, `opencode`) come operai asincroni su branch Git isolate, con verifica deterministica e deploy automatico.

---

## 1. Installazione e aggiornamento

```bash
git clone http://platone:3000/gianluca/pi-flow.git
cd pi-flow
make install
```

Installa `~/.local/bin/flow` (verifica con `flow --version` e `flow doctor`).

---

## 2. Profili e Runner Agnostici (`pi` opzionale, preset `agy`)

In `~/.config/flow/config.toml` (o `.flow.toml` per progetto via `profile = "..."`):
- **`local-fast` (default)**: usa `pi-dev` per `plan` e `step` con `step_thinking = "minimal"`.
- **`agy`**: usa `agy -p "{prompt}" --mode accept-edits` per `plan`, `step`, `triage` e `handoff`.
- **Altri runner supportati**: `opencode`, `codex`, `lens`, `native:<provider>`.

---

## 3. Flusso Git Isolato & Protocollo Crash-Safe

1. **`PLAN`**: con `git.auto_branch = true` (default) crea e attiva la branch `flow/<slug>-<YYYYMMDD>` a partire da `git.branch` (`main`), così `main` non viene mai toccato durante lo sviluppo.
2. **`STEP LOOP`**:
   - **Pre-Step Recovery**: se un run precedente è stato interrotto a metà step, mantiene i file sporchi come ripresa senza fare commit parziali; se invece `PLAN.md` aveva già spuntato `[x]` l'ultimo task senza commit, lo riconcilia prima di passare al successivo.
   - **Post-Step Commit**: dopo ogni task verificato (`after < before`), committa le sole modifiche al codice (`feat(flow): <Tn> — <titolo>`) escludendo `PLAN.md` e `PROGRESS.md`.
   - **Skip `HANDOFF` LLM**: quando tutti i task sono `[x]`, `flow` salta il handoff LLM.

---

## 4. Pipeline `complete` Configurabile & Merge

In `<repo>/.flow.toml`:

```toml
[git]
remote = "gitea"
branch = "main"
auto_branch = true
branch_prefix = "flow/"
auto_commit_step = true
merge_strategy = "no-ff"   # "no-ff" | "squash" | "ff-only"

[complete]
steps = ["verify", "commit", "merge", "push", "deploy", "health"]
```

- Se `verify` fallisce, `flow complete` si ferma subito **prima** di toccare `main`.
- `merge` fa checkout su `git.branch`, unisce la branch `flow/*` secondo `merge_strategy` e cancella la branch locale di lavoro.

---

## 5. Default Lean (`cato` e `sapiens` opt-in)

- **`harriet`**: attivo di default (`enforce`).
- **`picot`**: on-demand con `--picot` o `flow picot`.
- **`cato`**: spento di default (`integrations.cato.enabled = false`).
- **`sapiens`**: spento di default (`integrations.memory.sapiens_url = ""`).

---

## 6. Riferimento Comandi

| Comando | Effetto |
|---|---|
| `flow setup [--force]` | Crea `~/.config/flow/config.toml` con i default v0.3.0 |
| `flow init [--force]` | Crea `.flow.toml` nella root del repository |
| `flow config show` | Stampa la configurazione risolta (global + project) |
| `flow doctor` | Verifica `pi`, `harriet`, provider LLM e PicoT |
| `flow "<obiettivo>" [--profile agy]` | Branch `flow/*` → `PLAN` → `STEP LOOP` (auto-commit) |
| `flow loop [N]` / `--resume` | Riprende `PLAN.md` esistente con recovery crash-safe |
| `flow complete` | Esegue `[complete].steps` (`verify`, `commit`, `merge`, `push`, `deploy`, `health`) |
| `flow analyze "<query>" [--picot] [--out file.md] [--profile nome]` | Analisi read-only (`read,grep,find,ls`, nessun branch/PLAN) + comandi `flow` pronti |
| `flow craft "<idea>" [--profile nome]` | Chiarificatore interattivo 1-shot (domande sul codice reale → sintesi obiettivo → lancio opzionale) |
| `flow history` | Mostra gli ultimi run salvati in SQLite (`~/.local/state/flow/runs.db`) |
