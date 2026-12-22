use flow::config::ContextConfig;
use flow::context::layer::{
    check_context_layer, create_adr_file, format_step_rules, glob_matches, init_context_skeleton,
    load_context_index,
};
use std::collections::BTreeMap;
use tempfile::TempDir;

#[test]
fn glob_matching_handles_single_and_double_star() {
    assert!(glob_matches("src/actions/*.ts", "src/actions/notes.ts"));
    assert!(!glob_matches(
        "src/actions/*.ts",
        "src/actions/sub/notes.ts"
    ));
    assert!(glob_matches("src/**/*.ts", "src/actions/sub/notes.ts"));
    assert!(glob_matches("src/**/*.ts", "src/notes.ts"));
    assert!(glob_matches("docs/**", "docs/adr/001-test.md"));
    assert!(!glob_matches("tests/**", "src/lib/util.ts"));
    assert!(glob_matches("src\\actions\\*.ts", "src/actions/notes.ts"));
    assert!(glob_matches("src/a?b.rs", "src/axb.rs"));
    assert!(!glob_matches("src/a?b.rs", "src/ab.rs"));
}

#[test]
fn glob_matching_avoids_catastrophic_backtracking() {
    let pattern = "**/**/**/**/**/**/**/**/**/**/**/**/target.rs";
    let path = "a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/q/r/s/t/u/v/w/x/y/z/other.txt";
    assert!(!glob_matches(pattern, path));
    let matching_path = "a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/q/r/s/t/u/v/w/x/y/z/target.rs";
    assert!(glob_matches(pattern, matching_path));
}

#[test]
fn context_layer_loads_index_matches_rules_and_checks_budgets() {
    let dir = TempDir::new().unwrap();
    let repo = dir.path();

    let mut rules = BTreeMap::new();
    rules.insert(
        "src/actions/*.ts".to_string(),
        "Validate inputs with Zod and sanitize errors.".to_string(),
    );
    rules.insert("docs/**".to_string(), "docs/rules/docs.md".to_string());
    rules.insert("legacy/**".to_string(), "No new features here.".to_string());

    let cfg = ContextConfig {
        file: "CONTEXT.md".to_string(),
        adr_dir: "docs/adr".to_string(),
        adr_template: None,
        max_lines: 20,
        max_tokens: 500,
        max_rule_tokens: 200,
        rules,
    };

    // Init skeleton
    let ctx_path = init_context_skeleton(repo, &cfg, false).unwrap();
    assert!(ctx_path.is_file());

    // Create rule file + ADR
    std::fs::create_dir_all(repo.join("docs/rules")).unwrap();
    std::fs::write(repo.join("docs/rules/docs.md"), "Keep guides concise.").unwrap();
    let adr_path = create_adr_file(repo, &cfg, "Use Context Layer").unwrap();
    assert!(adr_path.ends_with("docs/adr/001-use-context-layer.md"));

    // Plan context index includes CONTEXT.md and ADR title
    let index = load_context_index(repo, &cfg).expect("expected context index");
    assert!(index.contains("Repository Context"));
    assert!(index.contains("001-use-context-layer.md"));
    assert!(index.contains("ADR 001: Use Context Layer"));

    // Step rules only inject matching globs
    let step_rules = format_step_rules(repo, &cfg, &["src/actions/notes.ts".to_string()])
        .expect("expected matching rule");
    assert!(step_rules.contains("Validate inputs with Zod"));
    assert!(!step_rules.contains("Keep guides concise."));

    // Check report flags dead glob as warning, no errors
    let repo_files = vec![
        "src/actions/notes.ts".to_string(),
        "docs/rules/docs.md".to_string(),
    ];
    let report = check_context_layer(repo, &cfg, &repo_files);
    assert!(report.is_ok(), "unexpected errors: {:?}", report.errors);
    assert_eq!(report.adr_count, 1);
    assert!(report
        .warnings
        .iter()
        .any(|w| w.contains("legacy/**") && w.contains("0 tracked files")));
}

#[test]
fn custom_adr_template_renders_placeholders() {
    let dir = TempDir::new().unwrap();
    let repo = dir.path();

    let cfg = ContextConfig {
        adr_template: Some("templates/adr.md".to_string()),
        ..Default::default()
    };
    std::fs::create_dir_all(repo.join("templates")).unwrap();
    std::fs::write(
        repo.join("templates/adr.md"),
        "# ADR {{NUMBER}}: {{TITLE}}\n\nDate: {{DATE}}\n",
    )
    .unwrap();

    let adr_path = create_adr_file(repo, &cfg, "Custom Template").unwrap();
    assert!(adr_path.ends_with("docs/adr/001-custom-template.md"));
    let body = std::fs::read_to_string(&adr_path).unwrap();
    assert!(body.contains("# ADR 001: Custom Template"));

    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    assert!(body.contains(&format!("Date: {date}")));
    assert!(!body.contains("{{"));
}

#[test]
fn create_adr_file_errors_when_template_missing() {
    let dir = TempDir::new().unwrap();
    let repo = dir.path();

    let cfg = ContextConfig {
        adr_template: Some("templates/missing.md".to_string()),
        ..Default::default()
    };

    let err = create_adr_file(repo, &cfg, "No Template").unwrap_err();
    let msg = format!("{err}");
    assert!(
        msg.contains("templates/missing.md"),
        "expected missing template path in error, got: {msg}"
    );
}

#[test]
fn context_check_fails_when_line_budget_exceeded() {
    let dir = TempDir::new().unwrap();
    let repo = dir.path();
    let cfg = ContextConfig {
        max_lines: 3,
        ..ContextConfig::default()
    };
    std::fs::write(repo.join("CONTEXT.md"), "l1\nl2\nl3\nl4\n").unwrap();
    let report = check_context_layer(repo, &cfg, &[]);
    assert!(!report.is_ok());
    assert!(report.errors.iter().any(|e| e.contains("max_lines = 3")));
}

#[test]
fn approx_tokens_matches_unified_estimate_tokens() {
    let sample = "hello world\nfn main() { println!(\"ok\"); }\n".repeat(7);
    assert_eq!(
        flow::context::layer::approx_tokens(&sample),
        flow::context::packer::estimate_tokens(&sample)
    );
    assert_eq!(flow::context::layer::approx_tokens(""), 0);
}
