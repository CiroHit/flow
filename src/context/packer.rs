use std::fs;
use std::path::Path;

use crate::engine::plan::PlanTask;

#[derive(Debug, Clone)]
pub struct PackRequest<'a> {
    pub base_prompt: &'a str,
    pub repo_dir: &'a Path,
    pub task: Option<&'a PlanTask>,
    pub progress_tail_lines: usize,
    pub max_prompt_tokens: usize,
    pub max_files_per_step: usize,
    pub max_chars_per_file: Option<usize>,
    pub extra_context: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedContext {
    pub prompt: String,
    pub estimated_tokens: usize,
    pub warnings: Vec<String>,
}

pub fn estimate_tokens(text: &str) -> usize {
    let chars = text.chars().count();
    if chars == 0 {
        0
    } else {
        ((chars as f64) / 3.5).ceil() as usize
    }
}

const MAX_CHARS_PER_FILE: usize = 8_000;

pub fn pack_context(req: &PackRequest<'_>) -> PackedContext {
    let mut warnings = Vec::new();
    let mut sections = Vec::new();
    sections.push(req.base_prompt.trim_end().to_string());

    if let Some(task) = req.task {
        sections.push(format!("## Active Task\n{}", task.raw_line.trim()));
        if task.files.len() > req.max_files_per_step {
            warnings.push(format!(
                "task references {} files, exceeding max_files_per_step ({})",
                task.files.len(),
                req.max_files_per_step
            ));
        }
    }

    let progress_path = req.repo_dir.join("PROGRESS.md");
    if progress_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&progress_path) {
            let lines: Vec<&str> = raw.lines().collect();
            let start = lines.len().saturating_sub(req.progress_tail_lines);
            let tail = lines[start..].join("\n");
            if !tail.trim().is_empty() {
                sections.push(format!("## PROGRESS.md (recent)\n{tail}"));
            }
        }
    }

    if let Some(extra) = req.extra_context {
        if !extra.trim().is_empty() {
            sections.push(extra.trim().to_string());
        }
    }

    let mut assembled = sections.join("\n\n");

    if let Some(task) = req.task {
        let mut candidate_files: Vec<String> = task.files.clone();
        for extra_ref in extract_inline_file_refs(&task.raw_line) {
            if !candidate_files
                .iter()
                .any(|existing| existing == &extra_ref)
            {
                candidate_files.push(extra_ref);
            }
        }
        let mut packed_count = 0usize;
        let limit = req.max_files_per_step.max(1);
        for raw_rel in &candidate_files {
            if packed_count >= limit {
                break;
            }
            let rel = strip_line_ref(raw_rel);
            if rel.contains("..") || Path::new(rel).is_absolute() {
                warnings.push(format!("skipped unsafe file path: {raw_rel}"));
                continue;
            }
            let full = req.repo_dir.join(rel);
            if !full.is_file() {
                continue;
            }
            let Ok(content) = fs::read_to_string(&full) else {
                continue;
            };
            let current_tokens = estimate_tokens(&assembled);
            if current_tokens >= req.max_prompt_tokens {
                warnings.push(format!("token budget reached before packing {rel}"));
                break;
            }
            let remaining_tokens = req.max_prompt_tokens.saturating_sub(current_tokens + 35);
            let char_cap = req.max_chars_per_file.unwrap_or(MAX_CHARS_PER_FILE);
            let max_chars = ((remaining_tokens as f64 * 3.5) as usize).min(char_cap);
            if max_chars < 80 {
                warnings.push(format!("insufficient remaining budget for {rel}"));
                break;
            }
            let (slice, truncated) = slice_to_char_budget(&content, max_chars);
            let total_lines = content.lines().count().max(1);
            let header = if truncated {
                let shown_lines = slice.lines().count().max(1);
                format!(
                    "## File: {rel} (truncated {shown_lines}/{total_lines}L — use read for rest)"
                )
            } else {
                format!("## File: {rel} (complete, {total_lines} lines — do not re-read)")
            };
            assembled.push_str(&format!("\n\n{header}\n```\n{slice}\n```"));
            packed_count += 1;
        }
    }

    let estimated_tokens = estimate_tokens(&assembled);
    PackedContext {
        prompt: assembled,
        estimated_tokens,
        warnings,
    }
}

fn extract_inline_file_refs(raw_line: &str) -> Vec<String> {
    let body = raw_line.split("| Files:").next().unwrap_or(raw_line);
    let mut refs = Vec::new();
    for segment in body.split('`').skip(1).step_by(2) {
        let token = segment.trim();
        if token.contains('/')
            && !token.contains(' ')
            && !token.starts_with("http")
            && !refs.iter().any(|r| r == token)
        {
            refs.push(token.to_string());
        }
    }
    refs
}

fn strip_line_ref(raw: &str) -> &str {
    let base = raw.split('#').next().unwrap_or(raw);
    if let Some((head, tail)) = base.rsplit_once(':') {
        let is_line_spec = !tail.is_empty()
            && tail
                .chars()
                .all(|c| c.is_ascii_digit() || c == '-' || c == ',');
        if is_line_spec && !head.is_empty() {
            return head;
        }
    }
    base
}

fn slice_to_char_budget(content: &str, max_chars: usize) -> (String, bool) {
    let total = content.chars().count();
    if total <= max_chars {
        return (content.to_string(), false);
    }
    let head_len = max_chars / 2;
    let tail_len = max_chars.saturating_sub(head_len + 32);
    let head: String = content.chars().take(head_len).collect();
    let tail: String = content
        .chars()
        .skip(total.saturating_sub(tail_len))
        .collect();
    (
        format!("{head}\n[... truncated for token budget ...]\n{tail}"),
        true,
    )
}
