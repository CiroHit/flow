# flow (`pi-flow`)

Deterministic Rust orchestrator & interactive TUI (`flow tui`) for local LLM coding workflows (`PLAN -> STEP -> VERIFY -> HANDOFF -> COMPLETE`), designed for smaller context-window models (Qwen 4 / LocalAI / oMLX) with Harriet policy guardrails, selective skill loading, and ecosystem integrations.

## Install

```bash
git clone http://platone:3000/gianluca/pi-flow.git
cd pi-flow
make install
```

Installs the single `flow` binary into `~/.local/bin/flow`.

## Usage

```bash
# Create default global config (~/.config/flow/config.toml)
flow setup

# Initialize project overrides (.flow.toml)
flow init

# Check dependencies, Harriet, providers, and PicoT
flow doctor

# Launch interactive Terminal UI (TUI)
flow tui

# Full cycle: /plan -> confirmation -> /step loop -> /handoff
flow "Analizza e sistema la sezione musica di sunflower"

# Plan only + publish HTML to PicoT
flow "Obiettivo" --plan-only --picot

# Resume existing PLAN.md (skips /plan, runs remaining steps + /handoff)
flow loop
flow loop 4            # max 4 steps
flow --resume          # alias

# Verify/commit (if needed), git push, and deploy
flow complete

# Show recent runs recorded in SQLite
flow history
```

## Documentation & Semantic Versioning

- See [docs/manual.md](docs/manual.md) for the complete user manual (Italian).
- See [CHANGELOG.md](CHANGELOG.md) for release history (`SemVer` managed via `make version`, `make release-dry-run`, `make release-patch|minor|major|auto`, `make package`).
