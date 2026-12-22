//! Engine-owned run control state: collects turn/token counters and bash/edit
//! tracking from the runner event stream.

use crate::runners::RunEvent;

fn is_shell_tool(tool: &str) -> bool {
    matches!(tool, "bash" | "run_cmd")
}

fn is_edit_tool(tool: &str) -> bool {
    matches!(
        tool,
        "edit" | "edit_file" | "write" | "write_file" | "append_file"
    )
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunControlState {
    pub turns: usize,
    pub tool_calls: usize,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
    pub llm_ttft_ms: u64,
    pub last_bash_ok_cmd: Option<String>,
    pub edited_after_bash: bool,
    /// Bash command hint seen at ToolStart, not yet confirmed by ToolEnd.
    pending_bash_cmd: Option<String>,
}

impl RunControlState {
    pub fn on_turn_start(&mut self) {
        self.turns += 1;
    }

    pub fn on_event(&mut self, ev: &RunEvent) {
        match ev {
            RunEvent::TurnStart => self.on_turn_start(),
            RunEvent::ToolStart { tool, hint } => self.on_tool_start(tool, hint.as_deref()),
            RunEvent::ToolEnd { tool, is_error } => self.on_tool_end(tool, *is_error),
            RunEvent::Usage {
                prompt_tokens,
                cached_tokens,
                completion_tokens,
                reasoning_tokens,
            } => self.on_usage(
                *prompt_tokens,
                *cached_tokens,
                *completion_tokens,
                *reasoning_tokens,
            ),
            RunEvent::Info(msg) => {
                if let Some(raw) = msg.strip_prefix("llm_ttft_ms=") {
                    if let Ok(ms) = raw.trim().parse::<u64>() {
                        self.llm_ttft_ms += ms;
                    }
                }
            }
            RunEvent::Thinking | RunEvent::TextDelta(_) | RunEvent::Error(_) => {}
        }
    }

    pub fn on_tool_start(&mut self, tool: &str, hint: Option<&str>) {
        self.tool_calls += 1;
        if is_shell_tool(tool) {
            self.pending_bash_cmd = hint.map(String::from);
        } else if is_edit_tool(tool) && self.last_bash_ok_cmd.is_some() {
            self.edited_after_bash = true;
        }
    }

    pub fn on_tool_end(&mut self, tool: &str, is_error: bool) {
        if !is_shell_tool(tool) {
            return;
        }
        if is_error {
            self.pending_bash_cmd = None;
            self.last_bash_ok_cmd = None;
        } else {
            self.last_bash_ok_cmd = self.pending_bash_cmd.take();
            self.edited_after_bash = false;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_usage(
        &mut self,
        prompt_tokens: u64,
        cached_tokens: u64,
        completion_tokens: u64,
        reasoning_tokens: u64,
    ) {
        self.prompt_tokens += prompt_tokens;
        self.cached_tokens += cached_tokens;
        self.completion_tokens += completion_tokens;
        self.reasoning_tokens += reasoning_tokens;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_turns_and_tokens() {
        let mut s = RunControlState::default();
        s.on_turn_start();
        s.on_turn_start();
        s.on_usage(10, 4, 6, 2);
        s.on_usage(5, 1, 3, 1);
        s.on_event(&RunEvent::Info("llm_ttft_ms=142".into()));
        s.on_event(&RunEvent::Info("llm_ttft_ms=58".into()));
        s.on_event(&RunEvent::Info("unrelated info".into()));
        assert_eq!(s.turns, 2);
        assert_eq!(s.prompt_tokens, 15);
        assert_eq!(s.cached_tokens, 5);
        assert_eq!(s.completion_tokens, 9);
        assert_eq!(s.reasoning_tokens, 3);
        assert_eq!(s.llm_ttft_ms, 200);
    }

    #[test]
    fn tracks_bash_then_edit_sequence() {
        let mut s = RunControlState::default();
        s.on_tool_start("edit", Some("src/a.rs"));
        assert!(!s.edited_after_bash);
        assert_eq!(s.tool_calls, 1);

        s.on_tool_start("bash", Some("cargo test"));
        s.on_tool_end("bash", false);
        assert_eq!(s.last_bash_ok_cmd.as_deref(), Some("cargo test"));

        s.on_tool_start("edit", Some("src/a.rs"));
        assert!(s.edited_after_bash);

        s.on_tool_end("bash", false);
        assert!(!s.edited_after_bash);
    }

    #[test]
    fn failed_bash_clears_tracking() {
        let mut s = RunControlState::default();
        s.on_tool_start("bash", Some("cargo build"));
        s.on_tool_end("bash", false);
        assert_eq!(s.last_bash_ok_cmd.as_deref(), Some("cargo build"));

        s.on_tool_start("bash", Some("cargo test"));
        s.on_tool_end("bash", true);
        assert_eq!(s.last_bash_ok_cmd, None);

        s.on_tool_start("bash", None);
        s.on_tool_end("bash", false);
        assert_eq!(s.last_bash_ok_cmd, None);
    }

    #[test]
    fn non_bash_tools_do_not_touch_bash_state() {
        let mut s = RunControlState::default();
        s.on_tool_start("read_file", Some("src/main.rs"));
        s.on_tool_end("read_file", false);
        assert_eq!(s.tool_calls, 1);
        assert_eq!(s.last_bash_ok_cmd, None);
    }

    #[test]
    fn tracks_already_verified_and_edited_after_bash_for_pidev_tools() {
        let is_already_verified = |s: &RunControlState, cmd: &str| {
            !s.edited_after_bash && s.last_bash_ok_cmd.as_deref() == Some(cmd)
        };

        for edit_tool in ["edit", "write"] {
            let mut s = RunControlState::default();
            s.on_event(&RunEvent::ToolStart {
                tool: "bash".into(),
                hint: Some("cargo test".into()),
            });
            s.on_event(&RunEvent::ToolEnd {
                tool: "bash".into(),
                is_error: false,
            });
            assert!(is_already_verified(&s, "cargo test"));
            assert!(!s.edited_after_bash);

            s.on_event(&RunEvent::ToolStart {
                tool: edit_tool.into(),
                hint: Some("src/lib.rs".into()),
            });
            s.on_event(&RunEvent::ToolEnd {
                tool: edit_tool.into(),
                is_error: false,
            });
            assert!(s.edited_after_bash);
            assert!(!is_already_verified(&s, "cargo test"));

            // A subsequent passing bash run clears edited_after_bash.
            s.on_event(&RunEvent::ToolStart {
                tool: "bash".into(),
                hint: Some("cargo test".into()),
            });
            s.on_event(&RunEvent::ToolEnd {
                tool: "bash".into(),
                is_error: false,
            });
            assert!(!s.edited_after_bash);
            assert!(is_already_verified(&s, "cargo test"));
        }
    }

    #[test]
    fn tracks_already_verified_and_edited_after_bash_for_native_tools() {
        let is_already_verified = |s: &RunControlState, cmd: &str| {
            !s.edited_after_bash && s.last_bash_ok_cmd.as_deref() == Some(cmd)
        };

        for edit_tool in ["edit_file", "write_file", "append_file"] {
            let mut s = RunControlState::default();
            s.on_event(&RunEvent::TurnStart);
            s.on_event(&RunEvent::Thinking);
            s.on_event(&RunEvent::ToolStart {
                tool: "run_cmd".into(),
                hint: Some("cargo test".into()),
            });
            s.on_event(&RunEvent::ToolEnd {
                tool: "run_cmd".into(),
                is_error: false,
            });
            s.on_event(&RunEvent::Usage {
                prompt_tokens: 100,
                cached_tokens: 20,
                completion_tokens: 30,
                reasoning_tokens: 5,
            });
            assert_eq!(s.turns, 1);
            assert_eq!(s.prompt_tokens, 100);
            assert_eq!(s.cached_tokens, 20);
            assert_eq!(s.completion_tokens, 30);
            assert_eq!(s.reasoning_tokens, 5);
            assert!(is_already_verified(&s, "cargo test"));
            assert!(!s.edited_after_bash);

            s.on_event(&RunEvent::ToolStart {
                tool: edit_tool.into(),
                hint: Some("src/lib.rs".into()),
            });
            s.on_event(&RunEvent::ToolEnd {
                tool: edit_tool.into(),
                is_error: false,
            });
            assert!(s.edited_after_bash);
            assert!(!is_already_verified(&s, "cargo test"));

            // A failed run_cmd clears tracking.
            s.on_event(&RunEvent::ToolStart {
                tool: "run_cmd".into(),
                hint: Some("cargo test".into()),
            });
            s.on_event(&RunEvent::ToolEnd {
                tool: "run_cmd".into(),
                is_error: true,
            });
            assert_eq!(s.last_bash_ok_cmd, None);
            assert!(!is_already_verified(&s, "cargo test"));
        }
    }
}
