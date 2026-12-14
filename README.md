# flow (`pi-flow`)

Deterministic Rust orchestrator (`CLI` + `TUI`) for asynchronous local-AI coding workflows (`PLAN -> STEP LOOP -> COMPLETE`), designed for smaller context-window models (e.g. `Qwen4-35B-A3B` on `parmenide` at 128K) and agnostic across coding agents (`pi-dev`, `agy`, `codex`, `opencode`, or `native:<provider>`).

## Highlights (v0.3.0)

- **Lean defaults**: `cato` (`enabled = false`) and `sapiens` (`sapiens_url = ""`) are opt-in; LLM `HANDOFF` is skipped automatically when all tasks in `PLAN.md` are already `[x]`.
- **Agnostic runners**: built-in `local-fast` (`pi-dev` with `step_thinking = "minimal"`) and `agy` (`agy -p "{prompt}" --mode accept-edits`) profiles.
- **Isolated Git branch workflow & crash-safe commits**:
  - `PLAN` creates `flow/<slug>-<YYYYMMDD>` from `main` (`git.auto_branch = true`).
  - Each verified step creates an atomic commit `feat(flow): <Tn> — <title>` excluding `PLAN.md`/`PROGRESS.md`, with pre-step crash recovery.
- **Configurable `complete` pipeline**: `[complete].steps = ["verify", "commit", "merge", "push", "deploy", "health"]` with `[git].merge_strategy = "no-ff" | "squash" | "ff-only"`. Never touches `main` if `verify` fails.

## Install

```bash
git clone http://platone:3000/gianluca/pi-flow.git
cd pi-flow
make install
```

Installs `~/.local/bin/flow`.

## Usage

```bash
flow setup                    # Create default ~/.config/flow/config.toml
flow init                     # Create .flow.toml in current repository
flow config show              # Inspect resolved config
flow doctor                   # Check dependencies, Harriet, providers, and PicoT
flow "Implement feature X"    # Create branch, /plan -> /step loop (auto-commit per step)
flow "Implement feature X" --profile agy
flow loop                     # Resume existing PLAN.md
flow complete                 # Run [complete].steps (verify -> commit -> merge -> push -> deploy -> health)
flow analyze "Review auth"    # Strict read-only analysis (--picot, --out <file.md>, --profile <name>)
flow craft "Export recipes"   # Interactive 1-shot Q&A to refine a rough idea into a flow goal
flow history                  # Show recent runs recorded in SQLite
```

## Documentation & Semantic Versioning

- See [docs/MANUAL.md](docs/MANUAL.md) for the complete user manual (Italian).
- See [CHANGELOG.md](CHANGELOG.md) for release history (`make version`, `make release-dry-run`, `make release-patch|minor|major|auto`, `make package`).
