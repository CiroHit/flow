# ADR 011: Semantic ToolAccess contract and engine-owned RunControlState

- **Status**: accepted
- **Date**: 2026-12-22

## Context
Two cross-layer couplings eroded runner portability and state ownership:

1. **Stringly-typed `tools_allowlist`**: `PhaseRequest` previously carried a raw
   list of tool names (`tools_allowlist`), leaking one runner's naming scheme
   (e.g., `pi-dev`'s `read` vs. the native runner's `read_file`/`list_files`) into
   the engine and CLI callers.
2. **State coupled to UI rendering**: run-control tracking (turn counts, token
   totals, last passing shell command, and edit-after-bash invalidation) was
   coupled to the ANSI console renderer (`src/ui/console.rs`) and only matched
   `pi-dev` tool names (`bash`, `edit`, `write`), breaking auto-verify skip for
   native tools (`run_cmd`, `write_file`, `append_file`).

## Decision

1. **Semantic `ToolAccess` enum (`src/runners/mod.rs`)** — replace
   `tools_allowlist` on `PhaseRequest` with `tool_access: ToolAccess`
   (`ToolAccess::Full` default, `ToolAccess::ReadOnly`, helper
   `is_read_only(&self)`). Callers express intent rather than tool names:
   - `src/engine/mod.rs` requests `ToolAccess::Full` for step execution.
   - `src/cli/mod.rs` requests `ToolAccess::ReadOnly` for read-only flows
     (`analyze`/`craft`).
   Each runner adapter translates the contract to its own surface:
   - `src/runners/pidev.rs` — passes `--tools read` when
     `req.tool_access.is_read_only()`.
   - `src/runners/cli.rs` — suppresses `--dangerously-skip-permissions` when
     `read_only` is true, even if opted in via config.
   - `src/runners/native.rs` — filters exposed JSON schemas with
     `filter_tool_definitions` and enforces execution with `tool_allowed`
     against `read_only_tool_names()`.

2. **Decoupled `RunControlState` (`src/engine/state.rs`)** — move all run
   control counters and bash/edit tracking out of `src/ui/console.rs` into an
   engine-owned struct (`RunControlState`), leaving `src/ui/console.rs` purely
   responsible for ANSI/Markdown streaming output (`spawn_console_renderer`,
   `format_markdown_line`, `format_task_line`, `bash_matches_verify`).
   `RunControlState::on_event` consumes `&RunEvent` and tracks both runner tool
   families via `is_shell_tool` (`"bash" | "run_cmd"`) and `is_edit_tool`
   (`"edit" | "write" | "write_file" | "append_file"`), ensuring auto-verify
   skip works identically for `pi-dev` and native runners and is invalidated on
   any subsequent edit or failed shell command.

## Consequences
- Positive: adding or changing a runner no longer requires modifying CLI or
  engine tool-name lists; read-only enforcement is guaranteed per adapter.
- Positive: `RunControlState` is pure, deterministic, and unit-testable without
  spawning a console task or capturing stdout.
- Positive: auto-verify skip works uniformly for native tools (`run_cmd`,
  `write_file`, `append_file`) as well as `pi-dev` tools (`bash`, `edit`,
  `write`).
- Negative: adapters that gain finer-grained permissions in the future must
  extend the `ToolAccess` enum explicitly rather than passing ad-hoc strings.
- Invariant: `PhaseRequest` carries `ToolAccess`, never raw tool name lists;
  `src/ui/console.rs` never owns workflow control state.

## Scope / Files
- `src/runners/mod.rs` (`ToolAccess`, `is_read_only`, `PhaseRequest::tool_access`)
- `src/runners/pidev.rs`, `src/runners/cli.rs`, `src/runners/native.rs`
  (adapter-specific `ToolAccess` translation, `tool_allowed`,
  `filter_tool_definitions`)
- `src/engine/mod.rs`, `src/cli/mod.rs` (`ToolAccess::Full` / `ReadOnly` call
  sites)
- `src/engine/state.rs` (`RunControlState`, `is_shell_tool`, `is_edit_tool`)
- `src/ui/console.rs` (pure ANSI console renderer, `spawn_console_renderer`)
