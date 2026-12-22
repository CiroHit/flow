# ADR 008: Benchmark manifest/CLI and test isolation invariants

- **Status**: accepted (amended by [ADR 009](009-generic-shell-hooks.md) and [ADR 012](012-cli-engine-split-and-bounded-async-gates.md))
- **Date**: 2026-12-20

## Context
`flow` needs to compare runs across models and configurations (for the roadmap's
model-evaluation goals), which requires a machine-readable record of *everything* that
influenced a run — execution config, generation params, tools, budgets, per-phase
telemetry, and evaluation outcome. The same codebase runs integration tests that shell
out to the real binary, so without hard isolation those tests could touch the user's
repository, database, or branch state.

## Decision

1. **Versioned benchmark manifest (`src/benchmark.rs`)** — `BenchmarkManifest` is a
   serde struct pinned to `MANIFEST_SCHEMA_VERSION = "flow.benchmark.manifest/v1"`,
   built by `BenchmarkManifest::from_run` from the stored `RunRecord`, its
   `PhaseRecord`s (including uncached-prompt and total token sums from ADR 007's
   per-phase columns), and the `ResolvedConfig`. It captures `ExecutionConfig`
   (profile, runner, provider, model, max_turns/steps, auto_branch, auto_commit_step,
   harriet/ph flags, skills), `GenerationParams` (temperature, top_p, max_tokens,
   reasoning effort, thinking budget, stream), `ToolsSpec` (exposed/allowed),
   `BudgetLimits` (time, tokens), per-phase `PhaseTelemetry`, `TokenTotals`, and an
   optional `EvaluationOutcome` (checks passed/total, repair iterations, final status).
   CLI surface (`src/main.rs`): `flow benchmark` exports the manifest JSON for a run,
   and a subcommand prints the canonical example manifest so downstream tools can rely
   on a stable schema reference.

2. **Test isolation invariants (`tests/`)** — every integration test is hermetic:
   - `tests/store_test.rs` creates a SQLite store inside a `tempfile::tempdir`, never
     touching the developer's real `~/.flow` database;
   - `tests/cli_e2e_test.rs` spawns the real binary via `bin_path()` inside a temp
     directory, installs a mock `pi` executable on `PATH` (`setup_mock_pi`) so no
     network/LLM calls occur, and uses `isolated_cmd` (fresh `cwd` + controlled env)
     for every `Command`;
   - `tests/packer_test.rs` writes fixture repos into `tempdir`s, so truncation and
     ranking tests depend only on generated content.
   Tests assert against SQLite totals and CLI exit codes/stdout rather than shared
   global state; no test may write outside its tempdir or require a pre-existing repo.

## Consequences
- Positive: benchmark comparisons are reproducible and diffable — the manifest JSON
  pins every input that could change results; the schema version allows migration.
- Positive: the whole integration suite is safe to run anywhere (CI, dev machine),
  with no flakiness from user state, network, or git branch collisions.
- Negative: the example-manifest and schema fields must evolve together (version
  bumps) to keep consumers honest.
- Invariant: tests never touch the host repo, DB, PATH-visible real binaries, or
  network; benchmark manifests are always schema-versioned and derived from stored
  run data, never recomputed ad hoc.

## Scope / Files
- `src/benchmark.rs` (`BenchmarkManifest`, `from_run`, `to_json_pretty`,
  `write_to_file`, `example`, JSON roundtrip test)
- `src/main.rs` (`flow benchmark` export + canonical example subcommands)
- `tests/store_test.rs`, `tests/cli_e2e_test.rs`, `tests/packer_test.rs`
  (tempdir isolation, mock `pi`, `isolated_cmd`)
