# flow (`pi-flow`)

Deterministic Rust orchestrator (`CLI` + `TUI`) for asynchronous local-AI coding workflows (`PLAN -> STEP LOOP -> COMPLETE`), designed for smaller context-window models (e.g. 128K local OpenAI-compatible servers) and agnostic across coding agents (`pi-dev`, `agy`, `codex`, `opencode`, or `native:<provider>`).

## Highlights

- **Isolated Git workflow**: `flow "<goal>"` creates `flow/<slug>-<date>`, commits each verified step atomically (excluding `PLAN.md` and `PROGRESS.md`), and merges cleanly on `flow complete`.
- **Crash-safe recovery**: `flow loop` reconciles interrupted commits/dirty trees automatically.
- **Interactive idea refiner**: `flow craft "<idea>"` inspects the codebase read-only, asks 3–5 concrete questions, synthesizes a sharp goal, and optionally starts `flow`.
- **Read-only analyzer**: `flow analyze "<query>"` inspects the repo with `--tools read,grep,find,ls` and can export Markdown (`--out`) or HTML (`--picot`).
- **Spec-driven archiving**: `flow archive` (and the `"archive"` step inside `flow complete`) archives `PLAN.md` + `PROGRESS.md` into `docs/specs/YYYY-MM-DD-<slug>.md` and cleans up ephemeral files.
- **Deterministic complete pipeline**: configurable `[complete].steps` (`verify -> archive -> commit -> merge -> push -> deploy -> health`) with fail-closed abort before merge if verification fails.
- **Runner agnostic**: switch between `local-fast` (`pi-dev`), `agy`, or any `native:<provider>` OpenAI-compatible endpoint.

## Install

```bash
git clone https://github.com/gi4nks/flow.git
cd flow
make check && make install
flow --version
```

Requires Rust toolchain (`cargo`), `git`, and at least one configured runner (`pi`, `agy`, or an OpenAI-compatible endpoint in `~/.config/flow/config.toml`).

## Quick Start

```bash
flow setup                    # Create default global config.toml
flow init                     # Create .flow.toml in current repository
flow config show              # Inspect resolved config
flow doctor                   # Check dependencies, providers, and integrations
flow craft "Export recipes"   # Interactive 1-shot Q&A to refine a rough idea into a flow goal
flow "Implement feature X"    # Create branch, /plan -> /step loop (auto-commit per step)
flow "Implement feature X" --profile agy
flow loop                     # Resume existing PLAN.md
flow complete                 # Run [complete].steps (verify -> archive -> commit -> merge -> push -> deploy -> health)
flow archive                  # Archive PLAN.md + PROGRESS.md into docs/specs/YYYY-MM-DD-<slug>.md
flow analyze "Review auth"    # Strict read-only analysis (--picot, --out <file.md>, --profile <name>)
flow history                  # Show recent runs recorded in SQLite
```

## Documentation & Semantic Versioning

- See [docs/manual.md](docs/manual.md) for the complete user manual.
- See [CHANGELOG.md](CHANGELOG.md) for release history (`make version`, `make release-dry-run`, `make release-patch|minor|major|auto`, `make package`).
- Licensed under [MIT](LICENSE).
