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
        extract_usage_from_obj(val.get("usage")?)
    }
}

/// Adapter for `pi --mode json` NDJSON events (`message_end`, `turn_end`, `agent_end`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PiDevUsageAdapter;

impl UsageAdapter for PiDevUsageAdapter {
    fn parse_usage_json(&self, val: &Value) -> Option<RunEvent> {
        let ev_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        if !matches!(ev_type, "message_end" | "turn_end" | "agent_end" | "usage") {
            return None;
        }
        let usage = val
            .get("usage")
            .or_else(|| val.pointer("/message/usage"))
            .or_else(|| val.pointer("/assistantMessage/usage"))?;
        extract_usage_from_obj(usage)
    }
}

/// Adapter for generic CLI coding agents (`agy`, `codex`, `opencode`) emitting JSON lines with `usage`.
#[derive(Debug, Clone, Copy, Default)]
pub struct GenericCliUsageAdapter;

impl UsageAdapter for GenericCliUsageAdapter {
    fn parse_usage_json(&self, val: &Value) -> Option<RunEvent> {
        let usage = val
            .get("usage")
            .or_else(|| val.pointer("/stats/usage"))
            .or_else(|| val.pointer("/message/usage"))?;
        extract_usage_from_obj(usage)
    }
}

pub fn extract_usage_from_obj(usage: &Value) -> Option<RunEvent> {
    let prompt = usage
        .get("prompt_tokens")
        .or_else(|| usage.get("input_tokens"))
        .or_else(|| usage.get("input"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let completion = usage
        .get("completion_tokens")
        .or_else(|| usage.get("output_tokens"))
        .or_else(|| usage.get("output"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if prompt == 0 && completion == 0 {
        return None;
    }
    let cached = usage
        .pointer("/prompt_tokens_details/cached_tokens")
        .or_else(|| usage.get("cached_tokens"))
        .or_else(|| usage.get("cache_read_input_tokens"))
        .or_else(|| usage.get("cacheRead"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let reasoning = usage
        .pointer("/completion_tokens_details/reasoning_tokens")
        .or_else(|| usage.get("reasoning_tokens"))
        .or_else(|| usage.get("thinkingTokens"))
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
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pidev_adapter_parses_message_end_usage() {
        let adapter = PiDevUsageAdapter;
        let line = r#"{"type":"message_end","message":{"role":"assistant","usage":{"input":12400,"output":620,"cacheRead":9800,"thinkingTokens":210}}}"#;
        assert_eq!(
            adapter.parse_usage_line(line),
            Some(RunEvent::Usage {
                prompt_tokens: 12400,
                cached_tokens: 9800,
                completion_tokens: 620,
                reasoning_tokens: 210,
            })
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
