#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const PICOT_URL = (process.env.PICOT_URL || "http://localhost:3030").replace(/\/+$/, "");

function parseArgs(argv) {
  const opts = { noUpload: false, out: undefined };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--no-upload") opts.noUpload = true;
    else if (arg === "--out") {
      opts.out = argv[++i];
      if (!opts.out) throw new Error("Missing value for --out");
    } else if (arg === "-h" || arg === "--help") {
      console.log("Usage: plan-to-picot.mjs [--no-upload] [--out <file.html>]");
      process.exit(0);
    } else {
      throw new Error(`Unknown argument: ${arg}`);
    }
  }
  return opts;
}

function escapeHtml(s) {
  return String(s)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function formatInline(s) {
  let out = escapeHtml(s);
  out = out.replace(/`([^`]+)`/g, "<code>$1</code>");
  out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  return out;
}

function detectGitInfo(cwd) {
  const rootRes = spawnSync("git", ["-C", cwd, "rev-parse", "--show-toplevel"], { encoding: "utf8" });
  const branchRes = spawnSync("git", ["-C", cwd, "rev-parse", "--abbrev-ref", "HEAD"], { encoding: "utf8" });
  const project =
    rootRes.status === 0 && rootRes.stdout.trim()
      ? path.basename(rootRes.stdout.trim()).toLowerCase()
      : path.basename(cwd).toLowerCase() || "project";
  const branch = branchRes.status === 0 && branchRes.stdout.trim() ? branchRes.stdout.trim() : "local";
  return { project, branch };
}

function parsePlan(md) {
  const lines = md.split(/\r?\n/);
  const tasks = [];
  let goal = "";
  let inGoal = false;

  for (const line of lines) {
    if (/^#{1,3}\s+Goal\b/i.test(line)) {
      inGoal = true;
      continue;
    }
    if (inGoal) {
      if (/^#{1,3}\s+/.test(line)) {
        inGoal = false;
      } else if (line.trim() && !goal) {
        goal = line.trim().replace(/^[-*]\s+/, "");
      }
    }

    const m = line.match(/^\s*-\s+\[([ xX])\]\s+(.*)$/);
    if (m) {
      const done = m[1].toLowerCase() === "x";
      const raw = m[2].trim();
      const parts = raw.split("|").map((p) => p.trim());
      let title = parts[0] || raw;
      let id = "";
      const idMatch = title.match(/^\*\*([^*]+)\*\*\s*:\s*(.*)$/);
      if (idMatch) {
        id = idMatch[1].trim();
        title = idMatch[2].trim();
      }
      let files = "";
      let verify = "";
      const extra = [];
      for (const p of parts.slice(1)) {
        if (/^Files:/i.test(p)) files = p.replace(/^Files:\s*/i, "");
        else if (/^Verify:/i.test(p)) verify = p.replace(/^Verify:\s*/i, "");
        else extra.push(p);
      }
      tasks.push({ done, id, title, files, verify, extra });
    }
  }

  return { goal, tasks };
}

function renderMarkdownLite(md) {
  const lines = md.split(/\r?\n/);
  const html = [];
  let inList = false;
  let inCode = false;

  const closeList = () => {
    if (inList) {
      html.push("</ul>");
      inList = false;
    }
  };

  for (const line of lines) {
    if (line.trim().startsWith("```")) {
      closeList();
      if (!inCode) {
        inCode = true;
        html.push("<pre><code>");
      } else {
        inCode = false;
        html.push("</code></pre>");
      }
      continue;
    }
    if (inCode) {
      html.push(`${escapeHtml(line)}\n`);
      continue;
    }
    if (!line.trim()) {
      closeList();
      continue;
    }
    const h = line.match(/^(#{1,4})\s+(.*)$/);
    if (h) {
      closeList();
      const lvl = Math.min(h[1].length + 1, 4);
      html.push(`<h${lvl}>${formatInline(h[2])}</h${lvl}>`);
      continue;
    }
    const li = line.match(/^\s*[-*]\s+(.*)$/);
    if (li) {
      if (!inList) {
        html.push("<ul>");
        inList = true;
      }
      html.push(`<li>${formatInline(li[1])}</li>`);
      continue;
    }
    closeList();
    html.push(`<p>${formatInline(line)}</p>`);
  }
  closeList();
  if (inCode) html.push("</code></pre>");
  return html.join("\n");
}

function buildHtml({ project, branch, planMd, progressMd }) {
  const { goal, tasks } = parsePlan(planMd);
  const doneCount = tasks.filter((t) => t.done).length;
  const totalCount = tasks.length;
  const pct = totalCount > 0 ? Math.round((doneCount / totalCount) * 100) : 0;
  const now = new Date().toISOString().slice(0, 16).replace("T", " ") + " UTC";
  const shortGoal = goal ? (goal.length > 72 ? `${goal.slice(0, 69)}...` : goal) : "Piano operativo";
  const title = `Piano ${project} — ${shortGoal}`;
  const description = goal || `Piano di esecuzione pi-flow per ${project} (${totalCount} task)`;

  const tasksHtml =
    tasks.length > 0
      ? tasks
          .map(
            (t) => `
      <div class="task ${t.done ? "done" : "pending"}">
        <div class="task-head">
          <span class="badge ${t.done ? "b-done" : "b-todo"}">${t.done ? "DONE" : "TODO"}</span>
          ${t.id ? `<span class="task-id">${escapeHtml(t.id)}</span>` : ""}
          <span class="task-title">${formatInline(t.title)}</span>
        </div>
        ${
          t.files || t.verify || t.extra.length
            ? `<div class="task-meta">
          ${t.files ? `<div><strong>Files:</strong> ${formatInline(t.files)}</div>` : ""}
          ${t.verify ? `<div><strong>Verify:</strong> ${formatInline(t.verify)}</div>` : ""}
          ${t.extra.map((e) => `<div>${formatInline(e)}</div>`).join("")}
        </div>`
            : ""
        }
      </div>`
          )
          .join("\n")
      : `<p class="muted">Nessun micro-task <code>- [ ]</code> rilevato in PLAN.md.</p>`;

  const progressSection = progressMd
    ? `
    <details>
      <summary>PROGRESS.md (${progressMd.split(/\r?\n/).length} righe)</summary>
      <div class="md-body">${renderMarkdownLite(progressMd)}</div>
    </details>`
    : "";

  return `<!doctype html>
<html lang="it">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>${escapeHtml(title)}</title>
<meta name="description" content="${escapeHtml(description)}">
<style>
  :root {
    --bg: #0b1120;
    --card: #111827;
    --card-2: #1e293b;
    --border: #293548;
    --text: #e2e8f0;
    --muted: #94a3b8;
    --accent: #38bdf8;
    --ok: #22c55e;
    --warn: #f59e0b;
  }
  * { box-sizing: border-box; }
  body {
    margin: 0;
    padding: 28px 18px 48px;
    background: var(--bg);
    color: var(--text);
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    line-height: 1.55;
  }
  .wrap { max-width: 920px; margin: 0 auto; }
  header {
    background: linear-gradient(135deg, #0f172a, #1e293b);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 22px 24px;
    margin-bottom: 20px;
  }
  .kicker { font-size: 12px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--accent); font-weight: 700; }
  h1 { margin: 6px 0 10px; font-size: 24px; line-height: 1.25; }
  .meta-row { display: flex; flex-wrap: wrap; gap: 10px; font-size: 13px; color: var(--muted); }
  .pill { background: var(--card); border: 1px solid var(--border); border-radius: 999px; padding: 3px 10px; }
  .progress-bar { height: 8px; background: var(--card); border-radius: 999px; overflow: hidden; margin-top: 14px; border: 1px solid var(--border); }
  .progress-fill { height: 100%; background: var(--ok); width: ${pct}%; }
  section {
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 18px 22px;
    margin-bottom: 18px;
  }
  h2 { margin: 0 0 12px; font-size: 18px; color: #f8fafc; }
  h3, h4 { margin: 14px 0 8px; color: #f1f5f9; }
  .task {
    background: var(--card-2);
    border: 1px solid var(--border);
    border-left: 4px solid var(--warn);
    border-radius: 10px;
    padding: 12px 14px;
    margin-bottom: 10px;
  }
  .task.done { border-left-color: var(--ok); opacity: 0.85; }
  .task-head { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .badge { font-size: 11px; font-weight: 700; padding: 2px 8px; border-radius: 999px; }
  .b-todo { background: rgba(245, 158, 11, 0.16); color: #fbbf24; border: 1px solid rgba(245, 158, 11, 0.4); }
  .b-done { background: rgba(34, 197, 94, 0.16); color: #4ade80; border: 1px solid rgba(34, 197, 94, 0.4); }
  .task-id { font-weight: 700; color: var(--accent); }
  .task-title { font-weight: 500; }
  .task-meta { margin-top: 8px; font-size: 13px; color: var(--muted); display: grid; gap: 4px; }
  code { background: #0f172a; border: 1px solid var(--border); padding: 1px 6px; border-radius: 5px; font-size: 0.9em; color: #bae6fd; }
  pre { background: #0f172a; border: 1px solid var(--border); border-radius: 10px; padding: 12px; overflow-x: auto; }
  pre code { border: 0; padding: 0; }
  details { margin-top: 10px; background: var(--card-2); border: 1px solid var(--border); border-radius: 10px; padding: 10px 14px; }
  summary { cursor: pointer; font-weight: 600; color: var(--accent); }
  .md-body { margin-top: 10px; font-size: 14px; }
  .muted { color: var(--muted); }
  footer { text-align: center; font-size: 12px; color: var(--muted); margin-top: 24px; }
</style>
</head>
<body>
<div class="wrap">
  <header>
    <div class="kicker">pi-flow · Piano Operativo</div>
    <h1>${escapeHtml(project)} — ${formatInline(shortGoal)}</h1>
    <div class="meta-row">
      <span class="pill">Branch: <strong>${escapeHtml(branch)}</strong></span>
      <span class="pill">Progresso: <strong>${doneCount}/${totalCount} (${pct}%)</strong></span>
      <span class="pill">Generato: ${escapeHtml(now)}</span>
    </div>
    <div class="progress-bar"><div class="progress-fill"></div></div>
  </header>

  <section>
    <h2>Micro-task (${doneCount}/${totalCount})</h2>
    ${tasksHtml}
  </section>

  <section>
    <h2>Dettagli completi (PLAN.md &amp; PROGRESS.md)</h2>
    <details open>
      <summary>PLAN.md (${planMd.split(/\r?\n/).length} righe)</summary>
      <div class="md-body">${renderMarkdownLite(planMd)}</div>
    </details>
    ${progressSection}
  </section>

  <footer>pi-flow · Esportato automaticamente su PicoT</footer>
</div>
</body>
</html>
`;
}

async function uploadToPicot(html, project) {
  const bytes = Buffer.from(html, "utf8");
  const localSha = createHash("sha256").update(bytes).digest("hex");
  const tags = [project, "da leggere", "plan"].join(", ");
  const filename = `${project}-plan.html`;

  const form = new FormData();
  form.append("file", new File([bytes], filename, { type: "text/html" }));
  form.append("tags", tags);

  const res = await fetch(`${PICOT_URL}/api/import`, { method: "POST", body: form });
  const text = await res.text();
  let json;
  try {
    json = JSON.parse(text);
  } catch {
    throw new Error(`PicoT /api/import non-JSON response (HTTP ${res.status}): ${text.slice(0, 200)}`);
  }
  if (!res.ok) {
    throw new Error(`PicoT import failed (HTTP ${res.status}): ${json.error || text}`);
  }

  const verifyRes = await fetch(`${PICOT_URL}/api/version/${json.versionId}`);
  if (!verifyRes.ok) {
    throw new Error(`PicoT SHA-256 verification GET failed (HTTP ${verifyRes.status})`);
  }
  const remoteSha = createHash("sha256").update(Buffer.from(await verifyRes.arrayBuffer())).digest("hex");
  if (remoteSha !== localSha) {
    throw new Error(`PicoT SHA-256 mismatch (local=${localSha}, remote=${remoteSha})`);
  }

  const status = json.duplicate ? "duplicate" : "imported";
  console.log(`PicoT Plan URL: ${PICOT_URL}/document/${json.documentId}`);
  console.log(`Tags: ${tags} (${status}, sha256=${localSha.slice(0, 12)} verified)`);
  console.log(`Reading queue: ${PICOT_URL}/?tag=da%20leggere`);
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const cwd = process.cwd();
  const planPath = path.join(cwd, "PLAN.md");
  if (!fs.existsSync(planPath)) {
    console.error(`Error: PLAN.md not found in ${cwd}`);
    process.exit(1);
  }
  const planMd = fs.readFileSync(planPath, "utf8");
  const progressPath = path.join(cwd, "PROGRESS.md");
  const progressMd = fs.existsSync(progressPath) ? fs.readFileSync(progressPath, "utf8") : "";
  const { project, branch } = detectGitInfo(cwd);
  const html = buildHtml({ project, branch, planMd, progressMd });

  if (opts.out) {
    fs.writeFileSync(opts.out, html, "utf8");
    console.log(`Wrote HTML: ${opts.out}`);
  }
  if (!opts.noUpload) {
    await uploadToPicot(html, project);
  }
}

main().catch((err) => {
  console.error(`Error: ${err.message}`);
  process.exit(1);
});
