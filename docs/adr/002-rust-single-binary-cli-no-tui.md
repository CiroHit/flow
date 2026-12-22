# ADR 002: Rust single-binary CLI, no TUI

- **Status**: accepted (amended by [ADR 011](011-tool-access-contract-and-run-control-state.md) and [ADR 012](012-cli-engine-split-and-bounded-async-gates.md))
- **Date**: 2026-12-20

## Context
`flow` must orchestrate LLM coding workflows from a terminal in a way that is easy to
install, script, and trust. Earlier prototypes mixed interactive TUI rendering with
orchestration logic, which made runs hard to reproduce, hard to automate in CI, and
dependent on terminal-specific behaviour. The orchestrator is also the component that
writes `PLAN.md`, `PROGRESS.md`, git branches, and version bumps — behaviour that must
stay deterministic and observable via plain stdout/stderr and exit codes.

## Decision
Ship `flow` as a single compiled Rust binary (`pi-flow` crate, `[[bin]] name = "flow"`)
built around:

- **clap (derive)** for a flat subcommand CLI (`run`, `plan`, `loop`, `complete`,
  `analyze`, `craft`, `handoff`, `history`, `doctor`, `config`, `init`, `setup`,
  `context`, `picot`) — every capability reachable non-interactively.
- **tokio** for async LLM HTTP calls (reqwest with rustls-tls) while keeping the
  orchestration loop single-threaded and sequential.
- **Bundled SQLite (`rusqlite` "bundled")** for the per-phase usage/history store, so
  the binary has zero runtime dependencies.
- **Plain console output** (`src/ui/console.rs`) for progress banners and streaming
  logs; no full-screen TUI framework.

No TUI: progress is rendered as append-only log lines and phase banners, not an
interactive dashboard.

## Consequences
- Positive: one static binary, trivial distribution; every run is reproducible from
  CLI flags plus `config.toml`; exit codes are machine-checkable; CI can drive `flow`
  without a terminal.
- Positive: small dependency surface (no TUI framework, no heavy runtime deps).
- Negative: no rich interactive review UI; users needing inspection rely on
  `flow history`, `flow doctor`, and the console log.
- Invariant: new features must expose a non-interactive subcommand path first;
  TUI-style surfaces are explicitly out of scope.

## Scope / Files
- `Cargo.toml` (`[[bin]]`, dependency choices)
- `src/main.rs` (clap CLI definition and dispatch)
- `src/ui/`, `src/ui/console.rs` (plain console rendering)
- `src/store.rs` (bundled SQLite usage store)
