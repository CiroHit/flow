use std::fs;

use pi_flow::context::packer::{estimate_tokens, pack_context, PackRequest};
use pi_flow::engine::plan::parse_plan;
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
