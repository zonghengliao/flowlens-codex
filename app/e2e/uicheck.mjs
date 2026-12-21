#!/usr/bin/env node
// FlowLens Codex · 界面自检（headless Chrome + 真实 Rust 引擎后端）
//
// 做法：把 dist/ 用本地 HTTP 伺服起来，注入 window.__TAURI__ 替身；替身的每个
// invoke 都在 Node 里起一次 flc-cli（同一个 Engine、同一个 SQLite），所以界面看到
// 的数据 100% 来自真实后端，命令名 / 入参 / 返回结构对不上就会直接报错。
//
// 用法：
//   node e2e/uicheck.mjs [--data <数据目录>] [--out <截图目录>] [--seed] [--repo <git 仓库>]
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
const REPO = val('--repo', '');
const SEED = flag('--seed');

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
    case 'review_task': return cli(['review', '--id', s(p.task_id), ...(p.pass ? ['--pass'] : []), ...opt('--note', p.note)]);
    case 'cancel_task': return cli(['cancel', '--id', s(p.task_id)]);
    case 'approve_approval': return cli(['approve', '--approval', s(p.approval_id), '--decision', s(p.decision || 'accept')]);
    case 'list_approvals': return cli(['approvals', ...(p.pending_only ? ['--pending'] : [])]);
    case 'list_memories': return cli(['memories', ...opt('--project', p.project_id)]);
    case 'add_memory': return cli(['memory-add', ...opt('--scope', p.scope || 'project'), ...opt('--project', p.scope_id), ...opt('--kind', p.kind), ...opt('--title', p.title), ...opt('--content', p.content), ...opt('--status', p.status || 'candidate'), ...opt('--source-run', p.source_run_id)]);
    case 'set_memory_status': return cli(['memory-status', '--id', s(p.id), '--status', s(p.status)]);
    case 'recent_activity': return cli(['activity', '--limit', s(p.limit || 50)]);
    case 'set_auto_dispatch': return cli(['auto-dispatch', '--on', p.on ? '1' : '0']);
    case 'save_handoff_memory': return cli(['handoff-memory', ...opt('--task', p.task_id), ...opt('--kind', p.kind), ...opt('--title', p.title), ...opt('--content', p.content)]);
    case 'audit_log': return cli(['activity', '--limit', s(p.limit || 60)]);
    case 'settings_info': return cli(['settings']);
    case 'update_settings': return cli(['settings-set', ...opt('--data-dir', p.data_dir), ...opt('--codex-bin', p.codex_bin), ...opt('--codex-args', p.codex_args)]);
    case 'open_path': return cli(['open-path', '--kind', s(p.kind || 'data')]);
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
function seed() {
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
if (SEED) seed();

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
      bg: getComputedStyle(document.body).backgroundColor,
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
  report.push('指挥中心 ✓');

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
