Read-only analysis mode. Do NOT modify any file, do NOT create `PLAN.md` or `PROGRESS.md`, and do NOT run destructive commands.

User request:
$@

Procedure:
1. Inspect the project structure (`ls`/`find`) and locate the relevant modules (`grep`), then `read` only the specific files or line ranges needed.
2. Produce a clear, structured Markdown report in English with exact file paths and concrete observations (no speculation about unread code):
   - **Overview & Strengths**: what is well-architected or notable.
   - **Issues, Bugs & Technical Debt**: real issues, edge cases, or inconsistencies found (citing file paths and line numbers).
   - **Improvement Opportunities**: high-value simplifications or enhancements.
   - **Ready-to-Run `flow` Commands**: 1–3 concrete `flow "<goal>"` commands ready to run to address the top findings.
