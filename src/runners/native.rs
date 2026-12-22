use std::collections::{HashMap, HashSet};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

use crate::config::{HookConfig, ProviderConfig};
use crate::error::FlowError;
use crate::runners::tools::{execute_tool_with_pre_exec, tool_definitions_json};
use crate::runners::usage::{OpenAiUsageAdapter, UsageAdapter};
use crate::runners::{BoxFuture, PhaseRequest, PhaseResult, PhaseRunner, RunEvent, ToolAccess};

/// Default tool-turn cap applied when no explicit cap is configured.
pub const DEFAULT_MAX_TOOL_TURNS: usize = 25;
/// Hard safety cap: configured turn limits are clamped to this maximum.
pub const MAX_TOOL_TURNS_SAFETY_CAP: usize = 100;
/// Number of most-recent assistant tool-call turns kept verbatim before pruning older outputs.
pub const KEEP_RECENT_TOOL_TURNS: usize = 3;
/// Older tool results exceeding this character threshold are replaced with a compact stub.
pub const PRUNE_TOOL_OUTPUT_CHARS: usize = 400;

const READ_ONLY_TOOL_NAMES: &[&str] = &[
    "read_file",
    "list_files",
    "grep",
    "find",
    "git_status",
    "git_diff",
];

/// Dynamic section headings emitted at the tail of packed prompts.
/// Everything before the earliest match is sent as `role: "system"` so
/// OpenAI-compatible servers can maximize prefix/KV cache reuse.
const DYNAMIC_SECTION_MARKERS: &[&str] = &[
    "\n## Active Task",
    "\n## PROGRESS.md",
    "\n## Verify Feedback",
    "\n## Last Verify Failure",
    "\n## Goal",
    "\n## Task",
];

/// Splits a prompt into an optional static `system` prefix and a dynamic `user` suffix.
/// When no dynamic marker is found (or the prefix is empty), returns `(None, prompt)`.
pub fn split_system_user_prompt(prompt: &str) -> (Option<&str>, &str) {
    let mut earliest: Option<usize> = None;
    for marker in DYNAMIC_SECTION_MARKERS {
        if let Some(pos) = prompt.find(marker) {
            if earliest.is_none_or(|cur| pos < cur) {
                earliest = Some(pos);
            }
        }
    }
    if let Some(pos) = earliest {
        let sys = prompt[..pos].trim_end();
        let user = prompt[pos + 1..].trim_start();
        if !sys.is_empty() && !user.is_empty() {
            return (Some(sys), user);
        }
    }
    (None, prompt)
}

/// Resolves the effective `reasoning_effort` value for a request.
///
/// Honors `req_thinking` explicitly:
/// - `"off"` / `"none"` -> `None` (field omitted so reasoning tokens are not spent)
/// - `"minimal"` -> `Some("low")`
/// - other explicit values -> forwarded verbatim
/// - `None` or empty -> falls back to `provider_default` (applying the same normalization)
pub fn resolve_reasoning_effort<'a>(
    req_thinking: Option<&'a str>,
    provider_default: &'a str,
) -> Option<&'a str> {
    let normalize = |raw: &'a str| -> Option<&'a str> {
        let t = raw.trim();
        if t.is_empty() || t.eq_ignore_ascii_case("off") || t.eq_ignore_ascii_case("none") {
            None
        } else if t.eq_ignore_ascii_case("minimal") {
            Some("low")
        } else {
            Some(t)
        }
    };
    match req_thinking.map(str::trim) {
        Some(t) if !t.is_empty() => normalize(t),
        _ => normalize(provider_default),
    }
}

fn tool_call_label(tc: &Value) -> String {
    let func = tc.get("function").unwrap_or(&Value::Null);
    let name = func.get("name").and_then(Value::as_str).unwrap_or("tool");
    let raw_args = func.get("arguments").and_then(Value::as_str).unwrap_or("");
    if let Ok(args) = serde_json::from_str::<Value>(raw_args) {
        if let Some(detail) = ["path", "command", "pattern"]
            .iter()
            .find_map(|k| args.get(*k).and_then(Value::as_str))
            .filter(|s| !s.is_empty())
        {
            let compact: String = detail.replace('\n', " ").chars().take(60).collect();
            return format!("{name}:{compact}");
        }
    }
    name.to_string()
}

/// Compacts older tool result payloads beyond the rolling window while preserving
/// every OpenAI `tool_call` / `tool_result` pair (`role: "tool"` + `tool_call_id`).
/// Returns the set of `tool_call_id`s whose contents are truncated.
pub fn prune_old_tool_results(
    messages: &mut [Value],
    keep_recent_turns: usize,
    max_chars: usize,
) -> HashSet<String> {
    let assistant_indices: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let is_assistant = m.get("role").and_then(Value::as_str) == Some("assistant");
            let has_calls = m
                .get("tool_calls")
                .and_then(Value::as_array)
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if is_assistant && has_calls {
                Some(i)
            } else {
                None
            }
        })
        .collect();

    if assistant_indices.len() <= keep_recent_turns {
        return HashSet::new();
    }

    let cutoff = assistant_indices.len() - keep_recent_turns;
    let mut old_calls: HashMap<String, String> = HashMap::new();
    for &idx in &assistant_indices[..cutoff] {
        if let Some(calls) = messages[idx].get("tool_calls").and_then(Value::as_array) {
            for tc in calls {
                if let Some(id) = tc.get("id").and_then(Value::as_str) {
                    old_calls.insert(id.to_string(), tool_call_label(tc));
                }
            }
        }
    }

    let mut pruned_ids = HashSet::new();
    for msg in messages.iter_mut() {
        if msg.get("role").and_then(Value::as_str) != Some("tool") {
            continue;
        }
        let id = match msg.get("tool_call_id").and_then(Value::as_str) {
            Some(id) if old_calls.contains_key(id) => id.to_string(),
            _ => continue,
        };
        let content = msg.get("content").and_then(Value::as_str).unwrap_or("");
        if content.starts_with("[output truncated:") {
            pruned_ids.insert(id);
            continue;
        }
        let char_len = content.chars().count();
        if char_len > max_chars {
            let label = &old_calls[&id];
            msg["content"] = Value::String(format!("[output truncated: {label}, {char_len} chars]"));
            pruned_ids.insert(id);
        }
    }
    pruned_ids
}

fn normalize_cache_path(path: &str) -> String {
    let trimmed = path.trim();
    trimmed.strip_prefix("./").unwrap_or(trimmed).to_string()
}

type ReadFileCacheKey = (String, Option<u64>, Option<u64>);

struct ReadCacheEntry {
    turn: usize,
    tool_call_id: String,
}

fn read_file_cache_key(args: &Value) -> Option<ReadFileCacheKey> {
    let path = args.get("path").and_then(Value::as_str)?;
    let offset = args.get("offset").and_then(Value::as_u64);
    let limit = args.get("limit").and_then(Value::as_u64);
    Some((normalize_cache_path(path), offset, limit))
}

enum PlannedCall {
    Immediate {
        id: String,
        name: String,
        hint: Option<String>,
        output: String,
        is_err: bool,
    },
    Execute {
        id: String,
        name: String,
        parsed_args: Value,
        hint: Option<String>,
        is_read_only: bool,
        read_key: Option<ReadFileCacheKey>,
    },
}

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

            let mut messages = match split_system_user_prompt(&req.prompt) {
                (Some(sys), user) => vec![
                    json!({ "role": "system", "content": sys }),
                    json!({ "role": "user", "content": user }),
                ],
                (None, user) => vec![json!({ "role": "user", "content": user })],
            };
            let tools = filter_tool_definitions(tool_definitions_json(), req.tool_access);
            let mut final_text = String::new();
            let mut read_cache: HashMap<ReadFileCacheKey, ReadCacheEntry> = HashMap::new();
            let reasoning_effort =
                resolve_reasoning_effort(req.thinking.as_deref(), &self.provider.reasoning_effort);

            let max_turns = req.max_turns.unwrap_or(self.max_tool_turns);
            for turn in 0..max_turns {
                if turn > 0 {
                    let pruned = prune_old_tool_results(
                        &mut messages,
                        KEEP_RECENT_TOOL_TURNS,
                        PRUNE_TOOL_OUTPUT_CHARS,
                    );
                    if !pruned.is_empty() {
                        read_cache.retain(|_, entry| !pruned.contains(&entry.tool_call_id));
                    }
                }

                let _ = events.send(RunEvent::TurnStart).await;
                let mut body = json!({
                    "model": self.provider.model,
                    "messages": messages,
                    "temperature": self.provider.temperature,
                    "top_p": self.provider.top_p,
                    "max_tokens": self.provider.max_tokens,
                    "tools": tools
                });
                if let Some(effort) = reasoning_effort {
                    body["reasoning_effort"] = Value::String(effort.to_string());
                }
                if let Some(cache_prompt) = self.provider.cache_prompt {
                    body["cache_prompt"] = Value::Bool(cache_prompt);
                }

                let resp = self.post_with_retry(&client, &url, &body).await?;
                if let Some(usage) = OpenAiUsageAdapter.parse_usage_json(&resp) {
                    let _ = events.send(usage).await;
                }
                let choice = resp
                    .get("choices")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .ok_or_else(|| FlowError::Runner("provider response missing choices".into()))?;
                let finish_reason = choice
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .unwrap_or("");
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

                // Pre-validate each tool call (access check, JSON parsing, finish_reason=length).
                let mut planned: Vec<PlannedCall> = Vec::with_capacity(tool_calls.len());
                for tc in &tool_calls {
                    let id = tc
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("call_0")
                        .to_string();
                    let func = tc.get("function").unwrap_or(&Value::Null);
                    let name = func
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if !tool_allowed(req.tool_access, &name) {
                        let reason = if req.tool_access.is_read_only() {
                            "read-only access"
                        } else {
                            "allowlist"
                        };
                        planned.push(PlannedCall::Immediate {
                            id,
                            name: name.clone(),
                            hint: None,
                            output: format!("ERROR: tool '{name}' is not allowed by {reason}"),
                            is_err: true,
                        });
                        continue;
                    }

                    let raw_args = func
                        .get("arguments")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let parsed_args = if raw_args.trim().is_empty() {
                        if finish_reason == "length" {
                            planned.push(PlannedCall::Immediate {
                                id,
                                name: name.clone(),
                                hint: None,
                                output: format!(
                                    "ERROR: tool '{name}' arguments were truncated (finish_reason=length / max_tokens reached). Re-issue with smaller arguments or split the edit."
                                ),
                                is_err: true,
                            });
                            continue;
                        }
                        json!({})
                    } else {
                        match serde_json::from_str::<Value>(raw_args) {
                            Ok(v) => v,
                            Err(e) => {
                                let output = if finish_reason == "length" {
                                    format!(
                                        "ERROR: tool '{name}' arguments were truncated (finish_reason=length / max_tokens reached): {e}. Re-issue with smaller arguments or split the edit."
                                    )
                                } else {
                                    format!("ERROR: invalid JSON arguments for tool '{name}': {e}")
                                };
                                planned.push(PlannedCall::Immediate {
                                    id,
                                    name,
                                    hint: None,
                                    output,
                                    is_err: true,
                                });
                                continue;
                            }
                        }
                    };

                    // Preserve full untruncated command/path hint for verify matching (PERF-11).
                    let hint = ["command", "path"]
                        .iter()
                        .find_map(|k| parsed_args.get(*k).and_then(Value::as_str))
                        .map(|s| s.replace('\n', " "))
                        .filter(|s| !s.is_empty());

                    let is_read_only = read_only_tool_names().contains(&name.as_str());
                    let read_key = if name == "read_file" {
                        read_file_cache_key(&parsed_args)
                    } else {
                        None
                    };

                    planned.push(PlannedCall::Execute {
                        id,
                        name,
                        parsed_args,
                        hint,
                        is_read_only,
                        read_key,
                    });
                }

                // Execute consecutive read-only calls in parallel preserving order;
                // mutating/shell calls run sequentially and flush preceding batches.
                let mut results: Vec<(String, String)> = Vec::with_capacity(planned.len());
                let mut i = 0;
                while i < planned.len() {
                    match &planned[i] {
                        PlannedCall::Immediate {
                            id,
                            name,
                            hint,
                            output,
                            is_err,
                        } => {
                            let _ = events
                                .send(RunEvent::ToolStart {
                                    tool: name.clone(),
                                    hint: hint.clone(),
                                })
                                .await;
                            let _ = events
                                .send(RunEvent::ToolEnd {
                                    tool: name.clone(),
                                    is_error: *is_err,
                                })
                                .await;
                            results.push((id.clone(), output.clone()));
                            i += 1;
                        }
                        PlannedCall::Execute {
                            is_read_only: true, ..
                        } => {
                            let batch_start = i;
                            while i < planned.len() {
                                if matches!(
                                    &planned[i],
                                    PlannedCall::Execute {
                                        is_read_only: true,
                                        ..
                                    }
                                ) {
                                    i += 1;
                                } else {
                                    break;
                                }
                            }
                            let batch = &planned[batch_start..i];
                            let mut batch_outputs: Vec<Option<(String, String, bool, Option<ReadFileCacheKey>)>> =
                                vec![None; batch.len()];
                            let mut join_set = JoinSet::new();

                            for (offset, call) in batch.iter().enumerate() {
                                let PlannedCall::Execute {
                                    id,
                                    name,
                                    parsed_args,
                                    hint,
                                    read_key,
                                    ..
                                } = call
                                else {
                                    continue;
                                };
                                let _ = events
                                    .send(RunEvent::ToolStart {
                                        tool: name.clone(),
                                        hint: hint.clone(),
                                    })
                                    .await;

                                // Deduplicate identical read_file calls within a step when unmodified.
                                if let Some(key) = read_key {
                                    if let Some(prev) = read_cache.get(key) {
                                        let range_desc = match (key.1, key.2) {
                                            (Some(off), Some(lim)) => {
                                                format!(" (offset={off}, limit={lim})")
                                            }
                                            (Some(off), None) => format!(" (offset={off})"),
                                            (None, Some(lim)) => format!(" (limit={lim})"),
                                            (None, None) => String::new(),
                                        };
                                        let stub = format!(
                                            "[read_file deduplicated: {}{range_desc} unchanged since turn {}; refer to earlier result]",
                                            key.0,
                                            prev.turn + 1
                                        );
                                        batch_outputs[offset] =
                                            Some((id.clone(), stub, false, None));
                                        continue;
                                    }
                                }

                                let repo_dir = req.repo_dir.clone();
                                let tool_name = name.clone();
                                let args = parsed_args.clone();
                                let pre_exec = self.pre_exec.clone();
                                let call_id = id.clone();
                                let rk = read_key.clone();
                                join_set.spawn(async move {
                                    let (out, is_err) = match execute_tool_with_pre_exec(
                                        &repo_dir,
                                        &tool_name,
                                        &args,
                                        Some(&pre_exec),
                                    )
                                    .await
                                    {
                                        Ok(out) => (out, false),
                                        Err(e) => (format!("ERROR: {e}"), true),
                                    };
                                    (offset, call_id, tool_name, out, is_err, rk)
                                });
                            }

                            while let Some(joined) = join_set.join_next().await {
                                match joined {
                                    Ok((offset, call_id, _tool_name, out, is_err, rk)) => {
                                        batch_outputs[offset] = Some((call_id, out, is_err, rk));
                                    }
                                    Err(e) => {
                                        return Err(FlowError::Runner(format!(
                                            "parallel tool task panicked: {e}"
                                        )));
                                    }
                                }
                            }

                            for (offset, item) in batch_outputs.into_iter().enumerate() {
                                let (call_id, out, is_err, rk) = item.expect("batch output filled");
                                let tool_name = match &batch[offset] {
                                    PlannedCall::Execute { name, .. } => name.clone(),
                                    PlannedCall::Immediate { name, .. } => name.clone(),
                                };
                                let _ = events
                                    .send(RunEvent::ToolEnd {
                                        tool: tool_name,
                                        is_error: is_err,
                                    })
                                    .await;
                                if !is_err {
                                    if let Some(key) = rk {
                                        read_cache.insert(
                                            key,
                                            ReadCacheEntry {
                                                turn,
                                                tool_call_id: call_id.clone(),
                                            },
                                        );
                                    }
                                }
                                results.push((call_id, out));
                            }
                        }
                        PlannedCall::Execute {
                            id,
                            name,
                            parsed_args,
                            hint,
                            is_read_only: false,
                            ..
                        } => {
                            let _ = events
                                .send(RunEvent::ToolStart {
                                    tool: name.clone(),
                                    hint: hint.clone(),
                                })
                                .await;

                            let (tool_out, is_err) = match execute_tool_with_pre_exec(
                                &req.repo_dir,
                                name,
                                parsed_args,
                                Some(&self.pre_exec),
                            )
                            .await
                            {
                                Ok(out) => (out, false),
                                Err(e) => (format!("ERROR: {e}"), true),
                            };

                            // Invalidate read_file cache on mutating/shell tool calls.
                            if name == "run_cmd" {
                                read_cache.clear();
                            } else if let Some(p) = parsed_args.get("path").and_then(Value::as_str)
                            {
                                let norm = normalize_cache_path(p);
                                read_cache.retain(|(cached_path, _, _), _| cached_path != &norm);
                            } else {
                                read_cache.clear();
                            }

                            let _ = events
                                .send(RunEvent::ToolEnd {
                                    tool: name.clone(),
                                    is_error: is_err,
                                })
                                .await;

                            results.push((id.clone(), tool_out));
                            i += 1;
                        }
                    }
                }

                for (call_id, tool_out) in results {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": call_id,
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
fn read_only_tool_names() -> &'static [&'static str] {
    READ_ONLY_TOOL_NAMES
}

/// Returns true when `name` is permitted by the given [`ToolAccess`] contract.
pub fn tool_allowed(access: ToolAccess, name: &str) -> bool {
    if !access.is_read_only() {
        return true;
    }
    read_only_tool_names().contains(&name)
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
                    .map(|n| allowed_names.contains(&n))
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
        assert!(expected.contains(&"read_file"));
        assert!(expected.contains(&"list_files"));
        assert!(expected.contains(&"grep"));
        assert!(expected.contains(&"find"));
        assert!(expected.contains(&"git_status"));
        assert!(expected.contains(&"git_diff"));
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
