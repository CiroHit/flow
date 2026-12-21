use std::process::Command;
use std::time::Duration;

use crate::config::{active_runner_specs, ResolvedConfig};
use crate::error::FlowError;
use crate::ui::color;

/// Whether the active profile/workflow drives any phase with the `pi-dev`
/// runner, and therefore requires the `pi` binary to be installed.
pub fn pi_binary_required(cfg: &ResolvedConfig) -> bool {
    active_runner_specs(cfg)
        .iter()
        .any(|s| s == "pi-dev" || s.starts_with("pi-dev@"))
}

#[derive(Debug, Clone)]
pub struct CheckItem {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

fn check_binary(bin: &str) -> (bool, String) {
    match Command::new(bin).arg("--version").output() {
        Ok(out) if out.status.success() => {
            let ver = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("ok")
                .trim()
                .to_string();
            (true, ver)
        }
        Ok(out) => (false, format!("exit {}", out.status.code().unwrap_or(1))),
        Err(e) => (false, format!("not found ({e})")),
    }
}

async fn check_http(url: &str) -> (bool, String) {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
    else {
        return (false, "client init failed".into());
    };
    match client.get(url).send().await {
        Ok(res) => (
            res.status().is_success(),
            format!("HTTP {}", res.status().as_u16()),
        ),
        Err(e) => (false, format!("unreachable ({e})")),
    }
}

pub async fn run_doctor(cfg: &ResolvedConfig) -> Result<(), FlowError> {
    let mut items = vec![CheckItem {
        name: "config".into(),
        ok: true,
        detail: format!(
            "project={}, profile={}",
            cfg.project_name, cfg.active_profile_name
        ),
    }];

    let (pi_ok, pi_det) = if pi_binary_required(cfg) {
        check_binary("pi")
    } else {
        (true, "not required by active profile/workflow".into())
    };
    items.push(CheckItem {
        name: "pi-dev".into(),
        ok: pi_ok,
        detail: pi_det,
    });

    let (harriet_ok, harriet_det) = if cfg.global.harriet.enabled {
        let (ok, ver) = check_binary(&cfg.global.harriet.binary);
        if ok {
            let doc_ok = Command::new(&cfg.global.harriet.binary)
                .arg("doctor")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            (
                doc_ok,
                format!("{ver} (doctor={})", if doc_ok { "ok" } else { "warn" }),
            )
        } else {
            (false, ver)
        }
    } else {
        (true, "disabled".into())
    };
    items.push(CheckItem {
        name: "harriet".into(),
        ok: harriet_ok,
        detail: harriet_det,
    });

    for (name, prov) in &cfg.global.providers {
        let url = format!("{}/models", prov.base_url.trim_end_matches('/'));
        let (ok, det) = check_http(&url).await;
        items.push(CheckItem {
            name: format!("provider:{name}"),
            ok,
            detail: format!("{url} -> {det}"),
        });
    }

    let picot_health = format!(
        "{}/api/health",
        cfg.global.integrations.picot.url.trim_end_matches('/')
    );
    let (picot_ok, picot_det) = check_http(&picot_health).await;
    items.push(CheckItem {
        name: "picot".into(),
        ok: picot_ok,
        detail: format!("{picot_health} -> {picot_det}"),
    });

    println!("{}", color::banner("flow doctor:"));
    for item in &items {
        let mark = if item.ok {
            color::ok("[OK  ]")
        } else {
            color::warn("[WARN]")
        };
        println!("  {mark} {:<18} {}", item.name, item.detail);
    }

    if !pi_ok {
        return Err(FlowError::Runner(
            "required binary 'pi' not available".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, ProfileConfig};

    fn resolved(profile: ProfileConfig) -> ResolvedConfig {
        ResolvedConfig {
            global: Config::default(),
            project: Default::default(),
            active_workflow_name: None,
            active_workflow: None,
            active_profile_name: "test".into(),
            active_profile: profile,
            project_name: "test".into(),
        }
    }

    #[test]
    fn pi_required_when_default_profile_uses_pi_dev() {
        // Default profile has plan_runner/step_runner = "pi-dev".
        assert!(pi_binary_required(&resolved(ProfileConfig::default())));
    }

    #[test]
    fn pi_required_with_inline_model_suffix() {
        let p = ProfileConfig {
            plan_runner: "pi-dev@some-model".to_string(),
            ..Default::default()
        };
        assert!(pi_binary_required(&resolved(p)));
    }

    #[test]
    fn pi_not_required_for_other_runners() {
        let p = ProfileConfig {
            plan_runner: "agy".to_string(),
            step_runner: "agy".to_string(),
            triage_runner: "agy".to_string(),
            handoff_runner: "agy".to_string(),
            complete_runner: "agy".to_string(),
            ..Default::default()
        };
        assert!(!pi_binary_required(&resolved(p)));
    }
}
