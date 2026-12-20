# ADR 005: Generic Context Layer — CONTEXT.md, ADR index, glob rules, hard budgets

- **Status**: accepted
- **Date**: 2026-12-20

## Context
LLM agents degrade badly when their prompt context bloats: stale, sprawling project
notes crowd out the actual task and burn tokens on every call. `flow` needs a generic,
repository-agnostic layer that decides *what* project knowledge enters each phase's
prompt, keeps that knowledge small by construction, and lets users attach targeted
rules to the files a task actually touches — without depending on any stack-specific
conventions.

## Decision
Implement a context layer (`src/context/layer.rs`) driven by a `ContextConfig`
(`src/config/mod.rs`: `file`, `adr_dir`, `adr_template`, `max_lines`, `max_tokens`,
`max_rule_tokens`, `rules`) with four mechanisms:

1. **`CONTEXT.md` as the compact project index** — a single human-maintained file,
   hard-capped at `max_lines` (default 100) and `max_tokens` (default ~2000). It is
   loaded for planning (`load_context_index`) and truncated at the budget with an
   explicit truncation marker rather than silently overflowing prompts.
2. **ADR index instead of ADR bodies** — `list_adr_titles` scans `docs/adr/` and only
   the one-line titles are injected, so the agent knows architectural decisions exist
   without paying for their text. `create_adr_file` scaffolds new ADRs with the next
   number and optional template; `build_context_sync_prompt` produces a compact,
   diff-driven prompt that updates `CONTEXT.md` replace-don't-append.
3. **Glob-matched rules** — `rules` maps stack-agnostic glob patterns to rule text.
   `match_rules_for_files` / `format_step_rules` inject only the rules whose globs
   match the files of the *current step*, each truncated to `max_rule_tokens`
   (default ~400). Matching is a dependency-free matcher supporting `*`, `**`, and
   `?` (`glob_matches`).
4. **Hard budgets everywhere** — `approx_tokens` (chars/4) estimates cost, every
   injected fragment is capped, and `check_context_layer` (surfaced as `flow context
   check`) emits errors for budget overruns and warnings for dead glob rules, so the
   layer's size is CI-enforceable.

## Consequences
- Positive: prompt size is bounded and predictable regardless of repo size; project
  knowledge stays current via a checked-in index plus an ADR trail.
- Positive: the layer is generic — no language or framework assumptions; rules apply
  by file glob, budgets apply to everything.
- Negative: rules only fire on files in the current task's `Files:` list; relevant
  guidance for untouched files is not injected.
- Invariant: nothing may inject project context past `max_tokens`/`max_rule_tokens`;
  `flow context check` is the guard that keeps this true.

## Scope / Files
- `src/context/layer.rs` (budget helpers, ADR index, glob rules, `check_context_layer`,
  `init_context_skeleton`, `create_adr_file`, `build_context_sync_prompt`)
- `src/config/mod.rs` (`ContextConfig` defaults and per-project overrides)
- `tests/context_layer_test.rs` (glob matching, ADR numbering, rule injection, budget
  enforcement in the check report)
- `docs/adr/` (the ADR index this layer consumes)
