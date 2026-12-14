# PROGRESS

Current plan: `flow` v0.3.0 — Lean Async Local-AI Orchestrator, Git Branch Workflow & Agnostic Runners (see `PLAN.md`).

Next task: none (all tasks T1–T6 completed)

## T6 — Installazione, deploy e aggiornamento `parmenide`
- **Verify**: `make check` & `make install` OK on Mac and `platone` (`flow 0.3.0`), Gitea `origin/main` + `v0.3.0` pushed, `--thinking-token-budget 1024` added to `~/.splash/com.splash.serve.fast.plist` on `parmenide`.

## T5 — Versione `0.3.0`, `README.md` e `docs/MANUAL.md`
- **Verify**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (36/36 passed).

## T4 — Pipeline `complete` configurabile (`verify`, `commit`, `merge`, `push`, `deploy`, `health`)
- **Verify**: `cargo test --test deploy_cato_test`, `cargo test` (36/36 passed).

## T3 — Cablare branch, protocollo crash-safe, `step_thinking` e skip `HANDOFF` LLM in `engine`
- **Verify**: `cargo test --test engine_test`, `cargo test` (35/35 passed).

## T2 — Modulo Git workflow & crash-safe step commits
- **Verify**: `cargo test --test git_workflow_test`, `cargo test` (35/35 passed).

## T1 — Config lean, `agy` runner/profile, `step_thinking`, `GitConfig`/`CompleteConfig`
- **Verify**: `cargo test` (34/34 passed), `clippy` 0 warning.
