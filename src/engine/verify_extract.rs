/// Language-agnostic compact diagnostic extractor for failed verify/build outputs.
///
/// Produces a concise snippet: short head + first few matching error lines
/// (error/FAILED/traceback/exception/`path:line`) + short tail, removing
/// noisy repetition so local LLMs see the root cause immediately.
pub fn extract_verify_diagnostics(raw: &str, profile: Option<&str>) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() <= 24 && trimmed.len() <= 1500 {
        return trimmed.to_string();
    }

    let resolved = resolve_profile(profile.unwrap_or("auto"), trimmed);
    let patterns = error_markers(resolved);

    let head_count = 6usize.min(lines.len());
    let tail_count = 6usize.min(lines.len());

    let mut out: Vec<String> = Vec::new();
    for line in &lines[..head_count] {
        out.push((*line).to_string());
    }

    let mut hits = 0usize;
    const MAX_HITS: usize = 3;
    let body_end = lines.len().saturating_sub(tail_count);
    let mut selected_indices = Vec::new();
    for (idx, line) in lines.iter().enumerate().take(body_end).skip(head_count) {
        if hits >= MAX_HITS {
            break;
        }
        let lower = line.to_lowercase();
        if patterns.iter().any(|p| lower.contains(p)) {
            hits += 1;
            selected_indices.push(idx);
        }
    }

    if !selected_indices.is_empty() {
        out.push("... [key diagnostics] ...".to_string());
        for idx in selected_indices {
            out.push(lines[idx].to_string());
            if idx + 1 < body_end {
                out.push(lines[idx + 1].to_string());
            }
        }
    }

    if body_end > head_count {
        out.push("... [tail] ...".to_string());
        for line in &lines[lines.len() - tail_count..] {
            out.push((*line).to_string());
        }
    }

    let joined = out.join("\n");
    if joined.len() > 2000 {
        let truncated: String = joined.chars().take(1990).collect();
        format!("{truncated}\n... [truncated]")
    } else {
        joined
    }
}

fn resolve_profile<'a>(profile: &'a str, output: &str) -> &'a str {
    let p = profile.trim().to_ascii_lowercase();
    match p.as_str() {
        "cargo" | "rust" => "cargo",
        "ts" | "js" | "tsc" | "eslint" | "vitest" => "ts",
        "python" | "pytest" | "mypy" => "python",
        "java" | "mvn" | "gradle" => "java",
        "generic" => "generic",
        _ => {
            let lower = output.to_lowercase();
            if lower.contains("error[e") || lower.contains("rustc") || lower.contains("cargo") {
                "cargo"
            } else if lower.contains("traceback (most recent call last)")
                || lower.contains("pytest")
                || lower.contains("mypy")
            {
                "python"
            } else if lower.contains("error ts")
                || lower.contains("vitest")
                || lower.contains("eslint")
            {
                "ts"
            } else if lower.contains("[error]")
                && (lower.contains("maven") || lower.contains(".java:"))
            {
                "java"
            } else {
                "generic"
            }
        }
    }
}

fn error_markers(profile: &str) -> &'static [&'static str] {
    match profile {
        "cargo" => &[
            "error[e",
            "error:",
            "panicked at",
            "test result: failed",
            "failed",
        ],
        "ts" => &[
            "error ts",
            "fail ",
            "failed",
            "assertionerror",
            "syntaxerror",
            "typeerror",
        ],
        "python" => &[
            "traceback (most recent call last)",
            "assertionerror",
            "typeerror",
            "failed",
            "error:",
        ],
        "java" => &[
            "[error]",
            "exception",
            "compilation failure",
            "failed",
            "error:",
        ],
        _ => &[
            "error[e",
            "error:",
            "failed",
            "traceback",
            "exception",
            "panicked at",
            "assertionerror",
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_cargo_error_from_long_output() {
        let mut raw = String::from("   Compiling foo v0.1.0\n");
        for i in 0..40 {
            raw.push_str(&format!("   info line {i}\n"));
        }
        raw.push_str("error[E0308]: mismatched types\n  --> src/lib.rs:12:5\n");
        for i in 0..40 {
            raw.push_str(&format!("   trailing noise {i}\n"));
        }
        raw.push_str("error: could not compile `foo`\n");
        let extracted = extract_verify_diagnostics(&raw, Some("auto"));
        assert!(extracted.contains("error[E0308]: mismatched types"));
        assert!(extracted.contains("src/lib.rs:12:5"));
        assert!(extracted.contains("could not compile `foo`"));
        assert!(extracted.len() < raw.len());
    }

    #[test]
    fn extracts_typescript_error() {
        let mut raw = String::from("> tsc --noEmit\n");
        for i in 0..35 {
            raw.push_str(&format!("checking file {i}.ts\n"));
        }
        raw.push_str(
            "src/app.ts(14,7): error TS2322: Type 'string' is not assignable to type 'number'.\n",
        );
        for i in 0..35 {
            raw.push_str(&format!("more output {i}\n"));
        }
        let extracted = extract_verify_diagnostics(&raw, Some("ts"));
        assert!(extracted.contains("error TS2322"));
    }

    #[test]
    fn extracts_python_traceback() {
        let mut raw = String::from("pytest tests/\n");
        for i in 0..35 {
            raw.push_str(&format!("collected item {i}\n"));
        }
        raw.push_str("Traceback (most recent call last):\n  File \"test_x.py\", line 10, in test_a\nAssertionError: 1 != 2\n");
        for i in 0..35 {
            raw.push_str(&format!("footer {i}\n"));
        }
        let extracted = extract_verify_diagnostics(&raw, Some("python"));
        assert!(extracted.contains("Traceback (most recent call last):"));
    }

    #[test]
    fn extracts_java_maven_error() {
        let mut raw = String::from("[INFO] Building demo 1.0\n");
        for i in 0..35 {
            raw.push_str(&format!("[INFO] scanning {i}\n"));
        }
        raw.push_str("[ERROR] /src/Main.java:[18,5] cannot find symbol\n  symbol: variable foo\n");
        for i in 0..35 {
            raw.push_str(&format!("[INFO] done {i}\n"));
        }
        let extracted = extract_verify_diagnostics(&raw, Some("java"));
        assert!(extracted.contains("[ERROR] /src/Main.java:[18,5] cannot find symbol"));
    }

    #[test]
    fn short_output_returned_verbatim() {
        // Boundary 1: exactly 24 lines, well under 1500 chars.
        let lines: Vec<String> = (1..=24).map(|i| format!("line {i} output")).collect();
        let raw_24 = lines.join("\n");
        let extracted = extract_verify_diagnostics(&raw_24, Some("auto"));
        assert_eq!(extracted.trim(), raw_24.trim());
        assert!(!extracted.contains("... [key diagnostics] ..."));
        assert!(!extracted.contains("... [tail] ..."));
        assert!(!extracted.contains("... [truncated]"));

        // Boundary 2: under 24 lines, exactly 1500 chars.
        let pad = 1500 - "header".len() - 1; // 1 for trailing newline
        let raw_1500 = format!("header\n{}", "x".repeat(pad));
        assert_eq!(raw_1500.trim().len(), 1500);
        let extracted = extract_verify_diagnostics(&raw_1500, Some("auto"));
        assert_eq!(extracted.trim(), raw_1500.trim());
        assert!(!extracted.contains("... [key diagnostics] ..."));
        assert!(!extracted.contains("... [tail] ..."));
        assert!(!extracted.contains("... [truncated]"));
    }
}
