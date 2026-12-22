#!/usr/bin/env node
// FlowLens Codex · 界面自检（headless Chrome + 真实 Rust 引擎后端）
//
// 做法：把 dist/ 用本地 HTTP 伺服起来，注入 window.__TAURI__ 替身；替身的每个
// invoke 都在 Node 里起一次 flc-cli（同一个 Engine、同一个 SQLite），所以界面看到
// 的数据 100% 来自真实后端，命令名 / 入参 / 返回结构对不上就会直接报错。
//
// 用法：
//   node e2e/uicheck.mjs
//   node e2e/uicheck.mjs [--data <数据目录>] [--out <截图目录>] [--seed] [--repo <git 仓库>]
// 无参数（或仅指定 --out）时自动在临时数据目录创建 git 夹具仓库并播种，不写入项目仓库。
// 退出码 0 = 全部页面渲染通过、无控制台报错；非 0 = 有失败（打印明细）。

import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath } from 'node:url';
import { spawnSync, execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';

const here = path.dirname(fileURLToPath(import.meta.url));
const appDir = path.resolve(here, '..');
const require = createRequire(import.meta.url);

// ---------- 参数 ----------
const argv = process.argv.slice(2);
const flag = (n) => argv.includes(n);
const val = (n, d) => { const i = argv.indexOf(n); return i >= 0 && argv[i + 1] ? argv[i + 1] : d; };
const DATA = path.resolve(val('--data', path.join(os.tmpdir(), 'flc-uicheck-' + Date.now())));
const OUT = path.resolve(val('--out', path.join(DATA, 'shots')));
let REPO = val('--repo', '');
let SEED = flag('--seed');
const AUTO_SEED = !SEED && !flag('--data') && !flag('--repo');

// ---------- 找 playwright ----------
const PW_CANDIDATES = [
  process.env.FLC_PW,
  '/Users/henry.liao/.hermes/hermes-agent/node_modules/playwright',
  '/Users/henry.liao/.hermes/hermes-agent/node_modules/.pnpm/playwright@1.65.0/node_modules/playwright',
  'playwright',
].filter(Boolean);
let pw = null;
for (const c of PW_CANDIDATES) {
  try { pw = require(c); break; } catch { /* 继续找 */ }
}
if (!pw) { console.error('找不到 playwright 模块，可用 FLC_PW 指定'); process.exit(2); }

// ---------- 找 flc-cli ----------
const cliCandidates = [
  process.env.FLC_CLI,
  path.join(appDir, 'src-tauri/target/release/flc-cli'),
  path.join(appDir, 'src-tauri/target/debug/flc-cli'),
].filter(Boolean);
const CLI = cliCandidates.find((p) => fs.existsSync(p));
if (!CLI) { console.error('找不到 flc-cli，请先 cargo build --bin flc-cli'); process.exit(2); }

// ---------- 引擎桥 ----------
const env = { ...process.env, FLC_DATA_DIR: DATA };
function cli(args) {
  const r = spawnSync(CLI, args, { env, encoding: 'utf8' });
  if (r.error) throw new Error('flc-cli 启动失败: ' + r.error.message);
  if (r.status !== 0) {
    const msg = (r.stderr || '').trim().replace(/^错误:\s*/, '') || `flc-cli ${args[0]} 退出码 ${r.status}`;
    throw new Error(msg);
  }
  const out = (r.stdout || '').trim();
  return out ? JSON.parse(out) : null;
}
const s = (v) => (v == null ? '' : String(v));
const opt = (flagName, v) => (v === '' || v == null || v === false ? [] : [flagName, s(v)]);

/** Tauri 命令 → flc-cli 子命令 */
function invokeMap(cmd, p = {}) {
  switch (cmd) {
    case 'app_bootstrap': return cli(['bootstrap']);
    case 'run_due_schedules': return cli(['run-schedules']);
    case 'list_schedules': return cli(['schedule-list', ...opt('--project', p.project_id)]);
    case 'list_milestones': return cli(['milestone-list', ...opt('--project', p.project_id)]);
    case 'upsert_milestone': return cli(['milestone-upsert', ...opt('--project', p.project_id), ...opt('--title', p.title), ...opt('--due', p.due_at)]);
    case 'delete_milestone': return cli(['milestone-delete', ...opt('--id', p.id)]);
    case 'list_requirements': return cli(['requirement-list', ...opt('--project', p.project_id)]);
    case 'upsert_requirement': return cli(['requirement-upsert', ...opt('--project', p.project_id), ...opt('--title', p.title)]);
    case 'delete_requirement': return cli(['requirement-delete', ...opt('--id', p.id)]);
    case 'accept_ready_tasks': return cli(['accept-ready', ...opt('--project', p.project_id)]);
    case 'upsert_schedule': return cli(['schedule-upsert', ...opt('--id', p.id), ...opt('--project', p.project_id), ...opt('--kind', p.kind), ...opt('--time', p.time_of_day), ...opt('--name', p.name), ...opt('--goal', p.goal), '--enabled', p.enabled === false ? '0' : '1', '--night', p.night_only ? '1' : '0']);
    case 'delete_schedule': return cli(['schedule-delete', '--id', s(p.id)]);
    case 'restore_status': return cli(['restore-status']);
    case 'ack_alert': return cli(['ack', '--key', s(p.key)]);
    case 'alerts': return cli(['alerts', ...opt('--project', p.project_id)]);
    case 'failure_fingerprints': return cli(['fingerprints', ...opt('--project', p.project_id)]);
    case 'report': return cli(['report', ...opt('--project', p.project_id), ...opt('--days', p.days || 1)]);
    case 'export_report': return cli(['export-report', ...opt('--project', p.project_id), ...opt('--days', p.days || 1)]);
    case 'project_health': return cli(['health', ...opt('--project', p.project_id)]);
    case 'verify_backup': return cli(['verify-backup']);
    case 'decompose_task': return cli(['decompose', '--id', s(p.task_id)]);
    case 'apply_split': return cli(['apply-split', '--id', s(p.task_id), '--tasks', JSON.stringify(p.tasks || [])]);
    case 'schedule_restore': return cli(['schedule-restore', '--name', s(p.name)]);
    case 'restart_app': return { ok: true };
    case 'diagnose_task': return cli(['diagnose', '--id', s(p.task_id)]);
    case 'task_diff': return cli(['task-diff', '--id', s(p.task_id)]);
    case 'pre_review': return cli(['pre-review', '--id', s(p.task_id)]);
    case 'search_all': return cli(['search', '--q', s(p.q)]);
    case 'scan_repo': return cli(['scan-repo', ...opt('--project', p.project_id)]);
    case 'merge_similar_candidates': return cli(['merge-memories', ...opt('--project', p.project_id)]);
    case 'list_projects': return cli(['project-list']);
    case 'create_project': return cli(['project-add', ...opt('--name', p.name), ...opt('--repo', p.repo_path), ...opt('--desc', p.description), ...opt('--build', p.build_cmd), ...opt('--test', p.test_cmd), ...opt('--conv', p.conventions_md), ...opt('--branch', p.default_branch)]);
    case 'update_project': return cli(['project-update', '--id', s(p.id), ...opt('--name', p.name), ...opt('--repo', p.repo_path), ...opt('--desc', p.description), ...opt('--build', p.build_cmd), ...opt('--test', p.test_cmd), ...opt('--conv', p.conventions_md), ...opt('--branch', p.default_branch)]);
    case 'delete_project': return cli(['project-delete', '--id', s(p.id)]);
    case 'list_roles': return cli(['roles']);
    case 'list_tasks': return cli(['task-list', ...opt('--project', p.project_id)]);
    case 'create_task': return cli(['task-add', ...opt('--project', p.project_id), ...opt('--title', p.title), ...opt('--spec', p.spec_md), ...opt('--acceptance', (p.acceptance || []).join('|')), ...opt('--role', p.role_id), ...opt('--verify', p.verify_cmd), ...opt('--parent', p.parent_id), ...opt('--status', p.status || 'todo')]);
    case 'task_detail': return cli(['task', '--id', s(p.task_id)]);
    case 'dispatch_task': return cli(['dispatch', '--id', s(p.task_id)]);
    case 'interrupt_run': return cli(['interrupt', '--run', s(p.run_id)]);
    case 'review_task': return cli(['review', '--id', s(p.task_id), ...(p.pass ? ['--pass'] : []), ...opt('--note', p.note), ...(p.force ? ['--force'] : [])]);
    case 'cancel_task': return cli(['cancel', '--id', s(p.task_id)]);
    case 'reopen_task': return cli(['reopen', '--id', s(p.task_id)]);
    case 'archive_task': return cli(['task-archive', '--id', s(p.task_id)]);
    case 'unarchive_task': return cli(['task-unarchive', '--id', s(p.task_id)]);
    case 'update_task': return cli(['task-update', '--id', s(p.id), ...opt('--title', p.title), ...opt('--spec', p.spec_md), ...opt('--verify', p.verify_cmd), ...opt('--acceptance', (p.acceptance || []).join('|')), ...opt('--role', p.role_id)]);
    case 'delete_task': return cli(['task-delete', '--id', s(p.task_id)]);
    case 'backup_db': return cli(['backup-db']);
    case 'export_task_md': return cli(['export-task', '--id', s(p.task_id)]);
    case 'set_auto_approve_rules': return cli(['auto-approve-rules', '--rules', String(p.rules || '')]);
    case 'list_templates': return cli(['template-list']);
    case 'add_template': return cli(['template-add', ...opt('--name', p.name), ...opt('--title', p.title), ...opt('--role', p.role_id), ...opt('--spec', p.spec_md), ...opt('--verify', p.verify_cmd), ...opt('--acceptance', (p.acceptance || []).join('|'))]);
    case 'delete_template': return cli(['template-delete', '--id', s(p.id)]);
    case 'save_task_as_template': return cli(['template-from-task', '--task', s(p.task_id), ...opt('--name', p.name)]);
    case 'approve_approval': return cli(['approve', '--approval', s(p.approval_id), '--decision', s(p.decision || 'accept')]);
    case 'list_approvals': return cli(['approvals', ...(p.pending_only ? ['--pending'] : [])]);
    case 'list_memories': return cli(['memories', ...opt('--project', p.project_id)]);
    case 'import_memories_md': return cli(['import-memories', '--path', s(p.path)]);
    case 'add_memory': return cli(['memory-add', ...opt('--scope', p.scope || 'project'), ...opt('--project', p.scope_id), ...opt('--kind', p.kind), ...opt('--title', p.title), ...opt('--content', p.content), ...opt('--status', p.status || 'candidate'), ...opt('--source-run', p.source_run_id)]);
    case 'set_memory_status': return cli(['memory-status', '--id', s(p.id), '--status', s(p.status)]);
    case 'recent_activity': return cli(['activity', '--limit', s(p.limit || 50)]);
    case 'set_auto_dispatch': return cli(['auto-dispatch', '--on', p.on ? '1' : '0']);
    case 'save_handoff_memory': return cli(['handoff-memory', ...opt('--task', p.task_id), ...opt('--kind', p.kind), ...opt('--title', p.title), ...opt('--content', p.content)]);
    case 'audit_log': return cli(['activity', '--limit', s(p.limit || 60)]);
    case 'settings_info': return cli(['settings']);
    case 'update_settings': return cli(['settings-set', ...opt('--data-dir', p.data_dir), ...opt('--codex-bin', p.codex_bin), ...opt('--codex-args', p.codex_args)]);
    case 'open_path': return cli(['open-path', '--kind', s(p.kind || 'data')]);
    case 'notify': return { ok: true };
    case 'task_events': return cli(['task-events', '--id', s(p.task_id), ...opt('--before', p.before_id), ...opt('--limit', p.limit || 300)]);
    case 'list_conversations': return cli(['conv-list', ...opt('--project', p.project_id)]);
    case 'create_conversation': return cli(['conv-add', ...opt('--project', p.project_id), ...opt('--title', p.title)]);
    case 'delete_conversation': return cli(['conv-delete', '--id', s(p.id)]);
    case 'chat_messages': return cli(['chat-list', '--conv', s(p.conversation_id)]);
    case 'send_chat': return cli(['chat-send', '--conv', s(p.conversation_id), '--text', s(p.text)]);
    default: throw new Error(`uicheck：界面调用了未映射的后端命令 ${cmd}`);
  }
}

// ---------- 造数据 ----------
let SEEDED_PROJECT = null;
async function seed() {
  if (!REPO) { console.error('--seed 需要同时给 --repo <git 仓库路径>'); process.exit(2); }
  const existing = cli(['project-list']).find((x) => x.repo_path === REPO);
  const prj = existing || cli(['project-add', '--name', '云枢控制台', '--repo', REPO,
    '--desc', 'FlowLens Codex 界面自检项目', '--build', 'cargo build --release', '--test', 'cargo test',
    '--conv', '所有改动都在独立 worktree 中进行；提交信息用中文。']);
  const P = prj.id;
  SEEDED_PROJECT = P;
  const have = new Set(cli(['task-list', '--project', P]).map((t) => t.title));
  const tid = (title) => (cli(['task-list', '--project', P]).find((t) => t.title === title) || {}).id;
  const add = (args, title) => (have.has(title) ? tid(title) : cli(['task-add', '--project', P, ...args, '--title', title]).id);

  const t1 = add(['--status', 'ready', '--spec', '点击「运行中」卡片跳到任务看板并过滤为运行中。', '--acceptance', '卡片可点击|跳转后筛选生效', '--role', 'role-dev', '--verify', 'grep -q "status=all" src/pages/Home.tsx'], '把首页统计卡改成可点击跳转');
  add(['--status', 'todo', '--parent', t1, '--spec', '把卡片抽成独立组件，加单元测试。', '--acceptance', '组件独立文件|有单测', '--role', 'role-dev'], '拆分任务看板卡片组件');
  add(['--status', 'todo', '--spec', '检查路由守卫和接口鉴权是否一致。', '--acceptance', '输出评审结论|列出必须先修的缺陷', '--role', 'role-architect'], '评审登录态与权限模型');
  add(['--status', 'ready', '--spec', '跑 nightly 回归，把失败用例按模块归类。', '--acceptance', '失败清单按模块分组|附日志链接', '--role', 'role-qa'], '重跑全量回归并汇总失败单');
  add(['--status', 'todo', '--spec', '整理发布前必须确认的 12 项，附负责人。', '--acceptance', '12 项条目|每项有负责人', '--role', 'role-product'], '整理上线检查清单');
  // 记忆：候选、已生效各来点（按标题去重）
  const mems = new Set(cli(['memories', '--project', P]).map((m) => m.title));
  const mem = (args, title) => (mems.has(title) ? null : cli(['memory-add', '--project', P, ...args, '--title', title]));
  mem(['--kind', 'pitfall', '--content', 'preflight 发现主工作区有未提交改动就会拒绝派发，先 commit 再派卡。'], '派发前必须检查主工作区干净');
  mem(['--kind', 'fact', '--content', 'verify_cmd 由引擎在运行结束后执行，退出码 0 记 ok=true。'], '验证命令使用 grep -q，退出码即结果');
  mem(['--kind', 'convention', '--content', 'commit 正文写「改了什么 + 为什么」，一行标题不超过 50 字。', '--status', 'active'], '提交信息统一中文，说明改了什么与为何');
  mem(['--kind', 'decision', '--content', 'WIP_LIMIT=1，工作区共享时提高并发会互踩。', '--status', 'active'], '默认单项目并发 1，不靠提高并发提速');
  // 导入用的样例 md（记忆/规约文件）
  try {
    const fsp = await import('node:fs');
    fsp.writeFileSync(path.join(DATA, 'seed-memory.md'), '# 老项目规矩\n\n## 一、安全红线\n\n- 只允许访问 ~/.hermes 和 /opt\n- 越界先要授权，别自己翻目录\n\n## 二、发布口径\n\n- 生产部署必须人工确认，不许自动部署\n- 发布前先跑一遍全量测试\n\n## 短段\n\n太短\n');
  } catch {}

  // 待审批：挂一条等待审批的运行 + 一条 pending 审批（owner_pid 用本进程，避免被 bootstrap 当作孤儿回收）
  try {
    const { DatabaseSync } = await import('node:sqlite');
    const db = new DatabaseSync(path.join(DATA, 'flowlens-codex.db'));
    if (!db.prepare('SELECT id FROM task_runs WHERE id=?').get('run_uicheck_appr')) {
      const tAppr = tid('评审登录态与权限模型');
      const ts = Math.floor(Date.now() / 1000);
      db.prepare("INSERT INTO task_runs (id,task_id,attempt,engine,status,started_at,owner_pid) VALUES (?,?,1,'app-server','waiting_approval',?,?)").run('run_uicheck_appr', tAppr, ts, process.pid);
      db.prepare("INSERT INTO approvals (id,task_id,run_id,rpc_id,kind,request_json,risk,status,created_at) VALUES (?,?,?,?,?,?,?,?,?)").run('apr_uicheck_1', tAppr, 'run_uicheck_appr', 1, 'command', JSON.stringify({ command: 'cargo test --workspace' }), 'mid', 'pending', ts);
    }
    db.close();
  } catch (e) {
    console.log('seed approval skipped:', e.message);
  }
  console.log(`seeded project=${P}`);
}

// ---------- 静态服务 ----------
const DIST = path.join(appDir, 'dist');
const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.json': 'application/json', '.png': 'image/png' };
const server = http.createServer((req, res) => {
  let p = decodeURIComponent(req.url.split('?')[0]);
  if (p === '/' || p === '') p = '/index.html';
  if (p === '/favicon.ico') { res.writeHead(204); res.end(); return; }
  const file = path.join(DIST, path.normalize(p).replace(/^(\.\.[/\\])+/, ''));
  if (!file.startsWith(DIST) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
    res.writeHead(404); res.end('not found'); return;
  }
  res.writeHead(200, { 'content-type': MIME[path.extname(file)] || 'application/octet-stream' });
  fs.createReadStream(file).pipe(res);
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const BASE = `http://127.0.0.1:${server.address().port}/`;

// ---------- 启动浏览器 ----------
fs.mkdirSync(OUT, { recursive: true });
fs.mkdirSync(DATA, { recursive: true });
if (AUTO_SEED) {
  REPO = path.join(DATA, 'fixture-repo');
  fs.mkdirSync(REPO, { recursive: true });
  const git = (args) => execFileSync('git', ['-C', REPO, ...args], { stdio: 'ignore' });
  git(['init', '-q', '-b', 'main']);
  git(['config', 'user.name', 'FlowLens E2E']);
  git(['config', 'user.email', 'e2e@localhost']);
  fs.writeFileSync(path.join(REPO, 'README.md'), '# FlowLens uicheck fixture\n');
  git(['add', 'README.md']);
  git(['commit', '-q', '-m', '初始化自检仓库']);
  SEED = true;
}
if (SEED) await seed();

const browser = await pw.chromium.launch({ channel: 'chrome', headless: true });
const page = await browser.newPage({ viewport: { width: 1480, height: 940 }, deviceScaleFactor: 2 });
const errors = [];
page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
page.on('pageerror', (e) => errors.push('pageerror: ' + e.message));
// Tauri 替身：不落盘、不监听端口，只把 invoke 转给上面那套真实引擎桥
await page.exposeFunction('__flcInvoke', (cmd, payload) => {
  try { return { ok: true, data: invokeMap(cmd, payload || {}) }; }
  catch (e) { return { ok: false, error: e.message || String(e) }; }
});
await page.addInitScript(() => {
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        const r = await window.__flcInvoke(cmd, (args && args.payload) || {});
        if (!r.ok) throw new Error(r.error);
        return r.data;
      },
    },
    event: { listen: async () => () => {} },
  };
});

const shots = [];
const auditLines = [];
async function shot(name) {
  const f = path.join(OUT, `${name}.png`);
  await page.screenshot({ path: f });
  shots.push(name);
  // 布局体检：页面不横向溢出、没有宽度/高度为 0 却带文字的节点、CSS 真的加载了
  const a = await page.evaluate(() => {
    const de = document.documentElement;
    const bad = [];
    for (const el of document.querySelectorAll('body *')) {
      const cs = getComputedStyle(el);
      if (cs.display === 'none' || cs.visibility === 'hidden' || cs.opacity === '0') continue;
      const r = el.getBoundingClientRect();
      const own = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
      if (['OPTION', 'OPTGROUP', 'BR'].includes(el.tagName)) continue;
      if (own && (r.width < 2 || r.height < 2)) bad.push(el.tagName + '.' + (el.className || '').toString().slice(0, 30));
      // 文字超出所在盒子且不可滚动（OPTION 是原生下拉项，跳过）
      if (own && el.scrollWidth > el.clientWidth + 4 && !['auto', 'scroll'].includes(cs.overflowX) && cs.textOverflow !== 'ellipsis' && cs.whiteSpace !== 'nowrap') {
        bad.push('溢出 ' + el.tagName + '.' + (el.className || '').toString().slice(0, 30) + ' [' + el.textContent.trim().slice(0, 24) + ']');
      }
    }
    return {
      overflowX: de.scrollWidth - window.innerWidth,
      bg: getComputedStyle(de).backgroundColor + ' · ' + de.getAttribute('data-theme'),
      font: getComputedStyle(document.body).fontFamily.slice(0, 40),
      bad: bad.slice(0, 6),
      nodes: document.querySelectorAll('body *').length,
    };
  });
  auditLines.push(`${name}: 横向溢出 ${a.overflowX}px · 节点 ${a.nodes} · 底色 ${a.bg} · 异常 ${a.bad.length ? a.bad.join(' | ') : '无'}`);
  if (a.overflowX > 2 || a.bad.length) layoutIssues.push(auditLines[auditLines.length - 1]);
  return f;
}
const layoutIssues = [];
async function waitText(t, ms = 8000) {
  await page.waitForFunction((txt) => document.body.innerText.includes(txt), t, { timeout: ms });
}
async function gotoPage(p) {
  await page.click(`[data-act="nav"][data-page="${p}"]`);
  await page.waitForTimeout(700);
}

let failed = false;
const report = [];
try {
  await page.goto(BASE, { waitUntil: 'domcontentloaded' });
  await page.waitForSelector('#nav .nav-item', { timeout: 15000 });
  await page.waitForTimeout(900);

  // 1) 指挥中心
  await waitText('指挥中心');
  await shot('01-overview');

  // 1b) 审批提醒卡：有待审批就挂在右上角，可直接拍板
  if (await page.locator('.appr-alert').count()) {
    const alertText = await page.locator('.appr-alert').innerText();
    if (!/需要你审批/.test(alertText) || !/评审登录态与权限模型/.test(alertText)) throw new Error('审批提醒卡内容不对：' + alertText.slice(0, 80));
    await shot('01b-approval-alert');
    // 点「去审批页」应直接跳到审批页，待审批那一条在列表里
    await page.locator('.appr-alert [data-act="goto-approvals"]').click();
    await waitText('审批');
    await page.waitForTimeout(500);
    const listText = await page.locator('#main').innerText();
    if (!/评审登录态与权限模型/.test(listText)) throw new Error('跳转审批页后看不到待审批条目');
    report.push('审批提醒卡 + 跳转审批页 ✓');
    await gotoPage('overview');
    await waitText('指挥中心');
    await page.waitForTimeout(700);
  } else {
    throw new Error('审批提醒卡：有 pending 审批但界面上没出现');
  }
  report.push('指挥中心 ✓');

  // 精修体检：胶囊导航不裁切不重叠、浮雕阴影生效、环形图/柱状图有数据、时钟在走、主题按钮在
  const polish = await page.evaluate(() => {
    const out = {};
    const nav = document.getElementById('nav');
    out.navCut = nav ? nav.scrollWidth - nav.clientWidth : -1;
    const brand = document.querySelector('.brand')?.getBoundingClientRect();
    const navR = nav?.getBoundingClientRect();
    const tr = document.getElementById('topRight')?.getBoundingClientRect();
    const side = document.querySelector('.side')?.getBoundingClientRect();
    out.navVcut = nav ? nav.scrollHeight - nav.clientHeight : -1;
    out.titleOverlap = !!(brand && navR && tr && side && (brand.bottom > navR.top + 1 || navR.bottom > tr.top + 1 || brand.right > side.right + 1 || navR.right > side.right + 1));
    const glass = document.querySelector('.glass');
    out.shadow = glass ? getComputedStyle(glass).boxShadow !== 'none' : false;
    out.stats = document.querySelectorAll('.stats .stat').length;
    out.dseg = document.querySelectorAll('.donut-svg .dseg').length;
    out.wbars = document.querySelectorAll('.wbars .wbar').length;
    out.clock = (document.getElementById('heroTime')?.textContent || '').trim().length === 5;
    out.themeBtn = !!document.querySelector('[data-act="theme"]');
    out.pagination = nav ? nav.querySelectorAll('.nav-item').length : 0;
    return out;
  });
  if (polish.navCut > 2 || polish.navVcut > 2 || polish.titleOverlap || !polish.shadow || polish.stats !== 5 || polish.wbars !== 7 || !polish.clock || !polish.themeBtn || polish.pagination !== 10) {
    failed = true;
    report.push('精修体检 × ' + JSON.stringify(polish));
  } else {
    report.push(`精修体检 ✓（侧边栏 10 项不裁切/不重叠 · 浮雕生效 · 环形段 ${polish.dseg} · 柱 ${polish.wbars} · 时钟在走）`);
  }

  // 闪烁回归：静置 7 秒（≥3 个 2.2s 刷新周期），#main 不应被整块重建
  const churn = await page.evaluate(async () => {
    const el = document.getElementById('main');
    const first = el.firstElementChild;
    let n = 0;
    const mo = new MutationObserver((ms) => {
      for (const m of ms) if (m.type === 'childList' && m.target === el) n++;
    });
    mo.observe(el, { childList: true });
    await new Promise((r) => setTimeout(r, 7000));
    mo.disconnect();
    return { n, same: el.firstElementChild === first };
  });
  if (churn.n > 0 || !churn.same) {
    failed = true;
    report.push(`整页反复重建（闪烁）：7 秒内 ${churn.n} 次`);
  } else {
    report.push('静置 7s 无整页重建 ✓（不闪烁）');
  }

  // 2) 项目管理
  await gotoPage('projects');
  await waitText('项目管理');
  await page.waitForSelector('.pcard', { timeout: 8000 });
  const pcards = await page.locator('.pcard').count();
  await shot('01b-projects');
  report.push(`项目管理 ✓（${pcards} 个项目卡）`);
  const pcheck = await page.evaluate(() => ({
    pcard: document.querySelectorAll('.pcard').length,
    thumb: document.querySelectorAll('.pcard .pthumb svg.part').length,
    strip: document.querySelectorAll('.stats .stat').length,
  }));
  if (pcheck.pcard < 1 || pcheck.thumb !== pcheck.pcard || pcheck.strip !== 4) {
    failed = true;
    report.push('项目卡体检 × ' + JSON.stringify(pcheck));
  } else {
    report.push(`项目卡体检 ✓（${pcheck.pcard} 张渐变封面 + 4 格统计条）`);
  }
  const pvisual = await page.evaluate(() => {
    const th = document.querySelector('.pcard .pthumb');
    const cs = th ? getComputedStyle(th) : null;
    const bar = document.querySelector('.pcard .pbar i');
    const sec = document.querySelector('.page-sub');
    const bg = getComputedStyle(document.documentElement).backgroundColor;
    return {
      thumbBg: cs ? cs.backgroundImage.slice(0, 28) : '',
      thumbRadius: cs ? cs.borderTopLeftRadius : '',
      thumbStroke: th ? getComputedStyle(th.querySelector('svg.part')).stroke : '',
      barW: bar ? bar.getBoundingClientRect().width : -1,
      secColor: sec ? getComputedStyle(sec).color : '',
      bg,
    };
  });
  if (!pvisual.thumbBg.includes('gradient') || pvisual.thumbStroke === 'none' || pvisual.barW < 0) {
    failed = true;
    report.push('项目卡视觉 × ' + JSON.stringify(pvisual));
  } else {
    report.push(`项目卡视觉 ✓（封面渐变 ${pvisual.thumbBg}… · 线稿 stroke=${pvisual.thumbStroke} · 进度条宽 ${Math.round(pvisual.barW)}px）`);
  }
  // 编辑弹窗：打开 + 保存（改描述再加回原值），验证 update_project 走通
  const ep = page.locator('[data-act="edit-project"]').first();
  if (await ep.count()) {
    await ep.click();
    await page.waitForTimeout(400);
    await shot('01b-project-edit');
    const descInp = page.locator('form[data-form="project"] [name="description"]');
    const orig = await descInp.inputValue();
    await descInp.fill(orig || 'uicheck 描述');
    await page.locator('form[data-form="project"] button[type="submit"]').click();
    await page.waitForTimeout(700);
    await descInp.waitFor({ state: 'detached', timeout: 4000 }).catch(() => {});
    // 恢复原描述
    await ep.click();
    await page.waitForTimeout(350);
    await descInp.fill(orig);
    await page.locator('form[data-form="project"] button[type="submit"]').click();
    await page.waitForTimeout(600);
    report.push('项目编辑保存 ✓');
  }

  // 3) 任务看板
  await gotoPage('board');
  await waitText('任务看板');
  await page.waitForSelector('.tcard', { timeout: 8000 });
  const cards = await page.locator('.tcard').count();
  await shot('02-board');
  report.push(`任务看板 ✓（${cards} 张卡）`);

  // 3) 任务抽屉：概览 + 交接包 + 运行 + 事件
  await page.locator('.tcard').first().click();
  await page.waitForTimeout(800);
  await shot('03-drawer-overview');
  for (const tab of ['handoff', 'runs', 'events']) {
    const el = page.locator(`[data-act="drawer-tab"][data-tab="${tab}"]`);
    if (await el.count()) {
      await el.first().click();
      await page.waitForTimeout(500);
      await shot(`03-drawer-${tab}`);
    }
  }
  // 取消任务：应用内确认框 → 确认后状态变 cancelled
  const cancelBtn = page.locator('.drawer [data-act="cancel-task"]').first();
  if (await cancelBtn.count()) {
    const cancelId = await cancelBtn.getAttribute('data-id');
    await cancelBtn.click();
    await page.waitForSelector('[data-act="confirm-yes"]', { timeout: 3000 });
    await shot('03-cancel-confirm');
    await page.locator('[data-act="confirm-yes"]').click();
    await page.waitForTimeout(900);
    const after = cli(['task', '--id', cancelId]);
    if (after.task?.status !== 'cancelled') throw new Error(`取消任务没生效，当前状态 ${after.task?.status}`);
    report.push('取消任务确认框 ✓');
    // 取消的任务不进「已完成」，而是待办/已取消分列，并且能重新派发
    await page.keyboard.press('Escape');
    await page.waitForTimeout(300);
    await gotoPage('board');
    await waitText('已取消');
    await page.waitForTimeout(600);
    const inDone = await page.locator('.col-done .tcard').filter({ hasText: after.task.title }).count();
    if (inDone) throw new Error('已取消的任务不该出现在「已完成」列');
    const inCancel = page.locator('.col-cancelled .tcard').filter({ hasText: after.task.title });
    if (!(await inCancel.count())) throw new Error('已取消的任务没有出现在「已取消」列');
    await shot('03-board-cancelled');
    report.push('已取消独立一列 ✓');
    // 已取消的任务可以移回待办
    const reopenBtn = inCancel.first().locator('[data-act="reopen-task"]');
    if (!(await reopenBtn.count())) throw new Error('已取消的任务没有「移回待办」按钮');
    await reopenBtn.click();
    await page.waitForTimeout(900);
    const afterReopen = cli(['task', '--id', cancelId]);
    if (afterReopen.task?.status !== 'todo') throw new Error(`移回待办没生效，当前状态 ${afterReopen.task?.status}`);
    const inTodo = page.locator('.col-todo .tcard').filter({ hasText: after.task.title });
    if (!(await inTodo.count())) throw new Error('移回待办后没有出现在待办列');
    const inCancel2 = await page.locator('.col-cancelled .tcard').filter({ hasText: after.task.title }).count();
    if (inCancel2) throw new Error('移回待办后仍在已取消列');
    await shot('03-board-reopened');
    report.push('已取消任务移回待办 ✓');
    // 已归档泳道：取消 → 归档 → 卡片进「已归档」列 → 取消归档回到原列
    if (!(await page.locator('.col-archived').count())) throw new Error('看板缺少「已归档」泳道');
    if (!/已归档/.test(await page.locator('.col-archived .col-head').innerText())) throw new Error('「已归档」泳道标题不对');
    cli(['cancel', '--id', cancelId]);
    await gotoPage('board');
    await waitText('已取消');
    await page.waitForTimeout(600);
    const archBtn = page.locator(`.col-cancelled .tcard[data-id="${cancelId}"] [data-act="archive-task"]`);
    if (!(await archBtn.count())) throw new Error('已取消的任务没有「归档」按钮');
    await archBtn.click();
    await page.waitForTimeout(900);
    const afterArch = cli(['task', '--id', cancelId]);
    if (!afterArch.task?.archived_at) throw new Error('归档没生效');
    if (!(await page.locator(`.col-archived .tcard[data-id="${cancelId}"]`).count())) throw new Error('归档后卡片没进「已归档」泳道');
    if (await page.locator(`.col-cancelled .tcard[data-id="${cancelId}"]`).count()) throw new Error('归档后卡片仍在「已取消」泳道');
    await shot('03-board-archived');
    report.push('已归档泳道 ✓');
    const unarchBtn = page.locator(`.col-archived .tcard[data-id="${cancelId}"] [data-act="unarchive-task"]`);
    if (!(await unarchBtn.count())) throw new Error('已归档卡片没有「取消归档」按钮');
    await unarchBtn.click();
    await page.waitForTimeout(900);
    const afterUnarch = cli(['task', '--id', cancelId]);
    if (afterUnarch.task?.archived_at) throw new Error('取消归档没生效');
    if (!(await page.locator(`.col-cancelled .tcard[data-id="${cancelId}"]`).count())) throw new Error('取消归档后卡片没回到「已取消」泳道');
    report.push('取消归档 ✓');
    // 复原：移回待办，不影响后续步骤
    cli(['reopen', '--id', cancelId]);
    await gotoPage('board');
    await page.waitForTimeout(500);
    // 看板搜索框：按简报关键字筛卡，标题/简报里命中的才留
    const searchEl = page.locator('#boardSearch');
    if (!(await searchEl.count())) throw new Error('看板缺少搜索框');
    await searchEl.fill('权限模型');
    await page.waitForTimeout(600);
    const hit = page.locator('.tcard');
    if ((await hit.count()) !== 1 || !/评审登录态与权限模型/.test(await hit.first().innerText())) {
      throw new Error('看板搜索筛选结果不对，命中 ' + (await hit.count()) + ' 张');
    }
    await shot('03-board-search');
    await searchEl.fill('');
    await page.waitForTimeout(500);
    report.push('看板搜索 ✓');
    // 编辑任务：抽屉里点编辑 → 改标题 → 保存后库里与卡片上都生效
    await page.locator('.col-todo .tcard').filter({ hasText: after.task.title }).first().click();
    await page.waitForTimeout(700);
    const editBtn = page.locator('.drawer [data-act="edit-task"]');
    if (!(await editBtn.count())) throw new Error('抽屉里没有编辑按钮');
    await editBtn.first().click();
    await page.waitForSelector('form[data-form="task"] input[name="title"]', { timeout: 3000 });
    const newTitle = after.task.title + '（已编辑）';
    await page.locator('form[data-form="task"] input[name="title"]').fill(newTitle);
    await page.locator('form[data-form="task"] textarea[name="acceptance"]').fill('改过的验收一\n改过的验收二');
    await shot('03-edit-task-modal');
    await page.locator('form[data-form="task"] button[type="submit"]').click();
    await page.waitForTimeout(900);
    const edited = cli(['task', '--id', cancelId]);
    if (edited.task?.title !== newTitle) throw new Error(`编辑任务没生效，标题还是 ${edited.task?.title}`);
    if ((edited.task?.acceptance || []).length !== 2) throw new Error('编辑验收标准没生效');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(300);
    await gotoPage('board');
    await waitText('任务看板');
    await page.waitForTimeout(500);
    if (!(await page.locator('.tcard').filter({ hasText: '（已编辑）' }).count())) throw new Error('编辑后的标题没出现在看板上');
    await shot('03-board-edited');
    report.push('编辑任务 ✓');
    // 删除任务：抽屉里点删除 → 确认 → 看板消失
    await page.locator('.tcard').filter({ hasText: newTitle }).first().click();
    await page.waitForTimeout(700);
    const delBtn = page.locator('.drawer [data-act="delete-task"]');
    if (!(await delBtn.count())) throw new Error('抽屉里没有删除按钮');
    await delBtn.first().click();
    await page.waitForSelector('[data-act="confirm-yes"]', { timeout: 3000 });
    await page.locator('[data-act="confirm-yes"]').click();
    await page.waitForTimeout(900);
    if (await page.locator('.tcard').filter({ hasText: newTitle }).count()) throw new Error('删除后卡片还在看板上');
    await shot('03-board-deleted');
    report.push('删除任务 ✓');
    // 导出任务 Markdown：抽屉点「导出 .md」→ 文件真的写到数据目录 exports/
    await page.locator('.tcard').first().click();
    await page.waitForTimeout(700);
    const expBtn = page.locator('.drawer [data-act="export-task"]');
    if (!(await expBtn.count())) throw new Error('抽屉里没有导出按钮');
    const taskForExport = await page.locator('.drawer h2').first().innerText();
    await expBtn.first().click();
    await page.waitForTimeout(900);
    const expDir = path.join(DATA, 'exports');
    const expFiles = fs.existsSync(expDir) ? fs.readdirSync(expDir).filter((f) => f.endsWith('.md')) : [];
    if (!expFiles.length) throw new Error('导出 .md 没生成文件');
    const mdText = fs.readFileSync(path.join(expDir, expFiles[0]), 'utf8');
    if (!mdText.startsWith('# ') || !mdText.includes('## 验收标准')) throw new Error('导出内容不完整: ' + mdText.slice(0, 80));
    report.push('导出任务 Markdown ✓ (' + expFiles.length + ' 份)');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(300);
    // 记忆库搜索
    await gotoPage('memory');
    await waitText('记忆库');
    await page.waitForTimeout(500);
    const memSearch = page.locator('#memSearch');
    if (!(await memSearch.count())) throw new Error('记忆库缺少搜索框');
    const memAll = page.locator('.mem').count();
    await memSearch.fill('不存在的关键字xyz');
    await page.waitForTimeout(600);
    if (await page.locator('.mem').count()) throw new Error('记忆搜索没生效，仍显示 ' + (await page.locator('.mem').count()) + ' 条');
    await memSearch.fill('');
    await page.waitForTimeout(500);
    if ((await page.locator('.mem').count()) !== (await memAll)) throw new Error('清空记忆搜索后条数不一致');
    report.push('记忆库搜索 ✓');
    // 设置页备份列表
    await gotoPage('settings');
    await waitText('设置');
    await page.waitForTimeout(500);
    await page.locator('[data-act="backup-db"]').click();
    await page.waitForTimeout(1200);
    if (!(await page.locator('.bk-row').count())) throw new Error('设置页备份列表是空的');
    await shot('08-settings-backups');
    report.push('设置页备份列表 ✓');
    // 审批自动放行规则：保存 → 库里生效 → 危险规则被拒绝；再清空
    const rulesTa = page.locator('textarea[name="auto_approve_rules"]');
    if (!(await rulesTa.count())) throw new Error('设置页缺少自动放行规则输入框');
    await rulesTa.fill('cargo test\npnpm build');
    await page.locator('[data-act="save-auto-approve"]').click();
    await page.waitForTimeout(900);
    let rr = cli(['auto-approve-rules']);
    if ((rr.rules || []).join(',') !== 'cargo test,pnpm build') throw new Error('放行规则没保存: ' + JSON.stringify(rr));
    let dangerErr = false;
    try { cli(['auto-approve-rules', '--rules', 'sudo rm -rf /']); } catch (e) { dangerErr = true; }
    if (!dangerErr) throw new Error('危险规则居然保存成功了');
    await shot('08-settings-auto-approve');
    await rulesTa.fill('');
    await page.locator('[data-act="save-auto-approve"]').click();
    await page.waitForTimeout(900);
    rr = cli(['auto-approve-rules']);
    if ((rr.rules || []).length) throw new Error('清空放行规则失败');
    report.push('审批自动放行规则 ✓');
    // 快捷键：⌘K 跳到看板并聚焦搜索框
    await page.locator('body').click({ position: { x: 5, y: 5 } });
    await page.keyboard.press('Meta+k');
    await page.waitForTimeout(700);
    const focusedId = await page.evaluate(() => document.activeElement && document.activeElement.id);
    if (focusedId !== 'boardSearch') throw new Error('⌘K 没聚焦看板搜索框，当前焦点: ' + focusedId);
    report.push('⌘K 聚焦搜索 ✓');
    // 「重新派发」后端预检放行（cancelled 可派发）由 Rust 侧和 CLI 探针单独验证，这里只点按钮不真的起 codex
  }
  // 关抽屉（点遮罩或 Esc）
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);

  // 4) 审批收件箱
  await gotoPage('approvals');
  await waitText('审批');
  await shot('04-approvals');
  report.push('审批收件箱 ✓');

  // 5) 记忆库
  await gotoPage('memory');
  await waitText('记忆');
  await page.waitForTimeout(500);
  await shot('05-memory');
  const memActive = page.locator('[data-act="mem-filter"][data-f="active"]');
  if (await memActive.count()) { await memActive.first().click(); await page.waitForTimeout(600); await shot('05-memory-active'); }
  // 导入 Markdown：每个标题一条，重复/过短的跳过
  await page.locator('[data-act="import-memory-md"]').click();
  await page.waitForSelector('form[data-form="import-md"] input[name="path"]', { timeout: 3000 });
  await page.locator('form[data-form="import-md"] input[name="path"]').fill(path.join(DATA, 'seed-memory.md'));
  await page.locator('form[data-form="import-md"] button[type="submit"]').click();
  await page.waitForTimeout(1200);
  const memText = await page.locator('#main').innerText();
  if (!/安全红线/.test(memText) || !/发布口径/.test(memText)) throw new Error('导入 Markdown 后记忆库看不到新条目');
  if (/短段/.test(memText)) throw new Error('过短的段落不该被导入');
  await shot('05-memory-imported');
  report.push('导入 Markdown 记忆 ✓');
  report.push('记忆库 ✓');

  // 6) 角色团队
  await gotoPage('roles');
  await waitText('角色');
  await page.waitForTimeout(500);
  await shot('06-roles');
  report.push('角色团队 ✓');

  // 7) 活动审计
  await gotoPage('activity');
  await waitText('活动');
  await page.waitForTimeout(500);
  await shot('07-activity');
  report.push('活动审计 ✓');
  // 7b) 绩效页（空态 + 有数据两种形态）
  await gotoPage('perf');
  await waitText('绩效');
  const pfEmpty = await page.evaluate(() => ({
    hasHead: !!document.querySelector('.page-title'),
    text: (document.getElementById('main')?.innerText || '').includes('还没有运行记录') || !!document.querySelector('.pf-tbl'),
  }));
  if (!pfEmpty.hasHead || !pfEmpty.text) { failed = true; report.push('绩效页 × ' + JSON.stringify(pfEmpty)); }
  else report.push('绩效页 ✓');
  await shot('07b-perf');

  // 8) 需求对话（新对话 + 输入草稿）
  await gotoPage('chat');
  await waitText('需求对话');
  await page.waitForSelector('.chat-wrap', { timeout: 8000 });
  const cn = page.locator('[data-act="chat-new"]').first();
  if (await cn.count()) { await cn.click(); await page.waitForTimeout(900); }
  await page.waitForSelector('#chatInput', { timeout: 8000 });
  await page.fill('#chatInput', 'uicheck 草稿：给项目加一个导出接口');
  await page.waitForTimeout(400);
  await shot('09-chat');
  report.push('需求对话 ✓');
  // 9b) 对话 → 任务提案 → 点「创建任务」真的落库（chat-add 造一条带提案的助手消息）
  if (SEEDED_PROJECT) {
    const conv = cli(['conv-list', '--project', SEEDED_PROJECT])[0];
    if (conv) {
      cli(['chat-add', '--conv', conv.id, '--role', 'assistant', '--content', '我把需求整理成了任务提案，确认后点创建。',
        '--tasks', JSON.stringify([{ title: 'uicheck 对话创建的任务', spec_md: '由需求对话提案创建', acceptance: ['任务出现在看板'], role_id: 'role-dev', verify_cmd: 'echo ok' }])]);
      await page.reload({ waitUntil: 'domcontentloaded' });
      await page.waitForSelector('#nav .nav-item', { timeout: 15000 });
      await page.waitForTimeout(700);
      await gotoPage('chat');
      await page.waitForSelector('[data-act="chat-create"]', { timeout: 8000 });
      await shot('09b-chat-proposal');
      await page.locator('[data-act="chat-create"]').first().click();
      await page.waitForTimeout(1200);
      await shot('09c-chat-created');
      const created = cli(['task-list', '--project', SEEDED_PROJECT]).some((t) => t.title === 'uicheck 对话创建的任务');
      if (!created) { failed = true; report.push('对话提案创建任务失败'); }
      else report.push('对话创建任务 ✓');
    }
  }

  // 9) 设置（数据目录/落盘位置/Codex）
  await gotoPage('settings');
  await waitText('数据目录');
  await page.waitForSelector('form[data-form="settings"]', { timeout: 8000 });
  await page.waitForTimeout(600);
  await shot('10-settings');
  const hasDir = await page.locator('form[data-form="settings"] [name="data_dir"]').count();
  const hasBin = await page.locator('form[data-form="settings"] [name="codex_bin"]').count();
  if (!hasDir || !hasBin) {
    failed = true;
    report.push('设置页字段缺失');
  } else {
    report.push('设置 ✓');
  }
  // 9b) 定时计划（加一条夜间定时项 → 落库 → 删除）
  try {
    await page.locator('#schName').fill('uicheck 每日推进');
    await page.locator('#schTime').fill('00:00');
    await page.locator('#schNight').check();
    await page.locator('[data-act="add-schedule"]').click();
    await page.waitForTimeout(800);
    const schs = cli(['schedule-list', '--project', SEEDED_PROJECT]);
    const hit = schs.find((x) => x.name === 'uicheck 每日推进');
    if (!hit || !hit.night_only || hit.time_of_day !== '00:00') {
      failed = true;
      report.push('定时计划未保存');
    } else {
      report.push('定时计划 ✓');
    }
    await shot('10b-schedules');
    await page.locator('.sch-row [data-act="del-schedule"], [data-act="del-schedule"]').first().click();
    await page.waitForTimeout(700);
    if (cli(['schedule-list', '--project', SEEDED_PROJECT]).some((x) => x.name === 'uicheck 每日推进')) {
      failed = true;
      report.push('定时计划未删除');
    } else {
      report.push('删除定时项 ✓');
    }
  } catch (e) {
    failed = true;
    report.push('定时计划界面异常：' + (e.message || e));
  }
  // 9c) 日报 / 体检 / 备份校验弹窗
  try {
    await page.locator('[data-act="gen-report"][data-days="1"]').first().click();
    await page.waitForSelector('[data-act="export-report"]', { timeout: 6000 });
    await shot('10c-report');
    report.push('日报弹窗 ✓');
    await page.locator('[data-act="close-modal"]').first().click();
    await page.waitForTimeout(300);
    await page.locator('[data-act="project-health"]').first().click();
    await page.waitForSelector('.modal h3:has-text("项目体检")', { timeout: 6000 });
    await shot('10d-health');
    report.push('项目体检弹窗 ✓');
    await page.locator('[data-act="close-modal"]').first().click();
    await page.waitForTimeout(300);
    await page.locator('[data-act="verify-backup"]').first().click();
    await page.waitForSelector('.modal h3:has-text("备份一致性校验")', { timeout: 6000 });
    await shot('10e-verify-backup');
    report.push('备份校验弹窗 ✓');
    await page.locator('[data-act="close-modal"]').first().click();
    await page.waitForTimeout(300);
  } catch (e) {
    failed = true;
    report.push('报告/体检/备份界面异常：' + (e.message || e));
  }

  // 9b) 任务模板：看板 → 模板 → 新建 → 用此新建 → 抽屉存为模板 → 删除
  await gotoPage('board');
  await waitText('任务看板');
  const tplBtn = page.locator('[data-act="templates"]').first();
  if (!(await tplBtn.count())) throw new Error('看板缺少模板按钮');
  await tplBtn.click();
  await page.waitForSelector('.tpl-list', { timeout: 5000 });
  await shot('12-templates');
  await page.locator('[data-act="template-new"]').click();
  await page.waitForSelector('form[data-form="template"]', { timeout: 5000 });
  await page.locator('form[data-form="template"] input[name="name"]').fill('回归自检');
  await page.locator('form[data-form="template"] input[name="title"]').fill('跑全量回归并汇总失败单');
  await page.locator('form[data-form="template"] textarea[name="spec_md"]').fill('跑回归，把失败单列出来');
  await page.locator('form[data-form="template"] textarea[name="acceptance"]').fill('单测全绿\n报告写出');
  await page.locator('form[data-form="template"] input[name="verify_cmd"]').fill('cargo test --lib');
  await page.locator('form[data-form="template"] button[type="submit"]').click();
  await page.waitForSelector('.tpl-row', { timeout: 8000 });
  await page.waitForTimeout(400);
  const tpls = cli(['template-list']);
  const tpl = tpls.find((x) => x.name === '回归自检');
  if (!tpl) throw new Error('模板没保存成功');
  if ((tpl.acceptance || []).length !== 2 || tpl.verify_cmd !== 'cargo test --lib') throw new Error('模板字段没存全: ' + JSON.stringify(tpl));
  await shot('12-templates-filled');
  await page.locator('.tpl-row [data-act="use-template"]').first().click();
  await page.waitForSelector('form[data-form="task"]', { timeout: 5000 });
  await page.waitForTimeout(300);
  const tTitle = await page.locator('form[data-form="task"] input[name="title"]').inputValue();
  const tVerify = await page.locator('form[data-form="task"] input[name="verify_cmd"]').inputValue();
  if (tTitle !== '跑全量回归并汇总失败单' || tVerify !== 'cargo test --lib') throw new Error(`模板预填没生效: ${tTitle} / ${tVerify}`);
  await shot('12-task-from-template');
  await page.locator('form[data-form="task"] button[type="submit"]').click();
  await page.waitForTimeout(900);
  const proj0 = cli(['project-list'])[0];
  const allTasks = cli(['task-list', '--project', proj0.id]);
  const fromTpl = allTasks.find((x) => x.title === '跑全量回归并汇总失败单');
  if (!fromTpl) throw new Error('用模板新建的任务没落库');
  if ((fromTpl.acceptance || []).length !== 2) throw new Error('模板验收没带进新任务');
  report.push('任务模板：新建/预填/建任务 ✓');
  await page.locator('.tcard').filter({ hasText: '跑全量回归并汇总失败单' }).first().click();
  await page.waitForTimeout(700);
  const stBtn = page.locator('.drawer [data-act="task-as-template"]');
  if (!(await stBtn.count())) throw new Error('抽屉里没有存为模板按钮');
  await stBtn.first().click();
  await page.waitForSelector('form[data-form="save-template"]', { timeout: 5000 });
  await page.locator('form[data-form="save-template"] input[name="name"]').fill('抽屉存模板');
  await page.locator('form[data-form="save-template"] button[type="submit"]').click();
  await page.waitForTimeout(800);
  const tpls2 = cli(['template-list']);
  if (!tpls2.find((x) => x.name === '抽屉存模板')) throw new Error('任务存为模板没落库');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);
  await page.locator('[data-act="templates"]').first().click();
  await page.waitForSelector('.tpl-row', { timeout: 5000 });
  await page.locator('.tpl-row').filter({ hasText: '抽屉存模板' }).locator('[data-act="del-template"]').click();
  await page.waitForSelector('[data-act="confirm-yes"]', { timeout: 3000 });
  await page.locator('[data-act="confirm-yes"]').click();
  await page.waitForTimeout(700);
  const tpls3 = cli(['template-list']);
  if (tpls3.find((x) => x.name === '抽屉存模板')) throw new Error('删除模板没生效');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);
  report.push('任务模板：存为模板/删除 ✓');

  // 9c) 总览执行洞察卡
  await gotoPage('overview');
  await page.waitForTimeout(600);
  const insInd = await page.locator('.insight-card .ins-item').count();
  if (insInd !== 4) throw new Error('总览执行洞察卡应为 4 项：' + insInd);
  const statN = await page.locator('.stats .stat').count();
  if (statN !== 5) throw new Error('总览统计卡应为 5 个：' + statN);
  if (!(await page.locator('.stats .stat').filter({ hasText: '累计 tokens' }).count())) throw new Error('统计卡里缺少累计 tokens');
  const gapInfo = await page.evaluate(() => {
    const r = (q) => document.querySelector(q)?.getBoundingClientRect() || null;
    const stack = r('.ov-stack');
    const act = r('.ov-main .act-card');
    const ms = r('.ms-card');
    const hero = r('.ov-hero');
    const ins = r('.ov-main .insight-card');
    const fp = r('.ov-stack .fp-card');
    if (!stack || !act || !ms || !ins || !hero) return { missing: true };
    return {
      msAboveHero: Math.round(hero.top - ms.bottom),
      msBelowHead: Math.round(ms.top - (r('.page-head')?.bottom || 0)),
      msFullWidth: Math.round(Math.abs(ms.width - hero.width)),
      stackVsAct: Math.round(Math.abs(stack.bottom - act.bottom)),
      insGap: Math.round(ins.top - Math.max(stack.bottom, act.bottom)),
      insSpan: Math.round(Math.abs(ins.left - stack.left) + Math.abs(ins.right - (r('.ov-slot')?.right || 0))),
      gap2: Math.round(act.bottom - (fp ? fp.bottom + 16 : stack.bottom)),
    };
  });
  if (gapInfo.missing) throw new Error('指挥中心元素缺失');
  if (gapInfo.msBelowHead < 4) throw new Error('里程碑卡未位于页面顶部：' + gapInfo.msBelowHead + 'px');
  if (gapInfo.msAboveHero < 8) throw new Error('里程碑卡与下方区块间距过小：' + gapInfo.msAboveHero + 'px');
  if (gapInfo.msFullWidth > 2) throw new Error(`里程碑卡未通栏：差 ${gapInfo.msFullWidth}px`);
  if (gapInfo.stackVsAct > 2) throw new Error(`指挥中心对齐偏差 stackVsAct=${gapInfo.stackVsAct}px`);
  if (gapInfo.insSpan > 2) throw new Error(`执行洞察未通栏：差 ${gapInfo.insSpan}px`);
  if (gapInfo.insGap < 12) throw new Error('执行洞察与上方块间距过小：' + gapInfo.insGap + 'px ' + JSON.stringify(gapInfo));
  await shot('12-overview-insights');
  report.push('执行洞察卡 ✓');

  // 9d) 待验收任务点「验收通过」应能真正通过
  const pr0 = cli(['project-list'])[0];
  const rv = cli(['task-add', '--project', pr0.id, '--title', '验收按钮回归探针', '--spec', '点验收通过应进入已完成', '--acceptance', '进入已完成', '--role', 'role-dev', '--status', 'ready']);
  execFileSync('sqlite3', [path.join(DATA, 'flowlens-codex.db'), `update tasks set status='review' where id='${rv.id}';`]);
  await gotoPage('board');
  await page.waitForTimeout(600);
  await page.locator('.tcard').filter({ hasText: '验收按钮回归探针' }).first().click();
  await page.waitForTimeout(700);
  const accBtn = page.locator('.drawer [data-act="accept"]');
  if (!(await accBtn.count())) throw new Error('待验收任务抽屉里没有验收通过按钮');
  await accBtn.first().click();
  await page.waitForTimeout(1200);
  const rvAfter = cli(['task', '--id', rv.id]);
  const rvStatus = (rvAfter.task || rvAfter).status;
  if (rvStatus !== 'done') throw new Error('点验收通过没生效，状态仍是: ' + rvStatus);
  report.push('待验收→验收通过 ✓');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(300);

  // 10) 新建任务弹窗（打开看结构）
  await gotoPage('board');
  const nt = page.locator('[data-act="new-task"]');
  if (await nt.count()) {
    await nt.first().click();
    await page.waitForTimeout(500);
    await shot('08-modal-task');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(300);
  }

  // 11) 双主题：切暗 → 截图 + 体检 → 刷新验证持久化 → 切回亮色
  await gotoPage('overview');
  await page.waitForTimeout(700);
  const lightBg = await page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
  await page.click('[data-act="theme"]');
  await page.waitForTimeout(800);
  const darkState = await page.evaluate(() => ({
    t: document.documentElement.getAttribute('data-theme'),
    stored: localStorage.getItem('flc.theme'),
    ink: getComputedStyle(document.body).color,
    bg: getComputedStyle(document.documentElement).backgroundColor,
  }));
  await shot('11-overview-dark');
  await gotoPage('projects');
  await page.waitForTimeout(600);
  await shot('11b-projects-dark');
  await gotoPage('board');
  await page.waitForTimeout(600);
  await shot('11c-board-dark');
  await gotoPage('chat');
  await page.waitForTimeout(600);
  await shot('11d-chat-dark');
  // 刷新：主题应保持暗色（不闪回亮色）
  await page.reload({ waitUntil: 'domcontentloaded' });
  await page.waitForSelector('#nav .nav-item', { timeout: 15000 });
  await page.waitForTimeout(800);
  const persisted = await page.evaluate(() => document.documentElement.getAttribute('data-theme'));
  if (darkState.t !== 'dark' || darkState.stored !== 'dark' || persisted !== 'dark') {
    failed = true;
    report.push(`主题切换 ×（切后=${darkState.t} 存=${darkState.stored} 刷新后=${persisted}）`);
  } else {
    report.push(`双主题 ✓（亮 ${lightBg} → 暗 ${darkState.bg}，刷新后保持暗色）`);
  }
  await shot('11e-overview-dark-reload');
  // 切回亮色并确认
  await page.click('[data-act="theme"]');
  await page.waitForTimeout(700);
  const backLight = await page.evaluate(() => document.documentElement.getAttribute('data-theme'));
  if (backLight !== 'light') { failed = true; report.push('切回亮色 ×'); }
  await shot('12-overview-light');
  await gotoPage('projects');
  await page.waitForTimeout(600);
  await shot('12b-projects-light');
  await gotoPage('overview');
  await page.waitForTimeout(500);
} catch (e) {
  failed = true;
  report.push('失败：' + (e.message || e));
  try { await shot('99-failure'); } catch { /* 忽略 */ }
}

await browser.close();
server.close();

console.log(report.join('\n'));
console.log(`截图 ${shots.length} 张 → ${OUT}`);
console.log(auditLines.join('\n'));
if (layoutIssues.length) { failed = true; console.log('布局异常：'); for (const l of layoutIssues) console.log('  - ' + l); }
if (errors.length) {
  failed = true;
  console.log('控制台报错：');
  for (const e of errors) console.log('  - ' + e);
} else console.log('控制台 0 报错');
console.log(failed ? 'RESULT=FAIL' : 'RESULT=PASS');
process.exit(failed ? 1 : 0);
