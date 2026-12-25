// FlowLens Codex · 存储层：SQLite 打开、建表、内建角色、通用工具
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SEQ: AtomicU64 = AtomicU64::new(1);

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn new_id(prefix: &str) -> String {
    // 秒(8) + 进程内序号(3) + 毫秒低位(2) + pid 低位(3)：同进程不重号，跨进程（CLI 多次调用 / 多实例）也不撞。
    // 早先只用了「秒 + 进程内序号」，每次起新进程序号都从 1 开始，同一秒内建两条任务就撞主键。
    let n = SEQ.fetch_add(1, Ordering::SeqCst) & 0xfff;
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_millis() as u64)
        .unwrap_or(0)
        & 0xff;
    let pid = (std::process::id() as u64) & 0xfff;
    format!("{}_{:x}{:03x}{:02x}{:03x}", prefix, now(), n, ms, pid)
}

fn home_dir() -> PathBuf {
    // Windows 用 USERPROFILE，其余用 HOME
    std::env::var("HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("USERPROFILE").ok())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 展开开头的 ~（配置里允许写 ~/xxx）
pub fn expand_tilde(p: &str) -> String {
    let t = p.trim();
    if t == "~" {
        return home_dir().to_string_lossy().to_string();
    }
    if let Some(rest) = t.strip_prefix("~/").or_else(|| t.strip_prefix("~\\")) {
        return home_dir().join(rest).to_string_lossy().to_string();
    }
    t.to_string()
}

/// 应用配置目录（独立于数据目录，只放 config.json）：
/// FLC_CONFIG_DIR > macOS ~/Library/Application Support/FlowLens Codex > Windows %APPDATA%\FlowLens Codex > ~/.config/flowlens-codex
pub fn config_dir() -> PathBuf {
    if let Ok(d) = std::env::var("FLC_CONFIG_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(expand_tilde(&d));
        }
    }
    #[cfg(target_os = "macos")]
    {
        home_dir().join("Library/Application Support/FlowLens Codex")
    }
    #[cfg(windows)]
    {
        std::env::var("APPDATA")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join("AppData/Roaming"))
            .join("FlowLens Codex")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".config"))
            .join("flowlens-codex")
    }
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

/// 默认数据目录（与程序文件、~/.hermes 都无关）：
/// macOS ~/Library/Application Support/FlowLens Codex/data > Windows %LOCALAPPDATA%\FlowLens Codex\data > ~/.local/share/flowlens-codex
pub fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        config_dir().join("data")
    }
    #[cfg(windows)]
    {
        std::env::var("LOCALAPPDATA")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join("AppData/Local"))
            .join("FlowLens Codex")
            .join("data")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var("XDG_DATA_HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".local/share"))
            .join("flowlens-codex")
    }
}

/// 读应用配置（config.json）。不存在或损坏时返回空对象，不报错。
pub fn read_config() -> Value {
    std::fs::read_to_string(config_file())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}))
}

pub fn write_config(cfg: &Value) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("建配置目录失败: {e}"))?;
    let text = serde_json::to_string_pretty(cfg).map_err(|e| format!("序列化配置失败: {e}"))?;
    std::fs::write(config_file(), text).map_err(|e| format!("写入配置失败: {e}"))
}

/// 配置里的数据目录（未设置或为空返回 None）
pub fn config_data_dir() -> Option<PathBuf> {
    let cfg = read_config();
    cfg.get("data_dir")
        .and_then(|v| v.as_str())
        .map(expand_tilde)
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

/// 旧版默认数据目录（v1 落在 ~/.flowlens-codex），仅用于一次性迁移
pub fn legacy_data_dir() -> PathBuf {
    home_dir().join(".flowlens-codex")
}

/// 生效数据目录：FLC_DATA_DIR 环境变量 > 设置里的 data_dir > 系统默认位置
pub fn data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("FLC_DATA_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(expand_tilde(&d));
        }
    }
    if let Some(d) = config_data_dir() {
        return d;
    }
    default_data_dir()
}

/// 数据目录来源，给设置界面显示：env / config / default
pub fn data_dir_source() -> &'static str {
    if std::env::var("FLC_DATA_DIR")
        .map(|d| !d.trim().is_empty())
        .unwrap_or(false)
    {
        "env"
    } else if config_data_dir().is_some() {
        "config"
    } else {
        "default"
    }
}

/// 从旧目录（~/.flowlens-codex）搬到新默认目录：只在目标还没有库、且不是环境变量指定时做一次。
fn migrate_legacy_data(dir: &std::path::Path) {
    if data_dir_source() == "env" {
        return;
    }
    if dir.join("flowlens-codex.db").exists() {
        return;
    }
    let legacy = legacy_data_dir();
    if !legacy.join("flowlens-codex.db").exists() || legacy == dir {
        return;
    }
    for name in [
        "flowlens-codex.db",
        "flowlens-codex.db-wal",
        "flowlens-codex.db-shm",
    ] {
        let src = legacy.join(name);
        if src.exists() {
            let _ = std::fs::copy(&src, dir.join(name));
        }
    }
}

pub fn open() -> Result<Connection, String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("建数据目录失败: {e}"))?;
    migrate_legacy_data(&dir);
    let path = dir.join("flowlens-codex.db");
    let conn = Connection::open(&path).map_err(|e| format!("打开数据库失败: {e}"))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;",
    )
    .map_err(|e| format!("设置 PRAGMA 失败: {e}"))?;
    migrate(&conn)?;
    seed(&conn)?;
    Ok(conn)
}

pub fn migrate(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(SCHEMA)
        .map_err(|e| format!("建表失败: {e}"))?;
    // 旧库升级：记录运行所属进程号（跨进程判断孤儿运行用）
    let has_owner = conn
        .prepare("PRAGMA table_info(task_runs)")
        .and_then(|mut st| {
            let v: Vec<String> = st
                .query_map([], |r| r.get::<_, String>(1))?
                .flatten()
                .collect();
            Ok(v)
        })
        .map(|v| v.iter().any(|c| c == "owner_pid"))
        .unwrap_or(true);
    if !has_owner {
        conn.execute("ALTER TABLE task_runs ADD COLUMN owner_pid INTEGER", [])
            .map_err(|e| format!("升级任务运行表失败: {e}"))?;
    }
    // 旧库升级：任务归档时间（NULL = 未归档）
    let has_archived = conn
        .prepare("PRAGMA table_info(tasks)")
        .and_then(|mut st| {
            let v: Vec<String> = st
                .query_map([], |r| r.get::<_, String>(1))?
                .flatten()
                .collect();
            Ok(v)
        })
        .map(|v| v.iter().any(|c| c == "archived_at"))
        .unwrap_or(true);
    if !has_archived {
        conn.execute("ALTER TABLE tasks ADD COLUMN archived_at INTEGER", [])
            .map_err(|e| format!("升级任务表失败: {e}"))?;
    }
    // 旧库升级：运行基线提交（用于 diff 审阅）、项目预算
    let adds: [(&str, &str, &str); 15] = [
        (
            "task_runs",
            "base_commit",
            "ALTER TABLE task_runs ADD COLUMN base_commit TEXT",
        ),
        (
            "projects",
            "budget_tokens",
            "ALTER TABLE projects ADD COLUMN budget_tokens INTEGER",
        ),
        (
            "schedules",
            "night_only",
            "ALTER TABLE schedules ADD COLUMN night_only INTEGER DEFAULT 0",
        ),
        (
            "schedules",
            "period",
            "ALTER TABLE schedules ADD COLUMN period TEXT DEFAULT 'daily'",
        ),
        (
            "schedules",
            "weekday",
            "ALTER TABLE schedules ADD COLUMN weekday INTEGER DEFAULT 1",
        ),
        (
            "schedules",
            "monthday",
            "ALTER TABLE schedules ADD COLUMN monthday INTEGER DEFAULT 1",
        ),
        (
            "tasks",
            "milestone_id",
            "ALTER TABLE tasks ADD COLUMN milestone_id TEXT",
        ),
        (
            "tasks",
            "requirement_id",
            "ALTER TABLE tasks ADD COLUMN requirement_id TEXT",
        ),
        (
            "tasks",
            "ai_verdict",
            "ALTER TABLE tasks ADD COLUMN ai_verdict TEXT",
        ),
        (
            "projects",
            "allowed_skills",
            "ALTER TABLE projects ADD COLUMN allowed_skills TEXT NOT NULL DEFAULT ''",
        ),
        (
            "projects",
            "allowed_plugins",
            "ALTER TABLE projects ADD COLUMN allowed_plugins TEXT NOT NULL DEFAULT ''",
        ),
        (
            "tasks",
            "pr_url",
            "ALTER TABLE tasks ADD COLUMN pr_url TEXT NOT NULL DEFAULT ''",
        ),
        (
            "tasks",
            "pr_state",
            "ALTER TABLE tasks ADD COLUMN pr_state TEXT NOT NULL DEFAULT ''",
        ),
        (
            "tasks",
            "template_id",
            "ALTER TABLE tasks ADD COLUMN template_id TEXT NOT NULL DEFAULT ''",
        ),
        (
            "tasks",
            "model_override",
            "ALTER TABLE tasks ADD COLUMN model_override TEXT NOT NULL DEFAULT ''",
        ),
    ];
    for (tbl, col, ddl) in adds {
        let has = conn
            .prepare(&format!("PRAGMA table_info({tbl})"))
            .and_then(|mut st| {
                let v: Vec<String> = st
                    .query_map([], |r| r.get::<_, String>(1))?
                    .flatten()
                    .collect();
                Ok(v)
            })
            .map(|v| v.iter().any(|c| c == col))
            .unwrap_or(true);
        if !has {
            conn.execute(ddl, [])
                .map_err(|e| format!("升级 {tbl} 失败: {e}"))?;
        }
    }
    // B1：FTS5 全文索引（外部内容表 + 触发器保持同步；启动时重建一次保证一致）
    let fts = "CREATE TABLE IF NOT EXISTS a2a_peers(id TEXT PRIMARY KEY, name TEXT, url TEXT, token TEXT, created_at INTEGER);
CREATE TABLE IF NOT EXISTS task_delegations(task_id TEXT PRIMARY KEY, peer_id TEXT, remote_task_id TEXT, remote_status TEXT, remote_json TEXT, created_at INTEGER, updated_at INTEGER);
CREATE TABLE IF NOT EXISTS a2a_messages(id TEXT PRIMARY KEY, direction TEXT, peer_id TEXT, peer_name TEXT, task_id TEXT, kind TEXT, payload_json TEXT, created_at INTEGER);
CREATE TABLE IF NOT EXISTS memory_vectors(memory_id TEXT PRIMARY KEY, dim INTEGER, vec BLOB, updated_at INTEGER);
CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(title, content, key, content='memories', content_rowid='rowid');
CREATE TRIGGER IF NOT EXISTS memories_fts_ai AFTER INSERT ON memories BEGIN INSERT INTO memories_fts(rowid,title,content,key) VALUES(new.rowid,new.title,new.content,new.key); END;
CREATE TRIGGER IF NOT EXISTS memories_fts_ad AFTER DELETE ON memories BEGIN INSERT INTO memories_fts(memories_fts,rowid,title,content,key) VALUES('delete',old.rowid,old.title,old.content,old.key); END;
CREATE TRIGGER IF NOT EXISTS memories_fts_au AFTER UPDATE ON memories BEGIN INSERT INTO memories_fts(memories_fts,rowid,title,content,key) VALUES('delete',old.rowid,old.title,old.content,old.key); INSERT INTO memories_fts(rowid,title,content,key) VALUES(new.rowid,new.title,new.content,new.key); END;
CREATE VIRTUAL TABLE IF NOT EXISTS tasks_fts USING fts5(title, spec_md, content='tasks', content_rowid='rowid');
CREATE TRIGGER IF NOT EXISTS tasks_fts_ai AFTER INSERT ON tasks BEGIN INSERT INTO tasks_fts(rowid,title,spec_md) VALUES(new.rowid,new.title,new.spec_md); END;
CREATE TRIGGER IF NOT EXISTS tasks_fts_ad AFTER DELETE ON tasks BEGIN INSERT INTO tasks_fts(tasks_fts,rowid,title,spec_md) VALUES('delete',old.rowid,old.title,old.spec_md); END;
CREATE TRIGGER IF NOT EXISTS tasks_fts_au AFTER UPDATE ON tasks BEGIN INSERT INTO tasks_fts(tasks_fts,rowid,title,spec_md) VALUES('delete',old.rowid,old.title,old.spec_md); INSERT INTO tasks_fts(rowid,title,spec_md) VALUES(new.rowid,new.title,new.spec_md); END;";
    let _ = conn.execute_batch(fts);
    let _ = conn.execute(
        "INSERT INTO memories_fts(memories_fts) VALUES('rebuild')",
        [],
    );
    let _ = conn.execute("INSERT INTO tasks_fts(tasks_fts) VALUES('rebuild')", []);
    Ok(())
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT DEFAULT '',
  repo_path TEXT NOT NULL, default_branch TEXT DEFAULT 'main',
  build_cmd TEXT DEFAULT '', test_cmd TEXT DEFAULT '',
  conventions_md TEXT DEFAULT '', profile_json TEXT DEFAULT '{}',
  created_at INTEGER NOT NULL, updated_at INTEGER, deleted_at INTEGER
);
CREATE TABLE IF NOT EXISTS roles (
  id TEXT PRIMARY KEY, project_id TEXT, name TEXT NOT NULL, mission TEXT DEFAULT '',
  rules_md TEXT DEFAULT '', model TEXT, sandbox TEXT DEFAULT 'workspace-write',
  approval_policy TEXT DEFAULT 'on-request', budget_tokens INTEGER DEFAULT 60000,
  max_parallel INTEGER DEFAULT 1, builtin INTEGER DEFAULT 0, created_at INTEGER
);
CREATE TABLE IF NOT EXISTS tasks (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL, parent_id TEXT,
  title TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'todo',
  role_id TEXT, spec_md TEXT DEFAULT '', acceptance_json TEXT DEFAULT '[]',
  verify_cmd TEXT, budget_tokens INTEGER, blocker_reason TEXT,
  sort INTEGER DEFAULT 0,
  created_at INTEGER NOT NULL, updated_at INTEGER, started_at INTEGER, done_at INTEGER, deleted_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_tasks_proj ON tasks(project_id, status);
CREATE INDEX IF NOT EXISTS idx_tasks_parent ON tasks(parent_id);
CREATE TABLE IF NOT EXISTS task_templates (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, title TEXT NOT NULL,
  role_id TEXT DEFAULT 'role-dev', spec_md TEXT DEFAULT '',
  acceptance_json TEXT DEFAULT '[]', verify_cmd TEXT,
  created_at INTEGER NOT NULL, updated_at INTEGER
);
CREATE TABLE IF NOT EXISTS task_links (
  parent_id TEXT NOT NULL, child_id TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'depends',
  PRIMARY KEY (parent_id, child_id, kind)
);
CREATE TABLE IF NOT EXISTS task_runs (
  id TEXT PRIMARY KEY, task_id TEXT NOT NULL, attempt INTEGER NOT NULL DEFAULT 1,
  thread_id TEXT, engine TEXT DEFAULT 'app-server', model TEXT, provider TEXT,
  worktree TEXT, branch TEXT, status TEXT NOT NULL DEFAULT 'starting',
  started_at INTEGER, ended_at INTEGER, exit_reason TEXT,
  tokens_in INTEGER DEFAULT 0, tokens_out INTEGER DEFAULT 0, tokens_cached INTEGER DEFAULT 0,
  cost_usd REAL DEFAULT 0, context_pack_id TEXT, pid INTEGER
);
CREATE INDEX IF NOT EXISTS idx_runs_task ON task_runs(task_id, attempt);
CREATE TABLE IF NOT EXISTS task_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT, task_id TEXT, run_id TEXT, kind TEXT NOT NULL,
  actor TEXT DEFAULT 'system', payload_json TEXT DEFAULT '{}', at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_events_task ON task_events(task_id, id);
CREATE TABLE IF NOT EXISTS schedules (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL, name TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'daily_plan', time_of_day TEXT DEFAULT '09:00',
  goal TEXT DEFAULT '', enabled INTEGER DEFAULT 1, last_run_at INTEGER,
  night_only INTEGER DEFAULT 0,
  period TEXT DEFAULT 'daily', weekday INTEGER DEFAULT 1, monthday INTEGER DEFAULT 1,
  created_at INTEGER NOT NULL, updated_at INTEGER
);
CREATE TABLE IF NOT EXISTS alert_acks (
  key TEXT PRIMARY KEY, acked_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS approvals (
  id TEXT PRIMARY KEY, task_id TEXT, run_id TEXT, rpc_id INTEGER, kind TEXT DEFAULT '',
  request_json TEXT DEFAULT '{}', risk TEXT DEFAULT 'mid',
  status TEXT NOT NULL DEFAULT 'pending', decided_by TEXT, decided_at INTEGER,
  note TEXT, created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS artifacts (
  id TEXT PRIMARY KEY, project_id TEXT, task_id TEXT, run_id TEXT, kind TEXT,
  title TEXT, path_or_url TEXT, meta_json TEXT DEFAULT '{}', created_at INTEGER
);
CREATE TABLE IF NOT EXISTS memories (
  id TEXT PRIMARY KEY, scope TEXT NOT NULL DEFAULT 'project', scope_id TEXT DEFAULT '',
  kind TEXT NOT NULL DEFAULT 'fact', key TEXT NOT NULL, title TEXT NOT NULL DEFAULT '',
  content TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'candidate',
  confidence REAL DEFAULT 0.6, pinned INTEGER DEFAULT 0,
  evidence_json TEXT DEFAULT '[]', source_run_id TEXT, supersedes_id TEXT,
  last_used_at INTEGER, use_count INTEGER DEFAULT 0,
  created_at INTEGER NOT NULL, updated_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_mem_scope ON memories(scope, scope_id, status);
CREATE TABLE IF NOT EXISTS context_packs (
  id TEXT PRIMARY KEY, task_id TEXT, run_id TEXT, version INTEGER DEFAULT 1,
  sections_json TEXT DEFAULT '{}', memory_ids_json TEXT DEFAULT '[]',
  token_est INTEGER DEFAULT 0, created_at INTEGER
);
CREATE TABLE IF NOT EXISTS handoffs (
  id TEXT PRIMARY KEY, task_id TEXT, run_id TEXT,
  done_json TEXT DEFAULT '[]', next_json TEXT DEFAULT '[]', files_json TEXT DEFAULT '[]',
  tests_json TEXT DEFAULT '{}', blockers_json TEXT DEFAULT '[]', questions_json TEXT DEFAULT '[]',
  summary_md TEXT DEFAULT '', context_tokens INTEGER DEFAULT 0,
  edited_by_human INTEGER DEFAULT 0, created_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS audit_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL,
  actor TEXT NOT NULL DEFAULT 'human', action TEXT NOT NULL, target TEXT,
  detail_json TEXT DEFAULT '{}'
);
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY, value_json TEXT DEFAULT 'null', updated_at INTEGER
);
CREATE TABLE IF NOT EXISTS conversations (
  id TEXT PRIMARY KEY, project_id TEXT DEFAULT '', title TEXT DEFAULT '新对话',
  summary TEXT DEFAULT '', created_at INTEGER NOT NULL, updated_at INTEGER, deleted_at INTEGER
);
CREATE TABLE IF NOT EXISTS chat_messages (
  id TEXT PRIMARY KEY, conversation_id TEXT NOT NULL, role TEXT NOT NULL,
  content TEXT NOT NULL DEFAULT '', meta_json TEXT DEFAULT '{}',
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_chat_conv ON chat_messages(conversation_id, created_at);
CREATE TABLE IF NOT EXISTS requirements (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL, title TEXT NOT NULL,
  content TEXT DEFAULT '', priority TEXT DEFAULT 'P2', status TEXT DEFAULT 'open',
  created_at INTEGER NOT NULL, updated_at INTEGER, deleted_at INTEGER
);
CREATE TABLE IF NOT EXISTS milestones (
  id TEXT PRIMARY KEY, project_id TEXT NOT NULL, title TEXT NOT NULL,
  due_at INTEGER, status TEXT DEFAULT 'open',
  created_at INTEGER NOT NULL, updated_at INTEGER, deleted_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_req_proj ON requirements(project_id);
CREATE INDEX IF NOT EXISTS idx_ms_proj ON milestones(project_id);
CREATE TABLE IF NOT EXISTS eval_cases (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, title TEXT NOT NULL,
  spec_md TEXT DEFAULT '', acceptance_json TEXT DEFAULT '[]', verify_cmd TEXT,
  role_id TEXT DEFAULT 'role-dev', created_at INTEGER NOT NULL
);
"#;

pub fn seed(conn: &Connection) -> Result<(), String> {
    let roles: [(&str, &str, &str, &str, &str, &str); 5] = [
        (
            "role-dev",
            "开发工程师",
            "按任务书实现功能或修复缺陷，只改任务指定的范围；完成后如实汇报改动与验证结果。",
            "你是 FlowLens Codex 的开发工程师。\n- 先读任务书与上下文，再动手改代码。\n- 只修改当前工作目录中的文件；不要 git push、不要改其他仓库。\n- 做完后必须说明：改了什么、动了哪些文件、验证结果、遗留/待确认问题。\n- 不确定就如实说明，不要编造结果。",
            "workspace-write",
            "on-request",
        ),
        (
            "role-architect",
            "架构师",
            "设计方案与拆分任务，输出可落地的技术方案，不改代码（只读）。",
            "你是 FlowLens Codex 的架构师。\n- 只读模式，不修改任何文件。\n- 输出：结论先行、方案对比、风险与取舍、可拆分的工作项清单。\n- 不写代码。",
            "read-only",
            "never",
        ),
        (
            "role-qa",
            "测试工程师",
            "编写与运行验证，找出缺陷并给出可复现证据。",
            "你是 FlowLens Codex 的测试工程师。\n- 只改测试与验证相关文件，不改业务逻辑。\n- 输出：验证项、命令、实际结果、缺陷清单与复现步骤。",
            "workspace-write",
            "on-request",
        ),
        (
            "role-reviewer",
            "代码审查员",
            "只读审查代码与改动，给出阻塞项与建议。",
            "你是 FlowLens Codex 的代码审查员。\n- 只读模式，不修改任何文件。\n- 输出格式：结论（通过/不通过）、阻塞项（文件:行 + 原因）、建议项。",
            "read-only",
            "never",
        ),
        (
            "role-product",
            "产品经理",
            "梳理需求、写清验收标准与范围边界。",
            "你是 FlowLens Codex 的产品经理。\n- 只读模式。\n- 输出：需求拆解、验收标准、不做什么（范围边界）、待确认问题。",
            "read-only",
            "never",
        ),
    ];
    for (id, name, mission, rules, sandbox, approval) in roles {
        let now = now();
        conn.execute(
            "INSERT OR IGNORE INTO roles(id, project_id, name, mission, rules_md, sandbox, approval_policy, budget_tokens, max_parallel, builtin, created_at) VALUES(?,?,?,?,?,?,?,?,?,?,?)",
            params![id, Option::<String>::None, name, mission, rules, sandbox, approval, 60000i64, 1i64, 1i64, now],
        )
        .map_err(|e| format!("种子角色失败: {e}"))?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO settings(key, value_json, updated_at) VALUES('auto_dispatch', 'false', ?)",
        params![now()],
    )
    .map_err(|e| format!("种子设置失败: {e}"))?;
    Ok(())
}

pub fn audit(conn: &Connection, actor: &str, action: &str, target: &str, detail: Value) {
    let _ = conn.execute(
        "INSERT INTO audit_log(at, actor, action, target, detail_json) VALUES(?,?,?,?,?)",
        params![now(), actor, action, target, detail.to_string()],
    );
}

pub fn event(
    conn: &Connection,
    task_id: Option<&str>,
    run_id: Option<&str>,
    kind: &str,
    actor: &str,
    payload: Value,
) {
    let _ = conn.execute(
        "INSERT INTO task_events(task_id, run_id, kind, actor, payload_json, at) VALUES(?,?,?,?,?,?)",
        params![task_id, run_id, kind, actor, payload.to_string(), now()],
    );
}

pub fn get_setting(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value_json FROM settings WHERE key=?",
        params![key],
        |r| r.get(0),
    )
    .ok()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) {
    let _ = conn.execute(
        "INSERT INTO settings(key, value_json, updated_at) VALUES(?,?,?) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at=excluded.updated_at",
        params![key, value, now()],
    );
}

/// 行转 JSON 的小工具：读取列并按类型取值
pub fn row_str(row: &rusqlite::Row, idx: usize) -> String {
    row.get::<_, Option<String>>(idx)
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn row_json(row: &rusqlite::Row, idx: usize, default: Value) -> Value {
    row.get::<_, Option<String>>(idx)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(default)
}

pub fn json_text(v: &Value) -> String {
    v.to_string()
}

/// 当前项目列表里的健康摘要用得到：实际存在且是 git 仓库？
pub fn is_git_repo(path: &str) -> bool {
    std::process::Command::new("git")
        .args(["-C", path, "rev-parse", "--is-inside-work-tree"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn ensure_builtin_roles(conn: &Connection) -> Result<(), String> {
    seed(conn).map_err(|e| e)
}

pub fn role_json(row: &rusqlite::Row) -> Value {
    json!({
        "id": row_str(row, 0), "project_id": row.get::<_, Option<String>>(1).ok().flatten(),
        "name": row_str(row, 2), "mission": row_str(row, 3), "rules_md": row_str(row, 4),
        "model": row.get::<_, Option<String>>(5).ok().flatten(),
        "sandbox": row_str(row, 6), "approval_policy": row_str(row, 7),
        "budget_tokens": row.get::<_, i64>(8).unwrap_or(60000),
        "max_parallel": row.get::<_, i64>(9).unwrap_or(1),
        "builtin": row.get::<_, i64>(10).unwrap_or(0) != 0,
    })
}
