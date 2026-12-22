use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::error::FlowError;
use crate::runners::usage::{GenericCliUsageAdapter, UsageAdapter};
use crate::runners::{BoxFuture, PhaseRequest, PhaseResult, PhaseRunner, RunEvent};

#[derive(Debug, Clone)]
pub struct GenericCliAdapter {
    pub label: String,
    pub binary: PathBuf,
    pub args_template: Vec<String>,
    pub model: Option<String>,
    /// Opt-in permission bypass: when `false` (default) the adapter never
    /// passes `--dangerously-skip-permissions` to the child process.
    pub allow_skip_permissions: bool,
}

impl GenericCliAdapter {
    pub fn with_model(mut self, model: Option<String>) -> Self {
        self.model = model.filter(|m| !m.trim().is_empty());
        self
    }

    /// Explicit opt-in for `--dangerously-skip-permissions` (agy only).
    pub fn with_allow_skip_permissions(mut self, allow: bool) -> Self {
        self.allow_skip_permissions = allow;
        self
    }

    pub fn opencode() -> Self {
        Self {
            label: "opencode".to_string(),
            binary: PathBuf::from("opencode"),
            args_template: vec!["run".to_string(), "{prompt}".to_string()],
            model: None,
            allow_skip_permissions: false,
        }
    }

    pub fn codex() -> Self {
        Self {
            label: "codex".to_string(),
            binary: PathBuf::from("codex"),
            args_template: vec!["exec".to_string(), "{prompt}".to_string()],
            model: None,
            allow_skip_permissions: false,
        }
    }

    pub fn lens() -> Self {
        Self {
            label: "lens".to_string(),
            binary: PathBuf::from("lens"),
            args_template: vec!["ask".to_string(), "{prompt}".to_string()],
            model: None,
            allow_skip_permissions: false,
        }
    }

    pub fn agy() -> Self {
        Self {
            label: "agy".to_string(),
            binary: PathBuf::from("agy"),
            args_template: vec!["-p".to_string(), "{prompt}".to_string()],
            model: None,
            allow_skip_permissions: false,
        }
    }

    /// Emit transparent notices for request parameters this adapter cannot
    /// honor, instead of silently ignoring them.
    fn report_unsupported_params(&self, req: &PhaseRequest, events: &mpsc::Sender<RunEvent>) {
        let mut ignored: Vec<String> = Vec::new();
        if req.max_turns.is_some() {
            ignored.push("max_turns".to_string());
        }
        if req.skills_dir.is_some() {
            ignored.push("skills_dir".to_string());
        }
        if req.thinking.is_some() {
            ignored.push("thinking".to_string());
        }
        if ignored.is_empty() {
            return;
        }
        let _ = events.try_send(RunEvent::Info(format!(
            "{} adapter does not support parameter(s) [{}]; they are ignored",
            self.label,
            ignored.join(", ")
        )));
    }
}

impl GenericCliAdapter {
    pub async fn run_with_timeout(
        &self,
        req: PhaseRequest,
        events: mpsc::Sender<RunEvent>,
        timeout: Option<Duration>,
    ) -> Result<PhaseResult, FlowError> {
        self.report_unsupported_params(&req, &events);

        let mut cmd = Command::new(&self.binary);
        // In read-only mode (analyze/craft) never grant the child process
        // blanket permission bypass, even when opted in.
        let read_only = req.tool_access.is_read_only();
        for arg in &self.args_template {
            cmd.arg(arg.replace("{prompt}", &req.prompt));
        }
        if self.allow_skip_permissions && !read_only {
            cmd.arg("--dangerously-skip-permissions");
        }
        if let Some(model) = &self.model {
            if matches!(self.label.as_str(), "opencode" | "agy" | "codex") {
                cmd.arg("--model").arg(model);
            }
        }
        cmd.current_dir(&req.repo_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|e| {
            FlowError::Runner(format!("failed to spawn {}: {e}", self.binary.display()))
        })?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| FlowError::Runner("missing child stdout".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| FlowError::Runner("missing child stderr".into()))?;

        let err_events = events.clone();
        let err_saw_usage = Arc::new(AtomicBool::new(false));
        let err_saw_usage_clone = Arc::clone(&err_saw_usage);
        let stderr_task = tokio::spawn(async move {
            let usage_adapter = GenericCliUsageAdapter;
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(usage) = usage_adapter.parse_usage_line(&line) {
                    err_saw_usage_clone.store(true, Ordering::Relaxed);
                    let _ = err_events.send(usage).await;
                    continue;
                }
                if !line.trim().is_empty() {
                    let _ = err_events.send(RunEvent::Error(line)).await;
                }
            }
        });

        let mut output_text = String::new();
        let mut saw_usage = false;
        let mut lines = BufReader::new(stdout).lines();

        let read_loop = async {
            let usage_adapter = GenericCliUsageAdapter;
            while let Some(line) = lines.next_line().await? {
                if let Some(usage) = usage_adapter.parse_usage_line(&line) {
                    saw_usage = true;
                    let _ = events.send(usage).await;
                }
                if !output_text.is_empty() {
                    output_text.push('\n');
                }
                output_text.push_str(&line);
                let _ = events.send(RunEvent::TextDelta(format!("{line}\n"))).await;
            }
            Ok::<(), std::io::Error>(())
        };

        let wait_fut = async {
            read_loop.await?;
            let status = child.wait().await?;
            let _ = stderr_task.await;
            Ok::<std::process::ExitStatus, std::io::Error>(status)
        };

        let wait_res = match timeout {
            None => Ok(wait_fut.await),
            Some(duration) => tokio::time::timeout(duration, wait_fut).await,
        };

        match wait_res {
            Err(_) => {
                let _ = child.kill().await;
                Err(FlowError::Runner(format!(
                    "{} timed out after {}s",
                    self.label, req.timeout_sec
                )))
            }
            Ok(Err(e)) => Err(FlowError::Runner(format!("{} I/O error: {e}", self.label))),
            Ok(Ok(status)) => {
                if !saw_usage && !err_saw_usage.load(Ordering::Relaxed) {
                    let trimmed = output_text.trim();
                    if trimmed.starts_with('{') {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                            if let Some(usage) = GenericCliUsageAdapter.parse_usage_json(&val) {
                                let _ = events.send(usage).await;
                            }
                        }
                    }
                }
                let code = status.code().unwrap_or(1);
                if code != 0 {
                    return Err(FlowError::Runner(format!(
                        "{} exited with code {code}",
                        self.label
                    )));
                }
                Ok(PhaseResult {
                    exit_code: code,
                    output_text,
                })
            }
        }
    }
}

impl PhaseRunner for GenericCliAdapter {
    fn name(&self) -> &str {
        &self.label
    }

    fn run<'a>(
        &'a self,
        req: PhaseRequest,
        events: mpsc::Sender<RunEvent>,
    ) -> BoxFuture<'a, Result<PhaseResult, FlowError>> {
        Box::pin(async move {
            let timeout = if req.timeout_sec == 0 {
                None
            } else {
                Some(Duration::from_secs(req.timeout_sec))
            };
            self.run_with_timeout(req, events, timeout).await
        })
    }
}
