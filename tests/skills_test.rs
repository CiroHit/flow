use std::fs;

use pi_flow::context::skills::{scan_skills_dir, select_skills, stage_selected_skills};
use tempfile::tempdir;

#[test]
fn selects_pinned_and_top_relevant_skills_from_thirty_plus_and_stages_symlinks() {
    let dir = tempdir().expect("tempdir");
    for i in 1..=30 {
        let name = match i {
            5 => "sunflower-blueprint".to_string(),
            12 => "platone-fast-deploy".to_string(),
            21 => "tdd".to_string(),
            _ => format!("generic-skill-{i:02}"),
        };
        let skill_dir = dir.path().join(&name);
        fs::create_dir_all(&skill_dir).expect("mkdir");
        let desc = match name.as_str() {
            "sunflower-blueprint" => "Architecture and UI patterns for sunflower Next.js app",
            "platone-fast-deploy" => "Zero-rebuild Node.js deploy on platone",
            "tdd" => "Test-driven development red-green-refactor loop",
            _ => "Unrelated miscellaneous helper skill",
        };
        fs::write(
            skill_dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {desc}\n---\n# {name}\n"),
        )
        .expect("write skill");
    }

    let scanned = scan_skills_dir(dir.path()).expect("scan");
    assert_eq!(scanned.len(), 30);

    let selected = select_skills(
        &scanned,
        "Fix sunflower Next.js deploy and add test-driven coverage",
        &["platone-fast-deploy".to_string()],
        3,
    );

    assert_eq!(selected.len(), 3);
    assert_eq!(selected[0].name, "platone-fast-deploy");
    assert!(selected.iter().any(|s| s.name == "sunflower-blueprint"));

    let staged = stage_selected_skills(&selected)
        .expect("stage")
        .expect("tempdir");
    let entries: Vec<_> = fs::read_dir(staged.path())
        .expect("read staged")
        .filter_map(Result::ok)
        .collect();
    assert_eq!(entries.len(), 3);
}
