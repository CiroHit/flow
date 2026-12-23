# Spec: Give hooks real runtime context: add `HookContext` + `run_hook_with_context` in `src/hooks.rs` (setting `current_dir` and injecting `FLOW_HOOK_REPO`, `FLOW_HOOK_CMD`, `FLOW_HOOK_GOAL` env vars, keeping `run_hook` as a backwards-compatible wrapper), pass context from `pre_exec` call sites (`src/runners/tools.rs` `run_cmd`, `src/engine/mod.rs` `run_step_verify`) and from `post_plan`/`pre_complete`, invoke `ctx_opts.hooks.memory_cmd` in `run_plan_phase` appending non-empty output as a `## Historical Context` section into the plan prompt, cover with unit + engine tests, and document the env vars and `memory_cmd` behavior in `docs/manual.md`.

- **Date**: 2026-12-23 07:35:41 +0000
- **Branch**: flow/wire-real-hook-context-and-memor-20261223
- **Status**: Completed (5/5 tasks)

## Goal

Give hooks real runtime context: add `HookContext` + `run_hook_with_context` in `src/hooks.rs` (setting `current_dir` and injecting `FLOW_HOOK_REPO`, `FLOW_HOOK_CMD`, `FLOW_HOOK_GOAL` env vars, keeping `run_hook` as a backwards-compatible wrapper), pass context from `pre_exec` call sites (`src/runners/tools.rs` `run_cmd`, `src/engine/mod.rs` `run_step_verify`) and from `post_plan`/`pre_complete`, invoke `ctx_opts.hooks.memory_cmd` in `run_plan_phase` appending non-empty output as a `## Historical Context` section into the plan prompt, cover with unit + engine tests, and document the env vars and `memory_cmd` behavior in `docs/manual.md`.

## Non-Negotiable Constraints

- Follow project `AGENTS.md`/`CONTEXT.md` rules: English docs/ADRs, stack-agnostic, zero-bloat, deterministic behavior over magic.
- `run_hook(hook)` must remain a working backwards-compatible wrapper (no public signature break; `run_hook_with_context` is purely additive).
- Use surgical edits; do not rewrite whole files; stay strictly within each task's file scope.
- Keep fail-open/observe/enforce and timeout/output-cap semantics unchanged.
- Tests must never write to the user's real `~/.local/state/flow/runs.db` (use temp dirs/DBs as existing tests do).
- Do NOT add whole-repo lint/format/full-suite checks per task (`make check` stays in `flow complete`); each task keeps a fast targeted `cargo` verify plus a type-check on the task itself.
- Per-task rule: never mix public signature/contract changes with call-site migration and test updates — this plan keeps the contract additive and separates migration (T2/T3) from new tests (T1/T4).

## Tasks

- [x] **T1**: In `src/hooks.rs` add `pub struct HookContext { repo_dir: Option<&Path>, command: Option<&str>, goal: Option<&str> }` and `pub async fn run_hook_with_context(hook: &HookConfig, ctx: &HookContext) -> HookOutcome` that sets the child `current_dir` when `repo_dir` is `Some` and injects `FLOW_HOOK_REPO`/`FLOW_HOOK_CMD`/`FLOW_HOOK_GOAL` env vars only when the fields are present; refactor `run_hook` into a thin wrapper delegating with an empty context; add unit tests for env-var injection (all three vars present, and absent when unset). | Files: `src/hooks.rs` | Verify: `cargo test --lib hooks::tests && cargo check --lib`
- [x] **T2**: Migrate `pre_exec` call sites to `run_hook_with_context`: in `src/runners/tools.rs` `run_cmd` arm build a `HookContext` with `repo_dir` and the shell command string; in `src/engine/mod.rs` `run_step_verify` build one with `repo_dir` and the verify command. No behavior/return changes. | Files: `src/runners/tools.rs`, `src/engine/mod.rs` | Verify: `cargo check --lib && cargo test --lib hooks::tests`
- [x] **T3**: In `src/engine/mod.rs` `run_plan_phase`: pass `HookContext` with `repo_dir` + `goal` to the `post_plan` hook (and in `run_complete_phase` to `pre_complete`); invoke `ctx_opts.hooks.memory_cmd` via `run_hook_with_context` with `repo_dir` + `goal` before the LLM plan call, and when the hook is allowed and stdout is non-empty, append it to the plan prompt as a `## Historical Context` section (before the Requirement section is appended). | Files: `src/engine/mod.rs` | Verify: `cargo check --lib && cargo test --lib hooks::tests`
- [x] **T4**: Add integration tests in `tests/engine_test.rs`: a `pre_exec` hook that asserts `FLOW_HOOK_CMD` is visible in the hook environment (pass-through of verify/run_cmd command), and a `memory_cmd` hook whose non-empty stdout is injected into the plan prompt (assert prompt contains `## Historical Context` and the memory output), using existing test fixtures/mocks and temp dirs. | Files: `tests/engine_test.rs` | Verify: `cargo test --test engine_test && cargo check --all-targets`
- [x] **T5**: In `docs/manual.md` section 3 (Declarative Hooks): document the `FLOW_HOOK_REPO`, `FLOW_HOOK_CMD`, `FLOW_HOOK_GOAL` environment variables injected by `run_hook_with_context` (and that `current_dir` is the repo dir when known), and describe `memory_cmd` behavior: run during the plan phase, non-empty stdout appended as a `## Historical Context` section in the plan prompt, subject to observe/enforce and timeout/fail-open rules. | Files: `docs/manual.md` | Verify: `grep -q "FLOW_HOOK_REPO" docs/manual.md && grep -q "FLOW_HOOK_GOAL" docs/manual.md`

## Execution Log

# Progress Log

## Goal
Wire real hook context and memory_cmd in src/hooks.rs, src/runners/tools.rs, src/engine/mod.rs, and docs/manual.md: (1) add a HookContext struct (repo_dir: Option<&Path>, command: Option<&str>, goal: Option<&str>) and pub async fn run_hook_with_context(hook: &HookConfig, ctx: &HookContext) -> HookOutcome in src/hooks.rs that sets current_dir when repo_dir is provided and injects FLOW_HOOK_REPO, FLOW_HOOK_CMD, and FLOW_HOOK_GOAL env vars when present, keeping run_hook(hook) as a backwards-compatible wrapper; (2) pass repo_dir and command via HookContext from pre_exec call sites in src/runners/tools.rs (run_cmd) and src/engine/mod.rs (run_step_verify), and pass repo_dir/goal to post_plan and pre_complete hooks; (3) invoke ctx_opts.hooks.memory_cmd in run_plan_phase (src/engine/mod.rs) with repo_dir and goal and, when allowed with non-empty stdout, append it as a '## Historical Context' section right before fails); (4) add unit tests in src/hooks.rs for env var injection (FLOW_HOOK_REPO, FLOW_HOOK_CMD, FLOW_HOOK_GOAL) and in tests/engine_test.rs for pre_exec inspecting FLOW_HOOK_CMD and memory_cmd injecting context into PLAN; (5) document FLOW_HOOK_REPO, FLOW_HOOK_CMD, FLOW_HOOK_GOAL and memory_cmd behavior in docs/manual.md.

Next task: done

## T1 — In `src/hooks.rs` add `pub struct HookContext { repo_dir: Option<&Path>, command: Option<&str>, goal: Option<&str> }` and `pub async fn run_hook_with_context(hook: &HookConfig, ctx: &HookContext) -> HookOutcome` that sets the child `current_dir` when `repo_dir` is `Some` and injects `FLOW_HOOK_REPO`/`FLOW_HOOK_CMD`/`FLOW_HOOK_GOAL` env vars only when the fields are present; refactor `run_hook` into a thin wrapper delegating with an empty context; add unit tests for env-var injection (all three vars present, and absent when unset). [2026-12-23 06:47:48]
- **Verify**: `cargo test --lib hooks::tests && cargo check --lib` passed (auto-verified by `flow`).

## T2 — Migrate `pre_exec` call sites to `run_hook_with_context`: in `src/runners/tools.rs` `run_cmd` arm build a `HookContext` with `repo_dir` and the shell command string; in `src/engine/mod.rs` `run_step_verify` build one with `repo_dir` and the verify command. No behavior/return changes. [2026-12-23 06:50:10]
- **Verify**: `cargo check --lib && cargo test --lib hooks::tests` passed (auto-verified by `flow`).

## T3 — In `src/engine/mod.rs` `run_plan_phase`: pass `HookContext` with `repo_dir` + `goal` to the `post_plan` hook (and in `run_complete_phase` to `pre_complete`); invoke `ctx_opts.hooks.memory_cmd` via `run_hook_with_context` with `repo_dir` + `goal` before the LLM plan call, and when the hook is allowed and stdout is non-empty, append it to the plan prompt as a `## Historical Context` section (before the Requirement section is appended). [2026-12-23 07:15:30]
- **Verify**: `cargo check --lib && cargo test --lib hooks::tests` passed (auto-verified by `flow`).

## T4 — Add integration tests in `tests/engine_test.rs`: a `pre_exec` hook that asserts `FLOW_HOOK_CMD` is visible in the hook environment (pass-through of verify/run_cmd command), and a `memory_cmd` hook whose non-empty stdout is injected into the plan prompt (assert prompt contains `## Historical Context` and the memory output), using existing test fixtures/mocks and temp dirs. [2026-12-23 07:25:52]
- **Verify**: `cargo test --test engine_test && cargo check --all-targets` passed (auto-verified by `flow`).

## T5 — In `docs/manual.md` section 3 (Declarative Hooks): document the `FLOW_HOOK_REPO`, `FLOW_HOOK_CMD`, `FLOW_HOOK_GOAL` environment variables injected by `run_hook_with_context` (and that `current_dir` is the repo dir when known), and describe `memory_cmd` behavior: run during the plan phase, non-empty stdout appended as a `## Historical Context` section in the plan prompt, subject to observe/enforce and timeout/fail-open rules. [2026-12-23 07:27:15]
- **Verify**: `grep -q "FLOW_HOOK_REPO" docs/manual.md && grep -q "FLOW_HOOK_GOAL" docs/manual.md` passed (auto-verified by `flow`).
