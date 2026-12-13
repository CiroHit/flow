# Manuale d'uso `pi-flow`

`pi-flow` è il runner standard per eseguire il workflow **anti-context-rot** con `pi-coding-agent` (`PLAN → STEP LOOP → HANDOFF → COMPLETE`), eseguendo ogni step in una sessione fresca `pi -p` con streaming live in tempo reale e protezione anti-stallo.

---

## 1. Installazione e aggiornamento

```bash
git clone http://platone:3000/gianluca/pi-flow.git
cd pi-flow
./install.sh
```

Lo script `install.sh` crea i symlink in:
- `~/.pi/agent/bin/pi-flow` e `~/.pi/agent/bin/pi-loop`
- `~/.local/bin/pi-flow` e `~/.local/bin/pi-loop` (assicurati che `~/.local/bin` sia nel `PATH`)
- `~/.pi/agent/prompts/{plan,step,handoff,complete}.md`

Per aggiornare su una macchina già configurata:

```bash
cd pi-flow && git pull && ./install.sh
```

---

## 2. Architettura del workflow

`pi-flow` orchestra fino a 4 fasi in sequenza:

1. **`[1/3] PLAN`** (`prompts/plan.md`)
   - Analizza il repository in **sola lettura** (nessuna modifica al codice).
   - Genera `PLAN.md` (obiettivo, vincoli, micro-task `- [ ] T1..Tn` da 1–3 file con comando `Verify` reale) e `PROGRESS.md` (`Next task: T1`).
   - Con **`--picot`** (opzionale), converte immediatamente `PLAN.md` + `PROGRESS.md` in HTML5 self-contained e lo carica su PicoT (`http://platone:3030`) con tag `<progetto>, da leggere, plan`.
   - Di default si ferma su `Press Enter to start step loop (or Ctrl+C to abort)...` per consentire la revisione del piano (saltabile con `--yes`).
2. **`[2/3] STEP LOOP`** (`prompts/step.md`)
   - Esegue una sessione fresca `pi -p` per ciascun task `- [ ]` in `PLAN.md` fino al completamento o al raggiungimento di `--max-steps` (default `10`).
   - **Guardia anti-stallo**: se uno step termina senza ridurre il numero di `- [ ]` in `PLAN.md`, il loop si interrompe subito, esegue `HANDOFF` ed esce con codice `1`.
3. **`[3/3] HANDOFF`** (`prompts/handoff.md`)
   - Viene eseguito **sempre** al termine del loop (sia a fine lavori che in caso di stallo o limite step).
   - Verifica `git status` e `git diff --stat` e aggiorna `PROGRESS.md` con lo stato reale su disco.
4. **`[4/4] COMPLETE`** (`prompts/complete.md`, su comando o con `--complete`)
   - Se ci sono modifiche non committate, esegue il gate di verifica (`type-check`, `lint`, `test`) e committa in Conventional Commits.
   - Esegue `git push` verso il remote configurato.
   - Se nel progetto esiste `./deploy.sh` o un target `deploy` (`Makefile`), lo esegue e verifica lo stato post-deploy.
   - Registra commit, push e deploy in `PROGRESS.md`.

### Streaming live
Tutte le chiamate usano `pi -p --mode json < /dev/null` filtrato in tempo reale: durante l'attesa di modelli locali o remoti vedrai subito `[thinking...`, le chiamate ai tool (`> [read]`, `> [edit]`, `> [bash]`), il testo generato e gli eventuali errori.

---

## 3. Riferimento comandi e opzioni

| Comando / Opzione | Effetto |
|---|---|
| `pi-flow "<obiettivo>"` | Ciclo completo `PLAN → STEP LOOP → HANDOFF` (con pausa dopo `/plan`) |
| `pi-flow "<obiettivo>" --yes` (`-y`) | Ciclo completo automatico senza pausa di conferma dopo `/plan` |
| `pi-flow "<obiettivo>" --plan-only` | Genera solo `PLAN.md` e `PROGRESS.md` e si ferma |
| `pi-flow picot` | Pubblica su PicoT il `PLAN.md` (+ `PROGRESS.md`) corrente del repository |
| `--picot` | Combinabile con `pi-flow "<obiettivo>"` (con o senza `--plan-only`) per pubblicare il piano su PicoT subito dopo `/plan` |
| `pi-flow loop [N]` | Salta `/plan`, riprende `PLAN.md` esistente (max `N` step opzionale) + `HANDOFF` |
| `pi-flow LOOP` / `pi-flow resume` / `--resume` / `pi-loop` | Alias equivalenti a `pi-flow loop` |
| `pi-flow complete` | Esegue solo la fase `COMPLETE` (verifica/commit se serve, `git push`, deploy) |
| `--complete` | Combinabile con `pi-flow "<obiettivo>"` o `pi-flow loop`: lancia `COMPLETE` dopo `HANDOFF` se tutti i task sono verdi |
| `--max-steps <N>` | Limite massimo di step in un'esecuzione (default: `10`) |
| `--dry-run` | Mostra quanti task `- [ ]` restano in `PLAN.md` e il prossimo task senza eseguire `pi` |
| `-h`, `--help` | Mostra l'help rapido |

---

## 4. Esempi pratici per ogni comando

```bash
cd /srv/data/Projects/github/gi4nks/sunflower

# 1) Ciclo completo con pausa di revisione dopo /plan
pi-flow "Analizza e sistema la sezione Ricette"

# 2) Solo generazione del piano (nessun codice modificato)
pi-flow "Analizza la sezione Ricette" --plan-only

# 3) Piano + pubblicazione immediata su PicoT (coda 'da leggere')
pi-flow "Analizza la sezione Ricette" --plan-only --picot

# 4) Piano su PicoT + pausa prima di avviare il loop
pi-flow "Analizza la sezione Ricette" --picot

# 5) Pubblicare su PicoT un PLAN.md già esistente in qualsiasi momento
pi-flow picot

# 6) Riprendere un PLAN.md esistente (esegue step rimanenti + handoff)
pi-flow loop

# 7) Riprendere limitando a massimo 3 step in questa sessione
pi-flow loop 3

# 8) Verificare cosa resta da fare senza chiamare il modello
pi-flow loop --dry-run

# 9) Ciclo completamente automatico senza pause (Plan -> Loop -> Handoff)
pi-flow "Fix validazione form profilo" --yes

# 10) Ciclo completo automatico + push e deploy finale
pi-flow "Fix validazione form profilo" --yes --complete

# 11) Solo chiusura finale (verifica/commit se serve, git push, deploy)
pi-flow complete
```

### Uso interattivo dentro `pi`
Aprendo `pi` nella cartella del progetto sono disponibili gli stessi prompt come comandi slash:
- `/plan <obiettivo>` — genera/aggiorna `PLAN.md` e `PROGRESS.md`
- `/step` — esegue il prossimo micro-task `- [ ]`
- `/handoff` — salva stato reale e `PROGRESS.md`
- `/complete` — esegue verifica/commit (se necessario), `git push` e deploy

---

## 5. Risoluzione problemi

- **`pi-flow: command not found`**: aggiungi `export PATH="$HOME/.local/bin:$PATH"` in `~/.zshrc` o `~/.bashrc`.
- **Loop interrotto da stall guard**: leggi `PROGRESS.md` per vedere su quale task `Tx` si è fermato e il comando di verifica fallito; risolvi o aggiorna `PLAN.md` e riparti con `pi-flow loop`.
- **Dry-run prima di riprendere**: usa `pi-flow loop --dry-run` per verificare il prossimo task in coda senza consumare chiamate al modello.
