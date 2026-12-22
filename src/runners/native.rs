use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::config::{HookConfig, ProviderConfig};
use crate::error::FlowError;
use crate::runners::tools::{execute_tool_with_pre_exec, tool_definitions_json};
use crate::runners::usage::{OpenAiUsageAdapter, UsageAdapter};
use crate::runners::{BoxFuture, PhaseRequest, PhaseResult, PhaseRunner, RunEvent, ToolAccess};

/// Default tool-turn cap applied when no explicit cap is configured.
pub const DEFAULT_MAX_TOOL_TURNS: usize = 25;
/// Hard safety cap: configured turn limits are clamped to this maximum.
pub const MAX_TOOL_TURNS_SAFETY_CAP: usize = 100;

/// Resolves the effective tool-turn cap from an optional configured value:
/// `None` falls back to [`DEFAULT_MAX_TOOL_TURNS`], and any provided value is
/// clamped to [`MAX_TOOL_TURNS_SAFETY_CAP`].
pub fn resolve_max_tool_turns(cap: Option<usize>) -> usize {
    cap.unwrap_or(DEFAULT_MAX_TOOL_TURNS)
        .min(MAX_TOOL_TURNS_SAFETY_CAP)
}

#[derive(Debug, Clone)]
pub struct NativeOpenAiRunner {
    pub name_label: String,
    pub provider: ProviderConfig,
    pub max_tool_turns: usize,
    pub api_key: Option<String>,
    /// Generic `pre_exec` hook gating command execution (`run_cmd` tool).
    pub pre_exec: HookConfig,
}

impl NativeOpenAiRunner {
    pub fn new(name_label: impl Into<String>, provider: ProviderConfig) -> Self {
        let api_key = provider
            .api_key_env
            .as_deref()
            .and_then(|k| std::env::var(k).ok())
            .filter(|v| !v.is_empty());
        Self {
            name_label: name_label.into(),
            provider,
            max_tool_turns: DEFAULT_MAX_TOOL_TURNS,
            api_key,
            pre_exec: HookConfig::default(),
        }
    }

    /// Overrides the tool-turn cap. The value is clamped to
    /// [`MAX_TOOL_TURNS_SAFETY_CAP`]; `None` restores the default.
    pub fn with_max_turns(mut self, cap: Option<usize>) -> Self {
        self.max_tool_turns = resolve_max_tool_turns(cap);
        self
    }

    pub fn with_pre_exec(mut self, pre_exec: HookConfig) -> Self {
        self.pre_exec = pre_exec;
        self
    }

    async fn post_with_retry(
        &self,
        client: &reqwest::Client,
        url: &str,
        body: &Value,
    ) -> Result<Value, FlowError> {
        let mut attempt = 0u32;
        loop {
            let mut req = client.post(url).json(body);
            if let Some(key) = &self.api_key {
                req = req.bearer_auth(key);
            }
            let res = req.send().await;
            match res {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() {
                        return resp.json::<Value>().await.map_err(|e| {
                            FlowError::Runner(format!("invalid JSON from provider: {e}"))
                        });
                    }
                    let txt = resp.text().await.unwrap_or_default();
                    let retryable = status.as_u16() == 429 || status.is_server_error();
                    if retryable && attempt < 2 {
                        attempt += 1;
                        tokio::time::sleep(Duration::from_millis(200 * u64::from(attempt))).await;
                        continue;
                    }
                    return Err(FlowError::Runner(format!(
                        "provider HTTP {}: {}",
                        status.as_u16(),
                        txt
                    )));
                }
                Err(e) => {
                    if attempt < 2 {
                        attempt += 1;
                        tokio::time::sleep(Duration::from_millis(200 * u64::from(attempt))).await;
                        continue;
                    }
                    return Err(FlowError::Runner(format!("provider request failed: {e}")));
                }
            }
        }
    }
}

impl PhaseRunner for NativeOpenAiRunner {
    fn name(&self) -> &str {
        &self.name_label
    }

    fn run<'a>(
        &'a self,
        req: PhaseRequest,
        events: mpsc::Sender<RunEvent>,
    ) -> BoxFuture<'a, Result<PhaseResult, FlowError>> {
        Box::pin(async move {
            let raw_timeout = self.provider.timeout_sec.max(req.timeout_sec);
            let mut builder = reqwest::Client::builder();
            if raw_timeout > 0 {
                builder = builder.timeout(Duration::from_secs(raw_timeout));
            }
            let client = builder
                .build()
                .map_err(|e| FlowError::Runner(format!("http client init: {e}")))?;

            let url = format!(
                "{}/chat/completions",
                self.provider.base_url.trim_end_matches('/')
            );

            let mut messages = vec![json!({
                "role": "user",
                "content": req.prompt
            })];
            let tools = filter_tool_definitions(tool_definitions_json(), req.tool_access);
            let mut final_text = String::new();

            let max_turns = req.max_turns.unwrap_or(self.max_tool_turns);
            for _turn in 0..max_turns {
                let _ = events.send(RunEvent::TurnStart).await;
                let body = json!({
                    "model": self.provider.model,
                    "messages": messages,
                    "temperature": self.provider.temperature,
                    "top_p": self.provider.top_p,
                    "max_tokens": self.provider.max_tokens,
                    "reasoning_effort": self.provider.reasoning_effort,
                    "tools": tools
                });

                let resp = self.post_with_retry(&client, &url, &body).await?;
                if let Some(usage) = OpenAiUsageAdapter.parse_usage_json(&resp) {
                    let _ = events.send(usage).await;
                }
                let choice = resp
                    .get("choices")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .ok_or_else(|| FlowError::Runner("provider response missing choices".into()))?;
                let msg = choice
                    .get("message")
                    .ok_or_else(|| FlowError::Runner("provider choice missing message".into()))?;

                if let Some(content) = msg.get("content").and_then(Value::as_str) {
                    if !content.is_empty() {
                        final_text.push_str(content);
                        let _ = events.send(RunEvent::TextDelta(content.to_string())).await;
                    }
                }

                let tool_calls = msg
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();

                if tool_calls.is_empty() {
                    return Ok(PhaseResult {
                        exit_code: 0,
                        output_text: final_text,
                    });
                }

                messages.push(msg.clone());

                for tc in tool_calls {
                    let id = tc.get("id").and_then(Value::as_str).unwrap_or("call_0");
                    let func = tc.get("function").unwrap_or(&Value::Null);
                    let name = func.get("name").and_then(Value::as_str).unwrap_or("");
                    if !tool_allowed(req.tool_access, name) {
                        let reason = if req.tool_access.is_read_only() {
                            "read-only access"
                        } else {
                            "allowlist"
                        };
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": tc.get("id").and_then(Value::as_str).unwrap_or("call_0"),
                            "content": format!("ERROR: tool '{name}' is not allowed by {reason}")
                        }));
                        continue;
                    }
                    let raw_args = func
                        .get("arguments")
                        .and_then(Value::as_str)
                        .unwrap_or("{}");
                    let parsed_args: Value =
                        serde_json::from_str(raw_args).unwrap_or_else(|_| json!({}));

                    let hint = ["command", "path"]
                        .iter()
                        .find_map(|k| parsed_args.get(*k).and_then(Value::as_str))
                        .map(|s| s.replace('\n', " ").chars().take(60).collect::<String>())
                        .filter(|s| !s.is_empty());

                    let _ = events
                        .send(RunEvent::ToolStart {
                            tool: name.to_string(),
                            hint,
                        })
                        .await;

                    let (tool_out, is_err) = match execute_tool_with_pre_exec(
                        &req.repo_dir,
                        name,
                        &parsed_args,
                        Some(&self.pre_exec),
                    )
                    .await
                    {
                        Ok(out) => (out, false),
                        Err(e) => (format!("ERROR: {e}"), true),
                    };

                    let _ = events
                        .send(RunEvent::ToolEnd {
                            tool: name.to_string(),
                            is_error: is_err,
                        })
                        .await;

                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": id,
                        "content": tool_out
                    }));
                }
            }

            Err(FlowError::Runner(format!(
                "native runner exceeded max_tool_turns ({})",
                max_turns
            )))
        })
    }
}

/// Returns the set of read-only tool names for the current native tool set.
fn read_only_tool_names() -> Vec<String> {
    vec![
        "read_file".to_string(),
        "list_files".to_string(),
        "grep".to_string(),
        "find".to_string(),
        "git_status".to_string(),
        "git_diff".to_string(),
    ]
}

/// Returns true when `name` is permitted by the given [`ToolAccess`] contract.
pub fn tool_allowed(access: ToolAccess, name: &str) -> bool {
    if !access.is_read_only() {
        return true;
    }
    read_only_tool_names().contains(&name.to_string())
}

/// Filters a tool schema array down to the tool names permitted by [`ToolAccess`].
pub fn filter_tool_definitions(defs: Value, access: ToolAccess) -> Value {
    if !access.is_read_only() {
        return defs;
    }
    let allowed_names = read_only_tool_names();
    let items = defs.as_array().cloned().unwrap_or_default();
    Value::Array(
        items
            .into_iter()
            .filter(|tool| {
                tool.pointer("/function/name")
                    .and_then(Value::as_str)
                    .map(|n| allowed_names.iter().any(|a| a == n))
                    .unwrap_or(true)
            })
            .collect(),
    )
}

#[cfg(test)]
mod native_runner_test {
    use super::*;

    fn runner() -> NativeOpenAiRunner {
        NativeOpenAiRunner::new("test", ProviderConfig::default())
    }

    #[test]
    fn defaults_to_25_turns() {
        assert_eq!(runner().max_tool_turns, 25);
        assert_eq!(resolve_max_tool_turns(None), 25);
    }

    #[test]
    fn clamps_cap_below_safety_max() {
        assert_eq!(resolve_max_tool_turns(Some(10)), 10);
        assert_eq!(resolve_max_tool_turns(Some(25)), 25);
        assert_eq!(runner().with_max_turns(Some(7)).max_tool_turns, 7);
    }

    #[test]
    fn clamps_cap_above_safety_max() {
        assert_eq!(
            resolve_max_tool_turns(Some(usize::MAX)),
            MAX_TOOL_TURNS_SAFETY_CAP
        );
        assert_eq!(
            runner().with_max_turns(Some(usize::MAX)).max_tool_turns,
            MAX_TOOL_TURNS_SAFETY_CAP
        );
    }

    #[test]
    fn full_access_allows_all_tools() {
        assert!(tool_allowed(ToolAccess::Full, "read_file"));
        assert!(tool_allowed(ToolAccess::Full, "write_file"));
        assert!(tool_allowed(ToolAccess::Full, "edit_file"));
        assert!(tool_allowed(ToolAccess::Full, "grep"));
        assert!(tool_allowed(ToolAccess::Full, "find"));
        assert!(tool_allowed(ToolAccess::Full, "run_cmd"));
        assert!(tool_allowed(ToolAccess::Full, "git_status"));
    }

    #[test]
    fn read_only_access_allows_only_readonly_tools() {
        // Read-only tools
        assert!(tool_allowed(ToolAccess::ReadOnly, "read_file"));
        assert!(tool_allowed(ToolAccess::ReadOnly, "list_files"));
        assert!(tool_allowed(ToolAccess::ReadOnly, "grep"));
        assert!(tool_allowed(ToolAccess::ReadOnly, "find"));
        assert!(tool_allowed(ToolAccess::ReadOnly, "git_status"));
        assert!(tool_allowed(ToolAccess::ReadOnly, "git_diff"));

        // Non-read-only tools are rejected
        assert!(!tool_allowed(ToolAccess::ReadOnly, "write_file"));
        assert!(!tool_allowed(ToolAccess::ReadOnly, "edit_file"));
        assert!(!tool_allowed(ToolAccess::ReadOnly, "append_file"));
        assert!(!tool_allowed(ToolAccess::ReadOnly, "run_cmd"));
    }

    #[test]
    fn filter_tool_definitions_full_access_keeps_all() {
        let defs = tool_definitions_json();
        let filtered = filter_tool_definitions(defs, ToolAccess::Full);
        assert_eq!(filtered.as_array().unwrap().len(), 10);
    }

    #[test]
    fn filter_tool_definitions_read_only_keeps_only_readonly() {
        let defs = tool_definitions_json();
        let filtered = filter_tool_definitions(defs, ToolAccess::ReadOnly);
        let names: Vec<String> = filtered
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                t.pointer("/function/name")
                    .and_then(Value::as_str)
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(names.len(), 6);
        assert!(names.contains(&"read_file".to_string()));
        assert!(names.contains(&"list_files".to_string()));
        assert!(names.contains(&"grep".to_string()));
        assert!(names.contains(&"find".to_string()));
        assert!(names.contains(&"git_status".to_string()));
        assert!(names.contains(&"git_diff".to_string()));
    }

    #[test]
    fn read_only_set_matches_tool_definitions_subset() {
        let expected = read_only_tool_names();
        assert_eq!(expected.len(), 6);
        assert!(expected.contains(&"read_file".to_string()));
        assert!(expected.contains(&"list_files".to_string()));
        assert!(expected.contains(&"grep".to_string()));
        assert!(expected.contains(&"find".to_string()));
        assert!(expected.contains(&"git_status".to_string()));
        assert!(expected.contains(&"git_diff".to_string()));
    }
}

#[cfg(test)]
mod usage_tests {
    use super::*;

    #[test]
    fn parses_usage_with_cached_and_reasoning_details() {
        let resp = json!({
            "usage": {
                "prompt_tokens": 23474,
                "completion_tokens": 1203,
                "prompt_tokens_details": {"cached_tokens": 512},
                "completion_tokens_details": {"reasoning_tokens": 857}
            }
        });
        assert_eq!(
            OpenAiUsageAdapter.parse_usage_json(&resp),
            Some(RunEvent::Usage {
                prompt_tokens: 23474,
                cached_tokens: 512,
                completion_tokens: 1203,
                reasoning_tokens: 857
            })
        );
    }

    #[test]
    fn tolerates_missing_or_empty_usage() {
        assert_eq!(OpenAiUsageAdapter.parse_usage_json(&json!({})), None);
        assert_eq!(
            OpenAiUsageAdapter
                .parse_usage_json(&json!({"usage": {"prompt_tokens": 10, "completion_tokens": 2}})),
            Some(RunEvent::Usage {
                prompt_tokens: 10,
                cached_tokens: 0,
                completion_tokens: 2,
                reasoning_tokens: 0
            })
        );
        assert_eq!(
            OpenAiUsageAdapter.parse_usage_json(&json!({"usage": {}})),
            None
        );
    }
}
