use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use crate::config::HookConfig;
use crate::error::FlowError;
use crate::hooks::run_hook;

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

/// Synchronous facade preserving the previous public contract of the tool
/// dispatcher (used by sync tests and CLI entry points). `run_cmd` is
/// implemented on `tokio::process::Command`; when no Tokio runtime context
/// is active the future is driven on a private current-thread runtime.
pub fn execute_tool_blocking(
    repo_dir: &Path,
    name: &str,
    args: &Value,
    pre_exec: Option<&HookConfig>,
) -> Result<String, FlowError> {
    let fut = execute_tool_with_pre_exec(repo_dir, name, args, pre_exec);
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => handle.block_on(fut),
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| FlowError::Runner(format!("tokio runtime init: {e}")))?
            .block_on(fut),
    }
}

/// Keep the previous 3-argument synchronous `execute_tool` contract for
/// callers and tests that do not need a pre_exec hook.
pub fn execute_tool(repo_dir: &Path, name: &str, args: &Value) -> Result<String, FlowError> {
    execute_tool_blocking(repo_dir, name, args, None)
}

pub async fn execute_tool_with_pre_exec(
    repo_dir: &Path,
    name: &str,
    args: &Value,
    pre_exec: Option<&HookConfig>,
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
            if let Some(hook) = pre_exec {
                let outcome = run_hook(hook).await;
                if !outcome.allowed {
                    return Err(FlowError::Runner(format!(
                        "run_cmd blocked by pre_exec hook: {}",
                        outcome.message.as_deref().unwrap_or("hook denied")
                    )));
                }
            }
            run_cmd_bounded(repo_dir, cmd).await
        }
        other => Err(FlowError::Usage(format!("unknown native tool: {other}"))),
    }
}

/// Maximum bytes retained from each of stdout and stderr before truncation.
pub(crate) const RUN_CMD_OUTPUT_CAP: usize = 32 * 1024;

/// Wall-clock timeout for `run_cmd` tool invocations.
pub(crate) const RUN_CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// Run a command with an explicit timeout and capped stdout/stderr output.
///
/// This is the shared bounded async process helper used by the `run_cmd`
/// tool (and available crate-wide for reuse).
///
/// The child is spawned via `tokio::process::Command`; stdout and stderr are
/// drained concurrently with `wait()` on the Tokio runtime (no worker thread
/// blocks on child-process I/O), each capped at [`RUN_CMD_OUTPUT_CAP`] bytes.
/// `kill_on_drop` guarantees the child is killed if we time out or bail out.
///
/// The synchronous contract of `execute_tool` is preserved: the result string
/// keeps the same `exit=`/`stdout:`/`stderr:` shape, with stdout/stderr now
/// truncated to the cap.
pub(crate) async fn run_cmd_bounded(repo_dir: &Path, cmd: &str) -> Result<String, FlowError> {
    let (status, stdout, stderr) = run_cmd_bounded_raw(repo_dir, cmd).await?;
    let exit = status.code().unwrap_or(1);
    Ok(format!(
        "exit={}\nstdout:\n{}\nstderr:\n{}",
        exit,
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    ))
}

pub(crate) async fn drain_limited<R>(mut pipe: Option<R>, cap: usize) -> Vec<u8>
where
    R: tokio::io::AsyncRead + Unpin,
{
    use tokio::io::AsyncReadExt;
    let mut buf = Vec::new();
    if let Some(ref mut p) = pipe {
        let _ = p.take(cap as u64).read_to_end(&mut buf).await;
    }
    buf
}

/// Low-level bounded async process helper: same guarantees as
/// [`run_cmd_bounded`] (timeout, output cap, `kill_on_drop`) but returns the
/// raw exit status plus capped stdout/stderr bytes, so callers can build
/// their own error shapes.
pub(crate) async fn run_cmd_bounded_raw(
    repo_dir: &Path,
    cmd: &str,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), FlowError> {
    let mut child = tokio::process::Command::new("bash")
        .arg("-c")
        .arg(cmd)
        .current_dir(repo_dir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;

    let stdout_fut = drain_limited(child.stdout.take(), RUN_CMD_OUTPUT_CAP);
    let stderr_fut = drain_limited(child.stderr.take(), RUN_CMD_OUTPUT_CAP);
    let wait_fut = child.wait();

    let joined = async { (stdout_fut.await, stderr_fut.await, wait_fut.await) };
    let (stdout, stderr, status) = tokio::time::timeout(RUN_CMD_TIMEOUT, joined)
        .await
        .map_err(|_elapsed| {
            FlowError::Runner(format!(
                "run_cmd timed out after {}s",
                RUN_CMD_TIMEOUT.as_secs()
            ))
        })?;
    let status = status?;

    Ok((status, stdout, stderr))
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

    #[tokio::test]
    async fn run_cmd_returns_stdout_and_exit_contract() {
        let dir = tempdir().expect("tempdir");
        let out = run_cmd_bounded(dir.path(), "echo hello")
            .await
            .expect("run");
        assert!(out.starts_with("exit=0\nstdout:\n"), "got: {out}");
        assert!(out.contains("hello"));

        let out = run_cmd_bounded(dir.path(), "echo boom >&2; exit 3")
            .await
            .expect("run");
        assert!(out.starts_with("exit=3\n"), "got: {out}");
        assert!(out.contains("boom"));
    }

    #[tokio::test]
    async fn run_cmd_completes_under_async_context() {
        let dir = tempdir().expect("tempdir");
        let out = run_cmd_bounded(dir.path(), "echo hello")
            .await
            .expect("run");
        assert!(out.contains("hello"));
    }

    #[tokio::test]
    async fn run_cmd_caps_large_output() {
        let dir = tempdir().expect("tempdir");
        let out = run_cmd_bounded(dir.path(), "head -c 100000 /dev/zero | tr '\\0' 'a'")
            .await
            .expect("run");
        let stdout_part = out.split("stdout:\n").nth(1).unwrap();
        let stdout_bytes = stdout_part
            .split("stderr:\n")
            .next()
            .unwrap()
            .trim_end()
            .len();
        assert!(stdout_bytes <= RUN_CMD_OUTPUT_CAP);
    }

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
