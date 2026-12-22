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

pub fn chars_to_tokens(chars: usize) -> usize {
    chars.div_ceil(4)
}

pub fn estimate_tokens(text: &str) -> usize {
    chars_to_tokens(text.chars().count())
}

const MAX_CHARS_PER_FILE: usize = 8_000;

fn split_extra_context(extra: &str) -> (Option<&str>, Option<&str>) {
    let trimmed = extra.trim();
    if trimmed.is_empty() {
        return (None, None);
    }
    if trimmed.starts_with("Previous attempt ") {
        return (None, Some(trimmed));
    }
    if let Some(idx) = trimmed.find("\n\nPrevious attempt ") {
        let static_part = trimmed[..idx].trim_end();
        let dynamic_part = trimmed[idx + 2..].trim_start();
        let s = if static_part.is_empty() {
            None
        } else {
            Some(static_part)
        };
        let d = if dynamic_part.is_empty() {
            None
        } else {
            Some(dynamic_part)
        };
        return (s, d);
    }
    (Some(trimmed), None)
}

pub fn pack_context(req: &PackRequest<'_>) -> PackedContext {
    let mut warnings = Vec::new();
    let mut prefix_sections = Vec::new();
    prefix_sections.push(req.base_prompt.trim_end().to_string());

    let mut dynamic_sections = Vec::new();
    let (static_extra, dynamic_extra) = req
        .extra_context
        .map(split_extra_context)
        .unwrap_or((None, None));
    if let Some(extra) = static_extra {
        prefix_sections.push(extra.to_string());
    }

    let progress_path = req.repo_dir.join("PROGRESS.md");
    if progress_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&progress_path) {
            let lines: Vec<&str> = raw.lines().collect();
            let start = lines.len().saturating_sub(req.progress_tail_lines);
            let tail = lines[start..].join("\n");
            if !tail.trim().is_empty() {
                dynamic_sections.push(format!("## PROGRESS.md (recent)\n{tail}"));
            }
        }
    }

    if let Some(task) = req.task {
        dynamic_sections.push(format!("## Active Task\n{}", task.raw_line.trim()));
        if task.files.len() > req.max_files_per_step {
            warnings.push(format!(
                "task references {} files, exceeding max_files_per_step ({})",
                task.files.len(),
                req.max_files_per_step
            ));
        }
    }

    if let Some(fb) = dynamic_extra {
        dynamic_sections.push(fb.to_string());
    }

    let mut assembled = prefix_sections.join("\n\n");
    let mut total_chars = assembled.chars().count();
    let tail_joined = dynamic_sections.join("\n\n");
    if !tail_joined.is_empty() {
        // Reserve space for the "\n\n" separator and the dynamic tail upfront.
        total_chars += 2 + tail_joined.chars().count();
    }

    if let Some(task) = req.task {
        let focus_terms = extract_focus_terms(&task.raw_line);
        let mut candidate_files: Vec<String> = task.files.clone();
        for extra_ref in extract_inline_file_refs(&task.raw_line) {
            if !candidate_files
                .iter()
                .any(|existing| existing == &extra_ref)
            {
                candidate_files.push(extra_ref);
            }
        }
        candidate_files.sort();
        candidate_files.dedup();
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
            let current_tokens = chars_to_tokens(total_chars);
            if current_tokens >= req.max_prompt_tokens {
                warnings.push(format!("token budget reached before packing {rel}"));
                break;
            }
            let remaining_tokens = req.max_prompt_tokens.saturating_sub(current_tokens + 35);
            let char_cap = req.max_chars_per_file.unwrap_or(MAX_CHARS_PER_FILE);
            let max_chars = remaining_tokens.saturating_mul(4).min(char_cap);
            if max_chars < 80 {
                warnings.push(format!("insufficient remaining budget for {rel}"));
                break;
            }
            let (slice, truncated, focused) = slice_for_task(&content, max_chars, &focus_terms);
            let total_lines = content.lines().count().max(1);
            let header = if truncated && focused {
                let shown_lines = slice
                    .lines()
                    .filter(|l| !l.starts_with(OMITTED_MARKER_PREFIX))
                    .count()
                    .max(1);
                format!(
                    "## File: {rel} (truncated, focused {shown_lines}/{total_lines}L around task symbols — use read for rest)"
                )
            } else if truncated {
                let shown_lines = slice.lines().count().max(1);
                format!(
                    "## File: {rel} (truncated {shown_lines}/{total_lines}L — use read for rest)"
                )
            } else {
                format!("## File: {rel} (complete, {total_lines} lines — do not re-read)")
            };
            let block = format!("\n\n{header}\n```\n{slice}\n```");
            total_chars += block.chars().count();
            assembled.push_str(&block);
            packed_count += 1;
        }
    }

    if !tail_joined.is_empty() {
        assembled.push_str("\n\n");
        assembled.push_str(&tail_joined);
    }

    let estimated_tokens = chars_to_tokens(total_chars);
    debug_assert_eq!(estimated_tokens, estimate_tokens(&assembled));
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

const OMITTED_MARKER_PREFIX: &str = "[... ";

/// Identifiers worth locating inside a file: backticked symbols (never paths)
/// plus bare camelCase / snake_case words from the task description.
fn extract_focus_terms(raw_line: &str) -> Vec<String> {
    let body = raw_line.split("| Files:").next().unwrap_or(raw_line);
    let mut terms: Vec<String> = Vec::new();
    let mut push = |t: &str| {
        let t = t.trim();
        if t.chars().count() >= 4
            && !t.chars().all(|c| c.is_ascii_digit())
            && !terms.iter().any(|x| x == t)
        {
            terms.push(t.to_string());
        }
    };
    for (idx, segment) in body.split('`').enumerate() {
        if idx % 2 == 1 {
            if segment.contains('/') {
                continue;
            }
            for piece in segment.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')) {
                push(piece);
            }
        } else {
            for word in segment.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')) {
                let has_underscore = word.contains('_');
                let camel = word
                    .chars()
                    .zip(word.chars().skip(1))
                    .any(|(a, b)| a.is_lowercase() && b.is_uppercase());
                if word.chars().count() >= 6 && (has_underscore || camel) {
                    push(word);
                }
            }
        }
    }
    terms.truncate(16);
    terms
}

/// Returns `(text, truncated, focused)`. When the file does not fit, keep the head
/// (imports, signatures) plus windows around lines that mention task symbols; fall
/// back to head+tail when nothing matches.
fn slice_for_task(content: &str, max_chars: usize, terms: &[String]) -> (String, bool, bool) {
    if content.chars().count() <= max_chars {
        return (content.to_string(), false, false);
    }
    if !terms.is_empty() {
        if let Some(focused) = slice_around_terms(content, max_chars, terms) {
            return (focused, true, true);
        }
    }
    let (text, truncated) = slice_to_char_budget(content, max_chars);
    (text, truncated, false)
}

fn slice_around_terms(content: &str, max_chars: usize, terms: &[String]) -> Option<String> {
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return None;
    }
    let hits: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| terms.iter().any(|t| l.contains(t.as_str())))
        .map(|(i, _)| i)
        .collect();
    if hits.is_empty() {
        return None;
    }

    let cost = |l: &str| l.chars().count() + 1;
    let mut included = vec![false; lines.len()];
    let mut used = 0usize;
    let head_budget = max_chars / 6;
    for (i, l) in lines.iter().enumerate() {
        let c = cost(l);
        if i > 0 && used + c > head_budget {
            break;
        }
        included[i] = true;
        used += c;
    }

    let mut hit_included = false;
    'outer: for &h in &hits {
        let start = h.saturating_sub(3);
        let end = (h + 25).min(lines.len() - 1);
        for i in start..=end {
            if included[i] {
                if i == h {
                    hit_included = true;
                }
                continue;
            }
            let c = cost(lines[i]);
            if used + c + 64 > max_chars {
                break 'outer;
            }
            included[i] = true;
            used += c;
            if i == h {
                hit_included = true;
            }
        }
    }
    if !hit_included {
        return None;
    }

    let mut out = String::new();
    let mut i = 0usize;
    while i < lines.len() {
        if included[i] {
            out.push_str(lines[i]);
            out.push('\n');
            i += 1;
        } else {
            let gap_start = i;
            while i < lines.len() && !included[i] {
                i += 1;
            }
            out.push_str(&format!(
                "{OMITTED_MARKER_PREFIX}{} lines omitted ...]\n",
                i - gap_start
            ));
        }
    }
    Some(out.trim_end().to_string())
}

/// Orders repository files so the most useful ones surface first: files named in
/// the goal, then source code, then tests, then other files, then docs/results.
pub fn rank_repo_files<'a>(files: &[&'a str], goal: &str) -> Vec<&'a str> {
    let goal_lc = goal.to_lowercase();
    let mut keyed: Vec<(u8, usize, &'a str)> = files
        .iter()
        .enumerate()
        .map(|(i, f)| (file_rank(f, &goal_lc), i, *f))
        .collect();
    keyed.sort_by_key(|(rank, idx, _)| (*rank, *idx));
    keyed.into_iter().map(|(_, _, f)| f).collect()
}

fn file_rank(path: &str, goal_lc: &str) -> u8 {
    const GENERIC_STEMS: [&str; 10] = [
        "index", "main", "test", "tests", "readme", "config", "utils", "types", "setup", "mod",
    ];
    const LOW_VALUE_DIRS: &'static [&'static str] = &[
        "/docs/",
        "/doc/",
        "/experiments/",
        "/results/",
        "/lessonlearned/",
        "/examples/",
        "/fixtures/",
        "/vendor/",
        "/node_modules/",
        "/dist/",
        "/build/",
        "/target/",
        "/.github/",
        "/.gitea/",
    ];
    const CODE_EXTS: [&str; 16] = [
        "rs", "ts", "tsx", "js", "jsx", "mjs", "py", "go", "java", "kt", "swift", "c", "cpp", "h",
        "rb", "cs",
    ];

    let lc = path.to_lowercase();
    let base = lc.rsplit('/').next().unwrap_or(&lc);
    let stem = base.split('.').next().unwrap_or(base);
    let named_in_goal = goal_lc.contains(&lc)
        || (stem.chars().count() >= 5 && !GENERIC_STEMS.contains(&stem) && goal_lc.contains(stem));
    if named_in_goal {
        return 0;
    }
    if LOW_VALUE_DIRS
        .iter()
        .any(|d| lc.starts_with(&d[1..]) || lc.contains(d))
    {
        return 4;
    }
    let is_test = lc.starts_with("tests/")
        || lc.starts_with("test/")
        || lc.contains("/tests/")
        || lc.contains("/__tests__/")
        || stem.ends_with("_test")
        || base.contains(".test.")
        || base.contains(".spec.");
    if is_test {
        return 2;
    }
    let ext = base.rsplit('.').next().unwrap_or("");
    if CODE_EXTS.contains(&ext) {
        1
    } else {
        3
    }
}

fn slice_to_char_budget(content: &str, max_chars: usize) -> (String, bool) {
    if content.len() <= max_chars {
        return (content.to_string(), false);
    }
    let head_len = max_chars / 2;
    let tail_len = max_chars.saturating_sub(head_len + 32);
    let mut head_end = content.len();
    let mut total = 0usize;
    let mut tail_ring = vec![0usize; tail_len];
    for (idx, _) in content.char_indices() {
        if total == head_len {
            head_end = idx;
        }
        if tail_len > 0 {
            tail_ring[total % tail_len] = idx;
        }
        total += 1;
    }
    if total <= max_chars {
        return (content.to_string(), false);
    }
    let head = &content[..head_end];
    let tail = if tail_len == 0 {
        ""
    } else {
        let tail_start = tail_ring[(total - tail_len) % tail_len];
        &content[tail_start..]
    };
    (
        format!("{head}\n[... truncated for token budget ...]\n{tail}"),
        true,
    )
}
