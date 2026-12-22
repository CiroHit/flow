//! Engine-owned run control state: collects turn/token counters and bash/edit
//! tracking from the runner event stream.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunControlState {
    pub turns: usize,
    pub tool_calls: usize,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub completion_tokens: u64,
    pub reasoning_tokens: u64,
    pub last_bash_ok_cmd: Option<String>,
    pub edited_after_bash: bool,
    /// Bash command hint seen at ToolStart, not yet confirmed by ToolEnd.
    pending_bash_cmd: Option<String>,
}

impl RunControlState {
    pub fn on_turn_start(&mut self) {
        self.turns += 1;
    }

    pub fn on_tool_start(&mut self, tool: &str, hint: Option<&str>) {
        self.tool_calls += 1;
        if tool == "bash" {
            self.pending_bash_cmd = hint.map(String::from);
        } else if matches!(tool, "edit" | "write") && self.last_bash_ok_cmd.is_some() {
            self.edited_after_bash = true;
        }
    }

    pub fn on_tool_end(&mut self, tool: &str, is_error: bool) {
        if tool != "bash" {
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
        assert_eq!(s.turns, 2);
        assert_eq!(s.prompt_tokens, 15);
        assert_eq!(s.cached_tokens, 5);
        assert_eq!(s.completion_tokens, 9);
        assert_eq!(s.reasoning_tokens, 3);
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
}
