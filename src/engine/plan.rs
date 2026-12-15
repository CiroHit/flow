use std::fs;
use std::path::Path;

use crate::error::FlowError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanTask {
    pub done: bool,
    pub id: Option<String>,
    pub title: String,
    pub files: Vec<String>,
    pub verify: Option<String>,
    pub raw_line: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDocument {
    pub goal: Option<String>,
    pub tasks: Vec<PlanTask>,
    pub raw: String,
}

impl PlanDocument {
    pub fn from_file(path: &Path) -> Result<Self, FlowError> {
        let raw = fs::read_to_string(path)?;
        Ok(parse_plan(&raw))
    }

    pub fn count_remaining(&self) -> usize {
        self.tasks.iter().filter(|t| !t.done).count()
    }

    pub fn count_done(&self) -> usize {
        self.tasks.iter().filter(|t| t.done).count()
    }

    pub fn next_task(&self) -> Option<&PlanTask> {
        self.tasks.iter().find(|t| !t.done)
    }
}

pub fn parse_plan(md: &str) -> PlanDocument {
    let mut goal: Option<String> = None;
    let mut in_goal = false;
    let mut tasks = Vec::new();

    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let heading = trimmed.trim_start_matches('#').trim();
            in_goal = heading.eq_ignore_ascii_case("Goal");
            continue;
        }
        if let Some(task) = parse_task_line(line) {
            in_goal = false;
            tasks.push(task);
            continue;
        }
        if in_goal {
            if !trimmed.is_empty() && goal.is_none() {
                goal = Some(trimmed.trim_start_matches(['-', '*']).trim().to_string());
            }
            continue;
        }
    }

    PlanDocument {
        goal,
        tasks,
        raw: md.to_string(),
    }
}

fn parse_task_line(line: &str) -> Option<PlanTask> {
    let trimmed = line.trim_start();
    let (done, rest) = if let Some(r) = trimmed.strip_prefix("- [ ] ") {
        (false, r)
    } else if let Some(r) = trimmed.strip_prefix("- [x] ") {
        (true, r)
    } else {
        (true, trimmed.strip_prefix("- [X] ")?)
    };

    let parts: Vec<&str> = rest.split('|').map(str::trim).collect();
    let head = parts.first().copied().unwrap_or(rest.trim());
    let (id, title) = extract_task_id(head);

    let mut files = Vec::new();
    let mut verify = None;
    for part in parts.iter().skip(1) {
        if let Some(f) = part.strip_prefix("Files:") {
            for item in f.split(',') {
                let cleaned = item.trim().trim_matches('`').trim();
                let lower = cleaned.to_lowercase();
                let is_empty_sentinel = cleaned.is_empty()
                    || cleaned.starts_with('(')
                    || lower == "none"
                    || lower.starts_with("none ")
                    || lower.starts_with("none(")
                    || lower == "nessuno"
                    || lower.starts_with("nessuno ")
                    || lower == "n/a"
                    || lower == "-";
                if !is_empty_sentinel {
                    files.push(cleaned.to_string());
                }
            }
        } else if let Some(v) = part.strip_prefix("Verify:") {
            let trimmed_v = v.trim();
            let extracted = if let Some(start) = trimmed_v.find('`') {
                let rest_v = &trimmed_v[start + 1..];
                if let Some(end) = rest_v.find('`') {
                    rest_v[..end].trim()
                } else {
                    trimmed_v.trim_matches('`').trim()
                }
            } else {
                trimmed_v.trim_matches('`').trim()
            };
            if !extracted.is_empty() {
                verify = Some(extracted.to_string());
            }
        }
    }

    Some(PlanTask {
        done,
        id,
        title,
        files,
        verify,
        raw_line: line.to_string(),
    })
}

fn extract_task_id(head: &str) -> (Option<String>, String) {
    if let Some(after_open) = head.strip_prefix("**") {
        if let Some(end_bold) = after_open.find("**") {
            let bold = after_open[..end_bold].trim();
            let after_bold = after_open[end_bold + 2..].trim();
            let title = after_bold
                .strip_prefix(':')
                .or_else(|| after_bold.strip_prefix('—'))
                .map(str::trim)
                .unwrap_or(after_bold);
            let id = bold
                .split([' ', '—', ':'])
                .next()
                .unwrap_or(bold)
                .to_string();
            return (
                Some(id),
                if title.is_empty() {
                    bold.to_string()
                } else {
                    title.to_string()
                },
            );
        }
    }
    (None, head.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_goal_and_tasks_with_files_and_verify() {
        let md = r#"
## Goal
Implement modular runner

## Tasks
- [x] **T1**: Scaffold crate | Files: `Cargo.toml`, `src/main.rs` | Verify: `cargo test`
- [ ] **T2**: Add parser | Files: `src/engine/plan.rs` | Verify: `cargo clippy`
"#;
        let doc = parse_plan(md);
        assert_eq!(doc.goal.as_deref(), Some("Implement modular runner"));
        assert_eq!(doc.tasks.len(), 2);
        assert_eq!(doc.count_done(), 1);
        assert_eq!(doc.count_remaining(), 1);
        let next = doc.next_task().expect("next task");
        assert_eq!(next.id.as_deref(), Some("T2"));
        assert_eq!(next.files, vec!["src/engine/plan.rs"]);
        assert_eq!(next.verify.as_deref(), Some("cargo clippy"));
    }

    #[test]
    fn parses_verify_only_task_and_first_backtick_command() {
        let md = "- [ ] **T3**: Final verification | Files: none (verification only) | Verify: `npm run test && npm run lint` (or `flow complete`)\n";
        let doc = parse_plan(md);
        let t3 = doc.next_task().expect("t3");
        assert!(t3.files.is_empty());
        assert_eq!(t3.verify.as_deref(), Some("npm run test && npm run lint"));
    }
}
