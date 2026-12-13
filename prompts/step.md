Read `PLAN.md` and `PROGRESS.md` to determine the exact current state.
Execute ONLY the first uncompleted task (`- [ ]`) in `PLAN.md`. Do not start subsequent tasks.

Required procedure:
1. Read only the files listed for that task (or targeted sections/searches if a file is large).
2. Apply the required changes using surgical `edit` calls.
3. Run the verification command specified in the task (test, build, typecheck, or check) and verify the result.
4. Update `PLAN.md` by changing `- [ ]` to `- [x]` for the completed task.
5. Append a concise entry to `PROGRESS.md` containing:
   - Task (`Tx`) and verification outcome
   - Modified files
   - Key technical choices / non-obvious details
   - Next task listed in `PLAN.md`
6. Stop and provide a short summary. Do not begin the next task in the same session.
