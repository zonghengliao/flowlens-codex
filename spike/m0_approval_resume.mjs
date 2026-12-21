#!/usr/bin/env node
// M0 探针 2：强制审批回传（read-only + 写文件）+ 持久线程跨进程 resume + 删除探针线程。
import { spawn } from 'node:child_process';
import { resolve } from 'node:path';

const argv = process.argv.slice(2);
const opt = (n, d) => { const i = argv.indexOf('--' + n); return i >= 0 && argv[i + 1] ? argv[i + 1] : d; };
const CWD = resolve(opt('cwd', process.cwd()));
const out = (tag, o) => console.log(tag + ' ' + JSON.stringify(o));

function makeClient({ approvalPolicy = 'on-request', sandbox = 'read-only' } = {}) {
  const child = spawn('codex', ['app-server'], { stdio: ['pipe', 'pipe', 'pipe'] });
  let buf = '', id = 0, initialized = false;
  const pending = new Map(), events = [], approvals = [];
  const items = new Map();
  let turnDone = null, usage = null, threadId = null;

  function raw(o) { child.stdin.write(JSON.stringify(o) + '\n'); }
  function call(method, params) {
    const my = ++id;
    return new Promise((res, rej) => { pending.set(my, { res, rej }); raw({ jsonrpc: '2.0', id: my, method, params }); });
  }
  child.stdout.on('data', c => {
    buf += c.toString();
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i).trim(); buf = buf.slice(i + 1);
      if (!line) continue;
      let m; try { m = JSON.parse(line); } catch { continue; }
      if (m.id != null && m.method && initialized) {
        if (m.method.endsWith('requestApproval')) {
          approvals.push({ method: m.method, params: m.params });
          raw({ jsonrpc: '2.0', id: m.id, result: { decision: 'accept' } });
        } else {
          raw({ jsonrpc: '2.0', id: m.id, result: {} });
        }
        continue;
      }
      if (m.id != null && (m.result !== undefined || m.error !== undefined)) {
        const p = pending.get(m.id); if (!p) continue; pending.delete(m.id);
        m.error ? p.rej(new Error(JSON.stringify(m.error))) : p.res(m.result);
        continue;
      }
      if (!m.method) continue;
      events.push(m.method);
      const p = m.params || {};
      if (m.method === 'item/started' || m.method === 'item/completed') {
        const it = p.item || {}; const k = it.id || `${it.type}#${items.size}`;
        items.set(k, { ...(items.get(k) || {}), ...it, status: m.method === 'item/completed' ? 'completed' : (it.status || 'started') });
      }
      if (m.method === 'thread/tokenUsage/updated') usage = p.tokenUsage || null;
      if (m.method === 'turn/completed') turnDone = p.turn || p;
    }
  });
  async function start() {
    const init = await call('initialize', { clientInfo: { name: 'flowlens_codex_m0b', title: 'FlowLens Codex M0b', version: '0.1.0' }, capabilities: { experimentalApi: true } });
    initialized = true; raw({ jsonrpc: '2.0', method: 'initialized' });
    return init;
  }
  async function turn(text, timeoutMs = 180000) {
    items.clear(); turnDone = null; usage = null;
    const t0 = Date.now();
    const r = await call('turn/start', { threadId, input: [{ type: 'text', text }], effort: 'low' });
    await new Promise((res, rej) => {
      const t = Date.now();
      (function tick() { turnDone && res(); Date.now() - t > timeoutMs ? rej(new Error('turn timeout')) : setTimeout(tick, 100); })();
    });
    return { turnId: r?.turn?.id, status: turnDone.status, ms: Date.now() - t0, items: [...items.values()].map(x => ({ type: x.type, status: x.status, text: x.text ? String(x.text).slice(0, 200) : undefined, command: x.command })), approvals: approvals.slice(), usage: usage?.last || null };
  }
  function close() { try { child.kill('SIGTERM'); } catch {} }
  return { start, call, turn, close, setThread: t => { threadId = t; }, getThread: () => threadId, items, events, approvals };
}

(async () => {
  // 场景 E：read-only + 写文件 → 应触发审批请求并回传 accept
  let c = makeClient();
  await c.start();
  const th = await c.call('thread/start', {
    cwd: CWD, approvalPolicy: 'on-request', sandbox: 'read-only',
    developerInstructions: '你是 FlowLens Codex 探测助手。',
  });
  c.setThread(th.thread.id);
  const e = await c.turn('请使用 apply_patch 工具在当前目录创建文件 m0_approval_probe.txt，内容只有一行 hello。不要执行其他命令。');
  const hadApproval = e.approvals.length > 0;
  const approvalMethods = e.approvals.map(a => a.method);
  // 清掉探测文件（属于探测本身，允许）
  try { (await import('node:fs')).rmSync(resolve(CWD, 'm0_approval_probe.txt'), { force: true }); } catch {}
  // 持久线程：记住数字，供跨进程 resume
  const th2 = await c.call('thread/start', { cwd: CWD, approvalPolicy: 'never', sandbox: 'workspace-write', developerInstructions: '你是 FlowLens Codex 探测助手，回答极简。' });
  c.setThread(th2.thread.id);
  const persistId = th2.thread.id;
  const s1 = await c.turn('请记住数字 7391。只回复：已记住。');
  c.close();
  await new Promise(r => setTimeout(r, 800));

  // 场景 D：新进程 resume 持久线程，验证跨进程上下文保持
  let c2 = makeClient();
  await c2.start();
  let resumeOk = false, resumeErr = null, resumeTurns = null;
  try {
    const rr = await c2.call('thread/resume', { threadId: persistId });
    resumeOk = !!rr?.thread;
    resumeTurns = Array.isArray(rr?.thread?.turns) ? rr.thread.turns.length : null;
    c2.setThread(persistId);
  } catch (err) { resumeErr = err.message; }
  let d = null;
  if (resumeOk) d = await c2.turn('我刚才让你记住的数字是多少？只回复数字本身。');
  // 清理两个探针线程（走协议删除，不手删文件）
  let del1 = null, del2 = null;
  try { del1 = await c2.call('thread/delete', { threadId: th.thread.id }); } catch (err) { del1 = { error: err.message }; }
  try { del2 = await c2.call('thread/delete', { threadId: persistId }); } catch (err) { del2 = { error: err.message }; }
  c2.close();

  out('SCENARIO_E_APPROVAL', {
    approvalTriggered: hadApproval, methods: approvalMethods,
    status: e.status, ms: e.ms,
    approvalParamKeys: e.approvals[0] ? Object.keys(e.approvals[0].params || {}) : [],
    items: e.items,
    usage: e.usage,
  });
  out('SCENARIO_F_PERSIST_TURN1', { threadId: persistId, status: s1.status, items: s1.items });
  out('SCENARIO_D_RESUME_CROSS_PROCESS', {
    resumeOk, resumeErr, turnsRestored: resumeTurns,
    answer: d ? d.items.filter(x => x.type === 'agentMessage').map(x => x.text) : null,
    status: d ? d.status : null, ms: d ? d.ms : null,
    eventsSeen: c2.events.reduce((a, k) => (a[k] = (a[k] || 0) + 1, a), {}),
  });
  out('CLEANUP', { del1, del2 });
  process.exit(0);
})().catch(e => { out('PROBE2_FAIL', { error: e.message }); process.exit(1); });
