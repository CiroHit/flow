use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use tempfile::tempdir;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_pi-flow")
}

fn setup_mock_pi(dir: &std::path::Path) -> String {
    let bin_dir = dir.join("mock-bin");
    fs::create_dir_all(&bin_dir).expect("mkdir");
    let pi_script = bin_dir.join("pi");
    fs::write(
        &pi_script,
        r###"#!/usr/bin/env bash
set -euo pipefail
PROMPT="${2:-}"
if [ ! -f PLAN.md ]; then
  printf "## Goal\nE2E test\n\n- [ ] **T1**: First task\n- [ ] **T2**: Second task\n" > PLAN.md
  printf "# PROGRESS\nNext task: T1\n" > PROGRESS.md
elif [[ "$PROMPT" == *"micro-task"* ]] || [[ "$PROMPT" == *"PLAN.md"* ]]; then
  if grep -q -- '- \[ \]' PLAN.md; then
    python3 -c '
p = open("PLAN.md").read().replace("- [ ] ", "- [x] ", 1)
open("PLAN.md", "w").write(p)
'
  fi
fi
echo '{"type":"message_update","assistantMessageEvent":{"type":"text_delta","delta":"done"}}'
"###,
    )
    .expect("write mock pi");
    let mut perms = fs::metadata(&pi_script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&pi_script, perms).expect("chmod");
    let orig_path = std::env::var("PATH").unwrap_or_default();
    format!("{}:{orig_path}", bin_dir.display())
}

#[test]
fn cli_e2e_v1_parity() {
    let dir = tempdir().expect("tempdir");
    let repo = dir.path().join("repo");
    fs::create_dir_all(&repo).expect("mkdir repo");
    let global_cfg = dir.path().join("config.toml");
    fs::write(
        &global_cfg,
        r#"
[profiles.local-fast]
plan_runner = "pi-dev"
step_runner = "pi-dev"
triage_runner = "pi-dev"
handoff_runner = "pi-dev"
complete_runner = "pi-dev"
max_skills_per_step = 3
max_files_per_step = 3
max_steps = 10
"#,
    )
    .expect("write global cfg");
    let path_env = setup_mock_pi(dir.path());

    // 1. --help
    let help = Command::new(bin_path())
        .arg("--help")
        .output()
        .expect("help");
    assert!(help.status.success());

    // 2. init + config
    let init = Command::new(bin_path())
        .arg("init")
        .current_dir(&repo)
        .output()
        .expect("init");
    assert!(init.status.success(), "init failed: {:?}", init);
    assert!(repo.join(".pi-flow.toml").is_file());

    let cfg = Command::new(bin_path())
        .args(["config", "show"])
        .current_dir(&repo)
        .output()
        .expect("config");
    assert!(cfg.status.success());

    // 3. plan-only
    let plan = Command::new(bin_path())
        .args(["Build X", "--plan-only"])
        .env("PATH", &path_env)
        .env("PI_FLOW_CONFIG", &global_cfg)
        .current_dir(&repo)
        .output()
        .expect("plan");
    assert!(
        plan.status.success(),
        "plan stderr: {}",
        String::from_utf8_lossy(&plan.stderr)
    );
    assert!(repo.join("PLAN.md").is_file());

    // 4. dry-run (both `loop` and `LOOP`)
    for kw in ["loop", "LOOP"] {
        let dry = Command::new(bin_path())
            .args([kw, "--dry-run"])
            .env("PATH", &path_env)
            .current_dir(&repo)
            .output()
            .expect("dry-run");
        assert!(dry.status.success());
        let stdout = String::from_utf8_lossy(&dry.stdout);
        assert!(stdout.contains("2 unchecked task(s)"));
    }

    // 5. loop to completion
    let loop_out = Command::new(bin_path())
        .args(["loop"])
        .env("PATH", &path_env)
        .env("PI_FLOW_CONFIG", &global_cfg)
        .current_dir(&repo)
        .output()
        .expect("loop");
    assert!(
        loop_out.status.success(),
        "loop stderr: {}",
        String::from_utf8_lossy(&loop_out.stderr)
    );
    let plan_after = fs::read_to_string(repo.join("PLAN.md")).expect("read");
    assert!(!plan_after.contains("- [ ] "));

    // 6. complete
    let comp = Command::new(bin_path())
        .args(["complete"])
        .env("PATH", &path_env)
        .env("PI_FLOW_CONFIG", &global_cfg)
        .current_dir(&repo)
        .output()
        .expect("complete");
    assert!(comp.status.success());
}
