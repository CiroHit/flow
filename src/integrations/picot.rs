use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use reqwest::multipart::{Form, Part};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::engine::plan::{parse_plan, PlanDocument};
use crate::error::FlowError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PicotPublishResult {
    pub document_id: String,
    pub version_id: String,
    pub status: String,
    pub tags: String,
    pub sha256: String,
    pub document_url: String,
}

#[derive(Debug, Deserialize)]
struct ImportResponse {
    #[serde(rename = "documentId")]
    document_id: Option<String>,
    #[serde(rename = "versionId")]
    version_id: Option<String>,
    duplicate: Option<bool>,
    error: Option<String>,
}

pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn detect_git_branch(repo_dir: &Path) -> String {
    Command::new("git")
        .args([
            "-C",
            &repo_dir.to_string_lossy(),
            "rev-parse",
            "--abbrev-ref",
            "HEAD",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "local".to_string())
}

pub fn render_plan_html(
    project: &str,
    branch: &str,
    plan: &PlanDocument,
    progress_md: Option<&str>,
) -> String {
    let done = plan.count_done();
    let total = plan.tasks.len();
    let pct = (done * 100).checked_div(total).unwrap_or(0);
    let goal = plan.goal.as_deref().unwrap_or("Piano operativo");
    let short_goal: String = if goal.chars().count() > 72 {
        format!("{}...", goal.chars().take(69).collect::<String>())
    } else {
        goal.to_string()
    };
    let title = format!("Piano {project} — {short_goal}");
    let now = chrono::Utc::now().format("%Y-%m-%d %H:%M UTC").to_string();

    let mut tasks_html = String::new();
    if plan.tasks.is_empty() {
        tasks_html.push_str("<p class=\"muted\">Nessun micro-task rilevato in PLAN.md.</p>");
    } else {
        for task in &plan.tasks {
            let status_cls = if task.done { "done" } else { "pending" };
            let badge_cls = if task.done { "b-done" } else { "b-todo" };
            let badge_txt = if task.done { "DONE" } else { "TODO" };
            let id_html = task
                .id
                .as_deref()
                .map(|id| format!("<span class=\"task-id\">{}</span>", escape_html(id)))
                .unwrap_or_default();
            let files_html = if task.files.is_empty() {
                String::new()
            } else {
                format!(
                    "<div><strong>Files:</strong> {}</div>",
                    escape_html(&task.files.join(", "))
                )
            };
            let verify_html = task
                .verify
                .as_deref()
                .map(|v| {
                    format!(
                        "<div><strong>Verify:</strong> <code>{}</code></div>",
                        escape_html(v)
                    )
                })
                .unwrap_or_default();

            tasks_html.push_str(&format!(
                "<div class=\"task {status_cls}\"><div class=\"task-head\"><span class=\"badge {badge_cls}\">{badge_txt}</span>{id_html}<span class=\"task-title\">{}</span></div><div class=\"task-meta\">{files_html}{verify_html}</div></div>\n",
                escape_html(&task.title)
            ));
        }
    }

    let progress_html = progress_md
        .map(|p| {
            format!(
                "<details><summary>PROGRESS.md</summary><pre><code>{}</code></pre></details>",
                escape_html(p)
            )
        })
        .unwrap_or_default();

    format!(
        r#"<!doctype html>
<html lang="it">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>{title_esc}</title>
<meta name="description" content="{desc_esc}">
<style>
  :root {{ --bg:#0b1120; --card:#111827; --card2:#1e293b; --border:#293548; --text:#e2e8f0; --muted:#94a3b8; --accent:#38bdf8; --ok:#22c55e; --warn:#f59e0b; }}
  * {{ box-sizing: border-box; }}
  body {{ margin:0; padding:28px 18px 48px; background:var(--bg); color:var(--text); font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif; line-height:1.55; }}
  .wrap {{ max-width:920px; margin:0 auto; }}
  header {{ background:linear-gradient(135deg,#0f172a,#1e293b); border:1px solid var(--border); border-radius:14px; padding:22px 24px; margin-bottom:20px; }}
  .kicker {{ font-size:12px; text-transform:uppercase; letter-spacing:0.08em; color:var(--accent); font-weight:700; }}
  h1 {{ margin:6px 0 10px; font-size:24px; }}
  .meta-row {{ display:flex; flex-wrap:wrap; gap:10px; font-size:13px; color:var(--muted); }}
  .pill {{ background:var(--card); border:1px solid var(--border); border-radius:999px; padding:3px 10px; }}
  .bar {{ height:8px; background:var(--card); border-radius:999px; overflow:hidden; margin-top:14px; border:1px solid var(--border); }}
  .fill {{ height:100%; background:var(--ok); width:{pct}%; }}
  section {{ background:var(--card); border:1px solid var(--border); border-radius:14px; padding:18px 22px; margin-bottom:18px; }}
  h2 {{ margin:0 0 12px; font-size:18px; }}
  .task {{ background:var(--card2); border:1px solid var(--border); border-left:4px solid var(--warn); border-radius:10px; padding:12px 14px; margin-bottom:10px; }}
  .task.done {{ border-left-color:var(--ok); opacity:0.85; }}
  .task-head {{ display:flex; flex-wrap:wrap; align-items:center; gap:8px; }}
  .badge {{ font-size:11px; font-weight:700; padding:2px 8px; border-radius:999px; }}
  .b-todo {{ background:rgba(245,158,11,0.16); color:#fbbf24; border:1px solid rgba(245,158,11,0.4); }}
  .b-done {{ background:rgba(34,197,94,0.16); color:#4ade80; border:1px solid rgba(34,197,94,0.4); }}
  .task-id {{ font-weight:700; color:var(--accent); }}
  .task-meta {{ margin-top:8px; font-size:13px; color:var(--muted); display:grid; gap:4px; }}
  code {{ background:#0f172a; border:1px solid var(--border); padding:1px 6px; border-radius:5px; font-size:0.9em; color:#bae6fd; }}
  pre {{ background:#0f172a; border:1px solid var(--border); border-radius:10px; padding:12px; overflow-x:auto; }}
  pre code {{ border:0; padding:0; }}
  details {{ margin-top:10px; background:var(--card2); border:1px solid var(--border); border-radius:10px; padding:10px 14px; }}
  summary {{ cursor:pointer; font-weight:600; color:var(--accent); }}
  .muted {{ color:var(--muted); }}
</style>
</head>
<body>
<div class="wrap">
  <header>
    <div class="kicker">flow · Piano Operativo</div>
    <h1>{proj_esc} — {goal_esc}</h1>
    <div class="meta-row">
      <span class="pill">Branch: <strong>{branch_esc}</strong></span>
      <span class="pill">Progresso: <strong>{done}/{total} ({pct}%)</strong></span>
      <span class="pill">Generato: {now_esc}</span>
    </div>
    <div class="bar"><div class="fill"></div></div>
  </header>
  <section>
    <h2>Micro-task ({done}/{total})</h2>
    {tasks_html}
  </section>
  <section>
    <h2>Dettagli (PLAN.md &amp; PROGRESS.md)</h2>
    <details open><summary>PLAN.md</summary><pre><code>{plan_esc}</code></pre></details>
    {progress_html}
  </section>
</div>
</body>
</html>
"#,
        title_esc = escape_html(&title),
        desc_esc = escape_html(goal),
        proj_esc = escape_html(project),
        goal_esc = escape_html(&short_goal),
        branch_esc = escape_html(branch),
        now_esc = escape_html(&now),
        plan_esc = escape_html(&plan.raw),
    )
}

pub async fn publish_plan_to_picot(
    repo_dir: &Path,
    picot_url: &str,
    project_name: &str,
) -> Result<PicotPublishResult, FlowError> {
    let plan_path = repo_dir.join("PLAN.md");
    if !plan_path.is_file() {
        return Err(FlowError::Usage(format!(
            "PLAN.md not found in {}",
            repo_dir.display()
        )));
    }
    let plan_raw = fs::read_to_string(&plan_path)?;
    let plan = parse_plan(&plan_raw);
    let progress_path = repo_dir.join("PROGRESS.md");
    let progress_raw = if progress_path.is_file() {
        Some(fs::read_to_string(&progress_path)?)
    } else {
        None
    };

    let branch = detect_git_branch(repo_dir);
    let html = render_plan_html(project_name, &branch, &plan, progress_raw.as_deref());
    let tags = format!("{project_name}, da leggere, plan");
    let filename = format!("{project_name}-plan.html");
    upload_html_to_picot(picot_url, &filename, &tags, &html).await
}

fn render_inline_segment(text: &str) -> String {
    let escaped = escape_html(text);
    // Replace **bold** first, then *italic*
    let mut out = String::with_capacity(escaped.len());
    let mut rest = escaped.as_str();
    while let Some(start) = rest.find("**") {
        out.push_str(&render_italic(&rest[..start]));
        let after_start = &rest[start + 2..];
        if let Some(end) = after_start.find("**") {
            out.push_str("<strong>");
            out.push_str(&render_italic(&after_start[..end]));
            out.push_str("</strong>");
            rest = &after_start[end + 2..];
        } else {
            out.push_str("**");
            rest = after_start;
        }
    }
    out.push_str(&render_italic(rest));
    out
}

fn render_italic(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('*') {
        let after_start = &rest[start + 1..];
        if let Some(end) = after_start.find('*') {
            if end > 0 {
                out.push_str(&rest[..start]);
                out.push_str("<em>");
                out.push_str(&after_start[..end]);
                out.push_str("</em>");
                rest = &after_start[end + 1..];
                continue;
            }
        }
        out.push_str(&rest[..=start]);
        rest = after_start;
    }
    out.push_str(rest);
    out
}

fn render_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('`') {
        out.push_str(&render_inline_segment(&rest[..start]));
        let after_start = &rest[start + 1..];
        if let Some(end) = after_start.find('`') {
            out.push_str("<code>");
            out.push_str(&escape_html(&after_start[..end]));
            out.push_str("</code>");
            rest = &after_start[end + 1..];
        } else {
            out.push('`');
            rest = after_start;
        }
    }
    out.push_str(&render_inline_segment(rest));
    out
}

fn parse_ordered_item(trimmed: &str) -> Option<&str> {
    let dot = trimmed.find(". ")?;
    let prefix = &trimmed[..dot];
    if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_digit()) {
        Some(trimmed[dot + 2..].trim())
    } else {
        None
    }
}

pub fn markdown_to_html(md: &str) -> String {
    #[derive(PartialEq)]
    enum ListKind {
        None,
        Unordered,
        Ordered,
    }

    let mut out = String::new();
    let mut in_code = false;
    let mut list_kind = ListKind::None;
    let mut para_buf: Vec<String> = Vec::new();

    let flush_para = |out: &mut String, buf: &mut Vec<String>| {
        if !buf.is_empty() {
            out.push_str("<p>");
            out.push_str(&render_inline(&buf.join(" ")));
            out.push_str("</p>\n");
            buf.clear();
        }
    };

    let close_list = |out: &mut String, kind: &mut ListKind| match kind {
        ListKind::Unordered => {
            out.push_str("</ul>\n");
            *kind = ListKind::None;
        }
        ListKind::Ordered => {
            out.push_str("</ol>\n");
            *kind = ListKind::None;
        }
        ListKind::None => {}
    };

    for raw_line in md.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();

        if trimmed.starts_with("```") {
            flush_para(&mut out, &mut para_buf);
            close_list(&mut out, &mut list_kind);
            if in_code {
                out.push_str("</code></pre>\n");
                in_code = false;
            } else {
                out.push_str("<pre><code>");
                in_code = true;
            }
            continue;
        }

        if in_code {
            out.push_str(&escape_html(line));
            out.push('\n');
            continue;
        }

        if trimmed.is_empty() {
            flush_para(&mut out, &mut para_buf);
            close_list(&mut out, &mut list_kind);
            continue;
        }

        if trimmed == "---" || trimmed == "***" {
            flush_para(&mut out, &mut para_buf);
            close_list(&mut out, &mut list_kind);
            out.push_str("<hr />\n");
            continue;
        }

        if let Some(heading) = trimmed
            .strip_prefix("#### ")
            .map(|t| ("h4", t))
            .or_else(|| trimmed.strip_prefix("### ").map(|t| ("h3", t)))
            .or_else(|| trimmed.strip_prefix("## ").map(|t| ("h2", t)))
            .or_else(|| trimmed.strip_prefix("# ").map(|t| ("h1", t)))
        {
            flush_para(&mut out, &mut para_buf);
            close_list(&mut out, &mut list_kind);
            out.push_str(&format!(
                "<{}>{}</{}>\n",
                heading.0,
                render_inline(heading.1.trim()),
                heading.0
            ));
            continue;
        }

        if let Some(quote) = trimmed.strip_prefix("> ") {
            flush_para(&mut out, &mut para_buf);
            close_list(&mut out, &mut list_kind);
            out.push_str(&format!(
                "<blockquote>{}</blockquote>\n",
                render_inline(quote.trim())
            ));
            continue;
        }

        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush_para(&mut out, &mut para_buf);
            if list_kind == ListKind::Ordered {
                close_list(&mut out, &mut list_kind);
            }
            if list_kind == ListKind::None {
                out.push_str("<ul>\n");
                list_kind = ListKind::Unordered;
            }
            out.push_str(&format!("  <li>{}</li>\n", render_inline(item.trim())));
            continue;
        }

        if let Some(item) = parse_ordered_item(trimmed) {
            flush_para(&mut out, &mut para_buf);
            if list_kind == ListKind::Unordered {
                close_list(&mut out, &mut list_kind);
            }
            if list_kind == ListKind::None {
                out.push_str("<ol>\n");
                list_kind = ListKind::Ordered;
            }
            out.push_str(&format!("  <li>{}</li>\n", render_inline(item)));
            continue;
        }

        close_list(&mut out, &mut list_kind);
        para_buf.push(trimmed.to_string());
    }

    flush_para(&mut out, &mut para_buf);
    close_list(&mut out, &mut list_kind);
    if in_code {
        out.push_str("</code></pre>\n");
    }
    out
}

pub fn render_analysis_html(
    project_name: &str,
    branch: &str,
    query: &str,
    markdown_report: &str,
) -> String {
    let esc_proj = escape_html(project_name);
    let esc_branch = escape_html(branch);
    let esc_query = escape_html(query);
    let rendered_report = markdown_to_html(markdown_report);

    format!(
        r#"<!doctype html>
<html lang="it">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{esc_proj} — Analysis Report</title>
  <style>
    :root {{ --bg: #0f172a; --card: #1e293b; --text: #f8fafc; --muted: #94a3b8; --accent: #38bdf8; --border: #334155; --code-bg: #0b1220; }}
    body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: var(--bg); color: var(--text); margin: 0; padding: 2rem 1rem; line-height: 1.65; }}
    .container {{ max-width: 920px; margin: 0 auto; }}
    header {{ background: var(--card); border: 1px solid var(--border); border-radius: 12px; padding: 1.5rem; margin-bottom: 1.5rem; }}
    header h1 {{ margin: 0 0 0.5rem 0; font-size: 1.5rem; color: var(--accent); }}
    .meta {{ color: var(--muted); font-size: 0.9rem; }}
    .query-box {{ background: var(--card); border: 1px solid var(--border); border-left: 4px solid var(--accent); border-radius: 8px; padding: 1rem 1.25rem; margin-bottom: 1.5rem; }}
    .report-box {{ background: var(--card); border: 1px solid var(--border); border-radius: 12px; padding: 1.5rem 1.75rem; }}
    .report-box h1 {{ font-size: 1.45rem; color: var(--accent); margin: 0 0 0.75rem 0; }}
    .report-box h2 {{ font-size: 1.2rem; color: #e2e8f0; border-bottom: 1px solid var(--border); padding-bottom: 0.35rem; margin: 1.5rem 0 0.75rem 0; }}
    .report-box h3 {{ font-size: 1.05rem; color: #cbd5e1; margin: 1.15rem 0 0.5rem 0; }}
    .report-box p {{ margin: 0.6rem 0; }}
    .report-box ul, .report-box ol {{ margin: 0.5rem 0 0.9rem 0; padding-left: 1.5rem; }}
    .report-box li {{ margin: 0.35rem 0; }}
    .report-box hr {{ border: 0; border-top: 1px solid var(--border); margin: 1.25rem 0; }}
    .report-box blockquote {{ border-left: 3px solid var(--accent); margin: 0.8rem 0; padding: 0.25rem 0.9rem; color: var(--muted); }}
    code {{ font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 0.88em; background: var(--code-bg); padding: 0.15rem 0.38rem; border-radius: 5px; color: #7dd3fc; }}
    pre {{ background: var(--code-bg); border: 1px solid var(--border); border-radius: 8px; padding: 1rem; overflow-x: auto; margin: 0.9rem 0; }}
    pre code {{ background: transparent; padding: 0; color: var(--text); font-size: 0.88rem; }}
  </style>
</head>
<body>
  <div class="container">
    <header>
      <h1>{esc_proj} — Analisi</h1>
      <div class="meta">Branch: <strong>{esc_branch}</strong> | Generato da <code>flow analyze</code></div>
    </header>
    <div class="query-box">
      <strong>Query:</strong> {esc_query}
    </div>
    <div class="report-box">
      {rendered_report}
    </div>
  </div>
</body>
</html>
"#
    )
}

pub async fn publish_analysis_to_picot(
    repo_dir: &Path,
    picot_url: &str,
    project_name: &str,
    query: &str,
    markdown_report: &str,
) -> Result<PicotPublishResult, FlowError> {
    let branch = detect_git_branch(repo_dir);
    let html = render_analysis_html(project_name, &branch, query, markdown_report);
    let tags = format!("{project_name}, da leggere, analysis");
    let filename = format!("{project_name}-analysis.html");
    upload_html_to_picot(picot_url, &filename, &tags, &html).await
}

pub async fn upload_html_to_picot(
    picot_url: &str,
    filename: &str,
    tags: &str,
    html: &str,
) -> Result<PicotPublishResult, FlowError> {
    let bytes = html.as_bytes().to_vec();
    let local_sha = sha256_hex(&bytes);
    let base = picot_url.trim_end_matches('/');

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| FlowError::Integration("picot", format!("http client init: {e}")))?;

    let part = Part::bytes(bytes)
        .file_name(filename.to_string())
        .mime_str("text/html")
        .map_err(|e| FlowError::Integration("picot", format!("mime error: {e}")))?;
    let form = Form::new()
        .part("file", part)
        .text("tags", tags.to_string());

    let res = client
        .post(format!("{base}/api/import"))
        .multipart(form)
        .send()
        .await
        .map_err(|e| FlowError::Integration("picot", format!("upload failed: {e}")))?;

    let status_code = res.status();
    let body_text = res
        .text()
        .await
        .map_err(|e| FlowError::Integration("picot", format!("read body failed: {e}")))?;

    let parsed: ImportResponse = serde_json::from_str(&body_text).map_err(|e| {
        FlowError::Integration(
            "picot",
            format!("non-JSON response (HTTP {status_code}): {e}"),
        )
    })?;

    if !status_code.is_success() {
        let msg = parsed.error.unwrap_or(body_text);
        return Err(FlowError::Integration(
            "picot",
            format!("import failed (HTTP {status_code}): {msg}"),
        ));
    }

    let document_id = parsed
        .document_id
        .ok_or_else(|| FlowError::Integration("picot", "response missing documentId".into()))?;
    let version_id = parsed
        .version_id
        .ok_or_else(|| FlowError::Integration("picot", "response missing versionId".into()))?;

    let verify_res = client
        .get(format!("{base}/api/version/{version_id}"))
        .send()
        .await
        .map_err(|e| FlowError::Integration("picot", format!("SHA-256 GET failed: {e}")))?;

    if !verify_res.status().is_success() {
        return Err(FlowError::Integration(
            "picot",
            format!("SHA-256 verification HTTP {}", verify_res.status()),
        ));
    }
    let remote_bytes = verify_res
        .bytes()
        .await
        .map_err(|e| FlowError::Integration("picot", format!("SHA-256 read failed: {e}")))?;
    let remote_sha = sha256_hex(&remote_bytes);
    if remote_sha != local_sha {
        return Err(FlowError::Integration(
            "picot",
            format!("SHA-256 mismatch (local={local_sha}, remote={remote_sha})"),
        ));
    }

    let status = if parsed.duplicate.unwrap_or(false) {
        "duplicate".to_string()
    } else {
        "imported".to_string()
    };

    Ok(PicotPublishResult {
        document_url: format!("{base}/document/{document_id}"),
        document_id,
        version_id,
        status,
        tags: tags.to_string(),
        sha256: local_sha,
    })
}
