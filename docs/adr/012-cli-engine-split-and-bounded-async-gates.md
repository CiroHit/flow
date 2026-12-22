# ADR 012: CLI/Engine structural split, exact plan I/O, and bounded async gates

- **Status**: accepted
- **Date**: 2026-12-22

## Context
As `flow` grew, three structural issues accumulated:

1. `src/main.rs` mixed clap argument definitions with full handler
   implementations for every subcommand, making CLI routing hard to navigate and
   test.
2. `PLAN.md` and `PROGRESS.md` persistence lived inline inside the orchestrator,
   making task-ticking and progress log updates harder to verify in isolation.
3. Verify and deploy gate subprocesses risked blocking Tokio worker threads or
   hanging indefinitely without explicit timeouts and output caps.

## Decision

1. **Thin `src/main.rs` delegating to `src/cli/*`** — keep `src/main.rs` as the
   clap `Cli`/`Commands` declaration, top-level `dispatch`, and default workflow
   invocation, while moving subcommand implementations into dedicated modules:
   `src/cli/analyze.rs`, `src/cli/benchmark.rs`, `src/cli/complete.rs`,
   `src/cli/config.rs`, `src/cli/context.rs`, `src/cli/craft.rs`,
   `src/cli/history.rs`, `src/cli/loop_cmd.rs`, and shared workflow helpers in
   `src/cli/mod.rs`.

2. **Exact `PLAN.md`/`PROGRESS.md` persistence (`src/engine/plan_io.rs`)** —
   extract file-level plan and progress mutations into `src/engine/plan_io.rs`:
   - `read_plan` reads and parses `PLAN.md` into `PlanDocument`.
   - `tick_task_line` and `tick_task_in_file` match the exact task line
     (`- [ ] **<id>**`, `<id>:`, or task title fallback) while leaving every
     other line untouched, and return the updated remaining count.
   - `archive_plan` moves an existing `PLAN.md` to its destination path (no-op
     when missing).
   - `ensure_progress_initialized`, `append_progress_entry`, and
     `append_progress_diagnostic` manage `PROGRESS.md` initialization,
     auto-verified task entries, `Next task:` rewrites, and guardrail notes.

3. **Bounded async verify/deploy gates** — run subprocess gates asynchronously
   on the Tokio runtime with `kill_on_drop(true)`, concurrent
   `drain_limited` stdout/stderr reading, explicit wall-clock timeouts, and
   per-stream byte caps:
   - `run_cmd_bounded_raw` (`src/runners/tools.rs`) enforces
     `RUN_CMD_TIMEOUT = 120s` and `RUN_CMD_OUTPUT_CAP = 32 KiB`, returning raw
     `(ExitStatus, stdout, stderr)` so callers control error formatting.
   - `src/integrations/deploy.rs` routes both its pre-deploy gate command and
     deploy command through `run_cmd_bounded_raw`.
   - `run_step_verify` (`src/engine/mod.rs`) runs step verification via
     `tokio::process::Command` with `kill_on_drop(true)`, `VERIFY_TIMEOUT = 300s`,
     `VERIFY_OUTPUT_CAP = 32 KiB`, and reuses `runners::tools::drain_limited`
     (after gating through the optional `pre_exec` hook from
     [ADR 009](009-generic-shell-hooks.md)).

## Consequences
- Positive: `src/main.rs` stays a compact dispatch layer; each subcommand and
  `plan_io` operation is independently readable and unit-testable.
- Positive: ticking a task in `PLAN.md` cannot accidentally check off an
  unrelated task or lose surrounding formatting.
- Positive: hung or verbose verify/deploy commands cannot stall the Tokio
  runtime or exhaust memory; killed/timed-out children are reaped via
  `kill_on_drop(true)`.
- Negative: `run_step_verify` uses a separate timeout constant (`300s` vs.
  `120s`) and `sh -c` invocation rather than calling `run_cmd_bounded_raw`
  directly, keeping its longer verify window and hook gating explicit.
- Invariant: subprocess gates execute asynchronously with an explicit timeout,
  capped stdout/stderr draining, and `kill_on_drop(true)`.

## Scope / Files
- `src/main.rs` (clap definitions and top-level dispatch)
- `src/cli/` (`mod.rs`, `analyze.rs`, `benchmark.rs`, `complete.rs`,
  `config.rs`, `context.rs`, `craft.rs`, `history.rs`, `loop_cmd.rs`)
- `src/engine/plan_io.rs` (`read_plan`, `tick_task_line`, `tick_task_in_file`,
  `archive_plan`, `ensure_progress_initialized`, `append_progress_entry`,
  `append_progress_diagnostic`)
- `src/runners/tools.rs` (`run_cmd_bounded`, `run_cmd_bounded_raw`,
  `drain_limited`, `RUN_CMD_OUTPUT_CAP`, `RUN_CMD_TIMEOUT`)
- `src/integrations/deploy.rs` (gate and deploy execution via
  `run_cmd_bounded_raw`)
- `src/engine/mod.rs` (`run_step_verify`, `VERIFY_OUTPUT_CAP`, `VERIFY_TIMEOUT`)
