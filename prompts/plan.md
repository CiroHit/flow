Read only the files strictly necessary to understand the context of this requirement: $@

Use the `Repository Files` list provided below instead of running exploratory `ls`/`find` commands.
DO NOT modify any application code or configuration files during this step.
When a task modifies return values or error messages of existing functions/actions, include the existing test files that assert on them in `Verify:`.
NEVER combine a public signature / concurrency / contract change (e.g. `sync` -> `async`/Promise/CompletableFuture, changing an `interface`/`trait`/`protocol`/function signature), call-site migration, and test updates in the same task. Split them using the 3-step pattern: (A) add the new API/wrapper keeping a temporary adapter/shim if needed, (B) migrate call-sites one module at a time, (C) remove the shim and update tests.
Do NOT mark temporary shims with `#[deprecated]` / `@deprecated`, and do NOT put whole-repo strict lints (`clippy --all-targets -- -D warnings`, `make check`) in per-task `Verify:` commands — leave global lint/format/full-suite checks to `flow complete`.
Create or update ONLY `PLAN.md` (do NOT create or edit `PROGRESS.md`; `flow` initializes it automatically) using this exact structure:
1. `## Goal` (concise description of the expected outcome).
2. `## Non-Negotiable Constraints` (include project constraints and surgical `edit` preference).
3. `## Micro-Tasks (1 Task = 1 Clean Session)`: bullet list `- [ ] **T1**: ... | Files: ... | Verify: \`<shell command>\`` where each task touches at most 1-{{MAX_FILES_PER_STEP}} files, has a fast targeted executable shell command wrapped in backticks (e.g. `` `npx vitest run tests/foo.test.ts && npm run type-check` `` for TS/JS or `` `cargo test <mod>` `` for Rust — include fast type-check on the task itself when writing/editing typed files, never use `npx next lint` which is removed in Next.js 16 — use `npm run lint` or `npx eslint <file>` instead, never prose descriptions, leaving `lint` and the full suite/build to `flow complete` — do NOT add a separate final verification-only task), and {{PLAN_GRANULARITY}}.

Stop once `PLAN.md` is written.
