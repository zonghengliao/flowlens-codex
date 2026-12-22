// D5：远程只读看板 —— 本机回环只读 HTTP 服务（零新依赖，只允许 GET）
use crate::db;
use crate::engine::performance_of;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

static STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static PORT: Mutex<Option<u16>> = Mutex::new(None);

/// 按当前设置启停只读看板；返回实际监听端口（关闭/失败返回 None）。
pub fn sync(db: Arc<Mutex<Connection>>) -> Option<u16> {
    // 先停旧实例
    if let Ok(mut g) = STOP.lock() {
        if let Some(flag) = g.take() {
            flag.store(true, Ordering::SeqCst);
            if let Ok(mut p) = PORT.lock() {
                if let Some(port) = p.take() {
                    let _ = TcpStream::connect(("127.0.0.1", port));
                }
            }
        }
    }
    let (on, port, token) = {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        let on = db::get_setting(&c, "readonly_board")
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        let port: u16 = db::get_setting(&c, "readonly_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|p| *p >= 1024)
            .unwrap_or(8790);
        let token = db::get_setting(&c, "readonly_token").unwrap_or_default();
        (on, port, token)
    };
    if !on {
        return None;
    }
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(_) => return None,
    };
    let actual = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    let _ = listener.set_nonblocking(true);
    let flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut g) = STOP.lock() {
        *g = Some(flag.clone());
    }
    if let Ok(mut p) = PORT.lock() {
        *p = Some(actual);
    }
    std::thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = handle(stream, &db, &token);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    });
    Some(actual)
}

fn respond(mut s: TcpStream, code: &str, ctype: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.as_bytes().len()
    );
    let _ = s.write_all(head.as_bytes());
    let _ = s.write_all(body.as_bytes());
}

fn handle(mut s: TcpStream, db: &Arc<Mutex<Connection>>, token: &str) -> std::io::Result<()> {
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 4096];
    let n = s.read(&mut buf)?;
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let line = req.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        respond(
            s,
            "405 Method Not Allowed",
            "application/json; charset=utf-8",
            "{\"error\":\"只读看板只支持 GET\"}",
        );
        return Ok(());
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    // token 校验：设置非空时要求 ?token= 或 Authorization: Bearer
    if !token.is_empty() {
        let q_tok = query
            .split('&')
            .find_map(|kv| kv.strip_prefix("token="))
            .unwrap_or("");
        let h_tok = req
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                if k.eq_ignore_ascii_case("authorization") {
                    v.trim()
                        .strip_prefix("Bearer ")
                        .map(|x| x.trim().to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        if q_tok != token && h_tok != token {
            respond(
                s,
                "401 Unauthorized",
                "application/json; charset=utf-8",
                "{\"error\":\"token 无效\"}",
            );
            return Ok(());
        }
    }
    let c = db.lock().unwrap_or_else(|e| e.into_inner());
    let (code, ctype, body) = match path {
        "/" | "/index.html" => ("200 OK", "text/html; charset=utf-8", PAGE.to_string()),
        "/api/summary" => (
            "200 OK",
            "application/json; charset=utf-8",
            summary(&c).to_string(),
        ),
        "/api/tasks" => (
            "200 OK",
            "application/json; charset=utf-8",
            tasks(&c).to_string(),
        ),
        "/api/perf" => (
            "200 OK",
            "application/json; charset=utf-8",
            performance_of(&c).to_string(),
        ),
        _ => (
            "404 Not Found",
            "application/json; charset=utf-8",
            "{\"error\":\"not found\"}".to_string(),
        ),
    };
    drop(c);
    let body = if method == "HEAD" {
        String::new()
    } else {
        body
    };
    respond(s, code, ctype, &body);
    Ok(())
}

fn int(c: &Connection, sql: &str) -> i64 {
    c.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
}

pub fn summary(c: &Connection) -> Value {
    let projects = int(c, "SELECT COUNT(*) FROM projects WHERE deleted_at IS NULL");
    let running = int(
        c,
        "SELECT COUNT(*) FROM tasks WHERE status='running' AND deleted_at IS NULL",
    );
    let pending_approvals = int(c, "SELECT COUNT(*) FROM approvals WHERE status='pending'");
    let done = int(
        c,
        "SELECT COUNT(*) FROM tasks WHERE status='done' AND deleted_at IS NULL",
    );
    let by_status = json!({
        "todo": int(c, "SELECT COUNT(*) FROM tasks WHERE status='todo' AND deleted_at IS NULL"),
        "ready": int(c, "SELECT COUNT(*) FROM tasks WHERE status='ready' AND deleted_at IS NULL"),
        "running": running,
        "review": int(c, "SELECT COUNT(*) FROM tasks WHERE status='review' AND deleted_at IS NULL"),
        "done": done,
        "blocked": int(c, "SELECT COUNT(*) FROM tasks WHERE status='blocked' AND deleted_at IS NULL"),
        "cancelled": int(c, "SELECT COUNT(*) FROM tasks WHERE status='cancelled' AND deleted_at IS NULL"),
    });
    json!({
        "projects": projects, "running": running, "pending_approvals": pending_approvals,
        "done": done, "by_status": by_status, "at": db::now(),
    })
}

pub fn tasks(c: &Connection) -> Value {
    let mut out = Vec::new();
    let sql = "SELECT t.id, t.title, COALESCE(t.status,''), COALESCE(p.name,''), COALESCE((SELECT r.started_at FROM task_runs r WHERE r.task_id=t.id ORDER BY r.started_at DESC LIMIT 1),0) FROM tasks t LEFT JOIN projects p ON p.id=t.project_id WHERE t.deleted_at IS NULL ORDER BY CASE t.status WHEN 'running' THEN 0 WHEN 'waiting_approval' THEN 1 WHEN 'review' THEN 2 WHEN 'ready' THEN 3 ELSE 4 END, t.updated_at DESC LIMIT 100";
    if let Ok(mut st) = c.prepare(sql) {
        if let Ok(it) = st.query_map([], |r| {
            Ok((
                db::row_str(r, 0),
                db::row_str(r, 1),
                db::row_str(r, 2),
                db::row_str(r, 3),
                r.get::<_, i64>(4).unwrap_or(0),
            ))
        }) {
            let now_t = db::now();
            for (id, title, status, project, started) in it.filter_map(|x| x.ok()) {
                let elapsed = if status == "running" && started > 0 && now_t > started {
                    now_t - started
                } else {
                    0
                };
                out.push(json!({"id": id, "title": title, "status": status, "project": project, "elapsed_secs": elapsed}));
            }
        }
    }
    let _ = params![];
    json!(out)
}

const PAGE: &str = r##"<!doctype html>
<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>FlowLens Codex · 只读看板</title>
<style>
:root{color-scheme:light dark;--bg:#f2f2ee;--card:#fff;--ink:#22272e;--sub:#6b7280;--line:#e2e5e9;--ok:#2f855a;--warn:#b7791f;--bad:#c53030;--accent:#51697c}
@media(prefers-color-scheme:dark){:root{--bg:#101216;--card:#191c21;--ink:#e6e8eb;--sub:#9aa3ad;--line:#2a2f36;--accent:#8fa9bd}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--ink);font:14px/1.5 -apple-system,"PingFang SC",system-ui,sans-serif}
header{padding:14px 16px;border-bottom:1px solid var(--line);display:flex;justify-content:space-between;align-items:baseline}
header b{font-size:16px}header span{color:var(--sub);font-size:12px}
main{padding:12px;max-width:920px;margin:0 auto;display:grid;gap:10px}
.kpis{display:grid;grid-template-columns:repeat(4,1fr);gap:8px}
.kpi,.card{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:10px 12px}
.kpi .k{color:var(--sub);font-size:11px}.kpi .v{font-size:20px;font-weight:600}
.title{font-size:12px;color:var(--sub);margin:2px 0 6px}
.row{display:flex;justify-content:space-between;gap:8px;padding:6px 0;border-top:1px solid var(--line)}.row:first-of-type{border-top:0}
.tag{font-size:11px;padding:1px 6px;border-radius:6px;white-space:nowrap}
.run{color:var(--accent);background:color-mix(in srgb,var(--accent) 14%,transparent)}
.done{color:var(--ok);background:color-mix(in srgb,var(--ok) 14%,transparent)}
.wait{color:var(--warn);background:color-mix(in srgb,var(--warn) 14%,transparent)}
.bad{color:var(--bad);background:color-mix(in srgb,var(--bad) 14%,transparent)}
.muted{color:var(--sub);font-size:12px}
table{width:100%;border-collapse:collapse;font-size:12.5px}th,td{text-align:left;padding:5px 4px;border-top:1px solid var(--line)}th{border-top:0;color:var(--sub);font-weight:500}
@media(max-width:520px){.kpis{grid-template-columns:repeat(2,1fr)}}
</style></head>
<body><header><b>FlowLens · 只读看板</b><span id="ts">加载中…</span></header>
<main>
<div class="kpis"><div class="kpi"><div class="k">项目</div><div class="v" id="kProj">–</div></div><div class="kpi"><div class="k">运行中</div><div class="v" id="kRun">–</div></div><div class="kpi"><div class="k">待审批</div><div class="v" id="kApp">–</div></div><div class="kpi"><div class="k">已完成</div><div class="v" id="kDone">–</div></div></div>
<div class="card"><div class="title">任务（只读）</div><div id="tasks">加载中…</div></div>
<div class="card"><div class="title">模型绩效</div><div id="perf">加载中…</div></div>
<div class="muted">只读页面：不提供任何写操作。刷新间隔 10 秒。</div>
</main><script>
const q=new URLSearchParams(location.search),tok=q.get('token'),qs=tok?('?token='+encodeURIComponent(tok)):'';
const esc=s=>String(s).replace(/[&<>"]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const TAG={running:['运行中','run'],waiting_approval:['待审批','wait'],review:['待验收','wait'],done:['完成','done'],blocked:['阻塞','bad'],ready:['就绪',''],todo:['待办',''],cancelled:['已取消','']};
const fmt=s=>{if(!s)return '—';const m=Math.floor(s/60),r=s%60;return m?m+'m '+r+'s':r+'s'};
async function get(p){const r=await fetch(p+qs);if(!r.ok)throw new Error(r.status);return r.json()}
async function tick(){try{
const [s,t,p]=await Promise.all([get('/api/summary'),get('/api/tasks'),get('/api/perf')]);
kProj.textContent=s.projects;kRun.textContent=s.running;kApp.textContent=s.pending_approvals;kDone.textContent=s.done;ts.textContent='更新于 '+new Date().toLocaleTimeString();
tasks.innerHTML=t.length?t.map(x=>{const [l,c]=TAG[x.status]||[x.status,''];return `<div class="row"><div><div>${esc(x.title)}</div><div class="muted">${esc(x.project)}${x.elapsed_secs?' · '+fmt(x.elapsed_secs):''}</div></div><span class="tag ${c}">${esc(l)}</span></div>`}).join(''):'<div class="muted">暂无任务</div>';
perf.innerHTML=p.empty?'<div class="muted">还没有运行记录</div>':`<table><thead><tr><th>模型</th><th>运行</th><th>通过率</th><th>平均耗时</th><th>成本</th></tr></thead><tbody>${p.by_model.map(m=>`<tr><td>${esc(m.model)}</td><td>${m.runs}</td><td>${m.pass_rate}%</td><td>${fmt(m.avg_duration_secs)}</td><td>$${(m.cost_usd||0).toFixed(4)}</td></tr>`).join('')}</tbody></table>`;
}catch(e){ts.textContent='读取失败：'+e.message}}
tick();setInterval(tick,10000);
</script></body></html>"##;
