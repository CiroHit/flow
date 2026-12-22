# Changelog

All notable changes to `pi-flow` are documented in this file using [Semantic Versioning](https://semver.org/).

## [1.0.2] - 2026-12-22

- Release v1.0.2

## [1.0.1] - 2026-12-22

- Release v1.0.1

## [1.0.0] - 2026-12-22

First stable release of `flow` (`pi-flow`).

* **Out-of-the-box configuration** (ADR 010): simplified `[providers.*]`, single-runner `[profiles.*]` (`runner`, `allow_skip_permissions`), `[workflows.*]` per-phase routing, and generic `[hooks]` (ADR 009) replacing hardcoded personal integrations.
* **Safe execution & contracts** (ADR 011, 012): typed `ToolAccess` (`Full | ReadOnly`) contract across runners, engine-owned `RunControlState`, bounded async `run_cmd_bounded` for verify/deploy gates, symlink-escape protection, and exact `PLAN.md` task ticking.
* **Language-agnostic guardrails**: `max_turns_per_step`, `plan_gate_mode` (`warn`/`block`), compact multi-language `verify_extract` (`auto`, `generic`, `cargo`, `ts`, `python`, `java`), and static prompt prefix caching.
* **CLI & docs**: refactored `src/main.rs` and `src/engine/mod.rs` (`plan_io` extracted), removed legacy positional routing, added full regression tests, rewrote `README.md` and `docs/manual.md`, and synchronized `CONTEXT.md` + ADRs 001–012.

## [0.21.0] - 2026-12-22

- Release v0.21.0

## [0.20.0] - 2026-12-21

- Release v0.20.0

## [0.19.2] - 2026-12-21

* chore(release): publish opt-in defaults for `[harriet]` and `[integrations.memory]` and updated manual

## [0.19.1] - 2026-12-21

* fix(config): make `[harriet]` and `[integrations.memory]` opt-in (`enabled = false`, `ph_enabled = false`) by default for out-of-the-box external use
* docs(manual): add Optional Integrations & Policy Gate section documenting opt-in defaults

## [0.19.0] - 2026-12-21

* feat(plan,engine,config): add language-agnostic planning & execution guardrails (`max_turns_per_step`, `plan_gate_mode`, `[verify].error_profile`)
* feat(engine): add `verify_extract` compact multi-language error extractor (`auto`, `generic`, `cargo`, `ts`, `python`, `java`)
* feat(config): include commented guardrail defaults in `flow init` and `flow setup` templates; align `NativeOpenAiRunner::max_tool_turns` to 25

## [0.18.0] - 2026-12-21

- Release v0.18.0

## [0.17.1] - 2026-12-20

* fix(cli): sync `resolved.project.workflow` in `apply_workflow_override` so startup header reflects `--workflow` overrides

## [0.17.0] - 2026-12-20

* feat(benchmark,store): persist generation/budget parameters and `repair_iterations` in `RunStore` and surface them in `BenchmarkManifest::from_run`
* feat(engine,cli): add `--time-budget <SECONDS>` and `--token-budget <TOKENS>` enforcement to `flow` and `flow loop`
* feat(prompts): keep deterministic static prefix before variable task/error sections for KV/prompt caching
* test(benchmark): add integration tests for `BenchmarkManifest::from_run` with a real SQLite `RunStore`

## [0.16.1] - 2026-12-20

- Release v0.16.1

## [Unreleased]

## [0.16.0] (2026-12-20)

* feat(benchmark): add `flow.benchmark.manifest/v1` schema, `RunStore::list_phases`, and `flow benchmark schema|manifest` subcommands

## [0.15.3] (2026-12-20)

* 595d761 feat(runners,store): add UsageAdapter pattern for pi-dev/CLI/OpenAI and persist phase tokens


## [0.15.2] (2026-12-19)

* ea96ede fix(store): record phase start/end for runs so flow history shows phase metrics


## [0.15.1] (2026-12-19)

* ad6a60c feat(store): persist per-phase token usage columns and surface totals in flow history


## [0.15.0] (2026-12-19)

* c314b5e feat(context,native): dynamic context budget, symbol-focused truncation, ranked file map, and turn/usage telemetry


## [0.14.3] (2026-12-19)

* 21a6169 feat(ui): print compact startup header on all commands (goal, loop, complete, analyze)


## [0.14.2] (2026-12-19)

* 91be155 feat(ui): print compact single-line version/mode/project header on startup


## [0.14.1] (2026-12-19)

* fa86964 fix(ui): compact banner rule and turn timestamp for mobile terminals


## [0.14.0] (2026-12-19)

* beda0e6 feat: add complete verify auto-repair, context sync prompt, and history phase metrics


## [0.13.3] (2026-12-19)

* 17d682a fix(plan): preserve || and | operators inside task titles


## [0.13.2] (2026-12-19)

* 96d672e fix(plan): include existing tests asserting on modified return values/errors


## [0.13.1] (2026-12-19)

* 2c471da feat(context): add ADR template support with Date and Scope sections


## [0.13.0] (2026-12-19)

* 545876a feat(context): add generic context layer with CONTEXT.md, ADRs, glob rules, and CLI
* 1ed0a76 docs: refer to project as flow instead of pi-flow


## [0.12.4] (2026-12-18)

* 5a1c065 docs: update manual with workflows/profiles and add GitHub release workflow


## [0.12.3] (2026-12-18)

* e1a16ec fix(progress): update Next task line after step completion and drop TUI from README


## [0.12.2] (2026-12-18)

* 6f28bb3 perf(plan): avoid duplicate final verify task and normalize PROGRESS.md goal
* 641de46 fix(plan): parse multiline wrapped task lines with Files and Verify
* fee55cb chore(release): v0.12.1
* dbb17c5 fix(engine): retry /plan once when PLAN.md is not written on first attempt
* aebcd12 chore(release): v0.12.0
* d42ce97 feat(workflows): add WorkflowConfig per-phase profile orchestration and --workflow CLI
* 2b14586 chore(release): v0.11.3
* 4646221 feat(config): add flow setup --upgrade and flow config upgrade/show --profile
* 5b62489 chore(release): v0.11.2
* 26be5f5 feat(cli): add --plan-profile and --step-profile overrides
* 8b880fd chore(release): v0.11.1
* 4475929 feat(profiles): support per-profile model and runner@model for pi-dev, agy, and opencode
* 3909b32 chore(release): v0.11.0
* 93be899 feat(profiles): make prompt budget, file-per-step limit, and plan granularity profile-driven
* 4a1413d chore(release): v0.10.6
* d9222b2 fix(engine): always run Verify command even when task requires no file edits
* e423a84 chore(release): v0.10.5
* 173476a fix(engine): retry up to 2x on Verify or no-op step and clarify truncated file headers
* 1a755d0 chore(release): v0.10.4
* 28b96b2 fix(engine): log Verify output, retry once with feedback, and avoid next lint
* 18e4ee1 chore(release): v0.10.3
* 920ac0a fix(agy): use --dangerously-skip-permissions in headless agy adapter
* 9ba0528 chore(release): v0.10.2
* 2ee0480 feat(cli): support --profile override on flow, loop, and complete
* ba69263 chore(release): v0.10.1
* a0ab74e fix(version): prioritize feat/minor over docs/patch signals in auto bump
* 1c3f553 chore(release): v0.10.0
* c90434f feat(version): add optional SemVer bump step and --bump flag to flow complete
* 8263968 chore(release): v0.9.3
* 61bf522 refactor(ui): remove unused ratatui TUI and crossterm dependencies
* 7c510b7 chore(release): v0.9.2
* b0cf72c feat(spec): use daily sequential numbering YYYY-MM-DD-01-<slug>.md for archived specs
* d807a52 chore(release): v0.9.1
* 0a2b656 feat(packer,plan): pre-pack inline file refs and enforce task-level type-check in plan prompt
* 9f6d7d5 chore(release): v0.9.0
* 39658ca feat(engine): add deterministic Plan Gate and line-ref support in context packer
* 96afe0f chore(release): v0.8.3
* 36790e1 fix(engine): make step auto-commits non-fatal with --no-verify and log run_failed events
* ad3d876 chore(release): v0.8.2
* 82ed1b5 fix(plan): ignore unquoted prose Verify lines and enforce backticked commands
* a79b87d chore(release): v0.8.1
* 76c161e refactor(memory): remove sapiens integration
* 4f3c5e9 chore(release): v0.8.0
* 29a02ea feat(spec): add flow archive command and archive step to complete pipeline
* 1744586 chore(release): v0.7.1
* 7799380 fix(plan,engine): handle verify-only tasks and backtick Verify commands
* 4519635 chore(release): v0.7.0
* 0fcba64 perf(engine): skip redundant double-verify and align PLAN/Step toolset for KV cache
* c65e852 chore(release): v0.6.1
* 23357e2 perf(plan,packer): inject repo file map, auto-init PROGRESS.md, and label complete snippets
* 18c4ba8 chore(release): v0.6.0
* 6db7d9b perf(engine): automate step bookkeeping, cap preloaded file snippets, and add turn telemetry
* 238d41b docs: point repository URLs to github.com/gi4nks/flow
* 2087a61 fix(config): use ~/.config/flow on macOS and Linux consistently
* cd4c5e1 chore(oss): sanitize local defaults, add MIT license, English docs, and GitHub CI
* 5d76db2 chore(release): v0.5.0
* 1c7d1e7 feat(ui): colorize and format PLAN task lists and Next lines
* 0923c69 chore(release): v0.4.0
* 1fde327 feat(ui): format and colorize streamed LLM Markdown output
* 8fefbd4 chore(ui): standardize English output and structured phase delimiters
* de191c2 feat: add interactive 1-shot flow craft command
* cfdeb28 fix(complete): run declarative pipeline when git.remote is set and guard push on git repo
* badbd0e feat(picot): render Markdown analysis reports to safe HTML
* d6c684e feat: add read-only flow analyze command with PicoT and --out support
* 2cdcaa0 fix(memory): skip sapiens requests when sapiens_url is empty
* d4d344b fix(git): use git add -A + reset for PLAN/PROGRESS so gitignored files do not fail


## [0.12.1] (2026-12-18)

* dbb17c5 fix(engine): retry /plan once when PLAN.md is not written on first attempt


## [0.12.0] (2026-12-18)

* d42ce97 feat(workflows): add WorkflowConfig per-phase profile orchestration and --workflow CLI


## [0.11.3] (2026-12-18)

* 4646221 feat(config): add flow setup --upgrade and flow config upgrade/show --profile


## [0.11.2] (2026-12-18)

* 26be5f5 feat(cli): add --plan-profile and --step-profile overrides


## [0.11.1] (2026-12-18)

* 4475929 feat(profiles): support per-profile model and runner@model for pi-dev, agy, and opencode


## [0.11.0] (2026-12-18)

* 93be899 feat(profiles): make prompt budget, file-per-step limit, and plan granularity profile-driven


## [0.10.6] (2026-12-17)

* d9222b2 fix(engine): always run Verify command even when task requires no file edits


## [0.10.5] (2026-12-17)

* 173476a fix(engine): retry up to 2x on Verify or no-op step and clarify truncated file headers


## [0.10.4] (2026-12-17)

* 28b96b2 fix(engine): log Verify output, retry once with feedback, and avoid next lint


## [0.10.3] (2026-12-17)

* 920ac0a fix(agy): use --dangerously-skip-permissions in headless agy adapter


## [0.10.2] (2026-12-17)

* 2ee0480 feat(cli): support --profile override on flow, loop, and complete


## [0.10.1] (2026-12-17)

* a0ab74e fix(version): prioritize feat/minor over docs/patch signals in auto bump


## [0.10.0] (2026-12-17)

* c90434f feat(version): add optional SemVer bump step and --bump flag to flow complete


## [0.9.3] (2026-12-17)

* 61bf522 refactor(ui): remove unused ratatui TUI and crossterm dependencies


## [0.9.2] (2026-12-17)

* b0cf72c feat(spec): use daily sequential numbering YYYY-MM-DD-01-<slug>.md for archived specs


## [0.9.1] (2026-12-17)

* 0a2b656 feat(packer,plan): pre-pack inline file refs and enforce task-level type-check in plan prompt


## [0.9.0] (2026-12-17)

* 39658ca feat(engine): add deterministic Plan Gate and line-ref support in context packer


## [0.8.3] (2026-12-16)

* 36790e1 fix(engine): make step auto-commits non-fatal with --no-verify and log run_failed events


## [0.8.2] (2026-12-16)

* 82ed1b5 fix(plan): ignore unquoted prose Verify lines and enforce backticked commands


## [0.8.1] (2026-12-16)

* 76c161e refactor(memory): remove sapiens integration


## [0.8.0] (2026-12-15)

* 29a02ea feat(spec): add flow archive command and archive step to complete pipeline


## [0.7.1] (2026-12-15)

* 7799380 fix(plan,engine): handle verify-only tasks and backtick Verify commands


## [0.7.0] (2026-12-15)

* 0fcba64 perf(engine): skip redundant double-verify and align PLAN/Step toolset for KV cache


## [0.6.1] (2026-12-15)

* 23357e2 perf(plan,packer): inject repo file map, auto-init PROGRESS.md, and label complete snippets


## [0.6.0] (2026-12-15)

* 6db7d9b perf(engine): automate step bookkeeping, cap preloaded file snippets, and add turn telemetry
* 238d41b docs: point repository URLs to github.com/gi4nks/flow
* 2087a61 fix(config): use ~/.config/flow on macOS and Linux consistently
* cd4c5e1 chore(oss): sanitize local defaults, add MIT license, English docs, and GitHub CI


## [0.5.0] (2026-12-14)

* 1c7d1e7 feat(ui): colorize and format PLAN task lists and Next lines


## [0.4.0] (2026-12-14)

* 1fde327 feat(ui): format and colorize streamed LLM Markdown output
* 8fefbd4 chore(ui): standardize English output and structured phase delimiters
* de191c2 feat: add interactive 1-shot flow craft command
* cfdeb28 fix(complete): run declarative pipeline when git.remote is set and guard push on git repo
* badbd0e feat(picot): render Markdown analysis reports to safe HTML
* d6c684e feat: add read-only flow analyze command with PicoT and --out support
* 2cdcaa0 fix(memory): skip sapiens requests when sapiens_url is empty
* d4d344b fix(git): use git add -A + reset for PLAN/PROGRESS so gitignored files do not fail


## [0.2.0] (2026-12-13)

- **Rust Orchestrator & Daemon (`pi-flowd`)**: Single binary replacing Bash v1 scripts (preserved in `legacy/`).
- **Hierarchical TOML Config**: `~/.config/pi-flow/config.toml` + `.pi-flow.toml` with strict `deny_unknown_fields`, `pi-flow init`, `pi-flow config show`, `pi-flow doctor`.
- **Hybrid Execution & Context Diet**: `PiDevAdapter` (NDJSON + isolated `--no-skills --skill`), `NativeOpenAiRunner` (5 safe tools), `GenericCliAdapter` (`opencode`, `codex`, `lens`), `SkillSelector` (1–3 skills), `ContextPacker` (token budget).
- **Harriet & Ecosystem**: `HarrietPolicyGate` (`enforce`/`observe`), native PicoT publisher with SHA-256 verification, `ph`/Sapiens memory integration, `CatoGate`, Git/Deploy pipeline.
- **Daemon & Web UI**: `axum` HTTP/SSE + SQLite WAL `RunStore`, `status`/`attach`/`approve`/`cancel`, lightweight dashboard at `/`, `systemd`/`launchd` service files.

## [0.1.0] (2026-12-13)

- **Bash/Node v1 Baseline**: `bin/pi-flow`, `bin/pi-loop`, `bin/plan-to-picot.mjs`, `install.sh`, and `prompts/{plan,step,handoff,complete}.md` (preserved in `legacy/` and tagged `v0.1.0`).
