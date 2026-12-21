# Spec: Apply the P0/P1/P2 fixes identified by the architectural audit of pi-flow v0.17.1 — safe path resolution without symlink escape, sandboxed command execution (timeouts + output caps), `tools_allowlist` enforcement, verify-gate safety, CLI/profile override correctness, provider-scoped resolution, accurate token usage/budget telemetry, safe `git push` on flow branches, and minor hygiene (BrokenPipe, conditional `pi` doctor check) — while keeping all other behavior compatible and keeping the existing integration test suite green.

- **Date**: 2026-12-21 10:32:56 +0000
- **Branch**: flow/applica-i-fix-prioritari-dell-au-20261221
- **Status**: Completed (12/12 tasks)

## Goal

Apply the P0/P1/P2 fixes identified by the architectural audit of pi-flow v0.17.1 — safe path resolution without symlink escape, sandboxed command execution (timeouts + output caps), `tools_allowlist` enforcement, verify-gate safety, CLI/profile override correctness, provider-scoped resolution, accurate token usage/budget telemetry, safe `git push` on flow branches, and minor hygiene (BrokenPipe, conditional `pi` doctor check) — while keeping all other behavior compatible and keeping the existing integration test suite green.

## Non-Negotiable Constraints

- Surgical `edit` operations only; no full-file rewrites.
- Do NOT wire `prompts::assemble_prompt` into `pack_context` in this round.
- Tests must never write to the user's real `~/.local/state/flow/runs.db` (ADR 008 isolation invariants).
- `cargo fmt --check` clean; `cargo clippy --all-targets -- -D warnings`; `cargo test` must pass (`make check` is the final gate, run by `flow complete`).
- Documentation, ADRs, and commit messages in English; Conventional Commits.
- Keep behavior compatible where not specified by the audit.
- Each micro-task touches at most 1–3 files and is verified by a fast targeted command.

## Tasks

- [x] **T1**: Harden `safe_resolve_path` in `src/runners/tools.rs`: canonicalize the deepest existing ancestor before re-appending missing segments, and enforce `starts_with(&root)` also for not-yet-existing files (no symlink escape). Add targeted unit tests for symlink escape (existing-file and missing-file cases). | Files: `src/runners/tools.rs`, `tests/engine_test.rs` | Verify: `cargo test tools:: && cargo clippy --all-targets -- -D warnings`
- [x] **T2**: In `src/runners/tools.rs` `run_cmd`, switch to `tokio::process::Command` with explicit timeout and stdout/stderr caps (~32 KiB) without blocking the Tokio runtime; keep existing callers working (same return contract). | Files: `src/runners/tools.rs` | Verify: `cargo test tools:: && cargo check`
- [x] **T3**: In `src/runners/native.rs`, filter both the exposed tool schemas and the tool dispatch by `req.tools_allowlist`. Add/update tests in `tests/native_runner_test.rs` asserting disallowed tools are neither advertised nor executable. | Files: `src/runners/native.rs`, `tests/native_runner_test.rs` | Verify: `cargo test native_runner && cargo clippy --all-targets -- -D warnings`
- [x] **T4**: In `src/runners/cli.rs` `GenericCliAdapter`, do not pass `--dangerously-skip-permissions` when `req.tools_allowlist` is set in read-only mode (analyze/craft). Update/extend tests in `tests/cli_adapter_test.rs` for the allowlist read-only case. | Files: `src/runners/cli.rs`, `tests/cli_adapter_test.rs` | Verify: `cargo test cli_adapter && cargo check`
- [x] **T5**: In `src/runners/cli.rs` + `src/engine/mod.rs` `run_step_verify()`: run the verify command via `tokio::process::Command` with explicit timeout and output cap, and gate through `HarrietPolicyGate` first when active. Update existing verify-gate tests if assertions on error messages/return values change. | Files: `src/engine/mod.rs`, `tests/engine_test.rs`, `tests/harriet_policy_test.rs` | Verify: `cargo test engine_test && cargo test harriet_policy && cargo check`
- [x] **T6**: In `src/main.rs` `apply_phase_profile_overrides()`: also update `resolved.active_workflow.plan`/`.step` when a workflow is active so `--plan-profile`/`--step-profile` are honored. | Files: `src/main.rs` | Verify: `cargo check && cargo test`
- [x] **T7**: In `src/main.rs` `apply_profile_override()`: set `resolved.project.workflow = None` and update `resolved.project.profile` so the `src/engine/mod.rs` banner reflects the real profile; resolve `provider_timeout_sec` and `provider_prompt_tokens` only from the provider actually used by the active profile/workflow (no `.max()`/`.min()` over the whole config). Add/extend coverage for override-under-workflow. | Files: `src/main.rs`, `tests/router_test.rs`, `tests/config_test.rs` | Verify: `cargo test router && cargo test config_test && cargo check`
- [x] **T8**: In `src/main.rs` `execute_workflow_with_bump()`: call `store.set_run_params(...)` populating budget and active-provider parameters. Fix `BenchmarkManifest::from_run` in `src/benchmark.rs` / `src/store/mod.rs` so `budgets.token_budget` reads the real token budget (not max_tokens). Update `tests/benchmark_manifest_test.rs` and `tests/store_test.rs` accordingly. | Files: `src/main.rs`, `src/benchmark.rs`, `src/store/mod.rs`, `tests/benchmark_manifest_test.rs`, `tests/store_test.rs` | Verify: `cargo test benchmark_manifest && cargo test store && cargo check`
- [x] **T9**: In `src/runners/usage.rs`: normalize `PiDevUsageAdapter` to avoid double counting across `message_end`/`turn_end`/`agent_end` and align `prompt_tokens = input + cacheRead`; extract the parsing into a shared helper reused by `src/runners/native.rs`, removing the duplicated `parse_usage`. Update `tests/pidev_adapter_test.rs` and `tests/native_runner_test.rs` if assertions on usage values change. | Files: `src/runners/usage.rs`, `src/runners/native.rs`, `tests/pidev_adapter_test.rs`, `tests/native_runner_test.rs` | Verify: `cargo test pidev_adapter && cargo test native_runner && cargo clippy --all-targets -- -D warnings`
- [x] **T10**: In `src/engine/mod.rs`: add PLAN, HANDOFF, and auto-repair COMPLETE retry tokens into `ctx_opts.usage_totals`. Add/extend engine tests asserting retry tokens accumulate. | Files: `src/engine/mod.rs`, `tests/engine_test.rs` | Verify: `cargo test engine_test && cargo check`
- [x] **T11**: In `src/integrations/deploy.rs` push step: when `merge` is not configured and the repo is on a `flow/*` branch, push `current_branch()` instead of `project.git.branch`; run `Command::new("git").args([...])` without `bash -c` and without unquoted interpolation. Update existing push tests in `tests/deploy_cato_test.rs` / `tests/git_workflow_test.rs` and add a test for push on `flow/*` branch. | Files: `src/integrations/deploy.rs`, `tests/deploy_cato_test.rs`, `tests/git_workflow_test.rs` | Verify: `cargo test deploy && cargo test git_workflow && cargo check`
- [x] **T12**: In `src/main.rs`: avoid panic on BrokenPipe in `flow history`/`benchmark` outputs (e.g. `sigpipe`/write-error handling); in `src/doctor.rs`: make the `pi` binary check conditional on the active profile/workflow requiring it. Update affected tests. | Files: `src/main.rs`, `src/doctor.rs` | Verify: `cargo test && cargo clippy --all-targets -- -D warnings`

## Execution Log

# Progress Log

## Goal
Applica i fix prioritari dell'audit architetturale di pi-flow v0.17.1 (Step 1–4 + fix CLI minori), mantenendo il comportamento compatibile dove non specificato e aggiornando i test di integrazione esistenti. 1) Sicurezza P0 (tools, allowlist, verify gate): - In src/runners/tools.rs: in safe_resolve_path(), canonicalizza l'antenato più profondo esistente prima di riappendere i segmenti mancanti e verifica starts_with(&root) anche per file non ancora esistenti (niente symlink escape). - In src/runners/tools.rs: in run_cmd, usa tokio::process::Command con timeout esplicito e cap sull'output stdout/stderr (es. 32 KiB) senza bloccare il runtime Tokio. - In src/runners/native.rs: filtra sia gli schemi tool esposti sia il dispatch rispettando req.tools_allowlist. - In src/runners/cli.rs: non passare --dangerously-skip-permissions in GenericCliAdapter quando req.tools_allowlist è impostato in modalità read-only (es. analyze/craft). - In src/engine/mod.rs: in run_step_verify(), esegui il comando con tokio::process::Command, timeout esplicito, cap output e passa prima da HarrietPolicyGate quando attivo. 2) Override CLI e provider scoping (P1): - In src/main.rs: in apply_phase_profile_overrides(), aggiorna anche resolved.active_workflow.plan/.step se un workflow è attivo (così --plan-profile e --step-profile non vengono ignorati). - In src/main.rs: in apply_profile_override(), azzera resolved.project.workflow = None e aggiorna resolved.project.profile così il banner in src/engine/mod.rs riflette il profilo reale. - In src/main.rs: risolvi provider_timeout_sec e provider_prompt_tokens solo dal provider effettivamente usato dal profilo/workflow attivo (non .max()/.min() sull'intero config globale). 3) Telemetria, RunParams e UsageAdapter (P1): - In src/main.rs: in execute_workflow_with_bump(), chiama store.set_run_params(...) popolando budget e parametri del provider attivo. - In src/benchmark.rs e src/store/mod.rs: correggi BenchmarkManifest::from_run affinché budgets.token_budget legga il budget token reale (non max_tokens). - In src/runners/usage.rs: normalizza PiDevUsageAdapter per evitare doppio conteggio tra message_end/turn_end/agent_end e allineare prompt_tokens = input + cacheRead; riusa lo stesso parsing in src/runners/native.rs eliminando il duplicato parse_usage. - In src/engine/mod.rs: somma in ctx_opts.usage_totals anche i token dei retry di PLAN, HANDOFF e auto-repair COMPLETE. 4) Complete step push + igiene minima (P1/P2): - In src/integrations/deploy.rs: nello step 'push', se 'merge' non è configurato e il repo è su un branch flow/*, pusha current_branch() invece di project.git.branch; esegui Command::new('git').args([...]) senza bash -c e senza interpolazione non quotata. - In src/main.rs: evita panic su BrokenPipe negli output di flow history/benchmark. - In src/doctor.rs: rendi il check del binario 'pi' condizionale al fatto che il profilo/workflow attivo lo richieda. NON modificare: non collegare prompts::assemble_prompt a pack_context in questo giro. Verifica finale richiesta: - Aggiorna o aggiungi test mirati per symlink escape, tools_allowlist, override CLI sotto workflow, token_budget/PiDevUsageAdapter e push su branch flow/*. - Esegui make check (o cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test) e assicurati che sia verde prima di completare.

Next task: done

## T1 — Harden `safe_resolve_path` in `src/runners/tools.rs`: canonicalize the deepest existing ancestor before re-appending missing segments, and enforce `starts_with(&root)` also for not-yet-existing files (no symlink escape). Add targeted unit tests for symlink escape (existing-file and missing-file cases). [2026-12-21 08:08:49]
- **Verify**: `cargo test tools:: && cargo clippy --all-targets -- -D warnings` passed (auto-verified by `flow`).

## T2 — In `src/runners/tools.rs` `run_cmd`, switch to `tokio::process::Command` with explicit timeout and stdout/stderr caps (~32 KiB) without blocking the Tokio runtime; keep existing callers working (same return contract). [2026-12-21 08:51:59]
- **Verify**: `cargo test tools:: && cargo check` passed (auto-verified by `flow`).

## T3 — In `src/runners/native.rs`, filter both the exposed tool schemas and the tool dispatch by `req.tools_allowlist`. Add/update tests in `tests/native_runner_test.rs` asserting disallowed tools are neither advertised nor executable. [2026-12-21 09:01:43]
- **Verify**: `cargo test native_runner && cargo clippy --all-targets -- -D warnings` passed (auto-verified by `flow`).

## T4 — In `src/runners/cli.rs` `GenericCliAdapter`, do not pass `--dangerously-skip-permissions` when `req.tools_allowlist` is set in read-only mode (analyze/craft). Update/extend tests in `tests/cli_adapter_test.rs` for the allowlist read-only case. [2026-12-21 09:05:44]
- **Verify**: `cargo test cli_adapter && cargo check` passed (auto-verified by `flow`).

## T5 — In `src/runners/cli.rs` + `src/engine/mod.rs` `run_step_verify()`: run the verify command via `tokio::process::Command` with explicit timeout and output cap, and gate through `HarrietPolicyGate` first when active. Update existing verify-gate tests if assertions on error messages/return values change. [2026-12-21 09:14:29]
- **Verify**: `cargo test engine_test && cargo test harriet_policy && cargo check` passed (auto-verified by `flow`).

## T6 — In `src/main.rs` `apply_phase_profile_overrides()`: also update `resolved.active_workflow.plan`/`.step` when a workflow is active so `--plan-profile`/`--step-profile` are honored. [2026-12-21 09:18:03]
- **Verify**: `cargo check && cargo test` passed (auto-verified by `flow`).

## T7 — In `src/main.rs` `apply_profile_override()`: set `resolved.project.workflow = None` and update `resolved.project.profile` so the `src/engine/mod.rs` banner reflects the real profile; resolve `provider_timeout_sec` and `provider_prompt_tokens` only from the provider actually used by the active profile/workflow (no `.max()`/`.min()` over the whole config). Add/extend coverage for override-under-workflow. [2026-12-21 09:35:19]
- **Verify**: `cargo test router && cargo test config_test && cargo check` passed (auto-verified by `flow`).

## T8 — In `src/main.rs` `execute_workflow_with_bump()`: call `store.set_run_params(...)` populating budget and active-provider parameters. Fix `BenchmarkManifest::from_run` in `src/benchmark.rs` / `src/store/mod.rs` so `budgets.token_budget` reads the real token budget (not max_tokens). Update `tests/benchmark_manifest_test.rs` and `tests/store_test.rs` accordingly. [2026-12-21 09:42:28]
- **Verify**: `cargo test benchmark_manifest && cargo test store && cargo check` passed (auto-verified by `flow`).

## T9 — In `src/runners/usage.rs`: normalize `PiDevUsageAdapter` to avoid double counting across `message_end`/`turn_end`/`agent_end` and align `prompt_tokens = input + cacheRead`; extract the parsing into a shared helper reused by `src/runners/native.rs`, removing the duplicated `parse_usage`. Update `tests/pidev_adapter_test.rs` and `tests/native_runner_test.rs` if assertions on usage values change. [2026-12-21 09:56:35]
- **Verify**: `cargo test pidev_adapter && cargo test native_runner && cargo clippy --all-targets -- -D warnings` passed (auto-verified by `flow`).

## T10 — In `src/engine/mod.rs`: add PLAN, HANDOFF, and auto-repair COMPLETE retry tokens into `ctx_opts.usage_totals`. Add/extend engine tests asserting retry tokens accumulate. [2026-12-21 10:12:12]
- **Verify**: `cargo test engine_test && cargo check` passed (auto-verified by `flow`).

## T11 — In `src/integrations/deploy.rs` push step: when `merge` is not configured and the repo is on a `flow/*` branch, push `current_branch()` instead of `project.git.branch`; run `Command::new("git").args([...])` without `bash -c` and without unquoted interpolation. Update existing push tests in `tests/deploy_cato_test.rs` / `tests/git_workflow_test.rs` and add a test for push on `flow/*` branch. [2026-12-21 10:22:23]
- **Verify**: `cargo test deploy && cargo test git_workflow && cargo check` passed (auto-verified by `flow`).

## T12 — In `src/main.rs`: avoid panic on BrokenPipe in `flow history`/`benchmark` outputs (e.g. `sigpipe`/write-error handling); in `src/doctor.rs`: make the `pi` binary check conditional on the active profile/workflow requiring it. Update affected tests. [2026-12-21 10:32:54]
- **Verify**: `cargo test && cargo clippy --all-targets -- -D warnings` passed (auto-verified by `flow`).
