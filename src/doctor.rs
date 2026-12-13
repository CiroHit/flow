use std::process::Command;
use std::time::Duration;

use crate::config::ResolvedConfig;
use crate::error::FlowError;
use crate::ui::color;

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

    let (pi_ok, pi_det) = check_binary("pi");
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
