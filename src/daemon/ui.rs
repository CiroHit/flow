use axum::response::Html;

const DASHBOARD_HTML: &str = r#"<!doctype html>
<html lang="it">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>pi-flowd — Dashboard</title>
<style>
  :root { --bg:#0b1120; --card:#111827; --card2:#1e293b; --border:#293548; --text:#e2e8f0; --muted:#94a3b8; --accent:#38bdf8; --ok:#22c55e; --warn:#f59e0b; --err:#fb7185; }
  * { box-sizing: border-box; }
  body { margin:0; padding:20px; background:var(--bg); color:var(--text); font-family:system-ui,-apple-system,sans-serif; }
  .wrap { max-width:1040px; margin:0 auto; display:grid; gap:16px; }
  header { display:flex; justify-content:space-between; align-items:center; background:var(--card); border:1px solid var(--border); border-radius:12px; padding:14px 18px; }
  h1 { margin:0; font-size:20px; }
  .grid { display:grid; grid-template-columns: 340px 1fr; gap:16px; }
  @media (max-width:800px) { .grid { grid-template-columns: 1fr; } }
  .panel { background:var(--card); border:1px solid var(--border); border-radius:12px; padding:14px; }
  .run { background:var(--card2); border:1px solid var(--border); border-radius:8px; padding:10px; margin-bottom:8px; cursor:pointer; }
  .run.active { border-color:var(--accent); }
  .badge { font-size:11px; font-weight:700; padding:2px 8px; border-radius:999px; background:#0f172a; border:1px solid var(--border); }
  .actions { display:flex; gap:8px; margin-bottom:10px; }
  button { background:var(--card2); color:var(--text); border:1px solid var(--border); border-radius:8px; padding:6px 12px; cursor:pointer; font-weight:600; }
  button.ok { border-color:var(--ok); color:#4ade80; }
  button.err { border-color:var(--err); color:var(--err); }
  pre { background:#090e1a; border:1px solid var(--border); border-radius:8px; padding:12px; height:420px; overflow:auto; font-size:12.5px; margin:0; }
</style>
</head>
<body>
<div class="wrap">
  <header>
    <h1>pi-flowd · Orchestrator Dashboard</h1>
    <button onclick="loadRuns()">Aggiorna</button>
  </header>
  <div class="grid">
    <div class="panel">
      <h3>Runs</h3>
      <div id="runs">Caricamento...</div>
    </div>
    <div class="panel">
      <div class="actions">
        <button class="ok" onclick="approveSelected()">Approve</button>
        <button class="err" onclick="cancelSelected()">Cancel</button>
        <span id="artifacts"></span>
      </div>
      <pre id="logs">Seleziona un run per vedere lo stream SSE...</pre>
    </div>
  </div>
</div>
<script>
let selectedId = null;
let es = null;

async function loadRuns() {
  const res = await fetch('/runs');
  const runs = await res.json();
  const el = document.getElementById('runs');
  el.replaceChildren();
  for (const r of runs) {
    const div = document.createElement('div');
    div.className = 'run' + (r.id === selectedId ? ' active' : '');
    const head = document.createElement('div');
    const strong = document.createElement('strong');
    strong.textContent = r.project;
    const badge = document.createElement('span');
    badge.className = 'badge';
    badge.style.marginLeft = '6px';
    badge.textContent = r.status;
    head.appendChild(strong);
    head.appendChild(badge);
    const sub = document.createElement('div');
    sub.style.fontSize = '12px';
    sub.style.color = '#94a3b8';
    sub.textContent = r.goal || r.mode;
    div.appendChild(head);
    div.appendChild(sub);
    div.onclick = () => selectRun(r.id);
    el.appendChild(div);
  }
}

async function selectRun(id) {
  selectedId = id;
  loadRuns();
  const detail = await (await fetch('/runs/' + encodeURIComponent(id))).json();
  const art = document.getElementById('artifacts');
  art.replaceChildren();
  for (const a of (detail.artifacts || [])) {
    if (typeof a.url_or_path === 'string' && /^https?:\/\//i.test(a.url_or_path)) {
      const link = document.createElement('a');
      link.href = a.url_or_path;
      link.target = '_blank';
      link.rel = 'noopener noreferrer';
      link.style.color = '#38bdf8';
      link.style.marginLeft = '8px';
      link.textContent = a.kind;
      art.appendChild(link);
    }
  }
  const logs = document.getElementById('logs');
  logs.textContent = '';
  if (es) es.close();
  es = new EventSource('/runs/' + id + '/events');
  es.onmessage = (e) => { logs.textContent += e.data + '\n'; logs.scrollTop = logs.scrollHeight; };
  for (const ev of ['phase_start','runner_event','waiting_approval','error','run_finished']) {
    es.addEventListener(ev, (e) => {
      logs.textContent += `[${ev}] ${e.data}\n`;
      logs.scrollTop = logs.scrollHeight;
      if (ev === 'run_finished') { es.close(); loadRuns(); }
    });
  }
}

async function approveSelected() {
  if (!selectedId) return;
  await fetch('/runs/' + selectedId + '/approve', { method: 'POST' });
  loadRuns();
}

async function cancelSelected() {
  if (!selectedId) return;
  await fetch('/runs/' + selectedId + '/cancel', { method: 'POST' });
  loadRuns();
}

loadRuns();
</script>
</body>
</html>
"#;

pub async fn dashboard_handler() -> Html<&'static str> {
    Html(DASHBOARD_HTML)
}
