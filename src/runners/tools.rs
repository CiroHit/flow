use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::error::FlowError;
use crate::policy::harriet::HarrietPolicyGate;

/// Return the native tool schemas in a deterministic, stable order.
///
/// Tool schemas are part of the deterministic static prefix of a prompt
/// assembly (see `prompts::assemble_prompt`): they never change between runs,
/// so keeping them byte-identical and at a fixed position in the request
/// maximizes KV/prompt cache hits. Do not reorder or make these definitions
/// dynamic (e.g. timestamped or state-dependent) without breaking caching.
pub fn tool_definitions_json() -> Value {
    json!([
        {
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read a file inside the repository (optionally bounded by max_chars)",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "max_chars": { "type": "integer" }
                    },
                    "required": ["path"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Write content to a file inside the repository",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["path", "content"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "append_file",
                "description": "Append content to a file inside the repository (e.g. PROGRESS.md)",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["path", "content"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_files",
                "description": "List files in a directory inside the repository",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" }
                    }
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "git_status",
                "description": "Run git status --short in the repository",
                "parameters": { "type": "object", "properties": {} }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "git_diff",
                "description": "Run git diff --stat in the repository",
                "parameters": { "type": "object", "properties": {} }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "run_cmd",
                "description": "Run a shell command inside the repository",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string" }
                    },
                    "required": ["command"]
                }
            }
        }
    ])
}

pub fn safe_resolve_path(repo_dir: &Path, rel: &str) -> Result<PathBuf, FlowError> {
    let p = Path::new(rel);
    if p.is_absolute() {
        return Err(FlowError::PolicyDenied(format!(
            "absolute path rejected: {rel}"
        )));
    }
    for comp in p.components() {
        if matches!(
            comp,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(FlowError::PolicyDenied(format!(
                "path traversal rejected: {rel}"
            )));
        }
    }
    let root = fs::canonicalize(repo_dir)?;

    // Find the deepest existing ancestor so symlinked directories inside the
    // path are resolved before the missing tail is re-appended.
    let mut existing: Vec<Component> = Vec::new();
    let mut missing: Vec<Component> = Vec::new();
    let mut found_existing = false;
    for comp in p.components() {
        if !found_existing {
            let mut candidate = root.clone();
            for done in &existing {
                candidate.push(done.as_os_str());
            }
            candidate.push(comp.as_os_str());
            if candidate.symlink_metadata().is_ok() {
                existing.push(comp);
                continue;
            }
            found_existing = true;
        }
        missing.push(comp);
    }

    let mut resolved = root.clone();
    for comp in &existing {
        resolved.push(comp.as_os_str());
    }
    // Canonicalize the deepest existing ancestor: this collapses any symlink
    // components so the remaining (possibly not yet existing) segments are
    // appended to a fully resolved base.
    let mut resolved = fs::canonicalize(&resolved)?;
    if !resolved.starts_with(&root) {
        return Err(FlowError::PolicyDenied(format!(
            "path escapes repository root: {rel}"
        )));
    }
    for comp in &missing {
        resolved.push(comp.as_os_str());
    }
    // Final containment check also for not-yet-existing paths (symlink escape).
    if !resolved.starts_with(&root) {
        return Err(FlowError::PolicyDenied(format!(
            "path escapes repository root: {rel}"
        )));
    }
    Ok(resolved)
}

pub fn execute_tool(repo_dir: &Path, name: &str, args: &Value) -> Result<String, FlowError> {
    execute_tool_with_policy(repo_dir, name, args, None)
}

pub fn execute_tool_with_policy(
    repo_dir: &Path,
    name: &str,
    args: &Value,
    policy: Option<&HarrietPolicyGate>,
) -> Result<String, FlowError> {
    match name {
        "read_file" => {
            let rel = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| FlowError::Usage("read_file requires 'path'".into()))?;
            let path = safe_resolve_path(repo_dir, rel)?;
            let content = fs::read_to_string(&path)?;
            let max_chars = args
                .get("max_chars")
                .and_then(Value::as_u64)
                .unwrap_or(12_000) as usize;
            let out: String = content.chars().take(max_chars).collect();
            Ok(out)
        }
        "write_file" => {
            let rel = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| FlowError::Usage("write_file requires 'path'".into()))?;
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| FlowError::Usage("write_file requires 'content'".into()))?;
            let path = safe_resolve_path(repo_dir, rel)?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, content)?;
            Ok(format!("wrote {} bytes to {rel}", content.len()))
        }
        "append_file" => {
            use std::io::Write;
            let rel = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| FlowError::Usage("append_file requires 'path'".into()))?;
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| FlowError::Usage("append_file requires 'content'".into()))?;
            let path = safe_resolve_path(repo_dir, rel)?;
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut file = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)?;
            file.write_all(content.as_bytes())?;
            Ok(format!("appended {} bytes to {rel}", content.len()))
        }
        "list_files" => {
            let rel = args.get("path").and_then(Value::as_str).unwrap_or(".");
            let path = safe_resolve_path(repo_dir, rel)?;
            let mut entries = Vec::new();
            for entry in fs::read_dir(&path)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().to_string();
                let suffix = if entry.path().is_dir() { "/" } else { "" };
                entries.push(format!("{name}{suffix}"));
            }
            entries.sort();
            Ok(entries.join("\n"))
        }
        "git_status" => run_git(repo_dir, &["status", "--short"]),
        "git_diff" => run_git(repo_dir, &["diff", "--stat"]),
        "run_cmd" => {
            let cmd = args
                .get("command")
                .and_then(Value::as_str)
                .ok_or_else(|| FlowError::Usage("run_cmd requires 'command'".into()))?;
            let effective_cmd = match policy {
                Some(gate) => gate.enforce_bash(repo_dir, cmd)?,
                None => cmd.to_string(),
            };
            let out = Command::new("bash")
                .arg("-c")
                .arg(&effective_cmd)
                .current_dir(repo_dir)
                .output()?;
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            Ok(format!(
                "exit={}\nstdout:\n{}\nstderr:\n{}",
                out.status.code().unwrap_or(1),
                stdout,
                stderr
            ))
        }
        other => Err(FlowError::Usage(format!("unknown native tool: {other}"))),
    }
}

fn run_git(repo_dir: &Path, args: &[&str]) -> Result<String, FlowError> {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo_dir)
        .output()?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        Ok(format!("exit={}: {stderr}", out.status.code().unwrap_or(1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::tempdir;

    #[test]
    fn resolves_plain_relative_path_inside_root() {
        let dir = tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("src")).expect("mkdir");
        fs::write(dir.path().join("src/a.rs"), "x").expect("write");
        let got = safe_resolve_path(dir.path(), "src/a.rs").expect("resolve");
        assert_eq!(got, fs::canonicalize(dir.path().join("src/a.rs")).unwrap());
    }

    #[test]
    fn rejects_symlink_escape_for_existing_file() {
        let dir = tempdir().expect("tempdir");
        let outside = tempdir().expect("outside tempdir");
        fs::write(outside.path().join("secret.txt"), "secret").expect("write");
        symlink(
            outside.path().join("secret.txt"),
            dir.path().join("link.txt"),
        )
        .expect("symlink");
        let err = safe_resolve_path(dir.path(), "link.txt").expect_err("should reject");
        assert!(matches!(err, FlowError::PolicyDenied(_)), "got: {err:?}");
    }

    #[test]
    fn rejects_symlink_escape_for_missing_file_under_linked_dir() {
        let dir = tempdir().expect("tempdir");
        let outside = tempdir().expect("outside tempdir");
        symlink(outside.path(), dir.path().join("link")).expect("symlink");
        // The final file does not exist, but the ancestor symlink escapes root.
        let err = safe_resolve_path(dir.path(), "link/new/file.txt").expect_err("should reject");
        assert!(matches!(err, FlowError::PolicyDenied(_)), "got: {err:?}");
    }

    #[test]
    fn allows_missing_file_under_real_directory() {
        let dir = tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("sub")).expect("mkdir");
        let got = safe_resolve_path(dir.path(), "sub/new/file.txt").expect("resolve");
        assert!(got.starts_with(fs::canonicalize(dir.path()).unwrap()));
        assert!(got.ends_with("sub/new/file.txt"));
    }

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        let dir = tempdir().expect("tempdir");
        assert!(safe_resolve_path(dir.path(), "../escape").is_err());
        assert!(safe_resolve_path(dir.path(), "/etc/passwd").is_err());
    }
}
