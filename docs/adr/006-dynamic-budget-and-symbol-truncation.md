# ADR 006: Dynamic context budget from `context_window`, symbol-focused truncation, and relevance-ranked file map

- **Status**: accepted
- **Date**: 2026-12-20

## Context
The ADR 005 context layer caps project knowledge, but per-step *coding* context still
needs its own sizing. Models arrive with wildly different context windows (32K to
256K+), and a prompt that fits one model silently truncates another. Naive truncation
(head-and-tail slicing) also destroys the parts of a file that actually matter: the
symbols named in the task. Meanwhile, packing arbitrary file lists burns budget on
docs and fixtures while the source files the step needs get dropped.

## Decision
Make per-step context sizing a pure function of the model's `context_window` and
prioritize packing by task relevance:

1. **Tiered budget curve (`src/context/budget.rs`)** — `ContextBudget::for_window`
   maps a context window to three dials: `max_prompt_tokens`, `max_files_per_step`,
   `max_chars_per_file`. The curve is anchored on three tiers — 65,536 → (16,000, 3,
   8,000), 131,072 → (32,000, 6, 16,000), 262,144 → (65,000, 10, 32,000) — and
   interpolated linearly between them. Windows above the outer tier are clamped to it;
   windows below the first tier scale proportionally with floors (4,000 prompt tokens,
   2 files/step, 4,000 chars/file) so tiny-window models still get a usable prompt.
   A monotonicity test guards the curve across the whole range. The values are explicit
   starting points to be validated with measurements, not constants of nature.

2. **Symbol-focused truncation (`src/context/packer.rs`)** — the packer estimates
   tokens with `estimate_tokens` (chars / 3.5) and fills remaining budget greedily
   before each file. When a file exceeds `max_chars_per_file`, `slice_for_task` first
   tries to extract `extract_focus_terms` (identifiers parsed from the task line),
   searches for their occurrences, and keeps the hit lines plus ±context windows,
   stitching gaps with an explicit `[... N lines omitted ...]` marker. Only when no
   focus symbol matches does it fall back to `slice_to_char_budget` (head/tail with a
   truncation marker). Budget exhaustion emits warnings instead of silent overflow.

3. **Relevance-ranked file map (`rank_repo_files` in `src/context/packer.rs`)** —
   candidate files are ordered so the most useful ones surface first within the
   per-step file cap: (0) files named in the goal, (1) source code (rs/ts/js/py/go/…),
   (2) tests, (3) everything else, (4) low-value directories (`docs/`, `results/`,
   `vendor/`, `node_modules/`, `target/`, …). Generic stems (`index`, `main`, `test`,
   …) never earn the goal-match boost.

## Consequences
- Positive: one code path scales prompts from 8K to 1M-token models; no per-model
  prompt files or hand-tuned per-run token limits.
- Positive: truncated files keep the symbols the task actually references, so the
  agent sees definitions/signatures instead of random head/tail lines.
- Positive: warnings make budget contention observable in logs rather than silent.
- Negative: token estimation is heuristic (chars/3.5), so budgets are approximate;
  tier values may need retuning once real measurements exist.
- Invariant: every packed file obeys `max_files_per_step` and `max_chars_per_file`,
  and the assembled prompt never exceeds `max_prompt_tokens` without an explicit
  warning; unsafe paths (`..`, absolute) are always skipped.

## Scope / Files
- `src/context/budget.rs` (`ContextBudget`, tier table, lerp, floors, unit tests)
- `src/context/packer.rs` (`PackRequest`, `estimate_tokens`, `slice_for_task`,
  focus-term extraction, `rank_repo_files`, `slice_to_char_budget`)
- `tests/packer_test.rs` (budget enforcement, symbol-focused vs fallback
  truncation, file ranking)
