Complete the current project cycle: verify, commit (if needed), push, and deploy.

1. Inspect `git status` and `git branch -vv` and `git remote -v`.
2. If there are uncommitted changes (excluding gitignored files):
   - Run the project's verification gate (check `AGENTS.md` / `package.json` scripts, e.g. `npm run type-check && npm run lint && npm run test`). Stop and report if checks fail.
   - Stage and commit with a clear Conventional Commit message.
3. Push the current branch to its upstream / configured remote(s) (`git push`).
4. Check if the project has a deploy script or target (`./deploy.sh`, or `deploy` target in `Makefile` / `AGENTS.md`):
   - If present, run it and verify the service is healthy after deploy.
   - If no deploy script exists in this repo, state "No deploy target configured; skipped deploy."
5. Append a short entry to `PROGRESS.md` (if present) recording commit hash, push status, and deploy status.
