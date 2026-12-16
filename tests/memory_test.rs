use std::fs;
use std::os::unix::fs::PermissionsExt;

use pi_flow::integrations::memory::MemoryClient;
use tempfile::tempdir;

#[tokio::test]
async fn fetches_ph_with_char_budget_and_graceful_offline() {
    let dir = tempdir().expect("tempdir");
    let ph_script = dir.path().join("mock-ph.sh");
    let big_ph = "history_line\n".repeat(400);
    fs::write(
        &ph_script,
        format!("#!/usr/bin/env bash\nprintf '%s' '{big_ph}'\n"),
    )
    .expect("write mock ph");
    let mut perms = fs::metadata(&ph_script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&ph_script, perms).expect("chmod");

    let client = MemoryClient {
        ph_binary: ph_script,
        ph_enabled: true,
        max_chars: 300,
        timeout_sec: 2,
    };

    let ctx = client
        .fetch_context("my-app", "fix vinyl")
        .await
        .expect("should return context");
    assert!(ctx.chars().count() <= 300);
    assert!(ctx.contains("[ph]"));

    // Graceful degradation when ph is unavailable
    let offline = MemoryClient {
        ph_binary: dir.path().join("missing-ph"),
        ph_enabled: true,
        max_chars: 300,
        timeout_sec: 1,
    };
    assert!(offline.fetch_context("my-app", "fix").await.is_none());
}
