# `flow` User Manual (`pi-flow`)

`flow` is a **single-binary Rust orchestrator** (`CLI + TUI`) designed to run local LLMs (OpenAI-compatible endpoints) or external coding agents (`pi`, `agy`, `codex`, `opencode`) asynchronously on isolated Git branches, with deterministic verification and deploy pipelines.

---

## 1. Installation

```bash
git clone https://github.com/gi4nks/flow.git
cd flow
make check && make install
flow --version
```

`make install` installs the binary to `~/.local/bin/flow`.

---

## 2. Global and Project Configuration

- **`flow setup`** creates `~/.config/flow/config.toml` (honoring `XDG_CONFIG_HOME` if set) with default `[providers]`, `[profiles]`, `[harriet]`, and `[integrations]`.
- **`flow init`** creates `.flow.toml` in the current repository:

```toml
project = "my-app"
profile = "local-fast"   # or "agy", etc.
pinned_skills = []

[verify]
gate = "npm run type-check && npm run lint && npm run test"

[git]
remote = "origin"
branch = "main"
auto_branch = true
branch_prefix = "flow/"
auto_commit_step = true
merge_strategy = "no-ff" # "no-ff" | "squash" | "ff-only"

[complete]
steps = ["verify", "archive", "commit", "merge", "push", "deploy", "health"]

[deploy]
# cmd = "./scripts/deploy.sh"
# health_url = "http://localhost:3000/api/health"
```

---

## 3. Core Workflow (`PLAN -> STEP LOOP -> COMPLETE`)

1. **Git Branching**: `flow "<goal>"` creates `flow/<slug>-<date>` when `auto_branch = true`.
2. **`[1/3] PLAN`**: creates `PLAN.md` (3–8 micro-tasks) and `PROGRESS.md`.
3. **`[2/3] STEP LOOP`**: runs one micro-task per fresh context turn, verifies, and commits atomically (`feat(flow): <Tn> — <title>`) excluding `PLAN.md` and `PROGRESS.md`.
4. **`[3/3] COMPLETE`**: runs `[complete].steps` deterministically. If `verify` fails, `flow complete` aborts **before** touching `main`.

### Crash-Safe Recovery (`flow loop`)
- **Interrupted mid-step** (dirty tree, task still `[ ]`): `flow` warns and retries the pending task without committing partial work.
- **Interrupted after `[x]` before commit**: `flow` detects the missing commit in `git log` and reconciles it before moving on.

---

## 4. Commands Reference

| Command | Effect |
|---|---|
| `flow setup [--force]` | Create global `config.toml` |
| `flow init [--force]` | Create `.flow.toml` in current repository |
| `flow config show` | Print resolved configuration (global + project) |
| `flow doctor` | Check `pi`, `harriet`, LLM providers, and integrations |
| `flow craft "<idea>" [--profile name]` | 1-shot read-only Q&A to refine a rough idea into a `flow` goal |
| `flow "<goal>" [--profile name]` | Branch `flow/*` → `PLAN` → `STEP LOOP` (auto-commit) |
| `flow loop [N]` / `--resume` | Resume existing `PLAN.md` with crash-safe recovery |
| `flow complete` | Run `[complete].steps` (`verify`, `archive`, `commit`, `merge`, `push`, `deploy`, `health`) |
| `flow archive [--keep]` | Archive `PLAN.md` + `PROGRESS.md` into `docs/specs/YYYY-MM-DD-<slug>.md` |
| `flow analyze "<query>" [--picot] [--out file.md] [--profile name]` | Read-only analysis (`read,grep,find,ls`) + ready-to-run `flow` commands |
| `flow history` | Show recent runs stored in SQLite (`~/.local/state/flow/runs.db`) |
| `flow tui` | Launch interactive terminal UI |
