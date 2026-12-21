#!/usr/bin/env node
// FlowLens Codex M0 矩阵探针：验证 app-server 握手 / 建线程 / turn / 审批回传 / 打断 / 续问。
// 只读探测：线程 ephemeral，cwd 用临时目录，不碰仓库；审批只对探测命令放行，不做其他动作。
import { spawn } from 'node:child_process';
import { createWriteStream, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';

const argv = process.argv.slice(2);
const opt = (n, d) => { const i = argv.indexOf('--' + n); return i >= 0 && argv[i + 1] ? argv[i + 1] : d; };
const CWD = resolve(opt('cwd', process.cwd()));
const LOG = opt('log', '');
if (LOG) mkdirSync(dirname(LOG), { recursive: true });
const logStream = LOG ? createWriteStream(LOG, { flags: 'a' }) : null;
const LOGV = argv.includes('--verbose');
function log(s) { logStream && logStream.write(`[${new Date().toISOString()}] ${s}\n`); if (LOGV) console.log(s); }
function out(tag, obj) { console.log(tag + ' ' + JSON.stringify(obj)); }

const child = spawn('codex', ['app-server'], { stdio: ['pipe', 'pipe', 'pipe'], env: process.env });
let buf = '', stderr = '', rpcId = 0, initialized = false;
const pending = new Map();
const approvals = [];
const state = { events: [], items: new Map(), usage: null, turnDone: null, threadId: null };
let approvalMode = 'accept';

function sendRaw(obj) { log('>> ' + JSON.stringify(obj)); child.stdin.write(JSON.stringify(obj) + '\n'); }
function call(method, params, id = ++rpcId) {
  return new Promise((res, rej) => {
    pending.set(id, { res, rej, method });
    sendRaw({ jsonrpc: '2.0', id, method, params });
  });
}
function waitTurn(timeoutMs) {
  return new Promise((res, rej) => {
    const t0 = Date.now();
    (function tick() {
      if (state.turnDone) { const r = state.turnDone; state.turnDone = null; return res(r); }
      if (Date.now() - t0 > timeoutMs) return rej(new Error('timeout waiting turn/completed'));
      setTimeout(tick, 100);
    })();
  });
}
function resetTurn() { state.items.clear(); state.turnDone = null; state.usage = null; }

child.stdout.on('data', chunk => {
  buf += chunk.toString('utf8');
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, i).trim(); buf = buf.slice(i + 1);
    if (!line) continue;
    log('<< ' + (line.length > 1200 ? line.slice(0, 1200) + '…' : line));
    let m; try { m = JSON.parse(line); } catch { continue; }
    if (m.id != null && m.method && initialized) {
      // 服务端 → 客户端请求（审批 / 用户输入）
      if (m.method.endsWith('requestApproval')) {
        const decision = approvalMode === 'decline' ? 'decline' : 'accept';
        approvals.push({ method: m.method, id: m.id, decision, paramsKeys: Object.keys(m.params || {}) });
        sendRaw({ jsonrpc: '2.0', id: m.id, result: { decision } });
      } else if (m.method === 'item/tool/requestUserInput') {
        log('!! unexpected user input request');
        sendRaw({ jsonrpc: '2.0', id: m.id, error: { code: -32601, message: 'unsupported' } });
      } else {
        log('!! unhandled server request ' + m.method);
        sendRaw({ jsonrpc: '2.0', id: m.id, result: {} });
      }
      continue;
    }
    if (m.id != null && (m.result !== undefined || m.error !== undefined)) {
      const p = pending.get(m.id); if (!p) continue; pending.delete(m.id);
      if (m.error) p.rej(new Error(JSON.stringify(m.error))); else p.res(m.result);
      continue;
    }
    if (m.method) {
      state.events.push(m.method);
      const p = m.params || {};
      if (m.method === 'item/started' || m.method === 'item/completed') {
        const it = p.item || {}; const key = it.id || `${it.type}#${state.items.size}`;
        const prev = state.items.get(key) || {};
        state.items.set(key, { ...prev, ...it, status: m.method === 'item/completed' ? 'completed' : (it.status || 'started') });
      }
      if (m.method === 'item/agentMessage/delta') {
        const k = p.itemId + ':delta'; state.items.set(k, { type: 'delta', text: (state.items.get(k)?.text || '') + (p.delta || '') });
      }
      if (m.method === 'thread/tokenUsage/updated') state.usage = p.tokenUsage || null;
      if (m.method === 'turn/completed') state.turnDone = { turn: p.turn || p };
    }
  }
});
child.stderr.on('data', d => { stderr += d.toString(); });
child.on('exit', (c, s) => log(`!! exit code=${c} sig=${s}`));

function summaryOf() {
  return {
    items: [...state.items.values()].map(x => ({ type: x.type, status: x.status, text: x.text ? String(x.text).slice(0, 300) : undefined, summary: x.summary })),
    usage: state.usage ? (state.usage.last || state.usage.total) : null,
    approvals: approvals.slice(),
  };
}

async function turn(text, extra = {}, timeoutMs = 180000) {
  resetTurn();
  const t0 = Date.now();
  const r = await call('turn/start', { threadId: state.threadId, input: [{ type: 'text', text }], effort: 'low', ...extra });
  const done = await waitTurn(timeoutMs);
  return { turnId: r?.turn?.id, status: done.turn?.status, error: done.turn?.error || null, ms: Date.now() - t0, ...summaryOf() };
}

(async () => {
  try {
    const init = await call('initialize', { clientInfo: { name: 'flowlens_codex_m0', title: 'FlowLens Codex M0', version: '0.1.0' }, capabilities: { experimentalApi: true } });
    initialized = true;
    sendRaw({ jsonrpc: '2.0', method: 'initialized' });
    out('INIT', { userAgent: init?.userAgent });

    // 场景 A：on-request 审批 + 工具调用
    approvalMode = 'accept';
    const th = await call('thread/start', {
      cwd: CWD, approvalPolicy: 'on-request', sandbox: 'workspace-write', ephemeral: true,
      developerInstructions: '你是 FlowLens Codex 探测助手。需要时请直接使用 shell 工具。',
    });
    state.threadId = th?.thread?.id || th?.threadId;
    out('THREAD', { id: state.threadId, model: th?.model || th?.thread?.model || null });

    const a = await turn('请用终端工具执行命令：echo flowlens_approval_ok，然后把该命令的标准输出原样告诉我。不要做别的事。', {}, 180000);
    out('SCENARIO_A_APPROVAL', a);

    // 场景 B：同一线程续问（上下文保持）
    const b = await turn('只回复：刚才我让你执行的那条命令是什么？只输出命令本身。', {}, 120000);
    out('SCENARIO_B_FOLLOWUP', b);

    // 场景 C：打断（长输出请求，1.5s 后 interrupt）
    resetTurn();
    const cTurn = await call('turn/start', { threadId: state.threadId, input: [{ type: 'text', text: '请从 1 数到 500，每个数字之间加一个逗号，全部写出来，不要省略。' }], effort: 'low' });
    setTimeout(() => { call('turn/interrupt', { threadId: state.threadId, turnId: cTurn?.turn?.id }).catch(e => log('interrupt err ' + e.message)); }, 1500);
    const cDone = await waitTurn(60000);
    out('SCENARIO_C_INTERRUPT', { status: cDone.turn?.status, error: cDone.turn?.error || null, ...summaryOf() });

    // 场景 D：resume（ephemeral 线程在同一进程内 resume 应可继续；另测新进程见另一个脚本）
    const resumed = await call('thread/resume', { threadId: state.threadId });
    out('SCENARIO_D_RESUME', { resumed: !!resumed?.thread, id: resumed?.thread?.id || null, turns: Array.isArray(resumed?.thread?.turns) ? resumed.thread.turns.length : null });

    out('EVENT_COUNTS', Object.fromEntries(Object.entries(state.events.reduce((acc, k) => (acc[k] = (acc[k] || 0) + 1, acc), {})).map(([k, v]) => [k, v])));
    out('MATRIX_OK', { ok: true, stderr: stderr.slice(-300) });
    child.kill('SIGTERM');
    setTimeout(() => process.exit(0), 200);
  } catch (e) {
    out('MATRIX_FAIL', { error: e.message, stderr: stderr.slice(-600) });
    try { child.kill('SIGTERM'); } catch {}
    setTimeout(() => process.exit(1), 200);
  }
})();
