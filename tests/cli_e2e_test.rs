use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use tempfile::tempdir;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_flow")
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

/// Returns a `Command` for the flow binary with `HOME`, `XDG_STATE_HOME`, and
/// `XDG_CONFIG_HOME` pointed at a per-test temp dir, so no test ever touches
/// the real `~/.local/state/flow/runs.db` or `~/.config/flow`.
fn isolated_cmd(dir: &std::path::Path) -> Command {
    let home = dir.join("home");
    fs::create_dir_all(home.join(".local").join("state")).expect("mkdir home");
    fs::create_dir_all(home.join(".config")).expect("mkdir config");
    let mut cmd = Command::new(bin_path());
    cmd.env("HOME", &home)
        .env("XDG_STATE_HOME", home.join(".local").join("state"))
        .env("XDG_CONFIG_HOME", home.join(".config"));
    cmd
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
runner = "pi-dev"
max_skills_per_step = 3
max_files_per_step = 3
max_steps = 10
"#,
    )
    .expect("write global cfg");
    let path_env = setup_mock_pi(dir.path());

    // 1. --help
    let help = isolated_cmd(dir.path())
        .arg("--help")
        .output()
        .expect("help");
    assert!(help.status.success());

    // 2. init + config
    let init = isolated_cmd(dir.path())
        .arg("init")
        .current_dir(&repo)
        .output()
        .expect("init");
    assert!(init.status.success(), "init failed: {:?}", init);
    assert!(repo.join(".flow.toml").is_file());

    let cfg = isolated_cmd(dir.path())
        .args(["config", "show"])
        .current_dir(&repo)
        .output()
        .expect("config");
    assert!(cfg.status.success());

    // 3. plan-only
    let plan = isolated_cmd(dir.path())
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

    // 4. dry-run (`loop --dry-run`)
    let dry = isolated_cmd(dir.path())
        .args(["loop", "--dry-run"])
        .env("PATH", &path_env)
        .current_dir(&repo)
        .output()
        .expect("dry-run");
    assert!(
        dry.status.success(),
        "dry-run stderr: {}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let stdout = String::from_utf8_lossy(&dry.stdout);
    assert!(stdout.contains("2 unchecked task(s)"));

    // 5. loop to completion
    let loop_out = isolated_cmd(dir.path())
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
    let comp = isolated_cmd(dir.path())
        .args(["complete"])
        .env("PATH", &path_env)
        .env("PI_FLOW_CONFIG", &global_cfg)
        .current_dir(&repo)
        .output()
        .expect("complete");
    assert!(
        comp.status.success(),
        "complete stderr: {}",
        String::from_utf8_lossy(&comp.stderr)
    );

    // 7. history
    let history = isolated_cmd(dir.path())
        .args(["history"])
        .env("PI_FLOW_CONFIG", &global_cfg)
        .current_dir(&repo)
        .output()
        .expect("history");
    assert!(
        history.status.success(),
        "history stderr: {}",
        String::from_utf8_lossy(&history.stderr)
    );

    // 8. context check
    let ctx_check = isolated_cmd(dir.path())
        .args(["context", "check"])
        .env("PI_FLOW_CONFIG", &global_cfg)
        .current_dir(&repo)
        .output()
        .expect("context check");
    assert!(
        ctx_check.status.success(),
        "context check stderr: {}",
        String::from_utf8_lossy(&ctx_check.stderr)
    );

    // 9. benchmark schema
    let bench_schema = isolated_cmd(dir.path())
        .args(["benchmark", "schema"])
        .env("PI_FLOW_CONFIG", &global_cfg)
        .current_dir(&repo)
        .output()
        .expect("benchmark schema");
    assert!(
        bench_schema.status.success(),
        "benchmark schema stderr: {}",
        String::from_utf8_lossy(&bench_schema.stderr)
    );
}
