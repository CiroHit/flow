# `flow` User Manual

`flow` is a **single-binary Rust orchestrator (`CLI`)** designed to run local LLMs (OpenAI-compatible endpoints) or external coding agents (`pi`, `agy`, `codex`, `opencode`) asynchronously on isolated Git branches, with deterministic verification and deploy pipelines.

---

## 1. Prerequisites & Installation

### Requirements
- **Git** (repository with at least one commit)
- At least one configured coding runner:
  - **`pi`** (`pi-dev`) for local/fast step execution
  - **`agy`**, **`codex`**, or **`opencode`** CLI
  - Or a local OpenAI-compatible HTTP endpoint (e.g. `oMLX` / `ollama` / `vLLM`) via `native:<provider>`
- **Rust toolchain (`cargo`)** only if building from source

### Install from source
```bash
git clone https://github.com/gi4nks/flow.git
cd flow
make check && make install
flow --version
```

`make install` installs the release binary to `~/.local/bin/flow`.

---

## 2. Global Configuration (`~/.config/flow/config.toml`)

- **`flow setup`** creates `~/.config/flow/config.toml` (honoring `XDG_CONFIG_HOME` if set).
- **`flow setup --upgrade`** (or **`flow config upgrade`**) adds new default sections/fields without overwriting custom providers or profiles.

### Providers
Define OpenAI-compatible LLM endpoints under `[providers.<name>]`:

```toml
[providers.local]
type = "openai-compat"
base_url = "http://127.0.0.1:8002/v1"
model = "your-model-name"
api_key_env = "LOCAL_API_KEY"
context_window = 131072
max_prompt_tokens = 28000
max_tokens = 2048
reasoning_effort = "low"
timeout_sec = 0
```

### Profiles
Profiles select which runner handles each phase (`plan`, `step`, `triage`, `handoff`, `complete`), optional `model`, and context/step limits:

```toml
[profiles.local-fast]
plan_runner = "pi-dev"
step_runner = "pi-dev"
triage_runner = "native:local"
handoff_runner = "native:local"
complete_runner = "native:local"
max_skills_per_step = 3
max_files_per_step = 3
max_steps = 10
step_thinking = "minimal"

[profiles.agy]
model = "gemini-helium-medium" # passed via --model when invoking agy
plan_runner = "agy"
step_runner = "agy"
triage_runner = "agy"
handoff_runner = "agy"
complete_runner = "native:local"
max_skills_per_step = 6
max_files_per_step = 10
max_steps = 10
max_prompt_tokens = 100000
max_chars_per_file = 40000
step_thinking = "minimal"
```

When a profile sets `context_window` (e.g. `65536`, `131072`, `262144`) without explicit overrides, `flow` derives `max_prompt_tokens`, `max_files_per_step`, and `max_chars_per_file` automatically (anchored on `65K -> 16K/3/8K`, `131K -> 32K/6/16K`, `262K -> 65K/10/32K`, interpolated in between). Truncated files are focused around symbols named in the task rather than head+tail, the initial 120-file repository map ranks goal-named and source files before tests/docs/results, and the native runner emits turn events plus server-reported token usage (`in`, `cache`, `out`, `think`).

### Workflows (per-phase profile orchestration)
Workflows let you combine different profiles for planning vs execution — for example, planning with a large-context model (`agy`) and executing atomic steps with a fast local model (`local-fast`):

```toml
[workflows.local]
plan = "local-fast"
step = "local-fast"
triage = "local-fast"
handoff = "local-fast"
complete = "local-fast"

[workflows.hybrid]
plan = "agy"
step = "local-fast"
triage = "local-fast"
handoff = "local-fast"
complete = "local-fast"

[workflows.agy]
plan = "agy"
step = "agy"
triage = "agy"
handoff = "agy"
complete = "local-fast"
```

Select a workflow or override individual phases from the CLI:

```bash
flow --workflow hybrid "Implement feature X"
flow --plan-profile agy --step-profile local-fast "Implement feature X"
flow config show --profile agy
```

### Optional Integrations & Policy Gate
All sections below are optional and **disabled by default (opt-in)** so `flow` works out of the box without personal services:
- `[harriet]`: `enabled = false`, `mode = "enforce"` (when enabled, fail-closed if the `harriet` binary is missing).
- `[integrations.picot]`: `auto_publish_plan = false` (only used when `--picot` / `flow picot` is invoked or enabled).
- `[integrations.memory]`: `ph_enabled = false` (when enabled, degrades gracefully if offline).

```toml
[harriet]
enabled = false             # Default: false (mode = "enforce" | "observe")
binary = "harriet"
mode = "enforce"

[integrations.picot]
url = "http://localhost:3030"
auto_publish_plan = false   # Default: false

[integrations.memory]
ph_enabled = false          # Default: false (degrades gracefully if offline)
```

---

## 3. Project Configuration (`.flow.toml`)

**`flow init`** creates `.flow.toml` in the current repository:

```toml
project = "my-app"
profile = "local-fast"
pinned_skills = []

[verify]
gate = "npm run type-check && npm run lint && npm run test && npm run build"

[git]
remote = "origin"
branch = "main"
auto_branch = true
branch_prefix = "flow/"
auto_commit_step = true
step_no_verify = true
merge_strategy = "no-ff" # "no-ff" | "squash" | "ff-only"

[complete]
steps = ["verify", "archive", "commit", "merge", "push", "deploy", "health"]

[deploy]
# cmd = "./scripts/deploy.sh"
# health_url = "http://localhost:3000/api/health"
```

Tip: keep per-step `Verify:` commands fast and targeted (`npx vitest run <file> && npm run type-check`). Leave `lint`, the full test suite, and `build` to `[verify].gate` in `flow complete` (you can also run `type-check`, `lint`, and `test` in parallel inside `gate`).

---

## 4. Core Workflow (`PLAN -> STEP LOOP -> COMPLETE`)

1. **Git Branching**: `flow "<goal>"` creates `flow/<slug>-<date>` when `auto_branch = true`.
2. **`[1/3] PLAN`**: creates `PLAN.md` (focused micro-tasks, 1–3 files each) and initializes `PROGRESS.md` with a normalized single-line `## Goal` and `Next task:`.
3. **`[2/3] STEP LOOP`**: runs one micro-task per fresh context turn, verifies, updates `Next task:` in `PROGRESS.md`, and commits atomically (`feat(flow): <Tn> — <title>`) excluding `PLAN.md` and `PROGRESS.md`.
4. **`[3/3] COMPLETE`**: runs `[complete].steps` deterministically. If `verify` fails, `flow complete` aborts **before** touching `main`.

### Crash-Safe Recovery (`flow loop`)
- **Interrupted mid-step** (dirty tree, task still `[ ]`): `flow` warns and retries the pending task without committing partial work.
- **Interrupted after `[x]` before commit**: `flow` detects the missing commit in `git log` and reconciles it before moving on.

---

## 5. Commands Reference

| Command | Effect |
|---|---|
| `flow setup [--force \| --upgrade]` | Create or upgrade global `config.toml` |
| `flow init [--force]` | Create `.flow.toml` in current repository |
| `flow config show [--profile name]` | Print resolved configuration (global + project) |
| `flow config upgrade` | Add missing defaults to global `config.toml` without clobbering custom entries |
| `flow doctor` | Check dependencies, providers, and integrations |
| `flow craft "<idea>" [--profile name]` | 1-shot read-only Q&A to refine a rough idea into a `flow` goal |
| `flow "<goal>" [--workflow name \| --profile name] [--time-budget S] [--token-budget T]` | Branch `flow/*` → `PLAN` → `STEP LOOP` (auto-commit) |
| `flow loop [N] [--time-budget S] [--token-budget T]` / `--resume` | Resume existing `PLAN.md` with crash-safe recovery |
| `flow complete` | Run `[complete].steps` (`verify`, `archive`, `commit`, `merge`, `push`, `deploy`, `health`) |
| `flow archive [--keep]` | Archive `PLAN.md` + `PROGRESS.md` into `docs/specs/YYYY-MM-DD-<slug>.md` |
| `flow analyze "<query>" [--picot] [--out file.md] [--profile name]` | Read-only analysis (`read,grep,find,ls`) + ready-to-run `flow` commands |
| `flow history` | Show recent runs stored in SQLite (`~/.local/state/flow/runs.db`) |
| `flow benchmark schema` | Print the canonical `flow.benchmark.manifest/v1` JSON example |
| `flow benchmark manifest [--run-id ID] [--profile name] [--out file.json]` | Export a JSON benchmark manifest for a recorded run (defaults to latest run) |

### Optional Planning & Execution Guardrails (Language-Agnostic)

All keys are optional (`#[serde(default)]`) and keep existing `.flow.toml` files backwards-compatible:

- `max_turns_per_step = 25` — per-step turn cap (aligned with `NativeOpenAiRunner`). If exceeded, `flow` stops cleanly, logs a diagnostic note to `PROGRESS.md`, and triggers handoff without corrupting `PLAN.md`.
- `plan_gate_mode = "warn"` — `"warn"` (default) or `"block"`. Flags tasks that mix a signature/concurrency contract change (e.g. `sync -> async`), call-site migration, and test updates in one step.
- `[verify].error_profile = "auto"` — diagnostic extractor used on failed verify retries (`"auto"`, `"generic"`, `"cargo"`, `"ts"`, `"python"`, `"java"`): sends a short head + top 3 diagnostic lines + short tail instead of noisy logs.
