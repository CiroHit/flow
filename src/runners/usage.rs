use serde_json::Value;

use crate::runners::RunEvent;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
}

impl TokenUsage {
    pub fn add_assign_counts(&mut self, prompt: u64, cached: u64, completion: u64, reasoning: u64) {
        self.prompt_tokens += prompt;
        self.cached_tokens += cached;
        self.completion_tokens += completion;
        self.reasoning_tokens += reasoning;
    }

    pub fn is_empty(&self) -> bool {
        self.prompt_tokens == 0 && self.completion_tokens == 0
    }

    /// Total tokens billed against `--token-budget` (prompt + completion).
    pub fn total_tokens(&self) -> u64 {
        self.prompt_tokens.saturating_add(self.completion_tokens)
    }
}

/// Adapter trait for extracting token usage from coding-agent / LLM runner outputs.
pub trait UsageAdapter: Send + Sync {
    fn parse_usage_json(&self, val: &Value) -> Option<RunEvent>;

    fn parse_usage_line(&self, line: &str) -> Option<RunEvent> {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            return None;
        }
        let val: Value = serde_json::from_str(trimmed).ok()?;
        self.parse_usage_json(&val)
    }
}

/// Adapter for OpenAI-compatible JSON responses (`usage.prompt_tokens`, etc.).
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenAiUsageAdapter;

impl UsageAdapter for OpenAiUsageAdapter {
    fn parse_usage_json(&self, val: &Value) -> Option<RunEvent> {
        let usage = val.get("usage").or_else(|| val.get("usageMetadata"))?;
        extract_usage_from_obj(usage)
    }
}

/// Adapter for `pi --mode json` NDJSON events (`message_end`, `turn_end`, `agent_end`).
///
/// `message_end` carries per-message usage that is cumulative: `agent_end`
/// repeats the final snapshot at the end of the run. To avoid double
/// counting, per-message usage is tracked as deltas (current snapshot minus
/// previous one) and emitted immediately; `agent_end` is a no-op because its
/// snapshot is already covered by the `message_end` deltas. `turn_end`
/// repeats usage per turn and is ignored entirely.
#[derive(Debug, Default)]
pub struct PiDevUsageAdapter {
    /// Last cumulative snapshot seen on a `message_end` event.
    last_message_snapshot: std::sync::Mutex<Option<RawUsage>>,
}

/// Raw (un-normalized) usage counters extracted from a pi usage object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RawUsage {
    prompt: u64,
    completion: u64,
    cached: u64,
    reasoning: u64,
}

impl RawUsage {
    fn delta_since(&self, prev: &RawUsage) -> RawUsage {
        RawUsage {
            prompt: self.prompt.saturating_sub(prev.prompt),
            completion: self.completion.saturating_sub(prev.completion),
            cached: self.cached.saturating_sub(prev.cached),
            reasoning: self.reasoning.saturating_sub(prev.reasoning),
        }
    }

    /// Normalize to the OpenAI convention where `prompt_tokens` includes
    /// cached tokens (pi reports `input` excluding cached reads).
    fn to_event(self) -> RunEvent {
        RunEvent::Usage {
            prompt_tokens: self.prompt.saturating_add(self.cached),
            cached_tokens: self.cached,
            completion_tokens: self.completion,
            reasoning_tokens: self.reasoning,
        }
    }
}

impl UsageAdapter for PiDevUsageAdapter {
    fn parse_usage_json(&self, val: &Value) -> Option<RunEvent> {
        let ev_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        if !matches!(ev_type, "message_end" | "agent_end" | "usage") {
            return None;
        }
        let usage = val
            .get("usage")
            .or_else(|| val.pointer("/message/usage"))
            .or_else(|| val.pointer("/assistantMessage/usage"))?;
        let raw = extract_raw_usage(usage)?;
        match ev_type {
            // `message_end` snapshots are cumulative per stream: emit the
            // delta since the previous snapshot so totals never double count.
            "message_end" => {
                let mut prev = self.last_message_snapshot.lock().ok()?;
                let delta = match prev.as_ref() {
                    Some(p) => raw.delta_since(p),
                    None => raw,
                };
                *prev = Some(raw);
                Some(delta.to_event())
            }
            // `agent_end` repeats the cumulative final snapshot already
            // accounted for by the `message_end` deltas: ignore it.
            // `usage` is a standalone (non-cumulative) event: emit as-is.
            "agent_end" => None,
            _ => Some(raw.to_event()),
        }
    }
}

/// Adapter for generic CLI coding agents (`agy`, `codex`, `opencode`) emitting JSON lines with `usage`.
#[derive(Debug, Clone, Copy, Default)]
pub struct GenericCliUsageAdapter;

impl UsageAdapter for GenericCliUsageAdapter {
    fn parse_usage_json(&self, val: &Value) -> Option<RunEvent> {
        let candidates = [
            val.get("usage"),
            val.pointer("/stats/usage"),
            val.pointer("/message/usage"),
            val.pointer("/result/usage"),
            val.pointer("/data/usage"),
            val.pointer("/part/tokens"),
            val.get("tokens"),
            val.get("token_usage"),
            val.get("usageMetadata"),
            val.get("stats"),
            Some(val),
        ];
        for candidate in candidates.into_iter().flatten() {
            if let Some(ev) = extract_usage_from_obj(candidate) {
                return Some(ev);
            }
        }
        None
    }
}

pub fn extract_usage_from_obj(usage: &Value) -> Option<RunEvent> {
    let raw = extract_raw_usage(usage)?;
    Some(RunEvent::Usage {
        prompt_tokens: raw.prompt,
        cached_tokens: raw.cached,
        completion_tokens: raw.completion,
        reasoning_tokens: raw.reasoning,
    })
}

/// Extract raw (un-normalized) usage counters from a JSON usage object.
fn extract_raw_usage(usage: &Value) -> Option<RawUsage> {
    let prompt = usage
        .get("prompt_tokens")
        .or_else(|| usage.get("input_tokens"))
        .or_else(|| usage.get("input"))
        .or_else(|| usage.get("inputTokens"))
        .or_else(|| usage.get("promptTokens"))
        .or_else(|| usage.get("prompt_token_count"))
        .or_else(|| usage.get("promptTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let completion = usage
        .get("completion_tokens")
        .or_else(|| usage.get("output_tokens"))
        .or_else(|| usage.get("output"))
        .or_else(|| usage.get("outputTokens"))
        .or_else(|| usage.get("completionTokens"))
        .or_else(|| usage.get("candidates_token_count"))
        .or_else(|| usage.get("candidatesTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cached = usage
        .pointer("/prompt_tokens_details/cached_tokens")
        .or_else(|| usage.pointer("/input_tokens_details/cached_tokens"))
        .or_else(|| usage.get("cached_tokens"))
        .or_else(|| usage.get("cachedTokens"))
        .or_else(|| usage.get("cache_read_input_tokens"))
        .or_else(|| usage.get("cached_content_token_count"))
        .or_else(|| usage.get("cachedContentTokenCount"))
        .or_else(|| usage.get("cacheRead"))
        .or_else(|| usage.pointer("/cache/read"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let reasoning = usage
        .pointer("/completion_tokens_details/reasoning_tokens")
        .or_else(|| usage.pointer("/output_tokens_details/reasoning_tokens"))
        .or_else(|| usage.get("reasoning_tokens"))
        .or_else(|| usage.get("reasoningTokens"))
        .or_else(|| usage.get("reasoning"))
        .or_else(|| usage.get("thinkingTokens"))
        .or_else(|| usage.get("thinking_tokens"))
        .or_else(|| usage.get("thoughts_token_count"))
        .or_else(|| usage.get("thoughtsTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if prompt == 0 && completion == 0 && cached == 0 && reasoning == 0 {
        return None;
    }
    Some(RawUsage {
        prompt,
        completion,
        cached,
        reasoning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pidev_adapter_ignores_agent_end_snapshot_already_covered_by_message_end() {
        let adapter = PiDevUsageAdapter::default();
        // agent_end repeats the cumulative final snapshot: emitting it after
        // message_end deltas would double count, so it yields None.
        let line = r#"{"type":"agent_end","usage":{"input":12400,"output":620,"cacheRead":9800,"thinkingTokens":210}}"#;
        assert_eq!(
            adapter.parse_usage_line(line),
            None,
            "agent_end must not double count usage already reported on message_end"
        );
    }

    #[test]
    fn pidev_adapter_parses_message_end_usage() {
        let adapter = PiDevUsageAdapter::default();
        let line = r#"{"type":"message_end","usage":{"input":100,"output":10,"cacheRead":50}}"#;
        // prompt_tokens = input + cacheRead (pi `input` excludes cached reads).
        assert_eq!(
            adapter.parse_usage_line(line),
            Some(RunEvent::Usage {
                prompt_tokens: 150,
                cached_tokens: 50,
                completion_tokens: 10,
                reasoning_tokens: 0,
            })
        );
    }

    #[test]
    fn pidev_adapter_emits_deltas_for_cumulative_message_end_snapshots() {
        let adapter = PiDevUsageAdapter::default();
        // First cumulative snapshot: emitted in full (normalized).
        assert_eq!(
            adapter.parse_usage_line(
                r#"{"type":"message_end","usage":{"input":100,"output":10,"cacheRead":50}}"#
            ),
            Some(RunEvent::Usage {
                prompt_tokens: 150,
                cached_tokens: 50,
                completion_tokens: 10,
                reasoning_tokens: 0,
            })
        );
        // Second cumulative snapshot: only the delta is emitted, so the
        // message_end + agent_end overlap never double counts.
        assert_eq!(
            adapter.parse_usage_line(
                r#"{"type":"message_end","usage":{"input":300,"output":40,"cacheRead":150}}"#
            ),
            Some(RunEvent::Usage {
                prompt_tokens: 300, // (300 - 100) + (150 - 50)
                cached_tokens: 100,
                completion_tokens: 30,
                reasoning_tokens: 0,
            })
        );
        // Final snapshot on agent_end is ignored (already accounted for).
        assert_eq!(
            adapter.parse_usage_line(
                r#"{"type":"agent_end","usage":{"input":300,"output":40,"cacheRead":150}}"#
            ),
            None
        );
    }

    #[test]
    fn pidev_adapter_ignores_turn_end_events() {
        let adapter = PiDevUsageAdapter::default();
        let line = r#"{"type":"turn_end","usage":{"input":100,"output":10,"cacheRead":50}}"#;
        assert_eq!(
            adapter.parse_usage_line(line),
            None,
            "turn_end must not emit usage"
        );
    }

    #[test]
    fn generic_cli_adapter_parses_nested_usage_or_ignores_plain_text() {
        let adapter = GenericCliUsageAdapter;
        assert_eq!(adapter.parse_usage_line("plain log line"), None);
        let line = r#"{"type":"done","usage":{"input_tokens":5000,"output_tokens":400,"cache_read_input_tokens":3000}}"#;
        assert_eq!(
            adapter.parse_usage_line(line),
            Some(RunEvent::Usage {
                prompt_tokens: 5000,
                cached_tokens: 3000,
                completion_tokens: 400,
                reasoning_tokens: 0,
            })
        );
    }

    #[test]
    fn generic_cli_adapter_parses_opencode_and_gemini_and_flat_usage() {
        let adapter = GenericCliUsageAdapter;
        let opencode = r#"{"type":"step_finish","part":{"tokens":{"input":420,"output":85,"reasoning":30,"cache":{"read":200}}}}"#;
        assert_eq!(
            adapter.parse_usage_line(opencode),
            Some(RunEvent::Usage {
                prompt_tokens: 420,
                cached_tokens: 200,
                completion_tokens: 85,
                reasoning_tokens: 30,
            })
        );
        let gemini = r#"{"usageMetadata":{"promptTokenCount":900,"candidatesTokenCount":120,"cachedContentTokenCount":300,"thoughtsTokenCount":40}}"#;
        assert_eq!(
            adapter.parse_usage_line(gemini),
            Some(RunEvent::Usage {
                prompt_tokens: 900,
                cached_tokens: 300,
                completion_tokens: 120,
                reasoning_tokens: 40,
            })
        );
        let flat =
            r#"{"input_tokens":50,"output_tokens":15,"reasoning_tokens":5,"cached_tokens":10}"#;
        assert_eq!(
            adapter.parse_usage_line(flat),
            Some(RunEvent::Usage {
                prompt_tokens: 50,
                cached_tokens: 10,
                completion_tokens: 15,
                reasoning_tokens: 5,
            })
        );
    }

    #[test]
    fn openai_adapter_parses_standard_usage() {
        let adapter = OpenAiUsageAdapter;
        let val = json!({
            "usage": {
                "prompt_tokens": 1000,
                "completion_tokens": 200,
                "prompt_tokens_details": {"cached_tokens": 500},
                "completion_tokens_details": {"reasoning_tokens": 80}
            }
        });
        assert_eq!(
            adapter.parse_usage_json(&val),
            Some(RunEvent::Usage {
                prompt_tokens: 1000,
                cached_tokens: 500,
                completion_tokens: 200,
                reasoning_tokens: 80,
            })
        );
    }
}
