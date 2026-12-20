# ADR 007: `UsageAdapter` trait + SQLite per-phase token persistence

- **Status**: accepted
- **Date**: 2026-12-20

## Context
`flow` drives heterogeneous runners — OpenAI-compatible APIs, `pi --mode json`
NDJSON, and generic CLI agents (`agy`, `codex`, `opencode`) — each reporting token
usage in a different JSON shape (`prompt_tokens` vs `input`, `cacheRead` vs
`prompt_tokens_details.cached_tokens`, nested under `usage`, `message`, `stats`, …).
Usage must be captured per phase so the ADR benchmark manifest (008) and cost reports
can attribute tokens to runner phases, and it must survive process restarts.

## Decision
Separate *how usage is parsed* from *where usage is stored*:

1. **`UsageAdapter` trait (`src/runners/usage.rs`)** — a `Send + Sync` trait with one
   required method, `parse_usage_json(&Value) -> Option<RunEvent>`, and a provided
   `parse_usage_line` that tolerates non-JSON log lines (only lines starting with `{`
   are attempted). Three adapters implement the trait:
   - `OpenAiUsageAdapter` — standard `usage` object;
   - `PiDevUsageAdapter` — `message_end`/`turn_end`/`agent_end`/`usage` NDJSON events,
     searching `usage`, `/message/usage`, `/assistantMessage/usage`;
   - `GenericCliUsageAdapter` — `usage`, `/stats/usage`, `/message/usage` for generic
     CLI agents.
   All funnel through `extract_usage_from_obj`, which accepts both naming families
   (`prompt_tokens`/`input_tokens`/`input`, `completion_tokens`/`output_tokens`/
   `output`) and caches several cached/reasoning-token aliases, returning `None` when
   both prompt and completion are zero. Parsing always yields the neutral
   `RunEvent::Usage { prompt, cached, completion, reasoning }` (`TokenUsage` struct in
   the same module supports accumulation).

2. **SQLite per-phase persistence (`src/store/`)** — the `phases` table
   (`src/store/schema.sql`) carries `prompt_tokens`, `cached_tokens`,
   `completion_tokens`, `reasoning_tokens` columns (NOT NULL, default 0) with a
   `FOREIGN KEY(run_id)` back to `runs`. `Store::record_phase_usage` (in
   `src/store/mod.rs`) *increments* these columns per event via a single UPDATE with
   `prompt_tokens = prompt_tokens + ?1, …`, so a phase row accumulates usage across
   every streamed usage event without read-modify-write races, and totals are always
   queryable from the same DB that stores run/phase/event/artifact records.

## Consequences
- Positive: adding a new runner only requires one small adapter struct; storage and
  reporting code never changes.
- Positive: usage is durable and per-phase, enabling cost analysis, the benchmark
  manifest, and post-mortem inspection of interrupted runs.
- Negative: the alias tables in `extract_usage_from_obj` grow as new providers appear.
- Invariant: a runner never needs to understand storage; it only emits `RunEvent::Usage`
  (via adapters), and the store is the single writer that accumulates it per phase.

## Scope / Files
- `src/runners/usage.rs` (`UsageAdapter`, `OpenAiUsageAdapter`, `PiDevUsageAdapter`,
  `GenericCliUsageAdapter`, `extract_usage_from_obj`, `TokenUsage`)
- `src/store/schema.sql` (`phases` usage columns), `src/store/mod.rs`
  (`record_phase_usage`)
- `src/ui` usage formatting (`format_usage_line`, used for CLI reporting)
