Execute ONLY the current task (`- [ ]`) shown in `Active Task` below. Do not start subsequent tasks.

Required procedure:
1. Use the `Active Task`, `PROGRESS.md (recent)`, and pre-loaded `File:` sections already provided below — do NOT re-read `PLAN.md` or `PROGRESS.md`, and only call `read` on a target file if it is missing or marked truncated.
2. Apply the required code/test changes using surgical `edit_file` (or `edit`) calls rather than rewriting whole files with `write_file`; use `write_file` only for brand-new files.
3. Run the task's `Verify` command once and confirm it passes.
4. Do NOT edit `PLAN.md` or `PROGRESS.md` manually unless `Verify` is missing — `flow` verifies and updates them automatically when your changes pass.
5. Stop immediately and return a 2–3 line summary of modified files and verification outcome.
