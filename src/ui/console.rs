use std::io::{self, Write};
use std::time::Instant;

use tokio::sync::mpsc;
use tokio::task::JoinHandle;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderStats {
    pub turns: usize,
    pub tool_calls: usize,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
    pub last_bash_ok_cmd: Option<String>,
    pub edited_after_bash: bool,
}

pub fn bash_matches_verify(bash_cmd: &str, verify_cmd: &str) -> bool {
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let b = norm(bash_cmd);
    let v = norm(verify_cmd);
    if b.is_empty() || v.is_empty() {
        return false;
    }
    b == v || b.strip_suffix(" 2>&1").is_some_and(|prefix| prefix == v)
}

use crate::runners::RunEvent;
use crate::ui::{color, format_turn_banner};

const RESPONSE_RULE: &str =
    "────────────────────────────────────────────────────────────────────────";

fn format_inline_segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("**") {
        out.push_str(&highlight_markers(&rest[..start]));
        let after_start = &rest[start + 2..];
        if let Some(end) = after_start.find("**") {
            out.push_str(&color::bold(&after_start[..end]));
            rest = &after_start[end + 2..];
        } else {
            out.push_str("**");
            rest = after_start;
        }
    }
    out.push_str(&highlight_markers(rest));
    out
}

fn highlight_markers(text: &str) -> String {
    let mut s = text.replace("(recommended)", &color::ok("(recommended)"));
    s = s.replace(" | ", &color::dim(" | "));
    for opt in [" A) ", " B) ", " C) ", " D) "] {
        if s.contains(opt) {
            let trimmed = opt.trim();
            s = s.replace(opt, &format!(" {} ", color::tool(trimmed)));
        }
    }
    s
}

pub fn format_inline_md(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        out.push_str(&format_inline_segment(&rest[..start]));
        let after_start = &rest[start + 1..];
        if let Some(end) = after_start.find('`') {
            let snippet = &after_start[..end];
            out.push_str(&color::code(&format!("`{snippet}`")));
            rest = &after_start[end + 1..];
        } else {
            out.push('`');
            rest = after_start;
        }
    }
    out.push_str(&format_inline_segment(rest));
    out
}

fn parse_numbered_prefix(line: &str) -> Option<(&str, &str)> {
    let dot = line.find(". ")?;
    let num = &line[..dot];
    if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
        Some((num, &line[dot + 2..]))
    } else {
        None
    }
}

pub fn format_task_line(raw: &str) -> String {
    let trimmed = raw.trim();
    let (badge, rest) = if let Some(r) = trimmed.strip_prefix("- [x] ") {
        (color::ok("[x]"), r)
    } else if let Some(r) = trimmed.strip_prefix("- [X] ") {
        (color::ok("[x]"), r)
    } else if let Some(r) = trimmed.strip_prefix("- [ ] ") {
        (color::warn("[ ]"), r)
    } else {
        return format_inline_md(trimmed);
    };

    let mut formatted = format_inline_md(rest);
    formatted = formatted.replace("Files:", &color::tool("Files:"));
    formatted = formatted.replace("Verify:", &color::tool("Verify:"));
    format!("  {badge} {formatted}")
}

pub fn format_markdown_line(line: &str, in_code_block: &mut bool) -> String {
    let clean = line.trim_end_matches('\r');
    let trimmed = clean.trim();

    if trimmed.starts_with("```") {
        *in_code_block = !*in_code_block;
        return color::dim(clean);
    }

    if *in_code_block {
        return color::code(clean);
    }

    if trimmed.is_empty() {
        return String::new();
    }

    if trimmed == "---" || trimmed == "***" {
        return color::dim(RESPONSE_RULE);
    }

    if trimmed.starts_with("# ")
        || trimmed.starts_with("## ")
        || trimmed.starts_with("### ")
        || trimmed.starts_with("#### ")
    {
        return color::heading(trimmed);
    }

    if !clean.starts_with(' ') && trimmed.ends_with(':') && trimmed.len() <= 48 {
        return color::heading(trimmed);
    }

    if let Some(rest) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
    {
        let indent = clean.len() - clean.trim_start().len();
        let pad = " ".repeat(indent);
        return format!("{pad}{} {}", color::accent("•"), format_inline_md(rest));
    }

    if let Some((num, rest)) = parse_numbered_prefix(trimmed) {
        return format!(
            "{} {}",
            color::accent(&format!("{num}.")),
            format_inline_md(rest)
        );
    }

    format_inline_md(clean)
}

pub fn spawn_console_renderer(mut rx: mpsc::Receiver<RunEvent>) -> JoinHandle<RenderStats> {
    tokio::spawn(async move {
        let mut stats = RenderStats::default();
        let mut pending_bash_cmd: Option<String> = None;
        let mut in_thinking = false;
        let mut think_count: usize = 0;
        let mut in_text = false;
        let mut saw_activity = false;
        let mut in_code_block = false;
        let mut line_buf = String::new();
        let mut last_turn_at: Option<Instant> = None;

        let end_thinking = |in_thinking: &mut bool, think_count: &mut usize| {
            if *in_thinking {
                println!();
                let _ = io::stdout().flush();
                *in_thinking = false;
                *think_count = 0;
            }
        };

        let flush_text = |in_text: &mut bool, line_buf: &mut String, in_code_block: &mut bool| {
            if !line_buf.is_empty() {
                println!("{}", format_markdown_line(line_buf, in_code_block));
                line_buf.clear();
            } else if *in_text {
                println!();
            }
            let _ = io::stdout().flush();
            *in_text = false;
            *in_code_block = false;
        };

        while let Some(ev) = rx.recv().await {
            match ev {
                RunEvent::TurnStart => {
                    stats.turns += 1;
                    end_thinking(&mut in_thinking, &mut think_count);
                    if in_text {
                        flush_text(&mut in_text, &mut line_buf, &mut in_code_block);
                    }
                    let now = Instant::now();
                    let prev = last_turn_at.map(|t| now.saturating_duration_since(t));
                    last_turn_at = Some(now);
                    println!("{}", color::dim(&format_turn_banner(prev)));
                }
                RunEvent::Thinking => {
                    saw_activity = true;
                    if !in_thinking {
                        if in_text {
                            flush_text(&mut in_text, &mut line_buf, &mut in_code_block);
                        }
                        print!("{}", color::dim("[thinking"));
                        let _ = io::stdout().flush();
                        in_thinking = true;
                        think_count = 0;
                    }
                    think_count += 1;
                    if think_count.is_multiple_of(25) {
                        print!("{}", color::dim("."));
                        let _ = io::stdout().flush();
                    }
                }
                RunEvent::TextDelta(delta) => {
                    end_thinking(&mut in_thinking, &mut think_count);
                    if !in_text {
                        if saw_activity {
                            println!("{}", color::dim(RESPONSE_RULE));
                        }
                        in_text = true;
                    }
                    line_buf.push_str(&delta);
                    while let Some(nl) = line_buf.find('\n') {
                        let line = line_buf[..nl].to_string();
                        line_buf.drain(..=nl);
                        println!("{}", format_markdown_line(&line, &mut in_code_block));
                    }
                    let _ = io::stdout().flush();
                }
                RunEvent::ToolStart { tool, hint } => {
                    stats.tool_calls += 1;
                    saw_activity = true;
                    if tool == "bash" {
                        pending_bash_cmd = hint.clone();
                    } else if matches!(tool.as_str(), "edit" | "write")
                        && stats.last_bash_ok_cmd.is_some()
                    {
                        stats.edited_after_bash = true;
                    }
                    end_thinking(&mut in_thinking, &mut think_count);
                    if in_text {
                        flush_text(&mut in_text, &mut line_buf, &mut in_code_block);
                    }
                    match hint {
                        Some(h) => println!("{}", color::tool(&format!("> [{tool}] ({h})"))),
                        None => println!("{}", color::tool(&format!("> [{tool}]"))),
                    }
                }
                RunEvent::ToolEnd { tool, is_error } => {
                    if tool == "bash" {
                        if is_error {
                            pending_bash_cmd = None;
                            stats.last_bash_ok_cmd = None;
                        } else {
                            stats.last_bash_ok_cmd = pending_bash_cmd.take();
                            stats.edited_after_bash = false;
                        }
                    }
                    if is_error {
                        end_thinking(&mut in_thinking, &mut think_count);
                        eprintln!("{}", color::err(&format!("  ! [{tool}] error")));
                    }
                }
                RunEvent::Error(msg) => {
                    end_thinking(&mut in_thinking, &mut think_count);
                    eprintln!("\n{}", color::err(&format!("[error] {msg}")));
                }
                RunEvent::Info(line) => {
                    end_thinking(&mut in_thinking, &mut think_count);
                    println!("{line}");
                }
                RunEvent::Usage {
                    prompt_tokens,
                    cached_tokens,
                    completion_tokens,
                    reasoning_tokens,
                } => {
                    stats.prompt_tokens += prompt_tokens;
                    stats.cached_tokens += cached_tokens;
                    stats.completion_tokens += completion_tokens;
                    stats.reasoning_tokens += reasoning_tokens;
                    end_thinking(&mut in_thinking, &mut think_count);
                    println!(
                        "{}",
                        color::dim(&crate::ui::format_usage_line(
                            prompt_tokens,
                            cached_tokens,
                            completion_tokens,
                            reasoning_tokens
                        ))
                    );
                }
            }
        }

        end_thinking(&mut in_thinking, &mut think_count);
        if in_text || !line_buf.is_empty() {
            flush_text(&mut in_text, &mut line_buf, &mut in_code_block);
        }
        stats
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_markdown_lines_and_code_blocks() {
        let mut in_code = false;
        assert!(format_markdown_line("Context found:", &mut in_code).contains("Context found:"));
        let bullet = format_markdown_line("- `src/lib.rs`: helper", &mut in_code);
        assert!(bullet.contains("•"));
        assert!(bullet.contains("`src/lib.rs`"));
        assert!(bullet.contains(": helper"));
        assert!(
            format_markdown_line("1. Pick A) Yes (recommended) | B) No", &mut in_code)
                .contains("1.")
        );

        assert!(format_markdown_line("```rust", &mut in_code).contains("```rust"));
        assert!(in_code);
        assert!(format_markdown_line("let x = 1;", &mut in_code).contains("let x = 1;"));
        assert!(format_markdown_line("```", &mut in_code).contains("```"));
        assert!(!in_code);

        let task = format_task_line(
            "- [ ] **T1**: Add feature | Files: `src/a.rs` | Verify: `cargo test`",
        );
        assert!(task.contains("[ ]"));
        assert!(task.contains("T1"));
        assert!(task.contains("Files:"));
        assert!(task.contains("`src/a.rs`"));

        assert!(bash_matches_verify("cargo test", "cargo test"));
        assert!(bash_matches_verify("cargo test  2>&1", "cargo  test"));
        assert!(!bash_matches_verify("cargo test | tail -5", "cargo test"));
    }
}
