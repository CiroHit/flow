# Spec: Make `pi-flow` usable out-of-the-box by a new user without requiring `pi-dev`, `agy`, or personal integrations: default to `native:local` (OpenAI-compatible endpoint `http://127.0.0.1:11434/v1`), add commented setup templates for common runners, tighten `flow doctor` to check `git` and only active runners/endpoints with actionable error messages, and confirm `.github/workflows/release.yml` (read-only) already builds Linux and macOS precompiled targets (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`).

- **Date**: 2026-12-22 10:19:38 +0000
- **Branch**: flow/esternalizza-le-integrazioni-per-20261222
- **Status**: Completed (2/2 tasks)

## Goal

Make `pi-flow` usable out-of-the-box by a new user without requiring `pi-dev`, `agy`, or personal integrations: default to `native:local` (OpenAI-compatible endpoint `http://127.0.0.1:11434/v1`), add commented setup templates for common runners, tighten `flow doctor` to check `git` and only active runners/endpoints with actionable error messages, and confirm `.github/workflows/release.yml` (read-only) already builds Linux and macOS precompiled targets (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin`).

## Non-Negotiable Constraints

- Keep `flow` stack-agnostic and zero-bloat; prefer deterministic rules over magic.
- Use surgical `edit` changes only; do not rewrite unrelated sections or touch `.github/workflows/release.yml` (already verified read-only as building Linux + macOS `tar.gz` + `.sha256` release assets).
- Never let tests write to the user's real `~/.local/state/flow/runs.db`.
- Preserve `upgrade_global_config` compatibility for existing user configs (keep `agy` profile/workflow lookup working where referenced).
- Do not emit warnings in `flow doctor` for unconfigured hooks or integrations.
- Do not add `#[deprecated]` shims.
- Write all documentation, comments, and commit messages in English.

## Tasks

- [x] **T1**: Set `DEFAULT_RUNNER` to `"native:local"` and `ProviderConfig::default_local().base_url` to `"http://127.0.0.1:11434/v1"` in `src/config/mod.rs`, make `local-fast` explicitly use `runner: Some("native:local".to_string())`, append commented ready-to-use blocks in `setup_global_config` for Ollama, generic OpenAI-compatible endpoints, Codex, OpenCode, and `pi-dev`, update affected default-runner assertions in `tests/config_test.rs` and `tests/router_test.rs`, and add a test verifying a config created from scratch via `setup_global_config` works without `pi-dev` or `agy`. | Files: `src/config/mod.rs`, `tests/config_test.rs`, `tests/router_test.rs` | Verify: `cargo test --test config_test && cargo test --test router_test`
- [x] **T2**: Update `src/doctor.rs` to always check `git --version`, inspect only binaries (`pi`, `codex`, `opencode`, `agy`, `lens`, stripping `@model`) and `native:<name>` HTTP `/models` endpoints actually used by the active workflow/profile phases, never warn on unconfigured hooks or integrations, return clear actionable error messages with the exact command/action to fix each failure, and update/add unit tests in `src/doctor.rs` for `native:*` (reachable/unreachable, inactive provider skipped), CLI runners, `git`, and default `ProfileConfig`. | Files: `src/doctor.rs` | Verify: `cargo test doctor`

## Execution Log

# Progress Log

## Goal
Esternalizza le integrazioni personali dal core di pi-flow, sostituendole con un sistema di hook shell generici. 1) Contratto e sezione [hooks]: - Introduci la sezione opzionale [hooks] nella configurazione globale e locale con 4 hook dichiarativi: pre_exec, post_plan, pre_complete e memory_cmd. - Definisci un contratto uniforme per tutti gli hook: comando shell eseguito via tokio::process::Command con timeout, output cap, modalità observe/enforce e comportamento fail-open/fail-closed esplicito (exit code 0 = allow, non-zero = block in enforce). - Gli hook non configurati devono essere completamente silenziosi: nessun warning, health check o tentativo di connessione. 2) Rimozione integrazioni personali e pulizia: - Rimuovi dal core src/policy/harriet.rs, src/integrations/picot.rs, src/integrations/cato.rs e src/integrations/memory.rs, insieme ai relativi campi dedicati in config, al comando flow picot, al flag --picot e al workaround cato_noop in src/engine/mod.rs. - Mantieni src/integrations/version.rs (versioning generico di prodotto). - Rimuovi l'istruzione specifica Next.js 16 ('never use npx next lint...') da prompts/plan.md per mantenere flow stack-agnostic. - Rimuovi la cartella legacy/ se nessun file in src/ o tests/ la referenzia. 3) Migrazione e test: - Gestisci in modo chiaro le vecchie chiavi di config in flow config upgrade (o con errore parlante che indica come migrare a [hooks]) senza perdere le altre impostazioni utente. - Rimuovi i test specifici di harriet/picot/cato/ph e aggiungi test di integrazione per [hooks]: allow, deny/fail-closed, observe, timeout, output cap e assenza di hook configurati. 4) Verifica: - cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test.

Next task: done

## T1 — Add `HookConfig` and `HooksConfig` to config (fields per hook: `command`, `mode` = observe/enforce, `timeout_sec`, `max_output_bytes`, `fail_open`), wire `pub hooks: HooksConfig` into `Config` with `#[serde(default)]` defaults; keep existing `harriet`/`integrations` fields untouched for now (shim phase A). [2026-12-22 06:01:44]
- **Verify**: `cargo test --test config_test` passed (auto-verified by `flow`).

## T2 — Create `src/hooks.rs`: generic hook runner executing shell commands via `tokio::process::Command` honoring timeout, output cap, observe/enforce mode, fail-open/fail-closed (exit 0 = allow, non-zero = block in enforce), and a silent no-op path when a hook is unconfigured; add self-contained unit tests (tempdir mock scripts) covering allow, deny fail-closed, observe, timeout, output cap, and unconfigured-silence; register module in `src/lib.rs`. [2026-12-22 06:12:31]
- **Verify**: `cargo test --lib hooks` passed (auto-verified by `flow`).

## T3 — Migrate the engine (phase B, part 1): replace `memory_client`/`cato_gate`/`harriet_gate`/`publish_picot`/`on_picot` plumbing in `EngineOpts`/phase runners with the new hooks runner; invoke `post_plan` after plan creation and `pre_complete` before the complete phase; remove the `cato_noop` workaround in `src/engine/mod.rs`; keep passing `None` where runners still expect a harriet gate so the crate compiles. [2026-12-22 06:34:42]
- **Verify**: `cargo check --lib && cargo test --test engine_test` passed (auto-verified by `flow`).

## T4 — Migrate runners (phase B, part 2): drop `HarrietPolicyGate` parameters/uses from `run_step_verify` and step execution, wiring the `pre_exec` hook call at the point where the old harriet verify-gate ran instead. [2026-12-22 06:45:24]
- **Verify**: `cargo check --lib && cargo test --test native_runner_test` passed (auto-verified by `flow`).

## T5 — Migrate `src/main.rs` call sites (phase B, part 3): remove `CatoGate`/`MemoryClient`/`HarrietPolicyGate` imports and construction from engine opts, remove the `--picot` flag, the `flow picot` subcommand and its publish call paths, and invoke `pre_exec` hook where appropriate. [2026-12-22 06:49:49]
- **Verify**: `cargo check && cargo test --test cli_e2e_test` passed (auto-verified by `flow`).

## T6 — Clean `src/doctor.rs` (phase C prep): remove harriet binary check and picot HTTP health check so only core/versioning checks remain; unconfigured integrations must produce no health checks at all. [2026-12-22 06:51:31]
- **Verify**: `cargo check --bin flow` passed (auto-verified by `flow`).

## T7 — Remove shim config fields (phase C): delete `HarrietConfig` and `IntegrationsConfig` (`picot`/`memory`/`cato` sub-configs) from `src/config/mod.rs`; update `upgrade_global_config` so old TOML with `[harriet]`/`[integrations.*]` keys yields a clear actionable error (or a best-effort migration note) pointing users to `[hooks]`, preserving all other user settings. [2026-12-22 07:05:09]
- **Verify**: `cargo test --test config_test` passed (auto-verified by `flow`).

## T8 — Delete personal integration modules (phase C): remove `src/integrations/cato.rs`, `src/integrations/picot.rs`, `src/integrations/memory.rs`, `src/policy/harriet.rs`, their `mod` declarations in `src/integrations/mod.rs` and `src/policy/mod.rs`; keep `src/integrations/version.rs`. [2026-12-22 07:11:21]
- **Verify**: `cargo check` passed (auto-verified by `flow`).

## T9 — Remove legacy personal-integration tests and add hooks integration tests (phase C, test updates): delete `tests/harriet_policy_test.rs`, `tests/picot_test.rs`, `tests/memory_test.rs`, `tests/deploy_cato_test.rs`; strip harriet/cato/picot assertions from remaining tests (`tests/config_test.rs`, `tests/engine_test.rs`, `tests/cli_e2e_test.rs`) so they assert the new `[hooks]` behavior (allow, deny/fail-closed, observe, timeout, output cap, no-hooks-silence) instead. [2026-12-22 07:19:08]
- **Verify**: `cargo test --test config_test && cargo test --test cli_e2e_test` passed (auto-verified by `flow`).

## T10 — Prompt and legacy cleanup: remove the Next.js-16-specific instruction ("never use `npx next lint` which is removed in Next.js 16 — use `npm run lint`…") from `prompts/plan.md` to keep flow stack-agnostic; delete the `legacy/` folder (verified unreferenced by `src/` and `tests/`; only glob-rule strings like `legacy/**` remain, which are not references to the folder). [2026-12-22 07:20:02]
- **Verify**: `grep -rn "legacy/" src tests; ! grep -q "npx next lint" prompts/plan.md && test ! -d legacy` passed (auto-verified by `flow`).

## T1 — (Step A) Add new per-phase resolution API in `src/config/mod.rs`: `phase_runner_spec(profile, PhaseKind)`, `provider_for_phase(resolved, PhaseKind)`, `timeout_sec_for_phase`, `max_prompt_tokens_for_phase`, and `has_legacy_phase_runners(profile)` detection helper; keep old `used_provider`/`active_runner_specs`/fields intact as temporary shim delegating to the new API where behavior is unchanged [2026-12-22 08:10:50]
- **Verify**: `cargo check --all-targets` passed (auto-verified by `flow`).

## T2 — (Step B1) Migrate per-phase resolution call-sites in the engine: `src/engine/router.rs` uses `phase_runner_spec`/`provider_for_phase` for each of plan/step/triage/handoff/complete phases [2026-12-22 08:14:34]
- **Verify**: `cargo test --test router_test && cargo check --all-targets` passed (auto-verified by `flow`).

## T3 — (Step B2) Migrate remaining consumers to the per-phase API: `src/main.rs` (replace global `used_provider`/`provider_timeout_sec`/`provider_prompt_tokens` usages with phase-aware variants for the active phase), `src/doctor.rs`, `src/benchmark.rs` [2026-12-22 08:20:19]
- **Verify**: `cargo check --all-targets && cargo test --test cli_e2e_test` passed (auto-verified by `flow`).

## T4 — (Step C) Remove the 5 redundant `ProfileConfig` fields (`plan_runner`, `step_runner`, `triage_runner`, `handoff_runner`, `complete_runner`), `runner_for_phase` shim, and global `used_provider`/`active_runner_specs`; update struct literals/construction across migrated call-sites to the single-runner model [2026-12-22 08:43:02]
- **Verify**: `cargo check --all-targets` passed (auto-verified by `flow`).

## T5 — Update tests for the single-runner config model: fix compilation/assertions in `tests/config_test.rs`, `tests/router_test.rs`, `tests/cli_e2e_test.rs`, `tests/cli_adapter_test.rs` to the new `ProfileConfig` shape (no field-level test updates for behavior added later tasks) [2026-12-22 08:49:48]
- **Verify**: `cargo test --test config_test --test router_test --test cli_e2e_test --test cli_adapter_test` passed (auto-verified by `flow`).

## T6 — Implement `flow config upgrade` migration for legacy configs: extend `upgrade_global_config` (or add dedicated `config upgrade` path) to map old `*_runner` keys into per-phase workflow profile assignments, returning a clear error with instructions when a config cannot be migrated automatically [2026-12-22 09:10:00]
- **Verify**: `cargo test --test config_test && cargo run --quiet -- config upgrade --help` passed (auto-verified by `flow`).

## T7 — Fix `used_provider` semantics regression risk: ensure a provider configured only for `complete` (e.g. local) does not override `timeout_sec`/`max_prompt_tokens`/params of `plan`/`step` — per-phase isolation via the new API; add config-model unit test asserting isolation [2026-12-22 09:14:56]
- **Verify**: `cargo test --test config_test` passed (auto-verified by `flow`).

## T8 — Make `GenericCliAdapter::agy()` drop `--dangerously-skip-permissions` by default, gate it behind an explicit opt-in config flag (e.g. `allow_skip_permissions` on the adapter/provider config), and apply or transparently report unsupported adapter params (`max_turns`, `skills_dir`, `thinking`) instead of silently ignoring them [2026-12-22 09:27:34]
- **Verify**: `cargo check --all-targets && cargo test --test cli_adapter_test` passed (auto-verified by `flow`).

## T9 — Extend tests for multi-provider/multi-profile routing: add cases in `tests/config_test.rs` and `tests/router_test.rs` covering CLI > `.flow.toml` > global precedence (`--workflow`, `--profile`, `--plan-profile`, `--step-profile`), multiple providers across phases, and per-phase `timeout_sec`/`max_prompt_tokens` isolation [2026-12-22 09:53:09]
- **Verify**: `cargo test --test config_test --test router_test` passed (auto-verified by `flow`).

## T1 — Fix `apply_phase_profile_overrides` in `src/config/mod.rs` so that when `active_workflow` is `None`, passing `--plan-profile` and/or `--step-profile` materializes an implicit `WorkflowConfig` seeded with `active_profile_name` instead of overwriting `active_profile.runner` in place (preventing `--step-profile` from clobbering `--plan-profile` and keeping per-phase `provider_for_phase`/`timeout_sec_for_phase`/`max_prompt_tokens_for_phase` isolated). [2026-12-22 09:54:16]
- **Verify**: `cargo test --test config_test` passed (auto-verified by `flow`).

## T2 — Add unit tests in `tests/config_test.rs` covering (a) `upgrade_global_config` auto-migrating legacy `*_runner` keys in `[profiles.*]` into `[workflows.<name>]`, (b) `upgrade_global_config` failing with an actionable error and leaving the file untouched when a legacy `*_runner` spec cannot be mapped automatically, and (c) applying `--plan-profile` and `--step-profile` together when no workflow is active with isolated timeout/`max_prompt_tokens` per phase. [2026-12-22 09:54:35]
- **Verify**: `cargo test --test config_test` passed (auto-verified by `flow`).

## T3 — Add a unit test in `tests/router_test.rs` confirming that `--plan-profile` and `--step-profile` route `Plan` and `Step` independently (while keeping `Triage`/`Handoff`/`Complete` on the base profile) when no workflow is initially active, and run the existing `GenericCliAdapter` test suite to confirm opt-in `--dangerously-skip-permissions` and unsupported parameter reporting remain green. [2026-12-22 09:54:50]
- **Verify**: `cargo test --test router_test --test cli_adapter_test` passed (auto-verified by `flow`).

## T1 — Set `DEFAULT_RUNNER` to `"native:local"` and `ProviderConfig::default_local().base_url` to `"http://127.0.0.1:11434/v1"` in `src/config/mod.rs`, make `local-fast` explicitly use `runner: Some("native:local".to_string())`, append commented ready-to-use blocks in `setup_global_config` for Ollama, generic OpenAI-compatible endpoints, Codex, OpenCode, and `pi-dev`, update affected default-runner assertions in `tests/config_test.rs` and `tests/router_test.rs`, and add a test verifying a config created from scratch via `setup_global_config` works without `pi-dev` or `agy`. [2026-12-22 10:15:09]
- **Verify**: `cargo test --test config_test && cargo test --test router_test` passed (auto-verified by `flow`).

## T2 — Update `src/doctor.rs` to always check `git --version`, inspect only binaries (`pi`, `codex`, `opencode`, `agy`, `lens`, stripping `@model`) and `native:<name>` HTTP `/models` endpoints actually used by the active workflow/profile phases, never warn on unconfigured hooks or integrations, return clear actionable error messages with the exact command/action to fix each failure, and update/add unit tests in `src/doctor.rs` for `native:*` (reachable/unreachable, inactive provider skipped), CLI runners, `git`, and default `ProfileConfig`. [2026-12-22 10:15:59]
- **Verify**: `cargo test doctor` passed (auto-verified by `flow`).
