use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::config::ProviderConfig;
use crate::error::FlowError;
use crate::policy::harriet::HarrietPolicyGate;
use crate::runners::tools::{execute_tool_with_policy, tool_definitions_json};
use crate::runners::{BoxFuture, PhaseRequest, PhaseResult, PhaseRunner, RunEvent};

#[derive(Debug, Clone)]
pub struct NativeOpenAiRunner {
    pub name_label: String,
    pub provider: ProviderConfig,
    pub max_tool_turns: usize,
    pub api_key: Option<String>,
    pub policy: Option<HarrietPolicyGate>,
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
            max_tool_turns: 20,
            api_key,
            policy: None,
        }
    }

    pub fn with_policy(mut self, policy: HarrietPolicyGate) -> Self {
        self.policy = Some(policy);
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
            let tools =
                filter_tool_definitions(tool_definitions_json(), req.tools_allowlist.as_deref());
            let mut final_text = String::new();

            for _turn in 0..self.max_tool_turns {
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
                if let Some(usage) = parse_usage(&resp) {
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
                    if !tool_allowed(req.tools_allowlist.as_deref(), name) {
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": tc.get("id").and_then(Value::as_str).unwrap_or("call_0"),
                            "content": format!("ERROR: tool '{name}' is not allowed by tools_allowlist")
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

                    let (tool_out, is_err) = match execute_tool_with_policy(
                        &req.repo_dir,
                        name,
                        &parsed_args,
                        self.policy.as_ref(),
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
                self.max_tool_turns
            )))
        })
    }
}

/// Returns true when `name` is permitted by the allowlist (`None` allows all).
/// The allowlist is a comma-separated list of tool names.
pub fn tool_allowed(allowlist: Option<&str>, name: &str) -> bool {
    match allowlist {
        None => true,
        Some(list) => list.split(',').map(str::trim).any(|t| t == name),
    }
}

/// Filters a tool schema array down to the allowlisted tool names.
pub fn filter_tool_definitions(defs: Value, allowlist: Option<&str>) -> Value {
    let Some(list) = allowlist else {
        return defs;
    };
    let items = defs.as_array().cloned().unwrap_or_default();
    Value::Array(
        items
            .into_iter()
            .filter(|tool| {
                tool.pointer("/function/name")
                    .and_then(Value::as_str)
                    .map(|n| tool_allowed(Some(list), n))
                    .unwrap_or(true)
            })
            .collect(),
    )
}

/// Extracts the server-reported token usage from an OpenAI-compatible response.
/// Cached and reasoning counts are optional and default to zero.
pub fn parse_usage(resp: &Value) -> Option<RunEvent> {
    let usage = resp.get("usage")?;
    let prompt = usage
        .get("prompt_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let completion = usage
        .get("completion_tokens")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if prompt == 0 && completion == 0 {
        return None;
    }
    let cached = usage
        .pointer("/prompt_tokens_details/cached_tokens")
        .or_else(|| usage.get("cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let reasoning = usage
        .pointer("/completion_tokens_details/reasoning_tokens")
        .or_else(|| usage.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some(RunEvent::Usage {
        prompt_tokens: prompt,
        cached_tokens: cached,
        completion_tokens: completion,
        reasoning_tokens: reasoning,
    })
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
            parse_usage(&resp),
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
        assert_eq!(parse_usage(&json!({})), None);
        assert_eq!(
            parse_usage(&json!({"usage": {"prompt_tokens": 10, "completion_tokens": 2}})),
            Some(RunEvent::Usage {
                prompt_tokens: 10,
                cached_tokens: 0,
                completion_tokens: 2,
                reasoning_tokens: 0
            })
        );
        assert_eq!(parse_usage(&json!({"usage": {}})), None);
    }
}
