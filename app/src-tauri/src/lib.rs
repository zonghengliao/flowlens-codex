// FlowLens Codex · Tauri 入口与 IPC 命令
pub mod a2a;
pub mod board;
pub mod codex;
pub mod db;
pub mod engine;

use engine::Engine;
use serde_json::{json, Value};
use tauri::{Manager, State};

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

#[tauri::command]
fn app_bootstrap(state: State<Engine>) -> Value {
    state.bootstrap()
}

#[tauri::command]
fn list_projects(state: State<Engine>) -> Value {
    state.projects()
}

#[tauri::command]
fn create_project(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.create_project(&payload)
}

#[tauri::command]
fn update_project(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.update_project(&payload)
}

#[tauri::command]
fn delete_project(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.delete_project(&s(&payload, "id"))
}

#[tauri::command]
fn list_roles(state: State<Engine>) -> Value {
    state.roles()
}

#[tauri::command]
fn list_tasks(state: State<Engine>, payload: Value) -> Value {
    state.tasks(&s(&payload, "project_id"))
}

#[tauri::command]
fn create_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.create_task(&payload)
}

#[tauri::command]
fn task_detail(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.task_detail(&s(&payload, "task_id"))
}

#[tauri::command]
fn task_events(state: State<Engine>, payload: Value) -> Result<Value, String> {
    let limit = payload.get("limit").and_then(|v| v.as_i64()).unwrap_or(300);
    Ok(state.task_events(
        &s(&payload, "task_id"),
        payload.get("before_id").and_then(|v| v.as_i64()),
        limit,
    ))
}

#[tauri::command]
fn search_all(state: State<Engine>, payload: Value) -> Result<Value, String> {
    Ok(state.search_all(payload.get("q").and_then(|v| v.as_str()).unwrap_or("")))
}

#[tauri::command]
fn scan_repo(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.scan_repo(&s(&payload, "project_id"))
}

#[tauri::command]
fn failure_fingerprints(state: State<Engine>, payload: Value) -> Result<Value, String> {
    Ok(state.failure_fingerprints(&s(&payload, "project_id")))
}

#[tauri::command]
fn alerts(state: State<Engine>, payload: Value) -> Result<Value, String> {
    Ok(state.alerts(&s(&payload, "project_id")))
}

#[tauri::command]
fn diagnose_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.diagnose_task(&s(&payload, "task_id"))
}

#[tauri::command]
fn decompose_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.decompose_task(&s(&payload, "task_id"))
}

#[tauri::command]
fn apply_split(state: State<Engine>, payload: Value) -> Result<Value, String> {
    let src = s(&payload, "task_id");
    let tasks = payload
        .get("tasks")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    state.apply_split(&src, &tasks)
}

#[tauri::command]
fn list_requirements(state: State<Engine>, payload: Value) -> Value {
    state.list_requirements(&s(&payload, "project_id"))
}
#[tauri::command]
fn upsert_requirement(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.upsert_requirement(&payload)
}
#[tauri::command]
fn delete_requirement(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.delete_requirement(&s(&payload, "id"))
}
#[tauri::command]
fn list_milestones(state: State<Engine>, payload: Value) -> Value {
    state.list_milestones(&s(&payload, "project_id"))
}
#[tauri::command]
fn upsert_milestone(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.upsert_milestone(&payload)
}
#[tauri::command]
fn delete_milestone(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.delete_milestone(&s(&payload, "id"))
}
#[tauri::command]
fn accept_ready_tasks(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.accept_ready_tasks(&s(&payload, "project_id"))
}

#[tauri::command]
fn list_schedules(state: State<Engine>, payload: Value) -> Result<Value, String> {
    Ok(state.list_schedules(&s(&payload, "project_id")))
}

#[tauri::command]
fn upsert_schedule(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.upsert_schedule(&payload)
}

#[tauri::command]
fn delete_schedule(state: State<Engine>, payload: Value) -> Result<(), String> {
    state.delete_schedule(&s(&payload, "id"))
}

#[tauri::command]
fn run_due_schedules(state: State<Engine>) -> Result<Value, String> {
    state.run_due_schedules()
}

#[tauri::command]
fn report(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.report(
        &s(&payload, "project_id"),
        payload.get("days").and_then(|v| v.as_i64()).unwrap_or(1),
    )
}

#[tauri::command]
fn project_health(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.project_health(&s(&payload, "project_id"))
}

#[tauri::command]
fn verify_backup(state: State<Engine>) -> Result<Value, String> {
    state.verify_backup()
}

#[tauri::command]
fn ack_alert(state: State<Engine>, payload: Value) -> Result<(), String> {
    state.ack_alert(&s(&payload, "key"))
}

#[tauri::command]
fn export_report(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.export_report(
        &s(&payload, "project_id"),
        payload.get("days").and_then(|v| v.as_i64()).unwrap_or(1),
    )
}

#[tauri::command]
fn restore_status(state: State<Engine>) -> Value {
    state.restore_status()
}

#[tauri::command]
fn export_pack(state: State<Engine>) -> Result<Value, String> {
    state.export_pack()
}

#[tauri::command]
fn import_pack(state: State<Engine>, file: String) -> Result<Value, String> {
    state.import_pack(&file)
}

#[tauri::command]
fn insights_detail(state: State<Engine>) -> Value {
    state.insights_detail()
}

#[tauri::command]
fn a2a_adopt(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.a2a_adopt(&s(&payload, "id"))
}

#[tauri::command]
fn budget_info(state: State<Engine>) -> Value {
    state.budget_info()
}

#[tauri::command]
fn set_project_budget(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.set_project_budget(&payload)
}

#[tauri::command]
fn global_search(state: State<Engine>, payload: Value) -> Value {
    state.global_search(&s(&payload, "q"))
}

#[tauri::command]
fn portfolio_overview(state: State<Engine>) -> Value {
    state.portfolio_overview()
}

#[tauri::command]
fn weekly_report(state: State<Engine>) -> Value {
    state.weekly_report_with_ai()
}

#[tauri::command]
fn answer_question(state: State<Engine>, payload: Value) -> Result<Value, String> {
    let answers = payload.get("answers").cloned().unwrap_or_else(|| json!({}));
    state.answer_question(&s(&payload, "approval_id"), &answers)?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn export_weekly_report(state: State<Engine>) -> Result<Value, String> {
    state.export_weekly_report()
}

#[tauri::command]
fn schedule_restore(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.schedule_restore(&s(&payload, "name"))
}

#[tauri::command]
fn restart_app(app: tauri::AppHandle) {
    app.restart()
}

#[tauri::command]
fn task_diff(state: State<Engine>, payload: Value) -> Result<Value, String> {
    Ok(state.task_diff(&s(&payload, "task_id")))
}

#[tauri::command]
fn pre_review(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.pre_review(&s(&payload, "task_id"))
}

#[tauri::command]
fn merge_similar_memories(state: State<Engine>, payload: Value) -> Result<Value, String> {
    Ok(state.merge_similar_candidates(&s(&payload, "project_id")))
}

#[tauri::command]
fn dispatch_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    let run_id = state.dispatch(&s(&payload, "task_id"))?;
    Ok(json!({"run_id": run_id}))
}

#[tauri::command]
fn interrupt_run(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.interrupt(&s(&payload, "run_id"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn approve_approval(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.approve(&s(&payload, "approval_id"), &s(&payload, "decision"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn pr_create_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    crate::engine::pr_create(&state.db, &s(&payload, "task_id"))
}

#[tauri::command]
fn pr_refresh_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    crate::engine::pr_refresh(&state.db, &s(&payload, "task_id"))
}

#[tauri::command]
fn performance(state: State<Engine>) -> Value {
    state.performance()
}

#[tauri::command]
fn eval_cases(state: State<Engine>) -> Value {
    state.eval_cases()
}

#[tauri::command]
fn eval_add_case(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.eval_add_case(&payload)
}

#[tauri::command]
fn eval_run(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.eval_run(&s(&payload, "project_id"), &s(&payload, "model"))
}

#[tauri::command]
fn eval_report(state: State<Engine>, payload: Value) -> Value {
    state.eval_report(&s(&payload, "project_id"))
}

#[tauri::command]
fn review_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.review_task_force(
        &s(&payload, "task_id"),
        payload
            .get("pass")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        &s(&payload, "note"),
        payload
            .get("force")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    )?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn update_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.update_task(&payload)
}

#[tauri::command]
fn delete_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.delete_task(&s(&payload, "task_id"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn backup_db(state: State<Engine>) -> Result<Value, String> {
    state.backup_db()
}

#[tauri::command]
fn set_auto_approve_rules(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.set_auto_approve_rules(&payload)
}

#[tauri::command]
fn list_templates(state: State<Engine>) -> Value {
    state.templates()
}

#[tauri::command]
fn add_template(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.add_template(&payload)
}

#[tauri::command]
fn delete_template(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.delete_template(&s(&payload, "id"))
}

#[tauri::command]
fn save_task_as_template(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.save_task_as_template(&payload)
}

#[tauri::command]
fn export_task_md(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.export_task_md(&s(&payload, "task_id"))
}

#[tauri::command]
fn reopen_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.reopen_task(&s(&payload, "task_id"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn archive_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.archive_task(&s(&payload, "task_id"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn unarchive_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.unarchive_task(&s(&payload, "task_id"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn cancel_task(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.cancel_task(&s(&payload, "task_id"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn list_approvals(state: State<Engine>, payload: Value) -> Value {
    state.approvals(
        payload
            .get("pending_only")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    )
}

#[tauri::command]
fn list_memories(state: State<Engine>, payload: Value) -> Value {
    let pid = s(&payload, "project_id");
    let st = s(&payload, "status");
    state.memories(
        if pid.is_empty() {
            None
        } else {
            Some(pid.as_str())
        },
        if st.is_empty() {
            None
        } else {
            Some(st.as_str())
        },
    )
}

#[tauri::command]
fn add_memory(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.add_memory(&payload)
}

#[tauri::command]
fn set_memory_status(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.set_memory_status(&s(&payload, "id"), &s(&payload, "status"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn save_handoff_memory(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.save_handoff_as_memory(
        &s(&payload, "task_id"),
        &s(&payload, "kind"),
        &s(&payload, "title"),
        &s(&payload, "content"),
    )
}

#[tauri::command]
fn list_runs(state: State<Engine>, payload: Value) -> Value {
    state.runs(payload.get("limit").and_then(|v| v.as_i64()).unwrap_or(30))
}

#[tauri::command]
fn recent_activity(state: State<Engine>, payload: Value) -> Value {
    state.recent_activity(payload.get("limit").and_then(|v| v.as_i64()).unwrap_or(40))
}

#[tauri::command]
fn set_auto_dispatch(state: State<Engine>, payload: Value) {
    state.set_auto_dispatch(payload.get("on").and_then(|v| v.as_bool()).unwrap_or(false));
}

#[tauri::command]
fn audit_log(state: State<Engine>, payload: Value) -> Value {
    state.audit_log(payload.get("limit").and_then(|v| v.as_i64()).unwrap_or(60))
}

#[tauri::command]
fn settings_info(state: State<Engine>) -> Value {
    state.settings_info()
}

#[tauri::command]
fn check_update(state: State<Engine>) -> Value {
    state.check_update()
}

#[tauri::command]
fn a2a_peers(state: State<Engine>) -> Value {
    state.a2a_peers()
}

#[tauri::command]
fn a2a_peer_save(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.a2a_peer_save(&payload)
}

#[tauri::command]
fn a2a_peer_delete(state: State<Engine>, id: String) -> Value {
    state.a2a_peer_delete(&id)
}

#[tauri::command]
fn a2a_delegate(state: State<Engine>, task_id: String, peer_id: String) -> Result<Value, String> {
    state.a2a_delegate(&task_id, &peer_id)
}

#[tauri::command]
fn a2a_sync(state: State<Engine>, task_id: String) -> Result<Value, String> {
    state.a2a_sync(&task_id)
}

#[tauri::command]
fn set_autostart(state: State<Engine>, on: bool) -> Result<Value, String> {
    state.set_autostart(on)
}

#[tauri::command]
fn update_settings(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.update_settings(&payload)
}

#[tauri::command]
fn open_path(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.open_path(&s(&payload, "kind"))
}

/// 系统桌面通知（待审批等需要人拍板的事件）。
/// macOS 走 osascript `display notification`，不引第三方依赖；其它平台暂为空操作。
#[tauri::command]
fn notify(payload: Value) -> Result<Value, String> {
    let title = s(&payload, "title");
    let body = s(&payload, "body");
    let _ = os_notify(&title, &body);
    Ok(json!({"ok": true}))
}

#[cfg(target_os = "macos")]
pub fn os_notify(title: &str, body: &str) -> std::io::Result<()> {
    let script = format!(
        "display notification {} with title {} subtitle \"FlowLens Codex\"",
        applescript_str(body),
        applescript_str(title)
    );
    std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

#[cfg(not(target_os = "macos"))]
pub fn os_notify(_title: &str, _body: &str) -> std::io::Result<()> {
    Ok(())
}

#[tauri::command]
fn import_memories_md(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.import_memories_md(&payload)
}

/// 把任意文本包成 AppleScript 字符串字面量（转义反斜杠、双引号，换行压成空格）
fn applescript_str(s: &str) -> String {
    let flat: String = s
        .chars()
        .map(|c| {
            if c == '\n' || c == '\r' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .take(300)
        .collect();
    format!("\"{}\"", flat.replace('\\', "\\\\").replace('"', "\\\""))
}

#[tauri::command]
fn list_conversations(state: State<Engine>, payload: Value) -> Value {
    let p = s(&payload, "project_id");
    state.conversations(if p.is_empty() { None } else { Some(p.as_str()) })
}

#[tauri::command]
fn create_conversation(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.create_conversation(&payload)
}

#[tauri::command]
fn delete_conversation(state: State<Engine>, payload: Value) -> Result<Value, String> {
    state.delete_conversation(&s(&payload, "id"))?;
    Ok(json!({"ok": true}))
}

#[tauri::command]
fn chat_messages(state: State<Engine>, payload: Value) -> Value {
    state.chat_messages(&s(&payload, "conversation_id"))
}

#[tauri::command]
async fn send_chat(state: State<'_, Engine>, payload: Value) -> Result<Value, String> {
    let eng = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || eng.send_chat(&payload))
        .await
        .map_err(|e| format!("对话任务异常: {e}"))?
}

/// 菜单栏托盘：常驻图标 + 「显示主窗口 / 退出」菜单（应用关闭窗口后仍可从托盘唤回）
fn setup_tray(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;
    let show = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 FlowLens Codex", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut b = TrayIconBuilder::with_id("flc-tray")
        .tooltip("FlowLens Codex")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "show" => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let eng = Engine::new(Some(app.handle().clone()))
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            app.manage(eng);
            setup_tray(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_bootstrap,
            list_projects,
            create_project,
            update_project,
            delete_project,
            list_roles,
            list_tasks,
            create_task,
            task_detail,
            task_events,
            dispatch_task,
            search_all,
            scan_repo,
            failure_fingerprints,
            decompose_task,
            apply_split,
            list_requirements,
            upsert_requirement,
            delete_requirement,
            list_milestones,
            upsert_milestone,
            delete_milestone,
            accept_ready_tasks,
            list_schedules,
            upsert_schedule,
            delete_schedule,
            run_due_schedules,
            report,
            project_health,
            verify_backup,
            ack_alert,
            export_report,
            pr_create_task,
            pr_refresh_task,
            performance,
            eval_cases,
            eval_add_case,
            eval_run,
            eval_report,
            restore_status,
            export_pack,
            import_pack,
            insights_detail,
            a2a_adopt,
            budget_info,
            set_project_budget,
            global_search,
            portfolio_overview,
            weekly_report,
            export_weekly_report,
            schedule_restore,
            restart_app,
            alerts,
            diagnose_task,
            task_diff,
            pre_review,
            merge_similar_memories,
            interrupt_run,
            approve_approval,
            answer_question,
            review_task,
            cancel_task,
            archive_task,
            unarchive_task,
            reopen_task,
            update_task,
            delete_task,
            backup_db,
            export_task_md,
            set_auto_approve_rules,
            list_templates,
            add_template,
            delete_template,
            save_task_as_template,
            list_approvals,
            list_memories,
            add_memory,
            import_memories_md,
            set_memory_status,
            save_handoff_memory,
            list_runs,
            recent_activity,
            set_auto_dispatch,
            audit_log,
            settings_info,
            check_update,
            a2a_peers,
            a2a_peer_save,
            a2a_peer_delete,
            a2a_delegate,
            a2a_sync,
            set_autostart,
            update_settings,
            open_path,
            notify,
            list_conversations,
            create_conversation,
            delete_conversation,
            chat_messages,
            send_chat
        ])
        .run(tauri::generate_context!())
        .expect("error while running FlowLens Codex");
}

#[cfg(test)]
mod tests {
    #[test]
    fn applescript_str_escapes_quotes_and_newlines() {
        let out = super::applescript_str("a\"b\\c\nd");
        assert_eq!(out, "\"a\\\"b\\\\c d\"");
    }

    use crate::db;
    use crate::engine::Engine;
    use rusqlite::Connection;
    use serde_json::json;

    static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        // FLC_DATA_DIR 是进程级环境变量，测试必须串行：每个测试开头持有 guard 至极末
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn mem_engine() -> (Engine, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("flc-test-{}", db::new_id("t")));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("FLC_DATA_DIR", &dir);
        let eng = Engine::new(None).unwrap();
        (eng, dir)
    }

    #[test]
    fn schema_and_roles_seeded() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let roles = eng.roles();
        assert_eq!(roles.as_array().unwrap().len(), 5);
        let c = eng.db.lock().unwrap();
        let n: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name='tasks'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        drop(c);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn orphan_runs_are_reclaimed() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO projects(id,name,repo_path,created_at) VALUES('p1','t','/tmp',1)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO tasks(id,project_id,title,status,created_at) VALUES('t1','p1','孤儿任务','running',1)",
                [],
            )
            .unwrap();
            // 别的进程（已死）派发的运行 → 应被回收
            c.execute(
                "INSERT INTO task_runs(id,task_id,attempt,status,started_at,owner_pid) VALUES('r1','t1',1,'starting',1,?1)",
                rusqlite::params![9999999i64],
            )
            .unwrap();
            // 本进程派发的运行 → 不能动
            c.execute(
                "INSERT INTO task_runs(id,task_id,attempt,status,started_at,owner_pid) VALUES('r2','t1',2,'running',1,?1)",
                rusqlite::params![std::process::id() as i64],
            )
            .unwrap();
        }
        assert_eq!(eng.reclaim_orphans(), 1);
        let d = eng.task_detail("t1").unwrap();
        assert_eq!(d["task"]["status"], "blocked");
        let runs = d["runs"].as_array().unwrap();
        assert!(runs
            .iter()
            .any(|r| r["id"] == "r1" && r["status"] == "failed"));
        assert!(runs
            .iter()
            .any(|r| r["id"] == "r2" && r["status"] == "running"));
        // 被回收运行的挂起审批应自动失效，活运行的审批保持 pending
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO approvals(id,task_id,run_id,rpc_id,kind,request_json,risk,status,created_at) VALUES('ap1','t1','r1',1,'command','{}','high','pending',1)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO approvals(id,task_id,run_id,rpc_id,kind,request_json,risk,status,created_at) VALUES('ap2','t1','r2',2,'command','{}','high','pending',1)",
                [],
            )
            .unwrap();
        }
        eng.bootstrap();
        let ap = eng.approvals(false);
        let st = |id: &str| -> String {
            ap.as_array()
                .unwrap()
                .iter()
                .find(|a| a["id"] == id)
                .map(|a| a["status"].as_str().unwrap_or("").to_string())
                .unwrap_or_default()
        };
        assert_eq!(st("ap1"), "expired");
        assert_eq!(st("ap2"), "pending");
        // 第二次调用不应重复回收
        assert_eq!(eng.reclaim_orphans(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn task_requires_title_and_project() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        assert!(eng
            .create_task(&serde_json::json!({"project_id":"x","title":""}))
            .is_err());
        assert!(eng
            .create_task(&serde_json::json!({"project_id":"nope","title":"a"}))
            .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dependency_unlocks_ready_on_done() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .to_string();
        {
            let c = eng.db.lock().unwrap();
            c.execute("INSERT INTO projects(id,name,repo_path,default_branch,created_at,updated_at) VALUES('p1','proj',?,'main',1,1)", rusqlite::params![repo]).unwrap();
        }
        let a = eng
            .create_task(&json!({"project_id":"p1","title":"A"}))
            .unwrap();
        let aid = a["id"].as_str().unwrap().to_string();
        let b = eng
            .create_task(&json!({"project_id":"p1","title":"B","depends_on":[aid]}))
            .unwrap();
        let bid = b["id"].as_str().unwrap().to_string();
        assert_eq!(eng.task_detail(&bid).unwrap()["task"]["status"], "todo");
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='review' WHERE id=?",
                rusqlite::params![aid],
            )
            .unwrap();
        }
        eng.review_task_force(&aid, true, "ok", true).unwrap();
        let bdet = eng.task_detail(&bid).unwrap();
        assert_eq!(bdet["task"]["status"], "ready");
        assert_eq!(bdet["dependencies"].as_array().unwrap().len(), 1);
        let adet = eng.task_detail(&aid).unwrap();
        assert_eq!(adet["dependents"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn milestone_progress_and_verdict_gate() {
        let _g = serial();
        let (eng, _dir) = mem_engine();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO projects(id,name,repo_path,default_branch,created_at,updated_at) VALUES('p1','proj','/tmp','main',1,1)",
                [],
            )
            .unwrap();
        }
        let pid = "p1";
        let ms = eng
            .upsert_milestone(&json!({"project_id": pid, "title": "M1"}))
            .unwrap();
        let ms_id = ms["id"].as_str().unwrap().to_string();
        let req = eng
            .upsert_requirement(&json!({"project_id": pid, "title": "需求A"}))
            .unwrap();
        let req_id = req["id"].as_str().unwrap().to_string();
        let id1 = eng
            .create_task(&json!({"project_id": pid, "title": "t1", "milestone_id": ms_id, "requirement_id": req_id}))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let id2 = eng
            .create_task(&json!({"project_id": pid, "title": "t2", "milestone_id": ms_id}))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='done' WHERE id=?",
                rusqlite::params![id1],
            )
            .unwrap();
            c.execute(
                "UPDATE tasks SET status='review', ai_verdict='pass' WHERE id=?",
                rusqlite::params![id2],
            )
            .unwrap();
        }
        let m = eng.list_milestones(pid);
        assert_eq!(m[0]["task_total"], 2, "里程碑应挂 2 个任务");
        assert_eq!(m[0]["task_done"], 1, "应完成 1 个");
        assert_eq!(m[0]["progress_pct"], 50, "进度应为 50%");
        let r = eng.list_requirements(pid);
        assert_eq!(r[0]["task_total"], 1, "需求应挂 1 个任务");
        // AI 预审 fail：普通验收被拦，强制验收可过
        let id3 = eng
            .create_task(&json!({"project_id": pid, "title": "t3", "milestone_id": ms_id}))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='review', ai_verdict='fail' WHERE id=?",
                rusqlite::params![id3],
            )
            .unwrap();
        }
        assert!(
            eng.review_task(&id3, true, "人工通过").is_err(),
            "AI 预审判 fail 时普通验收应被拦"
        );
        // 批量验收：只收 pass，fail 的跳过
        let res = eng.accept_ready_tasks(pid).unwrap();
        assert_eq!(res["accepted_count"], 1, "批量验收应只通过 1 个");
        assert_eq!(
            res["skipped"].as_array().unwrap().len(),
            1,
            "fail 的应被跳过并给出原因"
        );
        assert_eq!(
            eng.list_milestones(pid)[0]["task_done"],
            2,
            "批量验收后完成数应为 2"
        );
        eng.review_task_force(&id3, true, "强制通过", true).unwrap();
        assert_eq!(
            eng.list_milestones(pid)[0]["task_done"],
            3,
            "强制验收后完成数应为 3"
        );
        eng.delete_milestone(&ms_id).unwrap();
        assert_eq!(
            eng.list_milestones(pid).as_array().unwrap().len(),
            0,
            "删除后里程碑列表为空"
        );
        eng.delete_requirement(&req_id).unwrap();
        assert_eq!(
            eng.list_requirements(pid).as_array().unwrap().len(),
            0,
            "删除后需求列表为空"
        );
    }

    #[test]
    fn schedules_report_health_and_backup_work() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .to_string();
        {
            let c = eng.db.lock().unwrap();
            c.execute("INSERT INTO projects(id,name,repo_path,default_branch,created_at,updated_at) VALUES('p1','proj',?,'main',1,1)", rusqlite::params![repo]).unwrap();
        }
        // 定时项：00:00 一定已到点；应用后应创建一张每日计划任务且不重复触发
        let sch = eng.upsert_schedule(&json!({"project_id":"p1","name":"每日推进","kind":"daily_plan","time_of_day":"00:00","goal":"推进当前优先级最高的工作"})).unwrap();
        let sid = sch["id"].as_str().unwrap().to_string();
        let bad = eng
            .upsert_schedule(&json!({"project_id":"p1","kind":"daily_plan","time_of_day":"25:99"}));
        assert!(bad.is_err(), "非法时间应被拒绝");
        let ran = eng.run_due_schedules().unwrap();
        assert_eq!(ran["ran"].as_array().unwrap().len(), 1);
        let again = eng.run_due_schedules().unwrap();
        assert_eq!(
            again["ran"].as_array().unwrap().len(),
            0,
            "同一天不应重复触发"
        );
        let list = eng.list_schedules("p1");
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert!(list[0]["last_run_at"].as_i64().unwrap_or(0) > 0);
        let n_plan: i64 = eng
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE project_id='p1' AND title LIKE '%每日推进%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n_plan, 1, "到点应创建一张每日计划任务");
        // 日报 / 体检 / 备份校验
        let rep = eng.report("p1", 1).unwrap();
        assert!(rep["text"].as_str().unwrap_or("").contains("报告"));
        assert!(rep["stats"]["days"] == 1);
        let h = eng.project_health("p1").unwrap();
        assert!(h["text"].as_str().unwrap_or("").contains("项目体检"));
        let vb = eng.verify_backup().unwrap();
        assert!(vb["files"].is_array());
        let deleted = eng.delete_schedule(&sid);
        assert!(deleted.is_ok());
        assert_eq!(eng.list_schedules("p1").as_array().unwrap().len(), 0);
        // 告警与指纹接口可调用
        assert!(eng.alerts("p1")["alerts"].is_array());
        assert!(eng.failure_fingerprints("p1")["clusters"].is_array());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ack_suppresses_alert_and_restore_rechecks_rows() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .to_string();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO projects(id,name,repo_path,default_branch,created_at,updated_at) VALUES('p1','proj',?,'main',1,1)",
                rusqlite::params![repo],
            )
            .unwrap();
        }
        let t = eng
            .create_task(&json!({"project_id":"p1","title":"阻塞超时任务","status":"todo"}))
            .unwrap();
        let tid = t["id"].as_str().unwrap().to_string();
        // 置为阻塞且更新时间放到 2 小时前，触发阻塞超时告警
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='blocked', blocker_reason='卡住了', updated_at=? WHERE id=?",
                rusqlite::params![db::now() - 7200, tid],
            )
            .unwrap();
        }
        let a1 = eng.alerts("p1");
        let list1 = a1["alerts"].as_array().unwrap().clone();
        assert!(list1.iter().any(|a| a["id"] == tid.as_str()));
        let key = list1.iter().find(|a| a["id"] == tid.as_str()).unwrap()["key"]
            .as_str()
            .unwrap()
            .to_string();
        eng.ack_alert(&key).unwrap();
        let a2 = eng.alerts("p1");
        assert!(!a2["alerts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["id"] == tid.as_str()));
        assert!(eng.ack_alert("").is_err());

        // 备份 -> 再改 -> 安排恢复 -> 重启 -> 数据回到备份时点且行数一致
        let bk = eng.backup_db().unwrap();
        let fname = std::path::Path::new(bk["path"].as_str().unwrap())
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        eng.create_task(&json!({"project_id":"p1","title":"备份后新增","status":"todo"}))
            .unwrap();
        let n_before: i64 = eng
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE project_id='p1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n_before, 2);
        assert!(eng.schedule_restore("../evil.db").is_err());
        assert!(eng.schedule_restore("not-exist.db").is_err());
        let sr = eng.schedule_restore(&fname).unwrap();
        assert_eq!(sr["pending"], json!(true));
        drop(eng);
        let eng2 = Engine::new(None).unwrap();
        let n_after: i64 = eng2
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM tasks WHERE project_id='p1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n_after, 1, "恢复后应回到备份时点的 1 条任务");
        let st = eng2.restore_status();
        assert_eq!(st["ok"], json!(true), "行数校验应通过: {st}");
        assert_eq!(st["file"].as_str().unwrap_or(""), fname);
        // 报告导出
        let ex = eng2.export_report("p1", 1).unwrap();
        let p = std::path::PathBuf::from(ex["path"].as_str().unwrap());
        assert!(p.is_file());
        assert!(std::fs::read_to_string(&p).unwrap().contains("报告"));
        let _ = std::fs::remove_file(&p);
        drop(eng2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn memory_lifecycle_candidate_to_active() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let m = eng.add_memory(&serde_json::json!({"scope":"project","scope_id":"p1","kind":"pitfall","title":"坑","content":"不要用 X"})).unwrap();
        let id = m["id"].as_str().unwrap();
        assert_eq!(
            eng.memories(Some("p1"), Some("candidate"))
                .as_array()
                .unwrap()
                .len(),
            1
        );
        eng.set_memory_status(id, "active").unwrap();
        assert_eq!(
            eng.memories(Some("p1"), Some("active"))
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(eng.set_memory_status(id, "bogus").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn review_requires_review_state_and_reject_needs_note() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let out = std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(&repo)
            .output()
            .unwrap();
        assert!(out.status.success());
        let p = eng
            .create_project(&serde_json::json!({"name":"p","repo_path":repo.to_string_lossy()}))
            .unwrap();
        let t = eng
            .create_task(&serde_json::json!({"project_id":p["id"],"title":"t1"}))
            .unwrap();
        assert!(eng
            .review_task(t["id"].as_str().unwrap(), true, "")
            .is_err());
        let c = eng.db.lock().unwrap();
        c.execute(
            "UPDATE tasks SET status='review' WHERE id=?",
            rusqlite::params![t["id"].as_str().unwrap()],
        )
        .unwrap();
        drop(c);
        assert!(eng
            .review_task(t["id"].as_str().unwrap(), false, "")
            .is_err());
        eng.review_task(t["id"].as_str().unwrap(), true, "ok")
            .unwrap();
        let det = eng.task_detail(t["id"].as_str().unwrap()).unwrap();
        assert_eq!(det["task"]["status"], "done");
        // A4：验收通过自动生成记忆候选（去重：重复验收不产生第二条）
        assert!(det["artifacts"].is_array());
        let tid = t["id"].as_str().unwrap();
        let n: i64 = eng
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM memories WHERE key=?",
                rusqlite::params![format!("task:{tid}")],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        let _ = eng.review_task(tid, true, "again");
        let n2: i64 = eng
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM memories WHERE key=?",
                rusqlite::params![format!("task:{tid}")],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n2, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cancelled_task_can_reopen_to_todo() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(&repo)
            .status()
            .unwrap()
            .success());
        let p = eng
            .create_project(&serde_json::json!({"name":"p1","repo_path":repo.to_string_lossy()}))
            .unwrap();
        let id = p["id"].as_str().unwrap().to_string();
        let t = eng
            .create_task(&serde_json::json!({"project_id":id,"title":"t1"}))
            .unwrap();
        let tid = t["id"].as_str().unwrap().to_string();
        eng.cancel_task(&tid).unwrap();
        assert_eq!(
            eng.task_detail(&tid).unwrap()["task"]["status"],
            "cancelled"
        );
        // 非 cancelled 状态不允许移回待办
        eng.reopen_task(&tid).unwrap();
        assert_eq!(eng.task_detail(&tid).unwrap()["task"]["status"], "todo");
        assert!(eng.reopen_task(&tid).is_err());
        // 级联：取消父任务会把子任务一起取消，移回待办也一起带回
        let ch = eng
            .create_task(&serde_json::json!({"project_id":id,"title":"child","parent_id":tid}))
            .unwrap();
        let cid = ch["id"].as_str().unwrap().to_string();
        eng.cancel_task(&tid).unwrap();
        assert_eq!(
            eng.task_detail(&cid).unwrap()["task"]["status"],
            "cancelled"
        );
        eng.reopen_task(&tid).unwrap();
        assert_eq!(eng.task_detail(&cid).unwrap()["task"]["status"], "todo");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn project_update_and_soft_delete_with_stats() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let ok = std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(&repo)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let p = eng
            .create_project(&serde_json::json!({"name":"p1","repo_path":repo.to_string_lossy()}))
            .unwrap();
        let id = p["id"].as_str().unwrap().to_string();
        let t1 = eng
            .create_task(&serde_json::json!({"project_id":id,"title":"t1","status":"ready"}))
            .unwrap();
        let _t2 = eng
            .create_task(&serde_json::json!({"project_id":id,"title":"t2"}))
            .unwrap();
        eng.add_memory(&serde_json::json!({"scope":"project","scope_id":id,"kind":"fact","title":"m","content":"c"}))
            .unwrap();

        // 只传 name / test_cmd，其余字段保持原值
        eng.update_project(&serde_json::json!({"id":id,"name":"改名","test_cmd":"cargo test"}))
            .unwrap();
        let list = eng.projects();
        let row = list
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .cloned()
            .unwrap();
        assert_eq!(row["name"], "改名");
        assert_eq!(row["test_cmd"], "cargo test");
        assert_eq!(row["repo_path"], repo.to_string_lossy().as_ref());
        assert_eq!(row["task_total"], 2);
        assert_eq!(row["mem_candidate"], 1);

        // 改到非 git 目录要报错
        let plain = dir.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(eng
            .update_project(&serde_json::json!({"id":id,"repo_path": plain.to_string_lossy()}))
            .is_err());
        // 名称为空要报错
        assert!(eng
            .update_project(&serde_json::json!({"id":id,"name":" "}))
            .is_err());

        // 有任务在跑不让删；停下后可软删；重复删除报错
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='running' WHERE id=?",
                rusqlite::params![t1["id"].as_str().unwrap()],
            )
            .unwrap();
        }
        assert!(eng.delete_project(&id).is_err());
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='todo' WHERE id=?",
                rusqlite::params![t1["id"].as_str().unwrap()],
            )
            .unwrap();
        }
        eng.delete_project(&id).unwrap();
        assert!(eng
            .projects()
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["id"] != id));
        assert!(eng.delete_project(&id).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn project_rejects_non_git_path() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let not_repo = dir.join("plain");
        std::fs::create_dir_all(&not_repo).unwrap();
        assert!(eng
            .create_project(&serde_json::json!({"name":"p","repo_path":not_repo.to_string_lossy()}))
            .is_err());
        assert!(!db::is_git_repo("/definitely/not/here"));
        let _ = Connection::open_in_memory().is_ok();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn chat_memory_block_parsed_and_saved_as_active() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let raw = "好的，我记下了：我叫老登。\n\n```flc-memory\n{\"memories\":[{\"title\":\"助手名字\",\"content\":\"用户给助手的名字是「老登」，称呼助手时用这个名字。\",\"kind\":\"fact\",\"scope\":\"global\"},{\"title\":\"  \",\"content\":\"  \"}]}\n```";
        let (clean, mems) = crate::engine::parse_memory_proposals(raw);
        assert_eq!(clean, "好的，我记下了：我叫老登。");
        assert_eq!(mems.len(), 1);
        assert_eq!(
            mems[0]["content"],
            "用户给助手的名字是「老登」，称呼助手时用这个名字。"
        );
        assert_eq!(mems[0]["scope"], "global");
        // 写库：生效中 → memories(status=active) 能查到
        let id = eng
            .add_memory(&serde_json::json!({
                "scope": "global", "scope_id": "", "kind": "fact",
                "title": mems[0]["title"], "content": mems[0]["content"], "status": "active",
                "evidence": ["chat:conv1"]
            }))
            .unwrap();
        let list = eng.memories(None, Some("active"));
        assert!(list
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == id["id"] && m["title"] == "助手名字"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn import_memories_md_splits_sections_and_skips_duplicates() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let md_dir = dir.join("md");
        std::fs::create_dir_all(&md_dir).unwrap();
        std::fs::write(
            md_dir.join("MEMORY.md"),
            "# 总览\n\n## 一、安全红线\n\n- 只允许访问 ~/.hermes 和 /opt\n- 越界先要授权\n\n## 二、偏好\n\n- 老大说拉倒就立即执行，不要追问\n\n## 空段\n\n短\n",
        )
        .unwrap();
        let r = eng
            .import_memories_md(&serde_json::json!({"path": md_dir.to_string_lossy()}))
            .unwrap();
        assert_eq!(r["created"], 2, "应导入 2 段（空段/短段丢弃）：{r}");
        assert_eq!(r["files"], 1);
        // 重复导入全部跳过
        let r2 = eng
            .import_memories_md(&serde_json::json!({"path": md_dir.to_string_lossy()}))
            .unwrap();
        assert_eq!(r2["created"], 0);
        assert_eq!(r2["skipped"], 2);
        let list = eng.memories(None, Some("active"));
        let items = list.as_array().unwrap();
        assert!(items.iter().any(|m| m["title"] == "一、安全红线"
            && m["content"].as_str().unwrap().contains("越界先要授权")));
        assert_eq!(
            items
                .iter()
                .filter(|m| m["title"] == "一、安全红线")
                .count(),
            1
        );
        // 文件不存在要报错，而不是静默 0
        assert!(eng
            .import_memories_md(&serde_json::json!({"path": dir.join("nope.md").to_string_lossy()}))
            .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn auto_approve_rules_match_command_prefix_and_reject_danger() {
        let _g = serial();
        let (eng, _dir) = mem_engine();
        assert!(eng
            .set_auto_approve_rules(&json!({"rules": "sudo ls"}))
            .is_err());
        assert!(eng
            .set_auto_approve_rules(&json!({"rules": "rm -rf /tmp/x"}))
            .is_err());
        let r = eng
            .set_auto_approve_rules(&json!({"rules": "cargo test\n# 注释\npnpm build\ncargo test"}))
            .unwrap();
        assert_eq!(r["count"], 2);
        {
            let c = eng.db.lock().unwrap();
            assert_eq!(
                crate::engine::auto_approve_rule_hit(
                    &c,
                    "command",
                    &json!({"command": "cargo test --lib"})
                ),
                Some("cargo test".to_string())
            );
            assert_eq!(
                crate::engine::auto_approve_rule_hit(
                    &c,
                    "command",
                    &json!({"command": ["pnpm", "build"]})
                ),
                Some("pnpm build".to_string())
            );
            assert_eq!(
                crate::engine::auto_approve_rule_hit(
                    &c,
                    "command",
                    &json!({"command": "cargo testify"})
                ),
                None
            );
            assert_eq!(
                crate::engine::auto_approve_rule_hit(
                    &c,
                    "command",
                    &json!({"item": {"command": "cargo test; ls"}})
                ),
                Some("cargo test".to_string())
            );
            assert_eq!(
                crate::engine::auto_approve_rule_hit(
                    &c,
                    "file_change",
                    &json!({"command": "cargo test"})
                ),
                None
            );
        }
        let cleared = eng.set_auto_approve_rules(&json!({"rules": ""})).unwrap();
        assert_eq!(cleared["count"], 0);
        let c = eng.db.lock().unwrap();
        assert_eq!(
            crate::engine::auto_approve_rule_hit(&c, "command", &json!({"command": "cargo test"})),
            None
        );
    }

    #[test]
    fn task_can_be_edited_deleted_and_db_backed_up() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success());
        let pj = eng
            .create_project(&serde_json::json!({"name": "p", "repo_path": repo.to_string_lossy()}))
            .unwrap();
        let pid = pj["id"].as_str().unwrap().to_string();
        let t = eng
            .create_task(
                &serde_json::json!({"project_id": pid, "title": "旧标题", "spec_md": "旧简报"}),
            )
            .unwrap();
        let tid = t["id"].as_str().unwrap().to_string();
        let ch = eng
            .create_task(
                &serde_json::json!({"project_id": pid, "title": "子任务", "parent_id": tid}),
            )
            .unwrap();
        let cid = ch["id"].as_str().unwrap().to_string();
        // 编辑标题/简报/验收/验证命令
        let r = eng
            .update_task(&serde_json::json!({"id": tid, "title": "新标题", "spec_md": "新简报", "acceptance": "a\nb", "verify_cmd": "true"}))
            .unwrap();
        assert!(r["fields"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("title")));
        let det = eng.task_detail(&tid).unwrap();
        assert_eq!(det["task"]["title"], "新标题");
        assert_eq!(det["task"]["verify_cmd"], "true");
        assert_eq!(det["task"]["acceptance"].as_array().unwrap().len(), 2);
        // 空标题被拒
        assert!(eng
            .update_task(&serde_json::json!({"id": tid, "title": "  "}))
            .is_err());
        // 运行中不可编辑/删除
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='running' WHERE id=?",
                rusqlite::params![tid],
            )
            .unwrap();
        }
        assert!(eng
            .update_task(&serde_json::json!({"id": tid, "title": "x"}))
            .is_err());
        assert!(eng.delete_task(&tid).is_err());
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='todo' WHERE id=?",
                rusqlite::params![tid],
            )
            .unwrap();
        }
        // 软删父任务连带子任务；看板列表不再出现
        eng.delete_task(&tid).unwrap();
        let list = eng.tasks(&pid);
        let ids: Vec<String> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["id"].as_str().unwrap().to_string())
            .collect();
        assert!(!ids.contains(&tid) && !ids.contains(&cid));
        // 备份生成文件
        let b = eng.backup_db().unwrap();
        let bp = std::path::PathBuf::from(b["path"].as_str().unwrap());
        assert!(bp.exists() && bp.metadata().unwrap().len() > 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn archive_task_only_done_or_cancelled_and_can_unarchive() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&repo)
            .status()
            .unwrap();
        let p = eng
            .create_project(&json!({"name":"P","repo_path":repo.to_string_lossy()}))
            .unwrap();
        let pid = p["id"].as_str().unwrap().to_string();
        let t = eng
            .create_task(
                &json!({"project_id":pid,"title":"归档测试","spec":"x","role_id":"role-dev"}),
            )
            .unwrap();
        let tid = t["id"].as_str().unwrap().to_string();
        // todo 不能归档
        assert!(eng.archive_task(&tid).is_err());
        eng.cancel_task(&tid).unwrap();
        eng.archive_task(&tid).unwrap();
        assert!(eng.archive_task(&tid).is_err(), "重复归档应报错");
        let d = eng.task_detail(&tid).unwrap();
        assert!(d["task"]["archived_at"].as_i64().is_some());
        assert_eq!(d["task"]["status"], "cancelled", "归档不改原始状态");
        // 归档后重开待办要清掉归档标记
        eng.reopen_task(&tid).unwrap();
        let d2 = eng.task_detail(&tid).unwrap();
        assert!(
            d2["task"]["archived_at"].is_null(),
            "重开待办应清除归档标志"
        );
        // 未归档的取消任务取消归档应报错
        eng.unarchive_task(&tid).unwrap_err();
        eng.cancel_task(&tid).unwrap();
        eng.archive_task(&tid).unwrap();
        eng.unarchive_task(&tid).unwrap();
        let d3 = eng.task_detail(&tid).unwrap();
        assert!(d3["task"]["archived_at"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn templates_crud_save_from_task_and_insights() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        // 建项目 + 任务（带验收与验证命令）
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        assert!(std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&repo)
            .status()
            .unwrap()
            .success());
        let p = eng
            .create_project(&json!({"name": "tplproj", "repo_path": repo.to_string_lossy()}))
            .unwrap();
        let pid = p["id"].as_str().unwrap().to_string();
        let t = eng
            .create_task(&json!({
                "project_id": pid, "title": "跑全量回归", "role_id": "role-dev",
                "spec_md": "跑 cargo test 并汇总失败单", "acceptance": ["单测全绿", "报告写出"],
                "verify_cmd": "cargo test --lib"
            }))
            .unwrap();
        let tid = t["id"].as_str().unwrap().to_string();

        // 新增模板：名称留空用标题截断；默认角色 role-dev
        let r = eng
            .add_template(&json!({"title": "回归自检", "acceptance": "构建通过\n\n单测全绿"}))
            .unwrap();
        assert_eq!(r["name"], "回归自检");
        assert_eq!(r["updated"], false);
        let tpls = eng.templates();
        assert_eq!(tpls.as_array().unwrap().len(), 1);
        assert_eq!(tpls[0]["role_id"], "role-dev");
        assert_eq!(tpls[0]["acceptance"], json!(["构建通过", "单测全绿"]));
        assert!(tpls[0]["role_name"].as_str().unwrap().contains("开发"));

        // 同名覆盖：复用 id，updated=true
        let r2 = eng
            .add_template(
                &json!({"name": "回归自检", "title": "回归自检 v2", "verify_cmd": "pnpm test"}),
            )
            .unwrap();
        assert_eq!(r2["id"], r["id"]);
        assert_eq!(r2["updated"], true);
        let tpls = eng.templates();
        assert_eq!(tpls.as_array().unwrap().len(), 1);
        assert_eq!(tpls[0]["title"], "回归自检 v2");
        assert_eq!(tpls[0]["verify_cmd"], "pnpm test");

        // 校验：标题为空、角色不存在都要报错
        assert!(eng.add_template(&json!({"title": "  "})).is_err());
        assert!(eng
            .add_template(&json!({"title": "x", "role_id": "role-nope"}))
            .is_err());

        // 从已有任务存为模板
        let r3 = eng
            .save_task_as_template(&json!({"task_id": tid, "name": "回归模板"}))
            .unwrap();
        assert_eq!(r3["updated"], false);
        let tpls = eng.templates();
        assert_eq!(tpls.as_array().unwrap().len(), 2);
        let saved = tpls
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["name"] == "回归模板")
            .unwrap();
        assert_eq!(saved["title"], "跑全量回归");
        assert_eq!(saved["spec_md"], "跑 cargo test 并汇总失败单");
        assert_eq!(saved["acceptance"], json!(["单测全绿", "报告写出"]));
        assert_eq!(saved["verify_cmd"], "cargo test --lib");
        assert!(eng
            .save_task_as_template(&json!({"task_id": "nope"}))
            .is_err());

        // 删除后列表只剩 1 个；删不存在的报错
        eng.delete_template(r3["id"].as_str().unwrap()).unwrap();
        assert_eq!(eng.templates().as_array().unwrap().len(), 1);
        assert!(eng.delete_template("tpl-nope").is_err());

        // insights：跑一次 succeeded 的 run + 两条 verify 事件（1 过 1 挂）+ 1 条 self_fix
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO task_runs(id,task_id,attempt,status,started_at,ended_at,tokens_in,tokens_out,tokens_cached) VALUES('run1',?1,1,'succeeded',100,160,1000,200,50)",
                rusqlite::params![tid],
            )
            .unwrap();
            c.execute(
                "INSERT INTO task_events(task_id,kind,payload_json,at) VALUES(?1,'verify','{\"ok\":true}',1),(?1,'verify','{\"ok\":false}',2),(?1,'self_fix','{}',3)",
                rusqlite::params![tid],
            )
            .unwrap();
        }
        let ins = eng.insights();
        assert_eq!(ins["runs_total"], 1);
        assert_eq!(ins["runs_succeeded"], 1);
        assert_eq!(ins["success_rate"], 100.0);
        assert_eq!(ins["avg_duration_secs"], 60);
        assert_eq!(ins["tokens_total"], 1200);
        assert_eq!(ins["tokens_cached"], 50);
        assert_eq!(ins["verify_total"], 2);
        assert_eq!(ins["verify_ok"], 1);
        assert_eq!(ins["verify_rate"], 50.0);
        assert_eq!(ins["self_fix_rounds"], 1);
        // bootstrap 也带 insights
        let b = eng.bootstrap();
        assert_eq!(b["insights"]["runs_total"], 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ids_do_not_collide_in_a_burst() {
        // 连开 2000 个 id（同一秒内）不重号；前缀 + 长度 ≤ 20（worktree 目录名要用完整 id）
        let mut got = std::collections::HashSet::new();
        for _ in 0..2000 {
            let id = db::new_id("tsk");
            assert!(id.len() <= 20, "id 过长: {id}");
            assert!(got.insert(id.clone()), "id 撞号: {id}");
        }
    }
    #[test]
    fn wip_limits_global_and_per_project() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo_a = dir.join("repo-a");
        let repo_b = dir.join("repo-b");
        for r in [&repo_a, &repo_b] {
            std::fs::create_dir_all(r).unwrap();
            let ok = std::process::Command::new("git")
                .arg("-C")
                .arg(r)
                .args(["init", "-q"])
                .status()
                .unwrap()
                .success();
            assert!(ok, "git init 失败");
        }
        {
            let c = eng.db.lock().unwrap();
            for (id, name, repo) in [
                ("pa", "项目甲", repo_a.to_str().unwrap()),
                ("pb", "项目乙", repo_b.to_str().unwrap()),
                ("pc", "项目丙共仓", repo_a.to_str().unwrap()),
            ] {
                c.execute(
                    "INSERT INTO projects(id,name,repo_path,created_at) VALUES(?1,?2,?3,1)",
                    rusqlite::params![id, name, repo],
                )
                .unwrap();
            }
            for (id, pid, title) in [
                ("ta1", "pa", "甲一"),
                ("ta2", "pa", "甲二"),
                ("tb1", "pb", "乙一"),
                ("tc1", "pc", "丙一"),
            ] {
                c.execute(
                    "INSERT INTO tasks(id,project_id,title,status,created_at,role_id) VALUES(?1,?2,?3,'ready',1,(SELECT id FROM roles LIMIT 1))",
                    rusqlite::params![id, pid, title],
                )
                .unwrap();
            }
        }
        eng.update_settings(&json!({"wip_global": "2", "wip_per_project": "1"}))
            .unwrap();
        {
            let c = eng.db.lock().unwrap();
            assert_eq!(crate::engine::wip_limits(&c), (2, 1));
        }
        assert!(eng.update_settings(&json!({"wip_global": "0"})).is_err());
        assert!(eng
            .update_settings(&json!({"wip_per_project": "99"}))
            .is_err());
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO task_runs(id,task_id,status,started_at) VALUES('r1','ta1','running',1)",
                [],
            )
            .unwrap();
        }
        // 同项目第二个 → 单项目上限挡住
        let e = eng.can_dispatch("ta2").unwrap_err();
        assert!(e.contains("单项目并发上限"), "实际：{e}");
        // 另一项目可并行
        assert!(
            eng.can_dispatch("tb1").is_ok(),
            "{:?}",
            eng.can_dispatch("tb1")
        );
        // 共用同一仓库路径 → 文件集冲突，串行
        let e = eng.can_dispatch("tc1").unwrap_err();
        assert!(e.contains("文件集会冲突"), "实际：{e}");
        // 全局额度用满（乙一也跑起来）→ 全局上限挡住第三个项目
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO projects(id,name,repo_path,created_at) VALUES('pd','项目丁',?1,1)",
                rusqlite::params![dir.join("repo-d").to_str().unwrap()],
            )
            .unwrap();
            c.execute(
                "INSERT INTO tasks(id,project_id,title,status,created_at,role_id) VALUES('td1','pd','丁一','ready',1,(SELECT id FROM roles LIMIT 1))",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO task_runs(id,task_id,status,started_at) VALUES('r2','tb1','running',1)",
                [],
            )
            .unwrap();
        }
        let e = eng.can_dispatch("td1").unwrap_err();
        assert!(e.contains("全局并发上限"), "实际：{e}");
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn fire_webhook_while_holding_db_lock_does_not_deadlock() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        eng.update_settings(&json!({"webhook_url": "http://127.0.0.1:1/hook"}))
            .unwrap();
        let c = eng.db.lock().unwrap();
        // 持锁期间触发：只 try_lock 探测 + 后台线程，绝不再同步 lock
        crate::engine::fire_webhook(&eng.db, "test", None, "x");
        drop(c);
        assert!(eng.db.try_lock().is_ok(), "锁应已释放");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pr_create_degrades_without_branch_and_remote() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = dir.join("repo-pr");
        std::fs::create_dir_all(&repo).unwrap();
        let st = std::process::Command::new("git")
            .args(["-C", repo.to_str().unwrap(), "init", "-q"])
            .status()
            .unwrap();
        assert!(st.success(), "git init 失败");
        let p = eng
            .create_project(&json!({"name": "PR 项目", "repo_path": repo.to_string_lossy()}))
            .unwrap();
        let pid = p["id"].as_str().unwrap().to_string();
        let t = eng
            .create_task(&json!({"project_id": pid, "title": "PR 任务", "spec_md": "x"}))
            .unwrap();
        let tid = t["id"].as_str().unwrap().to_string();
        // 没有运行分支 → 降级提示
        let e = crate::engine::pr_create(&eng.db, &tid).unwrap_err();
        assert!(e.contains("运行分支"), "无分支应降级: {e}");
        // 造一条带分支的 run，但仓库没有 origin → 降级提示
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO task_runs(id,task_id,attempt,engine,worktree,branch,status,started_at) VALUES('rpr',?,'1','test',?, 'feat/pr','succeeded',1)",
                rusqlite::params![tid, repo.to_string_lossy()],
            )
            .unwrap();
        }
        let e2 = crate::engine::pr_create(&eng.db, &tid).unwrap_err();
        assert!(e2.contains("origin"), "无远端应降级: {e2}");
        // 没有 PR 时刷新 → 明确提示
        let e3 = crate::engine::pr_refresh(&eng.db, &tid).unwrap_err();
        assert!(e3.contains("先点"), "刷新应提示: {e3}");
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn performance_and_routing_and_eval_harness() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO projects(id,name,repo_path,created_at) VALUES('pp','绩效项目','/tmp',1)",
                [],
            )
            .unwrap();
        }
        let t = eng
            .create_task(&serde_json::json!({"project_id":"pp","title":"绩效任务一","role_id":"role-dev","status":"done"}))
            .unwrap();
        let tid = t["id"].as_str().unwrap().to_string();
        {
            let c = eng.db.lock().unwrap();
            // 两条 run：model-a 成功、model-b 失败
            c.execute(
                "INSERT INTO task_runs(id,task_id,attempt,engine,worktree,branch,status,started_at,ended_at,model,tokens_in,tokens_out) VALUES('ra',?1,1,'t','/tmp','b1','succeeded',100,160,'model-a',1000,200)",
                rusqlite::params![tid],
            )
            .unwrap();
            c.execute(
                "INSERT INTO task_runs(id,task_id,attempt,engine,worktree,branch,status,started_at,ended_at,model) VALUES('rb',?1,2,'t','/tmp','b2','failed',200,230,'model-b')",
                rusqlite::params![tid],
            )
            .unwrap();
            c.execute(
                "INSERT INTO task_events(task_id,run_id,kind,actor,payload_json,at) VALUES(?1,'ra','self_fix','codex','{}',150)",
                rusqlite::params![tid],
            )
            .unwrap();
        }
        let perf = eng.performance();
        assert_eq!(perf["runs_total"], 2, "应有 2 条运行: {perf}");
        assert_eq!(perf["passed"], 1);
        assert_eq!(perf["empty"], false);
        let models = perf["by_model"].as_array().unwrap();
        assert_eq!(models.len(), 2);
        let ma = models.iter().find(|m| m["model"] == "model-a").unwrap();
        assert_eq!(ma["tokens"]["in"], 1000);
        assert_eq!(ma["avg_duration_secs"], 60);
        assert_eq!(ma["eta_secs"], 60);
        let roles = perf["by_role"].as_array().unwrap();
        assert_eq!(roles[0]["name"], "开发工程师");
        assert_eq!(roles[0]["self_fix"], 1);
        assert_eq!(perf["by_project"][0]["name"], "绩效项目");

        // 路由：默认关闭；开启后选通过率高的 model-a
        assert_eq!(
            crate::engine::route_model_for_template(&eng.db.lock().unwrap(), "tpl-x"),
            None
        );
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO settings(key,value_json,updated_at) VALUES('route_by_perf','1',1) ON CONFLICT(key) DO UPDATE SET value_json='1'",
                [],
            )
            .ok();
            c.execute(
                "UPDATE tasks SET template_id='tpl-x' WHERE id=?1",
                rusqlite::params![tid],
            )
            .unwrap();
        }
        assert_eq!(
            crate::engine::route_model_for_template(&eng.db.lock().unwrap(), "tpl-x"),
            Some("model-a".to_string())
        );

        // 评测 harness：用例 → 派评测任务 → 报告待跑 → 置 done 后通过
        eng.eval_add_case(&serde_json::json!({"name":"c1","title":"基础用例","spec_md":"做点事","acceptance":"a|b"}))
            .unwrap();
        assert_eq!(eng.eval_cases().as_array().unwrap().len(), 1);
        let r = eng.eval_run("pp", "model-a").unwrap();
        assert_eq!(r["count"], 1);
        let rep = eng.eval_report("pp");
        assert_eq!(rep["pending"], 1);
        assert!(rep["items"][0]["case"] == "c1");
        let etid = rep["items"][0]["task_id"].as_str().unwrap().to_string();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "UPDATE tasks SET status='done' WHERE id=?1",
                rusqlite::params![etid],
            )
            .unwrap();
        }
        let rep2 = eng.eval_report("pp");
        assert_eq!(rep2["pass"], 1);
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn readonly_board_serves_get_only_with_token() {
        use std::io::{Read, Write};
        let _g = serial();
        let (eng, dir) = mem_engine();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO projects(id,name,repo_path,created_at) VALUES('bp','看板项目','/tmp',1)",
                [],
            )
            .unwrap();
        }
        let r = eng
            .update_settings(&serde_json::json!({
                "readonly_board": "1", "readonly_port": "18937", "readonly_token": "t0ken"
            }))
            .unwrap();
        assert_eq!(r["board_port"], 18937, "板端口未起: {r}");
        let req = |raw: &str| -> String {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", 18937)).unwrap();
            s.write_all(raw.as_bytes()).unwrap();
            let mut buf = String::new();
            s.read_to_string(&mut buf).unwrap();
            buf
        };
        // 无 token → 401
        let r1 = req("GET /api/summary HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(r1.starts_with("HTTP/1.1 401"), "{r1}");
        // 带 token → 200 且含项目数
        let r2 = req("GET /api/summary?token=t0ken HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(
            r2.starts_with("HTTP/1.1 200") && r2.contains("\"projects\":1"),
            "{r2}"
        );
        // 任务接口与首页
        let r3 = req("GET /api/tasks HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer t0ken\r\n\r\n");
        assert!(r3.starts_with("HTTP/1.1 200") && r3.contains("[]"), "{r3}");
        let r4 = req("GET /?token=t0ken HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(
            r4.starts_with("HTTP/1.1 200") && r4.contains("只读看板"),
            "{r4}"
        );
        // 写方法被拒
        let r5 =
            req("POST /api/summary?token=t0ken HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n");
        assert!(r5.starts_with("HTTP/1.1 405"), "{r5}");
        // 关闭开关后端口释放
        let r6 = eng
            .update_settings(&serde_json::json!({"readonly_board": "0"}))
            .unwrap();
        assert!(r6["board_port"].is_null(), "{r6}");
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(std::net::TcpStream::connect(("127.0.0.1", 18937)).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn stage_i_budget_search_weekly_and_adopt() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        let repo = dir.join("repo-i");
        std::fs::create_dir_all(&repo).unwrap();
        std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["init", "-q"])
            .status()
            .unwrap();
        {
            let c = eng.db.lock().unwrap();
            c.execute(
                "INSERT INTO projects(id,name,repo_path,created_at) VALUES('pi','甲项目',?,1)",
                rusqlite::params![repo.to_str().unwrap()],
            )
            .unwrap();
            c.execute("INSERT INTO tasks(id,project_id,title,status,created_at,role_id) VALUES('ti','pi','预算探针任务','ready',1,(SELECT id FROM roles LIMIT 1))", []).unwrap();
            let now: i64 = c
                .query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| {
                    r.get(0)
                })
                .unwrap();
            c.execute("INSERT INTO task_runs(id,task_id,status,started_at,tokens_in,tokens_out,cost_usd) VALUES('ri','ti','succeeded',?,100,50,0.6)", rusqlite::params![now]).unwrap();
        }
        // 全局预算：150 tokens 已用，限 200 未到 80% 阈值？150/200=75% 正常
        eng.update_settings(&json!({"daily_budget_tokens":"200","daily_budget_cost_usd":"2"}))
            .unwrap();
        assert!(
            eng.can_dispatch("ti").is_ok(),
            "{:?}",
            eng.can_dispatch("ti")
        );
        // 降到 150 → 熔断
        eng.update_settings(&json!({"daily_budget_tokens":"150"}))
            .unwrap();
        let e = eng.can_dispatch("ti").unwrap_err();
        assert!(e.contains("预算"), "实际：{e}");
        let si = eng.settings_info();
        assert_eq!(si["budget_paused"], json!(true));
        // 放开全局，改项目费用预算 0.5 → 项目级熔断
        eng.update_settings(&json!({"daily_budget_tokens":"0","daily_budget_cost_usd":"0"}))
            .unwrap();
        eng.set_project_budget(&json!({"project_id":"pi","tokens":"","cost":"0.5"}))
            .unwrap();
        let e = eng.can_dispatch("ti").unwrap_err();
        assert!(e.contains("本项目费用预算"), "实际：{e}");
        eng.set_project_budget(&json!({"project_id":"pi","tokens":"0","cost":"0"}))
            .unwrap();
        // 全局搜索
        let r = eng.global_search("预算探针");
        assert_eq!(r["tasks"].as_array().unwrap().len(), 1);
        // 跨项目总览
        let pf = eng.portfolio_overview();
        assert_eq!(pf["projects"][0]["name"], json!("甲项目"));
        assert!(pf["projects"][0]["today_tokens"].as_i64().unwrap() >= 150);
        // 周报 + 导出
        {
            let c = eng.db.lock().unwrap();
            let now: i64 = c
                .query_row("SELECT CAST(strftime('%s','now') AS INTEGER)", [], |r| {
                    r.get(0)
                })
                .unwrap();
            c.execute(
                "UPDATE tasks SET status='done', done_at=? WHERE id='ti'",
                rusqlite::params![now],
            )
            .unwrap();
        }
        let wr = eng.weekly_report();
        assert!(wr["text"].as_str().unwrap().contains("预算探针任务"));
        let ex = eng.export_weekly_report().unwrap();
        assert!(std::path::Path::new(ex["path"].as_str().unwrap()).exists());
        // 对端结果采纳
        {
            let c = eng.db.lock().unwrap();
            c.execute("INSERT INTO a2a_peers(id,name,url,token,created_at) VALUES('pe','B队','http://127.0.0.1:1','',1)", []).unwrap();
            let rj = json!({"id":"r1","status":"done","handoff":{"summary_md":"对端做完了：改了 a.rs","files_json":["a.rs"],"tests_json":{"ok":true}}}).to_string();
            c.execute("INSERT INTO task_delegations(task_id,peer_id,remote_task_id,remote_status,remote_json,created_at,updated_at) VALUES('ti','pe','r1','done',?,1,1)", rusqlite::params![rj]).unwrap();
        }
        let ad = eng.a2a_adopt("ti").unwrap();
        assert_eq!(ad["adopted"], json!(true), "{ad}");
        let dup = eng.a2a_adopt("ti").unwrap();
        assert_eq!(dup["duplicate"], json!(true), "{dup}");
        {
            let c = eng.db.lock().unwrap();
            let n: i64 = c.query_row("SELECT COUNT(*) FROM handoffs WHERE task_id='ti' AND summary_md LIKE '%[对端采纳 B队]%对端做完了%'", [], |r| r.get(0)).unwrap();
            assert_eq!(n, 1);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn j_schedules_period_and_question_guard() {
        let _g = serial();
        let (eng, dir) = mem_engine();
        {
            let c = eng.db.lock().unwrap();
            c.execute("INSERT INTO projects(id,name,repo_path,default_branch,created_at,updated_at) VALUES('p1','proj','/tmp','main',1,1)", []).unwrap();
        }
        let w = eng.upsert_schedule(&json!({"project_id":"p1","kind":"daily_report","time_of_day":"09:30","period":"weekly","weekday":5})).unwrap();
        let id = w["id"].as_str().unwrap().to_string();
        let row = |id: &str, eng: &Engine| {
            eng.list_schedules("p1")
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["id"] == id)
                .cloned()
                .unwrap()
        };
        let w = row(&id, &eng);
        assert_eq!(w["period"], "weekly");
        assert_eq!(w["weekday"], 5);
        // 只切 enabled 不清掉周周期
        eng.upsert_schedule(&json!({"id":id,"project_id":"p1","kind":"daily_report","time_of_day":"09:30","enabled":false})).unwrap();
        let toggled = row(&id, &eng);
        assert_eq!(toggled["period"], "weekly");
        assert_eq!(toggled["weekday"], 5);
        let m = eng.upsert_schedule(&json!({"project_id":"p1","kind":"daily_report","time_of_day":"08:00","period":"monthly","monthday":15})).unwrap();
        let mid = m["id"].as_str().unwrap().to_string();
        assert_eq!(row(&mid, &eng)["monthday"], 15);
        assert!(eng.upsert_schedule(&json!({"project_id":"p1","kind":"daily_report","time_of_day":"08:00","period":"monthly","monthday":31})).is_err());
        assert!(eng.upsert_schedule(&json!({"project_id":"p1","kind":"daily_report","time_of_day":"08:00","period":"yearly"})).is_err());
        assert!(eng.answer_question("no-such-id", &json!({})).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
