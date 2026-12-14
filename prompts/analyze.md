Read-only analysis mode. Do NOT modify any file, do NOT create `PLAN.md` or `PROGRESS.md`, and do NOT run destructive commands.

User request:
$@

Procedure:
1. Inspect the project structure (`ls`/`find`) and locate the relevant modules (`grep`), then `read` only the specific files or line ranges needed.
2. Produce a clear, structured Markdown report with exact file paths and concrete observations (no speculation about unread code):
   - **Panoramica & Punti di Forza**: what is well-architected or notable.
   - **Criticità, Bug & Debiti Tecnici**: real issues, edge cases, or inconsistencies found (citing file paths and line numbers).
   - **Opportunità di Miglioramento**: high-value simplifications or enhancements.
   - **Prossimi Comandi `flow` Pronti**: 1–3 concrete `flow "<obiettivo>"` commands ready to run to address the top findings.
