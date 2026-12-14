use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::CatoConfig;
use crate::error::FlowError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatoStatus {
    Disabled,
    Fresh,
    Unavailable(String),
    StaleWarn(String),
}

#[derive(Debug, Clone)]
pub struct CatoGate {
    pub enabled: bool,
    pub binary: PathBuf,
    pub block_on_stale: bool,
}

impl CatoGate {
    pub fn from_config(cfg: &CatoConfig) -> Self {
        Self {
            enabled: cfg.enabled,
            binary: PathBuf::from("cato"),
            block_on_stale: cfg.block_on_stale,
        }
    }

    pub fn check_freshness(&self, repo_dir: &Path) -> Result<CatoStatus, FlowError> {
        if !self.enabled || !repo_dir.join(".agent-config.json").exists() {
            return Ok(CatoStatus::Disabled);
        }

        let out = match Command::new(&self.binary)
            .arg("check")
            .current_dir(repo_dir)
            .output()
        {
            Ok(o) => o,
            Err(e) => return Ok(CatoStatus::Unavailable(e.to_string())),
        };

        if out.status.success() {
            return Ok(CatoStatus::Fresh);
        }

        let msg = format!(
            "{} {}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .trim()
        .to_string();
        let detail = if msg.is_empty() {
            format!("cato check exited {}", out.status.code().unwrap_or(1))
        } else {
            msg
        };

        if self.block_on_stale {
            return Err(FlowError::Integration("cato", detail));
        }

        Ok(CatoStatus::StaleWarn(detail))
    }
}
