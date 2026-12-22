# ADR 004: Multi-phase profile and workflow routing (local, hybrid, agy, native)

- **Status**: superseded by [ADR 010](010-simplified-config-and-phase-routing.md)
- **Date**: 2026-12-20

> **Note**: Superseded by [ADR 010](010-simplified-config-and-phase-routing.md),
> which replaces per-phase `*_runner` keys on `ProfileConfig` with single-runner
> profiles, per-phase `[workflows.*]` routing, isolated per-phase provider
> resolution, and the `native:local` default. Retained for historical context.

## Context
Different LLM agents excel at different phases of the flow workflow: CLI coding
agents (agy, opencode, codex, lens, pi-dev) are strong at writing code, while direct
HTTP calls to a local OpenAI-compatible provider (`native:`) are cheap, fast, and
deterministic enough for triage, handoff, and completion bookkeeping. Hard-coding a
single agent per run would either waste budget on expensive agents for trivial phases
or force low-quality local models into tasks needing stronger ones. The system needs
a declarative way to mix and match runners per phase.

## Decision
Introduce a two-level indirection — **profiles** and **workflows** — resolved into a
`PhaseRouter` (`src/engine/router.rs`) that maps each of the five phases
(Plan, Step, Triage, Handoff, Complete) to a concrete `PhaseRunner`:

- **Profiles** (`src/config/mod.rs`, `ProfileConfig`) name one runner per phase via
  `plan_runner`, `step_runner`, `triage_runner`, `handoff_runner`, `complete_runner`,
  plus per-phase context knobs (`max_skills_per_step`, `max_files_per_step`,
  `max_prompt_tokens`, `max_chars_per_file`, `step_thinking`, `model`). Built-ins:
  `local-fast` (pi-dev/native mix for local models) and `agy` (agy everywhere except
  `complete`, which stays `native:local` with a 100k prompt budget).
- **Workflows** (`WorkflowConfig`) cross-combine profiles per phase without a profile
  explosion. Built-ins: `local` (single profile throughout), `hybrid` (agy plans,
  local-fast executes), `agy` (agy plans/steps, local-fast completes).
- **Runner specs** are strings resolved by `resolve_runner_with_model`:
  named CLI adapters (`pi-dev`, `agy`, `opencode`, `codex`, `lens`) and
  `native:<provider>` for direct OpenAI-compatible HTTP calls (`NativeOpenAiRunner`,
  gated by the Harriet policy gate). An inline `@model` suffix (e.g.
  `opencode@ollama/qwen3:32b`) overrides the profile's default model; unknown
  providers or specs fail fast with `FlowError::Config`.

`PhaseRouter::from_config` prefers the active workflow (erroring on unknown profile
references inside it) and falls back to the active profile; `PhaseRouter::single`
supports forcing one runner for all phases (tests, scripted use).

## Consequences
- Positive: cheap local models handle mechanical phases; strong agents are spent only
  where they add value; mixed-model runs are expressible in one TOML stanza.
- Positive: adding a new agent = one adapter + one string in `resolve_runner`;
  the engine only sees the `PhaseRunner` trait.
- Negative: the routing matrix is implicit in config; users must know the five phase
  names to author custom profiles.
- Invariant: routing is pure config resolution — no phase logic may hard-code a
  specific runner; all runner construction goes through `resolve_runner*`.

## Scope / Files
- `src/config/mod.rs` (`ProfileConfig`, `WorkflowConfig`, built-in profiles/workflows,
  `upgrade_global_config`)
- `src/engine/router.rs` (`PhaseRouter`, `resolve_runner`, `resolve_runner_with_model`)
- `src/runners/{mod,pidev,cli,native}.rs` (`PhaseRunner` trait, `PhaseKind`, adapters)
- `tests/router_test.rs` (phase routing, workflow cross-routing, inline model specs,
  unknown-provider rejection)
