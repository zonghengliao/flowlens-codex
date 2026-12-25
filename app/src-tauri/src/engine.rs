// FlowLens Codex · 引擎：任务状态机、上下文组装、派发、验证、交接、记忆
use crate::codex::{self, CodexSession, Signal};
use crate::db::{self, get_setting, is_git_repo, new_id, now};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

pub const WIP_LIMIT: usize = 1;
/// 全局并发上限默认值（两个不同项目可并行；同项目仍串行）
pub const DEFAULT_WIP_GLOBAL: usize = 2;

/// C4：启动时应用待执行的恢复（restore.pending）：把当前库改名留底、删 WAL、拷入备份文件。
/// 返回 {"ok":bool,"file":..,"expected":{表:行数}} 或错误说明；没有标记返回 None。
fn apply_pending_restore() -> Option<Value> {
    let dir = db::data_dir();
    let marker = dir.join("restore.pending");
    let raw = std::fs::read_to_string(&marker).ok()?;
    let _ = std::fs::remove_file(&marker);
    let meta: Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
    let name = meta["file"].as_str().unwrap_or("").to_string();
    if name.is_empty() || name.contains('/') || name.contains('\\') || !name.ends_with(".db") {
        return Some(json!({"ok": false, "error": "恢复标记不合法"}));
    }
    let src = dir.join("backups").join(&name);
    if !src.is_file() {
        return Some(json!({"ok": false, "file": name, "error": "备份文件不存在"}));
    }
    let dbp = dir.join("flowlens-codex.db");
    if dbp.exists() {
        let old = dir.join(format!("flowlens-codex.db.broken-{}", now()));
        let _ = std::fs::rename(&dbp, &old);
    }
    for suf in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{}", dbp.to_string_lossy(), suf));
    }
    if let Err(e) = std::fs::copy(&src, &dbp) {
        return Some(json!({"ok": false, "file": name, "error": format!("拷贝备份失败: {e}")}));
    }
    Some(json!({"ok": true, "file": name, "expected": meta["tables"].clone()}))
}
#[derive(Clone)]
pub struct Engine {
    pub db: Arc<Mutex<Connection>>,
    pub sessions: Arc<Mutex<HashMap<String, CodexSession>>>,
    pub app: Option<tauri::AppHandle>,
}

pub fn codex_version_for(bin: &str) -> String {
    let binspec = if bin.trim().is_empty() {
        "codex"
    } else {
        bin.trim()
    };
    std::process::Command::new(binspec)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "不可用".into())
}

pub fn codex_version() -> String {
    codex_version_for(&resolve_codex_bin().unwrap_or_else(|| "codex".into()))
}

fn is_exec_file(p: &Path) -> bool {
    p.is_file()
}

/// 在候选路径里找第一个存在的可执行文件
fn find_codex_in(cands: &[PathBuf]) -> Option<String> {
    cands
        .iter()
        .find(|p| is_exec_file(p))
        .map(|p| p.to_string_lossy().to_string())
}

/// 自动解析 codex 可执行文件：先查 PATH，再查常见安装位置。
/// GUI 启动的 app PATH 只有 /usr/bin:/bin:/usr/sbin:/sbin，默认找不到 ~/.local/bin/codex。
pub fn resolve_codex_bin() -> Option<String> {
    let exe = if cfg!(windows) { "codex.exe" } else { "codex" };
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            if !dir.as_os_str().is_empty() {
                cands.push(dir.join(exe));
            }
        }
    }
    for var in ["HOME", "USERPROFILE"] {
        if let Ok(home) = std::env::var(var) {
            if home.trim().is_empty() {
                continue;
            }
            for sub in [".local/bin", ".codex/bin", ".cargo/bin", ".npm-global/bin"] {
                cands.push(PathBuf::from(&home).join(sub).join(exe));
            }
        }
    }
    let sys_dirs: &[&str] = if cfg!(windows) {
        &[]
    } else if cfg!(target_os = "macos") {
        &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"]
    } else {
        &["/usr/local/bin", "/usr/bin"]
    };
    for d in sys_dirs {
        cands.push(PathBuf::from(d).join(exe));
    }
    find_codex_in(&cands)
}

/// 子进程 PATH：把 codex 所在目录 + 常见 bin 目录补进 PATH。
/// GUI 启动的 app 子进程 PATH 很干净，不补的话 codex 里跑 pnpm/cargo 会 command not found。
pub fn child_path(bin: &str) -> String {
    let mut dirs: Vec<String> = Vec::new();
    let binp = Path::new(bin.trim());
    if let Some(par) = binp.parent() {
        if !par.as_os_str().is_empty() {
            dirs.push(par.to_string_lossy().to_string());
        }
    }
    let mut home_dirs: Vec<String> = Vec::new();
    for var in ["HOME", "USERPROFILE"] {
        if let Ok(home) = std::env::var(var) {
            if home.trim().is_empty() {
                continue;
            }
            for sub in [".local/bin", ".cargo/bin", ".hermes/bin"] {
                home_dirs.push(PathBuf::from(&home).join(sub).to_string_lossy().to_string());
            }
        }
    }
    dirs.extend(home_dirs);
    if cfg!(target_os = "macos") {
        dirs.push("/opt/homebrew/bin".into());
        dirs.push("/opt/homebrew/sbin".into());
        dirs.push("/usr/local/bin".into());
    } else if cfg!(windows) {
        dirs.push("C:\\Program Files\\Git\\cmd".into());
    }
    if let Ok(cur) = std::env::var("PATH") {
        if !cur.trim().is_empty() {
            dirs.push(cur);
        }
    }
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut seen: Vec<String> = Vec::new();
    for d in dirs {
        for part in d.split(sep) {
            let t = part.trim();
            if !t.is_empty() && !seen.iter().any(|s| s == t) {
                seen.push(t.to_string());
            }
        }
    }
    seen.join(sep)
}

/// 默认调用的模型参数：FlowLens 的任务卡固定用 DeepSeek 官方 flash（可在设置页改）
pub const DEFAULT_CODEX_ARGS: &str = "-c model_provider=deepseek -c model=deepseek-flash";

fn emit(app: &Option<tauri::AppHandle>, payload: Value) {
    use tauri::Emitter;
    if let Some(a) = app {
        let _ = a.emit("flc-event", payload);
    }
}

fn short_hash(s: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    s.trim().hash(&mut h);
    format!("{:x}", h.finish())
}

fn short(id: &str) -> String {
    // worktree 目录名用完整 id（≤20 字符）；截到 14 会把序号/pid 位截掉，同秒建的任务会共用一个目录
    id.chars().take(20).collect()
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() || ch == '-' || ch == '_' {
            if !out.ends_with('-') {
                out.push('-');
            }
        }
        if out.len() >= 24 {
            break;
        }
    }
    let t = out.trim_matches('-').to_string();
    if t.is_empty() {
        "task".into()
    } else {
        t
    }
}

fn expand_tilde(p: &str) -> PathBuf {
    if p == "~" || p.starts_with("~/") {
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default();
        let rest = p.trim_start_matches('~').trim_start_matches('/');
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(p)
}

fn trim_text(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max_chars).collect::<String>())
    }
}

fn tail_text(s: &str, max_chars: usize) -> String {
    let n = s.chars().count();
    if n <= max_chars {
        s.to_string()
    } else {
        format!("…{}", s.chars().skip(n - max_chars).collect::<String>())
    }
}

const VERIFY_CMD_MAX_CHARS: usize = 120;
const VERIFY_ERROR_MAX_CHARS: usize = 200;

fn verification_error_line(output: &str) -> Option<&str> {
    let mut last_non_empty = None;
    let mut fallback_error = None;
    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        last_non_empty = Some(line);
        let lower = line.to_ascii_lowercase();
        let is_command_echo = line.starts_with('>') || line.starts_with('$');
        let is_strong_error = [
            "command not found",
            "not found",
            "no such file",
            "fatal",
            "panic",
            "traceback",
            "exception",
            "denied",
            "cannot",
            "失败",
            "错误",
            "异常",
            "未找到",
        ]
        .iter()
        .any(|marker| lower.contains(marker));
        if !is_command_echo && is_strong_error {
            return Some(line);
        }
        let is_fallback_error = !is_command_echo
            && ["error", "failed", "failure"]
                .iter()
                .any(|marker| lower.contains(marker));
        if fallback_error.is_none() && is_fallback_error {
            fallback_error = Some(line);
        }
    }
    fallback_error.or(last_non_empty)
}

fn verification_failure_reason(exit: &Value, cmd: &str, output: &str) -> String {
    let mut reason = format!(
        "验证命令未通过（exit {}）：{}",
        exit,
        trim_text(cmd, VERIFY_CMD_MAX_CHARS)
    );
    if let Some(line) = verification_error_line(output) {
        reason.push_str("；错误输出：");
        reason.push_str(&trim_text(line, VERIFY_ERROR_MAX_CHARS));
    }
    reason
}

fn approx_tokens(s: &str) -> i64 {
    (s.chars().count() as i64) / 2
}

pub fn sh_capture(cmd: &str, cwd: &Path, timeout: Duration) -> (i32, String) {
    let logs = db::data_dir().join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let base = new_id("log");
    let so = logs.join(format!("{base}.out"));
    let se = logs.join(format!("{base}.err"));
    let so_f = match std::fs::File::create(&so) {
        Ok(f) => f,
        Err(e) => return (127, format!("无法创建日志文件: {e}")),
    };
    let se_f = match std::fs::File::create(&se) {
        Ok(f) => f,
        Err(e) => return (127, format!("无法创建日志文件: {e}")),
    };
    let mut c = match std::process::Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .env("PATH", child_path(""))
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::from(so_f))
        .stderr(Stdio::from(se_f))
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&so);
            let _ = std::fs::remove_file(&se);
            return (127, format!("执行失败: {e}"));
        }
    };
    let start = Instant::now();
    let code = loop {
        match c.try_wait() {
            Ok(Some(st)) => break st.code().unwrap_or(130),
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = c.kill();
                    let _ = c.wait();
                    let _ = std::fs::remove_file(&so);
                    let _ = std::fs::remove_file(&se);
                    return (124, format!("验证命令超时（{} 秒）", timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&so);
                let _ = std::fs::remove_file(&se);
                return (127, format!("等待进程失败: {e}"));
            }
        }
    };
    let mut out = String::new();
    if let Ok(s) = std::fs::read_to_string(&so) {
        out.push_str(&s);
    }
    if let Ok(e) = std::fs::read_to_string(&se) {
        out.push_str(&e);
    }
    let _ = std::fs::remove_file(&so);
    let _ = std::fs::remove_file(&se);
    (code, tail_text(out.trim(), 2400))
}

fn git_out(repo: &Path, args: &[&str]) -> Option<String> {
    std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
            } else {
                None
            }
        })
}

impl Engine {
    pub fn new(app: Option<tauri::AppHandle>) -> Result<Self, String> {
        let pending = apply_pending_restore();
        let conn = db::open()?;
        if let Some(mut res) = pending {
            if res["ok"].as_bool() == Some(true) {
                let mut bad: Vec<String> = Vec::new();
                if let Some(map) = res["expected"].as_object() {
                    for (t, exp) in map {
                        let got: i64 = conn
                            .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
                            .unwrap_or(-1);
                        if got != exp.as_i64().unwrap_or(-2) {
                            bad.push(format!("{t}: 期望 {} 实际 {got}", exp));
                        }
                    }
                }
                res["mismatched"] = json!(bad);
                res["ok"] = json!(bad.is_empty());
            }
            res["at"] = json!(now());
            let s = res.to_string();
            db::set_setting(&conn, "last_restore", &s);
            db::audit(
                &conn,
                "system",
                "restore_backup",
                res["file"].as_str().unwrap_or(""),
                res.clone(),
            );
        }
        let eng = Self {
            db: Arc::new(Mutex::new(conn)),
            sessions: Arc::new(Mutex::new(HashMap::new())),
            app,
        };
        let _ = crate::board::sync(eng.db.clone());
        let _ = crate::a2a::sync(eng.db.clone());
        Ok(eng)
    }

    // ---------- 查询 ----------

    pub fn bootstrap(&self) -> Value {
        self.reclaim_orphans();
        // 每日自动备份：20 小时内没有新备份就备一份（失败不阻塞启动）
        let _ = self.auto_backup_if_due();
        // H2：委派任务后台自动同步（每 60 秒一次；设置 a2a_autosync=0 可关）
        {
            use std::sync::atomic::{AtomicBool, Ordering};
            static STARTED: AtomicBool = AtomicBool::new(false);
            if !STARTED.swap(true, Ordering::SeqCst) {
                let eng = self.clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(60));
                    let on = get_setting_raw(&eng.db.lock().unwrap(), "a2a_autosync").as_deref()
                        != Some("0");
                    if on {
                        eng.a2a_sync_all();
                    }
                    eng.auto_weekly_if_due();
                });
            }
        }
        // 兜底：所属运行早已不在进行中、却还挂着 pending 的审批，一并标失效
        {
            let c = self.db.lock().unwrap();
            let _ = c.execute(
                "UPDATE approvals SET status='expired', decided_by='system', decided_at=?, note='运行已结束，审批失效' WHERE status='pending' AND run_id NOT IN (SELECT id FROM task_runs WHERE status IN ('starting','running','waiting_approval','verifying'))",
                params![now()],
            );
        }
        let c = self.db.lock().unwrap();
        let counts: Value = [
            "todo",
            "ready",
            "running",
            "review",
            "done",
            "blocked",
            "cancelled",
        ]
        .iter()
        .map(|s| {
            let n: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM tasks WHERE status=? AND deleted_at IS NULL",
                    params![s],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            (s.to_string(), json!(n))
        })
        .collect::<serde_json::Map<String, Value>>()
        .into();
        let projects: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM projects WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let pending_approvals: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM approvals WHERE status='pending'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let pending_memories: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM memories WHERE status='candidate'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let done_today: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE status='done' AND deleted_at IS NULL AND date(done_at,'unixepoch','localtime') = date('now','localtime')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let active_run: Value = c
            .query_row(
                "SELECT r.id, r.task_id, r.status, r.started_at, r.tokens_in, r.tokens_out, r.tokens_cached, t.title FROM task_runs r LEFT JOIN tasks t ON t.id=r.task_id WHERE r.status IN ('starting','running','waiting_approval','verifying') ORDER BY r.started_at DESC LIMIT 1",
                [],
                |r| Ok(json!({"id": db::row_str(r,0), "task_id": db::row_str(r,1), "status": db::row_str(r,2), "started_at": r.get::<_, Option<i64>>(3).ok().flatten(), "tokens_in": r.get::<_, i64>(4).unwrap_or(0), "tokens_out": r.get::<_, i64>(5).unwrap_or(0), "tokens_cached": r.get::<_, i64>(6).unwrap_or(0), "title": db::row_str(r,7)}))
            )
            .ok()
            .unwrap_or(Value::Null);
        let db_path = db::data_dir().join("flowlens-codex.db");
        let db_size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
        drop(c);
        let insights = self.insights();
        // 与派发走同一套解析（设置 > 环境变量 > 自动找），否则界面会误报「codex 不可用」
        let codex_bin = self.codex_bin();
        json!({
            "counts": counts, "projects": projects, "pending_approvals": pending_approvals,
            "pending_memories": pending_memories, "done_today": done_today,
            "active_run": active_run, "db_size": db_size, "data_dir": db::data_dir().to_string_lossy(),
            "codex_version": codex_version_for(&codex_bin), "wip_limit": WIP_LIMIT,
            "auto_dispatch": self.auto_dispatch(),
            "backups": self.list_backups(),
            "insights": insights,
        })
    }

    pub fn recent_activity(&self, limit: i64) -> Value {
        let c = self.db.lock().unwrap();
        let mut st = c
            .prepare("SELECT e.id, e.task_id, e.run_id, e.kind, e.actor, e.payload_json, e.at, t.title FROM task_events e LEFT JOIN tasks t ON t.id=e.task_id ORDER BY e.id DESC LIMIT ?1")
            .ok();
        let mut out = Vec::new();
        if let Some(ref mut s) = st {
            if let Ok(rows) = s.query_map(params![limit], |r| {
                Ok(json!({"id": r.get::<_, i64>(0).unwrap_or(0), "task_id": db::row_str(r,1), "run_id": db::row_str(r,2), "kind": db::row_str(r,3), "actor": db::row_str(r,4), "payload": db::row_json(r,5, json!({})), "at": r.get::<_, i64>(6).unwrap_or(0), "task_title": db::row_str(r,7)}))
            }) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    pub fn projects(&self) -> Value {
        let c = self.db.lock().unwrap();
        // 项目列表带统计：任务总数 / 进行中 / 待验收 / 已完成 / 阻塞 / 待审批 / 记忆（已采纳+候选）/ 最近活动
        let sql = "SELECT p.id,p.name,p.description,p.repo_path,p.default_branch,p.build_cmd,p.test_cmd,p.conventions_md,p.created_at,
            (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL),
            (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='running'),
            (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='review'),
            (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='done'),
            (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='blocked'),
            (SELECT COUNT(*) FROM approvals a WHERE a.status='pending' AND a.task_id IN (SELECT id FROM tasks t WHERE t.project_id=p.id)),
            (SELECT COUNT(*) FROM memories m WHERE m.scope_id=p.id AND m.status='active'),
            (SELECT COUNT(*) FROM memories m WHERE m.scope_id=p.id AND m.status='candidate'),
            (SELECT MAX(e.at) FROM task_events e WHERE e.task_id IN (SELECT id FROM tasks t WHERE t.project_id=p.id)),
            COALESCE(p.allowed_skills,''), COALESCE(p.allowed_plugins,'')
            FROM projects p WHERE p.deleted_at IS NULL ORDER BY p.created_at DESC";
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare(sql) {
            if let Ok(rows) = st.query_map([], |r| {
                let repo = db::row_str(r, 3);
                Ok(json!({
                    "id": db::row_str(r,0), "name": db::row_str(r,1), "description": db::row_str(r,2),
                    "repo_path": repo, "repo_ok": is_git_repo(&repo), "default_branch": db::row_str(r,4),
                    "build_cmd": db::row_str(r,5), "test_cmd": db::row_str(r,6), "conventions_md": db::row_str(r,7),
                    "created_at": r.get::<_, i64>(8).unwrap_or(0),
                    "task_total": r.get::<_, i64>(9).unwrap_or(0), "task_running": r.get::<_, i64>(10).unwrap_or(0),
                    "task_review": r.get::<_, i64>(11).unwrap_or(0), "task_done": r.get::<_, i64>(12).unwrap_or(0),
                    "task_blocked": r.get::<_, i64>(13).unwrap_or(0), "pending_approvals": r.get::<_, i64>(14).unwrap_or(0),
                    "mem_active": r.get::<_, i64>(15).unwrap_or(0), "mem_candidate": r.get::<_, i64>(16).unwrap_or(0),
                    "last_activity_at": r.get::<_, Option<i64>>(17).ok().flatten(),
                    "allowed_skills": db::row_str(r,18), "allowed_plugins": db::row_str(r,19)
                }))
            }) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        for pr in out.iter_mut() {
            if let Some(pid) = pr["id"].as_str() {
                pr["budget_tokens"] = json!(c
                    .query_row(
                        "SELECT budget_tokens FROM projects WHERE id=?",
                        params![pid],
                        |r| r.get::<_, Option<i64>>(0)
                    )
                    .ok()
                    .flatten());
            }
        }
        json!(out)
    }

    pub fn create_project(&self, p: &Value) -> Result<Value, String> {
        let name = p
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let repo = p
            .get("repo_path")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() {
            return Err("项目名称不能为空".into());
        }
        if repo.is_empty() {
            return Err("仓库路径不能为空".into());
        }
        let path = PathBuf::from(&repo);
        if !path.is_dir() {
            return Err(format!("仓库目录不存在: {repo}"));
        }
        if !is_git_repo(&repo) {
            return Err(format!("不是 git 仓库: {repo}"));
        }
        let id = new_id("prj");
        let c = self.db.lock().unwrap();
        c.execute(
            "INSERT INTO projects(id,name,description,repo_path,default_branch,build_cmd,test_cmd,conventions_md,budget_tokens,allowed_skills,allowed_plugins,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
            params![id, name, p.get("description").and_then(|v| v.as_str()).unwrap_or(""), repo,
                p.get("default_branch").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("main"),
                p.get("build_cmd").and_then(|v| v.as_str()).unwrap_or(""),
                p.get("test_cmd").and_then(|v| v.as_str()).unwrap_or(""),
                sanitize_secrets(p.get("conventions_md").and_then(|v| v.as_str()).unwrap_or("")),
                p.get("budget_tokens").and_then(|v| v.as_i64()),
                norm_list(p.get("allowed_skills").and_then(|v| v.as_str()).unwrap_or("")),
                norm_list(p.get("allowed_plugins").and_then(|v| v.as_str()).unwrap_or("")),
                now(), now()],
        ).map_err(|e| format!("创建项目失败: {e}"))?;
        db::audit(
            &c,
            "human",
            "create_project",
            &id,
            json!({"name": name, "repo_path": repo}),
        );
        Ok(json!({"id": id}))
    }

    /// 编辑项目：只改传入的字段，其余保持原值；改仓库路径时同样校验目录 + git 仓库。
    pub fn update_project(&self, p: &Value) -> Result<Value, String> {
        let id = p
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if id.is_empty() {
            return Err("缺少项目 ID".into());
        }
        let c = self.db.lock().unwrap();
        type Row = (
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
            String,
        );
        let old: Option<Row> = c
            .query_row(
                "SELECT name,description,repo_path,default_branch,build_cmd,test_cmd,conventions_md,COALESCE(allowed_skills,''),COALESCE(allowed_plugins,'') FROM projects WHERE id=? AND deleted_at IS NULL",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
            )
            .ok();
        let Some((o_name, o_desc, o_repo, o_branch, o_build, o_test, o_conv, o_sk, o_pl)) = old
        else {
            return Err("项目不存在".into());
        };
        let pick = |k: &str, dflt: &str| {
            p.get(k)
                .and_then(|v| v.as_str())
                .map(|x| x.trim().to_string())
                .unwrap_or_else(|| dflt.to_string())
        };
        let name = pick("name", &o_name);
        let desc = pick("description", &o_desc);
        let repo = pick("repo_path", &o_repo);
        let branch = pick("default_branch", &o_branch);
        let build = pick("build_cmd", &o_build);
        let test = pick("test_cmd", &o_test);
        let conv = sanitize_secrets(&pick("conventions_md", &o_conv));
        let skills = norm_list(&pick("allowed_skills", &o_sk));
        let plugins = norm_list(&pick("allowed_plugins", &o_pl));
        if name.is_empty() {
            return Err("项目名称不能为空".into());
        }
        if repo.is_empty() {
            return Err("仓库路径不能为空".into());
        }
        if repo != o_repo {
            if !PathBuf::from(&repo).is_dir() {
                return Err(format!("仓库目录不存在: {repo}"));
            }
            if !is_git_repo(&repo) {
                return Err(format!("不是 git 仓库: {repo}"));
            }
        }
        let branch = if branch.is_empty() {
            "main".to_string()
        } else {
            branch
        };
        c.execute(
            "UPDATE projects SET name=?,description=?,repo_path=?,default_branch=?,build_cmd=?,test_cmd=?,conventions_md=?,budget_tokens=?,allowed_skills=?,allowed_plugins=?,updated_at=? WHERE id=?",
            params![name, desc, repo, branch, build, test, conv, p.get("budget_tokens").and_then(|v| v.as_i64()), skills, plugins, now(), id],
        )
        .map_err(|e| format!("更新项目失败: {e}"))?;
        db::audit(
            &c,
            "human",
            "update_project",
            &id,
            json!({"name": name, "repo_path": repo}),
        );
        Ok(json!({"id": id}))
    }

    /// 删除项目（软删）：有任务在跑时拒绝；项目下的任务/运行记录保留在库里不物理删除。
    pub fn delete_project(&self, id: &str) -> Result<Value, String> {
        if id.is_empty() {
            return Err("缺少项目 ID".into());
        }
        let c = self.db.lock().unwrap();
        let exists: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM projects WHERE id=? AND deleted_at IS NULL",
                params![id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return Err("项目不存在".into());
        }
        let running: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE project_id=? AND deleted_at IS NULL AND status='running'",
                params![id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if running > 0 {
            return Err(format!(
                "项目里还有 {running} 个任务在运行，先中断或等它结束再删除"
            ));
        }
        c.execute(
            "UPDATE projects SET deleted_at=?, updated_at=? WHERE id=?",
            params![now(), now(), id],
        )
        .map_err(|e| format!("删除项目失败: {e}"))?;
        db::audit(&c, "human", "delete_project", id, json!({"id": id}));
        Ok(json!({"ok": true}))
    }

    pub fn roles(&self) -> Value {
        let c = self.db.lock().unwrap();
        let mut st = c.prepare("SELECT id,project_id,name,mission,rules_md,model,sandbox,approval_policy,budget_tokens,max_parallel,builtin FROM roles ORDER BY builtin DESC, created_at ASC").ok();
        let mut out = Vec::new();
        if let Some(ref mut s) = st {
            if let Ok(rows) = s.query_map([], |r| Ok(db::role_json(r))) {
                for x in rows.flatten() {
                    out.push(x);
                }
            }
        }
        json!(out)
    }

    pub fn tasks(&self, project_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        let sql = "SELECT t.id,t.project_id,t.parent_id,t.title,t.status,t.role_id,t.spec_md,t.acceptance_json,t.verify_cmd,t.budget_tokens,t.blocker_reason,t.created_at,t.started_at,t.done_at,t.sort, r.name, r.sandbox,
                   (SELECT COUNT(*) FROM tasks c WHERE c.parent_id=t.id AND c.deleted_at IS NULL) AS child_total,
                   (SELECT COUNT(*) FROM tasks c WHERE c.parent_id=t.id AND c.deleted_at IS NULL AND c.status='done') AS child_done,
                   (SELECT id FROM task_runs rr WHERE rr.task_id=t.id ORDER BY attempt DESC LIMIT 1) AS last_run,
                   (SELECT status FROM task_runs rr WHERE rr.task_id=t.id ORDER BY attempt DESC LIMIT 1) AS last_run_status,
                   (SELECT started_at FROM task_runs rr WHERE rr.task_id=t.id ORDER BY attempt DESC LIMIT 1) AS last_run_started,
                   (SELECT COALESCE(tokens_in,0)+COALESCE(tokens_out,0) FROM task_runs rr WHERE rr.task_id=t.id ORDER BY attempt DESC LIMIT 1) AS last_tokens,
                   t.archived_at, t.milestone_id, t.requirement_id, COALESCE(t.ai_verdict,'')
                   FROM tasks t LEFT JOIN roles r ON r.id=t.role_id WHERE t.project_id=?1 AND t.deleted_at IS NULL ORDER BY COALESCE(t.parent_id,''), t.sort ASC, t.created_at ASC";
        if let Ok(mut st) = c.prepare(sql) {
            if let Ok(rows) = st.query_map(params![project_id], |r| {
                let id = db::row_str(r, 0);
                Ok(json!({
                    "id": id, "project_id": db::row_str(r,1), "parent_id": r.get::<_, Option<String>>(2).ok().flatten(),
                    "title": db::row_str(r,3), "status": db::row_str(r,4),
                    "role_id": db::row_str(r,5), "role_name": db::row_str(r,15), "sandbox": db::row_str(r,16),
                    "spec_md": db::row_str(r,6), "acceptance": db::row_json(r,7, json!([])),
                    "verify_cmd": r.get::<_, Option<String>>(8).ok().flatten(), "budget_tokens": r.get::<_, Option<i64>>(9).ok().flatten(),
                    "blocker_reason": r.get::<_, Option<String>>(10).ok().flatten(),
                    "created_at": r.get::<_, i64>(11).unwrap_or(0), "started_at": r.get::<_, Option<i64>>(12).ok().flatten(), "done_at": r.get::<_, Option<i64>>(13).ok().flatten(),
                    "sort": r.get::<_, i64>(14).unwrap_or(0),
                    "child_total": r.get::<_, i64>(17).unwrap_or(0), "child_done": r.get::<_, i64>(18).unwrap_or(0),
                    "last_run": r.get::<_, Option<String>>(19).ok().flatten(), "last_run_status": r.get::<_, Option<String>>(20).ok().flatten(),
                    "last_run_started": r.get::<_, Option<i64>>(21).ok().flatten(), "last_tokens": r.get::<_, i64>(22).unwrap_or(0),
                    "archived_at": r.get::<_, Option<i64>>(23).ok().flatten(),
                    "milestone_id": r.get::<_, Option<String>>(24).ok().flatten(),
                    "requirement_id": r.get::<_, Option<String>>(25).ok().flatten(),
                    "ai_verdict": db::row_str(r,26),
                }))
            }) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    // ---- D1：需求与里程碑 ----
    pub fn list_requirements(&self, project_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        let sql = "SELECT r.id,r.project_id,r.title,r.content,r.priority,r.status,r.created_at,
                   (SELECT COUNT(*) FROM tasks t WHERE t.requirement_id=r.id AND t.deleted_at IS NULL),
                   (SELECT COUNT(*) FROM tasks t WHERE t.requirement_id=r.id AND t.deleted_at IS NULL AND t.status='done')
                   FROM requirements r WHERE r.project_id=?1 AND r.deleted_at IS NULL ORDER BY r.created_at ASC";
        if let Ok(mut st) = c.prepare(sql) {
            if let Ok(rows) = st.query_map(params![project_id], |r| {
                Ok(json!({
                    "id": db::row_str(r,0), "project_id": db::row_str(r,1), "title": db::row_str(r,2),
                    "content": db::row_str(r,3), "priority": db::row_str(r,4), "status": db::row_str(r,5),
                    "created_at": r.get::<_, i64>(6).unwrap_or(0),
                    "task_total": r.get::<_, i64>(7).unwrap_or(0), "task_done": r.get::<_, i64>(8).unwrap_or(0),
                }))
            }) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    pub fn upsert_requirement(&self, p: &Value) -> Result<Value, String> {
        let project_id = p.get("project_id").and_then(|v| v.as_str()).unwrap_or("");
        let title = p
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            return Err("需求标题不能为空".into());
        }
        let c = self.db.lock().unwrap();
        let id = p
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let t = now();
        if let Some(ref id) = id {
            let n = c.execute(
                "UPDATE requirements SET title=?,content=COALESCE(?,content),priority=COALESCE(NULLIF(?,''),priority),status=COALESCE(NULLIF(?,''),status),updated_at=? WHERE id=? AND deleted_at IS NULL",
                params![title, p.get("content").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    p.get("priority").and_then(|v| v.as_str()).unwrap_or(""),
                    p.get("status").and_then(|v| v.as_str()).unwrap_or(""), t, id],
            ).map_err(|e| format!("更新需求失败: {e}"))?;
            if n == 0 {
                return Err("需求不存在".into());
            }
            return Ok(json!({"ok": true, "id": id}));
        }
        if project_id.is_empty() {
            return Err("缺少项目".into());
        }
        let id = new_id("req");
        c.execute(
            "INSERT INTO requirements(id,project_id,title,content,priority,status,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?)",
            params![id, project_id, title, p.get("content").and_then(|v| v.as_str()).unwrap_or(""),
                p.get("priority").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("P2"),
                p.get("status").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("open"), t, t],
        ).map_err(|e| format!("创建需求失败: {e}"))?;
        Ok(json!({"ok": true, "id": id}))
    }

    pub fn delete_requirement(&self, id: &str) -> Result<Value, String> {
        let c = self.db.lock().unwrap();
        let t = now();
        c.execute(
            "UPDATE requirements SET deleted_at=?,updated_at=? WHERE id=?",
            params![t, t, id],
        )
        .map_err(|e| format!("删除需求失败: {e}"))?;
        c.execute(
            "UPDATE tasks SET requirement_id=NULL,updated_at=? WHERE requirement_id=?",
            params![t, id],
        )
        .ok();
        Ok(json!({"ok": true}))
    }

    pub fn list_milestones(&self, project_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        let sql = "SELECT m.id,m.project_id,m.title,m.due_at,m.status,m.created_at,
                   (SELECT COUNT(*) FROM tasks t WHERE t.milestone_id=m.id AND t.deleted_at IS NULL AND t.status<>'cancelled'),
                   (SELECT COUNT(*) FROM tasks t WHERE t.milestone_id=m.id AND t.deleted_at IS NULL AND t.status='done'),
                   (SELECT COUNT(*) FROM tasks t WHERE t.milestone_id=m.id AND t.deleted_at IS NULL AND t.status='blocked')
                   FROM milestones m WHERE m.project_id=?1 AND m.deleted_at IS NULL ORDER BY COALESCE(m.due_at, 9999999999) ASC, m.created_at ASC";
        if let Ok(mut st) = c.prepare(sql) {
            if let Ok(rows) = st.query_map(params![project_id], |r| {
                let total: i64 = r.get::<_, i64>(6).unwrap_or(0);
                let done: i64 = r.get::<_, i64>(7).unwrap_or(0);
                let pct = if total > 0 { (done * 100 / total) as i64 } else { 0 };
                Ok(json!({
                    "id": db::row_str(r,0), "project_id": db::row_str(r,1), "title": db::row_str(r,2),
                    "due_at": r.get::<_, Option<i64>>(3).ok().flatten(), "status": db::row_str(r,4),
                    "created_at": r.get::<_, i64>(5).unwrap_or(0),
                    "task_total": total, "task_done": done, "task_blocked": r.get::<_, i64>(8).unwrap_or(0),
                    "progress_pct": pct,
                }))
            }) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    pub fn upsert_milestone(&self, p: &Value) -> Result<Value, String> {
        let project_id = p.get("project_id").and_then(|v| v.as_str()).unwrap_or("");
        let title = p
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            return Err("里程碑标题不能为空".into());
        }
        let c = self.db.lock().unwrap();
        let id = p
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let t = now();
        if let Some(ref id) = id {
            let n = c.execute(
                "UPDATE milestones SET title=?,due_at=COALESCE(?,due_at),status=COALESCE(NULLIF(?,''),status),updated_at=? WHERE id=? AND deleted_at IS NULL",
                params![title, p.get("due_at").and_then(|v| v.as_i64()),
                    p.get("status").and_then(|v| v.as_str()).unwrap_or(""), t, id],
            ).map_err(|e| format!("更新里程碑失败: {e}"))?;
            if n == 0 {
                return Err("里程碑不存在".into());
            }
            return Ok(json!({"ok": true, "id": id}));
        }
        if project_id.is_empty() {
            return Err("缺少项目".into());
        }
        let id = new_id("ms");
        c.execute(
            "INSERT INTO milestones(id,project_id,title,due_at,status,created_at,updated_at) VALUES(?,?,?,?,?,?,?)",
            params![id, project_id, title, p.get("due_at").and_then(|v| v.as_i64()),
                p.get("status").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("open"), t, t],
        ).map_err(|e| format!("创建里程碑失败: {e}"))?;
        Ok(json!({"ok": true, "id": id}))
    }

    pub fn delete_milestone(&self, id: &str) -> Result<Value, String> {
        let c = self.db.lock().unwrap();
        let t = now();
        c.execute(
            "UPDATE milestones SET deleted_at=?,updated_at=? WHERE id=?",
            params![t, t, id],
        )
        .map_err(|e| format!("删除里程碑失败: {e}"))?;
        c.execute(
            "UPDATE tasks SET milestone_id=NULL,updated_at=? WHERE milestone_id=?",
            params![t, id],
        )
        .ok();
        Ok(json!({"ok": true}))
    }

    /// 批量验收：把项目里 review 状态、且 AI 预审不是 fail 的任务逐个验收通过；fail 的跳过
    pub fn accept_ready_tasks(&self, project_id: &str) -> Result<Value, String> {
        let ids: Vec<String> = {
            let c = self.db.lock().unwrap();
            let mut st = c.prepare("SELECT id FROM tasks WHERE project_id=? AND deleted_at IS NULL AND status='review' ORDER BY sort ASC, created_at ASC").map_err(|e| e.to_string())?;
            let v: Vec<String> = st
                .query_map(params![project_id], |r| r.get::<_, String>(0))
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default();
            v
        };
        let mut accepted: Vec<String> = Vec::new();
        let mut skipped: Vec<Value> = Vec::new();
        for id in ids {
            match self.review_task_force(&id, true, "批量验收（AI 预审通过）", false) {
                Ok(()) => accepted.push(id),
                Err(e) => skipped.push(json!({"id": id, "reason": e})),
            }
        }
        Ok(json!({"accepted": accepted, "accepted_count": accepted.len(), "skipped": skipped}))
    }

    pub fn create_task(&self, p: &Value) -> Result<Value, String> {
        let project_id = p.get("project_id").and_then(|v| v.as_str()).unwrap_or("");
        let title = p
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            return Err("任务标题不能为空".into());
        }
        if project_id.is_empty() {
            return Err("缺少项目".into());
        }
        let c = self.db.lock().unwrap();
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
        let id = new_id("tsk");
        let status = p
            .get("status")
            .and_then(|v| v.as_str())
            .filter(|s| ["todo", "ready"].contains(s))
            .unwrap_or("todo");
        c.execute(
            "INSERT INTO tasks(id,project_id,parent_id,title,status,role_id,spec_md,acceptance_json,verify_cmd,budget_tokens,sort,created_at,updated_at,milestone_id,requirement_id) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            params![id, project_id,
                p.get("parent_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()),
                title, status,
                p.get("role_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("role-dev"),
                sanitize_secrets(p.get("spec_md").and_then(|v| v.as_str()).unwrap_or("")),
                sanitize_secrets(&p.get("acceptance").cloned().unwrap_or(json!([])).to_string()),
                p.get("verify_cmd").and_then(|v| v.as_str()).filter(|s| !s.is_empty()),
                p.get("budget_tokens").and_then(|v| v.as_i64()),
                p.get("sort").and_then(|v| v.as_i64()).unwrap_or(0),
                now(), now(),
                p.get("milestone_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()),
                p.get("requirement_id").and_then(|v| v.as_str()).filter(|s| !s.is_empty())],
        ).map_err(|e| format!("创建任务失败: {e}"))?;
        save_deps(&c, &id, p.get("depends_on"));
        db::event(
            &c,
            Some(&id),
            None,
            "created",
            "human",
            json!({"title": title}),
        );
        db::audit(
            &c,
            "human",
            "create_task",
            &id,
            json!({"title": title, "project_id": project_id}),
        );
        Ok(json!({"id": id}))
    }

    /// 编辑任务（标题/简报/验收/验证命令/角色）；运行中的任务先中断才能改
    pub fn update_task(&self, p: &Value) -> Result<Value, String> {
        let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
        if id.is_empty() {
            return Err("缺少任务 id".into());
        }
        let c = self.db.lock().unwrap();
        let cur: Option<(String, String)> = c
            .query_row(
                "SELECT status,title FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        let (status, old_title) = cur.ok_or_else(|| "任务不存在".to_string())?;
        if status == "running" {
            return Err("运行中的任务不能编辑，先中断运行".into());
        }
        let title = match p.get("title").and_then(|v| v.as_str()) {
            Some(t) => {
                let t = t.trim();
                if t.is_empty() {
                    return Err("任务标题不能为空".into());
                }
                t.to_string()
            }
            None => old_title,
        };
        let cur_row: (String, String, Option<String>, String) = c
            .query_row(
                "SELECT spec_md,acceptance_json,verify_cmd,role_id FROM tasks WHERE id=?",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(|e| e.to_string())?;
        let spec = p
            .get("spec_md")
            .and_then(|v| v.as_str())
            .map(|v| sanitize_secrets(v))
            .unwrap_or(cur_row.0);
        let acceptance = match p.get("acceptance") {
            Some(Value::Array(_)) => p["acceptance"].to_string(),
            Some(Value::String(t)) => Value::Array(
                t.lines()
                    .map(|l| l.trim())
                    .filter(|l| !l.is_empty())
                    .map(|l| json!(l))
                    .collect(),
            )
            .to_string(),
            _ => cur_row.1,
        };
        let verify: Option<String> = match p.get("verify_cmd") {
            Some(v) => v
                .as_str()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            None => cur_row.2,
        };
        let role = p
            .get("role_id")
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .map(|v| v.to_string())
            .unwrap_or(cur_row.3);
        let mut fields: Vec<&str> = Vec::new();
        if p.get("title").is_some() {
            fields.push("title");
        }
        if p.get("spec_md").is_some() {
            fields.push("spec_md");
        }
        if p.get("acceptance").is_some() {
            fields.push("acceptance");
        }
        if p.get("verify_cmd").is_some() {
            fields.push("verify_cmd");
        }
        if p.get("role_id").is_some() {
            fields.push("role_id");
        }
        if p.get("milestone_id").is_some() {
            fields.push("milestone_id");
        }
        if p.get("requirement_id").is_some() {
            fields.push("requirement_id");
        }
        if fields.is_empty() {
            return Err("没有要修改的字段".into());
        }
        if p.get("budget_tokens").is_some() {
            fields.push("budget_tokens");
        }
        c.execute(
            "UPDATE tasks SET title=?,spec_md=?,acceptance_json=?,verify_cmd=?,role_id=?,budget_tokens=COALESCE(?,budget_tokens),updated_at=? WHERE id=?",
            params![title, spec, acceptance, verify, role, p.get("budget_tokens").and_then(|v| v.as_i64()), now(), id],
        )
        .map_err(|e| format!("保存失败: {e}"))?;
        for (key, col) in [
            ("milestone_id", "milestone_id"),
            ("requirement_id", "requirement_id"),
        ] {
            if let Some(v) = p.get(key) {
                let val = v
                    .as_str()
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty());
                c.execute(
                    &format!("UPDATE tasks SET {col}=?,updated_at=? WHERE id=?"),
                    params![val, now(), id],
                )
                .map_err(|e| format!("保存{col}失败: {e}"))?;
            }
        }
        if p.get("depends_on").is_some() {
            save_deps(&c, id, p.get("depends_on"));
        }
        db::event(
            &c,
            Some(id),
            None,
            "updated",
            "human",
            json!({"fields": fields}),
        );
        db::audit(&c, "human", "task_update", id, json!({"fields": fields}));
        Ok(json!({"ok": true, "fields": fields}))
    }

    /// 软删除任务（连带被删的子任务）；运行中不能删
    pub fn delete_task(&self, task_id: &str) -> Result<(), String> {
        let c = self.db.lock().unwrap();
        let status: Option<String> = c
            .query_row(
                "SELECT status FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![task_id],
                |r| r.get(0),
            )
            .ok();
        let status = status.ok_or_else(|| "任务不存在".to_string())?;
        if status == "running" {
            return Err("运行中的任务不能删除，先中断运行".into());
        }
        let t = now();
        c.execute(
            "WITH RECURSIVE sub(id) AS (
                SELECT id FROM tasks WHERE id=?1 AND deleted_at IS NULL
                UNION ALL
                SELECT ch.id FROM tasks ch JOIN sub ON ch.parent_id=sub.id
                 WHERE ch.deleted_at IS NULL
             )
             UPDATE tasks SET deleted_at=?2, updated_at=?2
              WHERE id IN (SELECT id FROM sub) AND status<>'running'",
            params![task_id, t],
        )
        .map_err(|e| e.to_string())?;
        db::audit(&c, "human", "task_delete", task_id, json!({}));
        Ok(())
    }

    /// 一键备份数据库（VACUUM INTO 得到一致快照），只保留最近 10 份
    pub fn backup_db(&self) -> Result<Value, String> {
        let dir = db::data_dir().join("backups");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败: {e}"))?;
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_millis())
            .unwrap_or(0);
        let path = dir.join(format!("flowlens-codex-{}-{:03}.db", now(), ms));
        let c = self.db.lock().unwrap();
        c.execute("VACUUM INTO ?1", params![path.to_string_lossy()])
            .map_err(|e| format!("备份失败: {e}"))?;
        // 清理旧备份，保留份数由 backup_keep 控制（默认 20，范围 5–100）
        let keep: usize = get_setting_raw(&c, "backup_keep")
            .and_then(|v| v.trim().parse::<usize>().ok())
            .filter(|n| (5..=100).contains(n))
            .unwrap_or(20);
        let mut olds: Vec<_> = std::fs::read_dir(&dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("flowlens-codex-") && n.ends_with(".db"))
                    .unwrap_or(false)
            })
            .collect();
        olds.sort();
        while olds.len() > keep {
            let p = olds.remove(0);
            let _ = std::fs::remove_file(p);
        }
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        db::audit(
            &c,
            "human",
            "backup_db",
            "",
            json!({"path": path.to_string_lossy()}),
        );
        Ok(json!({"path": path.to_string_lossy(), "size": size, "kept": olds.len() + 1}))
    }

    /// H1：导出脱敏数据包（SQLite 快照，剔除所有 token/secret 设置与协作伙伴 token），写到 <data>/exports/
    pub fn export_pack(&self) -> Result<Value, String> {
        let dir = db::data_dir().join("exports");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建导出目录失败: {e}"))?;
        let path = dir.join(format!("flowlens-export-{}.db", now()));
        let c = self.db.lock().unwrap();
        c.execute("VACUUM INTO ?1", params![path.to_string_lossy()])
            .map_err(|e| format!("导出失败: {e}"))?;
        let ex = rusqlite::Connection::open(&path).map_err(|e| format!("打开导出文件失败: {e}"))?;
        let _ = ex.execute(
            "DELETE FROM settings WHERE lower(key) LIKE '%token%' OR lower(key) LIKE '%secret%' OR lower(key) LIKE '%api_key%'",
            [],
        );
        let _ = ex.execute("UPDATE a2a_peers SET token=''", []);
        let _ = ex.execute(
            "UPDATE settings SET value_json='\"已脱敏\"' WHERE lower(key) LIKE '%password%'",
            [],
        );
        drop(ex);
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        db::audit(
            &c,
            "human",
            "export_pack",
            "",
            json!({"path": path.to_string_lossy(), "size": size}),
        );
        Ok(json!({"path": path.to_string_lossy(), "size": size, "sanitized": true}))
    }

    /// H1：导入外部数据包——校验完整性后复制进 backups/，走现有「重启时换库」恢复流程
    pub fn import_pack(&self, file: &str) -> Result<Value, String> {
        let src = PathBuf::from(db::expand_tilde(file.trim()));
        if !src.is_file() {
            return Err(format!("找不到数据包文件：{}", src.to_string_lossy()));
        }
        if src.extension().and_then(|x| x.to_str()) != Some("db") {
            return Err("数据包必须是 .db 文件（FlowLens 导出的 SQLite 快照）".into());
        }
        {
            let bc = rusqlite::Connection::open_with_flags(
                &src,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .map_err(|e| format!("打开数据包失败: {e}"))?;
            let q: String = bc
                .query_row("PRAGMA quick_check", [], |r| r.get(0))
                .unwrap_or_default();
            if q != "ok" {
                return Err("数据包完整性校验失败，不能导入".into());
            }
            for t in ["projects", "tasks", "settings", "task_runs"] {
                let ok: i64 = bc
                    .query_row(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?",
                        params![t],
                        |r| r.get(0),
                    )
                    .unwrap_or(0);
                if ok == 0 {
                    return Err(format!("数据包缺少 {t} 表，不像是 FlowLens 数据包"));
                }
            }
        }
        let dir = db::data_dir().join("backups");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败: {e}"))?;
        let name = format!("flowlens-codex-import-{}.db", now());
        std::fs::copy(&src, dir.join(&name)).map_err(|e| format!("复制数据包失败: {e}"))?;
        let r = self.schedule_restore(&name)?;
        Ok(json!({"pending": true, "name": name, "scheduled": r}))
    }

    /// I2：采纳对端完成结果——把最后一次同步回来的对端交接摘要写成本地任务交接记录
    pub fn a2a_adopt(&self, task_id: &str) -> Result<Value, String> {
        let c = self.db.lock().unwrap();
        let (peer_name, remote_id, remote_status, remote_json): (String, String, String, String) = c
            .query_row(
                "SELECT COALESCE(p.name,'协作伙伴'), COALESCE(d.remote_task_id,''), COALESCE(d.remote_status,''), COALESCE(d.remote_json,'{}') FROM task_delegations d LEFT JOIN a2a_peers p ON p.id=d.peer_id WHERE d.task_id=?",
                params![task_id],
                |r| Ok((db::row_str(r, 0), db::row_str(r, 1), db::row_str(r, 2), db::row_str(r, 3))),
            )
            .map_err(|_| "这个任务还没有对外委派记录".to_string())?;
        if remote_status != "done" {
            return Err(format!(
                "对端任务还没完成（当前 {remote_status}），等它 done 再采纳"
            ));
        }
        let rv: Value = serde_json::from_str(&remote_json).unwrap_or_else(|_| json!({}));
        let h = rv.get("handoff").cloned().unwrap_or(Value::Null);
        let summary = h
            .get("summary_md")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if summary.is_empty() {
            return Err("对端没有可采纳的完成摘要".into());
        }
        let already: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM handoffs WHERE task_id=? AND summary_md LIKE ?",
                params![task_id, format!("%[对端采纳 {}]%", peer_name)],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if already > 0 {
            return Ok(
                json!({"adopted": false, "duplicate": true, "message": "对端结果已经采纳过了"}),
            );
        }
        let hid = db::new_id("hof");
        let body = format!(
            "[对端采纳 {}] 来源 {} / {}\n\n{}",
            peer_name,
            peer_name,
            if remote_id.is_empty() {
                task_id
            } else {
                &remote_id
            },
            summary
        );
        let files = h
            .get("files_json")
            .cloned()
            .unwrap_or_else(|| json!([]))
            .to_string();
        let tests = h
            .get("tests_json")
            .cloned()
            .unwrap_or_else(|| json!({}))
            .to_string();
        c.execute(
            "INSERT INTO handoffs(id,task_id,run_id,done_json,next_json,files_json,tests_json,blockers_json,questions_json,summary_md,context_tokens,edited_by_human,created_at) VALUES(?1,?2,NULL,'[]','[]',?3,?4,'[]','[]',?5,0,0,?6)",
            params![hid, task_id, files, tests, body, now()],
        )
        .map_err(|e| format!("写入交接失败: {e}"))?;
        db::event(
            &c,
            Some(task_id),
            None,
            "a2a_result_adopted",
            "human",
            json!({"peer": peer_name, "remote_task_id": remote_id, "handoff_id": hid}),
        );
        db::audit(
            &c,
            "human",
            "a2a_adopt",
            task_id,
            json!({"peer": peer_name, "handoff_id": hid}),
        );
        Ok(json!({"adopted": true, "handoff_id": hid, "summary": summary, "peer": peer_name}))
    }

    /// I3：全局搜索（任务 / 项目 / 记忆 / 事件）
    pub fn global_search(&self, q: &str) -> Value {
        let q = q.trim();
        if q.is_empty() {
            return json!({"query": "", "tasks": [], "projects": [], "memories": [], "events": []});
        }
        let like = format!("%{}%", q.replace('%', "").replace('_', ""));
        let c = self.db.lock().unwrap();
        let mut tasks = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT t.id, t.title, t.status, t.project_id, COALESCE(p.name,'') FROM tasks t LEFT JOIN projects p ON p.id=t.project_id WHERE t.deleted_at IS NULL AND (t.title LIKE ?1 OR t.spec_md LIKE ?1 OR t.id LIKE ?1) ORDER BY t.updated_at DESC LIMIT 20",
        ) {
            if let Ok(rs) = st.query_map(params![like], |r| Ok(json!({"id": db::row_str(r,0), "title": db::row_str(r,1), "status": db::row_str(r,2), "project_id": db::row_str(r,3), "project": db::row_str(r,4)}))) {
                for x in rs.flatten() { tasks.push(x); }
            }
        }
        let mut projects = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT id, name, COALESCE(description,'') FROM projects WHERE deleted_at IS NULL AND (name LIKE ?1 OR description LIKE ?1 OR id LIKE ?1) ORDER BY updated_at DESC LIMIT 10",
        ) {
            if let Ok(rs) = st.query_map(params![like], |r| Ok(json!({"id": db::row_str(r,0), "name": db::row_str(r,1), "description": db::row_str(r,2)}))) {
                for x in rs.flatten() { projects.push(x); }
            }
        }
        let mut memories = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT id, title, content, status, project_id FROM memories WHERE deleted_at IS NULL AND (title LIKE ?1 OR content LIKE ?1) ORDER BY updated_at DESC LIMIT 12",
        ) {
            if let Ok(rs) = st.query_map(params![like], |r| Ok(json!({"id": db::row_str(r,0), "title": db::row_str(r,1), "content": trim_text(&db::row_str(r,2), 160), "status": db::row_str(r,3), "project_id": db::row_str(r,4)}))) {
                for x in rs.flatten() { memories.push(x); }
            }
        }
        let mut events = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT id, task_id, kind, actor, at, payload_json FROM task_events WHERE kind LIKE ?1 OR payload_json LIKE ?1 ORDER BY id DESC LIMIT 12",
        ) {
            if let Ok(rs) = st.query_map(params![like], |r| Ok(json!({"id": r.get::<_, i64>(0).unwrap_or(0), "task_id": db::row_str(r,1), "kind": db::row_str(r,2), "actor": db::row_str(r,3), "at": r.get::<_, i64>(4).unwrap_or(0), "payload": trim_text(&db::row_str(r,5), 120)}))) {
                for x in rs.flatten() { events.push(x); }
            }
        }
        json!({"query": q, "tasks": tasks, "projects": projects, "memories": memories, "events": events})
    }

    /// I3：跨项目总览（健康度、阻塞、今日用量）
    pub fn portfolio_overview(&self) -> Value {
        let c = self.db.lock().unwrap();
        let day_start = today_start();
        let mut rows = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT p.id, p.name, (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status IN ('ready','todo')), (SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=p.id AND r.status IN ('starting','running','waiting_approval','verifying')), (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='blocked'), (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='done' AND COALESCE(t.done_at,0)>=?), (SELECT COALESCE(SUM(r.tokens_in+r.tokens_out),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=p.id AND r.started_at>=?), (SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=p.id AND r.started_at>=? AND r.status='failed'), (SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=p.id AND r.started_at>=?), (SELECT COALESCE(SUM(r.cost_usd),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=p.id AND r.started_at>=?) FROM projects p WHERE p.deleted_at IS NULL ORDER BY p.updated_at DESC",
        ) {
            if let Ok(rs) = st.query_map(params![day_start, day_start, day_start, day_start, day_start], |r| {
                let pid = db::row_str(r, 0);
                let tokens: i64 = r.get::<_, i64>(6).unwrap_or(0);
                let runs: i64 = r.get::<_, i64>(8).unwrap_or(0);
                let failed: i64 = r.get::<_, i64>(7).unwrap_or(0);
                let cost: f64 = r.get::<_, f64>(9).unwrap_or(0.0);
                Ok(json!({"id": pid, "name": db::row_str(r,1), "pending": r.get::<_, i64>(2).unwrap_or(0), "running": r.get::<_, i64>(3).unwrap_or(0), "blocked": r.get::<_, i64>(4).unwrap_or(0), "done_today": r.get::<_, i64>(5).unwrap_or(0), "today_tokens": tokens, "failed_today": failed, "runs_today": runs, "today_cost_usd": cost, "budget_tokens": get_setting_raw(&c, &format!("proj_budget_tokens:{pid}")).and_then(|x| x.parse::<i64>().ok()).filter(|n| *n > 0), "budget_cost_usd": get_setting_raw(&c, &format!("proj_budget_cost:{pid}")).and_then(|x| x.parse::<f64>().ok()).filter(|n| *n > 0.0)}))
            }) {
                for x in rs.flatten() { rows.push(x); }
            }
        }
        let g = budget_status(&c, None);
        json!({"projects": rows, "global": g, "generated_at": now()})
    }

    /// I4：全局周报（最近 7 天），Markdown（纯统计，不调模型）
    pub fn weekly_report(&self) -> Value {
        let c = self.db.lock().unwrap();
        let start = now() - 7 * 86400;
        let runs: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM task_runs WHERE COALESCE(started_at,0)>=?",
                params![start],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let ok_runs: i64 = c.query_row("SELECT COUNT(*) FROM task_runs WHERE COALESCE(started_at,0)>=? AND status='succeeded'", params![start], |r| r.get(0)).unwrap_or(0);
        let tokens: i64 = c.query_row("SELECT COALESCE(SUM(tokens_in+tokens_out),0) FROM task_runs WHERE COALESCE(started_at,0)>=?", params![start], |r| r.get(0)).unwrap_or(0);
        let cost: f64 = c
            .query_row(
                "SELECT COALESCE(SUM(cost_usd),0) FROM task_runs WHERE COALESCE(started_at,0)>=?",
                params![start],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        let avg_secs: f64 = c.query_row("SELECT COALESCE(AVG(CASE WHEN ended_at>started_at THEN ended_at-started_at END),0) FROM task_runs WHERE COALESCE(started_at,0)>=?", params![start], |r| r.get(0)).unwrap_or(0.0);
        let done_today: i64 = c.query_row("SELECT COUNT(*) FROM tasks WHERE deleted_at IS NULL AND status='done' AND COALESCE(done_at,0)>=?", params![start], |r| r.get(0)).unwrap_or(0);
        let mut md = String::from("# FlowLens 周报（最近 7 天）\n\n");
        md.push_str(&format!("- 运行 {} 次，成功 {} 次，成功率 {:.0}%\n- 完成任务 {} 个\n- 消耗 tokens {}，费用 ${:.2}\n- 平均运行时长 {:.0} 秒\n", runs, ok_runs, if runs > 0 { ok_runs as f64 * 100.0 / runs as f64 } else { 0.0 }, done_today, tokens, cost, avg_secs));
        let mut done = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT t.title, COALESCE(p.name,''), COALESCE(t.done_at,0) FROM tasks t LEFT JOIN projects p ON p.id=t.project_id WHERE t.deleted_at IS NULL AND t.status='done' AND COALESCE(t.done_at,0)>=? ORDER BY t.done_at DESC LIMIT 30") {
            if let Ok(rs) = st.query_map(params![start], |r| Ok((db::row_str(r,0), db::row_str(r,1), r.get::<_, i64>(2).unwrap_or(0)))) {
                for (t, p, d) in rs.flatten() { done.push((t, p, d)); }
            }
        }
        md.push_str("\n## 本周完成\n");
        if done.is_empty() {
            md.push_str("（无）\n");
        }
        for (t, p, _) in &done {
            md.push_str(&format!("- [{p}] {t}\n"));
        }
        let mut blocked = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT t.title, COALESCE(p.name,''), COALESCE(t.blocker_reason,'') FROM tasks t LEFT JOIN projects p ON p.id=t.project_id WHERE t.deleted_at IS NULL AND t.status='blocked' ORDER BY t.updated_at DESC LIMIT 20") {
            if let Ok(rs) = st.query_map([], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2)))) {
                for x in rs.flatten() { blocked.push(x); }
            }
        }
        md.push_str("\n## 当前阻塞\n");
        if blocked.is_empty() {
            md.push_str("（无）\n");
        }
        for (t, p, why) in &blocked {
            md.push_str(&format!("- [{p}] {t}：{why}\n"));
        }
        let mut fail = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT COALESCE(NULLIF(TRIM(exit_reason),''),'未记录原因'), COUNT(*) FROM task_runs WHERE COALESCE(started_at,0)>=? AND status='failed' GROUP BY 1 ORDER BY 2 DESC LIMIT 5") {
            if let Ok(rs) = st.query_map(params![start], |r| Ok((db::row_str(r,0), r.get::<_, i64>(1).unwrap_or(0)))) {
                for x in rs.flatten() { fail.push(x); }
            }
        }
        md.push_str("\n## 失败原因 Top\n");
        if fail.is_empty() {
            md.push_str("（无）\n");
        }
        for (reason, n) in &fail {
            md.push_str(&format!("- {reason}：{n} 次\n"));
        }
        let mut pj = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT p.name, (SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=p.id AND COALESCE(r.started_at,0)>=?), (SELECT COALESCE(SUM(r.tokens_in+r.tokens_out),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=p.id AND COALESCE(r.started_at,0)>=?), (SELECT COUNT(*) FROM tasks t WHERE t.project_id=p.id AND t.deleted_at IS NULL AND t.status='done' AND COALESCE(t.done_at,0)>=?) FROM projects p WHERE p.deleted_at IS NULL") {
            if let Ok(rs) = st.query_map(params![start, start, start], |r| Ok((db::row_str(r,0), r.get::<_, i64>(1).unwrap_or(0), r.get::<_, i64>(2).unwrap_or(0), r.get::<_, i64>(3).unwrap_or(0)))) {
                for x in rs.flatten() { pj.push(x); }
            }
        }
        md.push_str("\n## 分项目\n");
        for (name, rn, tk, dn) in &pj {
            md.push_str(&format!(
                "- {name}：完成 {dn} 个，运行 {rn} 次，tokens {tk}\n"
            ));
        }
        json!({"text": md, "stats": {"runs": runs, "succeeded": ok_runs, "tokens": tokens, "cost_usd": cost, "done": done_today, "generated_at": now()}})
    }

    /// J3：带 AI 复盘建议的周报；模型不可用或超时时退回纯统计，不报错
    pub fn weekly_report_with_ai(&self) -> Value {
        let mut r = self.weekly_report();
        let base = r["text"].as_str().unwrap_or("").to_string();
        let prompt = format!(
            "下面是一份研发任务的周报统计。只输出 Markdown，不要代码围栏，分两段：\n## 复盘建议（3–5 条，基于数据指出效率/阻塞/失败原因）\n## 下周待办（3 条可执行的具体事项）\n每条一句话，总字数不超过 400 字。不要编造数据。\n\n{}",
            trim_text(&base, 6000)
        );
        let (bin, extra) = self.codex_launch();
        let cwd = db::data_dir();
        let ai = match codex::exec_once(&bin, &extra, &cwd, &prompt, Duration::from_secs(90)) {
            Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
            other => format!(
                "（AI 复盘生成失败：{}）",
                other.err().unwrap_or_else(|| "空回复".into())
            ),
        };
        let text = format!(
            "{}\n\n## AI 复盘建议与下周待办\n{}\n",
            base.trim_end(),
            ai.trim_start_matches("## 复盘建议").trim()
        );
        r["text"] = json!(text);
        r["stats"]["ai"] = json!(!ai.starts_with("（AI 复盘生成失败"));
        r
    }

    /// I4 + J3：导出带 AI 建议的周报到 exports/weekly-YYYYMMDD.md
    pub fn export_weekly_report(&self) -> Result<Value, String> {
        let r = self.weekly_report_with_ai();
        let dir = db::data_dir().join("exports");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建导出目录失败: {e}"))?;
        let path = dir.join(format!("weekly-{}.md", day_stamp()));
        std::fs::write(&path, r["text"].as_str().unwrap_or(""))
            .map_err(|e| format!("写周报失败: {e}"))?;
        if let Ok(c) = self.db.lock() {
            db::set_setting(&c, "weekly_report_last", &now().to_string());
            db::audit(
                &c,
                "system",
                "export_weekly_report",
                "",
                json!({"path": path.to_string_lossy()}),
            );
        }
        Ok(json!({"path": path.to_string_lossy(), "text": r["text"], "stats": r["stats"]}))
    }

    /// I4：每周自动生成一次周报（后台线程每分钟调用，按 7 天周期判断）
    pub fn auto_weekly_if_due(&self) {
        {
            let c = self.db.lock().unwrap();
            if get_setting_raw(&c, "weekly_report_auto").as_deref() == Some("0") {
                return;
            }
            let last: i64 = get_setting_raw(&c, "weekly_report_last")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            if now() - last < 7 * 86400 {
                return;
            }
        }
        if let Ok(r) = self.export_weekly_report() {
            let push = get_setting_raw(&self.db.lock().unwrap(), "weekly_report_push");
            if push.as_deref() != Some("0") {
                let path = r["path"].as_str().unwrap_or("");
                crate::engine::fire_webhook(
                    &self.db,
                    "weekly_report",
                    None,
                    &format!("周报已生成：{path}（含 AI 复盘建议）"),
                );
            }
        }
    }

    /// H3：用量与耗时明细——按项目、按角色、失败原因排行、近 14 天趋势
    pub fn insights_detail(&self) -> Value {
        let c = self.db.lock().unwrap();
        let mut projects = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT COALESCE(p.name,'未归属项目'), COUNT(r.id), COALESCE(SUM(CASE WHEN r.status='succeeded' THEN 1 ELSE 0 END),0), COALESCE(SUM(CASE WHEN r.status='failed' THEN 1 ELSE 0 END),0), COALESCE(AVG(CASE WHEN r.ended_at>r.started_at THEN r.ended_at-r.started_at END),0), COALESCE(SUM(r.tokens_in+r.tokens_out),0), COALESCE(SUM(r.cost_usd),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id LEFT JOIN projects p ON p.id=t.project_id GROUP BY p.id ORDER BY COUNT(r.id) DESC",
        ) {
            if let Ok(rs) = st.query_map([], |r| Ok(json!({"name": db::row_str(r,0), "runs": r.get::<_, i64>(1).unwrap_or(0), "succeeded": r.get::<_, i64>(2).unwrap_or(0), "failed": r.get::<_, i64>(3).unwrap_or(0), "avg_duration_secs": r.get::<_, f64>(4).unwrap_or(0.0).round() as i64, "tokens": r.get::<_, i64>(5).unwrap_or(0), "cost_usd": r.get::<_, f64>(6).unwrap_or(0.0)}))) {
                for x in rs.flatten() { projects.push(x); }
            }
        }
        let mut roles = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT COALESCE(ro.name,'未指定角色'), COUNT(r.id), COALESCE(SUM(CASE WHEN r.status='succeeded' THEN 1 ELSE 0 END),0), COALESCE(SUM(CASE WHEN r.status='failed' THEN 1 ELSE 0 END),0), COALESCE(AVG(CASE WHEN r.ended_at>r.started_at THEN r.ended_at-r.started_at END),0), COALESCE(SUM(r.tokens_in+r.tokens_out),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id LEFT JOIN roles ro ON ro.id=t.role_id GROUP BY t.role_id ORDER BY COUNT(r.id) DESC",
        ) {
            if let Ok(rs) = st.query_map([], |r| Ok(json!({"name": db::row_str(r,0), "runs": r.get::<_, i64>(1).unwrap_or(0), "succeeded": r.get::<_, i64>(2).unwrap_or(0), "failed": r.get::<_, i64>(3).unwrap_or(0), "avg_duration_secs": r.get::<_, f64>(4).unwrap_or(0.0).round() as i64, "tokens": r.get::<_, i64>(6-1).unwrap_or(0)}))) {
                for x in rs.flatten() { roles.push(x); }
            }
        }
        let mut failures = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT COALESCE(NULLIF(TRIM(exit_reason),''),'未记录原因') reason, COUNT(*) n FROM task_runs WHERE status='failed' GROUP BY reason ORDER BY n DESC LIMIT 8",
        ) {
            if let Ok(rs) = st.query_map([], |r| Ok(json!({"reason": db::row_str(r,0), "n": r.get::<_, i64>(1).unwrap_or(0)}))) {
                for x in rs.flatten() { failures.push(x); }
            }
        }
        let mut daily = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT date(started_at,'unixepoch','localtime') d, COUNT(*), COALESCE(SUM(tokens_in+tokens_out),0), COALESCE(SUM(CASE WHEN status='failed' THEN 1 ELSE 0 END),0) FROM task_runs WHERE started_at IS NOT NULL AND started_at >= strftime('%s','now','-13 days') GROUP BY d ORDER BY d ASC",
        ) {
            if let Ok(rs) = st.query_map([], |r| Ok(json!({"date": db::row_str(r,0), "runs": r.get::<_, i64>(1).unwrap_or(0), "tokens": r.get::<_, i64>(2).unwrap_or(0), "failed": r.get::<_, i64>(3).unwrap_or(0)}))) {
                for x in rs.flatten() { daily.push(x); }
            }
        }
        json!({"projects": projects, "roles": roles, "failures": failures, "daily": daily})
    }

    /// 执行质量洞察：从运行、验证、自修、审批记录汇总
    pub fn insights(&self) -> Value {
        let c = self.db.lock().unwrap();
        let q1 = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0) };
        let runs_total = q1("SELECT COUNT(*) FROM task_runs");
        let runs_succeeded = q1("SELECT COUNT(*) FROM task_runs WHERE status='succeeded'");
        let runs_failed = q1("SELECT COUNT(*) FROM task_runs WHERE status='failed'");
        let runs_interrupted = q1("SELECT COUNT(*) FROM task_runs WHERE status='interrupted'");
        let avg: f64 = c
            .query_row(
                "SELECT COALESCE(AVG(ended_at-started_at),0) FROM task_runs WHERE ended_at IS NOT NULL AND started_at IS NOT NULL AND ended_at>started_at",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        let tokens_total = q1("SELECT COALESCE(SUM(tokens_in+tokens_out),0) FROM task_runs");
        let tokens_cached = q1("SELECT COALESCE(SUM(tokens_cached),0) FROM task_runs");
        let mut verify_total = 0i64;
        let mut verify_ok = 0i64;
        if let Ok(mut st) = c.prepare("SELECT payload_json FROM task_events WHERE kind='verify'") {
            if let Ok(rows) = st.query_map([], |r| Ok(db::row_str(r, 0))) {
                for s in rows.flatten() {
                    if let Ok(v) = serde_json::from_str::<Value>(&s) {
                        verify_total += 1;
                        if v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false) {
                            verify_ok += 1;
                        }
                    }
                }
            }
        }
        let self_fix_rounds = q1("SELECT COUNT(*) FROM task_events WHERE kind='self_fix'");
        let blocked =
            q1("SELECT COUNT(*) FROM tasks WHERE status='blocked' AND deleted_at IS NULL");
        let approvals_auto = q1("SELECT COUNT(*) FROM approvals WHERE decided_by='auto'");
        let approvals_human = q1("SELECT COUNT(*) FROM approvals WHERE decided_by='human'");
        let tasks_done =
            q1("SELECT COUNT(*) FROM tasks WHERE status='done' AND deleted_at IS NULL");
        let pct = |n: i64, d: i64| -> f64 {
            if d > 0 {
                ((n as f64) * 1000.0 / d as f64).round() / 10.0
            } else {
                0.0
            }
        };
        json!({
            "runs_total": runs_total, "runs_succeeded": runs_succeeded, "runs_failed": runs_failed,
            "runs_interrupted": runs_interrupted, "success_rate": pct(runs_succeeded, runs_total),
            "avg_duration_secs": avg.round() as i64,
            "tokens_total": tokens_total, "tokens_cached": tokens_cached,
            "verify_total": verify_total, "verify_ok": verify_ok, "verify_rate": pct(verify_ok, verify_total),
            "self_fix_rounds": self_fix_rounds, "blocked": blocked,
            "approvals_auto": approvals_auto, "approvals_human": approvals_human,
            "tasks_done": tasks_done,
        })
    }

    /// 任务模板列表（最近更新在前）
    pub fn templates(&self) -> Value {
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT t.id,t.name,t.title,t.role_id,COALESCE(r.name,''),t.spec_md,t.acceptance_json,t.verify_cmd,t.created_at,t.updated_at FROM task_templates t LEFT JOIN roles r ON r.id=t.role_id ORDER BY COALESCE(t.updated_at,t.created_at) DESC") {
            if let Ok(rows) = st.query_map([], |r| Ok(json!({
                "id": db::row_str(r,0), "name": db::row_str(r,1), "title": db::row_str(r,2),
                "role_id": db::row_str(r,3), "role_name": db::row_str(r,4),
                "spec_md": db::row_str(r,5), "acceptance": db::row_json(r,6, json!([])),
                "verify_cmd": r.get::<_, Option<String>>(7).ok().flatten(),
                "created_at": r.get::<_, i64>(8).unwrap_or(0), "updated_at": r.get::<_, Option<i64>>(9).ok().flatten(),
            }))) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    /// 新增模板；同名视为覆盖更新
    pub fn add_template(&self, p: &Value) -> Result<Value, String> {
        let g = |k: &str| {
            p.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let title = g("title");
        if title.is_empty() {
            return Err("模板标题不能为空".into());
        }
        let mut name = g("name");
        if name.is_empty() {
            name = title.chars().take(24).collect();
        }
        if name.chars().count() > 60 {
            return Err("模板名称过长（最多 60 字）".into());
        }
        let role_id = {
            let r = g("role_id");
            if r.is_empty() {
                "role-dev".to_string()
            } else {
                r
            }
        };
        let spec_md = g("spec_md");
        let verify_cmd = g("verify_cmd");
        let acceptance: Vec<String> = match p.get("acceptance") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|x| x.as_str())
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect(),
            Some(Value::String(t)) => t
                .lines()
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        let c = self.db.lock().unwrap();
        let role_ok: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM roles WHERE id=?1",
                params![role_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if role_ok == 0 {
            return Err(format!("角色不存在：{role_id}"));
        }
        let existing: Option<String> = c
            .query_row(
                "SELECT id FROM task_templates WHERE name=?1",
                params![name],
                |r| r.get(0),
            )
            .ok();
        let (id, updated) = match existing {
            Some(id) => {
                c.execute("UPDATE task_templates SET title=?2, role_id=?3, spec_md=?4, acceptance_json=?5, verify_cmd=?6, updated_at=?7 WHERE id=?1",
                    params![id, title, role_id, spec_md, json!(acceptance).to_string(), if verify_cmd.is_empty() { None } else { Some(verify_cmd.clone()) }, now()]).map_err(|e| e.to_string())?;
                (id, true)
            }
            None => {
                let id = new_id("tpl");
                c.execute("INSERT INTO task_templates(id,name,title,role_id,spec_md,acceptance_json,verify_cmd,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8)",
                    params![id, name, title, role_id, spec_md, json!(acceptance).to_string(), if verify_cmd.is_empty() { None } else { Some(verify_cmd.clone()) }, now()]).map_err(|e| e.to_string())?;
                (id, false)
            }
        };
        db::audit(
            &c,
            "human",
            if updated {
                "template_update"
            } else {
                "template_add"
            },
            &id,
            json!({"name": name, "title": title}),
        );
        Ok(json!({"id": id, "name": name, "updated": updated}))
    }

    pub fn delete_template(&self, id: &str) -> Result<Value, String> {
        let c = self.db.lock().unwrap();
        let n = c
            .execute("DELETE FROM task_templates WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("模板不存在".into());
        }
        db::audit(&c, "human", "template_delete", id, json!({}));
        Ok(json!({"ok": true}))
    }

    /// 把现有任务存为模板
    pub fn save_task_as_template(&self, p: &Value) -> Result<Value, String> {
        let task_id = p
            .get("task_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if task_id.is_empty() {
            return Err("缺少任务 id".into());
        }
        let payload = {
            let c = self.db.lock().unwrap();
            let row = c.query_row("SELECT title,role_id,spec_md,acceptance_json,verify_cmd FROM tasks WHERE id=?1 AND deleted_at IS NULL", params![task_id], |r| Ok((
                db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), db::row_json(r,3, json!([])), r.get::<_, Option<String>>(4).ok().flatten().unwrap_or_default(),
            ))).map_err(|_| "任务不存在".to_string())?;
            json!({"title": row.0, "role_id": row.1, "spec_md": row.2, "acceptance": row.3, "verify_cmd": row.4})
        };
        let mut payload = payload;
        if let Some(n) = p.get("name").and_then(|v| v.as_str()) {
            if !n.trim().is_empty() {
                payload["name"] = json!(n.trim());
            }
        }
        self.add_template(&payload)
    }

    /// 审批自动放行规则（每行一条命令前缀）
    pub fn auto_approve_rules_text(&self) -> String {
        let c = self.db.lock().unwrap();
        get_setting(&c, "auto_approve_rules").unwrap_or_default()
    }

    pub fn list_auto_approve_rules(&self) -> Value {
        let text = self.auto_approve_rules_text();
        let rules: Vec<&str> = text
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect();
        json!({"rules": rules, "count": rules.len()})
    }

    pub fn set_auto_approve_rules(&self, p: &Value) -> Result<Value, String> {
        let raw = match p.get("rules") {
            Some(Value::String(t)) => t.clone(),
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        let mut rules: Vec<String> = Vec::new();
        for line in raw.lines() {
            let r = line.trim();
            if r.is_empty() || r.starts_with('#') {
                continue;
            }
            if r.chars().count() > 200 {
                return Err(format!(
                    "规则过长（最多 200 字符）：{}",
                    r.chars().take(30).collect::<String>()
                ));
            }
            let low = r.to_lowercase();
            for bad in [
                "rm -rf",
                "sudo ",
                "chmod -r",
                "chown -r",
                "mkfs",
                "dd if=",
                "> /dev/sd",
                "| sh",
                "| bash",
                "git push --force",
                "git reset --hard",
            ] {
                if low.contains(bad) {
                    return Err(format!(
                        "规则包含危险命令片段「{}」，拒绝保存：{}",
                        bad.trim(),
                        r
                    ));
                }
            }
            if !rules.contains(&r.to_string()) {
                rules.push(r.to_string());
            }
        }
        if rules.len() > 50 {
            return Err("规则最多 50 条".into());
        }
        let text = rules.join("\n");
        let c = self.db.lock().unwrap();
        db::set_setting(&c, "auto_approve_rules", &text);
        db::audit(
            &c,
            "human",
            "set_auto_approve_rules",
            "settings",
            json!({"rules": rules}),
        );
        Ok(json!({"rules": rules, "count": rules.len()}))
    }

    /// 最近备份列表（新→旧）
    pub fn list_backups(&self) -> Value {
        let dir = db::data_dir().join("backups");
        let mut out: Vec<(String, u64, i64)> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !(name.starts_with("flowlens-codex-") && name.ends_with(".db")) {
                    continue;
                }
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                let mtime = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                out.push((name, size, mtime));
            }
        }
        out.sort_by(|a, b| b.0.cmp(&a.0));
        json!(out
            .into_iter()
            .map(|(name, size, mtime)| json!({
                "name": name,
                "path": dir.join(&name).to_string_lossy(),
                "size": size,
                "mtime": mtime,
            }))
            .collect::<Vec<_>>())
    }

    /// 距上次备份超过 20 小时就自动备一份（启动时调用）
    fn auto_backup_if_due(&self) -> Result<bool, String> {
        let latest = self
            .list_backups()
            .as_array()
            .and_then(|a| a.first())
            .and_then(|b| b["mtime"].as_i64())
            .unwrap_or(0);
        if now() - latest < 20 * 3600 {
            return Ok(false);
        }
        self.backup_db()?;
        Ok(true)
    }

    /// 导出任务为 Markdown（含简报/验收/运行/交接包/最近事件），写到 <data>/exports/
    pub fn export_task_md(&self, task_id: &str) -> Result<Value, String> {
        let det = self.task_detail(task_id)?;
        let t = &det["task"];
        let mut md = String::new();
        let title = t["title"].as_str().unwrap_or("未命名任务");
        md.push_str(&format!("# {title}\n\n"));
        md.push_str(&format!(
            "- 任务：`{}`\n- 状态：{} · 角色：{}\n- 创建：{}",
            task_id,
            t["status"].as_str().unwrap_or(""),
            t["role_name"].as_str().unwrap_or(""),
            fmt_ts(t["created_at"].as_i64().unwrap_or(0)),
        ));
        if let Some(d) = t["done_at"].as_i64() {
            md.push_str(&format!(" · 完成：{}", fmt_ts(d)));
        }
        md.push_str(&format!(
            "\n- 仓库内验证命令：{}\n\n## 任务简报\n\n{}\n\n## 验收标准\n\n",
            t["verify_cmd"].as_str().unwrap_or("（用项目默认）"),
            t["spec_md"].as_str().unwrap_or("（空）").trim(),
        ));
        for a in t["acceptance"].as_array().into_iter().flatten() {
            md.push_str(&format!("- [ ] {}\n", a.as_str().unwrap_or("")));
        }
        let runs = det["runs"].as_array().cloned().unwrap_or_default();
        if !runs.is_empty() {
            md.push_str(
                "\n## 运行记录\n\n| # | 状态 | 开始 | 耗时 | 原因 |\n|---|---|---|---|---|\n",
            );
            for r in &runs {
                let st = r["started_at"].as_i64().unwrap_or(0);
                let en = r["ended_at"].as_i64().unwrap_or(0);
                let dur = if en > st {
                    format!("{}m", (en - st) / 60)
                } else {
                    "—".into()
                };
                md.push_str(&format!(
                    "| {} | {} | {} | {} | {} |\n",
                    r["attempt"],
                    r["status"].as_str().unwrap_or(""),
                    fmt_ts(st),
                    dur,
                    r["exit_reason"].as_str().unwrap_or("").replace('|', "/"),
                ));
            }
        }
        let hs = det["handoffs"].as_array().cloned().unwrap_or_default();
        if !hs.is_empty() {
            md.push_str("\n## 交接包\n\n");
            for h in hs.iter().rev() {
                md.push_str(&format!(
                    "### {} · {}\n\n",
                    h["id"].as_str().unwrap_or(""),
                    fmt_ts(h["created_at"].as_i64().unwrap_or(0))
                ));
                md.push_str(h["summary_md"].as_str().unwrap_or("（无摘要）").trim());
                md.push_str("\n\n");
                if let Some(files) = h["files"].as_array() {
                    if !files.is_empty() {
                        md.push_str("改动文件：\n\n");
                        for f in files {
                            md.push_str(&format!("- `{}`\n", f.as_str().unwrap_or("")));
                        }
                        md.push('\n');
                    }
                }
                if let Some(tests) = h.get("tests") {
                    if let Some(cmd) = tests["cmd"].as_str() {
                        md.push_str(&format!(
                            "验证：`{}` → {}\n\n",
                            cmd,
                            if tests["ok"].as_bool().unwrap_or(false) {
                                "通过".to_string()
                            } else {
                                format!("失败 exit {}", tests["exit"])
                            }
                        ));
                    }
                }
            }
        }
        let evs = det["events"].as_array().cloned().unwrap_or_default();
        if !evs.is_empty() {
            md.push_str("\n## 最近事件\n\n");
            for e in evs.iter().rev().take(60) {
                md.push_str(&format!(
                    "- {} · {} · `{}`\n",
                    fmt_ts(e["at"].as_i64().unwrap_or(0)),
                    e["kind"].as_str().unwrap_or(""),
                    e["actor"].as_str().unwrap_or(""),
                ));
            }
        }
        let md = redact_secrets(&md);
        let dir = db::data_dir().join("exports");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建导出目录失败: {e}"))?;
        let slug: String = title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .chars()
            .take(32)
            .collect();
        let fname = format!(
            "{}-{}.md",
            if slug.is_empty() { "task" } else { &slug },
            task_id
        );
        let path = dir.join(fname);
        std::fs::write(&path, md.as_bytes()).map_err(|e| format!("写导出文件失败: {e}"))?;
        Ok(
            json!({"path": path.to_string_lossy(), "size": md.len(), "handoffs": hs.len(), "runs": runs.len()}),
        )
    }

    /// 运行已结束，但审批还挂在 pending 的标为 expired：否则待审批列表里会留下永远点不动的僵尸审批。
    fn expire_pending_approvals(c: &Connection, run_id: &str) {
        let _ = c.execute(
            "UPDATE approvals SET status='expired', decided_by='system', decided_at=?, note='运行已结束，审批失效' WHERE run_id=? AND status='pending'",
            params![now(), run_id],
        );
    }

    /// 回收孤儿运行：本进程里没有该 run 的会话，且记录的引擎进程号为空或已退出
    /// （独立 CLI 派发后进程退出、GUI 被杀、机器重启等）。不回收的话这条记录会永久占住 WIP 槽位，
    /// 任务永远停在 running，谁也派不出去。
    pub fn reclaim_orphans(&self) -> u32 {
        let rows: Vec<(String, String, Option<i64>, Option<i64>)> = {
            let c = self.db.lock().unwrap();
            let mut st = match c.prepare(
                "SELECT id,task_id,pid,owner_pid FROM task_runs WHERE status IN ('starting','running','waiting_approval','verifying')",
            ) {
                Ok(s) => s,
                Err(_) => return 0,
            };
            let it = st.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<i64>>(3).unwrap_or(None),
                ))
            });
            match it {
                Ok(i) => i.flatten().collect(),
                Err(_) => return 0,
            }
        };
        let me = std::process::id() as i64;
        let mut n = 0u32;
        for (run_id, task_id, pid, owner_pid) in rows {
            match owner_pid {
                Some(o) if o == me => continue, // 本进程派发的，线程还活着（或刚起，别抢）
                Some(o) if Self::pid_alive(o) => continue, // 别的活进程（例如 GUI 实例）在跑
                _ => {}
            }
            if self.sessions.lock().unwrap().contains_key(&run_id) {
                continue;
            }
            if pid.map(Self::pid_alive).unwrap_or(false) {
                continue; // 旧数据没记 owner_pid：引擎子进程还活着就当它在跑
            }
            let c = self.db.lock().unwrap();
            let _ = c.execute(
                "UPDATE task_runs SET status='failed', ended_at=?, exit_reason=? WHERE id=?",
                params![now(), "孤儿运行：所属进程已退出，已回收", run_id],
            );
            Self::expire_pending_approvals(&c, &run_id);
            let _ = c.execute(
                "UPDATE tasks SET status='blocked', blocker_reason=?, updated_at=? WHERE id=? AND status='running'",
                params!["上次运行中断（所属进程已退出），已自动回收，可直接重新派发", now(), task_id],
            );
            db::event(
                &c,
                Some(task_id.as_str()),
                Some(run_id.as_str()),
                "run_reclaimed",
                "system",
                json!({"reason": "owner process gone"}),
            );
            db::audit(
                &c,
                "system",
                "reclaim_orphan_run",
                &run_id,
                json!({"task_id": task_id}),
            );
            n += 1;
        }
        n
    }

    fn pid_alive(pid: i64) -> bool {
        if pid <= 0 {
            return false;
        }
        #[cfg(unix)]
        {
            std::process::Command::new("kill")
                .arg("-0")
                .arg(pid.to_string())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        }
        #[cfg(windows)]
        {
            // Windows 没有 kill -0：用 tasklist 按 PID 过滤，第二列（PID）等于目标即存活
            let want = pid.to_string();
            std::process::Command::new("tasklist")
                .args(["/FI", &format!("PID eq {want}"), "/NH", "/FO", "CSV"])
                .output()
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout).lines().any(|l| {
                        l.split("\",\"").nth(1).map(|f| f.trim_matches('"')) == Some(want.as_str())
                    })
                })
                .unwrap_or(false)
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = pid;
            true
        }
    }

    fn preflight(&self, c: &Connection, task_id: &str) -> Result<Value, String> {
        let t = c
            .query_row(
                "SELECT t.id,t.project_id,t.title,t.status,t.role_id,t.spec_md,t.acceptance_json,t.verify_cmd,t.budget_tokens,t.parent_id,COALESCE(t.model_override,''),COALESCE(t.template_id,'') FROM tasks t WHERE t.id=? AND t.deleted_at IS NULL",
                params![task_id],
                |r| Ok(json!({"id": db::row_str(r,0), "project_id": db::row_str(r,1), "title": db::row_str(r,2), "status": db::row_str(r,3), "role_id": db::row_str(r,4), "spec_md": db::row_str(r,5), "acceptance": db::row_json(r,6, json!([])), "verify_cmd": r.get::<_, Option<String>>(7).ok().flatten(), "budget_tokens": r.get::<_, Option<i64>>(8).ok().flatten(), "parent_id": r.get::<_, Option<String>>(9).ok().flatten(), "model_override": db::row_str(r,10), "template_id": db::row_str(r,11)})),
            )
            .map_err(|_| "任务不存在".to_string())?;
        let status = t["status"].as_str().unwrap_or("");
        // 已取消的任务允许重新派发（等同阻塞后的续跑）；已完成/运行中/待验收不允许
        if !["todo", "ready", "blocked", "cancelled"].contains(&status) {
            return Err(format!(
                "当前状态为 {status}，只有 todo / ready / blocked / cancelled 状态可派发"
            ));
        }
        let (wip_global, wip_proj) = wip_limits(c);
        let active: i64 = c.query_row("SELECT COUNT(*) FROM task_runs WHERE status IN ('starting','running','waiting_approval','verifying')", [], |r| r.get(0)).unwrap_or(0);
        if active as usize >= wip_global {
            return Err(format!(
                "已有 {active} 个任务在运行（全局并发上限 {wip_global}），等它结束再派"
            ));
        }
        let my_proj = t["project_id"].as_str().unwrap_or("");
        let active_proj: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM task_runs r JOIN tasks tk ON tk.id=r.task_id WHERE r.status IN ('starting','running','waiting_approval','verifying') AND tk.project_id=?",
                params![my_proj],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if active_proj as usize >= wip_proj {
            return Err(format!(
                "同项目已有 {active_proj} 个任务在运行（单项目并发上限 {wip_proj}），项目内保持串行，等它结束再派"
            ));
        }
        budget_guard(c, my_proj)?;
        let pending_children: i64 = c.query_row("SELECT COUNT(*) FROM tasks WHERE parent_id=? AND status!='done' AND status!='cancelled' AND deleted_at IS NULL", params![task_id], |r| r.get(0)).unwrap_or(0);
        if pending_children > 0 {
            return Err(format!(
                "还有 {pending_children} 个子任务未完成，先完成子任务再派父任务"
            ));
        }
        let pending_deps: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM task_links l JOIN tasks d ON d.id=l.child_id WHERE l.parent_id=? AND l.kind='depends' AND d.status!='done' AND d.deleted_at IS NULL",
                params![task_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if pending_deps > 0 {
            return Err(format!("还有 {pending_deps} 个依赖任务未完成"));
        }
        let proj = c
            .query_row(
                "SELECT name,repo_path,default_branch,build_cmd,test_cmd,conventions_md,COALESCE(allowed_skills,''),COALESCE(allowed_plugins,'') FROM projects WHERE id=? AND deleted_at IS NULL",
                params![t["project_id"].as_str().unwrap_or("")],
                |r| Ok(json!({"name": db::row_str(r,0), "repo_path": db::row_str(r,1), "default_branch": db::row_str(r,2), "build_cmd": db::row_str(r,3), "test_cmd": db::row_str(r,4), "conventions_md": db::row_str(r,5), "allowed_skills": db::row_str(r,6), "allowed_plugins": db::row_str(r,7)})),
            )
            .map_err(|_| "项目不存在".to_string())?;
        let repo = proj["repo_path"].as_str().unwrap_or("");
        if !Path::new(repo).is_dir() || !is_git_repo(repo) {
            return Err(format!("项目仓库不可用: {repo}"));
        }
        let dirty = git_out(Path::new(repo), &["status", "--porcelain"])
            .map(|s| !s.is_empty())
            .unwrap_or(true);
        if dirty {
            return Err("项目主工作区有未提交改动或无法读取 git 状态；请先提交/清理主工作区再派发（任务在独立 worktree 里跑）".into());
        }
        let shared_repo: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM task_runs r JOIN tasks tk ON tk.id=r.task_id JOIN projects p ON p.id=tk.project_id WHERE r.status IN ('starting','running','waiting_approval','verifying') AND p.repo_path=? AND p.id!=?",
                params![repo, my_proj],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if shared_repo > 0 {
            return Err(format!(
                "有另一个项目正在同一个仓库路径 {repo} 上运行任务，文件集会冲突；等它结束再派"
            ));
        }
        let role = c
            .query_row(
                "SELECT id,name,mission,rules_md,sandbox,approval_policy,budget_tokens,model FROM roles WHERE id=?",
                params![t["role_id"].as_str().unwrap_or("role-dev")],
                |r| Ok(json!({"id": db::row_str(r,0), "name": db::row_str(r,1), "mission": db::row_str(r,2), "rules_md": db::row_str(r,3), "sandbox": db::row_str(r,4), "approval_policy": db::row_str(r,5), "budget_tokens": r.get::<_, i64>(6).unwrap_or(60000), "model": r.get::<_, Option<String>>(7).ok().flatten()})),
            )
            .map_err(|_| "角色不存在".to_string())?;
        Ok(json!({"task": t, "project": proj, "role": role}))
    }

    /// 派发前检查（状态、并发额度、依赖、仓库可用/干净/不与其他项目共仓），可在不真正派发的情况下调用
    pub fn can_dispatch(&self, task_id: &str) -> Result<Value, String> {
        let c = self.db.lock().unwrap();
        self.preflight(&c, task_id)
    }

    /// 预览派发提示词（不真正派发）：验证 <ref:NAME> 解析与项目技能/插件白名单生效
    pub fn preview_prompt(&self, task_id: &str) -> Result<Value, String> {
        let pre = {
            let c = self.db.lock().unwrap();
            self.preflight(&c, task_id)?
        };
        let c = self.db.lock().unwrap();
        let (_, prompt, dev) = self.build_context(&c, &pre, 1, "preview")?;
        Ok(json!({"prompt": prompt, "dev": dev}))
    }

    pub fn dispatch(&self, task_id: &str) -> Result<String, String> {
        let (bin, mut extra_args) = self.codex_launch();
        let (
            pre,
            attempt,
            run_id,
            wt,
            branch,
            thread_prompt,
            dev_instructions,
            _pack_id,
            _eff_model,
        ) = {
            let c = self.db.lock().unwrap();
            let pre = self.preflight(&c, task_id)?;
            let attempt: i64 = c
                .query_row(
                    "SELECT COALESCE(MAX(attempt),0)+1 FROM task_runs WHERE task_id=?",
                    params![task_id],
                    |r| r.get(0),
                )
                .unwrap_or(1);
            let run_id = new_id("run");
            let proj = &pre["project"];
            let task = &pre["task"];
            let role = &pre["role"];
            // 模型解析：任务指定 > 按模板历史绩效路由 > 全局 codex 参数
            let mut eff_model = task["model_override"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_string();
            let tpl = task["template_id"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_string();
            if eff_model.is_empty() && !tpl.is_empty() {
                if let Some(best) = route_model_for_template(&c, &tpl) {
                    eff_model = best;
                }
            }
            if !eff_model.is_empty() {
                // 去掉参数里已有的 `-c model=...`，换成任务模型
                let mut cleaned: Vec<String> = Vec::new();
                let mut skip = false;
                for a in extra_args.iter() {
                    if skip {
                        skip = false;
                        continue;
                    }
                    if a == "-c" {
                        cleaned.push(a.clone());
                        continue;
                    }
                    if a.starts_with("model=") {
                        if cleaned.last().map(|x| x == "-c").unwrap_or(false) {
                            cleaned.pop();
                        }
                        continue;
                    }
                    cleaned.push(a.clone());
                }
                cleaned.push("-c".to_string());
                cleaned.push(format!("model={eff_model}"));
                extra_args = cleaned;
            }
            let repo = Path::new(proj["repo_path"].as_str().unwrap_or(""));
            let wt = db::data_dir()
                .join("worktrees")
                .join(short(task["project_id"].as_str().unwrap_or("p")))
                .join(short(task_id));
            // 分支名带任务号后 8 位：中文标题 slug 化后都是 task，不带任务号会跨任务撞名
            let tid = task_id.trim_start_matches("tsk_");
            let tail: String = tid
                .chars()
                .rev()
                .take(8)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let branch = format!(
                "codex/{}-{}-a{}",
                slugify(task["title"].as_str().unwrap_or("task")),
                tail,
                attempt
            );
            // 记录基线提交（diff 审阅用）：worktree 创建前仓库 HEAD
            let base_commit = git_out(Path::new(&repo), &["rev-parse", "HEAD"]).unwrap_or_default();
            // worktree：已存在则复用（同一任务重派），否则新建
            if !wt.join(".git").exists() {
                if let Some(parent) = wt.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let wt_s = wt.to_string_lossy().to_string();
                let add = std::process::Command::new("git")
                    .arg("-C")
                    .arg(repo)
                    .args(["worktree", "add", "-b", &branch, &wt_s])
                    .output();
                match add {
                    Ok(o) if o.status.success() => {}
                    Ok(o) => {
                        return Err(format!(
                            "创建 worktree 失败: {}",
                            String::from_utf8_lossy(&o.stderr).trim()
                        ))
                    }
                    Err(e) => return Err(format!("创建 worktree 失败: {e}")),
                }
            } else {
                // 复用已有 worktree：它还检出着上一次尝试的分支（比如 a1），
                // 不能只把新分支名写进运行记录——那会出现「记录写 a2、提交实际在 a1」，
                // 验收合并 a2 时报 not something we can merge。这里在同一个 worktree 里
                // 切出本次尝试的分支（继承上次的提交），保证记录与实际一致。
                let cur = std::process::Command::new("git")
                    .args([
                        "-C",
                        &wt.to_string_lossy(),
                        "rev-parse",
                        "--abbrev-ref",
                        "HEAD",
                    ])
                    .output()
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                    .unwrap_or_default();
                if cur != branch {
                    let co = std::process::Command::new("git")
                        .args(["-C", &wt.to_string_lossy(), "checkout", "-b", &branch])
                        .output();
                    if !co.map(|o| o.status.success()).unwrap_or(false) {
                        let _ = std::process::Command::new("git")
                            .args(["-C", &wt.to_string_lossy(), "checkout", &branch])
                            .output();
                    }
                }
            }
            // 上下文包
            let (pack_id, prompt, dev) = self.build_context(&c, &pre, attempt, &branch)?;
            db::event(
                &c,
                Some(task_id),
                Some(&run_id),
                "dispatch",
                "system",
                json!({"attempt": attempt, "branch": branch, "worktree": wt.to_string_lossy(), "role": role["name"]}),
            );
            c.execute(
                "INSERT INTO task_runs(id,task_id,attempt,engine,worktree,branch,status,started_at,context_pack_id,provider,owner_pid,base_commit,model) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
                params![run_id, task_id, attempt, "app-server", wt.to_string_lossy().to_string(), branch, "starting", now(), pack_id, "codex", std::process::id() as i64, base_commit, eff_model],
            ).map_err(|e| format!("写入 run 失败: {e}"))?;
            c.execute("UPDATE tasks SET status='running', started_at=?, updated_at=?, blocker_reason=NULL WHERE id=?", params![now(), now(), task_id]).ok();
            (
                pre, attempt, run_id, wt, branch, prompt, dev, pack_id, eff_model,
            )
        };
        emit(
            &self.app,
            json!({"type":"dispatch","task_id":task_id,"run_id":run_id,"attempt":attempt}),
        );

        let eng = self.clone();
        let run_id2 = run_id.clone();
        let task_id2 = task_id.to_string();
        std::thread::spawn(move || {
            let db = eng.db.clone();
            let (tx, rx) = mpsc::channel::<Signal>();
            let session = match codex::spawn(codex::SpawnArgs {
                run_id: run_id2.clone(),
                task_id: task_id2.clone(),
                db: db.clone(),
                app: eng.app.clone(),
                signal_tx: tx,
                bin: bin.clone(),
                extra_args: extra_args.clone(),
            }) {
                Ok(s) => s,
                Err(e) => {
                    eng.finish_run(
                        &task_id2,
                        &run_id2,
                        None,
                        "failed",
                        Some(&format!("启动引擎失败: {e}")),
                        &pre,
                        &wt,
                        false,
                    );
                    return;
                }
            };
            eng.sessions
                .lock()
                .unwrap()
                .insert(run_id2.clone(), session.clone());
            let session_for_fail = session.clone();
            let r = (|| -> Result<(), String> {
                session_for_fail.handshake()?;
                let role = &pre["role"];
                let mut params = json!({
                    "cwd": wt.to_string_lossy(),
                    "approvalPolicy": role["approval_policy"].as_str().unwrap_or("on-request"),
                    "sandbox": role["sandbox"].as_str().unwrap_or("workspace-write"),
                    "ephemeral": false,
                    "serviceName": "flowlens_codex",
                    "developerInstructions": dev_instructions,
                });
                if let Some(m) = role["model"].as_str() {
                    if !m.is_empty() {
                        params["model"] = json!(m);
                    }
                }
                let tid = session_for_fail.start_thread(params)?;
                {
                    let c = db.lock().unwrap();
                    let _ = c.execute(
                        "UPDATE task_runs SET thread_id=?, status='running' WHERE id=?",
                        params![tid, run_id2],
                    );
                    db::event(
                        &c,
                        Some(&task_id2),
                        Some(&run_id2),
                        "thread",
                        "system",
                        json!({"thread_id": tid}),
                    );
                }
                session_for_fail.start_turn(&thread_prompt)?;
                emit(
                    &eng.app,
                    json!({"type":"running","task_id":task_id2,"run_id":run_id2}),
                );
                let timeout = Duration::from_secs(2700);
                match rx.recv_timeout(timeout) {
                    Ok(Signal::TurnDone(snapshot)) => {
                        let tstatus = snapshot
                            .pointer("/turn/status")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let err = snapshot
                            .pointer("/turn/error")
                            .cloned()
                            .unwrap_or(Value::Null);
                        let final_text = snapshot
                            .get("final_text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        if tstatus == "completed" {
                            eng.drive_to_done(
                                &session_for_fail,
                                &rx,
                                &task_id2,
                                &run_id2,
                                final_text,
                                &pre,
                                &wt,
                                &branch,
                            );
                        } else if tstatus == "interrupted" {
                            drop(session_for_fail);
                            eng.write_handoff(&task_id2, &run_id2, &final_text, &wt, Value::Null);
                            eng.finish_run(
                                &task_id2,
                                &run_id2,
                                None,
                                "interrupted",
                                Some("运行被人工中断"),
                                &pre,
                                &wt,
                                false,
                            );
                        } else {
                            let reason = format!(
                                "turn {}: {}",
                                if tstatus.is_empty() {
                                    "failed"
                                } else {
                                    &tstatus
                                },
                                trim_text(&err.to_string(), 300)
                            );
                            drop(session_for_fail);
                            eng.write_handoff(&task_id2, &run_id2, &final_text, &wt, Value::Null);
                            eng.finish_run(
                                &task_id2,
                                &run_id2,
                                None,
                                "failed",
                                Some(&reason),
                                &pre,
                                &wt,
                                false,
                            );
                        }
                        Ok(())
                    }
                    Ok(Signal::Broken(why)) => {
                        drop(session_for_fail);
                        eng.write_handoff(&task_id2, &run_id2, "", &wt, Value::Null);
                        eng.finish_run(
                            &task_id2,
                            &run_id2,
                            None,
                            "failed",
                            Some(&why),
                            &pre,
                            &wt,
                            false,
                        );
                        Ok(())
                    }
                    Err(_) => {
                        let _ = session_for_fail.interrupt();
                        drop(session_for_fail);
                        eng.write_handoff(&task_id2, &run_id2, "", &wt, Value::Null);
                        eng.finish_run(
                            &task_id2,
                            &run_id2,
                            None,
                            "failed",
                            Some("运行超时（45 分钟）"),
                            &pre,
                            &wt,
                            false,
                        );
                        Ok(())
                    }
                }
            })();
            if let Err(e) = r {
                eng.finish_run(
                    &task_id2,
                    &run_id2,
                    None,
                    "failed",
                    Some(&e),
                    &pre,
                    &wt,
                    false,
                );
            }
            session.kill();
            eng.sessions.lock().unwrap().remove(&run_id2);
            emit(
                &eng.app,
                json!({"type":"run_finished","task_id":task_id2,"run_id":run_id2}),
            );
        });
        Ok(run_id)
    }

    fn build_context(
        &self,
        c: &Connection,
        pre: &Value,
        attempt: i64,
        branch: &str,
    ) -> Result<(String, String, String), String> {
        let task = &pre["task"];
        let proj = &pre["project"];
        let role = &pre["role"];
        let pid = task["project_id"].as_str().unwrap_or("");
        let budget = task["budget_tokens"]
            .as_i64()
            .unwrap_or(6000)
            .clamp(1500, 30000) as usize;

        let mut mem_lines = Vec::new();
        let mut mem_ids = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT id,kind,title,content FROM memories WHERE status='active' AND (scope='project' AND scope_id=?1 OR scope='global') ORDER BY pinned DESC, use_count DESC, updated_at DESC LIMIT 24") {
            if let Ok(rows) = st.query_map(params![pid], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), db::row_str(r,3)))) {
                for (id, kind, title, content) in rows.flatten() {
                    mem_ids.push(id);
                    mem_lines.push(format!("- [{}] {}：{}", kind, title, trim_text(&content, 260)));
                }
            }
        }
        // 上一次交接
        let mut prev_line = String::new();
        if attempt > 1 {
            if let Ok((summary, tests)) = c.query_row(
                "SELECT summary_md, tests_json FROM handoffs h JOIN task_runs r ON r.id=h.run_id WHERE h.task_id=? ORDER BY h.created_at DESC LIMIT 1",
                params![task["id"].as_str().unwrap_or("")],
                |r| Ok((db::row_str(r, 0), db::row_str(r, 1))),
            ) {
                prev_line = format!("\n## 上一次尝试的交接\n结论摘要：{}\n验证：{}\n", trim_text(&summary, 900), trim_text(&tests, 300));
            }
        }
        let acceptance: Vec<String> = task["acceptance"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|x| x.as_str().unwrap_or("").to_string())
                    .collect()
            })
            .unwrap_or_default();
        let acc = if acceptance.is_empty() {
            "- （任务未列验收标准，请按简报完成并说明）".to_string()
        } else {
            acceptance
                .iter()
                .map(|x| format!("- [ ] {x}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let proj_test = proj["test_cmd"].as_str().unwrap_or("").to_string();
        let task_verify = task["verify_cmd"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        let verify: String = task_verify.clone().unwrap_or_else(|| proj_test.clone());
        let mut prompt = format!(
            "# 任务：{}\n\n## 简报\n{}\n\n## 验收标准\n{}\n\n## 执行环境\n- 当前工作目录是你的独立 git worktree（分支 {branch}）。只允许修改这里的文件，禁止 git push、禁止改其他仓库。\n- 验证命令：{}\n\n## 项目：{}\n{}\n",
            task["title"].as_str().unwrap_or(""),
            task["spec_md"].as_str().filter(|s| !s.is_empty()).unwrap_or("（无额外简报，按标题与验收标准完成）"),
            acc,
            if verify.is_empty() { "（未指定，完成后请自行做合理自检）" } else { verify.as_str() },
            proj["name"].as_str().unwrap_or(""),
            if proj["conventions_md"].as_str().unwrap_or("").is_empty() { String::new() } else { format!("项目规约：\n{}", proj["conventions_md"].as_str().unwrap_or("")) },
        );
        if !mem_lines.is_empty() {
            prompt.push_str("\n## 长期记忆（项目，已审校）\n");
            prompt.push_str(&mem_lines.join("\n"));
            prompt.push('\n');
        }
        prompt.push_str(&prev_line);
        prompt.push_str("\n## 交付要求\n1. 完成后自检验收标准。\n2. 不要执行 git push 或修改主工作区。\n3. 最后一条消息用中文给出：改了什么 / 动了哪些文件 / 验证结果（命令与退出码）/ 未解决或待确认的问题。\n");
        let wl_sk = proj["allowed_skills"].as_str().unwrap_or("");
        let wl_pl = proj["allowed_plugins"].as_str().unwrap_or("");
        if !wl_sk.is_empty() || !wl_pl.is_empty() {
            prompt.push_str("\n## 技能与插件白名单\n");
            if !wl_sk.is_empty() {
                prompt.push_str(&format!(
                    "- 只允许使用这些技能：{wl_sk}；白名单之外的技能一律不要加载或调用（即使本机已安装）。\n"
                ));
            }
            if !wl_pl.is_empty() {
                prompt.push_str(&format!(
                    "- 只允许使用这些插件：{wl_pl}；白名单之外的插件一律不要加载或调用。\n"
                ));
            }
        }

        // token 预算截断：按段裁剪总长
        let max_chars = budget * 2;
        if prompt.chars().count() > max_chars {
            prompt = format!(
                "{}\n…（上下文超出预算，已截断）",
                prompt.chars().take(max_chars).collect::<String>()
            );
        }
        // <ref:NAME> 只在这里解析成真实值送进模型；库里的任务书/上下文包保持引用形态
        let prompt = resolve_refs(&prompt);
        let token_est = approx_tokens(&prompt);
        let dev = format!(
            "{}\n\n## 角色职责\n{}",
            role["rules_md"].as_str().unwrap_or(""),
            role["mission"].as_str().unwrap_or("")
        );
        let pack_id = new_id("ctx");
        {
            let _ = c.execute(
                "INSERT INTO context_packs(id,task_id,version,sections_json,memory_ids_json,token_est,created_at) VALUES(?,?,?,?,?,?,?)",
                params![pack_id, task["id"].as_str().unwrap_or(""), attempt, json!({"role": role["name"], "prompt_chars": prompt.chars().count(), "memories": mem_lines.len(), "had_prev_handoff": attempt > 1}).to_string(), json!(mem_ids).to_string(), token_est, now()],
            );
            for id in &mem_ids {
                let _ = c.execute(
                    "UPDATE memories SET use_count=use_count+1, last_used_at=? WHERE id=?",
                    params![now(), id],
                );
            }
        }
        Ok((pack_id, prompt, dev))
    }

    /// 把 worktree 里的改动全部提交到当前分支；没有改动返回 Ok(false)
    fn commit_worktree(wt: &Path, msg: &str) -> Result<bool, String> {
        let dirty = git_out(wt, &["status", "--porcelain"])
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if !dirty {
            return Ok(false);
        }
        let add = std::process::Command::new("git")
            .arg("-C")
            .arg(wt)
            .args(["add", "-A"])
            .output()
            .map_err(|e| format!("调用 git add 失败: {e}"))?;
        if !add.status.success() {
            return Err(format!(
                "git add 失败: {}",
                String::from_utf8_lossy(&add.stderr)
                    .lines()
                    .next()
                    .unwrap_or("")
            ));
        }
        let out = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=FlowLens Codex",
                "-c",
                "user.email=flowlens@localhost",
                "-C",
            ])
            .arg(wt)
            .args(["commit", "-m", msg])
            .output()
            .map_err(|e| format!("调用 git commit 失败: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "git commit 失败: {}",
                String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .next()
                    .unwrap_or("")
            ));
        }
        Ok(true)
    }

    fn write_handoff(
        &self,
        task_id: &str,
        run_id: &str,
        final_text: &str,
        wt: &Path,
        verify: Value,
    ) -> String {
        let c = self.db.lock().unwrap();
        let project_id: String = c
            .query_row(
                "SELECT project_id FROM tasks WHERE id=?",
                params![task_id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let base: String = c
            .query_row(
                "SELECT COALESCE(base_commit,'') FROM task_runs WHERE id=?",
                params![run_id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let head = git_out(wt, &["rev-parse", "HEAD"])
            .unwrap_or_default()
            .trim()
            .to_string();
        let num_args: Vec<&str> = if base.is_empty() {
            vec!["diff", "--numstat", "HEAD"]
        } else {
            vec!["diff", "--numstat", &base, "HEAD"]
        };
        let mut stat_files: Vec<Value> = Vec::new();
        let mut added_total: i64 = 0;
        let mut deleted_total: i64 = 0;
        if let Some(out) = git_out(wt, &num_args) {
            for line in out.lines() {
                let mut it = line.split('\t');
                let a = it.next().unwrap_or("").trim().to_string();
                let d = it.next().unwrap_or("").trim().to_string();
                let path = it.next().unwrap_or("").trim().to_string();
                if path.is_empty() {
                    continue;
                }
                let added = a.parse::<i64>().unwrap_or(0);
                let deleted = d.parse::<i64>().unwrap_or(0);
                added_total += added;
                deleted_total += deleted;
                stat_files.push(json!({"path": path, "added": added, "deleted": deleted}));
            }
        }
        let patch_args: Vec<&str> = if base.is_empty() {
            vec!["diff", "--no-color", "--unified=3", "HEAD"]
        } else {
            vec!["diff", "--no-color", "--unified=3", &base, "HEAD"]
        };
        let patch_full = git_out(wt, &patch_args).unwrap_or_default();
        let patch: String = patch_full.chars().take(200_000).collect();
        let mut files: Vec<String> = stat_files
            .iter()
            .filter_map(|f| f["path"].as_str().map(|x| x.to_string()))
            .collect();
        if files.is_empty() {
            files = git_out(wt, &["status", "--porcelain"])
                .map(|s| {
                    s.lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .map(|l| l.get(3..).unwrap_or(&l).trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
        }
        let diff_meta = json!({"base": base, "head": head, "files": stat_files, "added": added_total, "deleted": deleted_total, "patch": patch, "truncated": patch_full.chars().count() > 200_000});
        if !patch.is_empty() || !stat_files.is_empty() {
            let _ = c.execute(
                "INSERT INTO artifacts(id,project_id,task_id,run_id,kind,title,path_or_url,meta_json,created_at) VALUES(?,?,?,?,?,?,?,?,?)",
                params![new_id("art"), project_id, task_id, run_id, "diff", "变更 diff", format!("run:{run_id}"), diff_meta.to_string(), now()],
            );
        }
        let hid = new_id("hnd");
        let tokens: i64 = c
            .query_row(
                "SELECT COALESCE(tokens_in,0)+COALESCE(tokens_out,0) FROM task_runs WHERE id=?",
                params![run_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let _ = c.execute(
            "INSERT INTO handoffs(id,task_id,run_id,files_json,tests_json,summary_md,context_tokens,created_at) VALUES(?,?,?,?,?,?,?,?)",
            params![hid, task_id, run_id, json!(files).to_string(), verify.to_string(), trim_text(final_text, 8000), tokens, now()],
        );
        db::event(
            &c,
            Some(task_id),
            Some(run_id),
            "handoff",
            "system",
            json!({"id": hid, "files": files.len(), "summary_chars": final_text.chars().count(), "diff_files": stat_files.len(), "added": added_total, "deleted": deleted_total}),
        );
        // 记忆自动抽取：① 标签行（约定/规则/坑/…）② 无标签时按关键词行兜底 ③ 验证失败的首条报错
        // 一律写成 candidate（待审校），去重靠 key=auto:<hash>，不覆盖手写记忆
        for (kind, content) in pick_memory_lines(final_text, &verify) {
            let key = format!("auto:{}", short_hash(&content));
            let exists: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM memories WHERE key=? AND scope_id=?",
                    params![key, project_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if exists > 0 {
                continue;
            }
            let title: String =
                format!("自动记忆：{}", content.chars().take(30).collect::<String>());
            let conf: f64 = if kind == "pitfall" { 0.55 } else { 0.5 };
            let _ = c.execute(
                "INSERT INTO memories(id,scope,scope_id,kind,key,title,content,status,confidence,evidence_json,source_run_id,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)",
                params![new_id("mem"), "project", project_id, kind, key, title, content, "candidate", conf, json!([{"kind":"handoff","task_id":task_id,"run_id":run_id}]).to_string(), run_id, now(), now()],
            );
        }
        hid
    }

    /// 验证不通过时，把失败输出回灌给同一个 agent 会话让它自己修，最多 3 轮；都不行才算失败
    #[allow(clippy::too_many_arguments)]
    fn drive_to_done(
        &self,
        session: &codex::CodexSession,
        rx: &mpsc::Receiver<Signal>,
        task_id: &str,
        run_id: &str,
        mut final_text: String,
        pre: &Value,
        wt: &Path,
        branch: &str,
    ) {
        const MAX_FIX_ROUNDS: u32 = 3;
        let mut verify = self.verify_once(task_id, run_id, pre, wt);
        let mut rounds: u32 = 0;
        while !verify["ok"].as_bool().unwrap_or(false) && rounds < MAX_FIX_ROUNDS {
            rounds += 1;
            let out = trim_text(verify["output"].as_str().unwrap_or("").trim(), 1500);
            {
                let c = self.db.lock().unwrap();
                db::event(
                    &c,
                    Some(task_id),
                    Some(run_id),
                    "self_fix",
                    "system",
                    json!({"round": rounds, "max": MAX_FIX_ROUNDS, "exit": verify["exit"], "cmd": verify["cmd"]}),
                );
            }
            emit(
                &self.app,
                json!({"type":"self_fix","task_id":task_id,"run_id":run_id,"round":rounds,"max":MAX_FIX_ROUNDS}),
            );
            let msg = format!(
                "验证命令未通过，系统会自动重跑验证（第 {rounds}/{MAX_FIX_ROUNDS} 轮自修）。\n命令：{}\n退出码：{}\n输出：\n{}\n请在本工作区自己定位并修复问题，改完直接结束本轮；只解释原因不改代码视为失败。",
                verify["cmd"].as_str().unwrap_or(""),
                verify["exit"],
                out
            );
            if let Err(e) = session.start_turn(&msg) {
                self.complete_turn(
                    task_id,
                    run_id,
                    &final_text,
                    pre,
                    wt,
                    branch,
                    verify,
                    rounds,
                );
                let _ = e;
                return;
            }
            match rx.recv_timeout(Duration::from_secs(2700)) {
                Ok(Signal::TurnDone(snap)) => {
                    let tstatus = snap
                        .pointer("/turn/status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let err = snap.pointer("/turn/error").cloned().unwrap_or(Value::Null);
                    if let Some(t) = snap.get("final_text").and_then(|v| v.as_str()) {
                        if !t.is_empty() {
                            final_text = t.to_string();
                        }
                    }
                    if tstatus == "completed" {
                        verify = self.verify_once(task_id, run_id, pre, wt);
                        continue;
                    }
                    let reason = if tstatus == "interrupted" {
                        "运行被人工中断".to_string()
                    } else {
                        format!(
                            "自修轮次 turn {}: {}",
                            if tstatus.is_empty() {
                                "failed"
                            } else {
                                &tstatus
                            },
                            trim_text(&err.to_string(), 300)
                        )
                    };
                    self.write_handoff(task_id, run_id, &final_text, wt, verify.clone());
                    self.finish_run(
                        task_id,
                        run_id,
                        None,
                        if tstatus == "interrupted" {
                            "interrupted"
                        } else {
                            "failed"
                        },
                        Some(&reason),
                        pre,
                        wt,
                        false,
                    );
                    return;
                }
                Ok(Signal::Broken(why)) => {
                    self.write_handoff(task_id, run_id, &final_text, wt, verify.clone());
                    self.finish_run(task_id, run_id, None, "failed", Some(&why), pre, wt, false);
                    return;
                }
                Err(_) => {
                    let _ = session.interrupt();
                    self.write_handoff(task_id, run_id, &final_text, wt, verify.clone());
                    self.finish_run(
                        task_id,
                        run_id,
                        None,
                        "failed",
                        Some("自修轮次运行超时（45 分钟）"),
                        pre,
                        wt,
                        false,
                    );
                    return;
                }
            }
        }
        self.complete_turn(
            task_id,
            run_id,
            &final_text,
            pre,
            wt,
            branch,
            verify,
            rounds,
        );
    }

    /// 跑一次验证命令并落 verify 事件，返回 {cmd,exit,ok,output}
    fn verify_once(&self, task_id: &str, run_id: &str, pre: &Value, wt: &Path) -> Value {
        let verify_cmd = pre["task"]["verify_cmd"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .or_else(|| {
                pre["project"]["test_cmd"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            });
        {
            let c = self.db.lock().unwrap();
            let _ = c.execute(
                "UPDATE task_runs SET status='verifying' WHERE id=?",
                params![run_id],
            );
            db::event(
                &c,
                Some(task_id),
                Some(run_id),
                "verify_start",
                "system",
                json!({"cmd": verify_cmd}),
            );
        }
        emit(
            &self.app,
            json!({"type":"verifying","task_id":task_id,"run_id":run_id,"cmd":verify_cmd}),
        );
        let verify_result = match &verify_cmd {
            Some(cmd) => {
                let (code, out) = sh_capture(cmd, wt, Duration::from_secs(300));
                json!({"cmd": cmd, "exit": code, "ok": code == 0, "output": trim_text(&out, 1200)})
            }
            None => json!({"cmd": Value::Null, "exit": 0, "ok": true, "output": "未指定验证命令"}),
        };
        {
            let c = self.db.lock().unwrap();
            db::event(
                &c,
                Some(task_id),
                Some(run_id),
                "verify",
                "system",
                verify_result.clone(),
            );
        }
        verify_result
    }

    #[allow(clippy::too_many_arguments)]
    fn complete_turn(
        &self,
        task_id: &str,
        run_id: &str,
        final_text: &str,
        pre: &Value,
        wt: &Path,
        branch: &str,
        verify_result: Value,
        fix_rounds: u32,
    ) {
        self.write_handoff(task_id, run_id, final_text, wt, verify_result.clone());
        // 把 worktree 里的改动提交到任务分支：不提交的话改动只是工作区里的未提交文件，
        // 验收合并分支会合个空，worktree 一清就全丢了。
        let title = pre["task"]["title"].as_str().unwrap_or("");
        let commit_msg = format!("任务 {task_id}：{title}");
        let commit_res = Self::commit_worktree(wt, &commit_msg);
        if let Err(e) = &commit_res {
            if let Ok(c) = self.db.lock() {
                db::event(
                    &c,
                    Some(task_id),
                    Some(run_id),
                    "commit_failed",
                    "system",
                    json!({"error": e}),
                );
            }
        }
        let ok = verify_result["ok"].as_bool().unwrap_or(false);
        if let Err(e) = &commit_res {
            self.finish_run(
                task_id,
                run_id,
                Some(&json!({"verify": verify_result, "branch": branch, "error": e}).to_string()),
                "failed",
                Some("提交改动失败"),
                pre,
                wt,
                false,
            );
        } else if ok {
            self.finish_run(
                task_id,
                run_id,
                Some(&json!({"verify": verify_result, "branch": branch}).to_string()),
                "succeeded",
                Some("turn completed"),
                pre,
                wt,
                true,
            );
        } else {
            let mut reason = verification_failure_reason(
                &verify_result["exit"],
                verify_result["cmd"].as_str().unwrap_or(""),
                verify_result["output"].as_str().unwrap_or(""),
            );
            if fix_rounds > 0 {
                reason.push_str(&format!("；已自动自修 {fix_rounds} 轮仍未通过"));
            }
            self.finish_run(
                task_id,
                run_id,
                None,
                "failed",
                Some(&reason),
                pre,
                wt,
                false,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_run(
        &self,
        task_id: &str,
        run_id: &str,
        _verify: Option<&str>,
        run_status: &str,
        reason: Option<&str>,
        _pre: &Value,
        _wt: &Path,
        to_review: bool,
    ) {
        let (project_id, new_task_status, blocker) = {
            let c = self.db.lock().unwrap();
            let pid: String = c
                .query_row(
                    "SELECT project_id FROM tasks WHERE id=?",
                    params![task_id],
                    |r| r.get(0),
                )
                .unwrap_or_default();
            let _ = c.execute(
                "UPDATE task_runs SET status=?, ended_at=?, exit_reason=? WHERE id=?",
                params![run_status, now(), reason, run_id],
            );
            Self::expire_pending_approvals(&c, run_id);
            let (st, blk) = if to_review {
                ("review", None)
            } else {
                ("blocked", reason)
            };
            let _ = c.execute(
                "UPDATE tasks SET status=?, blocker_reason=?, updated_at=? WHERE id=?",
                params![st, blk, now(), task_id],
            );
            db::event(
                &c,
                Some(task_id),
                Some(run_id),
                "run_end",
                "system",
                json!({"status": run_status, "reason": reason, "task_status": st}),
            );
            if st == "blocked" {
                fire_webhook(
                    &self.db,
                    "task_blocked",
                    Some(task_id),
                    &format!("任务阻塞：{}", reason.as_deref().unwrap_or("未知原因")),
                );
            }
            db::audit(
                &c,
                "system",
                "run_end",
                run_id,
                json!({"task_id": task_id, "status": run_status, "reason": reason}),
            );
            (pid, st, blk)
        };
        emit(
            &self.app,
            json!({"type":"task_status","task_id":task_id,"status":new_task_status,"blocker_reason":blocker,"run_id":run_id,"run_status":run_status}),
        );
        if to_review {
            let auto_review = {
                let c = self.db.lock().unwrap();
                get_setting_raw(&c, "auto_pre_review")
                    .map(|v| v == "true")
                    .unwrap_or(false)
            };
            if auto_review {
                let eng = self.clone();
                let tid = task_id.to_string();
                std::thread::spawn(move || {
                    let _ = eng.pre_review(&tid);
                });
            }
            self.maybe_auto_dispatch(&project_id);
        }
    }

    fn maybe_auto_dispatch(&self, _project_id: &str) {
        let auto = {
            let c = self.db.lock().unwrap();
            get_setting(&c, "auto_dispatch")
                .map(|s| s == "true")
                .unwrap_or(false)
        };
        if !auto {
            return;
        }
        // 跨项目挑候选：有并发额度时两个项目各跑一个，额度满或冲突的自动跳过
        let candidates: Vec<String> = {
            let c = self.db.lock().unwrap();
            let mut st = match c.prepare(
                "SELECT t.id FROM tasks t JOIN projects p ON p.id=t.project_id WHERE t.status IN ('ready','todo') AND t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY CASE t.status WHEN 'ready' THEN 0 ELSE 1 END, t.sort ASC, t.created_at ASC",
            ) {
                Ok(s) => s,
                Err(_) => return,
            };
            st.query_map([], |r| r.get::<_, String>(0))
                .ok()
                .map(|it| it.flatten().collect())
                .unwrap_or_default()
        };
        if candidates.is_empty() {
            return;
        }
        let eng = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(800));
            for id in candidates {
                match eng.dispatch(&id) {
                    Ok(_) => {}
                    Err(e) => {
                        // 并发额度满 / 共仓冲突：静默跳过，已记录在任务状态里，不当异常刷事件
                        if e.contains("并发上限")
                            || e.contains("文件集会冲突")
                            || e.contains("预算")
                        {
                            continue;
                        }
                        if let Ok(c) = eng.db.lock() {
                            db::event(
                                &c,
                                Some(&id),
                                None,
                                "auto_dispatch_skip",
                                "system",
                                json!({"reason": e}),
                            );
                        }
                    }
                }
            }
        });
    }

    // ---------- 人工操作 ----------

    pub fn interrupt(&self, run_id: &str) -> Result<(), String> {
        let sess = self.sessions.lock().unwrap().get(run_id).cloned();
        if let Some(s) = sess {
            s.interrupt()?;
            if let Ok(c) = self.db.lock() {
                db::audit(&c, "human", "interrupt_run", run_id, json!({}));
            }
            return Ok(());
        }
        // 跨进程中断（比如界面在跑、命令行来中断，或反过来源码）：本进程没有会话，
        // 直接给该运行的引擎子进程发 SIGTERM，由拥有它的进程把这次运行收尾。
        let pid: Option<i64> = self
            .db
            .lock()
            .ok()
            .and_then(|c| {
                c.query_row(
                    "SELECT pid FROM task_runs WHERE id=? AND status IN ('starting','running','waiting_approval','verifying')",
                    params![run_id],
                    |r| r.get::<_, Option<i64>>(0),
                )
                .ok()
                .flatten()
            });
        let pid = pid.ok_or("找不到运行中的会话（可能已结束）")?;
        if !Self::pid_alive(pid) {
            return Err("找不到运行中的会话（可能已结束）".into());
        }
        // Unix 发 SIGTERM；Windows 用 taskkill 结束引擎子进程（同样由拥有它的进程收尾）
        let ok = {
            #[cfg(unix)]
            {
                std::process::Command::new("kill")
                    .arg("-TERM")
                    .arg(pid.to_string())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            }
            #[cfg(windows)]
            {
                std::process::Command::new("taskkill")
                    .args(["/PID", &pid.to_string()])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
            }
            #[cfg(not(any(unix, windows)))]
            {
                false
            }
        };
        if !ok {
            return Err(format!("给引擎进程 {pid} 发送中断信号失败"));
        }
        if let Ok(c) = self.db.lock() {
            db::audit(
                &c,
                "human",
                "interrupt_run",
                run_id,
                json!({"pid": pid, "via": "signal"}),
            );
        }
        Ok(())
    }

    pub fn approve(&self, approval_id: &str, decision: &str) -> Result<(), String> {
        if !["accept", "acceptForSession", "decline", "cancel"].contains(&decision) {
            return Err("非法审批决定".into());
        }
        let run_id: String = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT run_id FROM approvals WHERE id=? AND status='pending'",
                params![approval_id],
                |r| r.get(0),
            )
            .map_err(|_| "审批不存在或已处理".to_string())?
        };
        let s = self
            .sessions
            .lock()
            .unwrap()
            .get(&run_id)
            .cloned()
            .ok_or("该运行不在当前进程里执行（由界面或另一个命令行派发），无法转发审批；请在发起它的窗口里审批，或在命令行用 run-auto 自动审批")?;
        s.respond_approval(approval_id, decision)
    }

    /// J1：回答 Agent 的交互式提问（kind=question），把答案 JSON 回传给 Codex
    pub fn answer_question(&self, approval_id: &str, answers: &Value) -> Result<(), String> {
        let run_id: String = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT run_id FROM approvals WHERE id=? AND status='pending' AND kind='question'",
                params![approval_id],
                |r| r.get(0),
            )
            .map_err(|_| "提问不存在或已回答".to_string())?
        };
        let s = self
            .sessions
            .lock()
            .unwrap()
            .get(&run_id)
            .cloned()
            .ok_or("该运行不在当前进程里执行，无法回答")?;
        s.respond_approval(approval_id, &answers.to_string())
    }

    /// 找到该任务最近一次成功运行的分支与 worktree（用于验收通过后合并分支）；
    /// 返回 (仓库路径, 默认分支, worktree 路径, 分支名)
    fn run_branch_for_merge(
        &self,
        c: &Connection,
        task_id: &str,
    ) -> Option<(String, String, String, String)> {
        let (repo, def): (String, String) = c
            .query_row(
                "SELECT p.repo_path, p.default_branch FROM tasks t JOIN projects p ON p.id=t.project_id WHERE t.id=? AND t.deleted_at IS NULL",
                params![task_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()?;
        let (wt, branch): (String, String) = c
            .query_row(
                "SELECT COALESCE(worktree,''), branch FROM task_runs WHERE task_id=? AND status='succeeded' AND branch IS NOT NULL AND branch != '' ORDER BY attempt DESC LIMIT 1",
                params![task_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()?;
        let def = if def.trim().is_empty() {
            "main".to_string()
        } else {
            def
        };
        // 记录里的分支名可能和 worktree 实际检出的分支不一致（旧版本重派时出现过）：
        // 分支不存在就退回读 worktree 当前分支，避免验收时合并一个不存在的分支名。
        let mut branch = branch;
        let exists = std::process::Command::new("git")
            .args(["-C", &repo, "rev-parse", "--verify", "--quiet"])
            .arg(format!("refs/heads/{branch}"))
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !exists && !wt.is_empty() {
            if let Some(b) = git_out(
                std::path::Path::new(&wt),
                &["rev-parse", "--abbrev-ref", "HEAD"],
            ) {
                let b = b.trim().to_string();
                if !b.is_empty() && b != "HEAD" {
                    branch = b;
                }
            }
        }
        Some((repo, def, wt, branch))
    }

    pub fn review_task(&self, task_id: &str, pass: bool, note: &str) -> Result<(), String> {
        self.review_task_force(task_id, pass, note, false)
    }

    /// 验收。force=true 时若任务分支与默认分支合并冲突，跳过合并直接通过（分支保留，可稍后手动合并）。
    pub fn review_task_force(
        &self,
        task_id: &str,
        pass: bool,
        note: &str,
        force: bool,
    ) -> Result<(), String> {
        let c = self.db.lock().unwrap();
        let status: String = c
            .query_row(
                "SELECT status FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![task_id],
                |r| r.get(0),
            )
            .map_err(|_| "任务不存在".to_string())?;
        if status != "review" {
            return Err(format!("当前状态为 {status}，只有 review 状态可验收"));
        }
        if pass && !force {
            let verdict: String = c
                .query_row(
                    "SELECT COALESCE(ai_verdict,'') FROM tasks WHERE id=?",
                    params![task_id],
                    |r| r.get(0),
                )
                .unwrap_or_default();
            if verdict == "fail" {
                return Err("AI 预审结论为 fail，修正后重跑预审，或使用强制验收".into());
            }
        }
        if pass {
            // 验收通过时把任务分支合回项目默认分支：否则成果只留在 codex/xxx 分支上，
            // 用户以为做完了、主仓库里却什么都没变。
            let mut kept_branch: Option<String> = None;
            if let Some((repo, cur_branch, wt, branch)) = self.run_branch_for_merge(&c, task_id) {
                let cur = git_out(
                    std::path::Path::new(&repo),
                    &["rev-parse", "--abbrev-ref", "HEAD"],
                )
                .unwrap_or_default();
                if cur != cur_branch {
                    return Err(format!(
                        "项目仓库当前分支是 {cur}，不是默认分支 {cur_branch}；请切回 {cur_branch} 后再验收，任务保持 review"
                    ));
                }
                let out = std::process::Command::new("git")
                    .args([
                        "-c",
                        "user.name=FlowLens Codex",
                        "-c",
                        "user.email=flowlens@localhost",
                        "-C",
                        &repo,
                        "merge",
                        "--no-ff",
                        "-m",
                        &format!("验收通过：合并任务 {task_id}（{branch}）"),
                        &branch,
                    ])
                    .output()
                    .map_err(|e| format!("调用 git merge 失败: {e}"))?;
                if !out.status.success() {
                    let _ = std::process::Command::new("git")
                        .args(["-C", &repo, "merge", "--abort"])
                        .output();
                    let raw = format!(
                        "{}\n{}",
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    );
                    let mut files: Vec<String> = Vec::new();
                    for line in raw.lines() {
                        let line = line.trim();
                        if let Some(f) = line.strip_prefix("CONFLICT (content): Merge conflict in")
                        {
                            files.push(f.trim().to_string());
                        } else if let Some(f) = line.strip_prefix("CONFLICT (modify/delete):") {
                            files.push(
                                f.split(" deleted in")
                                    .next()
                                    .unwrap_or(f)
                                    .trim()
                                    .to_string(),
                            );
                        }
                    }
                    let head: String = raw
                        .lines()
                        .find(|l| l.trim_start().starts_with("CONFLICT"))
                        .or_else(|| raw.lines().find(|l| !l.trim().is_empty()))
                        .unwrap_or("未知错误")
                        .trim()
                        .to_string();
                    if force {
                        // 强制通过：不合入默认分支，分支保留供人工处理
                        kept_branch = Some(branch.clone());
                    } else {
                        let files_txt = if files.is_empty() {
                            String::new()
                        } else {
                            format!("，冲突文件：{}", files.join("、"))
                        };
                        return Err(format!(
                            "自动合并分支 {branch} 失败：{}（与默认分支 {cur_branch} 冲突{files_txt}）。已回滚合并，任务保持待验收——可点「强制通过（不合入分支）」保留分支稍后手动合并，或在仓库里解决冲突后重试。",
                            head
                        ));
                    }
                }
                if kept_branch.is_none() {
                    // 合并成功后清理 worktree 和已合并的分支，不留残留；
                    // 同任务历史尝试留下的分支也一起删（它们已随合并进入默认分支）
                    if !wt.is_empty() {
                        let _ = std::process::Command::new("git")
                            .args(["-C", &repo, "worktree", "remove", "--force", &wt])
                            .output();
                    }
                    let mut brs: Vec<String> = Vec::new();
                    if let Ok(mut st) = c.prepare(
                        "SELECT DISTINCT branch FROM task_runs WHERE task_id=? AND branch IS NOT NULL AND branch != ''",
                    ) {
                        if let Ok(it) = st.query_map(params![task_id], |r| r.get::<_, String>(0)) {
                            for b in it.flatten() {
                                brs.push(b);
                            }
                        }
                    }
                    if !brs.iter().any(|b| b == &branch) {
                        brs.push(branch.clone());
                    }
                    for b in brs {
                        let _ = std::process::Command::new("git")
                            .args(["-C", &repo, "branch", "-d", &b])
                            .output();
                    }
                }
            }
            c.execute("UPDATE tasks SET status='done', done_at=?, updated_at=?, blocker_reason=NULL WHERE id=?", params![now(), now(), task_id]).map_err(|e| e.to_string())?;
            let mut ev = json!({"note": note});
            if let Some(b) = &kept_branch {
                ev["force"] = json!(true);
                ev["branch_kept"] = json!(b);
            }
            db::event(&c, Some(task_id), None, "accepted", "human", ev.clone());
            fire_webhook(
                &self.db,
                "task_done",
                Some(task_id),
                &format!("任务通过验收：{task_id}"),
            );
            db::audit(
                &c,
                "human",
                if kept_branch.is_some() {
                    "task_accept_force"
                } else {
                    "task_accept"
                },
                task_id,
                ev,
            );
            create_review_memory(&c, task_id, true, note);
            unlock_dependents(&c, task_id);
        } else if note.trim().is_empty() {
            return Err("打回必须写原因".into());
        } else {
            c.execute(
                "UPDATE tasks SET status='blocked', blocker_reason=?, updated_at=? WHERE id=?",
                params![format!("验收未通过：{note}"), now(), task_id],
            )
            .map_err(|e| e.to_string())?;
            db::event(
                &c,
                Some(task_id),
                None,
                "rejected",
                "human",
                json!({"note": note}),
            );
            fire_webhook(
                &self.db,
                "task_blocked",
                Some(task_id),
                &format!("验收被打回：{note}"),
            );
            db::audit(&c, "human", "task_reject", task_id, json!({"note": note}));
            create_review_memory(&c, task_id, false, note);
        }
        let need_dispatch = c
            .query_row(
                "SELECT project_id FROM tasks WHERE id=?",
                params![task_id],
                |r| r.get::<_, String>(0),
            )
            .ok();
        drop(c);
        if let Some(pid) = need_dispatch {
            self.maybe_auto_dispatch(&pid);
        }
        Ok(())
    }

    pub fn cancel_task(&self, task_id: &str) -> Result<(), String> {
        let c = self.db.lock().unwrap();
        let status: String = c
            .query_row(
                "SELECT status FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![task_id],
                |r| r.get(0),
            )
            .map_err(|_| "任务不存在".to_string())?;
        if status == "running" {
            return Err("运行中的任务请先中断运行".into());
        }
        c.execute(
            "UPDATE tasks SET status='cancelled', updated_at=? WHERE id=?",
            params![now(), task_id],
        )
        .map_err(|e| e.to_string())?;
        let children: Vec<String> = {
            let mut st = c
                .prepare(
                    "SELECT id FROM tasks WHERE parent_id=? AND status NOT IN ('done','cancelled')",
                )
                .map_err(|e| e.to_string())?;
            let it = st
                .query_map(params![task_id], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let mut cancelled = vec![task_id.to_string()];
        for ch in children {
            let _ = c.execute(
                "UPDATE tasks SET status='cancelled', updated_at=? WHERE id=?",
                params![now(), ch],
            );
            cancelled.push(ch);
        }
        for cid in &cancelled {
            unlock_dependents(&c, cid);
        }
        db::event(&c, Some(task_id), None, "cancelled", "human", json!({}));
        db::audit(&c, "human", "task_cancel", task_id, json!({}));
        Ok(())
    }

    /// 归档任务：只有已完成 / 已取消的任务能归档（归档后从原泳道移入「已归档」泳道，状态本身不变）
    pub fn archive_task(&self, task_id: &str) -> Result<(), String> {
        let c = self.db.lock().unwrap();
        let (status, archived): (String, Option<i64>) = c
            .query_row(
                "SELECT status, archived_at FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![task_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| "任务不存在".to_string())?;
        if archived.is_some() {
            return Err("任务已经归档".into());
        }
        if status != "done" && status != "cancelled" {
            return Err(format!(
                "只有已完成或已取消的任务能归档，当前状态为 {status}"
            ));
        }
        let t = now();
        c.execute(
            "UPDATE tasks SET archived_at=?, updated_at=? WHERE id=?",
            params![t, t, task_id],
        )
        .map_err(|e| e.to_string())?;
        db::event(&c, Some(task_id), None, "archived", "human", json!({}));
        db::audit(&c, "human", "task_archive", task_id, json!({}));
        Ok(())
    }

    /// 取消归档：回到原泳道（已完成 / 已取消）
    pub fn unarchive_task(&self, task_id: &str) -> Result<(), String> {
        let c = self.db.lock().unwrap();
        let archived: Option<i64> = c
            .query_row(
                "SELECT archived_at FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![task_id],
                |r| r.get(0),
            )
            .map_err(|_| "任务不存在".to_string())?;
        if archived.is_none() {
            return Err("任务未归档".into());
        }
        c.execute(
            "UPDATE tasks SET archived_at=NULL, updated_at=? WHERE id=?",
            params![now(), task_id],
        )
        .map_err(|e| e.to_string())?;
        db::event(&c, Some(task_id), None, "unarchived", "human", json!({}));
        db::audit(&c, "human", "task_unarchive", task_id, json!({}));
        Ok(())
    }

    /// 把已取消的任务移回待办（cancelled → todo），之后可重新派发
    pub fn reopen_task(&self, task_id: &str) -> Result<(), String> {
        let c = self.db.lock().unwrap();
        let status: String = c
            .query_row(
                "SELECT status FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![task_id],
                |r| r.get(0),
            )
            .map_err(|_| "任务不存在".to_string())?;
        if status != "cancelled" {
            return Err(format!("只有已取消的任务能移回待办，当前状态为 {status}"));
        }
        // 取消时子任务是级联取消的，移回待办也把被级联取消的子孙一起带回待办
        let t = now();
        c.execute(
            "WITH RECURSIVE sub(id) AS (
                SELECT id FROM tasks WHERE id=?1 AND deleted_at IS NULL
                UNION ALL
                SELECT ch.id FROM tasks ch JOIN sub ON ch.parent_id=sub.id
                 WHERE ch.status='cancelled' AND ch.deleted_at IS NULL
             )
             UPDATE tasks SET status='todo', updated_at=?2, archived_at=NULL
              WHERE id IN (SELECT id FROM sub)",
            params![task_id, t],
        )
        .map_err(|e| e.to_string())?;
        db::event(&c, Some(task_id), None, "reopened", "human", json!({}));
        db::audit(&c, "human", "task_reopen", task_id, json!({}));
        Ok(())
    }

    pub fn set_auto_dispatch(&self, on: bool) {
        let c = self.db.lock().unwrap();
        db::set_setting(&c, "auto_dispatch", if on { "true" } else { "false" });
        db::audit(
            &c,
            "human",
            "set_auto_dispatch",
            "settings",
            json!({"on": on}),
        );
    }

    // ---------- 详情 ----------

    /// C3：定时计划列表
    pub fn list_schedules(&self, project_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT id,project_id,name,kind,time_of_day,COALESCE(goal,''),enabled,last_run_at,created_at,night_only,COALESCE(period,'daily'),COALESCE(weekday,1),COALESCE(monthday,1) FROM schedules WHERE project_id=? ORDER BY created_at DESC") {
            if let Ok(it) = st.query_map(params![project_id], |r| Ok(json!({"id": db::row_str(r,0), "project_id": db::row_str(r,1), "name": db::row_str(r,2), "kind": db::row_str(r,3), "time_of_day": db::row_str(r,4), "goal": db::row_str(r,5), "enabled": r.get::<_, i64>(6).unwrap_or(1) != 0, "last_run_at": r.get::<_, Option<i64>>(7).unwrap_or(None), "created_at": r.get::<_, i64>(8).unwrap_or(0), "night_only": r.get::<_, i64>(9).unwrap_or(0) != 0, "period": db::row_str(r,10), "weekday": r.get::<_, i64>(11).unwrap_or(1), "monthday": r.get::<_, i64>(12).unwrap_or(1)}))) {
                for x in it.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    pub fn upsert_schedule(&self, p: &Value) -> Result<Value, String> {
        let id = p
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string())
            .unwrap_or_else(|| new_id("sch"));
        let project_id = p.get("project_id").and_then(|v| v.as_str()).unwrap_or("");
        if project_id.is_empty() {
            return Err("缺少项目".into());
        }
        let name = p
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let kind = p
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("daily_plan");
        if !["daily_plan", "daily_report", "project_health"].contains(&kind) {
            return Err("不支持的定时类型".into());
        }
        let tod = p
            .get("time_of_day")
            .and_then(|v| v.as_str())
            .unwrap_or("09:00");
        if !valid_hhmm(tod) {
            return Err("时间格式应为 HH:MM".into());
        }
        let c = self.db.lock().unwrap();
        let (old_period, old_wd, old_md): (String, i64, i64) = c
            .query_row(
                "SELECT COALESCE(period,'daily'), COALESCE(weekday,1), COALESCE(monthday,1) FROM schedules WHERE id=?",
                params![id],
                |r| Ok((db::row_str(r, 0), r.get(1).unwrap_or(1), r.get(2).unwrap_or(1))),
            )
            .unwrap_or(("daily".into(), 1, 1));
        let has_period = p
            .get("period")
            .and_then(|v| v.as_str())
            .map(|x| !x.is_empty())
            .unwrap_or(false);
        let period = p
            .get("period")
            .and_then(|v| v.as_str())
            .map(|x| x.to_string())
            .filter(|x| !x.is_empty())
            .unwrap_or(old_period);
        if !["daily", "weekly", "monthly"].contains(&period.as_str()) {
            return Err("周期只能是 daily / weekly / monthly".into());
        }
        let weekday: i64 = p
            .get("weekday")
            .and_then(|v| v.as_i64())
            .unwrap_or(if has_period { 1 } else { old_wd });
        if !(1..=7).contains(&weekday) {
            return Err("每周执行日要填 1(周一)–7(周日)".into());
        }
        let monthday: i64 = p
            .get("monthday")
            .and_then(|v| v.as_i64())
            .unwrap_or(if has_period { 1 } else { old_md });
        if !(1..=28).contains(&monthday) {
            return Err("每月执行日要填 1–28".into());
        }
        let goal = p.get("goal").and_then(|v| v.as_str()).unwrap_or("");
        let night_only = p
            .get("night_only")
            .map(|v| {
                v.as_bool()
                    .or_else(|| v.as_i64().map(|i| i != 0))
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        let enabled = p
            .get("enabled")
            .map(|v| {
                v.as_bool()
                    .or_else(|| v.as_i64().map(|i| i != 0))
                    .unwrap_or(true)
            })
            .unwrap_or(true);
        let ts = now();
        if p.get("id")
            .and_then(|v| v.as_str())
            .map(|x| !x.is_empty())
            .unwrap_or(false)
        {
            c.execute("UPDATE schedules SET name=?,kind=?,time_of_day=?,goal=?,enabled=?,night_only=?,period=?,weekday=?,monthday=?,updated_at=? WHERE id=?", params![name, kind, tod, goal, enabled as i64, night_only as i64, period, weekday, monthday, ts, id]).map_err(|e| e.to_string())?;
        } else {
            c.execute("INSERT INTO schedules(id,project_id,name,kind,time_of_day,goal,enabled,night_only,period,weekday,monthday,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)", params![id, project_id, name, kind, tod, goal, enabled as i64, night_only as i64, period, weekday, monthday, ts, ts]).map_err(|e| e.to_string())?;
        }
        Ok(json!({"id": id}))
    }

    pub fn delete_schedule(&self, id: &str) -> Result<(), String> {
        let c = self.db.lock().unwrap();
        c.execute("DELETE FROM schedules WHERE id=?", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// C3：检查到点的定时项并执行（由前端每分钟或 CLI 触发）；同时处理审批超时自动拒绝
    pub fn run_due_schedules(&self) -> Result<Value, String> {
        let due: Vec<(String, String, String, String, String)> = {
            let c = self.db.lock().unwrap();
            // 审批超时自动拒绝（可配置，默认关）
            if get_setting_raw(&c, "approval_auto_reject").as_deref() == Some("1") {
                let mins = get_setting_raw(&c, "approval_timeout_minutes")
                    .and_then(|v| v.parse::<i64>().ok())
                    .filter(|v| *v > 0)
                    .unwrap_or(30);
                let cutoff = now() - mins * 60;
                let _ = c.execute("UPDATE approvals SET status='expired', decided_by='system', decided_at=?, note=? WHERE status='pending' AND created_at < ?", params![now(), format!("审批超时（超过 {mins} 分钟）自动拒绝"), cutoff]);
            }
            let mut out = Vec::new();
            if let Ok(mut st) = c.prepare("SELECT id,project_id,kind,COALESCE(goal,''),COALESCE(name,'') FROM schedules WHERE enabled=1 AND (night_only=0 OR CAST(strftime('%H','now','localtime') AS INTEGER) < 7 OR CAST(strftime('%H','now','localtime') AS INTEGER) >= 22) AND strftime('%H:%M','now','localtime') >= time_of_day AND (last_run_at IS NULL OR last_run_at < CAST(strftime('%s','now','localtime','start of day','utc') AS INTEGER)) AND (COALESCE(period,'daily')='daily' OR (period='weekly' AND CAST(strftime('%w','now','localtime') AS INTEGER)=COALESCE(weekday,1)%7) OR (period='monthly' AND CAST(strftime('%d','now','localtime') AS INTEGER)=COALESCE(monthday,1)))") {
                if let Ok(it) = st.query_map([], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), db::row_str(r,3), db::row_str(r,4)))) {
                    for x in it.flatten() { out.push(x); }
                }
            }
            out
        };
        let mut ran = Vec::new();
        for (sid, pid, kind, goal, name) in due {
            let res: Result<Value, String> = match kind.as_str() {
                "daily_plan" => {
                    let title = format!(
                        "每日计划：{}",
                        if name.is_empty() {
                            "自动推进"
                        } else {
                            &name
                        }
                    );
                    self.create_task(&json!({"project_id": pid, "title": title, "spec_md": goal, "role_id": "role-dev", "status": "todo"}))
                }
                "daily_report" => self.report(&pid, 1).map(|r| json!({"report": r["text"]})),
                "project_health" => self
                    .project_health(&pid)
                    .map(|r| json!({"health": r["text"]})),
                _ => Ok(json!({})),
            };
            match res {
                Ok(v) => {
                    let c = self.db.lock().unwrap();
                    let _ = c.execute(
                        "UPDATE schedules SET last_run_at=?, updated_at=? WHERE id=?",
                        params![now(), now(), sid],
                    );
                    db::event(
                        &c,
                        None,
                        None,
                        "schedule_run",
                        "system",
                        json!({"schedule_id": sid, "kind": kind, "result": v}),
                    );
                    db::audit(
                        &c,
                        "system",
                        "schedule_run",
                        &sid,
                        json!({"kind": kind, "project_id": pid}),
                    );
                    ran.push(json!({"schedule_id": sid, "kind": kind}));
                }
                Err(e) => {
                    let c = self.db.lock().unwrap();
                    let _ = c.execute(
                        "UPDATE schedules SET last_run_at=?, updated_at=? WHERE id=?",
                        params![now(), now(), sid],
                    );
                    db::event(
                        &c,
                        None,
                        None,
                        "schedule_error",
                        "system",
                        json!({"schedule_id": sid, "kind": kind, "error": e}),
                    );
                }
            }
        }
        Ok(json!({"ran": ran}))
    }

    /// C3/D1：日报/周报（纯本地统计；对比上一个等长周期，异常标红）
    pub fn report(&self, project_id: &str, days: i64) -> Result<Value, String> {
        let days = if days <= 0 { 1 } else { days };
        let c = self.db.lock().unwrap();
        let start = now() - days * 86400;
        let prev_start = start - days * 86400;
        let pname: String = c
            .query_row(
                "SELECT name FROM projects WHERE id=?",
                params![project_id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let q1 = |sql: &str, a: i64, b: i64| -> i64 {
            c.query_row(sql, params![project_id, a, b], |r| r.get(0))
                .unwrap_or(0)
        };
        let done = q1("SELECT COUNT(*) FROM tasks WHERE project_id=?1 AND deleted_at IS NULL AND status='done' AND done_at>=?2 AND done_at<?3", start, now());
        let done_prev = q1("SELECT COUNT(*) FROM tasks WHERE project_id=?1 AND deleted_at IS NULL AND status='done' AND done_at>=?2 AND done_at<?3", prev_start, start);
        let blocked = q1("SELECT COUNT(*) FROM tasks WHERE project_id=?1 AND deleted_at IS NULL AND status='blocked' AND updated_at>=?2 AND updated_at<?3", start, now());
        let created = q1("SELECT COUNT(*) FROM tasks WHERE project_id=?1 AND deleted_at IS NULL AND created_at>=?2 AND created_at<?3", start, now());
        let runs = q1("SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=?1 AND r.started_at>=?2 AND r.started_at<?3", start, now());
        let runs_prev = q1("SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=?1 AND r.started_at>=?2 AND r.started_at<?3", prev_start, start);
        let ok_runs = q1("SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=?1 AND r.status='succeeded' AND r.started_at>=?2 AND r.started_at<?3", start, now());
        let ok_prev = q1("SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=?1 AND r.status='succeeded' AND r.started_at>=?2 AND r.started_at<?3", prev_start, start);
        let tokens: i64 = c.query_row("SELECT COALESCE(SUM(r.tokens_in+r.tokens_out),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=?1 AND r.started_at>=?2 AND r.started_at<?3", params![project_id, start, now()], |r| r.get(0)).unwrap_or(0);
        let avg_secs: f64 = c.query_row("SELECT COALESCE(AVG(r.finished_at-r.started_at),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=?1 AND r.finished_at IS NOT NULL AND r.started_at>=?2 AND r.started_at<?3", params![project_id, start, now()], |r| r.get(0)).unwrap_or(0.0);
        let rate = |ok: i64, total: i64| {
            if total > 0 {
                (ok as f64) * 100.0 / (total as f64)
            } else {
                0.0
            }
        };
        let r_now = rate(ok_runs, runs);
        let r_prev = rate(ok_prev, runs_prev);
        let regress = r_prev > 0.0 && r_now + 10.0 < r_prev;
        let mut md = String::new();
        md.push_str(&format!(
            "# {} 报告（最近 {} 天）\n\n",
            if pname.is_empty() { "项目" } else { &pname },
            days
        ));
        md.push_str(&format!("- 新建任务 {}，完成 {}（上周期 {}）\n- 当前阻塞 {}\n- 运行 {} 次，成功 {} 次，成功率 {:.0}%（上周期 {:.0}%）{}\n- 消耗 tokens {}\n- 平均运行时长 {:.0} 秒\n", created, done, done_prev, blocked, runs, ok_runs, r_now, r_prev, if regress { " ⚠ 成功率回归，较上周期下降超过 10 个百分点" } else { "" }, tokens, avg_secs));
        if let Ok(mut st) = c.prepare("SELECT id,title,COALESCE(blocker_reason,'') FROM tasks WHERE project_id=? AND deleted_at IS NULL AND status='blocked' LIMIT 20") {
            if let Ok(it) = st.query_map(params![project_id], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2)))) {
                let rows: Vec<_> = it.flatten().collect();
                if !rows.is_empty() {
                    md.push_str("\n## 阻塞任务\n");
                    for (tid, title, reason) in rows { md.push_str(&format!("- {title}：{reason}（{tid}）\n")); }
                }
            }
        }
        Ok(
            json!({"text": md, "stats": {"days": days, "done": done, "done_prev": done_prev, "blocked": blocked, "runs": runs, "runs_prev": runs_prev, "success_rate": r_now, "prev_success_rate": r_prev, "regress": regress, "tokens": tokens, "avg_secs": avg_secs}}),
        )
    }

    /// C3：项目体检（数据 + 运行 + 备份一致性）
    pub fn project_health(&self, project_id: &str) -> Result<Value, String> {
        let c = self.db.lock().unwrap();
        let name: String = c
            .query_row(
                "SELECT name FROM projects WHERE id=?",
                params![project_id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let mut md = format!("# 项目体检：{name}\n\n");
        let mut issues = 0;
        let blocked: i64 = c.query_row("SELECT COUNT(*) FROM tasks WHERE project_id=? AND deleted_at IS NULL AND status='blocked'", params![project_id], |r| r.get(0)).unwrap_or(0);
        let stuck: i64 = c.query_row("SELECT COUNT(*) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=? AND r.status='running' AND r.started_at < ?", params![project_id, now() - 3600], |r| r.get(0)).unwrap_or(0);
        let cand: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM memories WHERE scope_id=? AND status='candidate'",
                params![project_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if blocked > 0 {
            issues += 1;
            md.push_str(&format!("- ⚠ 阻塞任务 {blocked} 个\n"));
        }
        if stuck > 0 {
            issues += 1;
            md.push_str(&format!("- ⚠ 运行超过 1 小时的任务 {stuck} 个\n"));
        }
        if cand > 0 {
            md.push_str(&format!("- 待审校记忆候选 {cand} 条\n"));
        }
        let backups: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='backups'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let _ = backups;
        let dbp = db::data_dir().join("flowlens-codex.db");
        let size = std::fs::metadata(&dbp).map(|m| m.len()).unwrap_or(0);
        md.push_str(&format!(
            "- 数据库大小 {:.1} MB\n- 一致性检查：{}\n",
            size as f64 / 1048576.0,
            if c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
                .map(|x| x == "ok")
                .unwrap_or(false)
            {
                "通过"
            } else {
                issues += 1;
                "异常"
            }
        ));
        if issues == 0 {
            md.push_str("\n结论：健康 ✅\n");
        } else {
            md.push_str(&format!("\n结论：发现 {issues} 项需要关注\n"));
        }
        Ok(json!({"text": md, "issues": issues}))
    }

    /// C4：备份一致性校验——检查数据库 quick_check 与备份文件存在性
    pub fn verify_backup(&self) -> Result<Value, String> {
        let dir = db::data_dir().join("backups");
        let mut files: Vec<Value> = Vec::new();
        if let Ok(it) = std::fs::read_dir(&dir) {
            for e in it.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) != Some("db") {
                    continue;
                }
                let ok = std::fs::OpenOptions::new()
                    .read(true)
                    .open(&p)
                    .ok()
                    .and_then(|f| {
                        drop(f);
                        rusqlite::Connection::open_with_flags(
                            &p,
                            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                        )
                        .ok()
                    })
                    .and_then(|c| {
                        c.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
                            .ok()
                    })
                    .map(|x| x == "ok")
                    .unwrap_or(false);
                let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                let mtime = std::fs::metadata(&p)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                files.push(json!({"name": p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_string(), "size": size, "mtime": mtime, "ok": ok}));
            }
        }
        files.sort_by(|a, b| {
            b["mtime"]
                .as_i64()
                .unwrap_or(0)
                .cmp(&a["mtime"].as_i64().unwrap_or(0))
        });
        let bad = files.iter().filter(|f| f["ok"] == false).count();
        Ok(json!({"files": files, "count": files.len(), "bad": bad}))
    }

    /// C2：一键拆卡——让模型把任务拆成 3–6 个可独立验收的子任务（只提方案，不落库）
    pub fn decompose_task(&self, task_id: &str) -> Result<Value, String> {
        let detail = self.task_detail(task_id)?;
        let t = &detail["task"];
        let project_id = t["project_id"].as_str().unwrap_or("").to_string();
        let repo = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT repo_path FROM projects WHERE id=?",
                params![project_id],
                |r| r.get::<_, String>(0),
            )
            .unwrap_or_default()
        };
        let cwd = if !repo.is_empty() && Path::new(&repo).is_dir() {
            PathBuf::from(repo)
        } else {
            db::data_dir()
        };
        let roles: Vec<String> = detail["task"]["role_id"]
            .as_str()
            .map(|x| x.to_string())
            .into_iter()
            .collect();
        let _ = roles;
        let mut prompt = String::new();
        prompt.push_str("你是任务拆解专家。只读分析项目，不要修改任何文件。把下面这个任务拆成 3–6 个可独立实现、可独立验收的子任务（每个 15–30 分钟，点名要改的文件）。\n只输出一个 json 对象（不要代码围栏）：{\"tasks\":[{\"title\":\"子任务标题\",\"spec_md\":\"详述背景、要改的文件、约束\",\"acceptance\":[\"可机械验证的验收点\"],\"verify_cmd\":\"可选验证命令\"}]}\n\n");
        prompt.push_str(&format!(
            "任务：{}\n\n## 简报\n{}\n\n## 验收标准\n{}\n",
            t["title"].as_str().unwrap_or(""),
            trim_text(t["spec_md"].as_str().unwrap_or(""), 3000),
            t["acceptance_json"].as_str().unwrap_or("[]")
        ));
        let (bin, extra) = self.codex_launch();
        let out = codex::exec_once(&bin, &extra, &cwd, &prompt, Duration::from_secs(240))?;
        let parsed = parse_json_loose(&out).unwrap_or_else(|| json!({"tasks": []}));
        let mut tasks: Vec<Value> = parsed["tasks"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|x| {
                x["title"]
                    .as_str()
                    .map(|t| !t.trim().is_empty())
                    .unwrap_or(false)
            })
            .take(8)
            .collect();
        for (i, x) in tasks.iter_mut().enumerate() {
            x["order"] = json!(i + 1);
            x["role_id"] = json!(t["role_id"].as_str().unwrap_or("role-dev"));
        }
        Ok(json!({"project_id": project_id, "source_task_id": task_id, "tasks": tasks}))
    }

    /// C2：批量拆卡结果落库（按顺序线性依赖前一个子任务）
    pub fn apply_split(&self, source_task_id: &str, tasks: &[Value]) -> Result<Value, String> {
        let pid: String = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT project_id FROM tasks WHERE id=?",
                params![source_task_id],
                |r| r.get(0),
            )
            .map_err(|_| "源任务不存在".to_string())?
        };
        let mut created = Vec::new();
        let mut prev: Option<String> = None;
        for x in tasks {
            let title = x["title"].as_str().unwrap_or("").trim().to_string();
            if title.is_empty() {
                continue;
            }
            let mut payload = json!({
                "project_id": pid, "parent_id": source_task_id, "title": title,
                "spec_md": x["spec_md"].as_str().unwrap_or(""), "acceptance": x["acceptance"].clone(),
                "verify_cmd": x["verify_cmd"].as_str().unwrap_or(""), "role_id": x["role_id"].as_str().unwrap_or("role-dev"),
                "status": "todo"
            });
            if let Some(p) = &prev {
                payload["depends_on"] = json!([p]);
            }
            let t = self.create_task(&payload)?;
            let tid = t["id"].as_str().unwrap_or("").to_string();
            if tid.is_empty() {
                continue;
            }
            prev = Some(tid.clone());
            created.push(json!({"id": tid, "title": title}));
        }
        Ok(json!({"created": created}))
    }

    /// C4：失败指纹聚类——按去掉数字/id 后的 exit_reason 归并，返回次数与涉及任务
    pub fn failure_fingerprints(&self, project_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let mut clusters: std::collections::BTreeMap<String, Value> =
            std::collections::BTreeMap::new();
        if let Ok(mut st) = c.prepare("SELECT r.exit_reason, r.task_id, t.title, r.started_at FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=? AND r.status IN ('failed','interrupted') AND COALESCE(r.exit_reason,'')<>'' ORDER BY r.started_at DESC LIMIT 500") {
            if let Ok(it) = st.query_map(params![project_id], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), r.get::<_, i64>(3).unwrap_or(0)))) {
                for (reason, tid, title, ts) in it.flatten() {
                    let norm = normalize_failure(&reason);
                    let e = clusters.entry(norm.clone()).or_insert_with(|| json!({"fingerprint": norm, "reason": reason, "count": 0, "tasks": [], "latest_at": 0}));
                    e["count"] = json!(e["count"].as_i64().unwrap_or(0) + 1);
                    if e["latest_at"].as_i64().unwrap_or(0) < ts { e["latest_at"] = json!(ts); e["reason"] = json!(reason); }
                    if let Some(arr) = e["tasks"].as_array_mut() {
                        if !arr.iter().any(|x| x["id"] == tid.as_str()) && arr.len() < 8 { arr.push(json!({"id": tid, "title": title})); }
                    }
                }
            }
        }
        let mut out: Vec<Value> = clusters.into_values().collect();
        out.sort_by(|a, b| {
            b["count"]
                .as_i64()
                .unwrap_or(0)
                .cmp(&a["count"].as_i64().unwrap_or(0))
        });
        json!({"clusters": out})
    }

    /// C4：告警扫描——阻塞超时、运行疑似卡死、审批超时
    pub fn alerts(&self, project_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let mins = |k: &str, d: i64| {
            get_setting_raw(&c, k)
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|v| *v > 0)
                .unwrap_or(d)
        };
        let blocked_min = mins("blocked_alert_minutes", 30);
        let stuck_min = mins("stuck_minutes", 15);
        let appr_min = mins("approval_alert_minutes", 15);
        let ts = now();
        let mut out: Vec<Value> = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT id,title,COALESCE(blocker_reason,''),updated_at FROM tasks WHERE project_id=? AND status='blocked' AND deleted_at IS NULL") {
            if let Ok(it) = st.query_map(params![project_id], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), r.get::<_, i64>(3).unwrap_or(0)))) {
                for (id, title, reason, up) in it.flatten() {
                    let m = (ts - up) / 60;
                    if m >= blocked_min { out.push(json!({"type":"blocked_timeout","id":id,"task_id":id,"title":title,"reason":reason,"minutes":m})); }
                }
            }
        }
        if let Ok(mut st) = c.prepare("SELECT r.id, r.task_id, t.title, COALESCE((SELECT MAX(e.created_at) FROM task_events e WHERE e.run_id=r.id), r.started_at) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE r.status='running' AND t.deleted_at IS NULL AND (t.project_id=? OR ?='')") {
            if let Ok(it) = st.query_map(params![project_id, project_id], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), r.get::<_, i64>(3).unwrap_or(0)))) {
                for (rid, tid, title, last) in it.flatten() {
                    let m = (ts - last) / 60;
                    if m >= stuck_min { out.push(json!({"type":"stuck","id":tid,"task_id":tid,"run_id":rid,"title":title,"minutes":m})); }
                }
            }
        }
        if let Ok(mut st) = c.prepare("SELECT a.id, a.task_id, COALESCE(t.title,''), a.created_at, a.status FROM approvals a LEFT JOIN tasks t ON t.id=a.task_id WHERE a.status='pending'") {
            if let Ok(it) = st.query_map([], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), r.get::<_, i64>(3).unwrap_or(0), db::row_str(r,4)))) {
                for (id, tid, title, created, _st) in it.flatten() {
                    let m = (ts - created) / 60;
                    if m >= appr_min { out.push(json!({"type":"approval_timeout","id":id,"task_id":tid,"title":title,"minutes":m})); }
                }
            }
        }
        let mut acks: std::collections::HashSet<String> = std::collections::HashSet::new();
        if let Ok(mut st) = c.prepare("SELECT key FROM alert_acks WHERE acked_at > ?") {
            if let Ok(it) = st.query_map(params![ts - 6 * 3600], |r| r.get::<_, String>(0)) {
                for k in it.flatten() {
                    acks.insert(k);
                }
            }
        }
        for a in out.iter_mut() {
            let k = format!(
                "{}:{}",
                a["type"].as_str().unwrap_or(""),
                a["id"].as_str().unwrap_or("")
            );
            a["key"] = json!(k);
        }
        out.retain(|a| !acks.contains(a["key"].as_str().unwrap_or("")));
        json!({"alerts": out, "thresholds": {"blocked_minutes": blocked_min, "stuck_minutes": stuck_min, "approval_minutes": appr_min}})
    }

    /// C4：确认抑制告警（同一告警 6 小时内不再提醒）
    pub fn ack_alert(&self, key: &str) -> Result<(), String> {
        if key.trim().is_empty() {
            return Err("缺少告警标识".into());
        }
        let c = self.db.lock().unwrap();
        c.execute(
            "INSERT INTO alert_acks(key,acked_at) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET acked_at=excluded.acked_at",
            params![key, now()],
        )
        .map_err(|e| e.to_string())?;
        db::audit(&c, "human", "ack_alert", key, json!({}));
        Ok(())
    }

    /// C3：报告导出为 Markdown 文件（写到 <data>/exports/）
    pub fn export_report(&self, project_id: &str, days: i64) -> Result<Value, String> {
        let r = self.report(project_id, days)?;
        let text = redact_secrets(r["text"].as_str().unwrap_or(""));
        let dir = db::data_dir().join("exports");
        std::fs::create_dir_all(&dir).map_err(|e| format!("建导出目录失败: {e}"))?;
        let path = dir.join(format!(
            "report-{}-{}-{}.md",
            if project_id.is_empty() {
                "all"
            } else {
                project_id
            },
            if days <= 0 { 1 } else { days },
            now()
        ));
        std::fs::write(&path, text.as_bytes()).map_err(|e| format!("写导出文件失败: {e}"))?;
        Ok(json!({"path": path.to_string_lossy(), "size": text.len()}))
    }

    /// C4：上次从备份恢复的结果（含行数一致性校验）
    pub fn restore_status(&self) -> Value {
        let c = self.db.lock().unwrap();
        let raw = get_setting_raw(&c, "last_restore").unwrap_or_default();
        serde_json::from_str(&raw).unwrap_or(Value::Null)
    }

    /// C4：安排从备份恢复——校验备份、给当前库拍安全快照、算各表行数并写 restore.pending；
    /// 下次启动换库并比对行数（换库前不会覆盖当前库）。
    pub fn schedule_restore(&self, name: &str) -> Result<Value, String> {
        let name = name.trim();
        if name.is_empty() || name.contains('/') || name.contains('\\') || !name.ends_with(".db") {
            return Err("备份文件名不合法".into());
        }
        let dir = db::data_dir().join("backups");
        let src = dir.join(name);
        if !src.is_file() {
            return Err(format!("找不到备份文件 {name}"));
        }
        let meta = {
            let bc = rusqlite::Connection::open_with_flags(
                &src,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .map_err(|e| format!("打开备份失败: {e}"))?;
            let q: String = bc
                .query_row("PRAGMA quick_check", [], |r| r.get(0))
                .unwrap_or_default();
            if q != "ok" {
                return Err("备份文件完整性校验失败，不能恢复".into());
            }
            let mut tables = serde_json::Map::new();
            for t in [
                "projects",
                "tasks",
                "task_runs",
                "memories",
                "approvals",
                "alert_acks",
                "schedules",
            ] {
                let n: i64 = bc
                    .query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))
                    .unwrap_or(-1);
                tables.insert(t.to_string(), json!(n));
            }
            json!({"file": name, "tables": tables})
        };
        let safety = dir.join(format!("pre-restore-{}.db", now()));
        {
            let c = self.db.lock().unwrap();
            c.execute("VACUUM INTO ?1", params![safety.to_string_lossy()])
                .map_err(|e| format!("恢复前安全快照失败: {e}"))?;
        }
        let marker = db::data_dir().join("restore.pending");
        std::fs::write(&marker, meta.to_string().as_bytes())
            .map_err(|e| format!("写恢复标记失败: {e}"))?;
        {
            let c = self.db.lock().unwrap();
            db::audit(
                &c,
                "human",
                "schedule_restore",
                name,
                json!({"pending": true}),
            );
        }
        Ok(
            json!({"pending": true, "file": name, "safety_backup": safety.file_name().and_then(|x| x.to_str()).unwrap_or("").to_string(), "tables": meta["tables"]}),
        )
    }

    /// C4：阻塞/失败任务 AI 诊断（只读沙箱），返回原因、下一步与可转修复子任务的提案
    pub fn diagnose_task(&self, task_id: &str) -> Result<Value, String> {
        let detail = self.task_detail(task_id)?;
        let t = &detail["task"];
        let title = t["title"].as_str().unwrap_or("").to_string();
        let project_id = t["project_id"].as_str().unwrap_or("").to_string();
        let repo = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT repo_path FROM projects WHERE id=?",
                params![project_id],
                |r| r.get::<_, String>(0),
            )
            .unwrap_or_default()
        };
        let cwd = if !repo.is_empty() && Path::new(&repo).is_dir() {
            PathBuf::from(repo)
        } else {
            db::data_dir()
        };
        let mut prompt = String::new();
        prompt.push_str("你是排障专家。只读分析下面这个任务为什么失败/阻塞，不要修改任何文件。\n只输出一个 json 对象（不要代码围栏）：{\"summary\":\"一句话诊断\",\"causes\":[\"原因\"],\"next_steps\":[\"建议动作\"],\"fix_task\":{\"title\":\"修复子任务标题\",\"spec_md\":\"修复说明\"}}\n\n");
        prompt.push_str(&format!(
            "任务：{title}\n状态：{}\n阻塞原因：{}\n\n## 简报\n{}\n\n",
            t["status"].as_str().unwrap_or(""),
            t["blocker_reason"].as_str().unwrap_or("（无）"),
            trim_text(t["spec_md"].as_str().unwrap_or(""), 2500)
        ));
        if let Some(h) = detail["handoffs"].as_array().and_then(|a| a.first()) {
            prompt.push_str(&format!(
                "## 最近交接摘要\n{}\n\n",
                trim_text(h["summary_md"].as_str().unwrap_or(""), 2000)
            ));
        }
        if let Some(r) = detail["runs"].as_array().and_then(|a| a.first()) {
            prompt.push_str(&format!(
                "## 最近一次运行\n状态 {}，退出原因：{}\n\n",
                r["status"].as_str().unwrap_or(""),
                trim_text(r["exit_reason"].as_str().unwrap_or(""), 1500)
            ));
        }
        let evs: Vec<Value> = detail["events"].as_array().cloned().unwrap_or_default().into_iter().take(15).map(|e| json!({"type": e["type"], "payload": trim_text(&e["payload"].to_string(), 300)})).collect();
        prompt.push_str(&format!("## 最近事件\n{}\n", json!(evs)));
        let (bin, extra) = self.codex_launch();
        let out = codex::exec_once(&bin, &extra, &cwd, &prompt, Duration::from_secs(240))?;
        let parsed = parse_json_loose(&out).unwrap_or_else(|| json!({"summary": trim_text(out.trim(), 1200), "causes": [], "next_steps": [], "fix_task": {}}));
        let c = self.db.lock().unwrap();
        let aid = new_id("art");
        let _ = c.execute(
            "INSERT INTO artifacts(id,project_id,task_id,run_id,kind,title,path_or_url,meta_json,created_at) VALUES(?,?,?,?,?,?,?,?,?)",
            params![aid, project_id, task_id, rusqlite::types::Null, "ai_diag", "AI 诊断", "", parsed.to_string(), now()],
        );
        db::event(&c, Some(task_id), None, "ai_diag", "agent", parsed.clone());
        Ok(json!({"artifact_id": aid, "diag": parsed}))
    }

    /// B1：全文搜索（任务 + 记忆走 FTS5，项目走 LIKE）；查询词按空格拆词，全部命中
    pub fn search_all(&self, q: &str) -> Value {
        let q = q.trim();
        if q.is_empty() {
            return json!({"q": "", "tasks": [], "memories": [], "projects": []});
        }
        let c = self.db.lock().unwrap();
        let toks: Vec<String> = q
            .split_whitespace()
            .take(8)
            .map(|t| format!("\"{}\"*", t.replace('"', " ")))
            .collect();
        let fts_q = toks.join(" AND ");
        let mut tasks = Vec::new();
        let mut memories = Vec::new();
        let mut projects = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT t.id,t.title,t.status,t.project_id,p.name FROM tasks_fts f JOIN tasks t ON t.rowid=f.rowid LEFT JOIN projects p ON p.id=t.project_id WHERE tasks_fts MATCH ? AND t.deleted_at IS NULL ORDER BY rank LIMIT 10") {
            if let Ok(rows) = st.query_map(params![fts_q], |r| Ok(json!({"id": db::row_str(r,0), "title": db::row_str(r,1), "status": db::row_str(r,2), "project_id": db::row_str(r,3), "project_name": db::row_str(r,4)}))) {
                for x in rows.flatten() { tasks.push(x); }
            }
        }
        if let Ok(mut st) = c.prepare("SELECT m.id,m.title,m.content,m.kind,m.status,m.scope_id,p.name FROM memories_fts f JOIN memories m ON m.rowid=f.rowid LEFT JOIN projects p ON p.id=m.scope_id WHERE memories_fts MATCH ? ORDER BY rank LIMIT 10") {
            if let Ok(rows) = st.query_map(params![fts_q], |r| Ok(json!({"id": db::row_str(r,0), "title": db::row_str(r,1), "content": db::row_str(r,2), "kind": db::row_str(r,3), "status": db::row_str(r,4), "scope_id": db::row_str(r,5), "project_name": db::row_str(r,6)}))) {
                for x in rows.flatten() { memories.push(x); }
            }
        }
        let like = format!("%{}%", q.replace('%', ""));
        if let Ok(mut st) = c.prepare("SELECT id,name,description FROM projects WHERE deleted_at IS NULL AND (name LIKE ?1 OR description LIKE ?1) LIMIT 6") {
            if let Ok(rows) = st.query_map(params![like], |r| Ok(json!({"id": db::row_str(r,0), "name": db::row_str(r,1), "description": db::row_str(r,2)}))) {
                for x in rows.flatten() { projects.push(x); }
            }
        }
        drop(c);
        if let Ok(extra) = self.semantic_memories(q, &memories) {
            for m in extra {
                memories.push(m);
            }
        }
        json!({"q": q, "tasks": tasks, "memories": memories, "projects": projects})
    }

    /// B2：可选的本地 embedding 语义召回（默认关；embedding_enabled=1 才走，失败静默退回 FTS）
    fn semantic_memories(&self, q: &str, existing: &[Value]) -> Result<Vec<Value>, String> {
        let (enabled, url, model, rows) = {
            let c = self.db.lock().unwrap();
            let en = get_setting_raw(&c, "embedding_enabled").as_deref() == Some("1");
            let url = get_setting_raw(&c, "embedding_url")
                .filter(|x| !x.is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:11434".to_string());
            let model = get_setting_raw(&c, "embedding_model")
                .filter(|x| !x.is_empty())
                .unwrap_or_else(|| "qwen3-embedding:0.6b-4k".to_string());
            if !en {
                return Ok(Vec::new());
            }
            let rows: Vec<(String, String, String, String, String, Option<String>)> = c
                .prepare("SELECT m.id, m.title, m.content, m.kind, m.status, m.scope_id FROM memories m WHERE m.status IN ('active','candidate') ORDER BY m.updated_at DESC LIMIT 300")
                .and_then(|mut st| {
                    st.query_map([], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), db::row_str(r,3), db::row_str(r,4), r.get::<_, Option<String>>(5).ok().flatten())))
                        .map(|it| it.filter_map(|x| x.ok()).collect())
                })
                .unwrap_or_default();
            (en, url, model, rows)
        };
        let _ = enabled;
        let qv = embed_text(&url, &model, q)?;
        let mut scored: Vec<(f32, Value)> = Vec::new();
        for (id, title, content, kind, status, scope) in rows {
            if existing
                .iter()
                .any(|x| x.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
            {
                continue;
            }
            let cached: Option<Vec<f32>> = {
                let c = self.db.lock().unwrap();
                c.query_row(
                    "SELECT vec FROM memory_vectors WHERE memory_id=?",
                    params![id],
                    |r| r.get::<_, Vec<u8>>(0),
                )
                .ok()
                .map(|b| blob_to_vec(&b))
            };
            let vec = match cached {
                Some(v) if v.len() == qv.len() => v,
                _ => {
                    let text = format!(
                        "{title}
{}",
                        content.chars().take(1200).collect::<String>()
                    );
                    let v = match embed_text(&url, &model, &text) {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    let c = self.db.lock().unwrap();
                    let _ = c.execute(
                        "INSERT INTO memory_vectors(memory_id,dim,vec,updated_at) VALUES(?,?,?,?) ON CONFLICT(memory_id) DO UPDATE SET dim=excluded.dim, vec=excluded.vec, updated_at=excluded.updated_at",
                        params![id, v.len() as i64, vec_to_blob(&v), now_sec()],
                    );
                    v
                }
            };
            if vec.len() != qv.len() {
                continue;
            }
            let sc = cosine(&qv, &vec);
            if sc >= 0.35 {
                scored.push((sc, json!({"id": id, "title": title, "content": content.chars().take(240).collect::<String>(), "kind": kind, "status": status, "scope_id": scope, "via": "semantic", "score": (sc * 1000.0).round() / 1000.0})));
            }
        }
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(6);
        Ok(scored.into_iter().map(|(_, v)| v).collect())
    }

    /// B2：预计算/刷新全部记忆向量（设置页或 CLI 手动触发）
    pub fn reindex_embeddings(&self) -> Value {
        let (url, model, rows) = {
            let c = self.db.lock().unwrap();
            let url = get_setting_raw(&c, "embedding_url")
                .filter(|x| !x.is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:11434".to_string());
            let model = get_setting_raw(&c, "embedding_model")
                .filter(|x| !x.is_empty())
                .unwrap_or_else(|| "qwen3-embedding:0.6b-4k".to_string());
            let rows: Vec<(String, String, String)> = c
                .prepare("SELECT id, title, content FROM memories WHERE status IN ('active','candidate') ORDER BY updated_at DESC LIMIT 500")
                .and_then(|mut st| st.query_map([], |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2)))).map(|it| it.filter_map(|x| x.ok()).collect()))
                .unwrap_or_default();
            (url, model, rows)
        };
        let mut ok = 0i64;
        let mut errs = Vec::new();
        for (id, title, content) in rows {
            let text = format!(
                "{title}
{}",
                content.chars().take(1200).collect::<String>()
            );
            match embed_text(&url, &model, &text) {
                Ok(v) => {
                    let c = self.db.lock().unwrap();
                    let _ = c.execute(
                        "INSERT INTO memory_vectors(memory_id,dim,vec,updated_at) VALUES(?,?,?,?) ON CONFLICT(memory_id) DO UPDATE SET dim=excluded.dim, vec=excluded.vec, updated_at=excluded.updated_at",
                        params![id, v.len() as i64, vec_to_blob(&v), now_sec()],
                    );
                    ok += 1;
                }
                Err(e) => errs.push(format!("{id}: {e}")),
            }
        }
        json!({"embedded": ok, "errors": errs})
    }

    /// B3：扫描项目仓库，生成项目规约与初始记忆候选（规则抽取，不调模型）
    pub fn scan_repo(&self, project_id: &str) -> Result<Value, String> {
        let (repo, name) = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT repo_path, name FROM projects WHERE id=? AND deleted_at IS NULL",
                params![project_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .map_err(|_| "项目不存在".to_string())?
        };
        let root = PathBuf::from(&repo);
        if !root.is_dir() {
            return Err(format!("仓库目录不存在: {repo}"));
        }
        let mut entries: Vec<String> = std::fs::read_dir(&root)
            .map(|it| {
                it.flatten()
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| !n.starts_with(".git"))
                    .collect()
            })
            .unwrap_or_default();
        entries.sort();
        let mut lang_counts = std::collections::BTreeMap::<String, i32>::new();
        fn walk(dir: &Path, depth: u8, counts: &mut std::collections::BTreeMap<String, i32>) {
            if depth == 0 {
                return;
            }
            if let Ok(it) = std::fs::read_dir(dir) {
                for e in it.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if n.starts_with('.') || n == "node_modules" || n == "target" || n == "dist" {
                        continue;
                    }
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, depth - 1, counts);
                    } else if let Some(ext) = p.extension().and_then(|x| x.to_str()) {
                        *counts.entry(ext.to_string()).or_insert(0) += 1;
                    }
                }
            }
        }
        walk(&root, 3, &mut lang_counts);
        let mut langs: Vec<(String, i32)> = lang_counts.into_iter().collect();
        langs.sort_by(|a, b| b.1.cmp(&a.1));
        let top_langs: Vec<String> = langs
            .iter()
            .take(6)
            .map(|(k, v)| format!("{k}({v})"))
            .collect();
        let readme = ["README.md", "README.MD", "readme.md", "README"]
            .iter()
            .map(|f| root.join(f))
            .find(|p| p.is_file())
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        let mut build_cmd = String::new();
        let mut test_cmd = String::new();
        let mut toolchain = Vec::new();
        if let Ok(s) = std::fs::read_to_string(root.join("Cargo.toml")) {
            toolchain.push("Rust / Cargo".to_string());
            if test_cmd.is_empty() {
                test_cmd = "cargo test".into();
            }
            if build_cmd.is_empty() {
                build_cmd = "cargo build".into();
            }
            let _ = s;
        }
        if let Ok(s) = std::fs::read_to_string(root.join("package.json")) {
            toolchain.push("Node.js".to_string());
            if test_cmd.is_empty() {
                test_cmd = if s.contains("\"test\"") {
                    "pnpm test".into()
                } else {
                    String::new()
                };
            }
            if build_cmd.is_empty() && s.contains("\"build\"") {
                build_cmd = "pnpm build".into();
            }
        }
        if root.join("go.mod").is_file() {
            toolchain.push("Go".to_string());
            if test_cmd.is_empty() {
                test_cmd = "go test ./...".into();
            }
        }
        if root.join("pyproject.toml").is_file() || root.join("requirements.txt").is_file() {
            toolchain.push("Python".to_string());
        }
        let log = git_out(&root, &["log", "--oneline", "-5"]).unwrap_or_default();
        let mut conv = String::new();
        conv.push_str(&format!("# {name} · 项目规约（自动扫描）\n\n"));
        conv.push_str(&format!(
            "## 概览\n仓库 `{repo}`；主要文件类型：{}；工具链：{}。\n\n",
            top_langs.join("、"),
            if toolchain.is_empty() {
                "未识别".into()
            } else {
                toolchain.join("、")
            }
        ));
        conv.push_str(&format!(
            "## 顶层结构\n{}\n\n",
            entries
                .iter()
                .take(30)
                .map(|e| format!("- {e}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
        if !test_cmd.is_empty() || !build_cmd.is_empty() {
            conv.push_str(&format!(
                "## 构建与验证\n- 构建：{}\n- 验证：{}\n\n",
                if build_cmd.is_empty() {
                    "—"
                } else {
                    &build_cmd
                },
                if test_cmd.is_empty() {
                    "—"
                } else {
                    &test_cmd
                }
            ));
        }
        if !readme.trim().is_empty() {
            let excerpt: String = readme.chars().take(1200).collect();
            conv.push_str(&format!("## README 摘录\n{}\n\n", excerpt.trim()));
        }
        if !log.trim().is_empty() {
            conv.push_str(&format!("## 最近提交\n```\n{}\n```\n", log.trim()));
        }
        let c = self.db.lock().unwrap();
        let ts = now();
        let cur_test: String = c
            .query_row(
                "SELECT test_cmd FROM projects WHERE id=?",
                params![project_id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        if cur_test.trim().is_empty() && !test_cmd.is_empty() {
            let _ = c.execute(
                "UPDATE projects SET test_cmd=?, updated_at=? WHERE id=?",
                params![test_cmd, ts, project_id],
            );
        }
        let cur_build: String = c
            .query_row(
                "SELECT build_cmd FROM projects WHERE id=?",
                params![project_id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        if cur_build.trim().is_empty() && !build_cmd.is_empty() {
            let _ = c.execute(
                "UPDATE projects SET build_cmd=?, updated_at=? WHERE id=?",
                params![build_cmd, ts, project_id],
            );
        }
        let mut created = 0;
        let put = |key: &str,
                   kind: &str,
                   title: String,
                   content: String,
                   conf: f64,
                   created: &mut i32| {
            let exists: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM memories WHERE key=? AND scope_id=?",
                    params![key, project_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if exists == 0 {
                let _ = c.execute(
                    "INSERT INTO memories(id,scope,scope_id,kind,key,title,content,status,confidence,evidence_json,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
                    params![new_id("mem"), "project", project_id, kind, key, title, content, "candidate", conf, json!([{"kind":"scan","repo":repo}]).to_string(), ts, ts],
                );
                *created += 1;
            }
        };
        let overview = format!(
            "{name}：{}；工具链 {}；顶层 {}",
            top_langs.join("、"),
            if toolchain.is_empty() {
                "未识别".into()
            } else {
                toolchain.join("、")
            },
            entries
                .iter()
                .take(12)
                .cloned()
                .collect::<Vec<_>>()
                .join("、")
        );
        put(
            "scan:overview",
            "fact",
            format!("项目概览：{name}"),
            overview,
            0.7,
            &mut created,
        );
        if !test_cmd.is_empty() {
            put(
                "scan:test",
                "convention",
                format!("验证命令：{test_cmd}"),
                format!(
                    "该项目用 `{test_cmd}` 做验证/测试{}{}",
                    if build_cmd.is_empty() {
                        String::new()
                    } else {
                        format!("，构建用 `{build_cmd}`")
                    },
                    if log.trim().is_empty() {
                        String::new()
                    } else {
                        format!("。最近提交：{}", log.lines().next().unwrap_or(""))
                    }
                ),
                0.7,
                &mut created,
            );
        }
        if !readme.trim().is_empty() {
            let excerpt: String = readme.chars().take(400).collect();
            put(
                "scan:readme",
                "fact",
                format!("README 要点：{name}"),
                excerpt.trim().to_string(),
                0.6,
                &mut created,
            );
        }
        Ok(
            json!({"conventions_md": conv, "created": created, "suggest_test_cmd": test_cmd, "suggest_build_cmd": build_cmd, "languages": top_langs, "entries": entries}),
        )
    }

    /// 任务最近一次运行的变更 diff（从 artifacts 取）
    pub fn task_diff(&self, task_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let row = c.query_row(
            "SELECT id,run_id,meta_json,created_at FROM artifacts WHERE task_id=? AND kind='diff' ORDER BY created_at DESC, id DESC LIMIT 1",
            params![task_id],
            |r| Ok(json!({"id": db::row_str(r,0), "run_id": db::row_str(r,1), "meta": db::row_json(r,2, json!({})), "created_at": r.get::<_, i64>(3).unwrap_or(0)})),
        ).ok();
        json!({"task_id": task_id, "diff": row})
    }

    /// AI 预审：只读沙箱跑一次 codex，对照验收标准审查最近一次 diff 与交接包，输出逐条意见
    pub fn pre_review(&self, task_id: &str) -> Result<Value, String> {
        let (title, spec, acceptance, project_id) = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT title, COALESCE(spec_md,''), COALESCE(acceptance_json,'[]'), project_id FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![task_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)),
            ).map_err(|_| "任务不存在".to_string())?
        };
        let detail = self.task_detail(task_id)?;
        let handoff = detail["handoffs"]
            .as_array()
            .and_then(|a| a.first())
            .cloned()
            .unwrap_or(Value::Null);
        let diff = detail["artifacts"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["kind"] == "diff"))
            .cloned()
            .unwrap_or(Value::Null);
        let patch = diff["meta"]["patch"].as_str().unwrap_or("").to_string();
        let stat = diff["meta"]["files"].clone();
        let repo = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT repo_path FROM projects WHERE id=?",
                params![project_id],
                |r| r.get::<_, String>(0),
            )
            .unwrap_or_default()
        };
        let cwd = if !repo.is_empty() && Path::new(&repo).is_dir() {
            PathBuf::from(repo)
        } else {
            db::data_dir()
        };
        let mut prompt = String::new();
        prompt
            .push_str("你是严格的代码审查者。请只读审查下面这个任务的改动，对照验收标准找问题。\n");
        prompt.push_str("不要修改任何文件。只输出一个 json 对象，不要 markdown 代码围栏，格式：\n");
        prompt.push_str("{\"summary\":\"一句话结论\",\"verdict\":\"pass|warn|fail\",\"issues\":[{\"severity\":\"high|medium|low\",\"file\":\"路径\",\"message\":\"问题\",\"suggestion\":\"建议\"}]}\n");
        prompt.push_str(&format!(
            "任务：{title}\n\n## 任务说明\n{}\n\n## 验收标准\n{}\n\n",
            trim_text(&spec, 3000),
            trim_text(&acceptance, 1500)
        ));
        prompt.push_str(&format!(
            "## 交接摘要\n{}\n\n",
            handoff["summary_md"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(2500)
                .collect::<String>()
        ));
        prompt.push_str(&format!(
            "## 变更文件统计\n{}\n\n## Diff\n{}\n",
            stat,
            patch.chars().take(30000).collect::<String>()
        ));
        let (bin, extra) = self.codex_launch();
        let out = codex::exec_once(&bin, &extra, &cwd, &prompt, Duration::from_secs(300))?;
        let parsed = parse_review_json(&out).unwrap_or_else(
            || json!({"summary": trim_text(out.trim(), 1200), "verdict": "warn", "issues": []}),
        );
        let c = self.db.lock().unwrap();
        let aid = new_id("art");
        c.execute(
            "INSERT INTO artifacts(id,project_id,task_id,run_id,kind,title,path_or_url,meta_json,created_at) VALUES(?,?,?,?,?,?,?,?,?)",
            params![aid, project_id, task_id, rusqlite::types::Null, "ai_review", "AI 预审", "", parsed.to_string(), now()],
        ).ok();
        let verdict = parsed
            .get("verdict")
            .and_then(|v| v.as_str())
            .unwrap_or("warn")
            .to_string();
        c.execute(
            "UPDATE tasks SET ai_verdict=?,updated_at=? WHERE id=?",
            params![verdict, now(), task_id],
        )
        .ok();
        db::event(
            &c,
            Some(task_id),
            None,
            "ai_review",
            "agent",
            parsed.clone(),
        );
        Ok(json!({"artifact_id": aid, "review": parsed}))
    }

    /// 合并相似候选：标题相同的候选只保留置信度最高的那条，其余标 rejected
    pub fn merge_similar_candidates(&self, project_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let mut merged = 0;
        let rows: Vec<(String, String)> = c
            .prepare("SELECT id, title FROM memories WHERE scope_id=? AND status='candidate' ORDER BY confidence DESC, created_at ASC")
            .and_then(|mut st| st.query_map(params![project_id], |r| Ok((r.get(0)?, r.get::<_, String>(1)?))).map(|it| it.flatten().collect()))
            .unwrap_or_default();
        let mut seen: Vec<String> = Vec::new();
        for (id, title) in rows {
            let norm: String = title
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
                .to_lowercase();
            if seen.contains(&norm) {
                let _ = c.execute(
                    "UPDATE memories SET status='rejected', updated_at=? WHERE id=?",
                    params![now(), id],
                );
                merged += 1;
            } else {
                seen.push(norm);
            }
        }
        json!({"merged": merged})
    }

    // ---------- G 阶段：A2A 双向协作（协作伙伴 / 委派 / 同步） ----------

    pub fn a2a_peers(&self) -> Value {
        let c = self.db.lock().unwrap();
        let mut out: Vec<Value> = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT id,name,url,CASE WHEN LENGTH(COALESCE(token,''))>0 THEN 1 ELSE 0 END,created_at FROM a2a_peers ORDER BY created_at ASC") {
            if let Ok(rows) = st.query_map([], |r| Ok(json!({"id": db::row_str(r,0), "name": db::row_str(r,1), "url": db::row_str(r,2), "token_set": r.get::<_, i64>(3).unwrap_or(0) == 1, "created_at": r.get::<_, i64>(4).unwrap_or(0)}))) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!({"peers": out})
    }

    pub fn a2a_peer_save(&self, p: &Value) -> Result<Value, String> {
        let name = p
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let url = p
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .trim_end_matches('/')
            .to_string();
        if name.is_empty() {
            return Err("伙伴名称不能为空".into());
        }
        if !(url.starts_with("http://127.0.0.1")
            || url.starts_with("http://localhost")
            || url.starts_with("https://"))
        {
            return Err(
                "协作地址只允许本机回环（http://127.0.0.1 或 localhost）或 https://".into(),
            );
        }
        let token = p
            .get("token")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let id_in = p
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let c = self.db.lock().unwrap();
        let id = if id_in.is_empty() {
            let id = db::new_id("peer");
            if token.is_empty() {
                return Err("新建协作伙伴必须填 token".into());
            }
            c.execute(
                "INSERT INTO a2a_peers(id,name,url,token,created_at) VALUES(?,?,?,?,?)",
                params![id, name, url, token, db::now()],
            )
            .map_err(|e| e.to_string())?;
            id
        } else {
            let cur: Option<String> = c
                .query_row(
                    "SELECT token FROM a2a_peers WHERE id=?",
                    params![id_in],
                    |r| r.get(0),
                )
                .ok();
            if cur.is_none() {
                return Err("协作伙伴不存在".into());
            }
            let tok = if token.is_empty() {
                cur.unwrap_or_default()
            } else {
                token
            };
            c.execute(
                "UPDATE a2a_peers SET name=?,url=?,token=? WHERE id=?",
                params![name, url, tok, id_in],
            )
            .map_err(|e| e.to_string())?;
            id_in
        };
        db::audit(
            &c,
            "me",
            "a2a_peer_save",
            &id,
            json!({"name": name, "url": url}),
        );
        Ok(json!({"id": id}))
    }

    pub fn a2a_peer_delete(&self, id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let _ = c.execute("DELETE FROM a2a_peers WHERE id=?", params![id]);
        db::audit(&c, "me", "a2a_peer_delete", id, json!({}));
        json!({"ok": true})
    }

    pub fn a2a_delegate(&self, task_id: &str, peer_id: &str) -> Result<Value, String> {
        let (title, spec, verify, status, url, token) = {
            let c = self.db.lock().unwrap();
            let t = c.query_row(
                "SELECT title, COALESCE(spec_md,''), COALESCE(verify_cmd,''), status FROM tasks WHERE id=? AND deleted_at IS NULL",
                params![task_id],
                |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2), db::row_str(r,3))),
            ).map_err(|_| "任务不存在".to_string())?;
            if t.3 == "running" {
                return Err("任务正在本地运行，先中断再委派".into());
            }
            let peer = c
                .query_row(
                    "SELECT url, token FROM a2a_peers WHERE id=?",
                    params![peer_id],
                    |r| Ok((db::row_str(r, 0), db::row_str(r, 1))),
                )
                .map_err(|_| "协作伙伴不存在".to_string())?;
            (t.0, t.1, t.2, t.3, peer.0, peer.1)
        };
        let _ = status;
        let payload = json!({"title": title, "spec_md": spec, "verify_cmd": verify});
        let resp = crate::a2a::http_json("POST", &format!("{url}/tasks"), &token, Some(&payload))?;
        let remote_id = resp
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if remote_id.is_empty() {
            return Err(format!("对端未返回任务 id: {resp}"));
        }
        {
            let c = self.db.lock().unwrap();
            c.execute(
                "INSERT INTO task_delegations(task_id,peer_id,remote_task_id,remote_status,remote_json,created_at,updated_at) VALUES(?,?,?,'submitted',?,?,?) ON CONFLICT(task_id) DO UPDATE SET peer_id=excluded.peer_id, remote_task_id=excluded.remote_task_id, remote_status='submitted', remote_json=excluded.remote_json, updated_at=excluded.updated_at",
                params![task_id, peer_id, remote_id, resp.to_string(), db::now(), db::now()],
            ).map_err(|e| e.to_string())?;
            let peer_name: String = c
                .query_row(
                    "SELECT name FROM a2a_peers WHERE id=?",
                    params![peer_id],
                    |r| r.get(0),
                )
                .unwrap_or_default();
            c.execute("INSERT INTO a2a_messages(id,direction,peer_id,peer_name,task_id,kind,payload_json,created_at) VALUES(?,'out',?,?,?,'task.delegate',?,?)", params![db::new_id("amsg"), peer_id, peer_name, task_id, json!({"title": title, "remote_task_id": remote_id}).to_string(), db::now()]).ok();
            db::event(
                &c,
                Some(task_id),
                None,
                "a2a_delegate",
                "me",
                json!({"peer": peer_name, "remote_task_id": remote_id}),
            );
            db::audit(
                &c,
                "me",
                "a2a_delegate",
                task_id,
                json!({"peer": peer_name, "remote_task_id": remote_id}),
            );
        }
        self.a2a_task_info(task_id)
    }

    /// H2：后台自动同步所有未终结的委派任务（只在状态变化时写事件/通知）
    pub fn a2a_sync_all(&self) -> usize {
        let rows: Vec<(String, String, String, String, String)> = {
            let c = self.db.lock().unwrap();
            let mut out = Vec::new();
            if let Ok(mut st) = c.prepare(
                "SELECT d.task_id, d.remote_task_id, COALESCE(d.remote_status,''), p.url, p.token FROM task_delegations d JOIN a2a_peers p ON p.id=d.peer_id WHERE COALESCE(d.remote_status,'') NOT IN ('done','cancelled')",
            ) {
                if let Ok(rs) = st.query_map([], |r| {
                    Ok((
                        db::row_str(r, 0),
                        db::row_str(r, 1),
                        db::row_str(r, 2),
                        db::row_str(r, 3),
                        db::row_str(r, 4),
                    ))
                }) {
                    for x in rs.flatten() {
                        out.push(x);
                    }
                }
            }
            out
        };
        let mut changed = 0;
        for (task_id, remote_id, old_status, url, token) in rows {
            let resp = match crate::a2a::http_json(
                "GET",
                &format!("{url}/tasks/{remote_id}"),
                &token,
                None,
            ) {
                Ok(r) => r,
                Err(_) => continue,
            };
            let rstatus = resp
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string();
            {
                let c = self.db.lock().unwrap();
                let _ = c.execute(
                    "UPDATE task_delegations SET remote_status=?, remote_json=?, updated_at=? WHERE task_id=?",
                    params![rstatus, resp.to_string(), now(), task_id],
                );
            }
            if rstatus != old_status {
                changed += 1;
                let title: String = {
                    let c = self.db.lock().unwrap();
                    c.query_row(
                        "SELECT title FROM tasks WHERE id=?",
                        params![task_id],
                        |r| r.get(0),
                    )
                    .unwrap_or_default()
                };
                let text = format!("委派任务「{title}」对端状态：{} → {}", old_status, rstatus);
                if let Ok(c) = self.db.lock() {
                    db::event(
                        &c,
                        Some(&task_id),
                        None,
                        "a2a_remote_update",
                        "system",
                        json!({"old": old_status, "new": rstatus, "remote_task_id": remote_id}),
                    );
                    db::audit(
                        &c,
                        "system",
                        "a2a_remote_update",
                        &task_id,
                        json!({"old": old_status, "new": rstatus}),
                    );
                }
                let _ = crate::os_notify("FlowLens · 委派状态更新", &text);
                fire_webhook(&self.db, "a2a_remote_update", Some(&task_id), &text);
            }
        }
        changed
    }

    pub fn a2a_sync(&self, task_id: &str) -> Result<Value, String> {
        let (remote_id, url, token) = {
            let c = self.db.lock().unwrap();
            c.query_row(
                "SELECT d.remote_task_id, p.url, p.token FROM task_delegations d JOIN a2a_peers p ON p.id=d.peer_id WHERE d.task_id=?",
                params![task_id],
                |r| Ok((db::row_str(r,0), db::row_str(r,1), db::row_str(r,2))),
            ).map_err(|_| "该任务还没有对外委派记录".to_string())?
        };
        let resp = crate::a2a::http_json("GET", &format!("{url}/tasks/{remote_id}"), &token, None)?;
        let rstatus = resp
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();
        {
            let c = self.db.lock().unwrap();
            c.execute("UPDATE task_delegations SET remote_status=?, remote_json=?, updated_at=? WHERE task_id=?", params![rstatus, resp.to_string(), db::now(), task_id]).map_err(|e| e.to_string())?;
            db::event(
                &c,
                Some(task_id),
                None,
                "a2a_sync",
                "me",
                json!({"remote_task_id": remote_id, "remote_status": rstatus}),
            );
        }
        self.a2a_task_info(task_id)
    }

    pub fn a2a_task_info(&self, task_id: &str) -> Result<Value, String> {
        let c = self.db.lock().unwrap();
        let delegation: Option<Value> = c.query_row(
            "SELECT d.peer_id, p.name, p.url, d.remote_task_id, d.remote_status, d.remote_json, d.updated_at FROM task_delegations d LEFT JOIN a2a_peers p ON p.id=d.peer_id WHERE d.task_id=?",
            params![task_id],
            |r| Ok(json!({"peer_id": db::row_str(r,0), "peer_name": db::row_str(r,1), "peer_url": db::row_str(r,2), "remote_task_id": db::row_str(r,3), "remote_status": db::row_str(r,4), "remote": db::row_json(r,5, json!({})), "updated_at": r.get::<_, i64>(6).unwrap_or(0)})),
        ).ok();
        let mut messages: Vec<Value> = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT id,direction,peer_name,kind,payload_json,created_at FROM a2a_messages WHERE task_id=? ORDER BY created_at DESC LIMIT 30") {
            if let Ok(rows) = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "direction": db::row_str(r,1), "peer_name": db::row_str(r,2), "kind": db::row_str(r,3), "payload": db::row_json(r,4, json!({})), "created_at": r.get::<_, i64>(5).unwrap_or(0)}))) {
                for x in rows.flatten() { messages.push(x); }
            }
        }
        Ok(json!({"delegation": delegation, "messages": messages}))
    }

    pub fn task_detail(&self, task_id: &str) -> Result<Value, String> {
        let c = self.db.lock().unwrap();
        let task: Value = c
            .query_row(
                "SELECT t.id,t.project_id,t.parent_id,t.title,t.status,t.role_id,t.spec_md,t.acceptance_json,t.verify_cmd,t.budget_tokens,t.blocker_reason,t.created_at,t.started_at,t.done_at,r.name,r.sandbox,t.sort,t.archived_at,COALESCE(t.pr_url,''),COALESCE(t.pr_state,'') FROM tasks t LEFT JOIN roles r ON r.id=t.role_id WHERE t.id=? AND t.deleted_at IS NULL",
                params![task_id],
                |r| Ok(json!({"id": db::row_str(r,0), "project_id": db::row_str(r,1), "parent_id": r.get::<_, Option<String>>(2).ok().flatten(), "title": db::row_str(r,3), "status": db::row_str(r,4), "role_id": db::row_str(r,5), "spec_md": db::row_str(r,6), "acceptance": db::row_json(r,7, json!([])), "verify_cmd": r.get::<_, Option<String>>(8).ok().flatten(), "budget_tokens": r.get::<_, Option<i64>>(9).ok().flatten(), "blocker_reason": r.get::<_, Option<String>>(10).ok().flatten(), "created_at": r.get::<_, i64>(11).unwrap_or(0), "started_at": r.get::<_, Option<i64>>(12).ok().flatten(), "done_at": r.get::<_, Option<i64>>(13).ok().flatten(), "role_name": db::row_str(r,14), "sandbox": db::row_str(r,15), "sort": r.get::<_, i64>(16).unwrap_or(0), "archived_at": r.get::<_, Option<i64>>(17).ok().flatten(), "pr_url": db::row_str(r,18), "pr_state": db::row_str(r,19)})),
            )
            .map_err(|_| "任务不存在".to_string())?;
        let runs: Vec<Value> = {
            let mut st = c.prepare("SELECT id,attempt,status,started_at,ended_at,exit_reason,tokens_in,tokens_out,tokens_cached,thread_id,branch,worktree,context_pack_id,pid FROM task_runs WHERE task_id=? ORDER BY attempt DESC").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "attempt": r.get::<_, i64>(1).unwrap_or(0), "status": db::row_str(r,2), "started_at": r.get::<_, Option<i64>>(3).ok().flatten(), "ended_at": r.get::<_, Option<i64>>(4).ok().flatten(), "exit_reason": r.get::<_, Option<String>>(5).ok().flatten(), "tokens_in": r.get::<_, i64>(6).unwrap_or(0), "tokens_out": r.get::<_, i64>(7).unwrap_or(0), "tokens_cached": r.get::<_, i64>(8).unwrap_or(0), "thread_id": r.get::<_, Option<String>>(9).ok().flatten(), "branch": r.get::<_, Option<String>>(10).ok().flatten(), "worktree": r.get::<_, Option<String>>(11).ok().flatten(), "context_pack_id": r.get::<_, Option<String>>(12).ok().flatten(), "pid": r.get::<_, Option<i64>>(13).ok().flatten()}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let events: Vec<Value> = {
            let mut st = c.prepare("SELECT id,kind,actor,payload_json,at,run_id FROM task_events WHERE task_id=? ORDER BY id DESC LIMIT 300").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": r.get::<_, i64>(0).unwrap_or(0), "kind": db::row_str(r,1), "actor": db::row_str(r,2), "payload": db::row_json(r,3, json!({})), "at": r.get::<_, i64>(4).unwrap_or(0), "run_id": db::row_str(r,5)}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let handoffs: Vec<Value> = {
            let mut st = c.prepare("SELECT id,run_id,summary_md,files_json,tests_json,context_tokens,created_at FROM handoffs WHERE task_id=? ORDER BY created_at DESC LIMIT 5").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "run_id": db::row_str(r,1), "summary_md": db::row_str(r,2), "files": db::row_json(r,3, json!([])), "tests": db::row_json(r,4, json!({})), "context_tokens": r.get::<_, i64>(5).unwrap_or(0), "created_at": r.get::<_, i64>(6).unwrap_or(0)}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let approvals: Vec<Value> = {
            let mut st = c.prepare("SELECT id,rpc_id,kind,request_json,risk,status,decided_at,created_at,run_id FROM approvals WHERE task_id=? ORDER BY created_at DESC LIMIT 30").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "rpc_id": r.get::<_, Option<i64>>(1).ok().flatten(), "kind": db::row_str(r,2), "request": db::row_json(r,3, json!({})), "risk": db::row_str(r,4), "status": db::row_str(r,5), "decided_at": r.get::<_, Option<i64>>(6).ok().flatten(), "created_at": r.get::<_, i64>(7).unwrap_or(0), "run_id": db::row_str(r,8)}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let packs: Vec<Value> = {
            let mut st = c.prepare("SELECT id,version,sections_json,memory_ids_json,token_est,created_at FROM context_packs WHERE task_id=? ORDER BY created_at DESC LIMIT 5").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "version": r.get::<_, i64>(1).unwrap_or(1), "sections": db::row_json(r,2, json!({})), "memory_ids": db::row_json(r,3, json!([])), "token_est": r.get::<_, i64>(4).unwrap_or(0), "created_at": r.get::<_, i64>(5).unwrap_or(0)}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let children: Vec<Value> = {
            let mut st = c.prepare("SELECT id,title,status FROM tasks WHERE parent_id=? AND deleted_at IS NULL ORDER BY sort ASC, created_at ASC").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "title": db::row_str(r,1), "status": db::row_str(r,2)}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let artifacts: Vec<Value> = {
            let mut st = c.prepare("SELECT id,run_id,kind,title,meta_json,created_at FROM artifacts WHERE task_id=? ORDER BY created_at DESC, id DESC LIMIT 12").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "run_id": db::row_str(r,1), "kind": db::row_str(r,2), "title": db::row_str(r,3), "meta": db::row_json(r,4, json!({})), "created_at": r.get::<_, i64>(5).unwrap_or(0)}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let events_total: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM task_events WHERE task_id=?",
                params![task_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let dependencies: Vec<Value> = {
            let mut st = c.prepare("SELECT t.id,t.title,t.status FROM task_links l JOIN tasks t ON t.id=l.child_id WHERE l.parent_id=? AND l.kind='depends' AND t.deleted_at IS NULL ORDER BY t.created_at").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "title": db::row_str(r,1), "status": db::row_str(r,2)}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let dependents: Vec<Value> = {
            let mut st = c.prepare("SELECT t.id,t.title,t.status FROM task_links l JOIN tasks t ON t.id=l.parent_id WHERE l.child_id=? AND l.kind='depends' AND t.deleted_at IS NULL ORDER BY t.created_at").map_err(|e| e.to_string())?;
            let it = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "title": db::row_str(r,1), "status": db::row_str(r,2)}))).map_err(|e| e.to_string())?;
            it.flatten().collect()
        };
        let delegation: Option<Value> = c
            .query_row(
                "SELECT d.peer_id, p.name, p.url, d.remote_task_id, d.remote_status, d.remote_json, d.updated_at FROM task_delegations d LEFT JOIN a2a_peers p ON p.id=d.peer_id WHERE d.task_id=?",
                params![task_id],
                |r| Ok(json!({"peer_id": db::row_str(r,0), "peer_name": db::row_str(r,1), "peer_url": db::row_str(r,2), "remote_task_id": db::row_str(r,3), "remote_status": db::row_str(r,4), "remote": db::row_json(r,5, json!({})), "updated_at": r.get::<_, i64>(6).unwrap_or(0)})),
            )
            .ok();
        let a2a_messages: Vec<Value> = {
            let mut out = Vec::new();
            if let Ok(mut st) = c.prepare("SELECT id,direction,peer_name,kind,payload_json,created_at FROM a2a_messages WHERE task_id=? ORDER BY created_at DESC LIMIT 30") {
                if let Ok(rows) = st.query_map(params![task_id], |r| Ok(json!({"id": db::row_str(r,0), "direction": db::row_str(r,1), "peer_name": db::row_str(r,2), "kind": db::row_str(r,3), "payload": db::row_json(r,4, json!({})), "created_at": r.get::<_, i64>(5).unwrap_or(0)}))) {
                    for x in rows.flatten() { out.push(x); }
                }
            }
            out
        };
        Ok(
            json!({"task": task, "runs": runs, "events": events, "events_total": events_total, "handoffs": handoffs, "approvals": approvals, "context_packs": packs, "children": children, "artifacts": artifacts, "dependencies": dependencies, "dependents": dependents, "delegation": delegation, "a2a_messages": a2a_messages}),
        )
    }

    /// 事件分页：返回比 before_id 更早的一页事件（含总数）
    pub fn task_events(&self, task_id: &str, before_id: Option<i64>, limit: i64) -> Value {
        let limit = limit.clamp(1, 1000);
        let c = self.db.lock().unwrap();
        let total: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM task_events WHERE task_id=?",
                params![task_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let mut out: Vec<Value> = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT id,kind,actor,payload_json,at,run_id FROM task_events WHERE task_id=? AND (?2 IS NULL OR id < ?2) ORDER BY id DESC LIMIT ?3") {
            if let Ok(rows) = st.query_map(params![task_id, before_id, limit], |r| {
                Ok(json!({"id": r.get::<_, i64>(0).unwrap_or(0), "kind": db::row_str(r, 1), "actor": db::row_str(r, 2), "payload": db::row_json(r, 3, json!({})), "at": r.get::<_, i64>(4).unwrap_or(0), "run_id": db::row_str(r, 5)}))
            }) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!({"events": out, "total": total})
    }

    // ---------- 审批与记忆 ----------

    pub fn approvals(&self, pending_only: bool) -> Value {
        let c = self.db.lock().unwrap();
        let sql = if pending_only {
            "SELECT a.id,a.task_id,a.run_id,a.kind,a.request_json,a.risk,a.status,a.created_at,t.title FROM approvals a LEFT JOIN tasks t ON t.id=a.task_id WHERE a.status='pending' ORDER BY a.created_at DESC"
        } else {
            "SELECT a.id,a.task_id,a.run_id,a.kind,a.request_json,a.risk,a.status,a.created_at,t.title FROM approvals a LEFT JOIN tasks t ON t.id=a.task_id ORDER BY a.created_at DESC LIMIT 100"
        };
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare(sql) {
            if let Ok(rows) = st.query_map([], |r| Ok(json!({"id": db::row_str(r,0), "task_id": db::row_str(r,1), "run_id": db::row_str(r,2), "kind": db::row_str(r,3), "request": db::row_json(r,4, json!({})), "risk": db::row_str(r,5), "status": db::row_str(r,6), "created_at": r.get::<_, i64>(7).unwrap_or(0), "task_title": db::row_str(r,8)}))) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    pub fn memories(&self, project_id: Option<&str>, status: Option<&str>) -> Value {
        let _ = status;
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT id,scope,scope_id,kind,key,title,content,status,confidence,pinned,evidence_json,source_run_id,use_count,last_used_at,created_at,updated_at,supersedes_id FROM memories WHERE (?1 IS NULL OR scope_id=?1 OR scope='global') AND (?2 IS NULL OR status=?2) ORDER BY CASE status WHEN 'candidate' THEN 0 WHEN 'active' THEN 1 ELSE 2 END, pinned DESC, updated_at DESC LIMIT 300") {
            if let Ok(rows) = st.query_map(params![project_id, status], |r| Ok(json!({"id": db::row_str(r,0), "scope": db::row_str(r,1), "scope_id": db::row_str(r,2), "kind": db::row_str(r,3), "key": db::row_str(r,4), "title": db::row_str(r,5), "content": db::row_str(r,6), "status": db::row_str(r,7), "confidence": r.get::<_, f64>(8).unwrap_or(0.5), "pinned": r.get::<_, i64>(9).unwrap_or(0) != 0, "evidence": db::row_json(r,10, json!([])), "source_run_id": r.get::<_, Option<String>>(11).ok().flatten(), "use_count": r.get::<_, i64>(12).unwrap_or(0), "last_used_at": r.get::<_, Option<i64>>(13).ok().flatten(), "created_at": r.get::<_, i64>(14).unwrap_or(0), "updated_at": r.get::<_, Option<i64>>(15).ok().flatten(), "supersedes_id": r.get::<_, Option<String>>(16).ok().flatten(), "decay_score": decay_score(r.get::<_, f64>(8).unwrap_or(0.5), r.get::<_, i64>(12).unwrap_or(0), r.get::<_, Option<i64>>(13).ok().flatten().unwrap_or(r.get::<_, i64>(14).unwrap_or(0))) }))) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    /// 把已有的 Markdown 记忆/规约文件导入记忆库：每个标题一段 → 一条生效记忆；重复的跳过
    /// path 可以是单个 .md，也可以是一个目录（读目录下所有 .md，不递归）
    pub fn import_memories_md(&self, p: &Value) -> Result<Value, String> {
        let raw = p
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if raw.is_empty() {
            return Err("请填写 Markdown 文件或目录的路径".into());
        }
        let path = expand_tilde(&raw);
        if !path.exists() {
            return Err(format!("路径不存在：{}", path.display()));
        }
        let mut files: Vec<PathBuf> = vec![];
        if path.is_dir() {
            let mut list: Vec<PathBuf> = std::fs::read_dir(&path)
                .map_err(|e| format!("读目录失败: {e}"))?
                .flatten()
                .map(|e| e.path())
                .filter(|f| {
                    f.is_file()
                        && f.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("md"))
                            .unwrap_or(false)
                        && !f
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| n.starts_with('.') || n.contains(".bak"))
                            .unwrap_or(true)
                })
                .collect();
            list.sort();
            files = list;
        } else {
            files.push(path);
        }
        if files.is_empty() {
            return Err("这个目录里没有 .md 文件".into());
        }
        let mut created = 0i64;
        let mut skipped = 0i64;
        let mut files_read = 0i64;
        let mut titles: Vec<String> = vec![];
        let mut scope = p
            .get("scope")
            .and_then(|v| v.as_str())
            .unwrap_or("global")
            .to_string();
        if scope != "project" {
            scope = "global".into();
        }
        let scope_id = p
            .get("scope_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        for f in &files {
            let Ok(text) = std::fs::read_to_string(f) else {
                continue;
            };
            files_read += 1;
            let fname = f
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("memory.md")
                .to_string();
            for (title, content) in split_md_sections(&text) {
                let key = trim_text(&title, 60);
                let dup: bool = {
                    let c = self.db.lock().unwrap();
                    c.query_row(
                        "SELECT COUNT(*) FROM memories WHERE title=? AND content=?",
                        params![title, content],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0)
                        > 0
                };
                if dup {
                    skipped += 1;
                    continue;
                }
                let kind = {
                    let probe = format!("{title} {content}");
                    if probe.contains("坑") || probe.contains("踩坑") || probe.contains("事故")
                    {
                        "pitfall"
                    } else if probe.contains("铁律")
                        || probe.contains("约定")
                        || probe.contains("规约")
                        || probe.contains("规范")
                        || probe.contains("口径")
                    {
                        "convention"
                    } else if probe.contains("拍板")
                        || probe.contains("决策")
                        || probe.contains("决定")
                    {
                        "decision"
                    } else if probe.contains("偏好") || probe.contains("口味") {
                        "fact"
                    } else {
                        "fact"
                    }
                };
                let id = new_id("mem");
                let c = self.db.lock().unwrap();
                c.execute(
                    "INSERT INTO memories(id,scope,scope_id,kind,key,title,content,status,confidence,evidence_json,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
                    params![id, scope, if scope == "global" { "" } else { scope_id.as_str() }, kind, key, title, content, "active", 0.8, json!([format!("md:{fname}")]).to_string(), now(), now()],
                ).map_err(|e| format!("写入记忆失败: {e}"))?;
                db::audit(
                    &c,
                    "human",
                    "memory_import_md",
                    &id,
                    json!({"file": fname, "title": title}),
                );
                drop(c);
                created += 1;
                titles.push(title);
            }
        }
        Ok(json!({"created": created, "skipped": skipped, "files": files_read, "titles": titles}))
    }

    pub fn add_memory(&self, p: &Value) -> Result<Value, String> {
        let content = p
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if content.is_empty() {
            return Err("记忆内容不能为空".into());
        }
        let scope_id = p
            .get("scope_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let kind = p
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("fact")
            .to_string();
        let key = p
            .get("key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let key = if key.is_empty() {
            slugify(p.get("title").and_then(|v| v.as_str()).unwrap_or("mem"))
        } else {
            key
        };
        let title = p
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let title = if title.is_empty() {
            trim_text(&content, 40)
        } else {
            title
        };
        let id = new_id("mem");
        let supersedes = p
            .get("supersedes_id")
            .and_then(|v| v.as_str())
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string());
        let c = self.db.lock().unwrap();
        c.execute(
            "INSERT INTO memories(id,scope,scope_id,kind,key,title,content,status,confidence,evidence_json,source_run_id,supersedes_id,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            params![id, p.get("scope").and_then(|v| v.as_str()).unwrap_or("project"), scope_id, kind, key, title, content,
                p.get("status").and_then(|v| v.as_str()).unwrap_or("candidate"), 0.7,
                p.get("evidence").cloned().unwrap_or(json!([])).to_string(), p.get("source_run_id").and_then(|v| v.as_str()), supersedes, now(), now()],
        ).map_err(|e| format!("写入记忆失败: {e}"))?;
        if let Some(old) = &supersedes {
            let _ = c.execute(
                "UPDATE memories SET status='superseded', updated_at=? WHERE id=? AND id<>?",
                params![now(), old, id],
            );
        }
        db::audit(
            &c,
            "human",
            "memory_create",
            &id,
            json!({"kind": kind, "title": title}),
        );
        Ok(json!({"id": id}))
    }

    pub fn set_memory_status(&self, id: &str, status: &str) -> Result<(), String> {
        if !["candidate", "active", "rejected", "expired"].contains(&status) {
            return Err("非法状态".into());
        }
        let c = self.db.lock().unwrap();
        c.execute(
            "UPDATE memories SET status=?, updated_at=? WHERE id=?",
            params![status, now(), id],
        )
        .map_err(|e| e.to_string())?;
        db::audit(&c, "human", "memory_status", id, json!({"status": status}));
        Ok(())
    }

    pub fn save_handoff_as_memory(
        &self,
        task_id: &str,
        kind: &str,
        title: &str,
        content: &str,
    ) -> Result<Value, String> {
        let (pid, run_id) = {
            let c = self.db.lock().unwrap();
            let r = c.query_row("SELECT project_id, COALESCE((SELECT id FROM task_runs WHERE task_id=? ORDER BY attempt DESC LIMIT 1),'') FROM tasks WHERE id=?", params![task_id, task_id], |r| Ok((db::row_str(r,0), db::row_str(r,1)))).map_err(|_| "任务不存在".to_string())?;
            r
        };
        self.add_memory(&json!({"scope":"project","scope_id":pid,"kind":kind,"title":title,"content":content,"status":"candidate","source_run_id":run_id,"evidence":[format!("run:{run_id}"), format!("task:{task_id}")]}))
    }

    pub fn runs(&self, limit: i64) -> Value {
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare("SELECT r.id,r.task_id,r.attempt,r.status,r.started_at,r.ended_at,r.tokens_in,r.tokens_out,r.tokens_cached,r.exit_reason,r.branch,t.title FROM task_runs r LEFT JOIN tasks t ON t.id=r.task_id ORDER BY r.started_at DESC LIMIT ?1") {
            if let Ok(rows) = st.query_map(params![limit], |r| Ok(json!({"id": db::row_str(r,0), "task_id": db::row_str(r,1), "attempt": r.get::<_, i64>(2).unwrap_or(0), "status": db::row_str(r,3), "started_at": r.get::<_, Option<i64>>(4).ok().flatten(), "ended_at": r.get::<_, Option<i64>>(5).ok().flatten(), "tokens_in": r.get::<_, i64>(6).unwrap_or(0), "tokens_out": r.get::<_, i64>(7).unwrap_or(0), "tokens_cached": r.get::<_, i64>(8).unwrap_or(0), "exit_reason": r.get::<_, Option<String>>(9).ok().flatten(), "branch": r.get::<_, Option<String>>(10).ok().flatten(), "title": db::row_str(r,11)}))) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }

    pub fn audit_log(&self, limit: i64) -> Value {
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT at,actor,action,target,detail_json FROM audit_log ORDER BY id DESC LIMIT ?1",
        ) {
            if let Ok(rows) = st.query_map(params![limit], |r| Ok(json!({"at": r.get::<_, i64>(0).unwrap_or(0), "actor": db::row_str(r,1), "action": db::row_str(r,2), "target": db::row_str(r,3), "detail": db::row_json(r,4, json!({}))}))) {
                for x in rows.flatten() { out.push(x); }
            }
        }
        json!(out)
    }
}

// ============================================================
// v2：设置 / 路径 / 需求对话（追加实现，不改上面已有逻辑）
// ============================================================

/// 从模型回复里提取 ```flc-tasks 代码块：返回（去掉代码块后的正文, 任务提案列表）。
/// 代码块不存在或 JSON 坏了都不报错——正文原样保留，提案为空，避免把用户的对话搞丢。
/// 归一记忆类型（中文也认）
/// 记忆有效分：置信度 × 被引用加成 × 时间衰减（120 天半衰期量级）
fn decay_score(conf: f64, use_count: i64, last_used: i64) -> f64 {
    let days = ((now() - last_used).max(0) as f64) / 86400.0;
    let base = conf * (0.6 + 0.4 * (use_count.min(10) as f64) / 10.0) * (-days / 120.0).exp();
    (base * 1000.0).round() / 1000.0
}

/// C1：保存任务的依赖边（depends_on：前置任务 id 列表）。只接受同项目、未删除、非自身的任务
fn save_deps(c: &Connection, task_id: &str, deps: Option<&Value>) {
    let Some(arr) = deps.and_then(|v| v.as_array()) else {
        return;
    };
    let _ = c.execute(
        "DELETE FROM task_links WHERE parent_id=? AND kind='depends'",
        params![task_id],
    );
    let project_id: String = c
        .query_row(
            "SELECT project_id FROM tasks WHERE id=?",
            params![task_id],
            |r| r.get(0),
        )
        .unwrap_or_default();
    for item in arr {
        let Some(dep) = item.as_str() else { continue };
        if dep == task_id || dep.is_empty() {
            continue;
        }
        let ok: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE id=? AND project_id=? AND deleted_at IS NULL",
                params![dep, project_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if ok == 0 {
            continue;
        }
        // 防止环：如果 dep 已经（直接或间接）依赖 task_id 则跳过
        let mut cur = vec![dep.to_string()];
        let mut seen: Vec<String> = Vec::new();
        let mut cyclic = false;
        while let Some(x) = cur.pop() {
            if x == task_id {
                cyclic = true;
                break;
            }
            if seen.contains(&x) {
                continue;
            }
            seen.push(x.clone());
            if let Ok(mut st) =
                c.prepare("SELECT child_id FROM task_links WHERE parent_id=? AND kind='depends'")
            {
                if let Ok(it) = st.query_map(params![x], |r| r.get::<_, String>(0)) {
                    for y in it.flatten() {
                        cur.push(y);
                    }
                }
            }
        }
        if cyclic {
            continue;
        }
        let _ = c.execute(
            "INSERT OR IGNORE INTO task_links(parent_id,child_id,kind) VALUES(?,?,'depends')",
            params![task_id, dep],
        );
    }
}

/// C1：某任务完成/取消后，检查依赖它的任务；前置全部为 done/cancelled 时，todo → ready
fn unlock_dependents(c: &Connection, finished_id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let dependents: Vec<String> = c
        .prepare("SELECT parent_id FROM task_links WHERE child_id=? AND kind='depends'")
        .and_then(|mut st| {
            st.query_map(params![finished_id], |r| r.get(0))
                .map(|it| it.flatten().collect())
        })
        .unwrap_or_default();
    for dep_task in dependents {
        let pending: i64 = c
            .query_row("SELECT COUNT(*) FROM task_links l JOIN tasks d ON d.id=l.child_id WHERE l.parent_id=? AND l.kind='depends' AND d.deleted_at IS NULL AND d.status NOT IN ('done','cancelled')", params![dep_task], |r| r.get(0))
            .unwrap_or(0);
        if pending > 0 {
            continue;
        }
        let changed = c.execute("UPDATE tasks SET status='ready', blocker_reason=NULL, updated_at=? WHERE id=? AND status='todo' AND deleted_at IS NULL", params![now(), dep_task]).unwrap_or(0);
        if changed > 0 {
            db::event(
                c,
                Some(&dep_task),
                None,
                "dependencies_unlocked",
                "system",
                json!({"unlocked_by": finished_id}),
            );
            out.push(dep_task);
        }
    }
    out
}

// ===================== D3：凭据引用、脱敏、技能白名单、webhook =====================

fn creds_file() -> PathBuf {
    db::data_dir().join("credentials.json")
}

/// 凭据库：只存在数据目录的 credentials.json（0600），数据库只存 <ref:NAME>
pub fn creds_read() -> serde_json::Map<String, Value> {
    std::fs::read_to_string(creds_file())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn creds_write(m: &serde_json::Map<String, Value>) -> Result<(), String> {
    let dir = db::data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建数据目录失败：{e}"))?;
    let p = creds_file();
    std::fs::write(
        &p,
        serde_json::to_string_pretty(&Value::Object(m.clone())).unwrap(),
    )
    .map_err(|e| format!("写凭据文件失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn cred_set(name: &str, value: &str) -> Result<(), String> {
    let n = name.trim();
    if n.is_empty()
        || n.len() > 64
        || !n
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
    {
        return Err("凭据名只能用字母、数字、_ - .，长度 1–64".into());
    }
    if value.is_empty() {
        return Err("凭据值不能为空".into());
    }
    let mut m = creds_read();
    m.insert(n.to_string(), json!(value));
    creds_write(&m)
}

pub fn cred_delete(name: &str) -> Result<(), String> {
    let mut m = creds_read();
    if m.remove(name).is_none() {
        return Err(format!("凭据不存在：{name}"));
    }
    creds_write(&m)
}

/// 列表只回名字与掩码，不回明文
pub fn cred_list() -> Value {
    let m = creds_read();
    let mut arr: Vec<Value> = m
        .iter()
        .map(|(k, v)| {
            let s = v.as_str().unwrap_or("");
            let n = s.chars().count();
            let tail: String = s.chars().skip(n.saturating_sub(4)).collect();
            json!({"name": k, "len": n, "masked": format!("••••{tail}")})
        })
        .collect();
    arr.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    json!(arr)
}

fn secret_pairs() -> Vec<(String, String)> {
    let mut m: Vec<(String, String)> = creds_read()
        .into_iter()
        .filter_map(|(k, v)| Some((k, v.as_str()?.to_string())))
        .filter(|(_, v)| v.chars().count() >= 4)
        .collect();
    m.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    m
}

/// 把 <ref:NAME> 换成真实值：只在拼给模型的提示词时用，结果不落库
pub fn resolve_refs(text: &str) -> String {
    if !text.contains("<ref:") {
        return text.to_string();
    }
    let mut out = text.to_string();
    for (k, v) in creds_read() {
        if let Some(val) = v.as_str() {
            if !val.is_empty() {
                out = out.replace(&format!("<ref:{k}>"), val);
            }
        }
    }
    out
}

/// 入库前把已知凭据明文换成 <ref:NAME>，保证字面量不进数据库
pub fn sanitize_secrets(text: &str) -> String {
    let mut out = text.to_string();
    for (k, v) in secret_pairs() {
        if out.contains(&v) {
            out = out.replace(&v, &format!("<ref:{k}>"));
        }
    }
    out
}

/// 脱敏：导出/日志把已知凭据明文打码
pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    for (k, v) in secret_pairs() {
        out = out.replace(&v, &format!("••••{k}"));
    }
    out
}

/// 规范化技能/插件白名单文本：逗号/空白分隔，去重保序
pub fn norm_list(raw: &str) -> String {
    let mut seen: Vec<String> = Vec::new();
    for tok in raw.split(|ch: char| ch == ',' || ch == '，' || ch.is_whitespace()) {
        let t = tok.trim();
        if !t.is_empty() && !seen.iter().any(|x| x == t) {
            seen.push(t.to_string());
        }
    }
    seen.join(", ")
}

/// 同步发一条 webhook（curl），结果写 webhook_sent 事件；供 CLI 测试用
pub fn fire_webhook_sync(
    db: &Arc<Mutex<Connection>>,
    kind: &str,
    task_id: Option<&str>,
    text: &str,
) {
    let (url, title, link) = {
        let c = match db.lock() {
            Ok(c) => c,
            Err(_) => return,
        };
        let url = get_setting_raw(&c, "webhook_url").unwrap_or_default();
        if url.trim().is_empty() {
            return;
        }
        let title = task_id
            .and_then(|id| {
                c.query_row("SELECT title FROM tasks WHERE id=?", params![id], |r| {
                    r.get::<_, String>(0)
                })
                .ok()
            })
            .unwrap_or_default();
        let link = task_id
            .map(|id| format!("flowlens-codex://task/{id}"))
            .unwrap_or_default();
        (url.trim().to_string(), title, link)
    };
    let line = format!("【FlowLens】{text}");
    let body = json!({
        "event": kind, "text": line, "title": title, "task_id": task_id.unwrap_or(""), "link": link,
        "msg_type": "text", "content": {"text": format!("{line}\n{link}")}
    })
    .to_string();
    let mut ok = false;
    let mut code = String::new();
    let mut err = String::new();
    match std::process::Command::new("curl")
        .args([
            "-sS",
            "-m",
            "8",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            url.as_str(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(mut ch) => {
            if let Some(mut si) = ch.stdin.take() {
                use std::io::Write;
                let _ = si.write_all(body.as_bytes());
            }
            match ch.wait_with_output() {
                Ok(o) => {
                    code = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    ok = code.starts_with('2');
                    if !ok {
                        err = String::from_utf8_lossy(&o.stderr)
                            .trim()
                            .chars()
                            .take(200)
                            .collect();
                    }
                }
                Err(e) => err = e.to_string(),
            }
        }
        Err(e) => err = e.to_string(),
    }
    if let Ok(c) = db.lock() {
        db::event(
            &c,
            task_id,
            None,
            "webhook_sent",
            "system",
            json!({"event": kind, "ok": ok, "status": code, "error": err}),
        );
    }
}

/// 异步发 webhook：不阻塞任务主流程
pub fn fire_webhook(db: &Arc<Mutex<Connection>>, kind: &str, task_id: Option<&str>, text: &str) {
    // 调用方可能正持有数据库锁（review/阻塞分支里），这里只用 try_lock 探测；
    // 探测不到就交给后台线程自己读设置，绝不能同步再 lock（会自锁死）
    let has_url = match db.try_lock() {
        Ok(c) => get_setting_raw(&c, "webhook_url")
            .map(|u| !u.trim().is_empty())
            .unwrap_or(false),
        Err(_) => true,
    };
    if !has_url {
        return;
    }
    let db = db.clone();
    let kind = kind.to_string();
    let task_id = task_id.map(|s| s.to_string());
    let text = text.to_string();
    std::thread::spawn(move || fire_webhook_sync(&db, &kind, task_id.as_deref(), &text));
}

/// D3：GitHub PR —— 把任务分支推到 origin 并用 gh 建 PR；缺 gh/远端时返回可读降级提示（不抛底）
pub fn pr_create(db: &Arc<Mutex<Connection>>, task_id: &str) -> Result<Value, String> {
    let (repo, branch, default_branch, title, spec) = {
        let c = db.lock().map_err(|_| "数据库锁异常".to_string())?;
        let row = c
            .query_row(
                "SELECT p.repo_path,p.default_branch,t.title,COALESCE(t.spec_md,'') FROM tasks t JOIN projects p ON p.id=t.project_id WHERE t.id=? AND t.deleted_at IS NULL",
                params![task_id],
                |r| {
                    Ok((
                        db::row_str(r, 0),
                        db::row_str(r, 1),
                        db::row_str(r, 2),
                        db::row_str(r, 3),
                    ))
                },
            )
            .map_err(|_| "任务不存在".to_string())?;
        let branch: Option<String> = c
            .query_row(
                "SELECT branch FROM task_runs WHERE task_id=? AND branch IS NOT NULL AND branch<>'' ORDER BY attempt DESC LIMIT 1",
                params![task_id],
                |r| r.get(0),
            )
            .ok();
        let Some(branch) = branch else {
            return Err("该任务还没有运行分支（先派发跑过一次再建 PR）".to_string());
        };
        let base = if row.1.is_empty() {
            "main".to_string()
        } else {
            row.1
        };
        (row.0, branch, base, row.2, row.3)
    };
    let remote = std::process::Command::new("git")
        .args(["-C", &repo, "remote"])
        .output()
        .map_err(|e| format!("执行 git 失败：{e}"))?;
    if !String::from_utf8_lossy(&remote.stdout)
        .lines()
        .any(|l| l.trim() == "origin")
    {
        return Err(
            "仓库未配置 git 远端 origin，PR 功能已降级：先 git remote add origin <GitHub 仓库地址>"
                .to_string(),
        );
    }
    if std::process::Command::new("gh")
        .arg("--version")
        .output()
        .is_err()
    {
        return Err(
            "未安装 gh（GitHub CLI），PR 功能已降级：brew install gh && gh auth login 后重试"
                .to_string(),
        );
    }
    let push = std::process::Command::new("git")
        .args(["-C", &repo, "push", "-u", "origin", &branch])
        .output()
        .map_err(|e| format!("推送分支失败：{e}"))?;
    if !push.status.success() {
        let err: String = String::from_utf8_lossy(&push.stderr)
            .trim()
            .chars()
            .take(300)
            .collect();
        return Err(format!("推送分支失败：{err}"));
    }
    let body = format!("{spec}\n\n- 任务：{task_id}\n- 分支：{branch}");
    let out = std::process::Command::new("gh")
        .current_dir(&repo)
        .args([
            "pr",
            "create",
            "--head",
            &branch,
            "--base",
            &default_branch,
            "--title",
            &title,
            "--body",
            &body,
        ])
        .output()
        .map_err(|e| format!("gh pr create 失败：{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !err.to_lowercase().contains("already exists") {
            let short: String = err.chars().take(300).collect();
            return Err(format!("gh 建 PR 失败：{short}"));
        }
    }
    let view = std::process::Command::new("gh")
        .current_dir(&repo)
        .args(["pr", "view", &branch, "--json", "url,state,number"])
        .output()
        .map_err(|e| format!("gh pr view 失败：{e}"))?;
    if !view.status.success() {
        let err: String = String::from_utf8_lossy(&view.stderr)
            .trim()
            .chars()
            .take(200)
            .collect();
        return Err(format!("分支已推送但查询 PR 状态失败：{err}"));
    }
    let v: Value =
        serde_json::from_slice(&view.stdout).map_err(|e| format!("解析 PR 信息失败：{e}"))?;
    let url = v["url"].as_str().unwrap_or("").to_string();
    let state = v["state"].as_str().unwrap_or("OPEN").to_string();
    if let Ok(c) = db.lock() {
        let _ = c.execute(
            "UPDATE tasks SET pr_url=?, pr_state=?, updated_at=? WHERE id=?",
            params![url, state, now(), task_id],
        );
        db::event(
            &c,
            Some(task_id),
            None,
            "pr_created",
            "system",
            json!({"url": url, "state": state, "branch": branch}),
        );
    }
    Ok(json!({"url": url, "state": state, "branch": branch, "number": v["number"].clone()}))
}

/// D3：刷新 PR 状态（gh pr view 回写 tasks.pr_state）
pub fn pr_refresh(db: &Arc<Mutex<Connection>>, task_id: &str) -> Result<Value, String> {
    let (repo, url, branch) = {
        let c = db.lock().map_err(|_| "数据库锁异常".to_string())?;
        let row = c
            .query_row(
                "SELECT p.repo_path,COALESCE(t.pr_url,'') FROM tasks t JOIN projects p ON p.id=t.project_id WHERE t.id=? AND t.deleted_at IS NULL",
                params![task_id],
                |r| Ok((db::row_str(r, 0), db::row_str(r, 1))),
            )
            .map_err(|_| "任务不存在".to_string())?;
        let branch: Option<String> = c
            .query_row(
                "SELECT branch FROM task_runs WHERE task_id=? AND branch IS NOT NULL AND branch<>'' ORDER BY attempt DESC LIMIT 1",
                params![task_id],
                |r| r.get(0),
            )
            .ok();
        (row.0, row.1, branch.unwrap_or_default())
    };
    if url.is_empty() {
        return Err("该任务还没有 PR，先点「建 PR」".to_string());
    }
    if std::process::Command::new("gh")
        .arg("--version")
        .output()
        .is_err()
    {
        return Err("未安装 gh（GitHub CLI），PR 状态刷新已降级".to_string());
    }
    let target = if url.is_empty() {
        branch.clone()
    } else {
        url.clone()
    };
    let view = std::process::Command::new("gh")
        .current_dir(&repo)
        .args(["pr", "view", &target, "--json", "url,state,number"])
        .output()
        .map_err(|e| format!("gh pr view 失败：{e}"))?;
    if !view.status.success() {
        let err: String = String::from_utf8_lossy(&view.stderr)
            .trim()
            .chars()
            .take(200)
            .collect();
        return Err(format!("刷新 PR 状态失败：{err}"));
    }
    let v: Value =
        serde_json::from_slice(&view.stdout).map_err(|e| format!("解析 PR 信息失败：{e}"))?;
    let new_url = v["url"].as_str().unwrap_or("").to_string();
    let state = v["state"].as_str().unwrap_or("").to_string();
    if let Ok(c) = db.lock() {
        let _ = c.execute(
            "UPDATE tasks SET pr_url=?, pr_state=?, updated_at=? WHERE id=?",
            params![new_url, state, now(), task_id],
        );
        db::event(
            &c,
            Some(task_id),
            None,
            "pr_refreshed",
            "system",
            json!({"url": new_url, "state": state}),
        );
    }
    Ok(json!({"url": new_url, "state": state, "number": v["number"].clone()}))
}

/// 并发额度：全局上限、单项目上限（settings 的 wip_global / wip_per_project；默认 2 / 1，上限 8）
/// 当天 UTC 零点（与 today_tokens 判定一致）
pub fn today_start() -> i64 {
    now() / 86400 * 86400
}

pub fn day_stamp() -> String {
    if let Ok(c) = Connection::open_in_memory() {
        if let Ok(s) = c.query_row("SELECT date('now','localtime')", [], |r| {
            r.get::<_, String>(0)
        }) {
            return s.replace('-', "");
        }
    }
    "weekly".into()
}

/// 预算状态：全局当日 tokens / 费用 + 各项目设置的上限与用量
pub fn budget_status(c: &Connection, only_project: Option<&str>) -> Value {
    let start = today_start();
    let today_tokens: i64 = c
        .query_row("SELECT COALESCE(SUM(tokens_in+tokens_out),0) FROM task_runs WHERE COALESCE(started_at,0)>=?", params![start], |r| r.get(0))
        .unwrap_or(0);
    let today_cost: f64 = c
        .query_row(
            "SELECT COALESCE(SUM(cost_usd),0) FROM task_runs WHERE COALESCE(started_at,0)>=?",
            params![start],
            |r| r.get(0),
        )
        .unwrap_or(0.0);
    let limit_tokens: i64 = get_setting_raw(c, "daily_budget_tokens")
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(0);
    let limit_cost: f64 = get_setting_raw(c, "daily_budget_cost_usd")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|n| *n > 0.0)
        .unwrap_or(0.0);
    let over = (limit_tokens > 0 && today_tokens >= limit_tokens)
        || (limit_cost > 0.0 && today_cost >= limit_cost);
    let warn = (limit_tokens > 0 && today_tokens as f64 >= limit_tokens as f64 * 0.8)
        || (limit_cost > 0.0 && today_cost >= limit_cost * 0.8);
    let mut project_budgets = serde_json::Map::new();
    if let Ok(mut st) =
        c.prepare("SELECT key, value_json FROM settings WHERE key LIKE 'proj_budget_%'")
    {
        if let Ok(rs) = st.query_map([], |r| Ok((db::row_str(r, 0), db::row_str(r, 1)))) {
            for (k, v) in rs.flatten() {
                if let Some(rest) = k.strip_prefix("proj_budget_tokens:") {
                    if only_project.map(|p| p == rest).unwrap_or(true) {
                        let e = project_budgets
                            .entry(rest.to_string())
                            .or_insert_with(|| json!({}));
                        e["tokens"] = json!(v.parse::<i64>().ok());
                    }
                } else if let Some(rest) = k.strip_prefix("proj_budget_cost:") {
                    if only_project.map(|p| p == rest).unwrap_or(true) {
                        let e = project_budgets
                            .entry(rest.to_string())
                            .or_insert_with(|| json!({}));
                        e["cost"] = json!(v.parse::<f64>().ok());
                    }
                }
            }
        }
    }
    json!({"today_tokens": today_tokens, "today_cost_usd": today_cost, "daily_budget_tokens": limit_tokens, "daily_budget_cost_usd": limit_cost, "paused": over, "warn": warn && !over, "project_budgets": project_budgets})
}

/// 派发前的预算闸门：全局或当前项目任意一项用尽就拒绝，并在当天首次触发时写事件+通知
fn budget_guard(c: &Connection, project_id: &str) -> Result<(), String> {
    let start = today_start();
    let g = budget_status(c, Some(project_id));
    let mut reasons: Vec<String> = Vec::new();
    let tt = g["today_tokens"].as_i64().unwrap_or(0);
    let tc = g["today_cost_usd"].as_f64().unwrap_or(0.0);
    let lt = g["daily_budget_tokens"].as_i64().unwrap_or(0);
    let lc = g["daily_budget_cost_usd"].as_f64().unwrap_or(0.0);
    if lt > 0 && tt >= lt {
        reasons.push(format!("每日 token 预算已用尽（{tt}/{lt}）"));
    }
    if lc > 0.0 && tc >= lc {
        reasons.push(format!("每日费用预算已用尽（${tc:.2}/${lc:.2}）"));
    }
    let pt: i64 = get_setting_raw(c, &format!("proj_budget_tokens:{project_id}"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let pc: f64 = get_setting_raw(c, &format!("proj_budget_cost:{project_id}"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    let p_tokens: i64 = c.query_row("SELECT COALESCE(SUM(r.tokens_in+r.tokens_out),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=?1 AND COALESCE(r.started_at,0)>=?2", params![project_id, start], |r| r.get(0)).unwrap_or(0);
    let p_cost: f64 = c.query_row("SELECT COALESCE(SUM(r.cost_usd),0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.project_id=?1 AND COALESCE(r.started_at,0)>=?2", params![project_id, start], |r| r.get(0)).unwrap_or(0.0);
    if pt > 0 && p_tokens >= pt {
        reasons.push(format!("本项目 token 预算已用尽（{p_tokens}/{pt}）"));
    }
    if pc > 0.0 && p_cost >= pc {
        reasons.push(format!("本项目费用预算已用尽（${p_cost:.2}/${pc:.2}）"));
    }
    if reasons.is_empty() {
        let day = now() / 86400;
        let warned_tok: bool = lt > 0 && (tt as f64) >= (lt as f64) * 0.8;
        let warned_cost: bool = lc > 0.0 && tc >= lc * 0.8;
        let warned_proj: bool =
            (pt > 0 && p_tokens as f64 >= pt as f64 * 0.8) || (pc > 0.0 && p_cost >= pc * 0.8);
        let warned_day: i64 = get_setting_raw(c, "budget_warn_day")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if (warned_tok || warned_cost || warned_proj) && warned_day != day {
            db::set_setting(c, "budget_warn_day", &day.to_string());
            let msg = format!("预算已用超过 80%：今日 tokens {tt}，费用 ${tc:.2}");
            db::event(
                c,
                Some(""),
                None,
                "budget_warn",
                "system",
                json!({"message": msg, "today_tokens": tt, "today_cost_usd": tc, "limit_tokens": lt, "limit_cost_usd": lc, "project_id": project_id}),
            );
            let _ = crate::os_notify("FlowLens · 预算预警", &msg);
            fire_webhook_static(c, "budget_warn", &msg);
        }
        return Ok(());
    }
    let day = now() / 86400;
    let block_day: i64 = get_setting_raw(c, "budget_block_day")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if block_day != day {
        db::set_setting(c, "budget_block_day", &day.to_string());
        let msg = format!(
            "今日预算已用尽，已自动暂停派发新任务：{}",
            reasons.join("；")
        );
        db::event(
            c,
            Some(project_id),
            None,
            "budget_paused",
            "system",
            json!({"message": msg, "reasons": reasons}),
        );
        let _ = crate::os_notify("FlowLens · 预算熔断", &msg);
        fire_webhook_static(c, "budget_paused", &msg);
    }
    Err(format!(
        "{}，今日不再派发（可在设置里调高预算或明天再跑）",
        reasons.join("；")
    ))
}

/// 持有数据库锁时用的最小 Webhook 发送（后台线程 curl，不重入 db 锁）
fn fire_webhook_static(c: &Connection, kind: &str, text: &str) {
    let url = get_setting_raw(c, "webhook_url").unwrap_or_default();
    if url.trim().is_empty() {
        return;
    }
    let line = format!("【FlowLens】{text}");
    let body = json!({"event": kind, "text": line, "msg_type": "text", "content": {"text": line}})
        .to_string();
    let url = url.trim().to_string();
    std::thread::spawn(move || {
        let _ = std::process::Command::new("curl")
            .args([
                "-sS",
                "-m",
                "8",
                "-o",
                "/dev/null",
                "-X",
                "POST",
                "-H",
                "Content-Type: application/json",
                "--data-binary",
                &body,
                &url,
            ])
            .status();
    });
}

pub fn wip_limits(c: &Connection) -> (usize, usize) {
    let parse = |k: &str, d: usize| {
        get_setting_raw(c, k)
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|n| (1..=8).contains(n))
            .unwrap_or(d)
    };
    let g = parse("wip_global", DEFAULT_WIP_GLOBAL);
    let p = parse("wip_per_project", WIP_LIMIT).min(g);
    (g, p)
}

fn get_setting_raw(c: &Connection, key: &str) -> Option<String> {
    crate::db::get_setting(c, key).map(|x| x.trim().trim_matches('"').to_string())
}

fn valid_hhmm(s: &str) -> bool {
    let mut it = s.split(':');
    let (Some(h), Some(m), None) = (it.next(), it.next(), it.next()) else {
        return false;
    };
    matches!(
        (h.parse::<u32>(), m.parse::<u32>()),
        (Ok(0..=23), Ok(0..=59))
    )
}

/// 失败指纹：去数字、去 32 位/16 位十六进制 id、压空白，截断到 80 字符
fn normalize_failure(reason: &str) -> String {
    let mut out = String::new();
    let mut hex = 0usize;
    let mut prev_space = false;
    for ch in reason.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_hexdigit() && !ch.is_ascii_digit() {
                hex += 1;
            } else {
                hex = 0;
            }
            if ch.is_ascii_digit() {
                continue;
            }
            if hex >= 8 {
                continue;
            }
            out.push(ch.to_ascii_lowercase());
            prev_space = false;
        } else {
            hex = 0;
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        }
    }
    out.trim().chars().take(80).collect()
}

/// 宽容 JSON 解析（AI 输出可能带代码围栏或前后说明文字）
fn parse_json_loose(out: &str) -> Option<Value> {
    let t = out.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .unwrap_or(t);
    let t = t.trim_end().strip_suffix("```").unwrap_or(t).trim();
    let start = t.find('{')?;
    let end = t.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str(&t[start..=end]).ok()
}

/// 从 AI 预审输出里解析 JSON（容忍 ```json 围栏与前后废话）
fn parse_review_json(out: &str) -> Option<Value> {
    let t = out.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .unwrap_or(t);
    let t = t.trim_end().strip_suffix("```").unwrap_or(t).trim();
    let start = t.find('{')?;
    let end = t.rfind('}')?;
    if end <= start {
        return None;
    }
    let v: Value = serde_json::from_str(&t[start..=end]).ok()?;
    if v.get("issues").is_none() && v.get("summary").is_none() {
        return None;
    }
    Some(json!({
        "summary": v["summary"].as_str().unwrap_or(""),
        "verdict": v["verdict"].as_str().unwrap_or("warn"),
        "issues": v["issues"].as_array().cloned().unwrap_or_default(),
    }))
}

/// 验收通过/打回时自动写一条记忆候选（同一任务只写一次，重复验收不产生重复候选）
fn create_review_memory(c: &Connection, task_id: &str, pass: bool, note: &str) {
    let row: Option<(String, String, String)> = c
        .query_row("SELECT title, project_id, (SELECT COALESCE(summary_md,'') FROM handoffs h WHERE h.task_id=tasks.id ORDER BY created_at DESC LIMIT 1) FROM tasks WHERE id=?", params![task_id], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?.unwrap_or_default())))
        .ok();
    let Some((title, project_id, summary)) = row else {
        return;
    };
    let key = format!("task:{}", task_id);
    let exists: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM memories WHERE key=? AND scope_id=?",
            params![key, project_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if exists > 0 {
        return;
    }
    let (kind, mtitle, content) = if pass {
        (
            "fact",
            format!("验收结论：{title}"),
            format!(
                "任务「{title}」验收通过。{} {}",
                if note.trim().is_empty() {
                    ""
                } else {
                    note.trim()
                },
                trim_text(&summary, 400)
            ),
        )
    } else {
        (
            "pitfall",
            format!("坑：{title} 验收未通过"),
            format!(
                "任务「{title}」验收被打回：{}。{}",
                note.trim(),
                trim_text(&summary, 300)
            ),
        )
    };
    let _ = c.execute(
        "INSERT INTO memories(id,scope,scope_id,kind,key,title,content,status,confidence,evidence_json,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
        params![new_id("mem"), "project", project_id, kind, key, mtitle, content.trim(), "candidate", 0.7, json!([{"kind":"review","task_id":task_id,"pass":pass}]).to_string(), now(), now()],
    );
}

pub fn normalize_mem_kind(k: &str) -> &'static str {
    match k.trim() {
        "pitfall" | "坑点" | "坑" => "pitfall",
        "convention" | "规约" | "规范" | "约定" | "铁律" => "convention",
        "decision" | "决策" | "拍板" => "decision",
        "api" | "接口" => "api",
        "lesson" | "教训" | "经验" => "lesson",
        "fact" | "事实" | "preference" | "偏好" => "fact",
        _ => "fact",
    }
}

/// 解析对话回复里的 ```flc-memory 块 → (去掉块的正文, 记忆条目)
pub fn parse_memory_proposals(text: &str) -> (String, Vec<Value>) {
    const FENCE: &str = "```flc-memory";
    let Some(start) = text.find(FENCE) else {
        return (text.trim().to_string(), vec![]);
    };
    let after = start + FENCE.len();
    let rest = &text[after..];
    let Some(end_rel) = rest.find("```") else {
        return (text.trim().to_string(), vec![]);
    };
    let json_str = rest[..end_rel].trim();
    let end_abs = after + end_rel + 3;
    let Ok(v) = serde_json::from_str::<Value>(json_str) else {
        return (text.trim().to_string(), vec![]);
    };
    let mut out: Vec<Value> = vec![];
    for m in v
        .get("memories")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default()
    {
        let content = m
            .get("content")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if content.is_empty() {
            continue;
        }
        let title = m
            .get("title")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let title = if title.is_empty() {
            trim_text(&content, 30)
        } else {
            title
        };
        let scope = if m.get("scope").and_then(|x| x.as_str()) == Some("global") {
            "global"
        } else {
            "project"
        };
        out.push(json!({"title": title, "content": content, "kind": normalize_mem_kind(m.get("kind").and_then(|x| x.as_str()).unwrap_or("fact")), "scope": scope}));
    }
    let mut joined = String::new();
    joined.push_str(text[..start].trim_end());
    joined.push_str(text[end_abs..].trim_start());
    (joined.trim().to_string(), out)
}

/// 把一份 Markdown 按标题切成 (标题, 正文) 段；正文太短的丢弃
pub fn split_md_sections(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut title = String::new();
    let mut body = String::new();
    let flush = |title: &str, body: &str, out: &mut Vec<(String, String)>| {
        let t = title.trim().trim_matches('*').trim().to_string();
        let b = body.trim().to_string();
        if !t.is_empty() && b.chars().count() >= 10 && !t.starts_with("目录") {
            out.push((t, trim_text(&b, 4000)));
        }
    };
    for line in text.lines() {
        let l = line.trim_end();
        let is_head = l.starts_with('#') && l.trim_start_matches('#').starts_with(' ');
        if is_head {
            flush(&title, &body, &mut out);
            let hashes = l.len() - l.trim_start_matches('#').len();
            if hashes <= 3 {
                title = l.trim_start_matches('#').trim().to_string();
                body.clear();
            } else {
                title.clear();
                body.clear();
            }
        } else if !title.is_empty() {
            body.push_str(l);
            body.push('\n');
        }
    }
    flush(&title, &body, &mut out);
    // 没有标题的纯段落文件（如用 § 分段的 USER.md）：按 § 分段，每段一条，标题取段首
    if out.is_empty() {
        for chunk in text.split("\n§\n") {
            let c = chunk.trim().trim_start_matches('§').trim();
            if c.chars().count() < 10 {
                continue;
            }
            let head: String = c
                .lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim()
                .trim_start_matches(['-', '*', '#', ' '])
                .chars()
                .take(28)
                .collect();
            let title = head
                .trim_end_matches(['：', ':', '。', '，', ','])
                .to_string();
            out.push((
                if title.is_empty() {
                    trim_text(c, 24)
                } else {
                    title
                },
                trim_text(c, 4000),
            ));
        }
    }
    out
}

/// unix 秒 → "YYYY-MM-DD HH:MM"（UTC+8 粗算，只用于导出文档）
fn fmt_ts(ts: i64) -> String {
    if ts <= 0 {
        return "—".into();
    }
    let local = ts + 8 * 3600;
    let days = local / 86400;
    let secs = local % 86400;
    let (h, mi) = (secs / 3600, (secs % 3600) / 60);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02} {:02}:{:02}", y, m, d, h, mi)
}

/// 从审批请求里提取命令行
pub fn approval_command(req: &Value) -> Option<String> {
    for k in ["command", "commandLine", "cmd"] {
        if let Some(v) = req.get(k) {
            if let Some(x) = v.as_str() {
                return Some(x.trim().to_string());
            }
            if let Some(arr) = v.as_array() {
                let j = arr
                    .iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                if !j.is_empty() {
                    return Some(j.trim().to_string());
                }
            }
        }
    }
    if let Some(it) = req.get("item") {
        if let Some(x) = it.get("command") {
            if let Some(t) = x.as_str() {
                return Some(t.trim().to_string());
            }
            if let Some(arr) = x.as_array() {
                let j = arr
                    .iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                if !j.is_empty() {
                    return Some(j.trim().to_string());
                }
            }
        }
    }
    None
}

/// 命中自动放行规则则返回该规则：仅对 command 生效，命令必须以规则文本开头且边界相符
pub fn auto_approve_rule_hit(c: &Connection, kind: &str, req: &Value) -> Option<String> {
    if kind != "command" {
        return None;
    }
    let cmd = approval_command(req)?;
    let text = get_setting(c, "auto_approve_rules").unwrap_or_default();
    for line in text.lines() {
        let rule = line.trim();
        if rule.is_empty() {
            continue;
        }
        if !cmd.starts_with(rule) {
            continue;
        }
        let rest = &cmd[rule.len()..];
        let boundary = rest.is_empty()
            || rest.starts_with(char::is_whitespace)
            || rest.starts_with(|ch: char| matches!(ch, ';' | '|' | '&' | '('));
        if boundary {
            return Some(rule.to_string());
        }
    }
    None
}

pub fn parse_task_proposals(text: &str) -> (String, Vec<Value>) {
    const FENCE: &str = "```flc-tasks";
    let Some(start) = text.find(FENCE) else {
        return (text.trim().to_string(), vec![]);
    };
    let after = start + FENCE.len();
    let rest = &text[after..];
    let Some(end_rel) = rest.find("```") else {
        return (text.trim().to_string(), vec![]);
    };
    let json_str = rest[..end_rel].trim();
    let end_abs = after + end_rel + 3;
    let Ok(v) = serde_json::from_str::<Value>(json_str) else {
        return (text.trim().to_string(), vec![]);
    };
    let tasks = normalize_proposals(&v);
    let mut joined = String::new();
    joined.push_str(text[..start].trim_end());
    joined.push_str(text[end_abs..].trim_start());
    let mut out = String::new();
    let mut blanks = 0usize;
    for line in joined.lines() {
        if line.trim().is_empty() {
            blanks += 1;
            if blanks > 1 {
                continue;
            }
        } else {
            blanks = 0;
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    (out.trim().to_string(), tasks)
}

fn normalize_proposals(v: &Value) -> Vec<Value> {
    const ROLES: [&str; 5] = [
        "role-dev",
        "role-architect",
        "role-qa",
        "role-reviewer",
        "role-product",
    ];
    let arr = v
        .get("tasks")
        .and_then(|t| t.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for (i, t) in arr.iter().enumerate() {
        let title = t
            .get("title")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let role = t
            .get("role_id")
            .and_then(|x| x.as_str())
            .and_then(|r| ROLES.iter().find(|x| **x == r).copied())
            .unwrap_or("role-dev");
        let spec = t
            .get("spec_md")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let acceptance: Vec<String> = t
            .get("acceptance")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let verify = t
            .get("verify_cmd")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let deps: Vec<usize> = t
            .get("depends_on")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_u64())
                    .map(|n| n as usize)
                    .filter(|n| *n < i)
                    .collect()
            })
            .unwrap_or_default();
        out.push(json!({
            "index": i,
            "title": title,
            "role_id": role,
            "spec_md": spec,
            "acceptance": acceptance,
            "verify_cmd": verify,
            "depends_on": deps,
        }));
    }
    out
}

impl Engine {
    fn today_tokens(&self) -> i64 {
        let day_start = now() - (now() % 86400);
        let c = self.db.lock().unwrap();
        c.query_row("SELECT COALESCE(SUM(tokens_in+tokens_out),0) FROM task_runs WHERE COALESCE(started_at,0) >= ?", params![day_start], |r| r.get(0)).unwrap_or(0)
    }

    /// 按角色/模型/项目统计（引擎入口；只读看板复用 performance_of）
    pub fn performance(&self) -> Value {
        performance_of(&self.db.lock().unwrap())
    }

    /// 评测用例列表
    pub fn eval_cases(&self) -> Value {
        let c = self.db.lock().unwrap();
        let mut out = Vec::new();
        if let Ok(mut st) = c.prepare(
            "SELECT id,name,title,spec_md,acceptance_json,COALESCE(verify_cmd,''),role_id,created_at FROM eval_cases ORDER BY created_at DESC",
        ) {
            if let Ok(it) = st.query_map([], |r| {
                Ok(json!({
                    "id": db::row_str(r,0), "name": db::row_str(r,1), "title": db::row_str(r,2),
                    "spec_md": db::row_str(r,3), "acceptance": db::row_json(r,4, json!([])),
                    "verify_cmd": db::row_str(r,5), "role_id": db::row_str(r,6), "created_at": r.get::<_, i64>(7).unwrap_or(0)
                }))
            }) {
                for x in it.filter_map(|x| x.ok()) {
                    out.push(x);
                }
            }
        }
        json!(out)
    }

    /// 新增评测用例
    pub fn eval_add_case(&self, p: &Value) -> Result<Value, String> {
        let name = p["name"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() {
            return Err("评测用例需要 name".to_string());
        }
        let title = p["title"].as_str().unwrap_or(&name).trim().to_string();
        let spec = p["spec_md"].as_str().unwrap_or("").to_string();
        let acc = match &p["acceptance"] {
            Value::Array(a) => serde_json::to_string(a).unwrap_or_else(|_| "[]".into()),
            Value::String(s) if !s.trim().is_empty() => {
                serde_json::to_string(&s.split('|').collect::<Vec<_>>())
                    .unwrap_or_else(|_| "[]".into())
            }
            _ => "[]".to_string(),
        };
        let verify = p["verify_cmd"].as_str().unwrap_or("").to_string();
        let role = p["role_id"].as_str().unwrap_or("role-dev").to_string();
        let id = new_id("evc");
        let c = self.db.lock().unwrap();
        let dup: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM eval_cases WHERE name=?1",
                params![name],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if dup > 0 {
            return Err(format!("评测用例 {name} 已存在"));
        }
        c.execute(
            "INSERT INTO eval_cases(id,name,title,spec_md,acceptance_json,verify_cmd,role_id,created_at) VALUES(?,?,?,?,?,?,?,?)",
            params![id, name, title, spec, acc, verify, role, now()],
        )
        .map_err(|e| format!("写入评测用例失败: {e}"))?;
        Ok(json!({"id": id, "name": name}))
    }

    /// 对固定用例集 × 指定模型建一批评测任务（ready，由正常派发消费）
    pub fn eval_run(&self, project_id: &str, model: &str) -> Result<Value, String> {
        if project_id.trim().is_empty() {
            return Err("需要 --project".to_string());
        }
        if model.trim().is_empty() {
            return Err("需要 --model".to_string());
        }
        let cases = self.eval_cases();
        let arr = cases.as_array().cloned().unwrap_or_default();
        if arr.is_empty() {
            return Err("还没有评测用例，先用 eval-case-add 添加".to_string());
        }
        let mut ids = Vec::new();
        for case in arr {
            let title = format!("[评测:{}] {}", model, case["title"].as_str().unwrap_or(""));
            let t = self.create_task(&json!({
                "project_id": project_id,
                "title": title,
                "spec_md": case["spec_md"].clone(),
                "acceptance": case["acceptance"].clone(),
                "role_id": case["role_id"].as_str().unwrap_or("role-dev"),
                "verify_cmd": case["verify_cmd"].as_str().unwrap_or(""),
                "status": "ready",
            }))?;
            let tid = t["id"].as_str().unwrap_or("").to_string();
            if !tid.is_empty() {
                let c = self.db.lock().unwrap();
                let tpl = format!("eval:{}", case["name"].as_str().unwrap_or(""));
                c.execute(
                    "UPDATE tasks SET template_id=?2, model_override=?3 WHERE id=?1",
                    params![tid, tpl, model],
                )
                .ok();
                ids.push(tid);
            }
        }
        Ok(json!({"model": model, "tasks": ids, "count": ids.len()}))
    }

    /// 评测报告：固定用例在各模型上的通过/失败/待跑清单
    pub fn eval_report(&self, project_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let mut items = Vec::new();
        let mut pass = 0i64;
        let mut fail = 0i64;
        let mut pending = 0i64;
        let sql = "SELECT id, COALESCE(template_id,''), COALESCE(model_override,''), status, COALESCE(verify_cmd,'') FROM tasks WHERE template_id LIKE 'eval:%' AND deleted_at IS NULL AND (?1='' OR project_id=?1) ORDER BY created_at DESC";
        if let Ok(mut st) = c.prepare(sql) {
            if let Ok(it) = st.query_map(params![project_id], |r| {
                Ok((
                    db::row_str(r, 0),
                    db::row_str(r, 1),
                    db::row_str(r, 2),
                    db::row_str(r, 3),
                    db::row_str(r, 4),
                ))
            }) {
                for (id, tpl, model, status, verify) in it.filter_map(|x| x.ok()) {
                    let verdict = if status == "done" {
                        pass += 1;
                        "pass"
                    } else if ["blocked", "failed", "cancelled"].contains(&status.as_str()) {
                        fail += 1;
                        "fail"
                    } else {
                        pending += 1;
                        "pending"
                    };
                    items.push(json!({
                        "task_id": id, "case": tpl.trim_start_matches("eval:"), "model": model,
                        "status": status, "verdict": verdict, "verify_cmd": verify
                    }));
                }
            }
        }
        json!({
            "total": items.len(), "pass": pass, "fail": fail, "pending": pending,
            "empty": items.is_empty(), "items": items
        })
    }

    pub fn auto_dispatch(&self) -> bool {
        let c = self.db.lock().unwrap();
        get_setting(&c, "auto_dispatch")
            .map(|s| s == "true")
            .unwrap_or(false)
    }

    /// 生效的 codex 可执行文件：FLC_CODEX_BIN > 设置 codex_bin > "codex"
    pub fn codex_bin(&self) -> String {
        if let Ok(b) = std::env::var("FLC_CODEX_BIN") {
            if !b.trim().is_empty() {
                return b.trim().to_string();
            }
        }
        let saved = {
            let c = self.db.lock().unwrap();
            get_setting(&c, "codex_bin")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        if let Some(s) = saved {
            return s;
        }
        // 没填就自动找（GUI 启动的 app PATH 里没有 ~/.local/bin，裸 "codex" 会 spawn 失败）
        resolve_codex_bin().unwrap_or_else(|| "codex".into())
    }

    /// 生效的 codex 额外参数：FLC_CODEX_ARGS > 设置 codex_args > 默认（深索 flash）
    pub fn codex_args(&self) -> (String, &'static str) {
        if let Ok(a) = std::env::var("FLC_CODEX_ARGS") {
            if !a.trim().is_empty() {
                return (a.trim().to_string(), "env");
            }
        }
        let c = self.db.lock().unwrap();
        match get_setting(&c, "codex_args")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            Some(a) => (a, "setting"),
            None => (DEFAULT_CODEX_ARGS.to_string(), "default"),
        }
    }

    pub fn codex_launch(&self) -> (String, Vec<String>) {
        let (args, _) = self.codex_args();
        let extra = args
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
        (self.codex_bin(), extra)
    }

    /// 设置界面需要的全部信息：数据/配置/程序路径、生效值、来源
    /// 检查 GitHub Releases 是否有新版本（系统 curl，无新依赖；无 release 时返回空 latest）
    pub fn check_update(&self) -> Value {
        let cur = env!("CARGO_PKG_VERSION");
        let out = std::process::Command::new("curl")
            .args([
                "-s",
                "-m",
                "8",
                "-H",
                "User-Agent: flowlens-codex",
                "https://api.github.com/repos/zonghengliao/flowlens-codex/releases/latest",
            ])
            .output();
        match out {
            Ok(o) => {
                let v: Value = serde_json::from_slice(&o.stdout).unwrap_or(Value::Null);
                let tag = v
                    .get("tag_name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim_start_matches('v')
                    .to_string();
                let newer = semver_gt(&tag, cur);
                let mut r = json!({
                    "current": cur,
                    "latest": tag,
                    "newer": newer,
                    "url": v.get("html_url").and_then(|x| x.as_str()).unwrap_or(""),
                });
                if tag.is_empty() {
                    r["note"] = json!("仓库还没发布过 Release，目前以源码 main 为准");
                }
                r
            }
            Err(e) => json!({"current": cur, "latest": "", "newer": false, "error": e.to_string()}),
        }
    }

    /// 开机自启状态（macOS：~/Library/LaunchAgents/dev.laoliu.flowlens-codex.plist）
    pub fn autostart_status(&self) -> Value {
        #[cfg(target_os = "macos")]
        {
            let path = autostart_plist_path();
            let enabled = path.as_ref().map(|p| p.exists()).unwrap_or(false);
            json!({
                "supported": true,
                "enabled": enabled,
                "path": path.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            })
        }
        #[cfg(not(target_os = "macos"))]
        {
            json!({"supported": false, "enabled": false, "path": ""})
        }
    }

    /// 打开/关闭开机自启。只写 LaunchAgent plist（下次登录生效），不立即拉起进程。
    pub fn set_autostart(&self, on: bool) -> Result<Value, String> {
        #[cfg(target_os = "macos")]
        {
            let Some(path) = autostart_plist_path() else {
                return Err("取不到 HOME 目录".into());
            };
            if on {
                let exe = std::env::current_exe().map_err(|e| format!("取不到程序路径：{e}"))?;
                let exe_s = exe.to_string_lossy().replace('&', "&amp;");
                let xml = format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>dev.laoliu.flowlens-codex</string>
  <key>ProgramArguments</key><array><string>{exe_s}</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#
                );
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)
                        .map_err(|e| format!("建不了 LaunchAgents 目录：{e}"))?;
                }
                std::fs::write(&path, xml).map_err(|e| format!("写不了 LaunchAgent：{e}"))?;
            } else if path.exists() {
                std::fs::remove_file(&path).map_err(|e| format!("删不掉 LaunchAgent：{e}"))?;
            }
            Ok(self.autostart_status())
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = on;
            Err("当前系统暂不支持一键开机自启".into())
        }
    }

    pub fn settings_info(&self) -> Value {
        let (codex_args, args_src) = self.codex_args();
        let codex_bin = self.codex_bin();
        let (setting_bin, setting_args, auto) = {
            let c = self.db.lock().unwrap();
            (
                get_setting(&c, "codex_bin").unwrap_or_default(),
                get_setting(&c, "codex_args").unwrap_or_default(),
                get_setting(&c, "auto_dispatch")
                    .map(|s| s == "true")
                    .unwrap_or(false),
            )
        };
        let data_dir = db::data_dir();
        let db_path = data_dir.join("flowlens-codex.db");
        let db_size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
        let cfg = db::read_config();
        let data_dir_setting = cfg
            .get("data_dir")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let exe = std::env::current_exe().ok();
        let app_dir = exe
            .as_ref()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()));
        let ver = codex_version_for(&codex_bin);
        let (emb_enabled, emb_url, emb_model) = {
            let c = self.db.lock().unwrap();
            (
                get_setting_raw(&c, "embedding_enabled").as_deref() == Some("1"),
                get_setting_raw(&c, "embedding_url")
                    .filter(|x| !x.is_empty())
                    .unwrap_or_else(|| "http://127.0.0.1:11434".to_string()),
                get_setting_raw(&c, "embedding_model")
                    .filter(|x| !x.is_empty())
                    .unwrap_or_else(|| "qwen3-embedding:0.6b-4k".to_string()),
            )
        };
        let (a2a_enabled, a2a_port, a2a_token_set) = {
            let c = self.db.lock().unwrap();
            (
                get_setting_raw(&c, "a2a_enabled").as_deref() == Some("1"),
                get_setting_raw(&c, "a2a_port")
                    .and_then(|v| v.trim().parse::<u16>().ok())
                    .unwrap_or(8791),
                get_setting_raw(&c, "a2a_token")
                    .map(|v| !v.trim().is_empty())
                    .unwrap_or(false),
            )
        };
        let mut v = json!({
            "embedding_enabled": emb_enabled,
            "embedding_url": emb_url,
            "embedding_model": emb_model,
            "a2a_enabled": a2a_enabled,
            "a2a_port": a2a_port,
            "a2a_port_listening": crate::a2a::listening_port(),
            "a2a_token_set": a2a_token_set,
            "data_dir": data_dir.to_string_lossy(),
            "data_dir_source": db::data_dir_source(),
            "data_dir_setting": data_dir_setting,
            "data_dir_default": db::default_data_dir().to_string_lossy(),
            "env_data_dir": std::env::var("FLC_DATA_DIR").unwrap_or_default(),
            "config_dir": db::config_dir().to_string_lossy(),
            "config_file": db::config_file().to_string_lossy(),
            "db_path": db_path.to_string_lossy(),
            "db_size": db_size,
            "worktrees_dir": data_dir.join("worktrees").to_string_lossy(),
            "logs_dir": data_dir.join("logs").to_string_lossy(),
            "app_exe": exe.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            "app_dir": app_dir.map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
            "codex_bin": codex_bin,
            "codex_bin_setting": setting_bin,
            "codex_bin_env": std::env::var("FLC_CODEX_BIN").unwrap_or_default(),
            "codex_version": ver,
            "codex_ok": ver != "不可用",
            "codex_args": codex_args,
            "codex_args_source": args_src,
            "codex_args_setting": setting_args,
            "codex_args_default": DEFAULT_CODEX_ARGS,
            "codex_args_env": std::env::var("FLC_CODEX_ARGS").unwrap_or_default(),
            "wip_limit": wip_limits(&self.db.lock().unwrap()).0,
            "wip_global": wip_limits(&self.db.lock().unwrap()).0,
            "wip_per_project": wip_limits(&self.db.lock().unwrap()).1,
            "auto_dispatch": auto,
            "daily_budget_tokens": get_setting_raw(&self.db.lock().unwrap(), "daily_budget_tokens").unwrap_or_default(),
            "auto_pre_review": get_setting_raw(&self.db.lock().unwrap(), "auto_pre_review").unwrap_or_default(),
            "today_tokens": self.today_tokens(),
            "backups": self.list_backups(),
            "auto_approve_rules": self.auto_approve_rules_text(),
            "version": env!("CARGO_PKG_VERSION"),
            "autostart": self.autostart_status(),
        });
        v["a2a_autosync"] = json!(
            get_setting_raw(&self.db.lock().unwrap(), "a2a_autosync").as_deref() != Some("0")
        );
        v["backup_keep"] = json!(get_setting_raw(&self.db.lock().unwrap(), "backup_keep")
            .unwrap_or_else(|| "20".to_string()));
        let bs = budget_status(&self.db.lock().unwrap(), None);
        v["today_cost_usd"] = json!(bs["today_cost_usd"]);
        v["daily_budget_cost_usd"] = json!(bs["daily_budget_cost_usd"]);
        v["budget_paused"] = json!(bs["paused"]);
        v["budget_warn"] = json!(bs["warn"]);
        v["project_budgets"] = bs["project_budgets"].clone();
        v["weekly_report_last"] =
            json!(
                get_setting_raw(&self.db.lock().unwrap(), "weekly_report_last").unwrap_or_default()
            );
        v["weekly_report_auto"] = json!(
            get_setting_raw(&self.db.lock().unwrap(), "weekly_report_auto").as_deref() != Some("0")
        );
        v["weekly_report_push"] = json!(
            get_setting_raw(&self.db.lock().unwrap(), "weekly_report_push").as_deref() != Some("0")
        );
        v
    }

    /// I1：当前预算状态（全局 + 各项目当日用量/上限）
    pub fn budget_info(&self) -> Value {
        budget_status(&self.db.lock().unwrap(), None)
    }

    /// I1：设置当前项目每日预算（tokens / 费用，0 或空 = 不限制）
    pub fn set_project_budget(&self, p: &Value) -> Result<Value, String> {
        let pid = p
            .get("project_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if pid.is_empty() {
            return Err("缺少 project_id".into());
        }
        let c = self.db.lock().unwrap();
        let exists: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM projects WHERE id=? AND deleted_at IS NULL",
                params![pid],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return Err("项目不存在".into());
        }
        for (field, key) in [
            ("tokens", "proj_budget_tokens"),
            ("cost", "proj_budget_cost"),
        ] {
            let raw = p
                .get(field)
                .and_then(|v| match v {
                    Value::Number(n) => Some(n.to_string()),
                    Value::String(x) => Some(x.trim().to_string()),
                    _ => None,
                })
                .unwrap_or_default();
            let k = format!("{key}:{pid}");
            if raw.is_empty() || raw == "0" {
                let _ = c.execute("DELETE FROM settings WHERE key=?", params![k]);
            } else {
                let ok = if field == "tokens" {
                    raw.parse::<i64>().map(|n| n > 0).unwrap_or(false)
                } else {
                    raw.parse::<f64>()
                        .map(|n| n > 0.0 && n.is_finite())
                        .unwrap_or(false)
                };
                if !ok {
                    return Err(if field == "tokens" {
                        format!("tokens 上限要是正整数：{raw}")
                    } else {
                        format!("费用上限要是正数：{raw}")
                    });
                }
                let _ = c.execute("INSERT INTO settings(key,value_json,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at=excluded.updated_at", params![k, raw, now()]);
            }
        }
        db::audit(&c, "human", "set_project_budget", &pid, p.clone());
        Ok(budget_status(&c, Some(&pid)))
    }

    /// 保存设置。data_dir 写进 config.json（启动期生效，需要重启）；
    /// codex_bin / codex_args 写进 settings 表（下次派发/对话立刻生效）。
    pub fn update_settings(&self, p: &Value) -> Result<Value, String> {
        let mut restart_required = false;
        if let Some(v) = p.get("data_dir").and_then(|x| x.as_str()) {
            let t = v.trim();
            let mut cfg = db::read_config();
            if t.is_empty() {
                if let Some(obj) = cfg.as_object_mut() {
                    obj.remove("data_dir");
                }
            } else {
                let expanded = db::expand_tilde(t);
                let path = PathBuf::from(&expanded);
                if !path.is_absolute() {
                    return Err("数据目录要写绝对路径（或用 ~/ 开头）".into());
                }
                std::fs::create_dir_all(&path)
                    .map_err(|e| format!("建不了这个目录：{expanded}（{e}）"))?;
                let probe = path.join(".flc-write-probe");
                std::fs::write(&probe, b"ok")
                    .map_err(|e| format!("这个目录不可写：{expanded}（{e}）"))?;
                let _ = std::fs::remove_file(&probe);
                cfg["data_dir"] = json!(expanded);
            }
            db::write_config(&cfg)?;
        }
        {
            let c = self.db.lock().unwrap();
            let cur_dir: Option<PathBuf> = c
                .query_row("PRAGMA database_list", [], |r| r.get::<_, String>(2))
                .ok()
                .and_then(|f| PathBuf::from(f).parent().map(|x| x.to_path_buf()));
            if let Some(cd) = cur_dir {
                restart_required = cd != db::data_dir();
            }
            let now_t = now();
            for key in [
                "codex_bin",
                "codex_args",
                "daily_budget_tokens",
                "daily_budget_cost_usd",
                "weekly_report_auto",
                "weekly_report_push",
                "auto_pre_review",
                "webhook_url",
                "wip_global",
                "wip_per_project",
                "readonly_board",
                "readonly_port",
                "readonly_token",
                "embedding_enabled",
                "embedding_url",
                "embedding_model",
                "a2a_enabled",
                "a2a_port",
                "a2a_token",
                "a2a_autosync",
                "backup_keep",
            ] {
                if let Some(v) = p.get(key).and_then(|x| x.as_str()) {
                    let t = v.trim();
                    if t.is_empty() {
                        let _ = c.execute("DELETE FROM settings WHERE key=?", params![key]);
                    } else {
                        if key == "codex_bin" && codex_version_for(t) == "不可用" {
                            return Err(format!("找不到可执行的 codex：{t}"));
                        }
                        if key == "daily_budget_tokens" {
                            match t.parse::<i64>() {
                                Ok(n) if n >= 0 => {}
                                _ => return Err(format!("每日 token 预算要填非负整数：{t}")),
                            }
                        }
                        if key == "daily_budget_cost_usd" {
                            match t.parse::<f64>() {
                                Ok(n) if n >= 0.0 && n.is_finite() => {}
                                _ => return Err(format!("每日费用预算要填非负数：{t}")),
                            }
                        }
                        if key == "wip_global" || key == "wip_per_project" {
                            match t.parse::<usize>() {
                                Ok(n) if (1..=8).contains(&n) => {}
                                _ => return Err(format!("并发上限要填 1–8 的整数：{t}")),
                            }
                        }
                        if key == "backup_keep" {
                            match t.parse::<usize>() {
                                Ok(n) if (5..=100).contains(&n) => {}
                                _ => return Err(format!("备份保留份数要填 5–100 的整数：{t}")),
                            }
                        }
                        if key == "readonly_port" {
                            match t.parse::<u16>() {
                                Ok(n) if n >= 1024 => {}
                                _ => return Err(format!("只读看板端口要填 1024–65535：{t}")),
                            }
                        }
                        // settings 表存裸字符串（与 auto_dispatch 一致）：读侧不剥引号
                        let _ = c.execute(
                            "INSERT INTO settings(key,value_json,updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at=excluded.updated_at",
                            params![key, t, now_t],
                        );
                    }
                }
            }
            db::audit(
                &c,
                "human",
                "update_settings",
                "settings",
                json!({"keys": p}),
            );
        }
        if ["a2a_enabled", "a2a_port", "a2a_token"]
            .iter()
            .any(|k| p.get(*k).is_some())
        {
            crate::a2a::sync(self.db.clone());
        }
        let board_port = if ["readonly_board", "readonly_port", "readonly_token"]
            .iter()
            .any(|k| p.get(*k).is_some())
        {
            crate::board::sync(self.db.clone())
        } else {
            None
        };
        Ok(json!({
            "ok": true,
            "restart_required": restart_required,
            "env_locked": db::data_dir_source() == "env",
            "data_dir": db::data_dir().to_string_lossy(),
            "board_port": board_port,
        }))
    }

    /// 在系统文件管理器里打开指定目录（kind: data | config | app | worktrees）
    pub fn open_path(&self, kind: &str) -> Result<Value, String> {
        let exe = std::env::current_exe().ok();
        let p: PathBuf = match kind {
            "data" => db::data_dir(),
            "config" => db::config_dir(),
            "app" => exe
                .as_ref()
                .and_then(|x| x.parent().map(|y| y.to_path_buf()))
                .ok_or("取不到程序所在目录")?,
            "worktrees" => db::data_dir().join("worktrees"),
            "backups" => db::data_dir().join("backups"),
            "exports" => db::data_dir().join("exports"),
            _ => return Err("未知目录".into()),
        };
        let _ = std::fs::create_dir_all(&p);
        #[cfg(target_os = "macos")]
        let r = std::process::Command::new("open").arg(&p).spawn();
        #[cfg(windows)]
        let r = std::process::Command::new("explorer").arg(&p).spawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        let r = std::process::Command::new("xdg-open").arg(&p).spawn();
        r.map_err(|e| format!("打不开目录: {e}"))?;
        Ok(json!({"ok": true, "path": p.to_string_lossy()}))
    }

    // ---------- 需求对话 ----------

    pub fn conversations(&self, project_id: Option<&str>) -> Value {
        let c = self.db.lock().unwrap();
        let pid = project_id.unwrap_or("");
        let mut st = match c.prepare(
            "SELECT c.id, c.project_id, c.title, c.summary, c.created_at, c.updated_at, \
             (SELECT COUNT(*) FROM chat_messages m WHERE m.conversation_id=c.id), \
             (SELECT content FROM chat_messages m WHERE m.conversation_id=c.id AND m.role='user' ORDER BY m.created_at ASC, m.rowid ASC LIMIT 1) \
             FROM conversations c WHERE c.deleted_at IS NULL AND (?1='' OR c.project_id=?1) \
             ORDER BY COALESCE(c.updated_at,c.created_at) DESC, c.rowid DESC LIMIT 80",
        ) {
            Ok(s) => s,
            Err(_) => return json!([]),
        };
        let rows = st.query_map(params![pid], |r| {
            let first: String = r.get::<_, Option<String>>(7)?.unwrap_or_default();
            let preview: String = first.chars().take(60).collect();
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "project_id": r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                "title": r.get::<_, String>(2)?,
                "summary": r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                "created_at": r.get::<_, i64>(4)?,
                "updated_at": r.get::<_, Option<i64>>(5)?,
                "message_count": r.get::<_, i64>(6)?,
                "preview": preview,
            }))
        });
        match rows {
            Ok(it) => Value::Array(it.flatten().collect()),
            Err(_) => json!([]),
        }
    }

    pub fn create_conversation(&self, p: &Value) -> Result<Value, String> {
        let project_id = p
            .get("project_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let title = p
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "新对话".into());
        let id = new_id("cnv");
        let t = now();
        let c = self.db.lock().unwrap();
        if !project_id.is_empty() {
            let ok: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM projects WHERE id=? AND deleted_at IS NULL",
                    params![project_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            if ok == 0 {
                return Err("项目不存在".into());
            }
        }
        c.execute(
            "INSERT INTO conversations(id,project_id,title,created_at,updated_at) VALUES(?,?,?,?,?)",
            params![id, project_id, title, t, t],
        )
        .map_err(|e| format!("建对话失败: {e}"))?;
        db::audit(
            &c,
            "human",
            "create_conversation",
            &id,
            json!({"project_id": project_id}),
        );
        Ok(json!({"id": id, "project_id": project_id, "title": title}))
    }

    pub fn delete_conversation(&self, conv_id: &str) -> Result<(), String> {
        let c = self.db.lock().unwrap();
        let n = c
            .execute(
                "UPDATE conversations SET deleted_at=? WHERE id=? AND deleted_at IS NULL",
                params![now(), conv_id],
            )
            .map_err(|e| format!("删除对话失败: {e}"))?;
        if n == 0 {
            return Err("对话不存在".into());
        }
        db::audit(&c, "human", "delete_conversation", conv_id, json!({}));
        Ok(())
    }

    pub fn chat_messages(&self, conv_id: &str) -> Value {
        let c = self.db.lock().unwrap();
        let conv: Option<Value> = c
            .query_row(
                "SELECT id, project_id, title, created_at, updated_at FROM conversations WHERE id=? AND deleted_at IS NULL",
                params![conv_id],
                |r| {
                    Ok(json!({
                        "id": r.get::<_, String>(0)?,
                        "project_id": r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        "title": r.get::<_, String>(2)?,
                        "created_at": r.get::<_, i64>(3)?,
                        "updated_at": r.get::<_, Option<i64>>(4)?,
                    }))
                },
            )
            .ok();
        let msgs: Vec<Value> = c
            .prepare("SELECT id, role, content, meta_json, created_at FROM chat_messages WHERE conversation_id=? ORDER BY created_at ASC, rowid ASC")
            .and_then(|mut st| {
                st.query_map(params![conv_id], |r| {
                    let meta_s: String = r.get::<_, Option<String>>(3)?.unwrap_or_default();
                    let meta: Value = serde_json::from_str(&meta_s).unwrap_or_else(|_| json!({}));
                    Ok(json!({
                        "id": r.get::<_, String>(0)?,
                        "role": r.get::<_, String>(1)?,
                        "content": r.get::<_, String>(2)?,
                        "meta": meta,
                        "created_at": r.get::<_, i64>(4)?,
                    }))
                })
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default();
        json!({"conversation": conv, "messages": msgs})
    }

    fn build_chat_prompt(
        &self,
        conv_id: &str,
        project_id: &str,
    ) -> Result<(String, PathBuf), String> {
        let c = self.db.lock().unwrap();
        let proj: Option<(String, String, String, String)> = if project_id.is_empty() {
            None
        } else {
            c.query_row(
                "SELECT name, description, repo_path, conventions_md FROM projects WHERE id=? AND deleted_at IS NULL",
                params![project_id],
                |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?.unwrap_or_default())),
            ).ok()
        };
        let repo_path = proj.as_ref().map(|p| p.2.clone()).unwrap_or_default();
        let cwd = if !repo_path.is_empty() && Path::new(&repo_path).is_dir() {
            PathBuf::from(&repo_path)
        } else {
            db::data_dir()
        };
        let roles: Vec<String> = c
            .prepare("SELECT id, name FROM roles ORDER BY builtin DESC, id")
            .and_then(|mut st| {
                st.query_map([], |r| {
                    Ok(format!(
                        "{}={}",
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?
                    ))
                })
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default();
        let mut mems: Vec<String> = c
            .prepare(
                "SELECT kind, title, content FROM memories WHERE status='active' AND (scope_id=?1 OR scope='global') ORDER BY pinned DESC, use_count DESC, updated_at DESC LIMIT 6",
            )
            .and_then(|mut st| {
                st.query_map(params![project_id], |r| {
                    let kind: String = r.get(0)?;
                    let title: String = r.get::<_, Option<String>>(1)?.unwrap_or_default();
                    let content: String = r.get::<_, Option<String>>(2)?.unwrap_or_default();
                    let cc: String = content.chars().take(200).collect();
                    Ok(format!("- [{kind}] {title}：{cc}"))
                })
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default();
        if mems.is_empty() {
            mems.push("（暂无）".into());
        }
        let mut hist: Vec<(String, String)> = c
            .prepare(
                "SELECT role, content FROM chat_messages WHERE conversation_id=? ORDER BY created_at DESC, rowid DESC LIMIT 14",
            )
            .and_then(|mut st| {
                st.query_map(params![conv_id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })
                .map(|it| it.flatten().collect())
            })
            .unwrap_or_default();
        hist.reverse();
        drop(c);
        let mut prompt = String::new();
        prompt.push_str("你是 FlowLens Codex 的「需求分析师 + 项目经理」。用户在「需求对话」里和你讨论要做的事：\n");
        prompt.push_str("1. 用简洁中文回应，帮用户把需求问清楚；信息不够就提问，不要硬猜。\n");
        prompt.push_str("2. 当需求已经明确到可以拆成执行任务时，在回答最末尾附上一个 ```flc-tasks 代码块，内容是纯 JSON（块内不要写注释和别的文字）：\n");
        prompt.push_str("{\"tasks\":[{\"title\":\"动宾结构，不超过30字\",\"role_id\":\"role-dev\",\"spec_md\":\"任务简报：背景、要改什么、约束\",\"acceptance\":[\"可验证的验收标准\"],\"verify_cmd\":\"可选验证命令\",\"depends_on\":[]}]}\n");
        prompt.push_str("规则：\n- 每个任务 15-30 分钟可完成、改动聚焦；大需求拆成 2-5 个子任务，用 depends_on（从 0 开始的索引）表达先后。\n");
        prompt.push_str("- role_id 只能从下面角色清单里选；实现类用 role-dev，方案设计 role-architect，测试 role-qa，审查 role-reviewer，需求梳理 role-product。\n");
        prompt.push_str(
            "- 代码块之外的文字会直接显示给用户，保持精炼；还不需要建任务时不要输出代码块。\n",
        );
        prompt.push_str("3. 用户明确要你长期记住某件事（例如「记住你叫老登」「记住这个约定」）时，除了文字确认，必须在回答最末尾附上一个 ```flc-memory 代码块，内容是纯 JSON（块内不要写注释和别的文字）：\n");
        prompt.push_str("{\"memories\":[{\"title\":\"简短标题\",\"content\":\"要记住的内容，写成以后脱离上下文也看得懂的完整一句话\",\"kind\":\"fact\",\"scope\":\"global\"}]}\n");
        prompt.push_str("- kind 只能是 fact / convention / decision / pitfall / api / lesson；用户说「系统级 / 全局 / 跨项目 / 长期」用 scope=global，属于某个项目仓库的用 project。\n");
        prompt.push_str("- 只有用户明确要求记住时才输出这个代码块；不要假装记住却不输出。\n- 只讨论需求、任务和记忆，不执行代码修改。\n\n");
        if let Some((name, desc, repo, conv)) = &proj {
            prompt.push_str(&format!(
                "当前项目：{name}\n项目描述：{}\n仓库：{repo}\n",
                if desc.is_empty() { "（无）" } else { desc }
            ));
            let cc: String = conv.chars().take(1200).collect();
            if !cc.trim().is_empty() {
                prompt.push_str(&format!("项目规约：\n{cc}\n"));
            }
        } else {
            prompt.push_str("当前还没有绑定项目（任务会建到用户随后选择的项目里）。\n");
        }
        prompt.push_str(&format!("可用角色：{}\n", roles.join("，")));
        prompt.push_str("相关生效记忆：\n");
        prompt.push_str(&mems.join("\n"));
        prompt.push_str("\n\n对话历史：\n");
        for (role, content) in &hist {
            let who = if role == "user" { "用户" } else { "助手" };
            let cc: String = content.chars().take(1200).collect();
            prompt.push_str(&format!("[{who}] {cc}\n"));
        }
        prompt.push_str("\n请回复用户最新一条消息。");
        Ok((prompt, cwd))
    }

    /// 发一条消息：存用户消息 → 调 codex exec 拿回复 → 解析任务提案 → 存助手消息
    pub fn send_chat(&self, p: &Value) -> Result<Value, String> {
        let conv_id = p
            .get("conversation_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let text = p
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if conv_id.is_empty() {
            return Err("缺少对话".into());
        }
        if text.is_empty() {
            return Err("消息不能为空".into());
        }
        if text.chars().count() > 6000 {
            return Err("单条消息太长了（最多 6000 字）".into());
        }
        let user_id = new_id("msg");
        let t_user = now();
        let project_id = {
            let c = self.db.lock().unwrap();
            let row: Option<(String, String)> = c
                .query_row(
                    "SELECT project_id, title FROM conversations WHERE id=? AND deleted_at IS NULL",
                    params![conv_id],
                    |r| {
                        Ok((
                            r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                            r.get::<_, String>(1)?,
                        ))
                    },
                )
                .ok();
            let Some((pid, title)) = row else {
                return Err("对话不存在".into());
            };
            c.execute(
                "INSERT INTO chat_messages(id,conversation_id,role,content,meta_json,created_at) VALUES(?,?,?,?,?,?)",
                params![user_id, conv_id, "user", text, "{}", t_user],
            )
            .map_err(|e| format!("保存消息失败: {e}"))?;
            let new_title = if title.trim().is_empty() || title == "新对话" {
                text.chars().take(20).collect::<String>()
            } else {
                title
            };
            c.execute(
                "UPDATE conversations SET updated_at=?, title=? WHERE id=?",
                params![t_user, new_title, conv_id],
            )
            .ok();
            pid
        };
        let (prompt, cwd) = self.build_chat_prompt(&conv_id, &project_id)?;
        let (bin, extra) = self.codex_launch();
        let res = codex::exec_once(&bin, &extra, &cwd, &prompt, Duration::from_secs(240));
        let (content, mut meta) = match res {
            Ok(reply) => {
                let (clean, tasks) = parse_task_proposals(&reply);
                let (clean, memories) = parse_memory_proposals(&clean);
                let body = if clean.is_empty() {
                    "（模型只返回了任务提案，没有正文）".to_string()
                } else {
                    clean
                };
                (body, json!({"tasks": tasks, "memories": memories}))
            }
            Err(e) => (format!("（这次没能拿到回复：{e}）"), json!({"error": e})),
        };
        let asst_id = new_id("msg");
        let t_asst = now();
        let tasks = meta.get("tasks").cloned().unwrap_or(json!([]));
        // 对话里用户要求记住的事：直接落成「生效中」记忆（用户明确指令，不再等审校）
        let mut saved_memories: Vec<Value> = vec![];
        for m in meta
            .get("memories")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
        {
            let scope = if m.get("scope").and_then(|v| v.as_str()) == Some("global") {
                "global"
            } else {
                "project"
            };
            let kind = normalize_mem_kind(m.get("kind").and_then(|v| v.as_str()).unwrap_or("fact"));
            let payload = json!({
                "scope": scope,
                "scope_id": if scope == "global" { "" } else { project_id.as_str() },
                "kind": kind,
                "title": m.get("title").and_then(|v| v.as_str()).unwrap_or(""),
                "content": m.get("content").and_then(|v| v.as_str()).unwrap_or(""),
                "status": "active",
                "evidence": [format!("chat:{conv_id}")],
            });
            if let Ok(r) = self.add_memory(&payload) {
                saved_memories.push(json!({"id": r.get("id"), "title": payload["title"], "kind": kind, "scope": scope}));
            }
        }
        if !saved_memories.is_empty() {
            if let Some(o) = meta.as_object_mut() {
                o.insert("saved_memories".into(), json!(saved_memories));
            }
        }
        {
            let c = self.db.lock().unwrap();
            c.execute(
                "INSERT INTO chat_messages(id,conversation_id,role,content,meta_json,created_at) VALUES(?,?,?,?,?,?)",
                params![asst_id, conv_id, "assistant", content, meta.to_string(), t_asst],
            )
            .map_err(|e| format!("保存回复失败: {e}"))?;
            let summary: String = content.chars().take(160).collect();
            c.execute(
                "UPDATE conversations SET updated_at=?, summary=? WHERE id=?",
                params![t_asst, summary, conv_id],
            )
            .ok();
        }
        Ok(json!({
            "ok": true,
            "conversation_id": conv_id,
            "user_message_id": user_id,
            "assistant": {
                "id": asst_id, "role": "assistant", "content": content,
                "meta": meta, "created_at": t_asst,
            },
            "tasks": tasks,
            "memories": saved_memories,
        }))
    }

    /// 直接写入一条对话消息（脚本/测试/演示用，不经过模型）
    pub fn chat_seed(&self, p: &Value) -> Result<Value, String> {
        let conv_id = p
            .get("conversation_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let role = p
            .get("role")
            .and_then(|v| v.as_str())
            .filter(|r| *r == "user" || *r == "assistant")
            .unwrap_or("user")
            .to_string();
        let content = p
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let tasks = match p.get("tasks") {
            Some(Value::Array(a)) => normalize_proposal_array(a),
            Some(Value::String(s)) => {
                let v: Value = serde_json::from_str(s).unwrap_or(json!([]));
                normalize_proposal_array(v.as_array().cloned().unwrap_or_default().as_slice())
            }
            _ => vec![],
        };
        let meta = if tasks.is_empty() {
            json!({})
        } else {
            json!({ "tasks": tasks })
        };
        let id = new_id("msg");
        let t = now();
        let c = self.db.lock().unwrap();
        let exists: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM conversations WHERE id=? AND deleted_at IS NULL",
                params![conv_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            return Err("对话不存在".into());
        }
        c.execute(
            "INSERT INTO chat_messages(id,conversation_id,role,content,meta_json,created_at) VALUES(?,?,?,?,?,?)",
            params![id, conv_id, role, content, meta.to_string(), t],
        )
        .map_err(|e| format!("写入消息失败: {e}"))?;
        if role == "user" {
            c.execute(
                "UPDATE conversations SET updated_at=?, title=CASE WHEN title IN ('','新对话') THEN ? ELSE title END WHERE id=?",
                params![t, content.chars().take(20).collect::<String>(), conv_id],
            )
            .ok();
        } else {
            c.execute(
                "UPDATE conversations SET updated_at=? WHERE id=?",
                params![t, conv_id],
            )
            .ok();
        }
        Ok(json!({"id": id, "conversation_id": conv_id, "role": role, "tasks": tasks}))
    }
}

fn normalize_proposal_array(arr: &[Value]) -> Vec<Value> {
    normalize_proposals(&json!({ "tasks": arr }))
}

#[cfg(test)]
mod v2_tests {
    use super::*;

    #[test]
    fn parse_proposals_extracts_block_and_cleans_text() {
        let raw = "好，我帮你拆成两个任务。\n\n```flc-tasks\n{\"tasks\":[{\"title\":\"建登录页\",\"role_id\":\"role-dev\",\"spec_md\":\"做页面\",\"acceptance\":[\"能登录\",\"  \"],\"depends_on\":[]},{\"title\":\"补接口测试\",\"role_id\":\"role-qa\",\"depends_on\":[0,9]},{\"title\":\"  \"}]}\n```\n";
        let (clean, tasks) = parse_task_proposals(raw);
        assert_eq!(clean, "好，我帮你拆成两个任务。");
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0]["title"], "建登录页");
        assert_eq!(tasks[0]["acceptance"], json!(["能登录"]));
        assert_eq!(tasks[1]["role_id"], "role-qa");
        assert_eq!(tasks[1]["depends_on"], json!([0]));
    }

    #[test]
    fn parse_proposals_tolerates_missing_or_broken_block() {
        let (c1, t1) = parse_task_proposals("先聊聊需求吧");
        assert_eq!(c1, "先聊聊需求吧");
        assert!(t1.is_empty());
        let raw = "说明\n```flc-tasks\n{不是 JSON}\n```";
        let (c2, t2) = parse_task_proposals(raw);
        assert_eq!(c2, raw);
        assert!(t2.is_empty());
        let (c3, t3) = parse_task_proposals(
            "说明\n```flc-tasks\n{\"tasks\":[{\"title\":\"x\",\"role_id\":\"胡说\"}]}\n```",
        );
        assert_eq!(c3, "说明");
        assert_eq!(t3[0]["role_id"], "role-dev");
    }

    #[test]
    fn resolve_codex_bin_picks_first_existing_candidate() {
        let dir = std::env::temp_dir().join(format!("flc-bin-{}", new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("codex");
        std::fs::write(&f, "#!/bin/sh\n").unwrap();
        let miss = dir.join("nope");
        assert_eq!(
            find_codex_in(&[miss.clone(), f.clone()]),
            Some(f.to_string_lossy().to_string())
        );
        assert_eq!(find_codex_in(&[miss]), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn child_path_prepends_bin_dir_and_keeps_raw_path_entries() {
        let p = child_path("/tmp/fakebin/codex");
        let parts: Vec<&str> = p.split(if cfg!(windows) { ';' } else { ':' }).collect();
        assert_eq!(parts[0], "/tmp/fakebin");
        if cfg!(target_os = "macos") {
            assert!(parts.contains(&"/opt/homebrew/bin"));
        }
    }

    #[test]
    fn verification_failure_reason_keeps_error_line_with_exit_and_cmd() {
        let reason = verification_failure_reason(
            &json!(127),
            "pnpm test",
            "> app@0.1.0 test\nsh: node: command not found\n ELIFECYCLE  Test failed.",
        );
        assert!(reason.contains("exit 127"));
        assert!(reason.contains("pnpm test"));
        assert!(reason.contains("错误输出：sh: node: command not found"));
        assert!(!reason.contains("> app@0.1.0 test"));
        assert!(!reason.contains('\n'));
    }

    #[test]
    fn verification_failure_reason_prefers_root_cause_over_benign_error_text() {
        let reason = verification_failure_reason(
            &json!(127),
            "pnpm test",
            "> error-app@0.1.0 test\n✓ 0 errors\nsh: node: command not found\nELIFECYCLE Test failed.",
        );
        assert!(reason.ends_with("；错误输出：sh: node: command not found"));
        assert!(!reason.contains("error-app"));
        assert!(!reason.contains("0 errors"));
    }

    #[test]
    fn verification_failure_reason_ignores_command_echo_for_soft_error_fallback() {
        let reason = verification_failure_reason(
            &json!(1),
            "pnpm test",
            "> error-app@0.1.0 test\nunexpected response",
        );
        assert!(reason.ends_with("；错误输出：unexpected response"));
    }

    #[test]
    fn verification_failure_reason_falls_back_to_last_non_empty_line() {
        let reason = verification_failure_reason(
            &json!(1),
            "sh check.sh",
            "step 1\nstep 2\n\nunexpected status\n",
        );
        assert!(reason.ends_with("；错误输出：unexpected status"));
    }

    #[test]
    fn verification_failure_reason_finds_root_cause_at_end_of_long_output() {
        let output = format!("{}\nsh: node: command not found", "构建日志\n".repeat(300));
        assert!(output.chars().count() > 1200);
        let reason = verification_failure_reason(&json!(127), "pnpm test", &output);
        assert!(reason.ends_with("；错误输出：sh: node: command not found"));
    }

    #[test]
    fn verification_failure_reason_truncates_cmd_and_error_by_chars() {
        let cmd = "验".repeat(300);
        let output = format!("错误：{}", "错".repeat(2000));
        let reason = verification_failure_reason(&json!(2), &cmd, &output);
        assert!(reason.contains("exit 2"));
        let cmd_part = reason
            .strip_prefix("验证命令未通过（exit 2）：")
            .and_then(|s| s.split("；错误输出：").next())
            .unwrap();
        let error_part = reason.split("；错误输出：").nth(1).unwrap();
        assert_eq!(cmd_part.chars().count(), VERIFY_CMD_MAX_CHARS + 1);
        assert_eq!(error_part.chars().count(), VERIFY_ERROR_MAX_CHARS + 1);
        assert!(cmd_part.ends_with('…'));
        assert!(error_part.ends_with('…'));
    }

    #[test]
    fn verification_failure_reason_omits_error_suffix_for_empty_output() {
        let reason = verification_failure_reason(&json!(1), "false", "  \n\t\n");
        assert_eq!(reason, "验证命令未通过（exit 1）：false");
    }
}

/// 按模板历史运行结果选模型：route_by_perf=1 时取同模板通过率最高（并列取运行数少的）的模型。
pub fn route_model_for_template(c: &rusqlite::Connection, tpl: &str) -> Option<String> {
    let on = get_setting(c, "route_by_perf")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false);
    if !on || tpl.is_empty() {
        return None;
    }
    let mut st = c
        .prepare(
            "SELECT r.model, COUNT(*), SUM(CASE WHEN r.status='succeeded' THEN 1 ELSE 0 END) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.template_id=?1 AND r.model<>'' AND t.deleted_at IS NULL AND r.status IN ('succeeded','failed','cancelled') GROUP BY 1",
        )
        .ok()?;
    let it = st
        .query_map(params![tpl], |r| {
            Ok((
                db::row_str(r, 0),
                r.get::<_, i64>(1).unwrap_or(0),
                r.get::<_, i64>(2).unwrap_or(0),
            ))
        })
        .ok()?;
    let mut best: Option<(String, f64, i64)> = None;
    for (m, n, ok) in it.filter_map(|x| x.ok()) {
        if n <= 0 {
            continue;
        }
        let rate = ok as f64 / n as f64;
        let better = match &best {
            None => true,
            Some((_, br, bn)) => rate > *br + 1e-9 || ((rate - *br).abs() < 1e-9 && n < *bn),
        };
        if better {
            best = Some((m, rate, n));
        }
    }
    best.map(|b| b.0)
}

/// 统计聚合（只读）：传入连接即可计算，不依赖 Engine。
pub fn performance_of(c: &Connection) -> Value {
    use std::collections::HashMap;
    #[derive(Default, Clone)]
    struct Acc {
        runs: i64,
        passed: i64,
        failed: i64,
        tin: i64,
        tout: i64,
        tcached: i64,
        cost: f64,
        dur_sum: f64,
        dur_n: i64,
        self_fix: i64,
    }
    impl Acc {
        fn add(&mut self, o: &Acc) {
            self.runs += o.runs;
            self.passed += o.passed;
            self.failed += o.failed;
            self.tin += o.tin;
            self.tout += o.tout;
            self.tcached += o.tcached;
            self.cost += o.cost;
            self.dur_sum += o.dur_sum;
            self.dur_n += o.dur_n;
            self.self_fix += o.self_fix;
        }
        fn to_json(&self, extra: Vec<(&str, Value)>) -> Value {
            let mut m = serde_json::Map::new();
            for (k, v) in extra {
                m.insert(k.to_string(), v);
            }
            m.insert("runs".into(), json!(self.runs));
            m.insert("passed".into(), json!(self.passed));
            m.insert("failed".into(), json!(self.failed));
            m.insert(
                "pass_rate".into(),
                json!(if self.runs > 0 {
                    (self.passed as f64 / self.runs as f64 * 1000.0).round() / 10.0
                } else {
                    0.0
                }),
            );
            m.insert(
                    "tokens".into(),
                    json!({"in": self.tin, "out": self.tout, "cached": self.tcached, "total": self.tin + self.tout}),
                );
            m.insert(
                "cost_usd".into(),
                json!((self.cost * 10000.0).round() / 10000.0),
            );
            m.insert(
                "avg_duration_secs".into(),
                json!(if self.dur_n > 0 {
                    (self.dur_sum / self.dur_n as f64).round() as i64
                } else {
                    0
                }),
            );
            m.insert("self_fix".into(), json!(self.self_fix));
            // ETA 预估：无历史数据为 0（界面显示 —），有数据取该维度平均耗时
            m.insert(
                "eta_secs".into(),
                json!(if self.dur_n > 0 {
                    (self.dur_sum / self.dur_n as f64).round() as i64
                } else {
                    0
                }),
            );
            Value::Object(m)
        }
    }
    // 单价表：设置 model_prices = {"模型":{"in":每百万输入美元,"out":每百万输出美元,"cached":每百万缓存美元}}
    let prices: Value = get_setting(&c, "model_prices")
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(json!({}));
    let role_names: HashMap<String, String> = c
        .prepare("SELECT id,name FROM roles")
        .ok()
        .map(|mut st| {
            st.query_map([], |r| Ok((db::row_str(r, 0), db::row_str(r, 1))))
                .ok()
                .map(|it| it.filter_map(|x| x.ok()).collect())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let proj_names: HashMap<String, String> = c
        .prepare("SELECT id,name FROM projects")
        .ok()
        .map(|mut st| {
            st.query_map([], |r| Ok((db::row_str(r, 0), db::row_str(r, 1))))
                .ok()
                .map(|it| it.filter_map(|x| x.ok()).collect())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let mut by_role: HashMap<String, Acc> = HashMap::new();
    let mut by_model: HashMap<String, Acc> = HashMap::new();
    let mut by_proj: HashMap<String, Acc> = HashMap::new();
    let mut by_tpl: HashMap<(String, String), Acc> = HashMap::new();
    let mut total = Acc::default();
    let mut st = match c.prepare(
            "SELECT COALESCE(NULLIF(r.model,''),''), COALESCE(t.role_id,''), COALESCE(t.project_id,''), COALESCE(t.template_id,''), COALESCE(r.status,''), COALESCE(r.tokens_in,0), COALESCE(r.tokens_out,0), COALESCE(r.tokens_cached,0), COALESCE(r.cost_usd,0.0), COALESCE(r.started_at,0), COALESCE(r.ended_at,0) FROM task_runs r JOIN tasks t ON t.id=r.task_id WHERE t.deleted_at IS NULL",
        ) {
            Ok(x) => x,
            Err(e) => return json!({"error": e.to_string(), "empty": true, "runs_total": 0}),
        };
    let rows = st
        .query_map([], |r| {
            Ok((
                db::row_str(r, 0),
                db::row_str(r, 1),
                db::row_str(r, 2),
                db::row_str(r, 3),
                db::row_str(r, 4),
                r.get::<_, i64>(5).unwrap_or(0),
                r.get::<_, i64>(6).unwrap_or(0),
                r.get::<_, i64>(7).unwrap_or(0),
                r.get::<_, f64>(8).unwrap_or(0.0),
                r.get::<_, i64>(9).unwrap_or(0),
                r.get::<_, i64>(10).unwrap_or(0),
            ))
        })
        .ok();
    if let Some(it) = rows {
        for row in it.filter_map(|x| x.ok()) {
            let (model, role_id, proj_id, tpl, status, tin, tout, tcached, cost, t0, t1) = row;
            let mut a = Acc {
                runs: 1,
                passed: if status == "succeeded" { 1 } else { 0 },
                failed: if ["failed", "cancelled", "blocked"].contains(&status.as_str()) {
                    1
                } else {
                    0
                },
                tin,
                tout,
                tcached,
                cost,
                dur_sum: if t1 > t0 { (t1 - t0) as f64 } else { 0.0 },
                dur_n: if t1 > t0 { 1 } else { 0 },
                self_fix: 0,
            };
            if a.cost <= 0.0 {
                if let Some(pr) = prices.get(&model) {
                    let pin = pr.get("in").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let pout = pr.get("out").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let pc = pr.get("cached").and_then(|v| v.as_f64()).unwrap_or(pin);
                    a.cost =
                        (tin as f64 * pin + tout as f64 * pout + tcached as f64 * pc) / 1_000_000.0;
                }
            }
            total.add(&a);
            by_role.entry(role_id.clone()).or_default().add(&a);
            by_model
                .entry(if model.is_empty() {
                    "(未记录)".to_string()
                } else {
                    model.clone()
                })
                .or_default()
                .add(&a);
            by_proj.entry(proj_id.clone()).or_default().add(&a);
            if !tpl.is_empty() {
                by_tpl
                    .entry((
                        tpl.clone(),
                        if model.is_empty() {
                            "(未记录)".to_string()
                        } else {
                            model.clone()
                        },
                    ))
                    .or_default()
                    .add(&a);
            }
        }
    }
    // 自修轮次：task_events.kind='self_fix' 按任务归属统计到角色 / 项目
    if let Ok(mut st2) = c.prepare(
            "SELECT COALESCE(t.role_id,''), COALESCE(t.project_id,''), COUNT(*) FROM task_events e JOIN tasks t ON t.id=e.task_id WHERE e.kind='self_fix' AND t.deleted_at IS NULL GROUP BY 1,2",
        ) {
            if let Ok(it) = st2.query_map([], |r| {
                Ok((db::row_str(r, 0), db::row_str(r, 1), r.get::<_, i64>(2).unwrap_or(0)))
            }) {
                for (rid, pid, n) in it.filter_map(|x| x.ok()) {
                    by_role.entry(rid).or_default().self_fix += n;
                    by_proj.entry(pid).or_default().self_fix += n;
                    total.self_fix += n;
                }
            }
        }
    let fmt =
        |map: HashMap<String, Acc>, name: &HashMap<String, String>, key: &str| -> Vec<Value> {
            let mut v: Vec<(String, Acc)> = map.into_iter().collect();
            v.sort_by(|a, b| b.1.runs.cmp(&a.1.runs).then(a.0.cmp(&b.0)));
            v.into_iter()
                .map(|(k, a)| {
                    let label = name.get(&k).cloned().unwrap_or_else(|| k.clone());
                    a.to_json(vec![(key, json!(k)), ("name", json!(label))])
                })
                .collect()
        };
    let mut ab: Vec<Value> = by_tpl
        .into_iter()
        .map(|((tpl, model), a)| {
            a.to_json(vec![("template_id", json!(tpl)), ("model", json!(model))])
        })
        .collect();
    ab.sort_by(|a, b| {
        a["template_id"]
            .as_str()
            .cmp(&b["template_id"].as_str())
            .then(
                b["pass_rate"]
                    .as_f64()
                    .partial_cmp(&a["pass_rate"].as_f64())
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
    });
    let mut out = total.to_json(vec![]);
    let runs_total = total.runs;
    out["runs_total"] = json!(runs_total);
    out["empty"] = json!(runs_total == 0);
    out["by_role"] = json!(fmt(by_role, &role_names, "role_id"));
    out["by_model"] = json!(fmt(by_model, &HashMap::new(), "model"));
    out["by_project"] = json!(fmt(by_proj, &proj_names, "project_id"));
    out["ab"] = json!(ab);
    out["route_by_perf"] = json!(get_setting(&c, "route_by_perf")
        .map(|v| v == "1" || v == "true")
        .unwrap_or(false));
    out
}

fn pick_memory_lines(final_text: &str, verify: &Value) -> Vec<(&'static str, String)> {
    const TAGS: [&str; 7] = ["约定", "规则", "坑", "注意", "教训", "经验", "结论"];
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let ok_len = |c: &str| {
        let n = c.chars().count();
        (6..=300).contains(&n)
    };
    for line in final_text.lines() {
        if out.len() >= 3 {
            break;
        }
        let l = line.trim().trim_start_matches(['-', '*', ' ']).trim();
        let Some((tag, rest)) = l.split_once(['：', ':']) else {
            continue;
        };
        let tag = tag.trim();
        if !TAGS.contains(&tag) {
            continue;
        }
        let content = rest.trim();
        if !ok_len(content) || !seen.insert(content.to_string()) {
            continue;
        }
        let kind: &'static str = if ["坑", "注意", "教训"].contains(&tag) {
            "pitfall"
        } else {
            "fact"
        };
        out.push((kind, content.to_string()));
    }
    if out.is_empty() {
        const KW: [&str; 8] = [
            "根因",
            "原因是",
            "修复",
            "失败",
            "报错",
            "必须",
            "禁止",
            "不要",
        ];
        const PIT: [&str; 6] = ["根因", "失败", "报错", "禁止", "不要", "原因"];
        for line in final_text.lines() {
            if out.len() >= 2 {
                break;
            }
            let l = line
                .trim()
                .trim_start_matches(['-', '*', '#', ' ', '>'])
                .trim();
            let n = l.chars().count();
            if !(10..=240).contains(&n) || l.starts_with("```") {
                continue;
            }
            if !KW.iter().any(|k| l.contains(k)) {
                continue;
            }
            if !seen.insert(l.to_string()) {
                continue;
            }
            let kind: &'static str = if PIT.iter().any(|k| l.contains(k)) {
                "pitfall"
            } else {
                "fact"
            };
            out.push((kind, l.to_string()));
        }
    }
    let vok = verify.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
    if !vok {
        let out_txt = verify.get("output").and_then(|v| v.as_str()).unwrap_or("");
        if let Some(err) = out_txt.lines().map(|x| x.trim()).find(|x| {
            let low = x.to_lowercase();
            x.chars().count() >= 8
                && (low.contains("error")
                    || low.contains("fail")
                    || x.contains("失败")
                    || x.contains("错误"))
        }) {
            let c: String = err.chars().take(200).collect();
            let content = format!("验证失败：{c}");
            if seen.insert(content.clone()) {
                out.push(("pitfall", content));
            }
        }
    }
    out.truncate(4);
    out
}

#[cfg(test)]
mod mem_extract_tests {
    use super::*;

    #[test]
    fn tagged_lines_become_candidates() {
        let text = "- 坑：构建前必须先清 target，否则磁盘爆掉\n- 约定：提交信息一律中文\n闲聊一句";
        let out = pick_memory_lines(text, &Value::Null);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0, "pitfall");
        assert!(out[0].1.contains("清 target"));
        assert_eq!(out[1].0, "fact");
        assert!(out[1].1.contains("中文"));
    }

    #[test]
    fn keyword_fallback_when_no_tags() {
        let text = "排查过程忽略\n根因是缓存文件没清理导致旧配置生效\n其余正常";
        let out = pick_memory_lines(text, &Value::Null);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, "pitfall");
        assert!(out[0].1.contains("根因"));
    }

    #[test]
    fn failed_verify_captures_first_error_line() {
        let v = json!({"ok": false, "output": "running\nFAIL tests/foo.test.mjs\n1 failed"});
        let out = pick_memory_lines("一切正常", &v);
        assert_eq!(out.len(), 1);
        assert!(out[0].1.starts_with("验证失败："));
        assert!(out[0].1.contains("FAIL"));
        // 同一个验证结果再抽一次不会重复
        let again = pick_memory_lines("一切正常", &v);
        assert_eq!(again.len(), 1);
    }
}

#[cfg(target_os = "macos")]
fn autostart_plist_path() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join("Library/LaunchAgents/dev.laoliu.flowlens-codex.plist"))
}

fn semver_gt(a: &str, b: &str) -> bool {
    if a.is_empty() {
        return false;
    }
    let pa: Vec<u64> = a.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let pb: Vec<u64> = b.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    for i in 0..pa.len().max(pb.len()) {
        let x = pa.get(i).copied().unwrap_or(0);
        let y = pb.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(test)]
mod semver_tests {
    use super::semver_gt;

    #[test]
    fn semver_compare() {
        assert!(semver_gt("0.2.0", "0.1.0"));
        assert!(semver_gt("0.1.10", "0.1.9"));
        assert!(!semver_gt("0.1.0", "0.1.0"));
        assert!(!semver_gt("", "0.1.0"));
        assert!(!semver_gt("0.1.0", "0.1"));
    }
}

fn now_sec() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn embed_text(url: &str, model: &str, text: &str) -> Result<Vec<f32>, String> {
    let body = json!({"model": model, "input": text});
    let out = std::process::Command::new("curl")
        .args([
            "-s",
            "-m",
            "30",
            "-X",
            "POST",
            &format!("{}/api/embed", url.trim_end_matches('/')),
            "-H",
            "Content-Type: application/json",
            "-d",
            &body.to_string(),
        ])
        .output()
        .map_err(|e| e.to_string())?;
    let v: Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("embed 返回无法解析: {e}"))?;
    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        return Err(err.to_string());
    }
    let arr = v
        .get("embeddings")
        .and_then(|x| x.get(0))
        .and_then(|x| x.as_array())
        .ok_or_else(|| "embed 返回缺 embeddings".to_string())?;
    Ok(arr
        .iter()
        .filter_map(|x| x.as_f64())
        .map(|x| x as f32)
        .collect())
}

fn vec_to_blob(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

fn blob_to_vec(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0f32, 0f32, 0f32);
    for i in 0..a.len() {
        dot += a[i] * b[i];
        na += a[i] * a[i];
        nb += b[i] * b[i];
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

#[cfg(test)]
mod embedding_tests {
    use super::{blob_to_vec, cosine, vec_to_blob};

    #[test]
    fn vec_roundtrip_and_cosine() {
        let v = vec![1.0f32, 2.0, 3.0];
        assert_eq!(blob_to_vec(&vec_to_blob(&v)), v);
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(cosine(&[1.0], &[1.0, 2.0]), 0.0);
        assert_eq!(cosine(&req_zero(), &[1.0]), 0.0);
    }
    fn req_zero() -> [f32; 1] {
        [0.0]
    }
}
