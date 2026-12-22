use std::fs;

use flow::context::packer::{estimate_tokens, pack_context, rank_repo_files, PackRequest};
use flow::engine::plan::parse_plan;
use tempfile::tempdir;

#[test]
fn enforces_token_budget_and_preserves_task_and_progress_tail() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir");

    let big_file = "fn line() {}\n".repeat(2000);
    fs::write(dir.path().join("src/big.rs"), &big_file).expect("write big");
    fs::write(dir.path().join("PROGRESS.md"), "old line\nNext task: T1\n").expect("write progress");

    let plan = parse_plan(
        "- [ ] **T1**: Edit big file | Files: `src/big.rs`, `src/a.rs`, `src/b.rs`, `src/c.rs` | Verify: `cargo test`\n",
    );
    let task = plan.next_task().expect("task");

    let packed = pack_context(&PackRequest {
        base_prompt: "Execute the next task.",
        repo_dir: dir.path(),
        task: Some(task),
        progress_tail_lines: 10,
        max_prompt_tokens: 600,
        max_files_per_step: 3,
        max_chars_per_file: None,
        extra_context: None,
    });

    assert!(packed.estimated_tokens <= 600);
    assert!(packed.prompt.contains("**T1**: Edit big file"));
    assert!(packed.prompt.contains("Next task: T1"));
    assert!(packed.prompt.contains("truncated for token budget"));
    assert!(packed
        .warnings
        .iter()
        .any(|w| w.contains("max_files_per_step")));
    assert_eq!(estimate_tokens(&packed.prompt), packed.estimated_tokens);
}

#[test]
fn packs_files_referenced_with_line_numbers_or_fragments() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir");
    fs::write(dir.path().join("src/app.ts"), "export const ok = true;\n").expect("write app");

    let plan =
        parse_plan("- [ ] **T1**: Fix line | Files: `src/app.ts:10-20` | Verify: `npm test`\n");
    let task = plan.next_task().expect("task");

    let packed = pack_context(&PackRequest {
        base_prompt: "Execute.",
        repo_dir: dir.path(),
        task: Some(task),
        progress_tail_lines: 5,
        max_prompt_tokens: 2000,
        max_files_per_step: 3,
        max_chars_per_file: None,
        extra_context: None,
    });

    assert!(packed.prompt.contains("## File: src/app.ts"));
    assert!(packed.prompt.contains("export const ok = true;"));
}

#[test]
fn packs_referenced_existing_files_from_task_description_when_target_is_new() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src/components")).expect("mkdir");
    fs::write(
        dir.path().join("src/components/Rassegna.tsx"),
        "export function Rassegna() { return null; }\n",
    )
    .expect("write component");

    let plan = parse_plan(
        "- [ ] **T1**: Add UI test mirroring `src/components/Rassegna.tsx` | Files: `tests/rassegna-ui.test.tsx` | Verify: `npx vitest run tests/rassegna-ui.test.tsx`\n",
    );
    let task = plan.next_task().expect("task");

    let packed = pack_context(&PackRequest {
        base_prompt: "Execute.",
        repo_dir: dir.path(),
        task: Some(task),
        progress_tail_lines: 5,
        max_prompt_tokens: 2000,
        max_files_per_step: 3,
        max_chars_per_file: None,
        extra_context: None,
    });

    assert!(packed
        .prompt
        .contains("## File: src/components/Rassegna.tsx"));
    assert!(packed.prompt.contains("export function Rassegna()"));
}

#[test]
fn focuses_truncated_files_around_symbols_named_in_the_task() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir");

    let mut body = String::new();
    for i in 0..2000 {
        if i == 1000 {
            body.push_str("export function resolveWeatherCode(day) {\n  return day.code;\n}\n");
        } else {
            body.push_str(&format!("const filler_{i} = {i};\n"));
        }
    }
    fs::write(dir.path().join("src/weather.ts"), &body).expect("write");

    let plan = parse_plan(
        "- [ ] **T1**: Fix `resolveWeatherCode` daily mapping | Files: `src/weather.ts` | Verify: `npm test`\n",
    );
    let task = plan.next_task().expect("task");

    let packed = pack_context(&PackRequest {
        base_prompt: "Execute the next task.",
        repo_dir: dir.path(),
        task: Some(task),
        progress_tail_lines: 10,
        max_prompt_tokens: 4000,
        max_files_per_step: 3,
        max_chars_per_file: Some(3000),
        extra_context: None,
    });

    assert!(
        packed.prompt.contains("resolveWeatherCode"),
        "the function named in the task must survive truncation"
    );
    assert!(packed.prompt.contains("around task symbols"));
    assert!(packed.prompt.contains("lines omitted"));
    assert!(packed.prompt.contains("const filler_0 = 0;"));
}

#[test]
fn falls_back_to_head_and_tail_when_no_symbol_matches() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir");
    fs::write(dir.path().join("src/big.rs"), "fn line() {}\n".repeat(2000)).expect("write");

    let plan = parse_plan(
        "- [ ] **T1**: Fix `missingSymbolName` | Files: `src/big.rs` | Verify: `cargo test`\n",
    );
    let task = plan.next_task().expect("task");
    let packed = pack_context(&PackRequest {
        base_prompt: "Execute the next task.",
        repo_dir: dir.path(),
        task: Some(task),
        progress_tail_lines: 10,
        max_prompt_tokens: 4000,
        max_files_per_step: 3,
        max_chars_per_file: Some(2000),
        extra_context: None,
    });
    assert!(packed.prompt.contains("truncated for token budget"));
    assert!(!packed.prompt.contains("around task symbols"));
}

#[test]
fn ranks_source_before_docs_and_surfaces_files_named_in_the_goal() {
    let files = vec![
        "benchmarks/README.md",
        "docs/guide.md",
        "pkg/docs/nested.md",
        "experiments/run1/data.csv",
        "tests/test_scheduler.py",
        "lhb/agent.py",
        "lhb/scheduler.py",
        "pyproject.toml",
    ];
    let ranked = rank_repo_files(&files, "Fix the scheduler priority handling");

    // Named in the goal first, then source, then tests, then other files, then docs/results.
    let pos = |name: &str| ranked.iter().position(|f| *f == name).unwrap();
    assert_eq!(ranked[0], "lhb/scheduler.py");
    assert_eq!(ranked[1], "lhb/agent.py");
    assert_eq!(ranked[2], "tests/test_scheduler.py");
    assert!(pos("tests/test_scheduler.py") < pos("pyproject.toml"));
    assert!(pos("pyproject.toml") < pos("docs/guide.md"));
    assert!(pos("pyproject.toml") < pos("pkg/docs/nested.md"));
    assert!(pos("benchmarks/README.md") < pos("docs/guide.md"));
    assert!(pos("lhb/agent.py") < pos("experiments/run1/data.csv"));
    assert_eq!(ranked.len(), files.len());
}

#[test]
fn truncates_multibyte_utf8_files_cleanly_in_single_pass() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir");
    let content = format!(
        "{}{}{}",
        "α".repeat(500),
        "β".repeat(500),
        "ω".repeat(500)
    );
    fs::write(dir.path().join("src/utf8.txt"), &content).expect("write");

    let plan = parse_plan("- [ ] **T1**: Check utf8 | Files: `src/utf8.txt` | Verify: `true`\n");
    let task = plan.next_task().expect("task");
    let packed = pack_context(&PackRequest {
        base_prompt: "Execute.",
        repo_dir: dir.path(),
        task: Some(task),
        progress_tail_lines: 5,
        max_prompt_tokens: 4000,
        max_files_per_step: 3,
        max_chars_per_file: Some(200),
        extra_context: None,
    });

    assert!(packed.prompt.contains("truncated for token budget"));
    assert!(packed.prompt.contains("α"));
    assert!(packed.prompt.contains("ω"));
    assert_eq!(estimate_tokens(&packed.prompt), packed.estimated_tokens);
}

#[test]
fn packs_static_prefix_and_sorted_files_before_dynamic_tail() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir_all(dir.path().join("src")).expect("mkdir");
    fs::write(dir.path().join("src/zeta.rs"), "pub fn zeta() {}\n").expect("write zeta");
    fs::write(dir.path().join("src/alpha.rs"), "pub fn alpha() {}\n").expect("write alpha");
    fs::write(
        dir.path().join("PROGRESS.md"),
        "earlier\nNext task: T1\n",
    )
    .expect("write progress");

    let plan = parse_plan(
        "- [ ] **T1**: Update files | Files: `src/zeta.rs`, `src/alpha.rs` | Verify: `cargo test`\n",
    );
    let task = plan.next_task().expect("task");

    let extra = "### Context Invariants for Task Files\n- **`src/**`**: keep minimal.\n\nPrevious attempt failed Verify `cargo test`:\n```\nboom\n```";
    let packed = pack_context(&PackRequest {
        base_prompt: "STATIC BASE PROMPT",
        repo_dir: dir.path(),
        task: Some(task),
        progress_tail_lines: 10,
        max_prompt_tokens: 4000,
        max_files_per_step: 3,
        max_chars_per_file: None,
        extra_context: Some(extra),
    });

    let p = &packed.prompt;
    let base_pos = p.find("STATIC BASE PROMPT").unwrap();
    let rules_pos = p.find("### Context Invariants for Task Files").unwrap();
    let alpha_pos = p.find("## File: src/alpha.rs").unwrap();
    let zeta_pos = p.find("## File: src/zeta.rs").unwrap();
    let progress_pos = p.find("## PROGRESS.md (recent)").unwrap();
    let task_pos = p.find("## Active Task").unwrap();
    let feedback_pos = p.find("Previous attempt failed Verify").unwrap();

    assert!(base_pos < rules_pos);
    assert!(rules_pos < alpha_pos);
    assert!(alpha_pos < zeta_pos, "files must be emitted in sorted order");
    assert!(zeta_pos < progress_pos);
    assert!(progress_pos < task_pos);
    assert!(task_pos < feedback_pos);
    assert_eq!(estimate_tokens(p), packed.estimated_tokens);
}

#[test]
fn prompt_templates_keep_goal_placeholder_at_tail() {
    for name in ["plan", "analyze", "craft_questions"] {
        let tpl = flow::prompts::load_prompt_from(name, None).expect("prompt should load");
        let trimmed = tpl.trim_end();
        assert!(
            trimmed.ends_with("$@"),
            "prompt '{name}' must place $@ at the tail for prefix-cache stability"
        );
        assert_eq!(
            trimmed.matches("$@").count(),
            1,
            "prompt '{name}' should contain exactly one $@ placeholder"
        );
    }
}
