use std::path::PathBuf;
use std::time::Duration;

use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct MemoryClient {
    pub ph_binary: PathBuf,
    pub ph_enabled: bool,
    pub max_chars: usize,
    pub timeout_sec: u64,
}

impl Default for MemoryClient {
    fn default() -> Self {
        Self {
            ph_binary: PathBuf::from("ph"),
            ph_enabled: true,
            max_chars: 2000,
            timeout_sec: 3,
        }
    }
}

impl MemoryClient {
    pub async fn fetch_context(&self, project: &str, goal: &str) -> Option<String> {
        if !self.ph_enabled {
            return None;
        }
        let query = format!("{project} {goal}");
        let ph_text = self.query_ph(&query).await?;
        if ph_text.trim().is_empty() {
            return None;
        }
        let snippet = format!("[ph]\n{ph_text}");
        let truncated: String = snippet.chars().take(self.max_chars).collect();
        Some(truncated)
    }

    async fn query_ph(&self, query: &str) -> Option<String> {
        let mut cmd = Command::new(&self.ph_binary);
        cmd.args(["search", query, "--limit", "5"]);
        let fut = cmd.output();
        match tokio::time::timeout(Duration::from_secs(self.timeout_sec.max(1)), fut).await {
            Ok(Ok(out)) if out.status.success() => {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if s.is_empty() {
                    None
                } else {
                    Some(s)
                }
            }
            _ => None,
        }
    }
}
