use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::process::Command;

#[derive(Debug, Clone)]
pub struct MemoryClient {
    pub ph_binary: PathBuf,
    pub ph_enabled: bool,
    pub sapiens_url: Option<String>,
    pub max_chars: usize,
    pub timeout_sec: u64,
}

impl Default for MemoryClient {
    fn default() -> Self {
        Self {
            ph_binary: PathBuf::from("ph"),
            ph_enabled: true,
            sapiens_url: None,
            max_chars: 2000,
            timeout_sec: 3,
        }
    }
}

impl MemoryClient {
    pub async fn fetch_context(&self, project: &str, goal: &str) -> Option<String> {
        let mut snippets = Vec::new();
        let query = format!("{project} {goal}");

        if self.ph_enabled {
            if let Some(ph_text) = self.query_ph(&query).await {
                if !ph_text.trim().is_empty() {
                    snippets.push(format!("[ph]\n{ph_text}"));
                }
            }
        }

        if let Some(url) = self
            .sapiens_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(sap_text) = self.query_sapiens(url, &query).await {
                if !sap_text.trim().is_empty() {
                    snippets.push(format!("[sapiens]\n{sap_text}"));
                }
            }
        }

        if snippets.is_empty() {
            return None;
        }

        let joined = snippets.join("\n\n");
        let truncated: String = joined.chars().take(self.max_chars).collect();
        Some(truncated)
    }

    pub async fn record_summary(&self, project: &str, summary: &str) {
        let Some(url) = self
            .sapiens_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return;
        };
        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(self.timeout_sec.max(1)))
            .build()
        else {
            return;
        };
        let endpoint = format!("{}/api/memories", url.trim_end_matches('/'));
        let body = json!({
            "project": project,
            "content": summary,
            "source": "flow"
        });
        if let Err(e) = client.post(endpoint).json(&body).send().await {
            eprintln!("Memory warning (sapiens record skipped): {e}");
        }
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

    async fn query_sapiens(&self, base_url: &str, query: &str) -> Option<String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(self.timeout_sec.max(1)))
            .build()
            .ok()?;
        let endpoint = format!("{}/api/memories", base_url.trim_end_matches('/'));
        let res = client
            .get(endpoint)
            .query(&[("q", query), ("limit", "5")])
            .send()
            .await
            .ok()?;
        if !res.status().is_success() {
            return None;
        }
        let val = res.json::<Value>().await.ok()?;
        let items = val
            .as_array()
            .or_else(|| val.get("memories").and_then(Value::as_array))?;
        let lines: Vec<String> = items
            .iter()
            .take(5)
            .filter_map(|m| {
                m.get("content")
                    .or_else(|| m.get("summary"))
                    .and_then(Value::as_str)
                    .map(|s| format!("- {s}"))
            })
            .collect();
        if lines.is_empty() {
            None
        } else {
            Some(lines.join("\n"))
        }
    }
}
