use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::error::FlowError;
use crate::runners::{BoxFuture, PhaseRequest, PhaseResult, PhaseRunner, RunEvent};

#[derive(Debug, Clone)]
pub struct GenericCliAdapter {
    pub label: String,
    pub binary: PathBuf,
    pub args_template: Vec<String>,
    pub model: Option<String>,
}

impl GenericCliAdapter {
    pub fn with_model(mut self, model: Option<String>) -> Self {
        self.model = model.filter(|m| !m.trim().is_empty());
        self
    }

    pub fn opencode() -> Self {
        Self {
            label: "opencode".to_string(),
            binary: PathBuf::from("opencode"),
            args_template: vec!["run".to_string(), "{prompt}".to_string()],
            model: None,
        }
    }

    pub fn codex() -> Self {
        Self {
            label: "codex".to_string(),
            binary: PathBuf::from("codex"),
            args_template: vec!["exec".to_string(), "{prompt}".to_string()],
            model: None,
        }
    }

    pub fn lens() -> Self {
        Self {
            label: "lens".to_string(),
            binary: PathBuf::from("lens"),
            args_template: vec!["ask".to_string(), "{prompt}".to_string()],
            model: None,
        }
    }

    pub fn agy() -> Self {
        Self {
            label: "agy".to_string(),
            binary: PathBuf::from("agy"),
            args_template: vec![
                "-p".to_string(),
                "{prompt}".to_string(),
                "--dangerously-skip-permissions".to_string(),
            ],
            model: None,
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
            let mut cmd = Command::new(&self.binary);
            // In read-only mode (analyze/craft) a tools_allowlist is set; never
            // grant the child process blanket permission bypass in that case.
            let read_only = req.tools_allowlist.is_some();
            for arg in &self.args_template {
                if read_only && arg == "--dangerously-skip-permissions" {
                    continue;
                }
                cmd.arg(arg.replace("{prompt}", &req.prompt));
            }
            if let Some(model) = &self.model {
                if matches!(self.label.as_str(), "opencode" | "agy" | "codex") {
                    cmd.arg("--model").arg(model);
                }
            }
            cmd.current_dir(&req.repo_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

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
            let stderr_task = tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if !line.trim().is_empty() {
                        let _ = err_events.send(RunEvent::Error(line)).await;
                    }
                }
            });

            let mut output_text = String::new();
            let mut lines = BufReader::new(stdout).lines();

            let read_loop = async {
                use crate::runners::usage::UsageAdapter;
                let usage_adapter = crate::runners::usage::GenericCliUsageAdapter;
                while let Some(line) = lines.next_line().await? {
                    if let Some(usage) = usage_adapter.parse_usage_line(&line) {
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

            let wait_res = if req.timeout_sec == 0 {
                Ok(wait_fut.await)
            } else {
                let timeout = Duration::from_secs(req.timeout_sec);
                tokio::time::timeout(timeout, wait_fut).await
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
        })
    }
}
