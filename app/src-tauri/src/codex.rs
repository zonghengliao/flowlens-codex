// FlowLens Codex · Codex app-server 适配层（JSON-RPC v2 over stdio）
// 一个 run 对应一个 app-server 进程：握手 → thread/start → turn/start → 流式事件 → 审批回传 → turn/completed
use crate::db::{self, new_id, now};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

pub enum Signal {
    TurnDone(Value),
    Broken(String),
}

pub struct SessionInner {
    pub run_id: String,
    pub task_id: String,
    pub stdin: Mutex<ChildStdin>,
    pending: Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>,
    next_id: AtomicU64,
    pub thread_id: Mutex<Option<String>>,
    pub turn_id: Mutex<Option<String>>,
    pub signal_tx: Mutex<Option<mpsc::Sender<Signal>>>,
    approvals: Mutex<HashMap<String, mpsc::Sender<String>>>,
    db: Arc<Mutex<Connection>>,
    app: Option<tauri::AppHandle>,
    child: Mutex<Option<Child>>,
    /// 超预算原因（非空表示因预算被终止，EOF 时把原因回传给引擎）
    budget_reason: Mutex<Option<String>>,
    budget_warned: std::sync::atomic::AtomicBool,
}

#[derive(Clone)]
pub struct CodexSession {
    pub inner: Arc<SessionInner>,
    pub run_id: String,
}

pub struct SpawnArgs {
    pub run_id: String,
    pub task_id: String,
    pub db: Arc<Mutex<Connection>>,
    pub app: Option<tauri::AppHandle>,
    pub signal_tx: mpsc::Sender<Signal>,
    /// codex 可执行文件（来自设置，默认 "codex"）
    pub bin: String,
    /// 透传给 codex 的额外参数（来自设置，如 -c model_provider=deepseek -c model=deepseek-flash）
    pub extra_args: Vec<String>,
}

/// 一次性执行 `codex exec`（对话页用）：只读沙箱、免审批、结果写 -o 文件，带超时。
pub fn exec_once(
    bin: &str,
    extra_args: &[String],
    cwd: &std::path::Path,
    prompt: &str,
    timeout: Duration,
) -> Result<String, String> {
    use std::io::Read;
    use std::time::Instant;
    let out_file = std::env::temp_dir().join(format!("{}.txt", new_id("chat")));
    let mut cmd = Command::new(bin);
    cmd.env("PATH", crate::engine::child_path(bin));
    cmd.arg("exec")
        .arg("--skip-git-repo-check")
        .arg("--sandbox")
        .arg("read-only")
        .arg("-c")
        .arg("approval_policy=\"never\"")
        .arg("-C")
        .arg(cwd)
        .arg("-o")
        .arg(&out_file)
        .args(extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 codex 失败（{bin}）: {e}"))?;
    if let Some(mut si) = child.stdin.take() {
        let p = prompt.to_string();
        std::thread::spawn(move || {
            let _ = si.write_all(p.as_bytes());
        });
    }
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(mut so) = child.stdout.take() {
        let txo = tx.clone();
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = so.read_to_string(&mut buf);
            let _ = txo.send(buf);
        });
    }
    let (te, re) = mpsc::channel::<String>();
    if let Some(mut se) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = se.read_to_string(&mut buf);
            let _ = te.send(buf);
        });
    }
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&out_file);
                    return Err(format!(
                        "对话超时（{} 秒内 codex 没有返回结果）",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = std::fs::remove_file(&out_file);
                return Err(format!("等待 codex 失败: {e}"));
            }
        }
    };
    let _stdout = rx.recv_timeout(Duration::from_secs(3)).unwrap_or_default();
    let stderr = re.recv_timeout(Duration::from_secs(3)).unwrap_or_default();
    let last = std::fs::read_to_string(&out_file)
        .ok()
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let _ = std::fs::remove_file(&out_file);
    if last.is_empty() {
        if !status.success() {
            let tail: String = stderr
                .chars()
                .rev()
                .take(500)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            return Err(format!(
                "codex 退出异常（{}）: {}",
                status
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "被信号终止".into()),
                tail.trim()
            ));
        }
        return Err("codex 没有返回内容".into());
    }
    Ok(last)
}

fn emit(app: &Option<tauri::AppHandle>, payload: Value) {
    use tauri::Emitter;
    if let Some(a) = app {
        let _ = a.emit("flc-event", payload);
    }
}

fn item_brief(item: &Value) -> Value {
    let ty = item
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let mut out = json!({ "item_id": item.get("id").cloned().unwrap_or(Value::Null), "type": ty, "status": item.get("status").cloned().unwrap_or(Value::Null) });
    match ty {
        "agentMessage" => {
            if let Some(t) = item.get("text").and_then(|v| v.as_str()) {
                out["text"] = json!(t.chars().take(6000).collect::<String>());
            }
        }
        "commandExecution" => {
            out["command"] = item.get("command").cloned().unwrap_or(Value::Null);
            if let Some(o) = item.get("aggregatedOutput").and_then(|v| v.as_str()) {
                out["output"] = json!(o
                    .chars()
                    .rev()
                    .take(2000)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>());
            }
            out["exit_code"] = item.get("exitCode").cloned().unwrap_or(Value::Null);
        }
        "fileChange" | "mcpToolCall" | "reasoning" => {
            let s = item.to_string();
            out["detail"] = json!(s.chars().take(1200).collect::<String>());
        }
        "userMessage" => {}
        _ => {
            let s = item.to_string();
            out["detail"] = json!(s.chars().take(600).collect::<String>());
        }
    }
    out
}

pub fn spawn(args: SpawnArgs) -> Result<CodexSession, String> {
    let bin = if args.bin.trim().is_empty() {
        "codex".to_string()
    } else {
        args.bin.clone()
    };
    let mut cmd = Command::new(&bin);
    cmd.env("PATH", crate::engine::child_path(&bin));
    cmd.arg("app-server");
    // 额外参数（由引擎按「环境变量 FLC_CODEX_ARGS > 设置 codex_args > 默认深索 flash」解析后传入）
    for a in &args.extra_args {
        cmd.arg(a);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动 codex app-server 失败: {e}"))?;
    let stdin = child.stdin.take().ok_or("无法取得 app-server stdin")?;
    let stdout = child.stdout.take().ok_or("无法取得 app-server stdout")?;
    let pid = child.id() as i64;
    let inner = Arc::new(SessionInner {
        run_id: args.run_id.clone(),
        task_id: args.task_id.clone(),
        stdin: Mutex::new(stdin),
        pending: Mutex::new(HashMap::new()),
        next_id: AtomicU64::new(1),
        thread_id: Mutex::new(None),
        turn_id: Mutex::new(None),
        signal_tx: Mutex::new(Some(args.signal_tx)),
        approvals: Mutex::new(HashMap::new()),
        db: args.db.clone(),
        app: args.app.clone(),
        child: Mutex::new(Some(child)),
        budget_reason: Mutex::new(None),
        budget_warned: std::sync::atomic::AtomicBool::new(false),
    });
    {
        let dbc = args.db.lock().map_err(|_| "db lock")?;
        let _ = dbc.execute(
            "UPDATE task_runs SET pid=? WHERE id=?",
            params![pid, args.run_id],
        );
    }
    let reader_inner = inner.clone();
    std::thread::spawn(move || read_loop(reader_inner, stdout));
    Ok(CodexSession {
        inner,
        run_id: args.run_id,
    })
}

fn read_loop(inner: Arc<SessionInner>, stdout: std::process::ChildStdout) {
    let reader = BufReader::new(stdout);
    let mut items: HashMap<String, Value> = HashMap::new();
    let mut last_agent_text = String::new();
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                fail_all(&inner, &format!("读取 app-server 输出失败: {e}"));
                break;
            }
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let method = msg
            .get("method")
            .and_then(|m| m.as_str())
            .map(|s| s.to_string());
        let id = msg.get("id").cloned();

        // 服务端 → 客户端请求（审批等）
        if let (Some(m), Some(idv)) = (&method, &id) {
            if !msg.get("result").is_some()
                && !msg.get("error").is_some()
                && m.ends_with("requestApproval")
            {
                handle_approval_request(
                    &inner,
                    idv.clone(),
                    m,
                    msg.get("params").cloned().unwrap_or(Value::Null),
                );
                continue;
            }
            if m == "item/tool/requestUserInput" {
                handle_question_request(
                    &inner,
                    idv.clone(),
                    msg.get("params").cloned().unwrap_or(Value::Null),
                );
                continue;
            }
            if idv.is_number() {
                if let Some(n) = idv.as_u64() {
                    write_raw(&inner, json!({"jsonrpc":"2.0","id":n,"result":{}}));
                }
                continue;
            }
        }

        // 响应
        if id.is_some() && (msg.get("result").is_some() || msg.get("error").is_some()) {
            if let Some(n) = id.and_then(|v| v.as_u64()) {
                let res = if let Some(err) = msg.get("error") {
                    Err(format!("rpc error: {err}"))
                } else {
                    Ok(msg.get("result").cloned().unwrap_or(Value::Null))
                };
                if let Some(tx) = inner.pending.lock().unwrap().remove(&n) {
                    let _ = tx.send(res);
                }
            }
            continue;
        }

        // 通知
        let m = match method {
            Some(m) => m,
            None => continue,
        };
        let p = msg.get("params").cloned().unwrap_or(Value::Null);
        match m.as_str() {
            "item/agentMessage/delta" => {
                emit(
                    &inner.app,
                    json!({"type":"delta","run_id":inner.run_id,"task_id":inner.task_id,"item_id":p.get("itemId").cloned().unwrap_or(Value::Null),"delta":p.get("delta").cloned().unwrap_or(Value::Null)}),
                );
            }
            "item/started" | "item/completed" => {
                if let Some(item) = p.get("item") {
                    let key = item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| {
                            format!(
                                "{}#{}",
                                item.get("type").and_then(|v| v.as_str()).unwrap_or("item"),
                                items.len()
                            )
                        });
                    let mut merged = items.get(&key).cloned().unwrap_or(json!({}));
                    if let (Some(dst), Some(src)) = (merged.as_object_mut(), item.as_object()) {
                        for (k, v) in src {
                            dst.insert(k.clone(), v.clone());
                        }
                    }
                    if m == "item/completed" {
                        if let Some(o) = merged.as_object_mut() {
                            if !o.contains_key("status")
                                || o.get("status").map(|v| v.is_null()).unwrap_or(false)
                            {
                                o.insert("status".into(), json!("completed"));
                            }
                        }
                    }
                    if merged.get("type").and_then(|v| v.as_str()) == Some("agentMessage") {
                        if let Some(t) = merged.get("text").and_then(|v| v.as_str()) {
                            if !t.is_empty() {
                                last_agent_text = t.to_string();
                            }
                        }
                    }
                    let brief = item_brief(&merged);
                    let kind_event = if m == "item/completed" {
                        "item"
                    } else {
                        "item_started"
                    };
                    if let Ok(c) = inner.db.lock() {
                        db::event(
                            &c,
                            Some(&inner.task_id),
                            Some(&inner.run_id),
                            kind_event,
                            "agent",
                            brief.clone(),
                        );
                    }
                    emit(
                        &inner.app,
                        json!({"type":"item","run_id":inner.run_id,"task_id":inner.task_id,"item":brief}),
                    );
                    items.insert(key, merged);
                }
            }
            "thread/tokenUsage/updated" => {
                if let Some(tu) = p.get("tokenUsage") {
                    let total = tu.get("total").cloned().unwrap_or(json!({}));
                    let input = total
                        .get("inputTokens")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    let cached = total
                        .get("cachedInputTokens")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    let output = total
                        .get("outputTokens")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    if let Ok(c) = inner.db.lock() {
                        let _ = c.execute(
                            "UPDATE task_runs SET tokens_in=?, tokens_out=?, tokens_cached=? WHERE id=?",
                            params![input, output, cached, inner.run_id],
                        );
                        // 三级预算（任务 / 项目 / 每日）：80% 预警一次，超限终止本次运行
                        let run_total: i64 = c
                            .query_row("SELECT COALESCE(tokens_in,0)+COALESCE(tokens_out,0) FROM task_runs WHERE id=?", params![inner.run_id], |r| r.get(0))
                            .unwrap_or(0);
                        let (hit, warn) = check_budgets(&c, &inner.task_id, run_total);
                        if warn && !inner.budget_warned.swap(true, Ordering::SeqCst) {
                            db::event(
                                &c,
                                Some(&inner.task_id),
                                Some(&inner.run_id),
                                "budget_warning",
                                "system",
                                json!({"tokens": run_total}),
                            );
                            emit(
                                &inner.app,
                                json!({"type":"budget_warning","run_id":inner.run_id,"task_id":inner.task_id,"tokens":run_total}),
                            );
                        }
                        if let Some(reason) = hit {
                            let mut g = inner.budget_reason.lock().unwrap();
                            if g.is_none() {
                                *g = Some(reason.clone());
                                drop(g);
                                db::event(
                                    &c,
                                    Some(&inner.task_id),
                                    Some(&inner.run_id),
                                    "budget_exceeded",
                                    "system",
                                    json!({"reason": reason, "tokens": run_total}),
                                );
                                emit(
                                    &inner.app,
                                    json!({"type":"budget_exceeded","run_id":inner.run_id,"task_id":inner.task_id,"reason":reason}),
                                );
                                // 直接终止 app-server；读线程 EOF 后把预算原因作为失败原因回传
                                if let Ok(mut ch) = inner.child.lock() {
                                    if let Some(mut p) = ch.take() {
                                        let _ = p.kill();
                                        let _ = p.wait();
                                    }
                                }
                            }
                        }
                    }
                    if p.get("turnId")
                        .and_then(|v| v.as_str())
                        .map(|s| !s.is_empty())
                        .unwrap_or(false)
                    {
                        // 以上一次 turn 的累计为最终，简单按通知覆盖即可
                    }
                    let t = p.get("turnId").and_then(|v| v.as_str()).unwrap_or("");
                    if let (Some(tid), Ok(mut g)) = (Some(t), inner.turn_id.lock()) {
                        if g.is_none() && !tid.is_empty() {
                            *g = Some(tid.to_string());
                        }
                    }
                }
            }
            "turn/completed" => {
                let turn = p.get("turn").cloned().unwrap_or(Value::Null);
                if let Some(t) = turn.get("id").and_then(|v| v.as_str()) {
                    emit(
                        &inner.app,
                        json!({"type":"turn_started_marker","run_id":inner.run_id,"task_id":inner.task_id,"turn_id":t}),
                    );
                }
                let snapshot = json!({ "turn": turn, "final_text": last_agent_text });
                if let Ok(c) = inner.db.lock() {
                    let _ = c.execute(
                        "UPDATE task_runs SET thread_id=COALESCE(thread_id, ?) WHERE id=?",
                        params![inner.thread_id.lock().unwrap().clone(), inner.run_id],
                    );
                    db::event(
                        &c,
                        Some(&inner.task_id),
                        Some(&inner.run_id),
                        "turn",
                        "agent",
                        json!({"status": turn.get("status").cloned().unwrap_or(Value::Null), "error": turn.get("error").cloned().unwrap_or(Value::Null)}),
                    );
                }
                emit(
                    &inner.app,
                    json!({"type":"turn","run_id":inner.run_id,"task_id":inner.task_id,"turn":turn}),
                );
                // 不要 take：自修循环会在同一会话上再起一轮，通道要一直可用
                if let Some(tx) = inner.signal_tx.lock().unwrap().as_ref() {
                    let _ = tx.send(Signal::TurnDone(snapshot));
                }
            }
            "turn/started" => {
                last_agent_text.clear();
                if let Some(tid) = p
                    .get("turn")
                    .and_then(|t| t.get("id"))
                    .and_then(|v| v.as_str())
                {
                    *inner.turn_id.lock().unwrap() = Some(tid.to_string());
                }
                emit(
                    &inner.app,
                    json!({"type":"turn_started","run_id":inner.run_id,"task_id":inner.task_id}),
                );
            }
            "error" => {
                emit(
                    &inner.app,
                    json!({"type":"error","run_id":inner.run_id,"task_id":inner.task_id,"error":p}),
                );
            }
            _ => {}
        }
    }
    // 进程结束或 EOF
    let reason = inner
        .budget_reason
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| "app-server 连接已断开".to_string());
    fail_all(&inner, &reason);
}

fn fail_all(inner: &Arc<SessionInner>, reason: &str) {
    inner.pending.lock().unwrap().clear();
    if let Some(tx) = inner.signal_tx.lock().unwrap().take() {
        let _ = tx.send(Signal::Broken(reason.to_string()));
    }
}

/// J1：Codex 交互式提问（requestUserInput）。挂进 approvals（kind=question），
/// 等人工在审批页回答后把 answers 原样回传给 app-server；超时回空答案避免挂死。
fn handle_question_request(inner: &Arc<SessionInner>, rpc_id: Value, params: Value) {
    let qid = new_id("qst");
    let first = params
        .pointer("/questions/0/question")
        .and_then(|v| v.as_str())
        .unwrap_or("Agent 需要你的回答")
        .to_string();
    let (tx, rx) = mpsc::channel::<String>();
    inner.approvals.lock().unwrap().insert(qid.clone(), tx);
    {
        if let Ok(c) = inner.db.lock() {
            let _ = c.execute(
                "INSERT INTO approvals(id, task_id, run_id, rpc_id, kind, request_json, risk, status, created_at) VALUES(?,?,?,?,?,?,?,?,?)",
                params![qid, inner.task_id, inner.run_id, rpc_id.as_i64(), "question", params.to_string(), "low", "pending", now()],
            );
            db::event(
                &c,
                Some(&inner.task_id),
                Some(&inner.run_id),
                "approval",
                "agent",
                json!({"approval_id": qid, "method": "item/tool/requestUserInput", "kind": "question", "request": params}),
            );
        }
        crate::engine::fire_webhook(
            &inner.db,
            "question",
            Some(&inner.task_id),
            &format!("Agent 需要你回答：{first}"),
        );
    }
    emit(
        &inner.app,
        json!({"type":"approval","run_id":inner.run_id,"task_id":inner.task_id,"approval_id":qid,"kind":"question"}),
    );
    let inner2 = inner.clone();
    let id2 = qid.clone();
    std::thread::spawn(move || {
        let (raw, timed_out) = match rx.recv_timeout(Duration::from_secs(1800)) {
            Ok(a) => (a, false),
            Err(_) => ("{}".to_string(), true),
        };
        inner2.approvals.lock().unwrap().remove(&id2);
        let answers: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
        if let Ok(c) = inner2.db.lock() {
            let _ = c.execute(
                "UPDATE approvals SET status=?, decided_by='human', decided_at=?, note=? WHERE id=?",
                params![if timed_out { "expired" } else { "allowed_once" }, now(), if timed_out { "超时未回答".to_string() } else { raw.clone() }, id2],
            );
            db::event(
                &c,
                Some(&inner2.task_id),
                Some(&inner2.run_id),
                "approval_decision",
                "human",
                json!({"approval_id": id2, "decision": if timed_out { "timeout" } else { &raw }, "kind": "question"}),
            );
        }
        if let Some(n) = rpc_id.as_u64() {
            write_raw(
                &inner2,
                json!({"jsonrpc":"2.0","id":n,"result":{"answers": answers}}),
            );
        }
        emit(
            &inner2.app,
            json!({"type":"approval_done","run_id":inner2.run_id,"task_id":inner2.task_id,"approval_id":id2,"kind":"question"}),
        );
    });
}

fn handle_approval_request(inner: &Arc<SessionInner>, rpc_id: Value, method: &str, params: Value) {
    let approval_id = new_id("apr");
    let kind = if method.contains("command") {
        "command"
    } else if method.contains("fileChange") {
        "file_change"
    } else if method.contains("network") {
        "network"
    } else {
        "other"
    };
    let risk = if kind == "command" { "high" } else { "mid" };
    // 自动放行规则：命中命令前缀白名单直接接受，记审计与事件，不打断用户
    if kind == "command" {
        let hit = inner
            .db
            .lock()
            .ok()
            .and_then(|c| crate::engine::auto_approve_rule_hit(&c, kind, &params));
        if let Some(rule) = hit {
            if let Ok(c) = inner.db.lock() {
                let _ = c.execute(
                    "INSERT INTO approvals(id, task_id, run_id, rpc_id, kind, request_json, risk, status, created_at) VALUES(?,?,?,?,?,?,?,?,?)",
                    params![
                        approval_id,
                        inner.task_id,
                        inner.run_id,
                        rpc_id.as_i64(),
                        kind,
                        params.to_string(),
                        risk,
                        "allowed_once",
                        now()
                    ],
                );
                let _ = c.execute(
                    "UPDATE approvals SET decided_by='auto', decided_at=?, note=? WHERE id=?",
                    params![now(), format!("自动放行规则：{rule}"), approval_id],
                );
                db::event(
                    &c,
                    Some(&inner.task_id),
                    Some(&inner.run_id),
                    "approval",
                    "agent",
                    json!({"approval_id": approval_id, "method": method, "kind": kind, "request": params, "auto": true, "rule": rule}),
                );
                db::event(
                    &c,
                    Some(&inner.task_id),
                    Some(&inner.run_id),
                    "approval_decision",
                    "auto",
                    json!({"approval_id": approval_id, "decision": "accept", "method": method, "rule": rule}),
                );
                db::audit(
                    &c,
                    "auto",
                    "auto_approve",
                    &approval_id,
                    json!({"rule": rule, "command": crate::engine::approval_command(&params), "method": method}),
                );
            }
            if let Some(n) = rpc_id.as_u64() {
                write_raw(
                    inner,
                    json!({"jsonrpc":"2.0","id":n,"result":{"decision":"accept"}}),
                );
            }
            emit(
                &inner.app,
                json!({"type":"approval_done","run_id":inner.run_id,"task_id":inner.task_id,"approval_id":approval_id,"decision":"accept","auto":true}),
            );
            return;
        }
    }
    let (tx, rx) = mpsc::channel::<String>();
    inner
        .approvals
        .lock()
        .unwrap()
        .insert(approval_id.clone(), tx);
    {
        if let Ok(c) = inner.db.lock() {
            let _ = c.execute(
                "INSERT INTO approvals(id, task_id, run_id, rpc_id, kind, request_json, risk, status, created_at) VALUES(?,?,?,?,?,?,?,?,?)",
                params![
                    approval_id,
                    inner.task_id,
                    inner.run_id,
                    rpc_id.as_i64(),
                    kind,
                    params.to_string(),
                    risk,
                    "pending",
                    now()
                ],
            );
            db::event(
                &c,
                Some(&inner.task_id),
                Some(&inner.run_id),
                "approval",
                "agent",
                json!({"approval_id": approval_id, "method": method, "kind": kind, "request": params}),
            );
        }
        crate::engine::fire_webhook(
            &inner.db,
            "approval",
            Some(&inner.task_id),
            &format!("需要你审批：{kind}（{}）", method),
        );
    }
    emit(
        &inner.app,
        json!({"type":"approval","run_id":inner.run_id,"task_id":inner.task_id,"approval_id":approval_id,"kind":kind}),
    );

    let inner2 = inner.clone();
    let approval_id2 = approval_id.clone();
    let method2 = method.to_string();
    std::thread::spawn(move || {
        let decision = match rx.recv_timeout(Duration::from_secs(1800)) {
            Ok(d) => d,
            Err(_) => "decline".to_string(), // 超时默认拒绝，并暂停任务
        };
        inner2.approvals.lock().unwrap().remove(&approval_id2);
        let status = match decision.as_str() {
            "accept" => "allowed_once",
            "acceptForSession" => "allowed_always",
            "cancel" => "denied",
            _ => "denied",
        };
        if let Ok(c) = inner2.db.lock() {
            let _ = c.execute(
                "UPDATE approvals SET status=?, decided_by='human', decided_at=?, note=? WHERE id=?",
                params![status, now(), if decision == "decline" && status == "denied" { "拒绝" } else { "" }, approval_id2],
            );
            db::event(
                &c,
                Some(&inner2.task_id),
                Some(&inner2.run_id),
                "approval_decision",
                "human",
                json!({"approval_id": approval_id2, "decision": decision, "method": method2}),
            );
            db::audit(
                &c,
                "human",
                "approval_decision",
                &approval_id2,
                json!({"decision": decision, "method": method2}),
            );
        }
        if let Some(n) = rpc_id.as_u64() {
            write_raw(
                &inner2,
                json!({"jsonrpc":"2.0","id":n,"result":{"decision": decision}}),
            );
        }
        emit(
            &inner2.app,
            json!({"type":"approval_done","run_id":inner2.run_id,"task_id":inner2.task_id,"approval_id":approval_id2,"decision":decision}),
        );
    });
}

fn write_raw(inner: &Arc<SessionInner>, v: Value) {
    if let Ok(mut si) = inner.stdin.lock() {
        let _ = si.write_all(format!("{v}\n").as_bytes());
        let _ = si.flush();
    }
}

impl CodexSession {
    fn next(&self) -> u64 {
        self.inner.next_id.fetch_add(1, Ordering::SeqCst)
    }

    pub fn write(&self, v: Value) {
        write_raw(&self.inner, v);
    }

    pub fn request(&self, method: &str, params: Value) -> Result<Value, String> {
        self.request_timeout(method, params, Duration::from_secs(90))
    }

    pub fn request_timeout(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let id = self.next();
        let (tx, rx) = mpsc::channel();
        self.inner.pending.lock().unwrap().insert(id, tx);
        self.write(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        match rx.recv_timeout(timeout) {
            Ok(r) => r,
            Err(_) => {
                self.inner.pending.lock().unwrap().remove(&id);
                Err(format!("等待 {method} 响应超时"))
            }
        }
    }

    pub fn handshake(&self) -> Result<Value, String> {
        let init = self.request(
            "initialize",
            json!({
                "clientInfo": {"name": "flowlens_codex", "title": "FlowLens Codex", "version": "0.1.0"},
                "capabilities": {"experimentalApi": true}
            }),
        )?;
        self.write(json!({"jsonrpc":"2.0","method":"initialized"}));
        Ok(init)
    }

    pub fn start_thread(&self, params: Value) -> Result<String, String> {
        let r = self.request("thread/start", params)?;
        let tid = r
            .pointer("/thread/id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| format!("thread/start 响应缺少 thread.id: {r}"))?;
        *self.inner.thread_id.lock().unwrap() = Some(tid.clone());
        Ok(tid)
    }

    pub fn start_turn(&self, text: &str) -> Result<String, String> {
        let tid = self
            .inner
            .thread_id
            .lock()
            .unwrap()
            .clone()
            .ok_or("线程尚未建立")?;
        let r = self.request(
            "turn/start",
            json!({"threadId": tid, "input": [{"type":"text","text":text}], "effort": "medium"}),
        )?;
        let turn_id = r
            .pointer("/turn/id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        if let Some(t) = &turn_id {
            *self.inner.turn_id.lock().unwrap() = Some(t.clone());
        }
        Ok(turn_id.unwrap_or_default())
    }

    pub fn interrupt(&self) -> Result<Value, String> {
        let tid = self
            .inner
            .thread_id
            .lock()
            .unwrap()
            .clone()
            .ok_or("线程尚未建立")?;
        let turn = self
            .inner
            .turn_id
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_default();
        self.request("turn/interrupt", json!({"threadId": tid, "turnId": turn}))
    }

    pub fn respond_approval(&self, approval_id: &str, decision: &str) -> Result<(), String> {
        let tx = self
            .inner
            .approvals
            .lock()
            .unwrap()
            .remove(approval_id)
            .ok_or_else(|| "审批不存在或已处理".to_string())?;
        tx.send(decision.to_string())
            .map_err(|_| "审批通道已关闭".to_string())
    }

    pub fn kill(&self) {
        if let Ok(mut g) = self.inner.child.lock() {
            if let Some(mut ch) = g.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
    }
}

/// 三级预算检查：返回 (超限原因, 是否达到 80% 预警线)
fn check_budgets(c: &Connection, task_id: &str, run_total: i64) -> (Option<String>, bool) {
    let task_budget: i64 = c
        .query_row(
            "SELECT COALESCE(budget_tokens,0) FROM tasks WHERE id=?",
            params![task_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if task_budget > 0 {
        if run_total >= task_budget {
            return (
                Some(format!(
                    "任务超预算：本次运行已用 {run_total} tokens，超过任务预算 {task_budget}"
                )),
                true,
            );
        }
        if run_total * 100 >= task_budget * 80 && run_total * 100 < task_budget * 100 {
            let warn = true;
            // 仍有项目/每日级要检查，下面合并判断
            let (p, _) = project_and_daily(c, task_id);
            return (p, warn);
        }
    }
    project_and_daily(c, task_id)
}

fn project_and_daily(c: &Connection, task_id: &str) -> (Option<String>, bool) {
    let (project_budget, daily_budget): (i64, i64) = c
        .query_row(
            "SELECT COALESCE(p.budget_tokens,0), COALESCE((SELECT CAST(TRIM(value_json,'\"') AS INTEGER) FROM settings WHERE key='daily_budget_tokens'),0) FROM projects p JOIN tasks t ON t.project_id=p.id WHERE t.id=?",
            params![task_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0));
    if project_budget > 0 {
        let used: i64 = c
            .query_row("SELECT COALESCE(SUM(r.tokens_in+r.tokens_out),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=(SELECT project_id FROM tasks WHERE id=?)", params![task_id], |r| r.get(0))
            .unwrap_or(0);
        if used >= project_budget {
            return (
                Some(format!(
                    "项目超预算：项目累计已用 {used} tokens，超过项目预算 {project_budget}"
                )),
                true,
            );
        }
        if used * 100 >= project_budget * 80 {
            return (None, true);
        }
    }
    if daily_budget > 0 {
        let day_start = now() - (now() % 86400);
        let used: i64 = c
            .query_row("SELECT COALESCE(SUM(tokens_in+tokens_out),0) FROM task_runs WHERE COALESCE(started_at,0) >= ?", params![day_start], |r| r.get(0))
            .unwrap_or(0);
        if used >= daily_budget {
            return (Some(format!("今日预算用完：今日已用 {used} tokens，超过每日预算 {daily_budget}（次日自动恢复）")), true);
        }
        if used * 100 >= daily_budget * 80 {
            return (None, true);
        }
    }
    (None, false)
}
