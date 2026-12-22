// F3：A2A-lite 协作入口 —— 本机回环 HTTP 服务（默认关，必须配 token 才能开）
// 让外部 agent（如另一个 Hermes profile / FlowLens 实例）能提交任务并查询任务状态。
use crate::db;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

static STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static PORT: Mutex<Option<u16>> = Mutex::new(None);

/// 按设置启停 A2A 入口；返回实际监听端口（关闭/失败返回 None）。
pub fn sync(db: Arc<Mutex<Connection>>) -> Option<u16> {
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
        let on = db::get_setting(&c, "a2a_enabled")
            .map(|v| v == "1" || v == "true")
            .unwrap_or(false);
        let port: u16 = db::get_setting(&c, "a2a_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|p| *p >= 1024)
            .unwrap_or(8791);
        let token = db::get_setting(&c, "a2a_token").unwrap_or_default();
        (on, port, token)
    };
    // token 必须非空：A2A 能写任务，绝不允许无鉴权开放
    if !on || token.trim().is_empty() {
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

pub fn listening_port() -> Option<u16> {
    PORT.lock().ok().and_then(|p| *p)
}

fn respond(mut s: TcpStream, code: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.as_bytes().len()
    );
    let _ = s.write_all(head.as_bytes());
    let _ = s.write_all(body.as_bytes());
}

fn handle(mut s: TcpStream, db: &Arc<Mutex<Connection>>, token: &str) -> std::io::Result<()> {
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(3)));
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let mut need: Option<usize> = None;
    loop {
        let n = s.read(&mut buf)?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.len() > 128 * 1024 {
            break;
        }
        let text = String::from_utf8_lossy(&raw).to_string();
        if need.is_none() {
            if let Some((head, _)) = text.split_once("\r\n\r\n") {
                let cl = head
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        if k.eq_ignore_ascii_case("content-length") {
                            v.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                need = Some(head.len() + 4 + cl);
            }
        }
        if let Some(n) = need {
            if raw.len() >= n {
                break;
            }
        }
    }
    let req = String::from_utf8_lossy(&raw).to_string();
    let line = req.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let body = req.split_once("\r\n\r\n").map(|x| x.1).unwrap_or("");
    // token 校验：Authorization: Bearer 或 ?token=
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
        respond(s, "401 Unauthorized", r#"{"error":"token 无效"}"#);
        return Ok(());
    }
    if method == "GET" && path == "/.well-known/agent-card.json" {
        let card = json!({
            "name": "FlowLens Codex",
            "description": "任务看板与自主编排（A2A-lite）",
            "protocol": "a2a-lite",
            "capabilities": ["task.create", "task.get", "task.list"],
            "endpoints": {
                "create": "POST /tasks",
                "get": "GET /tasks/{id}",
                "list": "GET /tasks"
            }
        });
        respond(s, "200 OK", &card.to_string());
        return Ok(());
    }
    if method == "POST" && path == "/tasks" {
        let p: Value = match serde_json::from_str(body) {
            Ok(v) => v,
            Err(_) => {
                respond(s, "400 Bad Request", r#"{"error":"请求体必须是 JSON"}"#);
                return Ok(());
            }
        };
        let peer_name = req
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                if k.eq_ignore_ascii_case("x-agent-name") {
                    Some(v.trim().chars().take(60).collect::<String>())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "外部 agent".to_string());
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        match create_task_from_a2a(&c, &p, &peer_name) {
            Ok(id) => respond(s, "201 Created", &json!({"id": id}).to_string()),
            Err(e) => respond(s, "400 Bad Request", &json!({"error": e}).to_string()),
        }
        return Ok(());
    }
    if method == "GET" && path == "/tasks" {
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT t.id, t.title, t.status, COALESCE(p.name,'') FROM tasks t LEFT JOIN projects p ON p.id=t.project_id WHERE t.deleted_at IS NULL ORDER BY t.created_at DESC LIMIT 50",
        ) {
            if let Ok(it) = st.query_map([], |r| {
                Ok(json!({"id": db::row_str(r, 0), "title": db::row_str(r, 1), "status": db::row_str(r, 2), "project": db::row_str(r, 3)}))
            }) {
                for x in it.filter_map(|x| x.ok()) {
                    out.push(x);
                }
            }
        }
        respond(s, "200 OK", &json!({"tasks": out}).to_string());
        return Ok(());
    }
    if method == "GET" && path.starts_with("/tasks/") {
        let id = path.trim_start_matches("/tasks/").trim();
        let c = db.lock().unwrap_or_else(|e| e.into_inner());
        let got: Option<Value> = c
            .query_row(
                "SELECT id, title, status, spec_md, verify_cmd, COALESCE(blocker_reason,''), COALESCE(parent_id,'') FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![id],
                |r| {
                    Ok(json!({
                        "id": db::row_str(r, 0),
                        "title": db::row_str(r, 1),
                        "status": db::row_str(r, 2),
                        "spec_md": db::row_str(r, 3),
                        "verify_cmd": db::row_str(r, 4),
                        "block_reason": db::row_str(r, 5),
                        "parent_id": db::row_str(r, 6),
                    }))
                },
            )
            .ok();
        match got {
            Some(mut v) => {
                let last_run: Option<String> = c
                    .query_row(
                        "SELECT id FROM task_runs WHERE task_id=? ORDER BY created_at DESC LIMIT 1",
                        params![id],
                        |r| r.get(0),
                    )
                    .ok();
                v["last_run_id"] = json!(last_run);
                // I2：对端取任务时带上最近一次交接摘要，供调用方“采纳对端结果”
                let handoff: Option<Value> = c
                    .query_row(
                        "SELECT summary_md, COALESCE(files_json,'[]'), COALESCE(tests_json,'{}'), created_at FROM handoffs WHERE task_id=? AND TRIM(COALESCE(summary_md,''))<>'' ORDER BY created_at DESC LIMIT 1",
                        params![id],
                        |r| {
                            Ok(json!({
                                "summary_md": db::row_str(r, 0),
                                "files_json": serde_json::from_str::<Value>(&db::row_str(r, 1)).unwrap_or_else(|_| json!([])),
                                "tests_json": serde_json::from_str::<Value>(&db::row_str(r, 2)).unwrap_or_else(|_| json!({})),
                                "created_at": r.get::<_, i64>(3).unwrap_or(0),
                            }))
                        },
                    )
                    .ok();
                v["handoff"] = json!(handoff);
                respond(s, "200 OK", &v.to_string());
            }
            None => respond(s, "404 Not Found", r#"{"error":"任务不存在"}"#),
        }
        return Ok(());
    }
    respond(s, "404 Not Found", r#"{"error":"not found"}"#);
    Ok(())
}

fn create_task_from_a2a(c: &Connection, p: &Value, peer_name: &str) -> Result<String, String> {
    let title = p
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() {
        return Err("title 不能为空".into());
    }
    // project_id 可省略：省略时落到第一个未删除项目
    let mut project_id = p
        .get("project_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if project_id.is_empty() {
        let found: Option<String> = c
            .query_row(
                "SELECT id FROM projects WHERE deleted_at IS NULL ORDER BY created_at LIMIT 1",
                [],
                |r| r.get(0),
            )
            .ok();
        project_id = found.ok_or_else(|| "没有可用项目".to_string())?;
    }
    let exists: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM projects WHERE id=? AND deleted_at IS NULL",
            params![project_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists == 0 {
        return Err("项目不存在".into());
    }
    let id = db::new_id("tsk");
    let status = if p.get("status").and_then(|v| v.as_str()) == Some("ready") {
        "ready"
    } else {
        "todo"
    };
    let role = p
        .get("role_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("role-dev");
    let spec = p.get("spec_md").and_then(|v| v.as_str()).unwrap_or("");
    let verify = p
        .get("verify_cmd")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    c.execute(
        "INSERT INTO tasks(id,project_id,parent_id,title,status,role_id,spec_md,acceptance_json,verify_cmd,sort,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,0,?,?)",
        params![
            id,
            project_id,
            p.get("parent_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()),
            title,
            status,
            role,
            spec,
            "[]",
            verify,
            db::now(),
            db::now()
        ],
    )
    .map_err(|e| format!("创建任务失败: {e}"))?;
    db::event(
        c,
        Some(&id),
        None,
        "created",
        "a2a",
        json!({"title": title}),
    );
    db::audit(
        c,
        "a2a",
        "create_task",
        &id,
        json!({"title": title, "project_id": project_id, "peer": peer_name}),
    );
    let _ = c.execute(
        "INSERT INTO a2a_messages(id,direction,peer_id,peer_name,task_id,kind,payload_json,created_at) VALUES(?,'in','',?,?,'task.create',?,?)",
        params![db::new_id("amsg"), peer_name, id, p.to_string(), db::now()],
    );
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn a2a_create_requires_title_and_project() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE projects(id TEXT PRIMARY KEY, name TEXT, created_at INTEGER, deleted_at INTEGER); INSERT INTO projects(id,name,created_at) VALUES('p1','P',1);").unwrap();
        c.execute_batch("CREATE TABLE tasks(id TEXT PRIMARY KEY, project_id TEXT, parent_id TEXT, title TEXT, status TEXT, role_id TEXT, spec_md TEXT, acceptance_json TEXT, verify_cmd TEXT, sort INTEGER, created_at INTEGER, updated_at INTEGER, deleted_at INTEGER, block_reason TEXT);").unwrap();
        c.execute_batch("CREATE TABLE task_events(id INTEGER PRIMARY KEY AUTOINCREMENT, task_id TEXT, run_id TEXT, kind TEXT, actor TEXT, payload_json TEXT, at INTEGER); CREATE TABLE audit_log(id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER, actor TEXT, action TEXT, target TEXT, detail_json TEXT); CREATE TABLE a2a_messages(id TEXT PRIMARY KEY, direction TEXT, peer_id TEXT, peer_name TEXT, task_id TEXT, kind TEXT, payload_json TEXT, created_at INTEGER);").unwrap();
        assert!(create_task_from_a2a(&c, &json!({}), "test").is_err());
        let id = create_task_from_a2a(&c, &json!({"title": "来自 A2A"}), "test").unwrap();
        assert!(id.starts_with("tsk_"));
        let (t, s): (String, String) = c
            .query_row(
                "SELECT title,status FROM tasks WHERE id=?",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((t.as_str(), s.as_str()), ("来自 A2A", "todo"));
    }
}

/// 出站 A2A 调用（curl，零依赖）：method = GET/POST
pub fn http_json(
    method: &str,
    url: &str,
    token: &str,
    body: Option<&Value>,
) -> Result<Value, String> {
    let mut args: Vec<String> = vec![
        "-s".into(),
        "-m".into(),
        "20".into(),
        "-X".into(),
        method.into(),
        url.into(),
        "-H".into(),
        format!("Authorization: Bearer {token}"),
        "-H".into(),
        "X-Agent-Name: FlowLens Codex".into(),
    ];
    if let Some(b) = body {
        args.push("-H".into());
        args.push("Content-Type: application/json".into());
        args.push("-d".into());
        args.push(b.to_string());
    }
    let out = std::process::Command::new("curl")
        .args(&args)
        .output()
        .map_err(|e| format!("curl 调用失败: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    serde_json::from_str(&text).map_err(|_| {
        format!(
            "对端返回不是 JSON（{}）",
            text.chars().take(120).collect::<String>()
        )
    })
}
