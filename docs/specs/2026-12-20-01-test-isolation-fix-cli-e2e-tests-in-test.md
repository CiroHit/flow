# Spec: Test isolation fix: CLI e2e tests in `tests/` must never write run rows (e.g. "repo — Build X") into the user's real `~/.local/state/flow/runs.db`. All spawned `flow` child processes get `HOME`, `XDG_STATE_HOME`, and `XDG_CONFIG_HOME` overridden to point at the test's temp directory, so the default db path (`~/.local/state/flow/runs.db`, expanded via `dirs::home_dir()` → `$HOME`) resolves inside the temp dir. Change is limited to the test file; application code is untouched.

- **Date**: 2026-12-20 09:30:49 +0000
- **Branch**: flow/fix-test-isolation-in-tests-so-c-20261220
- **Status**: Completed (1/1 tasks)

## Goal

Test isolation fix: CLI e2e tests in `tests/` must never write run rows (e.g. "repo — Build X") into the user's real `~/.local/state/flow/runs.db`. All spawned `flow` child processes get `HOME`, `XDG_STATE_HOME`, and `XDG_CONFIG_HOME` overridden to point at the test's temp directory, so the default db path (`~/.local/state/flow/runs.db`, expanded via `dirs::home_dir()` → `$HOME`) resolves inside the temp dir. Change is limited to the test file; application code is untouched.

## Non-Negotiable Constraints

- Modify ONLY `tests/cli_e2e_test.rs` — no application code or configuration changes.
- Isolate via environment overrides (`HOME` / `XDG_STATE_HOME` / `XDG_CONFIG_HOME`) on spawned `Command` instances; keep the change minimal and surgical (targeted `edit`, no file rewrites).
- The mock `pi` script and `PI_FLOW_CONFIG` behavior must keep working unchanged.
- Respect `.flow.toml` rule: `"tests/**" = "Isolate tests in TempDir; never mutate ~/.config/flow or ~/.local/state/flow/runs.db."`
- Every task must leave `make check` passing (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`).
- Documentation and commit messages in English.

## Tasks

- [x] **T1**: Add a helper in `tests/cli_e2e_test.rs` that attaches `HOME`, `XDG_STATE_HOME`, and `XDG_CONFIG_HOME` env overrides (pointing at the per-test temp dir, e.g. `dir.path().join("home")`, created before spawning) and apply it to every `Command::new(bin_path())` invocation (`--help`, `init`, `config show`, `--plan-only`, `loop --dry-run`, `loop`, `complete`), so the default db path resolves to the temp dir; then verify e2e passes and no real db is touched. | Files: `tests/cli_e2e_test.rs` | Verify: `cargo test --test cli_e2e_test && cargo clippy --all-targets -- -D warnings`

## Execution Log

# Progress Log

## Goal
Fix test isolation in tests/ so cargo test never writes 'repo — Build X' rows into the user's real ~/.local/state/flow/runs.db (use a temporary directory / XDG_STATE_HOME / HOME override in the CLI e2e tests). Keep the change minimal and pass make check.

Next task: done

## T1 — Add a helper in `tests/cli_e2e_test.rs` that attaches `HOME`, `XDG_STATE_HOME`, and `XDG_CONFIG_HOME` env overrides (pointing at the per-test temp dir, e.g. `dir.path().join("home")`, created before spawning) and apply it to every `Command::new(bin_path())` invocation (`--help`, `init`, `config show`, `--plan-only`, `loop --dry-run`, `loop`, `complete`), so the default db path resolves to the temp dir; then verify e2e passes and no real db is touched. [2026-12-20 09:29:22]
- **Verify**: `cargo test --test cli_e2e_test && cargo clippy --all-targets -- -D warnings` passed (auto-verified by `flow`).
