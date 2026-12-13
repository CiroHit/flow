# pi-flow

Unified workflow runner for [pi-coding-agent](https://github.com/earendil-works/pi-coding-agent) (`PLAN -> STEP LOOP -> HANDOFF -> COMPLETE`) with live JSON streaming and anti-stall protection.

## Install

```bash
git clone http://platone:3000/gianluca/pi-flow.git
cd pi-flow
./install.sh
```

Ensure `~/.local/bin` is in your `PATH`.

## Usage

```bash
# Full cycle: /plan -> confirmation -> /step loop -> /handoff
pi-flow "Analizza e sistema la sezione musica di sunflower"

# Plan only (creates PLAN.md + PROGRESS.md without running steps)
pi-flow "Obiettivo" --plan-only

# Plan + publish PLAN.md to PicoT (http://platone:3030)
pi-flow "Obiettivo" --plan-only --picot

# Publish current PLAN.md (+ PROGRESS.md) to PicoT anytime
pi-flow picot

# Resume existing PLAN.md (skips /plan, runs remaining steps + /handoff)
pi-flow loop
pi-flow loop 4            # max 4 steps
pi-flow --resume          # alias

# Verify/commit (if needed), git push, and deploy
pi-flow complete

# Full automated end-to-end cycle including push + deploy
pi-flow "Obiettivo" --yes --complete

# Preview remaining tasks in PLAN.md
pi-flow --dry-run
```

## Included Prompts (`prompts/`)

- `plan.md` (`/plan`): read-only analysis, generates `PLAN.md` and `PROGRESS.md`.
- `step.md` (`/step`): executes one unchecked micro-task in `PLAN.md` and verifies it.
- `handoff.md` (`/handoff`): records real disk/git state in `PROGRESS.md`.
- `complete.md` (`/complete`): runs final gate/commit if needed, `git push`, and `./deploy.sh` / `make deploy` if configured.

## Documentation

See [docs/manual.md](docs/manual.md) for the complete user manual (Italian).
