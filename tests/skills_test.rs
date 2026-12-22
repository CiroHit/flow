use std::fs;

use flow::context::skills::{scan_skills_dir, select_skills, stage_selected_skills, SkillIndex};
use tempfile::tempdir;

#[test]
fn selects_pinned_and_top_relevant_skills_from_thirty_plus_and_stages_symlinks() {
    let dir = tempdir().expect("tempdir");
    for i in 1..=30 {
        let name = match i {
            5 => "app-blueprint".to_string(),
            12 => "fast-deploy".to_string(),
            21 => "tdd".to_string(),
            _ => format!("generic-skill-{i:02}"),
        };
        let skill_dir = dir.path().join(&name);
        fs::create_dir_all(&skill_dir).expect("mkdir");
        let desc = match name.as_str() {
            "app-blueprint" => "Architecture and UI patterns for my-app Next.js app",
            "fast-deploy" => "Zero-rebuild Node.js deploy helper",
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
        "Fix my-app Next.js deploy and add test-driven coverage",
        &["fast-deploy".to_string()],
        3,
    );

    assert_eq!(selected.len(), 3);
    assert_eq!(selected[0].name, "fast-deploy");
    assert!(selected.iter().any(|s| s.name == "app-blueprint"));

    let staged = stage_selected_skills(&selected)
        .expect("stage")
        .expect("tempdir");
    let entries: Vec<_> = fs::read_dir(staged.path())
        .expect("read staged")
        .filter_map(Result::ok)
        .collect();
    assert_eq!(entries.len(), 3);
}

#[test]
fn skill_index_caches_scan_per_directory() {
    let dir = tempdir().expect("tempdir");
    let first_dir = dir.path().join("alpha");
    fs::create_dir_all(&first_dir).expect("mkdir");
    fs::write(
        first_dir.join("SKILL.md"),
        "---\nname: alpha\ndescription: First skill\n---\n",
    )
    .expect("write");

    let mut index = SkillIndex::new();
    let first_scan = index.scan_cached(dir.path()).expect("first scan");
    assert_eq!(first_scan.len(), 1);
    assert_eq!(first_scan[0].name, "alpha");

    // Adding a second skill after caching must not trigger a rescan.
    let second_dir = dir.path().join("beta");
    fs::create_dir_all(&second_dir).expect("mkdir");
    fs::write(
        second_dir.join("SKILL.md"),
        "---\nname: beta\ndescription: Second skill\n---\n",
    )
    .expect("write");

    let cached_scan = index.scan_cached(dir.path()).expect("cached scan");
    assert_eq!(cached_scan.len(), 1);
    assert_eq!(cached_scan[0].name, "alpha");
}
