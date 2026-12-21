#!/usr/bin/env node
// FlowLens Codex M0 spike：用 codex app-server 的 JSON-RPC v2 跑通「握手 → 建线程 → 起 turn → 流式事件 → 收用量」。
// 用法：node appserver_probe.mjs [--cwd DIR] [--prompt TEXT] [--timeout SEC] [--log FILE] [--raw]
// 只做只读探测：线程 ephemeral，不改仓库、不落正式数据。
import { spawn } from 'node:child_process';
import { createWriteStream, mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';

const args = process.argv.slice(2);
function opt(name, dflt) {
  const i = args.indexOf('--' + name);
  return i >= 0 && args[i + 1] ? args[i + 1] : dflt;
}
const CWD = resolve(opt('cwd', process.cwd()));
const PROMPT = opt('prompt', '只回复两个字：你好。不要调用任何工具。');
const TIMEOUT_S = Number(opt('timeout', '180'));
const LOG = opt('log', '');
const RAW = args.includes('--raw');

if (LOG) mkdirSync(dirname(LOG), { recursive: true });
const logStream = LOG ? createWriteStream(LOG, { flags: 'a' }) : null;
function log(dir, s) {
  const line = `[${new Date().toISOString()}] ${dir} ${s}`;
  if (logStream) logStream.write(line + '\n');
  if (RAW || !s.startsWith('<<') && !s.startsWith('>>')) console.log(line);
}

function rpc(id, method, params) {
  return JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n';
}

const child = spawn('codex', ['app-server'], { stdio: ['pipe', 'pipe', 'pipe'], env: process.env });
const pending = new Map();
let buf = '';
const seen = { notifications: new Map(), items: new Map(), turn: null, usage: null, threadId: null, turnId: null };
let stderr = '';
let done = false;
const started = Date.now();

function finish(code, note) {
  if (done) return;
  done = true;
  const ms = Date.now() - started;
  const summary = {
    ok: code === 0,
    note,
    ms,
    thread_id: seen.threadId,
    turn_id: seen.turnId,
    notifications: [...seen.notifications.entries()].map(([m, n]) => `${m}×${n}`),
    items: [...seen.items.values()].map(x => `${x.type}:${x.status || ''}`),
    usage: seen.usage,
    stderr_tail: stderr.slice(-600),
  };
  console.log('PROBE_SUMMARY ' + JSON.stringify(summary, null, 0));
  try { child.kill('SIGTERM'); } catch (_) {}
  if (logStream) { logStream.end(); }
  setTimeout(() => process.exit(code), 150);
}

function send(obj) {
  log('>>', JSON.stringify(obj).slice(0, 400));
  child.stdin.write(JSON.stringify(obj) + '\n');
}

function request(id, method, params) {
  return new Promise((res, rej) => {
    pending.set(id, { res, rej, method });
    send({ id, method, params });
    setTimeout(() => { if (pending.has(id)) { pending.delete(id); rej(new Error(`timeout waiting ${method}`)); } }, 30000);
  });
}

child.on('error', e => finish(3, 'spawn: ' + e.message));
child.on('exit', (code, sig) => { log('!!', `app-server exited code=${code} sig=${sig}`); });

child.stdout.on('data', chunk => {
  buf += chunk.toString('utf8');
  let idx;
  while ((idx = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, idx).trim();
    buf = buf.slice(idx + 1);
    if (!line) continue;
    log('<<', line.length > 800 ? line.slice(0, 800) + '…' : line);
    let msg;
    try { msg = JSON.parse(line); } catch (_) { continue; }
    if (msg.id != null && (msg.result !== undefined || msg.error !== undefined)) {
      const p = pending.get(msg.id);
      if (p) { pending.delete(msg.id); if (msg.error) p.rej(new Error(JSON.stringify(msg.error))); else p.res(msg.result); }
      continue;
    }
    if (msg.method) {
      const key = msg.method;
      seen.notifications.set(key, (seen.notifications.get(key) || 0) + 1);
      const p = msg.params || {};
      if (key === 'item/started' || key === 'item/completed') {
        const it = p.item || {};
        const id = it.id || `${it.type}#${seen.items.size}`;
        const prev = seen.items.get(id) || {};
        seen.items.set(id, { ...prev, ...it, status: key === 'item/completed' ? 'completed' : (it.status || 'started') });
        if (it.type === 'agentMessage' && it.text) seen.agentMessage = (seen.agentMessage || '') + '' ; // 全文在 completed 里
      }
      if (key === 'thread/tokenUsage/updated') {
        seen.usage = p.tokenUsage || p.usage || p;
      }
      if (key === 'turn/completed') {
        const t = p.turn || p;
        seen.turn = { status: t.status, error: t.error || null };
        const textItem = [...seen.items.values()].filter(x => x.type === 'agentMessage').pop();
        const final = { turn_status: t.status, error: t.error || null, items: [...seen.items.values()].map(x => ({ type: x.type, status: x.status, text: x.text ? String(x.text).slice(0, 200) : undefined })), usage: seen.usage };
        console.log('TURN_RESULT ' + JSON.stringify(final));
        finish(t.status === 'completed' ? 0 : 2, 'turn ' + t.status);
      }
      // 服务端发起的审批请求（approval）：记录但本 spike 不自动批准，避免越权；超时退出时如实报告
      if (key === 'item/commandExecution/requestApproval' || key === 'item/fileChange/requestApproval') {
        log('!!', 'approval requested: ' + JSON.stringify(msg).slice(0, 300));
      }
    }
  }
});
child.stderr.on('data', d => { stderr += d.toString(); });

const timer = setTimeout(() => finish(4, `timeout after ${TIMEOUT_S}s`), TIMEOUT_S * 1000);

(async () => {
  try {
    const init = await request(1, 'initialize', {
      clientInfo: { name: 'flowlens_codex_spike', title: 'FlowLens Codex Spike', version: '0.1.0' },
      capabilities: { experimentalApi: true },
    });
    log('==', 'initialize result: ' + JSON.stringify(init).slice(0, 400));
    send({ method: 'initialized' });

    const th = await request(2, 'thread/start', {
      cwd: CWD,
      approvalPolicy: 'never',
      sandbox: 'workspace-write',
      ephemeral: true,
      serviceName: 'flowlens_codex_spike',
      developerInstructions: '你是 FlowLens Codex 的探测助手，回答极简。',
    });
    seen.threadId = th?.thread?.id || th?.threadId || null;
    log('==', 'thread id: ' + seen.threadId);

    const turn = await request(3, 'turn/start', {
      threadId: seen.threadId,
      input: [{ type: 'text', text: PROMPT }],
      effort: 'low',
    });
    seen.turnId = turn?.turn?.id || null;
    log('==', 'turn id: ' + seen.turnId);
    clearTimeout(timer);
    setTimeout(() => finish(4, `timeout after ${TIMEOUT_S}s (waiting turn/completed)`), TIMEOUT_S * 1000);
  } catch (e) {
    clearTimeout(timer);
    finish(5, 'rpc error: ' + e.message);
  }
})();
