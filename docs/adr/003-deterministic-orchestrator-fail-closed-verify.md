# ADR 003: Deterministic PLAN → STEP LOOP → COMPLETE orchestrator with isolated git branches and fail-closed verify gate

- **Status**: accepted (amended by [ADR 009](009-generic-shell-hooks.md) and [ADR 012](012-cli-engine-split-and-bounded-async-gates.md))
- **Date**: 2026-12-20

## Context
LLM coding agents fail silently: they claim success, skip verification, or trample the
user's working tree. `flow` needs an execution model where the LLM only fills in
content, while sequencing, state, and acceptance criteria are enforced by deterministic
Rust code. The orchestrator must also guarantee that an experimental run can never
contaminate the user's current branch or land unverified code.

## Decision
The workflow engine (`src/engine/mod.rs`, `src/engine/plan.rs`) implements a strict,
deterministic state machine over file-based state:

1. **PLAN phase** — the LLM writes only `PLAN.md` via `prompts/plan.md`: micro-tasks
   `- [ ] **Tn**: ... | Files: ... | Verify: \`<cmd>\`` with at most a bounded number
   of files per task and a fast executable verify command. `validate_plan` enforces
   the structure; `flow` owns `PROGRESS.md` lifecycle (init, append per-task entries,
   rewrite `Next task:`).
2. **STEP LOOP phase** — for the single current task only, `prompts/step.md` confines
   the LLM to that task; the engine assembles context (repo file map, budgets) and runs
   the task's verify command via `run_step_verify` (`sh -c`, captured output, tail
   truncation on failure). A task advances **only if its verify command exits 0** —
   fail-closed: failure means the task is not marked done and `PROGRESS.md` is not
   updated for it.
3. **COMPLETE phase** — `prompts/complete.md` handles full-suite verification and
   finalisation; only after that does `flow complete` commit, bump versions, and
   optionally deploy.

**Git isolation**: before any LLM step, `ensure_workflow_branch` (in
`src/integrations/git.rs`) creates a dated workflow branch off the base branch
(slugified goal, date suffix); if the user is on a non-workflow, non-base branch, the
engine refuses to proceed rather than touching it. Commits and code-change detection
(`commit_code_changes_opts`, `has_dirty_code_changes`, `last_commit_subjects`) happen
through this module so all git side effects go through one audited path.

**Fail-closed gates elsewhere**: the optional Harriet policy gate and Cato freshness
gate (`src/policy/harriet.rs`, `src/integrations/cato.rs`) block progression when
unavailable in enforcing mode; the engine never treats a missing verify result as a
pass. *(Amended: replaced by declarative `[hooks]` in [ADR 009](009-generic-shell-hooks.md);
verify/deploy gates moved to bounded async execution in [ADR 012](012-cli-engine-split-and-bounded-async-gates.md).)*

## Consequences
- Positive: LLM output is untrusted content inside a deterministic scaffold; every
  step has an executable, machine-checked acceptance criterion.
- Positive: user's working tree is protected by branch isolation; aborted or failing
  runs leave the base branch untouched.
- Negative: strict structure means plans with vague or unverifiable tasks are rejected
  by `validate_plan`, adding plan-authoring discipline.
- Invariant: no state transition (task done, PROGRESS.md append, commit) without a
  successful verify command; all git mutations route through `src/integrations/git.rs`.

## Scope / Files
- `src/engine/mod.rs` (workflow state machine, verify gate, PROGRESS.md updates)
- `src/engine/plan.rs` (plan parsing, validation, spec archival)
- `src/integrations/git.rs` (workflow branches, commits, dirty-tree checks)
- `src/policy/harriet.rs`, `src/integrations/cato.rs` (gates)
- `prompts/plan.md`, `prompts/step.md`, `prompts/complete.md` (phase prompts)
