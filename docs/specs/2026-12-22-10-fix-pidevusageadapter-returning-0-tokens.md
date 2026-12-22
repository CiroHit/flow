# Spec: Fix `PiDevUsageAdapter` returning 0 tokens on real `pi --mode json` runs by accepting `message_end` events (in addition to `agent_end` and `usage`) while keeping `turn_end` ignored, so per-message usage in `/message/usage` is captured without double counting. Preserve the `prompt_tokens = input + cacheRead` normalization. Update unit tests and adapter integration tests accordingly.

- **Date**: 2026-12-22 14:16:06 +0000
- **Branch**: flow/fix-pidevusageadapter-returning-20261222
- **Status**: Completed (2/2 tasks)

## Goal

Fix `PiDevUsageAdapter` returning 0 tokens on real `pi --mode json` runs by accepting `message_end` events (in addition to `agent_end` and `usage`) while keeping `turn_end` ignored, so per-message usage in `/message/usage` is captured without double counting. Preserve the `prompt_tokens = input + cacheRead` normalization. Update unit tests and adapter integration tests accordingly.

## Non-Negotiable Constraints

- Surgical `edit` operations only; do not rewrite whole files.
- `turn_end` must stay ignored to avoid double counting; only `message_end`, `agent_end`, and `usage` are parsed.
- Keep `prompt_tokens = input + cacheRead` normalization (pi `input` excludes cached reads).
- Never write to the user's real `~/.local/state/flow/runs.db`.
- No public signature/concurrency changes; this is a behavioral fix inside `PiDevUsageAdapter::parse_usage_json` only.
- Leave global lint (`make check`) and full suite to `flow complete`.
- Do not modify application code or configuration in this planning step.

## Tasks

- [x] **T1**: In `src/runners/usage.rs`, extend `PiDevUsageAdapter::parse_usage_json` event filter to also allow `message_end` (currently only `agent_end`/`usage` match), keeping `turn_end` ignored, and update the in-file unit tests: replace the `message_end`-ignored assertion with one verifying `message_end` is parsed and normalized (`prompt_tokens = input + cacheRead`), verify `turn_end` is still ignored, and keep the `agent_end` and `usage` tests passing | Files: `src/runners/usage.rs` | Verify: `cargo test usage`
- [x] **T2**: Update `tests/pidev_adapter_test.rs` so `pidev_adapter_emits_single_normalized_usage_event` reflects the new contract: the mock stream emits `message_end` with usage, `turn_end` (ignored), and `agent_end`; assert the aggregated events contain the normalized usage (no double counting from `message_end` + `agent_end` overlap) | Files: `tests/pidev_adapter_test.rs` | Verify: `cargo test --test pidev_adapter_test`

## Execution Log

# Progress Log

## Goal
Fix PiDevUsageAdapter returning 0 tokens on real pi --mode json runs: 1. In src/runners/usage.rs, allow 'message_end' (in addition to 'agent_end' and 'usage') while keeping 'turn_end' ignored so per-message usage in /message/usage is captured without double counting, and keep prompt_tokens = input + cacheRead normalization. 2. Update the unit tests in src/runners/usage.rs and tests/pidev_adapter_test.rs to verify 'message_end' is parsed and normalized, 'turn_end' is ignored, and 'agent_end'/'usage' still work. 3. Run cargo test usage && cargo test --test pidev_adapter_test until green.

Next task: done

## T1 — In `src/runners/usage.rs`, extend `PiDevUsageAdapter::parse_usage_json` event filter to also allow `message_end` (currently only `agent_end`/`usage` match), keeping `turn_end` ignored, and update the in-file unit tests: replace the `message_end`-ignored assertion with one verifying `message_end` is parsed and normalized (`prompt_tokens = input + cacheRead`), verify `turn_end` is still ignored, and keep the `agent_end` and `usage` tests passing [2026-12-22 13:54:44]
- **Verify**: `cargo test usage` passed (auto-verified by `flow`).

## T2 — Update `tests/pidev_adapter_test.rs` so `pidev_adapter_emits_single_normalized_usage_event` reflects the new contract: the mock stream emits `message_end` with usage, `turn_end` (ignored), and `agent_end`; assert the aggregated events contain the normalized usage (no double counting from `message_end` + `agent_end` overlap) [2026-12-22 14:14:50]
- **Verify**: `cargo test --test pidev_adapter_test` passed (auto-verified by `flow`).
