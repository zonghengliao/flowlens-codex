// flc-cli：无界面驱动 FlowLens Codex 引擎（同一 SQLite / 同一派发逻辑），用于冒烟测试与脚本自动化
use flowlens_codex_lib::engine::Engine;
use serde_json::{json, Value};
use std::time::Duration;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("help");
    let eng = match Engine::new(None) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("初始化失败: {e}");
            std::process::exit(1);
        }
    };
    let r: Result<Value, String> = match cmd {
        "bootstrap" => Ok(eng.bootstrap()),
        "project-add" => eng.create_project(&json!({
            "name": arg(&args, "--name").unwrap_or_default(),
            "repo_path": arg(&args, "--repo").unwrap_or_default(),
            "description": arg(&args, "--desc").unwrap_or_default(),
            "build_cmd": arg(&args, "--build").unwrap_or_default(),
            "test_cmd": arg(&args, "--test").unwrap_or_default(),
            "conventions_md": arg(&args, "--conv").unwrap_or_default(),
            "allowed_skills": arg(&args, "--allow-skills").unwrap_or_default(),
            "allowed_plugins": arg(&args, "--allow-plugins").unwrap_or_default(),
        })),
        "project-list" => Ok(eng.projects()),
        "project-update" => {
            let mut p = json!({"id": arg(&args, "--id").unwrap_or_default()});
            for (flag, key) in [
                ("--name", "name"),
                ("--repo", "repo_path"),
                ("--desc", "description"),
                ("--build", "build_cmd"),
                ("--test", "test_cmd"),
                ("--conv", "conventions_md"),
                ("--branch", "default_branch"),
                ("--allow-skills", "allowed_skills"),
                ("--allow-plugins", "allowed_plugins"),
            ] {
                if let Some(v) = arg(&args, flag) {
                    p[key] = json!(v);
                }
            }
            eng.update_project(&p)
        }
        "project-delete" => eng.delete_project(&arg(&args, "--id").unwrap_or_default()),
        "roles" => Ok(eng.roles()),
        "activity" => Ok(eng.recent_activity(
            arg(&args, "--limit")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(50),
        )),
        "audit" => Ok(eng.audit_log(
            arg(&args, "--limit")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(100),
        )),
        "auto-dispatch" => {
            let on = matches!(arg(&args, "--on").as_deref(), Some("1") | Some("true"));
            eng.set_auto_dispatch(on);
            Ok(json!({"ok": true, "on": on}))
        }
        "interrupt" => eng
            .interrupt(&arg(&args, "--run").unwrap_or_default())
            .map(|_| json!({"ok": true})),
        "cancel" => eng
            .cancel_task(&arg(&args, "--id").unwrap_or_default())
            .map(|_| json!({"ok": true}))
            .map_err(|e| format!("错误: {e}")),
        "memory-status" => eng
            .set_memory_status(
                &arg(&args, "--id").unwrap_or_default(),
                &arg(&args, "--status").unwrap_or_default(),
            )
            .map(|_| json!({"ok": true})),
        "handoff-memory" => eng.save_handoff_as_memory(
            &arg(&args, "--task").unwrap_or_default(),
            &arg(&args, "--kind").unwrap_or_else(|| "lesson".into()),
            &arg(&args, "--title").unwrap_or_default(),
            &arg(&args, "--content").unwrap_or_default(),
        ),
        "task-add" => {
            let acc: Vec<String> = arg(&args, "--acceptance")
                .map(|s| s.split('|').map(|x| x.to_string()).collect())
                .unwrap_or_default();
            eng.create_task(&json!({
                "project_id": arg(&args, "--project").unwrap_or_default(),
                "title": arg(&args, "--title").unwrap_or_default(),
                "spec_md": arg(&args, "--spec").unwrap_or_default(),
                "acceptance": acc,
                "role_id": arg(&args, "--role").unwrap_or_else(|| "role-dev".into()),
                "verify_cmd": arg(&args, "--verify").unwrap_or_default(),
                "parent_id": arg(&args, "--parent").unwrap_or_default(),
                "status": arg(&args, "--status").unwrap_or_else(|| "todo".into()),
                "milestone_id": arg(&args, "--milestone").unwrap_or_default(),
                "requirement_id": arg(&args, "--requirement").unwrap_or_default(),
            }))
        }
        "task-list" => Ok(eng.tasks(&arg(&args, "--project").unwrap_or_default())),
        "task" => eng.task_detail(&arg(&args, "--id").unwrap_or_default()),
        "task-events" => Ok(eng.task_events(
            &arg(&args, "--id").unwrap_or_default(),
            arg(&args, "--before").and_then(|s| s.parse::<i64>().ok()),
            arg(&args, "--limit")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(300),
        )),
        "task-update" => {
            let mut p = json!({"id": arg(&args, "--id").unwrap_or_default()});
            if let Some(v) = arg(&args, "--title") {
                p["title"] = json!(v);
            }
            if let Some(v) = arg(&args, "--spec") {
                p["spec_md"] = json!(v);
            }
            if let Some(v) = arg(&args, "--verify") {
                p["verify_cmd"] = json!(v);
            }
            if let Some(v) = arg(&args, "--acceptance") {
                p["acceptance"] = json!(v.split('|').collect::<Vec<_>>());
            }
            if let Some(v) = arg(&args, "--role") {
                p["role_id"] = json!(v);
            }
            eng.update_task(&p).map_err(|e| format!("错误: {e}"))
        }
        "task-delete" => eng
            .delete_task(&arg(&args, "--id").unwrap_or_default())
            .map(|_| json!({"ok": true}))
            .map_err(|e| format!("错误: {e}")),
        "backup-db" => eng.backup_db().map_err(|e| format!("错误: {e}")),
        "export-task" => eng
            .export_task_md(&arg(&args, "--id").unwrap_or_default())
            .map_err(|e| format!("错误: {e}")),
        "backups" => Ok(eng.list_backups()),
        "insights" => Ok(eng.insights()),
        "template-list" => Ok(eng.templates()),
        "template-add" => eng
            .add_template(&json!({
                "name": arg(&args, "--name").unwrap_or_default(),
                "title": arg(&args, "--title").unwrap_or_default(),
                "role_id": arg(&args, "--role").unwrap_or_default(),
                "spec_md": arg(&args, "--spec").unwrap_or_default(),
                "verify_cmd": arg(&args, "--verify").unwrap_or_default(),
                "acceptance": arg(&args, "--acceptance").map(|v| v.split('|').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect::<Vec<_>>()).unwrap_or_default(),
            }))
            .map_err(|e| format!("错误: {e}")),
        "template-from-task" => eng.save_task_as_template(&json!({
            "task_id": arg(&args, "--task").unwrap_or_default(),
            "name": arg(&args, "--name").unwrap_or_default(),
        })).map_err(|e| format!("错误: {e}")),
        "template-delete" => eng
            .delete_template(&arg(&args, "--id").unwrap_or_default())
            .map_err(|e| format!("错误: {e}")),
        "auto-approve-rules" => match arg(&args, "--rules") {
            Some(r) => eng
                .set_auto_approve_rules(&json!({"rules": r.replace("\\n", "\n")}))
                .map_err(|e| format!("错误: {e}")),
            None => Ok(eng.list_auto_approve_rules()),
        },
"task-archive" => eng
            .archive_task(&arg(&args, "--id").unwrap_or_default())
            .map(|_| json!({"ok": true}))
            .map_err(|e| format!("错误: {e}")),
        "task-unarchive" => eng
            .unarchive_task(&arg(&args, "--id").unwrap_or_default())
            .map(|_| json!({"ok": true}))
            .map_err(|e| format!("错误: {e}")),
                "reopen" => eng
            .reopen_task(&arg(&args, "--id").unwrap_or_default())
            .map(|_| json!({"ok": true}))
            .map_err(|e| format!("错误: {e}")),
        "preflight" => eng.can_dispatch(&arg(&args, "--id").unwrap_or_default()),
        "preview-prompt" => eng.preview_prompt(&arg(&args, "--id").unwrap_or_default()),
        "cred-set" => (|| -> Result<Value, String> {
            let value = match arg(&args, "--value") {
                Some(v) => v,
                None => {
                    let mut line = String::new();
                    std::io::stdin()
                        .read_line(&mut line)
                        .map_err(|e| e.to_string())?;
                    line.trim().to_string()
                }
            };
            flowlens_codex_lib::engine::cred_set(
                &arg(&args, "--name").unwrap_or_default(),
                &value,
            )?;
            Ok(json!({"ok": true}))
        })(),
        "cred-list" => Ok(flowlens_codex_lib::engine::cred_list()),
        "cred-del" => flowlens_codex_lib::engine::cred_delete(
            &arg(&args, "--name").unwrap_or_default(),
        )
        .map(|_| json!({"ok": true})),
        "webhook-test" => {
            flowlens_codex_lib::engine::fire_webhook_sync(
                &eng.db,
                &arg(&args, "--kind").unwrap_or_else(|| "test".into()),
                arg(&args, "--task").as_deref(),
                &arg(&args, "--text").unwrap_or_else(|| "测试通知".into()),
            );
            Ok(json!({"ok": true}))
        }
        "dispatch" => {
            // 独立进程一退出，派发起的会话线程就跟着没了，任务会永远卡在 running。
            // 所以 CLI 的 dispatch 与 run 同义：派发并等到任务离开 running 再返回。
            let id = arg(&args, "--id").unwrap_or_default();
            let timeout = arg(&args, "--timeout")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(900);
            eng.dispatch(&id).and_then(|run_id| {
                let start = std::time::Instant::now();
                loop {
                    let st = eng.task_detail(&id).map(|d| d["task"]["status"].as_str().unwrap_or("").to_string());
                    match st {
                        Ok(s) if s != "running" => return Ok(json!({"run_id": run_id, "status": s, "waited_s": start.elapsed().as_secs()})),
                        Ok(_) => {
                            if start.elapsed() > Duration::from_secs(timeout) {
                                return Err(format!("等待任务 {id} 超时（{timeout}s）"));
                            }
                            std::thread::sleep(Duration::from_millis(700));
                        }
                        Err(e) => return Err(e),
                    }
                }
            })
        }
        "run" => {
            // 单进程内派发 + 等待（dispatch 的会话线程依赖本进程存活）
            let id = arg(&args, "--id").unwrap_or_default();
            let timeout = arg(&args, "--timeout")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(900);
            eng.dispatch(&id).and_then(|run_id| {
                let start = std::time::Instant::now();
                loop {
                    let st = eng.task_detail(&id).map(|d| d["task"]["status"].as_str().unwrap_or("").to_string());
                    match st {
                        Ok(s) if s != "running" => return Ok(json!({"run_id": run_id, "status": s, "waited_s": start.elapsed().as_secs()})),
                        Ok(_) => {
                            if start.elapsed() > Duration::from_secs(timeout) {
                                return Err(format!("等待任务 {id} 超时（{timeout}s）"));
                            }
                            std::thread::sleep(Duration::from_millis(700));
                        }
                        Err(e) => return Err(e),
                    }
                }
            })
        }
        "run-auto" => {
            // 派发 + 等待，并在同进程内自动批准挂起的审批（冒烟测试用，会真实走审批回传链路）
            let id = arg(&args, "--id").unwrap_or_default();
            let timeout = arg(&args, "--timeout")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(900);
            eng.dispatch(&id).and_then(|run_id| {
                let start = std::time::Instant::now();
                let mut approved = 0u32;
                loop {
                    for a in eng.approvals(true).as_array().cloned().unwrap_or_default() {
                        if let Some(aid) = a["id"].as_str() {
                            let _ = eng.approve(aid, "accept");
                            approved += 1;
                        }
                    }
                    let st = eng.task_detail(&id).map(|d| d["task"]["status"].as_str().unwrap_or("").to_string());
                    match st {
                        Ok(s) if s != "running" => return Ok(json!({"run_id": run_id, "status": s, "waited_s": start.elapsed().as_secs(), "auto_approved": approved})),
                        Ok(_) => {
                            if start.elapsed() > Duration::from_secs(timeout) {
                                return Err(format!("等待任务 {id} 超时（{timeout}s）"));
                            }
                            std::thread::sleep(Duration::from_millis(700));
                        }
                        Err(e) => return Err(e),
                    }
                }
            })
        }
        "wait" => {
            let id = arg(&args, "--id").unwrap_or_default();
            let timeout = arg(&args, "--timeout")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(900);
            let start = std::time::Instant::now();
            loop {
                let st = eng
                    .task_detail(&id)
                    .map(|d| d["task"]["status"].as_str().unwrap_or("").to_string());
                match st {
                    Ok(s) if s != "running" => {
                        break Ok(json!({"status": s, "waited_s": start.elapsed().as_secs()}))
                    }
                    Ok(_) => {
                        if start.elapsed() > Duration::from_secs(timeout) {
                            break Err(format!(
                                "等待任务 {id} 超时（{timeout}s），当前仍为 running"
                            ));
                        }
                        std::thread::sleep(Duration::from_millis(700));
                    }
                    Err(e) => break Err(e),
                }
            }
        }
        "approve" => eng
            .approve(
                &arg(&args, "--approval").unwrap_or_default(),
                &arg(&args, "--decision").unwrap_or_else(|| "accept".into()),
            )
            .map(|_| json!({"ok": true})),
        "approvals" => Ok(eng.approvals(args.iter().any(|a| a == "--pending"))),
        "review" => {
            let pass = args.iter().any(|a| a == "--pass");
            eng.review_task_force(
                &arg(&args, "--id").unwrap_or_default(),
                pass,
                &arg(&args, "--note").unwrap_or_default(),
                args.iter().any(|a| a == "--force"),
            )
            .map(|_| json!({"ok": true}))
        }
        "search" => Ok(eng.search_all(&arg(&args, "--q").unwrap_or_default())),
        "scan-repo" => eng.scan_repo(&arg(&args, "--project").unwrap_or_default()),
        "task-dep" => {
            let tid = arg(&args, "--id").unwrap_or_default();
            let deps: Vec<String> = args.windows(2).filter(|w| w[0] == "--dep").map(|w| w[1].clone()).collect();
            eng.update_task(&json!({"id": tid, "depends_on": deps}))
        }
        "fingerprints" => Ok(eng.failure_fingerprints(&arg(&args, "--project").unwrap_or_default())),
        "alerts" => Ok(eng.alerts(&arg(&args, "--project").unwrap_or_default())),
        "diagnose" => eng.diagnose_task(&arg(&args, "--id").unwrap_or_default()),
        "decompose" => eng.decompose_task(&arg(&args, "--id").unwrap_or_default()),
        "run-schedules" => eng.run_due_schedules(),
        "requirement-list" => Ok(eng.list_requirements(&arg(&args, "--project").unwrap_or_default())),
        "requirement-upsert" => eng.upsert_requirement(&json!({
            "id": arg(&args, "--id"),
            "project_id": arg(&args, "--project").unwrap_or_default(),
            "title": arg(&args, "--title").unwrap_or_default(),
            "content": arg(&args, "--content").unwrap_or_default(),
            "priority": arg(&args, "--priority"),
            "status": arg(&args, "--status"),
        })),
        "requirement-delete" => eng.delete_requirement(&arg(&args, "--id").unwrap_or_default()),
        "milestone-list" => Ok(eng.list_milestones(&arg(&args, "--project").unwrap_or_default())),
        "milestone-upsert" => eng.upsert_milestone(&json!({
            "id": arg(&args, "--id"),
            "project_id": arg(&args, "--project").unwrap_or_default(),
            "title": arg(&args, "--title").unwrap_or_default(),
            "due_at": arg(&args, "--due").and_then(|x| x.parse::<i64>().ok()),
            "status": arg(&args, "--status"),
        })),
        "milestone-delete" => eng.delete_milestone(&arg(&args, "--id").unwrap_or_default()),
        "accept-ready" => eng.accept_ready_tasks(&arg(&args, "--project").unwrap_or_default()),
        "pr-create" => flowlens_codex_lib::engine::pr_create(
            &eng.db,
            &arg(&args, "--id").unwrap_or_default(),
        ),
        "pr-refresh" => flowlens_codex_lib::engine::pr_refresh(
            &eng.db,
            &arg(&args, "--id").unwrap_or_default(),
        ),
        "perf" => Ok(eng.performance()),
        "eval-case-list" => Ok(eng.eval_cases()),
        "eval-case-add" => eng.eval_add_case(&json!({
            "name": arg(&args, "--name").unwrap_or_default(),
            "title": arg(&args, "--title").unwrap_or_default(),
            "spec_md": arg(&args, "--spec").unwrap_or_default(),
            "acceptance": arg(&args, "--acceptance").unwrap_or_default(),
            "verify_cmd": arg(&args, "--verify").unwrap_or_default(),
            "role_id": arg(&args, "--role").unwrap_or_else(|| "role-dev".into()),
        })),
        "eval-run" => eng.eval_run(
            &arg(&args, "--project").unwrap_or_default(),
            &arg(&args, "--model").unwrap_or_default(),
        ),
        "eval-report" => Ok(eng.eval_report(&arg(&args, "--project").unwrap_or_default())),
        "schedule-list" => Ok(eng.list_schedules(&arg(&args, "--project").unwrap_or_default())),
        "schedule-upsert" => eng.upsert_schedule(&json!({
            "id": arg(&args, "--id"),
            "project_id": arg(&args, "--project").unwrap_or_default(),
            "kind": arg(&args, "--kind").unwrap_or_else(|| "daily_plan".into()),
            "time_of_day": arg(&args, "--time").unwrap_or_else(|| "09:00".into()),
            "name": arg(&args, "--name").unwrap_or_default(),
            "goal": arg(&args, "--goal").unwrap_or_default(),
            "enabled": arg(&args, "--enabled").map(|x| x != "0" && x != "false").unwrap_or(true),
            "night_only": arg(&args, "--night").map(|x| x == "1" || x == "true").unwrap_or(false),
        })),
        "schedule-delete" => eng
            .delete_schedule(&arg(&args, "--id").unwrap_or_default())
            .map(|_| json!({"ok": true})),
        "apply-split" => {
            let raw = arg(&args, "--tasks").unwrap_or_else(|| "[]".into());
            let tasks: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap_or_default();
            eng.apply_split(&arg(&args, "--id").unwrap_or_default(), &tasks)
        }
        "report" => eng.report(&arg(&args, "--project").unwrap_or_default(), arg(&args, "--days").and_then(|x| x.parse().ok()).unwrap_or(1)),
        "health" => eng.project_health(&arg(&args, "--project").unwrap_or_default()),
        "verify-backup" => eng.verify_backup(),
        "ack" => eng
            .ack_alert(&arg(&args, "--key").unwrap_or_default())
            .map(|_| json!({"ok": true})),
        "export-report" => eng.export_report(
            &arg(&args, "--project").unwrap_or_default(),
            arg(&args, "--days").and_then(|x| x.parse().ok()).unwrap_or(1),
        ),
        "restore-status" => Ok(eng.restore_status()),
        "export-pack" => eng.export_pack().map_err(|e| format!("错误: {e}")),
        "import-pack" => eng
            .import_pack(&arg(&args, "--file").unwrap_or_default())
            .map_err(|e| format!("错误: {e}")),
        "insights-detail" => Ok(eng.insights_detail()),
        "a2a-sync-all" => Ok(json!({"changed": eng.a2a_sync_all()})),
        "a2a-adopt" => eng.a2a_adopt(&arg(&args, "--id").unwrap_or_default()),
        "budget-info" => Ok(eng.budget_info()),
        "set-project-budget" => eng.set_project_budget(&json!({
            "project_id": arg(&args, "--project").unwrap_or_default(),
            "tokens": arg(&args, "--tokens").unwrap_or_default(),
            "cost": arg(&args, "--cost").unwrap_or_default(),
        })),
        "search" => Ok(eng.global_search(&arg(&args, "--q").unwrap_or_default())),
        "portfolio" => Ok(eng.portfolio_overview()),
        "weekly-report" => Ok(eng.weekly_report_with_ai()),
        "export-weekly" => eng.export_weekly_report(),
        "schedule-restore" => eng.schedule_restore(&arg(&args, "--name").unwrap_or_default()),
        "task-diff" => Ok(eng.task_diff(&arg(&args, "--id").unwrap_or_default())),
        "pre-review" => eng.pre_review(&arg(&args, "--id").unwrap_or_default()),
        "merge-memories" => Ok(eng.merge_similar_candidates(&arg(&args, "--project").unwrap_or_default())),
        "memory-add" => eng.add_memory(&json!({
            "scope": arg(&args, "--scope").unwrap_or_else(|| "project".into()),
            "scope_id": arg(&args, "--project").unwrap_or_default(),
            "kind": arg(&args, "--kind").unwrap_or_else(|| "pitfall".into()),
            "title": arg(&args, "--title").unwrap_or_default(),
            "content": arg(&args, "--content").unwrap_or_default(),
            "status": arg(&args, "--status").unwrap_or_else(|| "candidate".into()),
            "source_run_id": arg(&args, "--source-run").unwrap_or_default(),
        })),
        "memories" => Ok(eng.memories(
            arg(&args, "--project").as_deref(),
            arg(&args, "--status").as_deref(),
        )),
        "import-memories" => eng.import_memories_md(&json!({
            "path": arg(&args, "--path").unwrap_or_default(),
            "scope": arg(&args, "--scope").unwrap_or_else(|| "global".into()),
            "scope_id": arg(&args, "--project").unwrap_or_default(),
        })),
        "runs" => Ok(eng.runs(30)),
        "settings" => Ok(eng.settings_info()),
        "check-update" => Ok(eng.check_update()),
        "a2a-peers" => Ok(eng.a2a_peers()),
        "a2a-peer-save" => {
            let payload = json!({
                "id": arg(&args, "--id").unwrap_or_default(),
                "name": arg(&args, "--name").unwrap_or_default(),
                "url": arg(&args, "--url").unwrap_or_default(),
                "token": arg(&args, "--token").unwrap_or_default(),
            });
            eng.a2a_peer_save(&payload)
        }
        "a2a-peer-delete" => Ok(eng.a2a_peer_delete(&arg(&args, "--id").unwrap_or_default())),
        "a2a-delegate" => eng.a2a_delegate(
            &arg(&args, "--id").unwrap_or_default(),
            &arg(&args, "--peer-id").unwrap_or_default(),
        ),
        "a2a-sync" => eng.a2a_sync(&arg(&args, "--id").unwrap_or_default()),
        "a2a-serve" => {
            flowlens_codex_lib::a2a::sync(eng.db.clone());
            match flowlens_codex_lib::a2a::listening_port() {
                Some(p) => {
                    eprintln!("A2A listening on 127.0.0.1:{p}");
                    loop {
                        std::thread::sleep(Duration::from_secs(3600));
                    }
                }
                None => Err("A2A 未启动：需要 a2a_enabled=1 且 a2a_token 非空、端口可用".to_string()),
            }
        }
        "embed-reindex" => Ok(eng.reindex_embeddings()),
        "autostart" => {
            let on = arg(&args, "--on").unwrap_or_default();
            if on.is_empty() {
                Ok(eng.autostart_status())
            } else {
                eng.set_autostart(on == "1" || on == "true" || on == "on")
            }
        }
        "settings-set" => {
            let mut p = json!({});
            for (flag, key) in [
                ("--data-dir", "data_dir"),
                ("--codex-bin", "codex_bin"),
                ("--codex-args", "codex_args"),
                ("--wip-global", "wip_global"),
                ("--wip-per-project", "wip_per_project"),
                ("--webhook-url", "webhook_url"),
                ("--readonly-board", "readonly_board"),
                ("--readonly-port", "readonly_port"),
                ("--readonly-token", "readonly_token"),
            ] {
                if let Some(v) = arg(&args, flag) {
                    p[key] = json!(v);
                }
            }
            eng.update_settings(&p)
        }
        "open-path" => eng.open_path(&arg(&args, "--kind").unwrap_or_default()),
        "conv-add" => eng.create_conversation(&json!({
            "project_id": arg(&args, "--project").unwrap_or_default(),
            "title": arg(&args, "--title").unwrap_or_default(),
        })),
        "conv-list" => Ok(eng.conversations(arg(&args, "--project").as_deref())),
        "conv-delete" => eng
            .delete_conversation(&arg(&args, "--id").unwrap_or_default())
            .map(|_| json!({"ok": true})),
        "chat-list" => Ok(eng.chat_messages(&arg(&args, "--conv").unwrap_or_default())),
        "chat-add" => eng.chat_seed(&json!({
            "conversation_id": arg(&args, "--conv").unwrap_or_default(),
            "role": arg(&args, "--role").unwrap_or_else(|| "user".into()),
            "content": arg(&args, "--content").unwrap_or_default(),
            "tasks": arg(&args, "--tasks").unwrap_or_default(),
        })),
        "chat-send" => eng.send_chat(&json!({
            "conversation_id": arg(&args, "--conv").unwrap_or_default(),
            "text": arg(&args, "--text").unwrap_or_default(),
        })),
        _ => {
            println!("用法：flc-cli <bootstrap|project-add|project-list|project-update|project-delete|roles|task-add|task-list|task|dispatch|run|run-auto|wait|interrupt|approve|approvals|review|cancel|memory-add|memories|import-memories|memory-status|handoff-memory|activity|audit|auto-dispatch|runs|settings|settings-set|open-path|conv-add|conv-list|conv-delete|chat-list|chat-add|chat-send|schedule-list|schedule-upsert|schedule-delete|ack|export-report|restore-status|schedule-restore|requirement-list|requirement-upsert|requirement-delete|milestone-list|milestone-upsert|milestone-delete|accept-ready> [参数]");
            return;
        }
    };
    match r {
        Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()),
        Err(e) => {
            eprintln!("错误: {e}");
            std::process::exit(2);
        }
    }
}
