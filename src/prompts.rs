use std::fs;
use std::path::{Path, PathBuf};

use crate::error::FlowError;

const EMBEDDED_PLAN: &str = include_str!("../prompts/plan.md");
const EMBEDDED_STEP: &str = include_str!("../prompts/step.md");
const EMBEDDED_HANDOFF: &str = include_str!("../prompts/handoff.md");
const EMBEDDED_COMPLETE: &str = include_str!("../prompts/complete.md");
const EMBEDDED_ANALYZE: &str = include_str!("../prompts/analyze.md");
const EMBEDDED_CRAFT_QUESTIONS: &str = include_str!("../prompts/craft_questions.md");
const EMBEDDED_CRAFT_SYNTHESIZE: &str = include_str!("../prompts/craft_synthesize.md");

/// Assemble a prompt from static and variable sections, preserving a deterministic
/// static prefix so KV/prompt caching is maximized.
///
/// Ordering contract (strict):
/// 1. `static_parts` come FIRST, in the given order (e.g. system prompt, tool
///    schemas, static repo context such as AGENTS.md/PLAN.md excerpts).
/// 2. `variable_parts` come LAST (e.g. the task line, verification errors,
///    historical context) because their content changes between runs.
///
/// Anything stable across runs must live in `static_parts`; anything run-specific
/// must live in `variable_parts`. Sections are joined with a blank line and the
/// result is trimmed.
pub fn assemble_prompt(static_parts: &[&str], variable_parts: &[String]) -> String {
    let mut sections: Vec<String> = Vec::with_capacity(static_parts.len() + variable_parts.len());
    sections.extend(static_parts.iter().map(|s| (*s).to_string()));
    sections.extend(variable_parts.iter().cloned());
    let mut out = sections.join("\n\n");
    out.shrink_to_fit();
    out.trim().to_string()
}

/// Load a prompt template by phase name, checking an optional override directory first.
pub fn load_prompt_from(name: &str, override_dir: Option<&Path>) -> Result<String, FlowError> {
    if let Some(dir) = override_dir {
        let candidate = dir.join(format!("{name}.md"));
        if candidate.is_file() {
            return Ok(fs::read_to_string(candidate)?);
        }
    }

    match name {
        "plan" => Ok(EMBEDDED_PLAN.to_string()),
        "step" => Ok(EMBEDDED_STEP.to_string()),
        "handoff" => Ok(EMBEDDED_HANDOFF.to_string()),
        "complete" => Ok(EMBEDDED_COMPLETE.to_string()),
        "analyze" => Ok(EMBEDDED_ANALYZE.to_string()),
        "craft_questions" => Ok(EMBEDDED_CRAFT_QUESTIONS.to_string()),
        "craft_synthesize" => Ok(EMBEDDED_CRAFT_SYNTHESIZE.to_string()),
        _ => Err(FlowError::Usage(format!("unknown prompt template: {name}"))),
    }
}

/// Load a prompt template checking `~/.config/flow/prompts/` (or legacy `pi-flow/prompts/`) then embedded defaults.
pub fn load_prompt(name: &str) -> Result<String, FlowError> {
    let override_dir: Option<PathBuf> = crate::config::global_config_root().map(|d| {
        let primary = d.join("flow").join("prompts");
        if primary.is_dir() {
            primary
        } else {
            d.join("pi-flow").join("prompts")
        }
    });
    load_prompt_from(name, override_dir.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loads_embedded_prompts() {
        for name in [
            "plan",
            "step",
            "handoff",
            "complete",
            "analyze",
            "craft_questions",
            "craft_synthesize",
        ] {
            let content = load_prompt_from(name, None).expect("embedded prompt should load");
            assert!(!content.trim().is_empty());
        }
    }

    #[test]
    fn loads_override_prompt_when_present() {
        let dir = tempdir().expect("tempdir");
        fs::write(dir.path().join("plan.md"), "CUSTOM PLAN $@").expect("write");
        let content = load_prompt_from("plan", Some(dir.path())).expect("override should load");
        assert_eq!(content, "CUSTOM PLAN $@");
    }

    #[test]
    fn assemble_prompt_keeps_static_prefix_before_variable_sections() {
        let static_parts = ["system prompt", "tool schemas", "static repo context"];
        let variable_parts = vec!["task: do X".to_string(), "error: verify failed".to_string()];
        let assembled = assemble_prompt(&static_parts, &variable_parts);
        let static_prefix: String = static_parts.join("\n\n");
        assert!(
            assembled.starts_with(&static_prefix),
            "static prefix must come first: {assembled}"
        );
        assert!(assembled.ends_with("error: verify failed"));
        // Deterministic: identical inputs produce identical output.
        assert_eq!(assembled, assemble_prompt(&static_parts, &variable_parts));
    }

    #[test]
    fn rejects_unknown_prompt_name() {
        let err = load_prompt_from("nonexistent", None).expect_err("should fail");
        assert!(matches!(err, FlowError::Usage(_)));
    }
}
