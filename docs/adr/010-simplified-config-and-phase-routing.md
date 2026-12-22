# ADR 010: Simplified single-runner profiles, per-phase workflows, and isolated provider resolution

- **Status**: accepted
- **Date**: 2026-12-22
- **Supersedes**: [ADR 004](004-profile-workflow-routing.md)

## Context
ADR 004 introduced five per-phase runner keys (`plan_runner`, `step_runner`,
`triage_runner`, `handoff_runner`, `complete_runner`) inside every
`ProfileConfig` on top of `[workflows.*]`, duplicating phase routing across two
layers. In addition, provider-derived settings (such as timeout and prompt token
budget) previously risked leaking from a single global `used_provider` across
phases that used different runners or providers, and the default `local-fast`
profile required external CLI tooling instead of working directly against a
local OpenAI-compatible endpoint.

## Decision
Simplify configuration to a single orthogonal model in `src/config/mod.rs` and
`src/engine/router.rs`:

1. **Single-runner `ProfileConfig`**: remove the five per-phase `*_runner` fields
   from `ProfileConfig` in favor of a single `runner: Option<String>` field.
   `ProfileConfig::runner_spec()` returns `runner` when set, or
   `DEFAULT_RUNNER = "native:local"` when unset.
2. **Per-phase `[workflows.*]` routing**: `WorkflowConfig` is the sole place
   that assigns different profiles to the five phases (`plan`, `step`, `triage`,
   `handoff`, `complete`). Built-in profiles are `local-fast` (`native:local`)
   and `agy` (`agy`); built-in workflows are `local` (`local-fast` everywhere),
   `hybrid` (`agy` for `plan`, `local-fast` elsewhere), and `agy` (`agy` for
   `plan`/`step`/`triage`/`handoff`, `local-fast` for `complete`).
3. **Out-of-the-box `native:local` default**: `Config::default()` seeds a
   `local` provider via `ProviderConfig::default_local()` (`type = "openai-compat"`,
   `base_url = "http://127.0.0.1:11434/v1"`, `model = "local-model"`,
   `context_window = 131_072`, `max_prompt_tokens = 28_000`, `timeout_sec = 0`),
   and `local-fast` defaults to `runner = "native:local"`.
4. **Per-phase provider, timeout, and budget resolution** (no global
   `used_provider` leakage):
   - `profile_for_phase(resolved, phase)` selects the workflow's profile for
     that phase (falling back to `active_profile` when no workflow is active).
   - `phase_runner_spec(resolved, phase)` returns that profile's `runner_spec()`.
   - `provider_for_phase(resolved, phase)` resolves the `native:<name>` provider
     strictly for that phase — providers configured for other phases are never
     consulted.
   - `timeout_sec_for_phase(resolved, phase)` and
     `max_prompt_tokens_for_phase(resolved, phase)` read from
     `provider_for_phase`, falling back to `0` and `28_000` respectively when the
     phase does not use a native provider.
5. **CLI override isolation and legacy migration**:
   - `apply_profile_override` clears `active_workflow` when `--profile` is
     explicitly passed; `apply_workflow_override` selects the workflow's `step`
     profile as `active_profile`.
   - `apply_phase_profile_overrides` (`--plan-profile` / `--step-profile`)
     materializes an implicit `WorkflowConfig` when none is active instead of
     mutating `active_profile.runner` in place.
   - `upgrade_global_config` runs `migrate_legacy_phase_runner_keys` to rewrite
     legacy `*_runner` keys into `[workflows.<profile>]` entries where possible,
     or returns an actionable error when a runner spec cannot be mapped.
6. **Router wiring**: `PhaseRouter::from_config` resolves each phase via
   `resolve_runner_with_model` (supporting `pi-dev`, `agy`, `opencode`, `codex`,
   `lens`, `native:<provider>`, and inline `@model`), passing
   `allow_skip_permissions` to `agy` and `cfg.global.hooks.pre_exec` to
   `NativeOpenAiRunner`.

## Consequences
- Positive: one concept per layer — profiles define runner + context knobs,
  workflows define phase assignment — eliminating redundant `*_runner` matrices.
- Positive: per-phase resolution guarantees that a timeout or token budget on a
  native provider used by one phase cannot leak into another phase.
- Positive: fresh installs run against a local OpenAI-compatible server / Ollama
  via `native:local` without requiring any external CLI agent.
- Negative: legacy configs with unmappable `*_runner` specs require a one-time
  manual migration to `[workflows.*]` (reported with an explicit error).
- Invariant: all phase-scoped runner, provider, timeout, and prompt-budget
  lookups go through `profile_for_phase`, `phase_runner_spec`,
  `provider_for_phase`, `timeout_sec_for_phase`, and
  `max_prompt_tokens_for_phase`.

## Scope / Files
- `src/config/mod.rs` (`Config`, `ProviderConfig`, `ProfileConfig`,
  `WorkflowConfig`, `DEFAULT_RUNNER`, `profile_for_phase`, `phase_runner_spec`,
  `provider_for_phase`, `timeout_sec_for_phase`, `max_prompt_tokens_for_phase`,
  `apply_profile_override`, `apply_workflow_override`,
  `apply_phase_profile_overrides`, `migrate_legacy_phase_runner_keys`)
- `src/engine/router.rs` (`PhaseRouter`, `resolve_runner`,
  `resolve_runner_with_model`)
- `tests/config_test.rs` (per-phase provider isolation regression guard)
- `tests/router_test.rs` (phase routing and workflow resolution tests)
