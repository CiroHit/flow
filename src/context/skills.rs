use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::error::FlowError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillMeta {
    pub name: String,
    pub description: String,
    pub dir_path: PathBuf,
}

#[derive(Debug, Default)]
pub struct SkillIndex {
    cache: HashMap<PathBuf, Vec<SkillMeta>>,
}

impl SkillIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scan_cached(&mut self, root: &Path) -> Result<&[SkillMeta], FlowError> {
        if !self.cache.contains_key(root) {
            let scanned = scan_skills_dir(root)?;
            self.cache.insert(root.to_path_buf(), scanned);
        }
        Ok(self.cache.get(root).map(Vec::as_slice).unwrap_or(&[]))
    }
}

pub fn default_skills_root() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".agents").join("skills"))
}

pub fn scan_skills_dir(root: &Path) -> Result<Vec<SkillMeta>, FlowError> {
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut skills = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let skill_md = path.join("SKILL.md");
        if !skill_md.is_file() {
            continue;
        }
        let raw = fs::read_to_string(&skill_md)?;
        let (name, description) = parse_frontmatter(&raw);
        let fallback_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        skills.push(SkillMeta {
            name: name.unwrap_or(fallback_name),
            description: description.unwrap_or_default(),
            dir_path: path,
        });
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(skills)
}

fn parse_frontmatter(md: &str) -> (Option<String>, Option<String>) {
    let mut lines = md.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, None);
    }
    let mut name = None;
    let mut desc = None;
    let mut collecting_desc = false;

    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("name:") {
            collecting_desc = false;
            let v = rest.trim().trim_matches(['"', '\'']).to_string();
            if !v.is_empty() {
                name = Some(v);
            }
        } else if let Some(rest) = trimmed.strip_prefix("description:") {
            let v = rest.trim();
            if v == ">-" || v == "|" || v.is_empty() {
                collecting_desc = true;
                desc = Some(String::new());
            } else {
                collecting_desc = false;
                desc = Some(v.trim_matches(['"', '\'']).to_string());
            }
        } else if collecting_desc && (line.starts_with(' ') || line.starts_with('\t')) {
            if let Some(ref mut d) = desc {
                if !d.is_empty() {
                    d.push(' ');
                }
                d.push_str(trimmed);
            }
        } else {
            collecting_desc = false;
        }
    }
    (name, desc)
}

pub fn select_skills(
    skills: &[SkillMeta],
    query: &str,
    pinned: &[String],
    max_skills: usize,
) -> Vec<SkillMeta> {
    if max_skills == 0 {
        return Vec::new();
    }

    let mut chosen = Vec::new();
    let mut used = HashSet::new();

    for pin in pinned {
        if chosen.len() >= max_skills {
            break;
        }
        if let Some(skill) = skills.iter().find(|s| s.name.eq_ignore_ascii_case(pin)) {
            if used.insert(skill.name.clone()) {
                chosen.push(skill.clone());
            }
        }
    }

    let tokens: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .filter(|w| w.len() >= 3)
        .map(ToString::to_string)
        .collect();

    let mut scored: Vec<(usize, &SkillMeta)> = skills
        .iter()
        .filter(|s| !used.contains(&s.name))
        .map(|s| {
            let hay_name = s.name.to_lowercase();
            let hay_desc = s.description.to_lowercase();
            let mut score = 0usize;
            for tok in &tokens {
                if hay_name.contains(tok) {
                    score += 3;
                }
                if hay_desc.contains(tok) {
                    score += 1;
                }
            }
            (score, s)
        })
        .filter(|(score, _)| *score > 0)
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));

    for (_, skill) in scored {
        if chosen.len() >= max_skills {
            break;
        }
        chosen.push(skill.clone());
    }

    chosen
}

pub fn stage_selected_skills(selected: &[SkillMeta]) -> Result<Option<TempDir>, FlowError> {
    if selected.is_empty() {
        return Ok(None);
    }
    let dir = tempfile::tempdir()?;
    for skill in selected {
        let target = dir.path().join(&skill.name);
        symlink(&skill.dir_path, &target)?;
    }
    Ok(Some(dir))
}
