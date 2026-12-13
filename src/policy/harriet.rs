use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::config::HarrietConfig;
use crate::error::FlowError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyMode {
    Enforce,
    Observe,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyOutcome {
    Allow,
    Rewrite { updated_command: String },
    Deny { reason: String },
}

#[derive(Debug, Clone)]
pub struct HarrietPolicyGate {
    pub enabled: bool,
    pub binary: PathBuf,
    pub mode: PolicyMode,
}

impl HarrietPolicyGate {
    pub fn from_config(cfg: &HarrietConfig) -> Self {
        let mode = if cfg.mode.eq_ignore_ascii_case("observe") {
            PolicyMode::Observe
        } else {
            PolicyMode::Enforce
        };
        Self {
            enabled: cfg.enabled,
            binary: PathBuf::from(&cfg.binary),
            mode,
        }
    }

    pub fn evaluate_bash(
        &self,
        repo_dir: &Path,
        command: &str,
    ) -> Result<PolicyOutcome, FlowError> {
        if !self.enabled {
            return Ok(PolicyOutcome::Allow);
        }

        let output = match Command::new(&self.binary)
            .args(["eval", "--tool", "Bash", "--args", command])
            .current_dir(repo_dir)
            .output()
        {
            Ok(out) => out,
            Err(e) => {
                if self.mode == PolicyMode::Observe {
                    eprintln!("Harriet observe warning (binary unavailable): {e}");
                    return Ok(PolicyOutcome::Allow);
                }
                return Err(FlowError::PolicyDenied(format!(
                    "harriet binary unavailable (fail-closed): {e}"
                )));
            }
        };

        let stdout = String::from_utf8_lossy(&output.stdout);
        let val: Value = match serde_json::from_str(stdout.trim()) {
            Ok(v) => v,
            Err(e) => {
                if self.mode == PolicyMode::Observe {
                    eprintln!("Harriet observe warning (invalid JSON): {e}");
                    return Ok(PolicyOutcome::Allow);
                }
                return Err(FlowError::PolicyDenied(format!(
                    "harriet returned invalid JSON: {e}"
                )));
            }
        };

        let decision = val
            .get("decision")
            .and_then(Value::as_str)
            .unwrap_or("allow")
            .to_lowercase();

        if decision == "deny" || decision == "block" {
            let reason = val
                .get("reason")
                .or_else(|| val.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("blocked by Harriet policy")
                .to_string();
            if self.mode == PolicyMode::Observe {
                eprintln!("Harriet observe: would deny '{command}': {reason}");
                return Ok(PolicyOutcome::Allow);
            }
            return Ok(PolicyOutcome::Deny { reason });
        }

        let rewritten = val
            .get("updatedInput")
            .and_then(|u| u.get("command").or_else(|| u.get("args")))
            .or_else(|| val.get("rewritten_args"))
            .and_then(Value::as_str)
            .map(ToString::to_string);

        if let Some(updated_command) = rewritten {
            if !updated_command.is_empty() && updated_command != command {
                return Ok(PolicyOutcome::Rewrite { updated_command });
            }
        }

        Ok(PolicyOutcome::Allow)
    }

    pub fn enforce_bash(&self, repo_dir: &Path, command: &str) -> Result<String, FlowError> {
        match self.evaluate_bash(repo_dir, command)? {
            PolicyOutcome::Allow => Ok(command.to_string()),
            PolicyOutcome::Rewrite { updated_command } => Ok(updated_command),
            PolicyOutcome::Deny { reason } => Err(FlowError::PolicyDenied(reason)),
        }
    }
}
