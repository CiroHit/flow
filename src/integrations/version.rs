use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

use chrono::Local;

use crate::error::FlowError;
use crate::integrations::git::is_git_repo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemverLevel {
    Major,
    Minor,
    Patch,
}

impl SemverLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            SemverLevel::Major => "major",
            SemverLevel::Minor => "minor",
            SemverLevel::Patch => "patch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BumpRequest {
    Auto,
    Explicit(SemverLevel),
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BumpProposal {
    pub level: SemverLevel,
    pub reason: String,
    pub ambiguous: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionBumpResult {
    pub from: String,
    pub to: String,
    pub level: SemverLevel,
    pub tag: String,
}

pub fn parse_bump_request(raw: &str) -> Result<BumpRequest, FlowError> {
    match raw.trim().to_lowercase().as_str() {
        "auto" => Ok(BumpRequest::Auto),
        "major" => Ok(BumpRequest::Explicit(SemverLevel::Major)),
        "minor" => Ok(BumpRequest::Explicit(SemverLevel::Minor)),
        "patch" => Ok(BumpRequest::Explicit(SemverLevel::Patch)),
        "skip" | "none" => Ok(BumpRequest::Skip),
        other => Err(FlowError::Usage(format!(
            "invalid bump level '{other}' (expected: auto, patch, minor, major, skip)"
        ))),
    }
}

pub fn bump_semver(current: &str, level: SemverLevel) -> Result<String, FlowError> {
    let base = current.trim().split('-').next().unwrap_or(current).trim();
    let mut parts = base.split('.');
    let major: u64 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| FlowError::Config(format!("invalid semver '{current}'")))?;
    let minor: u64 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| FlowError::Config(format!("invalid semver '{current}'")))?;
    let patch: u64 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| FlowError::Config(format!("invalid semver '{current}'")))?;

    let (maj, min, pat) = match level {
        SemverLevel::Major => (major + 1, 0, 0),
        SemverLevel::Minor => (major, minor + 1, 0),
        SemverLevel::Patch => (major, minor, patch + 1),
    };
    Ok(format!("{maj}.{min}.{pat}"))
}

pub fn propose_bump_from_commits(commits: &[String], goal: Option<&str>) -> BumpProposal {
    let mut has_breaking = false;
    let mut explicit_feat = false;
    let mut explicit_patch = false;
    let mut flow_feat_signal = false;
    let mut flow_patch_signal = false;

    for raw in commits {
        let lower = raw.to_lowercase();
        if lower.starts_with("merge branch ")
            || lower.starts_with("chore(release):")
            || lower.starts_with("chore(flow): complete remaining")
        {
            continue;
        }
        if raw.contains("BREAKING CHANGE") || lower.contains("!:") {
            has_breaking = true;
            continue;
        }
        if lower.starts_with("feat(flow):") {
            if has_feature_keywords(&lower) {
                flow_feat_signal = true;
            }
            if has_patch_keywords(&lower) {
                flow_patch_signal = true;
            }
            continue;
        }
        if lower.starts_with("feat") {
            explicit_feat = true;
        } else if lower.starts_with("fix")
            || lower.starts_with("refactor")
            || lower.starts_with("chore")
            || lower.starts_with("docs")
            || lower.starts_with("style")
            || lower.starts_with("test")
            || lower.starts_with("perf")
        {
            explicit_patch = true;
        }
    }

    if let Some(g) = goal {
        let gl = g.to_lowercase();
        if gl.contains("breaking") {
            has_breaking = true;
        }
        if gl.starts_with("feat:") || gl.starts_with("feat(") {
            explicit_feat = true;
        }
    }

    if has_breaking {
        return BumpProposal {
            level: SemverLevel::Major,
            reason: "breaking change detected in commits".to_string(),
            ambiguous: false,
        };
    }
    if explicit_feat {
        return BumpProposal {
            level: SemverLevel::Minor,
            reason: "feat commit(s) detected".to_string(),
            ambiguous: false,
        };
    }
    if flow_feat_signal {
        return BumpProposal {
            level: SemverLevel::Minor,
            reason: "new feature detected in flow task(s)".to_string(),
            ambiguous: false,
        };
    }
    if explicit_patch || flow_patch_signal {
        return BumpProposal {
            level: SemverLevel::Patch,
            reason: "fix/refactor/maintenance changes only".to_string(),
            ambiguous: false,
        };
    }
    BumpProposal {
        level: SemverLevel::Patch,
        reason: "mixed or unclear commit signals".to_string(),
        ambiguous: true,
    }
}

fn has_feature_keywords(lower: &str) -> bool {
    [
        "add ",
        "aggiung",
        "implement",
        "create ",
        "crea ",
        "nuov",
        "new ",
        "support ",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn has_patch_keywords(lower: &str) -> bool {
    [
        "fix",
        "risolv",
        "bug",
        "remove ",
        "rimuov",
        "togli",
        "refactor",
        "clean",
        "hardening",
        "docs",
        "align",
        "raise ",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

pub fn recent_commits_since_last_tag(repo_dir: &Path) -> Vec<String> {
    if !is_git_repo(repo_dir) {
        return Vec::new();
    }
    let last_tag = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(["describe", "--tags", "--abbrev=0", "--match", "v*"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    let range = match last_tag {
        Some(tag) => format!("{tag}..HEAD"),
        None => "-n15".to_string(),
    };
    let args = ["log", "--format=%s%n%b", &range];
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .args(args)
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

pub fn detect_current_version(repo_dir: &Path) -> Option<String> {
    let cargo = repo_dir.join("Cargo.toml");
    if cargo.is_file() {
        if let Ok(raw) = fs::read_to_string(&cargo) {
            if let Some(ver) = extract_cargo_version(&raw) {
                return Some(ver);
            }
        }
    }
    let pkg = repo_dir.join("package.json");
    if pkg.is_file() {
        if let Ok(raw) = fs::read_to_string(&pkg) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(ver) = val.get("version").and_then(|v| v.as_str()) {
                    return Some(ver.to_string());
                }
            }
        }
    }
    None
}

pub fn resolve_bump_level_interactively(
    current_version: &str,
    proposal: &BumpProposal,
    yes: bool,
) -> Result<Option<SemverLevel>, FlowError> {
    if !proposal.ambiguous || yes {
        return Ok(Some(proposal.level));
    }
    let next = bump_semver(current_version, proposal.level)?;
    print!(
        "Version bump unclear ({}). Proposed {} ({} -> {}). Choose [p]atch / [m]inor / [M]ajor / [s]kip (default: {}): ",
        proposal.reason,
        proposal.level.as_str(),
        current_version,
        next,
        proposal.level.as_str()
    );
    let _ = io::stdout().flush();
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    match input.trim() {
        "" => Ok(Some(proposal.level)),
        "p" | "P" | "patch" => Ok(Some(SemverLevel::Patch)),
        "m" | "minor" => Ok(Some(SemverLevel::Minor)),
        "M" | "major" => Ok(Some(SemverLevel::Major)),
        "s" | "S" | "skip" => Ok(None),
        other => Err(FlowError::Usage(format!(
            "invalid bump selection '{other}'"
        ))),
    }
}

pub fn apply_version_bump(
    repo_dir: &Path,
    level: SemverLevel,
) -> Result<Option<VersionBumpResult>, FlowError> {
    let mut touched_files: Vec<&'static str> = Vec::new();
    let (from, to) = if repo_dir.join("Cargo.toml").is_file() {
        let cargo_path = repo_dir.join("Cargo.toml");
        let raw = fs::read_to_string(&cargo_path)?;
        let Some(old_ver) = extract_cargo_version(&raw) else {
            return Ok(None);
        };
        let new_ver = bump_semver(&old_ver, level)?;
        let updated = replace_cargo_version(&raw, &old_ver, &new_ver)?;
        fs::write(&cargo_path, updated)?;
        touched_files.push("Cargo.toml");

        let lock_path = repo_dir.join("Cargo.lock");
        if lock_path.is_file() {
            if let Some(pkg_name) = extract_cargo_name(&raw) {
                let lock_raw = fs::read_to_string(&lock_path)?;
                if let Some(lock_updated) =
                    replace_cargo_lock_version(&lock_raw, &pkg_name, &old_ver, &new_ver)
                {
                    fs::write(&lock_path, lock_updated)?;
                    touched_files.push("Cargo.lock");
                }
            }
        }
        (old_ver, new_ver)
    } else if repo_dir.join("package.json").is_file() {
        let pkg_path = repo_dir.join("package.json");
        let raw = fs::read_to_string(&pkg_path)?;
        let mut val: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|e| FlowError::Config(format!("invalid package.json: {e}")))?;
        let Some(old_ver) = val
            .get("version")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
        else {
            return Ok(None);
        };
        let new_ver = bump_semver(&old_ver, level)?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert(
                "version".to_string(),
                serde_json::Value::String(new_ver.clone()),
            );
        }
        let formatted = serde_json::to_string_pretty(&val)
            .map_err(|e| FlowError::Config(format!("serialize package.json: {e}")))?;
        fs::write(&pkg_path, format!("{formatted}\n"))?;
        touched_files.push("package.json");
        (old_ver, new_ver)
    } else {
        return Ok(None);
    };

    let changelog_path = repo_dir.join("CHANGELOG.md");
    if changelog_path.is_file() {
        let existing = fs::read_to_string(&changelog_path)?;
        let updated = prepend_changelog_entry(&existing, &to);
        fs::write(&changelog_path, updated)?;
        touched_files.push("CHANGELOG.md");
    }

    let tag = format!("v{to}");
    if is_git_repo(repo_dir) {
        let mut add_args = vec!["add", "--"];
        add_args.extend(touched_files.iter().copied());
        let add_out = Command::new("git")
            .arg("-C")
            .arg(repo_dir)
            .args(&add_args)
            .output()?;
        if !add_out.status.success() {
            return Err(FlowError::Integration(
                "version",
                format!(
                    "git add failed: {}",
                    String::from_utf8_lossy(&add_out.stderr).trim()
                ),
            ));
        }
        let msg = format!("chore(release): {tag}");
        let commit_out = Command::new("git")
            .arg("-C")
            .arg(repo_dir)
            .args(["commit", "-m", &msg])
            .output()?;
        if !commit_out.status.success() {
            return Err(FlowError::Integration(
                "version",
                format!(
                    "git commit failed: {}",
                    String::from_utf8_lossy(&commit_out.stderr).trim()
                ),
            ));
        }
        let tag_out = Command::new("git")
            .arg("-C")
            .arg(repo_dir)
            .args(["tag", &tag])
            .output()?;
        if !tag_out.status.success() {
            return Err(FlowError::Integration(
                "version",
                format!(
                    "git tag failed: {}",
                    String::from_utf8_lossy(&tag_out.stderr).trim()
                ),
            ));
        }
    }

    Ok(Some(VersionBumpResult {
        from,
        to,
        level,
        tag,
    }))
}

fn extract_cargo_name(raw: &str) -> Option<String> {
    extract_package_field(raw, "name")
}

fn extract_cargo_version(raw: &str) -> Option<String> {
    extract_package_field(raw, "version")
}

fn extract_package_field(raw: &str, key: &str) -> Option<String> {
    let mut in_pkg = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_pkg = trimmed == "[package]";
            continue;
        }
        if in_pkg {
            if let Some(rest) = trimmed.strip_prefix(key) {
                let rest = rest.trim_start();
                if let Some(after_eq) = rest.strip_prefix('=') {
                    let val = after_eq.trim().trim_matches('"').trim_matches('\'');
                    if !val.is_empty() {
                        return Some(val.to_string());
                    }
                }
            }
        }
    }
    None
}

fn replace_cargo_version(raw: &str, old_ver: &str, new_ver: &str) -> Result<String, FlowError> {
    let mut in_pkg = false;
    let mut replaced = false;
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_pkg = trimmed == "[package]";
            out.push(line.to_string());
            continue;
        }
        if in_pkg && !replaced && trimmed.starts_with("version") && trimmed.contains(old_ver) {
            out.push(line.replacen(old_ver, new_ver, 1));
            replaced = true;
        } else {
            out.push(line.to_string());
        }
    }
    if !replaced {
        return Err(FlowError::Config(
            "could not update [package] version in Cargo.toml".into(),
        ));
    }
    let mut joined = out.join("\n");
    if raw.ends_with('\n') {
        joined.push('\n');
    }
    Ok(joined)
}

fn replace_cargo_lock_version(
    lock_raw: &str,
    pkg_name: &str,
    old_ver: &str,
    new_ver: &str,
) -> Option<String> {
    let needle_name = format!("name = \"{pkg_name}\"");
    let needle_ver = format!("version = \"{old_ver}\"");
    let mut lines: Vec<String> = lock_raw.lines().map(|l| l.to_string()).collect();
    let mut found_pkg = false;
    let mut changed = false;
    for line in &mut lines {
        let t = line.trim();
        if t == "[[package]]" {
            found_pkg = false;
        } else if t == needle_name {
            found_pkg = true;
        } else if found_pkg && t == needle_ver {
            *line = line.replacen(old_ver, new_ver, 1);
            changed = true;
            break;
        }
    }
    if !changed {
        return None;
    }
    let mut out = lines.join("\n");
    if lock_raw.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

fn prepend_changelog_entry(existing: &str, new_ver: &str) -> String {
    let date = Local::now().format("%Y-%m-%d").to_string();
    let entry = format!("## [{new_ver}] - {date}\n\n- Release v{new_ver}\n\n");
    if let Some(pos) = existing.find("## [") {
        let mut out = String::with_capacity(existing.len() + entry.len());
        out.push_str(&existing[..pos]);
        out.push_str(&entry);
        out.push_str(&existing[pos..]);
        out
    } else if existing.trim().is_empty() {
        format!("# Changelog\n\n{entry}")
    } else {
        format!("{}\n\n{entry}", existing.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn bumps_semver_levels_correctly() {
        assert_eq!(bump_semver("0.9.3", SemverLevel::Patch).unwrap(), "0.9.4");
        assert_eq!(bump_semver("0.9.3", SemverLevel::Minor).unwrap(), "0.10.0");
        assert_eq!(bump_semver("0.9.3", SemverLevel::Major).unwrap(), "1.0.0");
    }

    #[test]
    fn proposes_bump_from_commits_and_flags_ambiguous_when_unclear() {
        let breaking = vec!["feat!: drop legacy api".to_string()];
        let p1 = propose_bump_from_commits(&breaking, None);
        assert_eq!(p1.level, SemverLevel::Major);
        assert!(!p1.ambiguous);

        let feat = vec!["feat(rassegna): add calendar selector".to_string()];
        let p2 = propose_bump_from_commits(&feat, None);
        assert_eq!(p2.level, SemverLevel::Minor);
        assert!(!p2.ambiguous);

        let fix = vec!["fix(rassegna): resolve today dateKey".to_string()];
        let p3 = propose_bump_from_commits(&fix, None);
        assert_eq!(p3.level, SemverLevel::Patch);
        assert!(!p3.ambiguous);

        let unclear = vec!["wip: miscellaneous update".to_string()];
        let p4 = propose_bump_from_commits(&unclear, None);
        assert!(p4.ambiguous);

        let flow_feat_with_docs = vec![
            "feat(flow): T1 — Add --json flag to doctor".to_string(),
            "feat(flow): T4 — Update docs in AGENTS.md and README.md".to_string(),
        ];
        let p5 = propose_bump_from_commits(&flow_feat_with_docs, None);
        assert_eq!(p5.level, SemverLevel::Minor);
        assert!(!p5.ambiguous);
    }

    #[test]
    fn applies_version_bump_to_package_json_and_cargo_toml() {
        let dir_js = tempdir().unwrap();
        fs::write(
            dir_js.path().join("package.json"),
            "{\n  \"name\": \"app\",\n  \"version\": \"1.2.3\"\n}\n",
        )
        .unwrap();
        let res = apply_version_bump(dir_js.path(), SemverLevel::Minor)
            .unwrap()
            .unwrap();
        assert_eq!(res.from, "1.2.3");
        assert_eq!(res.to, "1.3.0");
        let updated_js = fs::read_to_string(dir_js.path().join("package.json")).unwrap();
        assert!(updated_js.contains("\"1.3.0\""));

        let dir_rs = tempdir().unwrap();
        fs::write(
            dir_rs.path().join("Cargo.toml"),
            "[package]\nname = \"demo\"\nversion = \"0.4.1\"\n",
        )
        .unwrap();
        let res_rs = apply_version_bump(dir_rs.path(), SemverLevel::Patch)
            .unwrap()
            .unwrap();
        assert_eq!(res_rs.to, "0.4.2");
        let updated_rs = fs::read_to_string(dir_rs.path().join("Cargo.toml")).unwrap();
        assert!(updated_rs.contains("version = \"0.4.2\""));
    }
}
