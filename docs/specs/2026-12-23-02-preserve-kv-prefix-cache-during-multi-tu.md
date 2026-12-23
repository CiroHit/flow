# Spec: Preserve KV prefix cache during multi-turn steps and clean up console telemetry output:

- **Date**: 2026-12-23 10:38:00 +0000
- **Branch**: flow/preserve-kv-prefix-cache-during-20261223
- **Status**: Completed (2/2 tasks)

## Goal

Preserve KV prefix cache during multi-turn steps and clean up console telemetry output:

## Non-Negotiable Constraints

- Keep `prune_old_tool_results` signature and its existing tests in `tests/native_runner_test.rs` unchanged.
- Do not change any public signatures of existing functions; `estimate_messages_tokens` is purely additive.
- Telemetry suppression must only affect console display: `RunControlState::on_event` (`src/engine/state.rs`) must keep parsing `llm_ttft_ms=` lines, and SQLite persistence must remain untouched.
- Use surgical `edit`-style changes; do not reformat or refactor unrelated code.
- All documentation, comments, and commit messages in English.
- Never write tests against the user's real `~/.local/state/flow/runs.db`.
- Do NOT create or edit `PROGRESS.md`; leave global lint/format/full-suite checks (`make check`) to `flow complete`.

## Tasks

- [x] **T1**: In `src/runners/native.rs` add `pub fn estimate_messages_tokens(messages: &[Value]) -> usize` (sums stringified content and `tool_calls` function-argument chars, then applies `crate::context::packer::chars_to_tokens`), plus a pure threshold-decision helper (e.g. `pub fn should_prune_tool_results(messages: &[Value], max_prompt_tokens: usize) -> bool` using `threshold = (max_prompt_tokens * 60 / 100).max(4000)`); wire it into `NativeOpenAiRunner::run` (around the existing `prune_old_tool_results` call near line 1054) so pruning only executes when the helper returns true, keeping `prune_old_tool_results` itself and its signature unchanged; add `#[cfg(test)] mod tests` in the same file covering `estimate_messages_tokens` (empty messages → 0, content/tool_calls char counting) and the threshold decision (below threshold → no prune, above threshold → prune, floor of 4000 tokens respected). | Files: `src/runners/native.rs` | Verify: `cargo test --lib runners::native`
- [x] **T2**: In `src/ui/console.rs` add a small testable helper (e.g. `fn is_internal_info_line(line: &str) -> bool` returning true for lines starting with `llm_ttft_ms=`) and use it in the `RunEvent::Info` arm of `spawn_console_renderer` (around line 277) to skip printing internal telemetry lines while all other info lines still print; add a `#[cfg(test)] mod tests` in the same file asserting `llm_ttft_ms=...` lines are filtered and normal info lines are not. | Files: `src/ui/console.rs` | Verify: `cargo test --lib ui::console`

## Execution Log

# Progress Log

## Goal
Preserve KV prefix cache during multi-turn steps and clean up console telemetry output: (1) in src/runners/native.rs add a helper pub fn estimate_messages_tokens(messages: &[Value]) -> usize (summing content and tool_calls argument chars / 4 via crate::context::packer::chars_to_tokens) and gate the call to prune_old_tool_results inside NativeOpenAiRunner::run so pruning only runs when estimate_messages_tokens(&messages) exceeds 60% of self.provider.max_prompt_tokens (with a minimum floor of 4000 tokens), keeping normal multi-turn steps strictly append-only for maximum KV cache hit rate; keep prune_old_tool_results signature and existing tests unchanged; (2) in src/ui/console.rs spawn_console_renderer, suppress printing internal RunEvent::Info lines starting with 'llm_ttft_ms=' (they remain captured by RunControlState and SQLite summaries); (3) add unit tests in src/runners/native.rs for estimate_messages_tokens and the 60% pruning threshold decision (below threshold stays unpruned, above threshold prunes), and a unit test in src/ui/console.rs verifying internal llm_ttft_ms= info lines are filtered from console display.

Next task: done

## T1 — In `src/runners/native.rs` add `pub fn estimate_messages_tokens(messages: &[Value]) -> usize` (sums stringified content and `tool_calls` function-argument chars, then applies `crate::context::packer::chars_to_tokens`), plus a pure threshold-decision helper (e.g. `pub fn should_prune_tool_results(messages: &[Value], max_prompt_tokens: usize) -> bool` using `threshold = (max_prompt_tokens * 60 / 100).max(4000)`); wire it into `NativeOpenAiRunner::run` (around the existing `prune_old_tool_results` call near line 1054) so pruning only executes when the helper returns true, keeping `prune_old_tool_results` itself and its signature unchanged; add `#[cfg(test)] mod tests` in the same file covering `estimate_messages_tokens` (empty messages → 0, content/tool_calls char counting) and the threshold decision (below threshold → no prune, above threshold → prune, floor of 4000 tokens respected). [2026-12-23 10:36:04]
- **Verify**: `cargo test --lib runners::native` passed (auto-verified by `flow`).

## T2 — In `src/ui/console.rs` add a small testable helper (e.g. `fn is_internal_info_line(line: &str) -> bool` returning true for lines starting with `llm_ttft_ms=`) and use it in the `RunEvent::Info` arm of `spawn_console_renderer` (around line 277) to skip printing internal telemetry lines while all other info lines still print; add a `#[cfg(test)] mod tests` in the same file asserting `llm_ttft_ms=...` lines are filtered and normal info lines are not. [2026-12-23 10:37:50]
- **Verify**: `cargo test --lib ui::console` passed (auto-verified by `flow`).
