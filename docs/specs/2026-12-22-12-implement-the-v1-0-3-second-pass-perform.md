# Spec: Implement the v1.0.3 second-pass performance optimizations (PERF-V2-01 .. PERF-V2-18) across the native runner, engine, tools, store, doctor, and console renderer, keeping all existing tests green. Leave the user's global `~/.config/flow/config.toml` untouched (PERF-V2-04: no global config changes).

- **Date**: 2026-12-22 21:46:37 +0000
- **Branch**: flow/implement-the-v1-0-3-second-pass-20261222
- **Status**: Completed (12/12 tasks)

## Goal

Implement the v1.0.3 second-pass performance optimizations (PERF-V2-01 .. PERF-V2-18) across the native runner, engine, tools, store, doctor, and console renderer, keeping all existing tests green. Leave the user's global `~/.config/flow/config.toml` untouched (PERF-V2-04: no global config changes).

## Non-Negotiable Constraints

- Surgical `edit` operations only; do not rewrite whole files unnecessarily.
- Respect micro-task scope strictly; 1 task = 1 clean session.
- Keep `flow` stack-agnostic and zero-bloat; prefer deterministic rules over magic.
- Do not modify `archive/` (n/a here) and never touch the user's real `~/.local/state/flow/runs.db` or global config in tests.
- Tests must stay isolated (tempdirs, mock servers); no network dependence.
- `RunControlState` currently derives `PartialEq/Eq/Clone/Default`; if timing fields need `Instant`, keep the public derive contract sane (e.g. manual impls or timestamp-only internal fields) — do not break existing test assertions in `src/engine/state.rs` tests, `tests/cli_adapter_test.rs`, `tests/engine_test.rs`.
- Keep deterministic output order everywhere (e.g. doctor checks) even when adding concurrency.
- No whole-repo lint/build commands in per-task Verify; leave `make check`/full suite to `flow complete`.
- All docs/ADRs/commit messages in English.

## Tasks

- [x] **T1** (PERF-V2-01): Extend `split_system_user_prompt` in `src/runners/native.rs` so `DYNAMIC_SECTION_MARKERS` also matches `'\nRequirement:'`, `'\nUser request:'`, and `'\nUser idea:'` (earliest-match wins, same trim semantics); add targeted unit tests for the new markers plus existing `## Active Task` behavior. | Files: `src/runners/native.rs`, `tests/native_runner_test.rs` | Verify: `cargo test --lib runners::native && cargo test --test native_runner_test && cargo clippy -q --lib`
- [x] **T2** (PERF-V2-08): Throttle/optimize `detect_repetition_loop` so per-SSE-chunk invocation no longer allocates a `Vec<usize>(~4096)` nor scans O(W^2) from scratch: use a bounded incremental check (e.g. early-exit on tail-only rescan with cached char offsets or a cheap prefilter) while preserving the exact public signature `detect_repetition_loop(&str, usize, usize) -> bool` and existing guard semantics asserted in tests. | Files: `src/runners/native.rs`, `tests/native_runner_test.rs` | Verify: `cargo test --lib runners::native && cargo test --test native_runner_test sse_repetition_guard && cargo clippy -q --lib`
- [x] **T3** (PERF-V2-05): In `src/engine/mod.rs` `run_complete_phase` auto-repair, pre-load compact snippets of files referenced in the verify error output (reuse existing `src/context/packer.rs` helpers) and append them to the repair prompt so the model does not rediscover them with tool turns. | Files: `src/engine/mod.rs` | Verify: `cargo test --test engine_test && cargo clippy -q --lib`
- [x] **T4** (PERF-V2-12): In `src/engine/mod.rs` `repo_file_map`, replace goal-based `rank_repo_files` reordering with a deterministic alphabetical sort so the PLAN prompt preserves KV prefix cache across runs (keep `rank_repo_files` in packer untouched for its other callers). | Files: `src/engine/mod.rs` | Verify: `cargo test --test engine_test && cargo test --test packer_test && cargo clippy -q --lib`
- [x] **T5** (PERF-V2-17, PERF-V2-18): Add `tools_ms` and real `llm_ttft_ms` tracking to `RunControlState` (`src/engine/state.rs`): measure ToolStart→ToolEnd durations and TurnStart→first Thinking/TextDelta/ToolStart latency from the event stream (internal timing without breaking `PartialEq`/`Eq` derives or existing assertions); surface into phase timings where `invoke_phase` consumes the state in `src/engine/mod.rs` so pi-dev/cli runs record real timings. | Files: `src/engine/state.rs`, `src/engine/mod.rs` | Verify: `cargo test --lib engine::state && cargo test --test engine_test --test cli_adapter_test && cargo clippy -q --lib`
- [x] **T6** (PERF-V2-13, PERF-V2-14): In `src/runners/tools.rs`, extend `should_skip_walk_dir`/walk to also skip `.next`, `dist`, `build`, `.venv`, `vendor` (honor `.gitignore` where feasible), add a per-file size cap in `grep`, and remove per-line `to_lowercase()` allocations (compare via `eq_ignore_ascii_case` on ASCII or precomputed lowercase needle); update/extend the in-module grep/find tests and add unit tests for the new ignore rules. | Files: `src/runners/tools.rs`, `tests/native_runner_test.rs` | Verify: `cargo test --lib runners::tools && cargo test --test native_runner_test && cargo clippy -q --lib`
- [x] **T7** (PERF-V2-02, PERF-V2-03): In `src/runners/native.rs` step loop, cap the `run_cmd` output injected into recent (kept-recent) tool messages and avoid unnecessary per-turn cloning of `tools`/`messages` (build request body by reference/clone-once instead of re-cloning the full message vector each turn). | Files: `src/runners/native.rs` | Verify: `cargo test --test native_runner_test && cargo test --lib runners::native && cargo clippy -q --lib`
- [x] **T8** (PERF-V2-06, PERF-V2-10, PERF-V2-11): In `src/runners/native.rs`, make `use_streaming`/`send_stream_options` runner-level state cached across steps (interior mutability, keeping `NativeOpenAiRunner::run` signature unchanged), switch the SSE stream timeout to a read-idle timeout that does not kill slow-but-active streams, and eliminate the per-line `Vec<u8>` drain allocation in `consume_sse_stream_bytes` (slice-based line scanning); preserve existing SSE fallback/stream-options-rejection test behavior. | Files: `src/runners/native.rs`, `tests/native_runner_test.rs` | Verify: `cargo test --test native_runner_test && cargo test --lib runners::native && cargo clippy -q --lib`
- [x] **T9** (PERF-V2-07, PERF-V2-09): Cache the canonicalized `repo_dir` per runner/step in `src/runners/native.rs` (avoid repeated `fs::canonicalize` in parallel tool dispatch paths) and reduce per-call clones (`repo_dir`, `pre_exec`, args) in the read-only batch executor. | Files: `src/runners/native.rs` | Verify: `cargo test --test native_runner_test && cargo clippy -q --lib`
- [x] **T10** (PERF-V2-16): Add `CREATE INDEX IF NOT EXISTS idx_runs_created_at ON runs(created_at);` to `src/store/schema.sql` and ensure the store applies it on open/migrate without breaking existing store tests. | Files: `src/store/schema.sql`, `src/store/mod.rs`, `tests/store_test.rs` | Verify: `cargo test --test store_test && cargo clippy -q --lib`
- [x] **T11** (PERF-V2-15): In `src/doctor.rs`, run the required CLI binary checks (`check_binary` loop) concurrently via `JoinSet` while preserving the deterministic output order of `collect_checks`. | Files: `src/doctor.rs` | Verify: `cargo test --lib doctor && cargo clippy -q --lib`
- [x] **T12** (PERF-V2-03 console): In `src/ui/console.rs` `spawn_console_renderer`, optimize `line_buf` handling to avoid repeated `drain(..=nl)` + `to_string()` allocations (swap-buffer approach) while keeping identical rendered output asserted by existing console tests. | Files: `src/ui/console.rs` | Verify: `cargo test --lib ui::console && cargo test --test cli_e2e_test && cargo clippy -q --lib`

## Execution Log

# Progress Log

## Goal
Implement the v1.0.3 second-pass performance optimizations (PERF-V2-01 .. PERF-V2-18), keeping all existing tests green: 1. Critical (PERF-V2-01, PERF-V2-05, PERF-V2-08): - src/runners/native.rs: extend split_system_user_prompt to also split on '\nRequirement:', '\nUser request:', and '\nUser idea:' so Plan, Analyze, and Craft separate static system prefix from dynamic user prompt. - src/engine/mod.rs: in flow complete auto-repair, pre-load compact snippets of files referenced in the verify error output (via existing packer helpers) so the model does not waste turns rediscovering them. - src/runners/native.rs: throttle/optimize detect_repetition_loop so it does not allocate Vec<usize>(4096) or run O(W^2) scans on every single SSE chunk. 2. High (PERF-V2-02, PERF-V2-03, PERF-V2-12, PERF-V2-17, PERF-V2-18): - src/engine/mod.rs: keep repo_file_map sorted deterministically alphabetically (not reordered by goal) so PLAN preserves KV prefix cache across runs. - src/runners/tools.rs & src/runners/native.rs: cap run_cmd output injected into recent messages and avoid unnecessary cloning of tools/messages per turn. - src/runners/tools.rs: skip .next, dist, build, .venv, vendor (and honor .gitignore when possible) in grep/find, add a file size cap in grep, and avoid per-line to_lowercase() allocations (PERF-V2-14). - src/engine/state.rs & src/engine/mod.rs: populate tools_ms (from ToolStart to ToolEnd) and llm_ttft_ms (from TurnStart to first Thinking/TextDelta/ToolStart) in RunControlState so pi-dev/cli runs record real timings. 3. Medium/Low (PERF-V2-06, PERF-V2-07, PERF-V2-09, PERF-V2-10, PERF-V2-11, PERF-V2-13, PERF-V2-15, PERF-V2-16): - src/runners/native.rs: cache use_streaming/send_stream_options across steps, use read_timeout instead of killing active slow SSE streams, avoid per-line Vec allocations in SSE buffering, and cache canonicalized repo_dir per runner/step. - src/store/schema.sql: add idx_runs_created_at index. - src/doctor.rs: run CLI binary checks in parallel while preserving deterministic output order. - src/ui/console.rs: optimize line_buf handling to avoid repeated drain allocations. Note: add targeted unit tests for split_system_user_prompt, RunControlState tools_ms/llm_ttft_ms, and grep/find ignore rules; leave global ~/.config/flow/config.toml untouched (PERF-V2-04).

Next task: done

## T1 — (PERF-V2-01): Extend `split_system_user_prompt` in `src/runners/native.rs` so `DYNAMIC_SECTION_MARKERS` also matches `'\nRequirement:'`, `'\nUser request:'`, and `'\nUser idea:'` (earliest-match wins, same trim semantics); add targeted unit tests for the new markers plus existing `## Active Task` behavior. [2026-12-22 19:06:52]
- **Verify**: `cargo test --lib runners::native && cargo test --test native_runner_test && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T2 — (PERF-V2-08): Throttle/optimize `detect_repetition_loop` so per-SSE-chunk invocation no longer allocates a `Vec<usize>(~4096)` nor scans O(W^2) from scratch: use a bounded incremental check (e.g. early-exit on tail-only rescan with cached char offsets or a cheap prefilter) while preserving the exact public signature `detect_repetition_loop(&str, usize, usize) -> bool` and existing guard semantics asserted in tests. [2026-12-22 19:24:47]
- **Verify**: `cargo test --lib runners::native && cargo test --test native_runner_test sse_repetition_guard && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T3 — (PERF-V2-05): In `src/engine/mod.rs` `run_complete_phase` auto-repair, pre-load compact snippets of files referenced in the verify error output (reuse existing `src/context/packer.rs` helpers) and append them to the repair prompt so the model does not rediscover them with tool turns. [2026-12-22 19:32:14]
- **Verify**: `cargo test --test engine_test && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T4 — (PERF-V2-12): In `src/engine/mod.rs` `repo_file_map`, replace goal-based `rank_repo_files` reordering with a deterministic alphabetical sort so the PLAN prompt preserves KV prefix cache across runs (keep `rank_repo_files` in packer untouched for its other callers). [2026-12-22 19:34:36]
- **Verify**: `cargo test --test engine_test && cargo test --test packer_test && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T5 — (PERF-V2-17, PERF-V2-18): Add `tools_ms` and real `llm_ttft_ms` tracking to `RunControlState` (`src/engine/state.rs`): measure ToolStart→ToolEnd durations and TurnStart→first Thinking/TextDelta/ToolStart latency from the event stream (internal timing without breaking `PartialEq`/`Eq` derives or existing assertions); surface into phase timings where `invoke_phase` consumes the state in `src/engine/mod.rs` so pi-dev/cli runs record real timings. [2026-12-22 19:43:55]
- **Verify**: `cargo test --lib engine::state && cargo test --test engine_test --test cli_adapter_test && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T6 — (PERF-V2-13, PERF-V2-14): In `src/runners/tools.rs`, extend `should_skip_walk_dir`/walk to also skip `.next`, `dist`, `build`, `.venv`, `vendor` (honor `.gitignore` where feasible), add a per-file size cap in `grep`, and remove per-line `to_lowercase()` allocations (compare via `eq_ignore_ascii_case` on ASCII or precomputed lowercase needle); update/extend the in-module grep/find tests and add unit tests for the new ignore rules. [2026-12-22 19:57:22]
- **Verify**: `cargo test --lib runners::tools && cargo test --test native_runner_test && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T7 — (PERF-V2-02, PERF-V2-03): In `src/runners/native.rs` step loop, cap the `run_cmd` output injected into recent (kept-recent) tool messages and avoid unnecessary per-turn cloning of `tools`/`messages` (build request body by reference/clone-once instead of re-cloning the full message vector each turn). [2026-12-22 20:13:43]
- **Verify**: `cargo test --test native_runner_test && cargo test --lib runners::native && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T8 — (PERF-V2-06, PERF-V2-10, PERF-V2-11): In `src/runners/native.rs`, make `use_streaming`/`send_stream_options` runner-level state cached across steps (interior mutability, keeping `NativeOpenAiRunner::run` signature unchanged), switch the SSE stream timeout to a read-idle timeout that does not kill slow-but-active streams, and eliminate the per-line `Vec<u8>` drain allocation in `consume_sse_stream_bytes` (slice-based line scanning); preserve existing SSE fallback/stream-options-rejection test behavior. [2026-12-22 21:18:30]
- **Verify**: `cargo test --test native_runner_test && cargo test --lib runners::native && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T9 — (PERF-V2-07, PERF-V2-09): Cache the canonicalized `repo_dir` per runner/step in `src/runners/native.rs` (avoid repeated `fs::canonicalize` in parallel tool dispatch paths) and reduce per-call clones (`repo_dir`, `pre_exec`, args) in the read-only batch executor. [2026-12-22 21:29:09]
- **Verify**: `cargo test --test native_runner_test && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T10 — (PERF-V2-16): Add `CREATE INDEX IF NOT EXISTS idx_runs_created_at ON runs(created_at);` to `src/store/schema.sql` and ensure the store applies it on open/migrate without breaking existing store tests. [2026-12-22 21:31:22]
- **Verify**: `cargo test --test store_test && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T11 — (PERF-V2-15): In `src/doctor.rs`, run the required CLI binary checks (`check_binary` loop) concurrently via `JoinSet` while preserving the deterministic output order of `collect_checks`. [2026-12-22 21:32:57]
- **Verify**: `cargo test --lib doctor && cargo clippy -q --lib` passed (auto-verified by `flow`).

## T12 — (PERF-V2-03 console): In `src/ui/console.rs` `spawn_console_renderer`, optimize `line_buf` handling to avoid repeated `drain(..=nl)` + `to_string()` allocations (swap-buffer approach) while keeping identical rendered output asserted by existing console tests. [2026-12-22 21:34:36]
- **Verify**: `cargo test --lib ui::console && cargo test --test cli_e2e_test && cargo clippy -q --lib` passed (auto-verified by `flow`).
