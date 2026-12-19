pub mod color;
pub mod console;

use std::time::Duration;

use chrono::Local;

pub fn now_timestamp() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn format_duration(d: Duration) -> String {
    let secs = d.as_secs_f64();
    if secs < 60.0 {
        format!("{secs:.1}s")
    } else {
        let total = d.as_secs();
        let hours = total / 3600;
        let mins = (total % 3600) / 60;
        let rem_secs = total % 60;
        if hours > 0 {
            format!("{hours}h {mins:02}m {rem_secs:02}s")
        } else {
            format!("{mins}m {rem_secs:02}s")
        }
    }
}

pub fn now_time() -> String {
    Local::now().format("%H:%M:%S").to_string()
}

pub fn format_turn_banner(prev_elapsed: Option<Duration>) -> String {
    let ts = now_time();
    match prev_elapsed {
        Some(d) => format!("• turn [{ts}] (prev: {})", format_duration(d)),
        None => format!("• turn [{ts}]"),
    }
}

const BANNER_RULE: &str = "────────────────────────────────────────";

pub fn format_startup_header(mode: &str, project: &str) -> String {
    format!(
        "⚡ flow v{} · {mode} · {project}",
        env!("CARGO_PKG_VERSION")
    )
}

pub fn format_phase_banner(title: &str, detail: Option<&str>) -> String {
    let ts = now_timestamp();
    let suffix = detail.map(|d| format!(" | {d}")).unwrap_or_default();
    format!("\n{BANNER_RULE}\n▶ {title} [{ts}]{suffix}\n{BANNER_RULE}")
}

pub fn format_subphase_banner(title: &str) -> String {
    format!("\n── ▶ {title} ──")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_durations_and_turn_banners() {
        assert_eq!(format_duration(Duration::from_millis(1250)), "1.2s");
        assert_eq!(format_duration(Duration::from_secs(95)), "1m 35s");
        assert_eq!(format_duration(Duration::from_secs(3665)), "1h 01m 05s");

        let first = format_turn_banner(None);
        assert!(first.starts_with("• turn ["));
        assert!(!first.contains("prev:"));

        let next = format_turn_banner(Some(Duration::from_secs(12)));
        assert!(next.contains("(prev: 12.0s)"));

        let phase = format_phase_banner("[1/3] PLAN", Some("prev: 10.0s"));
        assert!(phase.contains("▶ [1/3] PLAN ["));
        assert!(phase.contains("| prev: 10.0s"));
        assert!(phase.contains("────"));
    }
}
