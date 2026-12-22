# ADR 009: Generic declarative shell hooks instead of in-tree personal integrations

- **Status**: accepted
- **Date**: 2026-12-22

## Context
Earlier revisions of `flow` embedded personal/environment-specific integrations
(`harriet`, `picot`, `cato`, and a built-in `memory` client) directly in the core
crate and configuration schema. Carrying those integrations in-tree coupled a
generic workflow orchestrator to external tools that most users do not install,
widened the configuration surface with `[harriet]` and `[integrations.*]` tables,
and duplicated timeout/error-handling logic across each adapter.

## Decision
Remove the in-tree `harriet`, `picot`, `cato`, and `memory` integrations from the
core binary and replace them with four declarative shell hooks under `[hooks]`
(`HooksConfig` in `src/config/mod.rs`), executed through a single uniform runner
(`src/hooks.rs`):

- **Hook slots** (`HooksConfig`):
  - `pre_exec` — gates command execution in the native tool runner
    (`execute_tool_with_pre_exec` in `src/runners/tools.rs`, wired by
    `PhaseRouter` into `NativeOpenAiRunner`) and the engine's step verify gate
    (`src/engine/mod.rs`).
  - `post_plan` — runs after plan validation in `run_plan_phase`
    (`src/engine/mod.rs`).
  - `pre_complete` — runs before completion actions in `run_complete_phase`
    (`src/engine/mod.rs`).
  - `memory_cmd` — declared in `HooksConfig` as the external hook slot replacing
    the removed in-tree memory integration (no built-in memory client).
- **Uniform `HookConfig` contract** (`src/config/mod.rs`):
  - `command: String` — shell command executed via `sh -c`; empty/whitespace
    means unconfigured.
  - `mode: HookMode` — `observe` (default, never blocks) or `enforce` (can block
    on failure).
  - `timeout_sec: u64` — default `30` (`0` disables timeout).
  - `max_output_bytes: usize` — default `65_536` (64 KiB) per stream.
  - `fail_open: bool` — default `true`; when `mode = "enforce"` and
    `fail_open = false`, non-zero exit, spawn failure, or timeout blocks the
    workflow.
- **Uniform execution semantics** (`run_hook` in `src/hooks.rs`):
  - Unconfigured hooks return `HookOutcome::silent_allow()` immediately with no
    spawn, output, or warning.
  - Configured hooks run via `tokio::process::Command` with `stdin(null)` and
    piped `stdout`/`stderr`, read through `read_capped` (draining excess bytes
    and truncating on a UTF-8 char boundary).
  - On timeout, `child.start_kill()` and `child.wait()` reap the process and
    return `timed_out: true` governed by `mode` and `fail_open`.
  - Exit code `0` returns `allowed: true` with combined captured output;
    failures apply `failure_outcome` (`observe` or `fail_open` allow; otherwise
    block).
- **Legacy config handling**: `upgrade_global_config` rejects configs containing
  `[harriet]` or `[integrations]` with an actionable error telling users to
  migrate to `[hooks]` rather than silently dropping their settings.

## Consequences
- Positive: the core crate stays dependency-free from personal tools; policy,
  freshness, reporting, and memory integrations become external scripts with one
  consistent contract.
- Positive: unconfigured hooks are zero-overhead silent no-ops out of the box.
- Negative: users relying on the former built-in integrations must wire
  equivalent commands into `[hooks]` and explicitly set `mode = "enforce"` and
  `fail_open = false` for fail-closed gating.
- Negative: `memory_cmd` is currently defined and validated in `[hooks]` config
  rather than invoked by a dedicated built-in client.
- Invariant: all hook execution goes through `hooks::run_hook` using
  `HookConfig`; no personal integration code lives in `src/`.

## Scope / Files
- `src/hooks.rs` (`HookOutcome`, `run_hook`, `failure_outcome`, `read_capped`)
- `src/config/mod.rs` (`HookMode`, `HookConfig`, `HooksConfig`, legacy section
  rejection in `upgrade_global_config`)
- `src/engine/mod.rs` (`post_plan`, `pre_complete`, and verify `pre_exec` hooks)
- `src/engine/router.rs` (wires `hooks.pre_exec` into `NativeOpenAiRunner`)
- `src/runners/native.rs`, `src/runners/tools.rs` (`execute_tool_with_pre_exec`)
