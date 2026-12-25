// FlowLens Codex · 纯函数格式化工具（可单测）

export function esc(s) {
  return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

export function fmtNum(n) {
  const v = Number(n || 0);
  if (Math.abs(v) >= 1000000) return (v / 1000000).toFixed(2) + 'M';
  if (Math.abs(v) >= 1000) return (v / 1000).toFixed(1) + 'k';
  return String(v);
}

export function fmtDuration(sec) {
  const s = Math.max(0, Math.floor(Number(sec) || 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  if (h > 0) return `${h}h${String(m).padStart(2, '0')}m`;
  if (m > 0) return `${m}m${String(r).padStart(2, '0')}s`;
  return `${r}s`;
}

export function relTime(tsSec, nowSec = Date.now() / 1000) {
  if (!tsSec) return '—';
  const d = Math.floor(nowSec - tsSec);
  if (d < 5) return '刚刚';
  if (d < 60) return `${d} 秒前`;
  if (d < 3600) return `${Math.floor(d / 60)} 分钟前`;
  if (d < 86400) return `${Math.floor(d / 3600)} 小时前`;
  return `${Math.floor(d / 86400)} 天前`;
}

export function relTimeStable(tsSec, nowSec = Date.now() / 1000) {
  if (!tsSec) return '—';
  if (Math.floor(nowSec - tsSec) < 60) return '刚刚';
  return relTime(tsSec, nowSec);
}

export function clockTime(tsSec) {
  if (!tsSec) return '—';
  const d = new Date(tsSec * 1000);
  const p = (n) => String(n).padStart(2, '0');
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

export const STATUS = {
  todo: { label: '待办', color: '#8e98a8', col: 'todo' },
  ready: { label: '就绪', color: '#7c8bb8', col: 'todo' },
  running: { label: '运行中', color: '#6d7dd8', col: 'running' },
  review: { label: '待验收', color: '#c1904a', col: 'review' },
  done: { label: '已完成', color: '#4a997a', col: 'done' },
  blocked: { label: '阻塞', color: '#c2595d', col: 'blocked' },
  cancelled: { label: '已取消', color: '#9aa0aa', col: 'cancelled' },
};

export const RUN_STATUS = {
  starting: '启动中', running: '运行中', waiting_approval: '等待审批', verifying: '验证中',
  succeeded: '成功', failed: '失败', interrupted: '已中断',
};

export const ROLE_ICON = { 'role-architect': '🧭', 'role-dev': '⚡', 'role-qa': '🧪', 'role-reviewer': '🔍', 'role-product': '📋' };

export const KIND_ICON = {
  created: '✨', dispatch: '🚀', running: '⚡', item: '💬', item_started: '…', turn: '🏁', turn_started: '▶️',
  updated: '✏️', self_fix: '🔁', verify_start: '🔬', verify: '🧪', handoff: '📦', run_end: '⏹️', accepted: '✅', rejected: '↩️', cancelled: '🗑️', reopened: '📥',
  approval: '🛡️', approval_decision: '✍️', thread: '🧵', auto_dispatch_skip: '⏭️', error: '⚠️',
};

export const MEM_KIND = { pitfall: '坑点', convention: '规约', decision: '决策', fact: '事实', api: '接口', lesson: '教训' };

/** 看板分列：todo 列合并 todo+ready；done 只放已完成，已取消单独一列（不算完成，可重新派发） */
export function groupBoard(tasks) {
  const cols = { todo: [], running: [], review: [], done: [], blocked: [], cancelled: [], archived: [] };
  for (const t of tasks || []) {
    if (t.archived_at) { cols.archived.push(t); continue; }
    const s = STATUS[t.status] || STATUS.todo;
    cols[s.col].push(t);
  }
  return cols;
}

export function sortTasksByTree(tasks) {
  const arr = [...(tasks || [])];
  const byParent = new Map();
  for (const t of arr) {
    const k = t.parent_id || '';
    if (!byParent.has(k)) byParent.set(k, []);
    byParent.get(k).push(t);
  }
  const out = [];
  const walk = (pid) => {
    for (const t of byParent.get(pid) || []) {
      out.push(t);
      walk(t.id);
    }
  };
  walk('');
  // 孤儿（父任务被过滤）兜底
  const seen = new Set(out.map((t) => t.id));
  for (const t of arr) if (!seen.has(t.id)) out.push(t);
  return out;
}

/** 审批请求摘要：尽量提取命令 / 文件改动 */
export function summarizeApproval(kind, req) {
  if (!req) return '';
  if (kind === 'question' && Array.isArray(req.questions)) {
    return req.questions
      .map((q) => `${q.header ? `[${q.header}] ` : ''}${q.question || ''}${Array.isArray(q.options) ? '\n选项：' + q.options.map((o) => o.label || o).join(' / ') : ''}`)
      .join('\n');
  }
  if (kind === 'command') {
    let c = req.command ?? req.commandLine ?? req.cmd;
    if (Array.isArray(c)) c = c.join(' ');
    if (typeof c === 'string' && c) {
      const extra = req.cwd ? `\n# cwd: ${req.cwd}` : '';
      return c + extra;
    }
    if (req.reason) return req.reason;
  }
  if (kind === 'file_change') {
    const ch = req.changes || req.changes?.map?.((c) => c.path) || null;
    if (Array.isArray(req.changes)) return req.changes.map((c) => `${c.kind || c.type || 'change'}: ${c.path || c.file || JSON.stringify(c)}`).join('\n');
  }
  return JSON.stringify(req, null, 2);
}

export function describeEvent(kind, payload) {
  const p = payload || {};
  switch (kind) {
    case 'created': return `创建任务：${p.title || ''}`;
    case 'dispatch': return `派发第 ${p.attempt} 次尝试 · ${p.role || ''} · ${p.branch || ''}`;
    case 'thread': return `线程 ${String(p.thread_id || '').slice(0, 12)}… 已建立`;
    case 'running': return '引擎开始执行';
    case 'item': return p.type === 'agentMessage' ? `助手：${String(p.text || '').slice(0, 220)}` : p.type === 'commandExecution' ? `命令：${String(p.command || '').slice(0, 200)}` : `条目 ${p.type || ''} ${p.status || ''}`;
    case 'turn': return `一轮结束 · 状态 ${p.status || '?'}`;
    case 'updated': return `任务已编辑：${(p.fields || []).map((f) => ({title:'标题',spec_md:'简报',acceptance:'验收标准',verify_cmd:'验证命令',role_id:'角色'}[f] || f)).join('、')}`;
    case 'self_fix': return `验证未通过，自动自修第 ${p.round ?? 1}/${p.max ?? 3} 轮（exit ${p.exit ?? '?'}）`;
    case 'verify_start': return `开始验证：${p.cmd || '（无命令）'}`;
    case 'verify': return p.ok ? `验证通过（exit 0）` : `验证失败（exit ${p.exit}）：${String(p.output || '').slice(0, 200)}`;
    case 'budget_warning': return `预算已用 80%：当前运行 ${p.tokens ?? 0} tokens`;
    case 'budget_exceeded': return `超预算已终止：${p.reason || ''}`;
    case 'ai_review': return `AI 预审（${p.verdict || '?'}）：${String(p.summary || '').slice(0, 180)}`;
    case 'handoff': return `交接包已生成（${p.files ?? 0} 个改动文件，摘要 ${p.summary_chars ?? 0} 字）`;
    case 'run_end': return `运行结束：${RUN_STATUS[p.status] || p.status}${p.reason ? ` · ${p.reason}` : ''}`;
    case 'accepted': return `验收通过${p.note ? `：${p.note}` : ''}`;
    case 'rejected': return `验收打回：${p.note || ''}`;
    case 'cancelled': return '任务已取消';
    case 'reopened': return '任务移回待办';
    case 'approval': return p.auto ? `审批已自动放行（规则：${p.rule || ''}）` : `请求审批（${p.kind || p.method}）`;
    case 'approval_decision': return p.actor === 'auto' || p.rule ? `审批自动接受（规则：${p.rule || ''}）` : `审批决定：${p.decision}（${p.method || ''}）`;
    case 'auto_dispatch_skip': return `自动派发跳过：${p.reason || ''}`;
    case 'error': return `引擎错误：${JSON.stringify(p).slice(0, 200)}`;
    default: return JSON.stringify(p).slice(0, 200);
  }
}

export function memKindLabel(k) {
  return MEM_KIND[k] || k || '其他';
}

export function approvalStatusLabel(s) {
  return { pending: '待审批', allowed_once: '已允许一次', allowed_always: '本会话允许', denied: '已拒绝' }[s] || s;
}
