Read only the files strictly necessary to understand the context of this requirement: $@

DO NOT modify any application code or configuration files during this step.
Create or update `PLAN.md` using this exact structure:
1. `## Goal` (concise description of the expected outcome).
2. `## Non-Negotiable Constraints` (include project constraints and surgical `edit` preference).
3. `## Micro-Tasks (1 Task = 1 Clean Session)`: bullet list `- [ ] **T1**: ... | Files: ... | Verify: ...` where each task touches at most 1-3 files, has an executable verification command (test, build, typecheck, or targeted check), and fits within a single lean session.

Also initialize `PROGRESS.md` (if missing or starting a new plan) setting `Next task: T1`.
Stop once planning is complete.
