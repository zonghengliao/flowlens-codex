// FlowLens Codex · 前端应用（原生 ES 模块，无框架运行时）
import {
  esc, fmtNum, fmtDuration, relTimeStable, clockTime, STATUS, RUN_STATUS, ROLE_ICON, KIND_ICON,
  groupBoard, sortTasksByTree, summarizeApproval, describeEvent, memKindLabel, approvalStatusLabel,
} from './fmt.js';

const tauri = () => window.__TAURI__;
async function inv(cmd, payload = {}) {
  const c = tauri();
  if (!c || !c.core) throw new Error('未在 Tauri 环境中运行');
  return c.core.invoke(cmd, { payload });
}

const IC = {
  overview: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="9" rx="1.6"/><rect x="14" y="3" width="7" height="5" rx="1.6"/><rect x="14" y="12" width="7" height="9" rx="1.6"/><rect x="3" y="16" width="7" height="5" rx="1.6"/></svg>',
  board: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="5" height="16" rx="1.5"/><rect x="10" y="4" width="5" height="11" rx="1.5"/><rect x="17" y="4" width="4" height="7" rx="1.5"/></svg>',
  approvals: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6l7-3z"/><path d="M9 12l2 2 4-4"/></svg>',
  memory: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5.5" rx="7.5" ry="3"/><path d="M4.5 5.5v6c0 1.65 3.35 3 7.5 3s7.5-1.35 7.5-3v-6"/><path d="M4.5 11.5v6c0 1.65 3.35 3 7.5 3s7.5-1.35 7.5-3v-6"/></svg>',
  roles: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="8" r="3.4"/><path d="M2.8 20c.6-3.4 3.1-5.2 6.2-5.2s5.6 1.8 6.2 5.2"/><circle cx="17" cy="9" r="2.6"/><path d="M16.2 14.9c2.6.2 4.4 1.6 5 4.1"/></svg>',
  activity: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12h4l2.2-6 4.2 12 2.4-6H21"/></svg>',
  perf: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/></svg>',
  refresh: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/></svg>',
  plus: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>',
  send: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M21 3L10 14"/><path d="M21 3l-7 18-4-7-7-4 18-7z"/></svg>',
  stop: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9"><rect x="6" y="6" width="12" height="12" rx="2"/></svg>',
  check: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 12.5l5 5 10-11"/></svg>',
  x: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>',
  folder: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z"/></svg>',
  pulse: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.2 2"/></svg>',
  checkcircle: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M8 12.5l2.7 2.7L16 9.5"/></svg>',
  tokens: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="9" r="5.8"/><path d="M15.3 5.1a5.8 5.8 0 1 1-6.6 9.8"/></svg>',
  brain: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 4.5a3 3 0 0 0-3 3 3 3 0 0 0-2 4.8 3 3 0 0 0 2.2 4.6 3 3 0 0 0 5.8 1V5.5a2 2 0 0 0-3-1z"/><path d="M14.5 4.5a3 3 0 0 1 3 3 3 3 0 0 1 2 4.8 3 3 0 0 1-2.2 4.6 3 3 0 0 1-5.8 1"/></svg>',
  alert: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3.5L2.5 20h19L12 3.5z"/><path d="M12 10v4.5M12 17.5v.01"/></svg>',
  edit: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 20h4l10.5-10.5a2.1 2.1 0 0 0-3-3L5 17v3z"/><path d="M13.5 6.5l3 3"/></svg>',
  trash: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h16"/><path d="M9 7V4.5h6V7"/><path d="M6.5 7l1 12.5a1.5 1.5 0 0 0 1.5 1.4h6a1.5 1.5 0 0 0 1.5-1.4l1-12.5"/><path d="M10 11v6M14 11v6"/></svg>',
  chat: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 5.5h16a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5h-9.5L6 20v-3.5H4A1.5 1.5 0 0 1 2.5 15V7A1.5 1.5 0 0 1 4 5.5z"/><path d="M7.5 9.8h9M7.5 12.8h5.5"/></svg>',
  settings: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="3.2"/><path d="M12 2.8v2.6M12 18.6v2.6M2.8 12h2.6M18.6 12h2.6M5.5 5.5l1.9 1.9M16.6 16.6l1.9 1.9M18.5 5.5l-1.9 1.9M7.4 16.6l-1.9 1.9"/></svg>',
  sun: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4.2"/><path d="M12 2.6v2.3M12 19.1v2.3M2.6 12h2.3M19.1 12h2.3M5.3 5.3l1.7 1.7M17 17l1.7 1.7M18.7 5.3L17 7M7 17l-1.7 1.7"/></svg>',
  moon: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M20.4 14.7A8.6 8.6 0 1 1 9.3 3.6a6.9 6.9 0 0 0 11.1 11.1z"/></svg>',
};

// 导航用短标签（对齐参考稿的胶囊导航），页面里的大标题保留完整名称
const NAV = [
  { id: 'overview', label: '总览', icon: IC.overview },
  { id: 'chat', label: '对话', icon: IC.chat },
  { id: 'projects', label: '项目', icon: IC.folder },
  { id: 'board', label: '看板', icon: IC.board },
  { id: 'approvals', label: '审批', icon: IC.approvals, badge: 'approvals' },
  { id: 'memory', label: '记忆', icon: IC.memory, badge: 'memories' },
  { id: 'roles', label: '角色', icon: IC.roles },
  { id: 'activity', label: '活动', icon: IC.activity },
  { id: 'perf', label: '绩效', icon: IC.perf },
  { id: 'settings', label: '设置', icon: IC.settings, sep: true },
];

const S = {
  boot: null, projects: [], projectId: null, roles: [], page: 'overview',
  tasks: [], approvals: [], memories: [], activity: [], runs: [], perf: null, evalReport: null,
  memFilter: 'candidate', memQ: '', boardQ: '', boardRole: '',
  drawerId: null, drawerTab: 'overview', detail: null,
  peers: [],
  activeDetail: null, live: { runId: null, text: '' },
  modal: null, loading: false, tickBusy: false,
  chat: { convs: [], convId: null, msgs: [], busy: false, draft: '', created: {} },
  settings: null, settingsDirty: true,
  approvalsSeen: null, // 已见过的待审批 id；null 表示首轮（只记录不弹通知）
};

// ---------- 基础设施 ----------

// 渲染缓存：定时刷新（2.2s）时如果生成的 HTML 一模一样就不重写 DOM。
// 整块 innerHTML 重建会重置 CSS 动画（脉冲点、雷达扫描、页面入场淡入）、
// 关掉用户正点开的 select、丢掉选中文字——看起来就是整页「一闪一闪」。
const _htmlCache = new WeakMap();
function setHtml(el, html) {
  const node = typeof el === 'string' ? document.getElementById(el) : el;
  if (!node) return false;
  if (_htmlCache.get(node) === html) return false;
  _htmlCache.set(node, html);
  node.innerHTML = html;
  return true;
}

function toast(msg, kind = '') {
  const el = document.createElement('div');
  el.className = 'toast ' + kind;
  el.textContent = msg;
  document.getElementById('toast').appendChild(el);
  setTimeout(() => { el.style.opacity = '0'; el.style.transition = 'opacity .3s'; setTimeout(() => el.remove(), 320); }, 3200);
}

function project() { return S.projects.find((p) => p.id === S.projectId) || null; }

function statusPill(st) {
  const m = STATUS[st] || STATUS.todo;
  const k = STATUS[st] ? st : 'todo';
  return `<span class="chip st-${esc(k)}">${esc(m.label)}</span>`;
}

// ---------- 主题（亮 / 暗 · 写入 localStorage，首屏由 index.html 内联脚本预置） ----------
const APPROVAL_KIND = { command: '命令执行', file_change: '文件修改', network: '网络访问', other: '其他', question: 'Agent 提问' };
const THEME_KEY = 'flc.theme';
function getTheme() { return document.documentElement.getAttribute('data-theme') === 'dark' ? 'dark' : 'light'; }
function setTheme(t, persist = true) {
  const v = t === 'dark' ? 'dark' : 'light';
  document.documentElement.setAttribute('data-theme', v);
  if (persist) { try { localStorage.setItem(THEME_KEY, v); } catch (e) {} }
  renderChrome();
}

async function refreshBoot() {
  S.boot = await inv('app_bootstrap');
}

async function refreshPageData() {
  const tasksAll = [];
  if (S.projectId) {
    S.tasks = await inv('list_tasks', { project_id: S.projectId });
    tasksAll.push(...S.tasks);
  } else S.tasks = [];
  if (S.page === 'approvals' || (S.boot && S.boot.pending_approvals > 0) || (S.approvals || []).some((a) => a.status === 'pending')) S.approvals = await inv('list_approvals', { pending_only: false });
  if (S.page === 'memory') S.memories = await inv('list_memories', { project_id: S.projectId || '' });
  if (S.page === 'projects') S.projects = await inv('list_projects');
  if (S.page === 'roles') S.roles = await inv('list_roles');
  if (S.page === 'activity') S.activity = await inv('recent_activity', { limit: 100 });
  if (S.page === 'perf') { try { S.perf = await inv('performance'); S.evalReport = await inv('eval_report', { project_id: S.projectId || '' }); } catch { S.perf = S.perf || { empty: true }; } }
  if (S.page === 'overview') S.activity = await inv('recent_activity', { limit: 100 });
  if (S.page === 'settings' && S.projectId) { try { S.schedules = await inv('list_schedules', { project_id: S.projectId }); } catch { S.schedules = S.schedules || []; } }
  if (S.page === 'settings') { try { S.lastRestore = await inv('restore_status'); } catch { S.lastRestore = null; } }
  try { S.peers = (await inv('a2a_peers')).peers || []; } catch { S.peers = S.peers || []; }
  if (S.projectId) {
    try { S.alertsData = await inv('alerts', { project_id: S.projectId }); } catch { S.alertsData = S.alertsData || { alerts: [] }; }
    try { S.milestones = await inv('list_milestones', { project_id: S.projectId }); } catch { S.milestones = S.milestones || []; }
    try { S.requirements = await inv('list_requirements', { project_id: S.projectId }); } catch { S.requirements = S.requirements || []; }
    if (S.page === 'overview') { try { S.fingerprints = await inv('failure_fingerprints', { project_id: S.projectId }); } catch { S.fingerprints = S.fingerprints || { clusters: [] }; } }
  }
  if (S.page === 'board') {
    // 看板只依赖 tasks
  }
  if (S.page === 'overview' && S.boot && S.boot.active_run) {
    try { S.activeDetail = await inv('task_detail', { task_id: S.boot.active_run.task_id }); } catch { S.activeDetail = null; }
  } else if (S.page === 'overview') {
    S.activeDetail = null;
  }
  if (S.drawerId) {
    const prev = S.detail;
    try { S.detail = mergeLoadedEvents(prev, await inv('task_detail', { task_id: S.drawerId })); } catch { S.detail = null; }
  }
  return tasksAll;
}

// 详情刷新只回最新 300 条；把用户手动「加载更早」拉过的旧事件保留下来
function mergeLoadedEvents(prev, next) {
  if (!prev || !next || !prev.task || !next.task || prev.task.id !== next.task.id) return next;
  const evs = next.events || [];
  const loaded = prev.events || [];
  if (loaded.length > evs.length) {
    const minId = evs.length ? evs[evs.length - 1].id : Infinity;
    const older = loaded.filter((e) => e.id < minId);
    next.events = evs.concat(older);
  }
  return next;
}

async function tick(force = false) {
  if (S.tickBusy) return;
  S.tickBusy = true;
  try {
    await refreshBoot();
    await refreshPageData();
    syncApprovalAlerts();
    syncNewAlerts();
    await maybeRunSchedules();
    renderChrome();
    renderMain();
    if (S.page === 'overview') updateElapsed();
    if (S.drawerId) renderDrawer();
    if (S.page === 'overview') { updateClock(); updateLiveFeed(); }
  } catch (e) {
    console.error(e);
  } finally {
    S.tickBusy = false;
  }
}

// ---------- I3 全局搜索面板 ----------
function openSearchPalette() {
  openModal(`<div class="modal" style="width:min(720px,94vw)"><h3>全局搜索 <span class="hint">任务 / 项目 / 记忆 / 事件 · ⌘K</span></h3><input class="inp" id="gSearchInp" placeholder="输入关键词，例如 阻塞、预算、项目名…" autocomplete="off" /><div id="gSearchResults" style="margin-top:12px;max-height:56vh;overflow:auto"><div class="empty">输入关键词开始搜索</div></div><div class="mfoot"><button type="button" class="btn ghost" data-act="modal-close">关闭</button></div></div>`);
  setTimeout(() => {
    const inp = document.getElementById('gSearchInp');
    if (!inp) return;
    inp.focus();
    let tm = null;
    inp.addEventListener('input', () => {
      clearTimeout(tm);
      tm = setTimeout(async () => {
        const q = inp.value.trim();
        const box = document.getElementById('gSearchResults');
        if (!q) { if (box) box.innerHTML = '<div class="empty">输入关键词开始搜索</div>'; return; }
        try {
          const r = await inv('global_search', { q });
          if (!box) return;
          const sec = (title, items, render) => items.length ? `<div class="sect"><h4>${title} (${items.length})</h4>${items.map(render).join('')}</div>` : '';
          const html = sec('任务', r.tasks || [], (x) => `<button type="button" class="box" style="display:block;width:100%;text-align:left;margin-bottom:6px;cursor:pointer" data-act="gpick" data-typ="task" data-id="${esc(x.id)}"><b>${esc(x.title)}</b> <span class="chip">${esc(x.status)}</span><div class="hint">${esc(x.project || '')} · ${esc(x.id)}</div></button>`)
            + sec('项目', r.projects || [], (x) => `<button type="button" class="box" style="display:block;width:100%;text-align:left;margin-bottom:6px;cursor:pointer" data-act="gpick" data-typ="project" data-id="${esc(x.id)}"><b>${esc(x.name)}</b><div class="hint">${esc((x.description || '').slice(0, 120))}</div></button>`)
            + sec('记忆', r.memories || [], (x) => `<button type="button" class="box" style="display:block;width:100%;text-align:left;margin-bottom:6px;cursor:pointer" data-act="gpick" data-typ="memory" data-id="${esc(x.id)}"><b>${esc(x.title)}</b> <span class="chip">${esc(x.status)}</span><div class="hint">${esc(x.content || '')}</div></button>`)
            + sec('事件', r.events || [], (x) => `<button type="button" class="box" style="display:block;width:100%;text-align:left;margin-bottom:6px;cursor:pointer" data-act="gpick" data-typ="event" data-id="${esc(x.task_id || '')}" data-task="${esc(x.task_id || '')}"><b>${esc(x.kind)}</b><div class="hint">${esc(x.payload || '')} · ${esc(clockTime(x.at))}</div></button>`);
          box.innerHTML = html || '<div class="empty">没有匹配结果</div>';
        } catch (e) { if (box) box.innerHTML = `<div class="empty">搜索失败：${esc(String(e.message || e))}</div>`; }
      }, 180);
    });
  }, 30);
}
document.addEventListener('keydown', (ev) => {
  if ((ev.metaKey || ev.ctrlKey) && ev.key.toLowerCase() === 'k') {
    ev.preventDefault();
    openSearchPalette();
  }
});

// ---------- 顶栏 / 侧栏 ----------

function renderChrome() {
  const p = project();
  const ps = document.getElementById('projSwitch');
  if (S.projects.length === 0) {
    setHtml(ps, `<div class="proj-pill"><span class="dot bad"></span><span>尚未登记项目</span><button class="add-proj" data-act="new-project" title="新建项目">${IC.plus}</button></div>`);
  } else {
    const opts = S.projects.map((x) => `<option value="${esc(x.id)}" ${x.id === S.projectId ? 'selected' : ''}>${esc(x.name)}</option>`).join('');
    setHtml(ps, `<div class="proj-pill" title="${esc(p ? p.repo_path : '')}"><span class="dot ${p && p.repo_ok ? '' : 'bad'}"></span><select id="projSelect">${opts}</select><span class="path">${esc(p ? shortPath(p.repo_path) : '')}</span><button class="add-proj" data-act="new-project" title="新建项目">${IC.plus}</button></div>`);
  }
  const dark = getTheme() === 'dark';
  setHtml('topRight', `
    <button class="ibtn" data-act="global-search" title="全局搜索（⌘K / Ctrl+K）" aria-label="全局搜索"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg></button>
    <button class="ibtn" data-act="portfolio-view" title="跨项目总览" aria-label="跨项目总览"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg></button>
    <span class="ver-chip" title="Codex 引擎版本">codex ${esc(S.boot?.codex_version || '…')}</span>
    <button class="ibtn" data-act="theme" title="${dark ? '切到亮色主题' : '切到暗色主题'}" aria-label="切换主题">${dark ? IC.sun : IC.moon}</button>
    <button class="ibtn" data-act="refresh" title="刷新">${IC.refresh}</button>`);

  const b = S.boot || { counts: {}, pending_approvals: 0, pending_memories: 0 };
  setHtml('nav', NAV.map((n) => {
    let badge = '';
    if (n.badge === 'approvals' && b.pending_approvals > 0) badge = `<span class="nav-badge amber">${b.pending_approvals}</span>`;
    if (n.badge === 'memories' && b.pending_memories > 0) badge = `<span class="nav-badge">${b.pending_memories}</span>`;
    return `${n.sep ? '<div class="nav-sep"></div>' : ''}<button class="nav-item ${S.page === n.id ? 'on' : ''}" data-act="nav" data-page="${n.id}">${n.icon}<span class="lbl">${n.label}</span>${badge}</button>`;
  }).join(''));

  const run = b.active_run;
  setHtml('sideFoot', `
    <div><span class="live-dot ${run ? 'on' : ''}"></span>${run ? '引擎运行中' : '引擎待命'}</div>
    <div>并发上限 全局 <b>${b.wip_global ?? 2}</b> · 单项目 <b>${b.wip_per_project ?? 1}</b> · 自动派发 <b>${b.auto_dispatch ? '开' : '关'}</b></div>
    <div class="sf-path" title="数据目录：${esc(b.data_dir || '')}">数据 <b>${esc(b.data_dir || '')}</b></div>`);
  setHtml('alertDock', renderApprovalAlert());
}

// 待审批提醒：有待审批就在顶栏下面挂一条横幅（占文档流、不遮任何按钮），可直接拍板或跳审批页
function renderApprovalAlert() {
  const pending = (S.approvals || []).filter((a) => a.status === 'pending');
  if (!pending.length) return '';
  if (S.page === 'approvals') return ''; // 已经在审批页，不用再挂提醒
  if (S.approvalsDismissed) {
    return `<button class="appr-stub" data-act="expand-alert" title="展开审批提醒"><span class="aa-dot"></span>${pending.length} 条待审批 · 点开处理</button>`;
  }
  const a = pending[0];
  const more = pending.length > 1 ? `<span class="aa-more">还有 ${pending.length - 1} 条</span>` : '';
  const summary = String(summarizeApproval(a.kind, a.request)).replace(/\s+/g, ' ').slice(0, 120);
  return `<div class="appr-alert" role="alert">
    <span class="aa-dot"></span>
    <span class="aa-tag">需要你审批</span>${more}
    <span class="aa-title">${esc(a.task_title || a.task_id)} · ${esc(APPROVAL_KIND[a.kind] || a.kind)} · ${a.risk === 'high' ? '高风险' : '中风险'}</span>
    <code class="aa-pre" title="${esc(summary)}">${esc(summary)}</code>
    <span class="aa-acts">
      ${a.kind === 'question' ? '' : `<button class="btn good sm" data-act="approve" data-id="${esc(a.id)}" data-decision="accept">${IC.check} 允许一次</button>
      <button class="btn danger sm" data-act="approve" data-id="${esc(a.id)}" data-decision="decline">${IC.x} 拒绝</button>`}
      <button class="btn ghost sm" data-act="goto-approvals">${a.kind === 'question' ? '去回答 →' : '去审批页 →'}</button>
      <button class="btn ghost sm" data-act="open-task" data-id="${esc(a.task_id)}">看任务</button>
      <button class="xbtn sm" data-act="dismiss-alert" title="收起提醒（审批不会被自动处理）">${IC.x}</button>
    </span>
  </div>`;
}

// 新冒出来的待审批：桌面通知 + 提示，并把数量挂到 Dock 角标
function syncApprovalAlerts() {
  const pending = (S.approvals || []).filter((a) => a.status === 'pending');
  const ids = pending.map((a) => a.id);
  const dock = (n) => { try { window.__TAURI__?.window?.getCurrentWindow?.().setBadgeCount?.(n || undefined); } catch (e) {} };
  dock(ids.length);
  if (S.approvalsSeen === null) { S.approvalsSeen = new Set(ids); return; } // 首轮不刷通知
  const fresh = pending.filter((a) => !S.approvalsSeen.has(a.id));
  for (const id of ids) S.approvalsSeen.add(id);
  for (const a of fresh) {
    const title = 'FlowLens · 需要你审批';
    const body = `${a.task_title || a.task_id} · ${APPROVAL_KIND[a.kind] || a.kind}：${String(summarizeApproval(a.kind, a.request)).replace(/\s+/g, ' ').slice(0, 140)}`;
    S.approvalsDismissed = false;
    toast('有新的审批请求，右上角可直接处理', 'warn');
    inv('notify', { title, body }).catch(() => {});
  }
}

// ---------- 页面分发 ----------

function renderMain() {
  const el = document.getElementById('main');
  if (S.page === 'chat') {
    renderChatPage();
    return;
  }
  el.dataset.chatKey = '';
  let html = '';
  switch (S.page) {
    case 'overview': html = renderOverview(); break;
    case 'projects': html = renderProjects(); break;
    case 'board': html = renderBoard(); break;
    case 'approvals': html = renderApprovals(); break;
    case 'memory': html = renderMemory(); break;
    case 'roles': html = renderRoles(); break;
    case 'activity': html = renderActivity(); break;
    case 'perf': html = renderPerf(); break;
    case 'settings':
      if (!S.settingsDirty && document.getElementById('settingsRoot')) return;
      S.settingsDirty = false;
      html = renderSettings();
      break;
  }
  const sc = el.scrollTop;
  if (!setHtml(el, html)) return;
  el.scrollTop = sc;
  // 只有切换页面才播放入场淡入；数据刷新时不播，否则整页每 2.2s 淡一次＝闪屏
  if (S.page !== S.animPage) {
    S.animPage = S.page;
    const first = el.firstElementChild;
    if (first) first.classList.add('anim-in');
  }
}

// ---------- 总览 ----------

function renderOnboard() {
  return `
  <div class="onboard page">
    <div class="ob-hero">
      <div class="hero-line"><span class="bar"></span> FlowLens Codex · 本地控制平面</div>
      <h1>给你的 Codex 装上<br/><span class="ob-grad">记忆与指挥部</span></h1>
      <p>项目、任务看板、角色分工、分层记忆、审批收件箱与交接包，全部落在你自己的机器上。</p>
      <div class="ob-cta">
        <button class="btn primary lg" data-act="new-project">${IC.plus} 登记第一个项目</button>
        <button class="btn ghost lg" data-act="nav" data-page="settings">${IC.settings} 先看看设置</button>
      </div>
    </div>
    <div class="feats">
      <div class="feat"><span class="fnum">01</span><b>记得住</b>分层记忆 + 每次尝试生成交接包，下一轮不用重复讲上下文。</div>
      <div class="feat"><span class="fnum">02</span><b>排得清</b>任务看板、父子依赖、独立 git worktree 与单并发调度。</div>
      <div class="feat"><span class="fnum">03</span><b>管得住</b>审批收件箱、验证门禁、成本归因与全链路审计。</div>
    </div>
  </div>`;
}

function hashStr(s) {
  let h = 0;
  const str = String(s || '');
  for (let i = 0; i < str.length; i++) h = (h * 31 + str.charCodeAt(i)) | 0;
  return Math.abs(h);
}

function doneRatio(tasks) {
  const list = tasks || [];
  const total = list.length;
  const done = list.filter((t) => t.status === 'done').length;
  return { total, done, pct: total ? Math.round((done / total) * 100) : 0 };
}

// 长路径只留尾部两段，避免在窄卡片里被截成“…l..”
function shortPath(p) {
  const s = String(p || '');
  if (!s) return '';
  const parts = s.replace(/\\/g, '/').split('/').filter(Boolean);
  if (parts.length <= 2) return s;
  return '…/' + parts.slice(-2).join('/');
}

const DONUT_GROUPS = [
  { k: 'running', label: '运行中' },
  { k: 'review', label: '待验收' },
  { k: 'done', label: '已完成' },
  { k: 'todo', label: '待办 / 就绪' },
  { k: 'blocked', label: '阻塞' },
];

function donutGroups(tasks) {
  const g = { running: 0, review: 0, done: 0, todo: 0, blocked: 0 };
  for (const t of (tasks || [])) {
    if (t.status === 'running') g.running++;
    else if (t.status === 'review') g.review++;
    else if (t.status === 'done') g.done++;
    else if (t.status === 'blocked') g.blocked++;
    else if (t.status === 'todo' || t.status === 'ready') g.todo++;
  }
  return DONUT_GROUPS.map((x) => ({ ...x, n: g[x.k] }));
}

function donutSvg(groups, total) {
  const size = 132, sw = 14, r = (size - sw) / 2, c = 2 * Math.PI * r;
  const live = groups.filter((g) => g.n > 0);
  const gap = live.length > 1 ? 5 : 0;
  let acc = 0;
  const segs = live.map((g) => {
    const frac = g.n / total;
    const len = Math.max(frac * c - gap, 1.5);
    const off = -acc * c;
    acc += frac;
    return `<circle class="dseg d-${g.k}" cx="${size / 2}" cy="${size / 2}" r="${r}" stroke-dasharray="${len.toFixed(1)} ${(c - len).toFixed(1)}" stroke-dashoffset="${off.toFixed(1)}"/>`;
  }).join('');
  return `<svg width="${size}" height="${size}" viewBox="0 0 ${size} ${size}"><circle class="dtrack" cx="${size / 2}" cy="${size / 2}" r="${r}"/>${segs ? `<g transform="rotate(-90 ${size / 2} ${size / 2})">${segs}</g>` : ''}</svg>`;
}

// 近 7 天活动量柱状图：按本地日期把审计事件分桶，只画真实数据
function weekBarsHtml(acts) {
  const now = new Date();
  const days = [];
  for (let i = 6; i >= 0; i--) {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() - i);
    days.push({ d, n: 0 });
  }
  const keyOf = (d) => `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
  const idx = new Map(days.map((x, i) => [keyOf(x.d), i]));
  for (const a of (acts || [])) {
    if (!a.at) continue;
    const i = idx.get(keyOf(new Date(a.at * 1000)));
    if (i !== undefined) days[i].n++;
  }
  const max = Math.max(1, ...days.map((x) => x.n));
  const wd = '日一二三四五六';
  const total = days.reduce((s, x) => s + x.n, 0);
  const bars = days.map((x, i) => {
    const pct = Math.round((x.n / max) * 100);
    const cls = `${x.n === max && x.n > 0 ? ' hot' : ''}${i === 6 ? ' today' : ''}`;
    return `<div class="wbar${cls}" title="${x.d.getMonth() + 1}月${x.d.getDate()}日 · ${x.n} 条事件"><div class="n">${x.n || ''}</div><div class="btrack"><i style="height:${Math.max(pct, 5)}%"></i></div><div class="d">${wd[x.d.getDay()]}</div></div>`;
  }).join('');
  return `<div class="glass week-card">
    <div class="card-head"><div class="card-title"><span class="dot"></span>近 7 天活动</div><span class="chip">${total} 条</span></div>
    <div class="wbars">${total ? bars : '<div class="page-sub" style="margin:auto 0">最近 7 天没有活动记录</div>'}</div>
    <div class="week-foot"><span>每天的事件条数</span><span>总计 <b>${total}</b></span></div>
  </div>`;
}

// 大时钟：只写 textContent，不进定时重建的 HTML，避免每 2.2s 重写整页
function updateClock() {
  const t = document.getElementById('heroTime');
  if (!t) return;
  const d = new Date();
  const p = (n) => String(n).padStart(2, '0');
  t.textContent = `${p(d.getHours())}:${p(d.getMinutes())}`;
  const sec = document.getElementById('heroSec');
  if (sec) sec.textContent = `:${p(d.getSeconds())}`;
  const dt = document.getElementById('heroDate');
  if (dt) dt.textContent = `${d.getFullYear()} 年 ${d.getMonth() + 1} 月 ${d.getDate()} 日 · 星期${'日一二三四五六'[d.getDay()]}`;
}

async function maybeRunSchedules() {
  const now = Date.now();
  if (S.lastSchCheck && now - S.lastSchCheck < 60000) return;
  S.lastSchCheck = now;
  try {
    const r = await inv('run_due_schedules');
    const ran = (r && r.ran) || [];
    if (ran.length) {
      toast(`定时计划已执行 ${ran.length} 项`, 'ok');
      S.settings = await inv('settings_info');
      if (S.page === 'settings' && S.projectId) S.schedules = await inv('list_schedules', { project_id: S.projectId });
      S.boot = await inv('bootstrap');
      if (S.projectId) S.tasks = await inv('list_tasks', { project_id: S.projectId });
    }
  } catch (e) { console.error(e); }
}

function syncNewAlerts() {
  const list = (S.alertsData && S.alertsData.alerts) || [];
  S.seenAlerts = S.seenAlerts || new Set();
  for (const a of list) {
    const key = `${a.type}:${a.id}:${a.run_id || ''}`;
    if (S.seenAlerts.has(key)) continue;
    S.seenAlerts.add(key);
    if (a.type === 'stuck') toast(`疑似卡死：${a.title} 已静默 ${a.minutes} 分钟`, 'err');
    else if (a.type === 'blocked_timeout') toast(`阻塞超时：${a.title} 已阻塞 ${a.minutes} 分钟`, 'err');
    else if (a.type === 'approval_timeout') toast(`审批超时：${a.title || a.task_id} 已等待 ${a.minutes} 分钟`, 'err');
  }
}

function overviewAlerts() {
  const list = (S.alertsData && S.alertsData.alerts) || [];
  if (!list.length) return '';
  const label = { stuck: '疑似卡死', blocked_timeout: '阻塞超时', approval_timeout: '审批超时' };
  return `<div class="glass need-card"><div class="card-head"><div class="card-title"><span class="dot warn"></span>需要处理 <span class="chip red">${list.length}</span></div></div>
    ${list.map((a) => `<div class="need-row"><span class="need-ico">!</span><div class="need-main"><div class="need-title">${esc(a.title || a.task_id)}</div><div class="need-sub">${label[a.type] || a.type} · 已持续 ${a.minutes} 分钟</div></div><div class="need-acts"><button class="btn ghost sm" data-act="ack-alert" data-key="${esc(a.key || '')}">忽略</button><button class="btn sm" data-act="open-task" data-id="${esc(a.task_id)}">查看</button></div></div>`).join('')}</div>`;
}

function milestoneCard() {
  const ms = S.milestones || [];
  if (!ms.length) return `<div class="glass ms-card ms-empty"><div class="ms-top"><b>里程碑</b><span class="ms-meta">还没有里程碑，用它把任务归成一段交付目标</span><button class="btn ghost sm" data-act="new-milestone">新建里程碑</button></div></div>`;
  return `<div class="glass ms-card"><div class="card-head"><div class="card-title"><span class="dot"></span>里程碑</div><div class="card-tools"><button class="btn ghost sm" data-act="new-milestone">新建里程碑</button></div></div>
    ${ms.map((m) => `<div class="ms-row"><div class="ms-top"><b>${esc(m.title)}</b>${m.due_at ? `<span class="chip">${esc(new Date(m.due_at * 1000).toLocaleDateString('zh-CN'))}</span>` : ''}<span class="ms-meta">${m.task_done}/${m.task_total} 完成${m.task_blocked ? ` · ${m.task_blocked} 阻塞` : ''}</span><span class="ms-pct">${m.progress_pct}%</span><button class="btn ghost sm danger-text" data-act="del-milestone" data-id="${esc(m.id)}">删除</button></div><div class="ms-bar"><i style="width:${m.progress_pct}%"></i></div></div>`).join('')}</div>`;
}

function fingerprintCard() {
  const cs = (S.fingerprints && S.fingerprints.clusters) || [];
  if (!cs.length) return '';
  return `<div class="glass fp-card"><div class="card-head"><div class="card-title"><span class="dot"></span>失败指纹</div><div class="card-tools"><button class="btn ghost sm" data-act="gen-report" data-days="1">日报</button><button class="btn ghost sm" data-act="gen-report" data-days="7">周报</button><button class="btn ghost sm" data-act="project-health">项目体检</button><span class="chip">${cs.length} 类</span></div></div>
    ${cs.slice(0, 6).map((c) => `<div class="fp-row"><div class="fp-reason"><b class="fp-n">×${c.count}</b><span>${esc(c.reason)}</span></div><div class="fp-tasks">${(c.tasks || []).map((t) => `<button class="chip linkchip" data-act="open-task" data-id="${esc(t.id)}">${esc(t.title)}</button>`).join('')}</div></div>`).join('')}</div>`;
}

function renderOverview() {
  if (!S.projects.length) return renderOnboard();
  const b = S.boot;
  const p = project();
  const ar = b.active_run;
  const counts = b.counts || {};
  const readyNext = (S.tasks || []).find((t) => t.status === 'ready') || (S.tasks || []).find((t) => t.status === 'todo');
  const dr = doneRatio(S.tasks);
  const groups = donutGroups(S.tasks);
  const donutTotal = groups.reduce((a, g) => a + g.n, 0);

  const fpCard = fingerprintCard();
  const ins = b.insights || {};
  const statsHtml = `
  <div class="stats">
    <div class="glass stat c1"><div class="v">${counts.running || 0}<small>/ ${b.wip_limit ?? 1} WIP</small></div><div class="k">${IC.pulse} 运行中</div></div>
    <div class="glass stat c2"><div class="v">${counts.review || 0}<small>个任务</small></div><div class="k">${IC.checkcircle} 待验收</div></div>
    <div class="glass stat c3"><div class="v">${b.done_today || 0}<small>个任务</small></div><div class="k">${IC.check} 今日完成</div></div>
    <div class="glass stat c4"><div class="v">${b.pending_memories || 0}<small>待审校</small></div><div class="k">${IC.brain} 候选记忆</div></div>
    <div class="glass stat c5"><div class="v">${fmtNum(ins.tokens_total || 0)}<small>缓存 ${fmtNum(ins.tokens_cached || 0)}</small></div><div class="k">${IC.tokens} 累计 tokens</div></div>
  </div>`;

  const insightCard = `
  <div class="glass insight-card">
    <div class="card-head"><div class="card-title"><span class="dot"></span>执行洞察</div><span class="chip">累计 ${ins.runs_total || 0} 次运行</span><button type="button" class="btn sm ghost" style="margin-left:auto" data-act="usage-detail">耗时与用量明细</button></div>
    <div class="ins-grid">
      <div class="ins-item"><b>${ins.verify_rate ?? 0}%</b><span>验证通过率（${ins.verify_ok || 0}/${ins.verify_total || 0}）</span></div>
      <div class="ins-item"><b>${ins.runs_total ? fmtDuration(ins.avg_duration_secs || 0) : '—'}</b><span>平均运行时长</span></div>
      <div class="ins-item"><b>${ins.self_fix_rounds || 0}</b><span>自修轮次</span></div>
      <div class="ins-item"><b>${ins.approvals_auto || 0}</b><span>自动放行审批</span></div>
    </div>
  </div>`;

  const heroCard = `
  <div class="glass hero-card">
    <div class="hero-left">
      <div class="eyebrow" id="heroDate"></div>
      <div class="hero-time-row"><div class="hero-time" id="heroTime"></div><div class="hero-sec" id="heroSec"></div></div>
      <div class="hero-meta">
        <span class="chip ${ar ? 'cyan' : 'lime'}">${ar ? '引擎运行中' : '引擎待命'}</span>
        <span class="chip">WIP ${counts.running || 0}/${b.wip_limit ?? 1}</span>
        <span class="chip">自动派发 ${b.auto_dispatch ? '开' : '关'}</span>
      </div>
    </div>
    <div class="hero-proj">
      <div class="hp-top"><span class="chip cyan">当前项目</span></div>
      <div class="hp-name">${esc(p?.name || '—')}</div>
      <div class="hp-path" title="${esc(p?.repo_path || '')}">${esc(shortPath(p?.repo_path || ''))}</div>
      <div class="pbar"><i style="width:${dr.pct}%"></i></div>
      <div class="hp-foot">${dr.total ? `<span>已完成 <b>${dr.done}</b> / ${dr.total}</span><b>${dr.pct}%</b>` : '<span>还没有任务</span><b>去看板建第一张</b>'}</div>
    </div>
  </div>`;

  const donutCard = `
  <div class="glass donut-card">
    <div class="card-head"><div class="card-title"><span class="dot"></span>任务分布</div><span class="chip">共 ${donutTotal} 个</span></div>
    <div class="donut-wrap">
      <div class="donut-svg">${donutSvg(groups, donutTotal)}<div class="donut-center"><b>${donutTotal}</b><span>${donutTotal ? '任务' : '暂无任务'}</span></div></div>
      <div class="dlegend">
        ${donutTotal ? groups.map((g) => `<div class="dl ${g.n ? '' : 'zero'}"><i class="k-${g.k}"></i><span>${g.label}</span><b>${g.n}</b></div>`).join('') : '<div class="dl zero"><span>看板里还没有任务，建一张就能看到分布</span></div>'}
      </div>
    </div>
  </div>`;

  let runHtml = '';
  if (ar) {
    const lastAgent = S.live.runId === ar.id ? S.live.text : (() => {
      if (!S.activeDetail) return '';
      const ev = (S.activeDetail.events || []).find((e) => e.kind === 'item' && e.payload?.type === 'agentMessage' && e.payload?.text);
      return ev ? ev.payload.text : '';
    })();
    runHtml = `
    <div class="run-info">
      <div class="run-title">${esc(ar.title || ar.task_id)}</div>
      <div class="run-meta">
        ${statusPill('running')}
        <span class="chip cyan mono">${esc(ar.id)}</span>
        <span class="chip">${esc(RUN_STATUS[ar.status] || ar.status)}</span>
      </div>
      <div class="kv">
        <div class="item"><div class="kk">已运行</div><div class="vv" id="elapsed" data-start="${ar.started_at || 0}"></div></div>
        <div class="item"><div class="kk">输入 tokens</div><div class="vv">${fmtNum(ar.tokens_in)}</div></div>
        <div class="item"><div class="kk">输出 tokens</div><div class="vv">${fmtNum(ar.tokens_out)}</div></div>
        <div class="item"><div class="kk">缓存命中</div><div class="vv">${fmtNum(ar.tokens_cached)}</div></div>
      </div>
    </div>
    <div class="live-feed" id="liveFeed">${lastAgent ? esc(lastAgent.slice(-1400)) + '<span class="cursor"></span>' : '<span style="color:var(--muted)">等待引擎输出…</span>'}</div>
    <div class="run-actions">
      <button class="btn danger sm" data-act="interrupt" data-run="${esc(ar.id)}">${IC.stop} 中断运行</button>
      <button class="btn ghost sm" data-act="open-task" data-id="${esc(ar.task_id)}">${IC.folder} 任务详情</button>
    </div>`;
  } else {
    runHtml = `
    <div class="run-info">
      <div class="run-title">引擎待命</div>
      <div class="run-meta"><span class="chip lime">空闲</span><span class="chip">并发 ${b.wip_global ?? 2} / 单项目 ${b.wip_per_project ?? 1}</span></div>
      ${readyNext ? `<div class="idle-next"><div class="next-card"><span>下一个可派发：<b>${esc(readyNext.title)}</b></span><button class="btn primary sm" data-act="dispatch" data-id="${esc(readyNext.id)}">${IC.send} 派发</button></div></div>` : `<div class="page-sub" style="margin-top:6px">当前项目没有待派发的任务，去 <a href="#" data-act="nav" data-page="board">任务看板</a> 建一个。</div>`}
    </div>`;
  }

  const runCard = `
  <div class="glass run-card">
    <div class="card-head"><div class="card-title"><span class="dot ${ar ? '' : 'off'}"></span>${ar ? '当前运行' : '运行面板'}</div>${ar ? `<button class="btn sm ghost" data-act="open-task" data-id="${esc(ar.task_id)}">查看详情 →</button>` : ''}</div>
    ${runHtml}
  </div>`;

  const acts = (S.activity || []).slice(0, 16).map((a) => {
    const ic = KIND_ICON[a.kind] || '•';
    return `<div class="act" ${a.task_id ? `data-act="open-task" data-id="${esc(a.task_id)}"` : ''}>
      <div class="ic">${ic}</div>
      <div class="body"><div class="t1">${esc(a.task_title || '系统')} · ${esc(describeEvent(a.kind, a.payload))}</div><div class="t2">${esc(a.kind)} · ${esc(a.actor)}</div></div>
      <div class="time">${esc(relTimeStable(a.at))}</div>
    </div>`;
  }).join('') || '<div class="empty">还没有活动记录</div>';

  const actCard = `<div class="glass act-card"><div class="card-head"><div class="card-title"><span class="dot ok"></span>最近动态</div><button class="btn sm ghost" data-act="nav" data-page="activity">全部 →</button></div><div class="act-list">${acts}</div></div>`;

  return `
  <div class="page">
    <div class="hero-line"><span class="bar"></span> 项目 · ${esc(p?.name || '')}</div>
    <div class="page-head">
      <div><h1 class="page-title">指挥<span class="grad">中心</span></h1><div class="page-sub">${esc(p?.description || '盯着引擎、批着审批、验收成果')}</div></div>
      <div class="head-actions">
        <label class="toggle" title="一个任务验收通过后自动派发下一个可派发任务"><input type="checkbox" id="autoToggle" ${b.auto_dispatch ? 'checked' : ''}/><span class="sw"></span>自动派发</label>
        ${(S.tasks || []).some((t) => t.status === 'review') ? `<button class="btn" data-act="accept-ready">批量验收</button>` : ''}
        <button class="btn primary" data-act="new-task">${IC.plus} 新建任务</button>
      </div>
    </div>
    ${milestoneCard()}
    <div class="ov-hero">${heroCard}${donutCard}${weekBarsHtml(S.activity)}</div>
    ${statsHtml}
    ${overviewAlerts()}
    <div class="ov-main">
      <div class="ov-stack">${runCard}${fpCard}</div>
      <div class="ov-slot">${actCard}</div>
      ${insightCard}
    </div>
  </div>`;
}

// 已运行时长：单独用 1s 定时器写 textContent，不参与整体重建（否则每次刷新都变、整页重绘）
function updateElapsed() {
  const el = document.getElementById('elapsed');
  if (!el) return;
  const st = Number(el.dataset.start || 0);
  if (st > 0) el.textContent = fmtDuration(Math.max(0, Date.now() / 1000 - st));
}

function updateLiveFeed() {
  const el = document.getElementById('liveFeed');
  if (!el || !S.boot?.active_run) return;
  const txt = S.live.runId === S.boot.active_run.id ? S.live.text : '';
  if (!txt) return;
  const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 30;
  el.innerHTML = esc(txt.slice(-1400)) + '<span class="cursor"></span>';
  if (atBottom) el.scrollTop = el.scrollHeight;
}

// ---------- 看板 ----------

function taskCard(t) {
  const roleIcon = ROLE_ICON[t.role_id] || '🤖';
  const parent = t.parent_id ? (S.tasks || []).find((x) => x.id === t.parent_id) : null;
  const st = STATUS[t.status] || STATUS.todo;
  const childInfo = t.child_total > 0 ? `<span class="chip">子 ${t.child_done}/${t.child_total}</span>` : '';
  const tokens = t.last_tokens > 0 ? `<span title="最近一次运行 tokens">${fmtNum(t.last_tokens)} tok</span>` : '';
  return `<div class="tcard ${st.col}" data-act="open-task" data-id="${esc(t.id)}" data-role="${esc(t.role_id || '')}" data-q="${esc(((t.title || '') + ' ' + (t.spec_md || '')).toLowerCase())}">
    ${parent ? `<div class="parent">↳ ${esc(parent.title)}</div>` : ''}
    <div class="tt">${esc(t.title)}</div>
    <div class="tmeta">
      <span class="chip">${roleIcon} ${esc(t.role_name || '开发')}</span>
      ${t.status === 'ready' ? '<span class="chip cyan">就绪</span>' : ''}
      ${t.status === 'blocked' ? '<span class="chip red">阻塞</span>' : ''}
      ${t.status === 'cancelled' ? '<span class="chip">已取消</span>' : ''}
      ${t.archived_at ? '<span class="chip">已归档</span>' : ''}
      ${childInfo}
      ${t.acceptance?.length ? `<span class="chip">${t.acceptance.length} 条验收</span>` : ''}
    </div>
    ${t.status === 'blocked' ? `<div class="tblock" title="${esc(t.blocker_reason || '')}">${esc(String(t.blocker_reason || '已阻塞，可直接重新派发').slice(0, 90))}</div>` : ''}
    <div class="tfoot"><span>${esc(relTimeStable(t.last_run_started || t.created_at))}</span>${tokens}</div>
    ${t.status === 'blocked' ? `<button class="btn primary sm card-retry" data-act="dispatch" data-id="${esc(t.id)}">${IC.send} 重新派发</button>` : ''}
    ${t.status === 'cancelled' && !t.archived_at ? `<button class="btn ghost sm card-retry" data-act="reopen-task" data-id="${esc(t.id)}">${IC.back || IC.send} 移回待办</button>` : ''}
    ${t.archived_at ? `<button class="btn ghost sm card-retry" data-act="unarchive-task" data-id="${esc(t.id)}">取消归档</button>` : ''}
    ${(t.status === 'done' || t.status === 'cancelled') && !t.archived_at ? `<button class="btn ghost sm card-retry" data-act="archive-task" data-id="${esc(t.id)}">归档</button>` : ''}
  </div>`;
}

function renderBoard() {
  if (!S.projects.length) return renderOnboard();
  if (!S.tasks.length) {
    return `<div class="page"><div class="page-head"><div><h1 class="page-title">任务<span class="grad">看板</span></h1><div class="page-sub">还没有任务，建第一张卡开始跑</div></div><div class="head-actions"><button class="btn ghost" data-act="templates">模板</button><button class="btn primary" data-act="new-task">${IC.plus} 新建任务</button></div></div>
    <div class="glass empty" style="padding:70px 20px"><div style="font-size:34px;margin-bottom:10px">🗂</div>看板是空的。点右上角「新建任务」。</div></div>`;
  }
  const q = (S.boardQ || '').trim().toLowerCase();
  const rq = S.boardRole || '';
  const shown = S.tasks.filter((t) => {
    if (rq && t.role_id !== rq) return false;
    if (q && !((t.title || '') + ' ' + (t.spec_md || '')).toLowerCase().includes(q)) return false;
    return true;
  });
  const sorted = sortTasksByTree(shown);
  const cols = groupBoard(sorted);
  const defs = [
    ['todo', '待办 / 就绪'], ['running', '运行中'], ['review', '待验收'], ['done', '已完成'], ['blocked', '阻塞'], ['cancelled', '已取消'], ['archived', '已归档'],
  ];
  const roleChips = [`<button class="chipbtn ${!rq ? 'on' : ''}" data-act="board-role" data-role="">全部角色</button>`]
    .concat((S.roles || []).map((r) => `<button class="chipbtn ${rq === r.id ? 'on' : ''}" data-act="board-role" data-role="${esc(r.id)}">${ROLE_ICON[r.id] || '🤖'} ${esc(r.name)}</button>`)).join('');
  const html = defs.map(([k, label]) => {
    const items = cols[k] || [];
    return `<div class="col col-${k}"><div class="col-head"><span class="cdot"></span>${label}<span class="n">${items.length}</span></div>
      <div class="col-body">${items.map(taskCard).join('') || '<div class="col-empty">— 空 —</div>'}</div></div>`;
  }).join('');
  const sub = (q || rq) ? `筛出 ${shown.length} / ${S.tasks.length} 个任务` : `${S.tasks.length} 个任务`;
  return `<div class="page" style="max-width:none">
    <div class="page-head"><div><h1 class="page-title">任务<span class="grad">看板</span></h1><div class="page-sub">${sub} · 点击卡片打开详情与交接包</div></div>
    <div class="head-actions"><button class="btn ghost" data-act="templates">模板</button><button class="btn primary" data-act="new-task">${IC.plus} 新建任务</button></div></div>
    <div class="board-bar">
      <input id="boardSearch" class="inp board-search" placeholder="搜索任务标题 / 简报…" value="${esc(S.boardQ || '')}" />
      <div class="role-chips">${roleChips}</div>
    </div>
    <div class="board">${html}</div></div>`;
}

// ---------- 审批 ----------

function renderQuestionFields(a) {
  const req = (() => { try { return typeof a.request === 'string' ? JSON.parse(a.request) : a.request; } catch { return null; } })();
  const qs = (req && Array.isArray(req.questions)) ? req.questions : [];
  if (!qs.length) return `<div class="hint">问题数据为空，可直接回空答案。</div>`;
  return qs.map((q, i) => {
    const qid = String(q.id || ('q' + i));
    const opts = (q.options || []).map((o, k) => {
      const label = typeof o === 'string' ? o : (o.label || '');
      const desc = typeof o === 'object' ? (o.description || '') : '';
      return `<label style="display:block;margin:3px 0"><input type="radio" name="q_${esc(a.id)}_${esc(qid)}" value="${esc(label)}" data-qgroup="${esc(qid)}" /> ${esc(label)}${desc ? ` <span class="hint">${esc(desc)}</span>` : ''}</label>`;
    }).join('');
    return `<div class="q-field" data-qgroup="${esc(qid)}" style="margin:8px 0;padding:8px;border:1px solid var(--border);border-radius:8px">
      ${q.header ? `<div class="chip" style="margin-bottom:4px">${esc(q.header)}</div>` : ''}
      <div style="font-weight:500;margin-bottom:4px">${esc(q.question || '')}</div>
      ${opts}
      <input class="inp q-other" data-qother="${esc(qid)}" placeholder="其他/补充回答（选填）" ${q.isSecret ? 'type="password"' : ''} />
    </div>`;
  }).join('');
}
function renderApprovals() {
  if (!S.projects.length) return renderOnboard();
  const all = S.approvals || [];
  const pending = all.filter((a) => a.status === 'pending');
  const hist = all.filter((a) => a.status !== 'pending').slice(0, 30);
  const pendHtml = pending.map((a) => {
    const summary = summarizeApproval(a.kind, a.request);
    const klabel = APPROVAL_KIND[a.kind] || a.kind;
    return `<div class="appr pending">
      <div class="ah"><span class="chip amber">${IC.approvals} 待审批</span><span class="chip ${a.risk === 'high' ? 'red' : 'amber'}">${a.risk === 'high' ? '高风险' : '中风险'}</span><span class="chip">${klabel}</span><span class="t">${esc(a.task_title || a.task_id)}</span><span class="chip mono" style="margin-left:auto">${esc(a.id)}</span></div>
      <pre>${esc(summary)}</pre>
      ${a.kind === 'question' ? `<div class="q-box">${renderQuestionFields(a)}<div class="aa"><button class="btn primary sm" data-act="answer-question" data-id="${esc(a.id)}">提交回答</button><button class="btn ghost sm" data-act="open-task" data-id="${esc(a.task_id)}">查看任务 →</button></div></div>` : `<div class="aa">
        <button class="btn good sm" data-act="approve" data-id="${esc(a.id)}" data-decision="accept">${IC.check} 允许一次</button>
        <button class="btn sm" data-act="approve" data-id="${esc(a.id)}" data-decision="acceptForSession">本会话允许</button>
        <button class="btn danger sm" data-act="approve" data-id="${esc(a.id)}" data-decision="decline">${IC.x} 拒绝</button>
        <button class="btn ghost sm" data-act="open-task" data-id="${esc(a.task_id)}">查看任务 →</button>
      </div>`}
    </div>`;
  }).join('') || `<div class="glass empty" style="padding:50px 20px"><div style="font-size:30px;margin-bottom:8px">🛡️</div>没有待审批的请求。引擎请求执行命令或改文件时，会停在这里等你拍板。</div>`;

  const histHtml = hist.map((a) => `<div class="run-item" style="margin-bottom:7px">
      <div class="rt"><span class="chip ${a.status === 'denied' ? 'red' : 'lime'}">${esc(approvalStatusLabel(a.status))}</span><span class="chip">${esc(a.kind)}</span><span style="font-weight:500;font-size:12.5px">${esc(a.task_title || a.task_id)}</span><span style="margin-left:auto;font-family:var(--mono);font-size:11px;color:var(--muted)">${esc(clockTime(a.created_at))}</span></div>
    </div>`).join('') || '<div class="empty">暂无历史</div>';

  return `<div class="page">
    <div class="page-head"><div><h1 class="page-title">审批<span class="grad">收件箱</span></h1><div class="page-sub">${pending.length} 条待处理 · 人工拍板后引擎才继续</div></div></div>
    ${pendHtml}
    <div class="sect" style="margin-top:26px"><h4>历史记录</h4>${histHtml}</div>
  </div>`;
}

// ---------- 项目管理 ----------

// 项目封面：低饱和渐变 + 几何线稿，按项目 id 稳定取一种
function thumbSvg(v) {
  const art = [
    '<circle cx="118" cy="74" r="56"/><circle cx="118" cy="74" r="35"/><circle cx="118" cy="74" r="15"/>',
    '<path d="M18 112L108 22M48 126L124 50M84 136L136 84M112 140L140 112"/>',
    '<path d="M0 68c22-20 44-20 66 0s44 20 66 0 44-20 68 0"/><path d="M0 94c22-20 44-20 66 0s44 20 66 0 44-20 68 0"/>',
    '<g class="filldot"><circle cx="36" cy="34" r="5"/><circle cx="78" cy="34" r="5"/><circle cx="120" cy="34" r="5"/><circle cx="162" cy="34" r="5"/><circle cx="36" cy="76" r="5"/><circle cx="78" cy="76" r="5"/><circle cx="120" cy="76" r="5"/><circle cx="162" cy="76" r="5"/><circle cx="36" cy="118" r="5"/><circle cx="78" cy="118" r="5"/><circle cx="120" cy="118" r="5"/><circle cx="162" cy="118" r="5"/></g>',
    '<ellipse cx="110" cy="74" rx="62" ry="34"/><path d="M48 74h124M110 40v68"/>',
    '<path d="M98 26l56 92H42z"/><circle cx="140" cy="44" r="17"/>',
    '<path d="M0 34h200M0 62h200M0 90h200M0 118h200M38 0v140M88 0v140M138 0v140M180 0v140"/>',
  ];
  return `<svg class="part" viewBox="0 0 200 140" preserveAspectRatio="xMaxYMax slice" aria-hidden="true">${art[v % art.length]}</svg>`;
}

function renderProjects() {
  const ps = S.projects || [];
  const sum = (k) => ps.reduce((a, p) => a + (p[k] || 0), 0);
  const strip = `<div class="stats">
    <div class="glass stat c1"><div class="v">${ps.length}<small>个仓库</small></div><div class="k">${IC.folder} 项目总数</div></div>
    <div class="glass stat c2"><div class="v">${sum('task_running')}<small>个运行中</small></div><div class="k">${IC.pulse} 在跑任务</div></div>
    <div class="glass stat c3"><div class="v">${sum('task_done')}<small>个已完成</small></div><div class="k">${IC.check} 累计完成</div></div>
    <div class="glass stat c4"><div class="v">${sum('task_review')}<small>个待验收</small></div><div class="k">${IC.checkcircle} 等待验收</div></div>
  </div>`;
  const cards = ps.map((p) => {
    const cur = p.id === S.projectId;
    const conv = (p.conventions_md || '').trim();
    const total = p.task_total || 0;
    const done = p.task_done || 0;
    const pct = total ? Math.round((done / total) * 100) : 0;
    const v = hashStr(p.id) % 7;
    const last = p.last_activity_at ? `最近活动 ${relTimeStable(p.last_activity_at)}` : '还没有活动';
    return `<div class="pcard glass ${cur ? 'cur' : ''}">
      <div class="pthumb v${v}">${thumbSvg(v)}${cur ? '<span class="pcur">当前项目</span>' : ''}</div>
      <div class="pbody">
        <div class="prow1"><span class="pname">${esc(p.name)}</span><span class="chip ${p.repo_ok ? 'lime' : 'red'}">${p.repo_ok ? '仓库可用' : '仓库不可用'}</span></div>
        <div class="pdesc">${esc(p.description || '（未填写描述）')}</div>
        <div class="ppath" title="${esc(p.repo_path)}">${esc(p.repo_path)}</div>
        <div class="pbar-row"><div class="pbar"><i style="width:${pct}%"></i></div><span class="ppct">${pct}%</span></div>
        <div class="pstats">
          <div><span>任务</span><b>${total}</b></div>
          <div><span>进行中</span><b class="${p.task_running ? 'hot' : ''}">${p.task_running || 0}</b></div>
          <div><span>待验收</span><b class="${p.task_review ? 'warm' : ''}">${p.task_review || 0}</b></div>
          <div><span>已完成</span><b class="ok">${done}</b></div>
          <div><span>阻塞</span><b class="${p.task_blocked ? 'bad' : ''}">${p.task_blocked || 0}</b></div>
          <div><span>待审批</span><b class="${p.pending_approvals ? 'warm' : ''}">${p.pending_approvals || 0}</b></div>
          <div><span>记忆</span><b title="生效 ${p.mem_active || 0} · 候选 ${p.mem_candidate || 0}">${p.mem_active || 0}<small>+${p.mem_candidate || 0}</small></b></div>
        </div>
        <div class="pmeta">
          <span class="chip">分支 ${esc(p.default_branch || 'main')}</span>
          <span class="chip">${esc(last)}</span>
          <span class="chip">登记于 ${esc(clockTime(p.created_at))}</span>
          ${p.build_cmd ? `<span class="chip mono">构建 ${esc(p.build_cmd)}</span>` : ''}
          ${p.test_cmd ? `<span class="chip mono">验证 ${esc(p.test_cmd)}</span>` : ''}
        </div>
        ${conv ? `<details><summary>项目规约</summary><div class="prose">${esc(conv)}</div></details>` : ''}
        <div class="pacts">
          ${cur ? '<span class="chip cyan">当前项目</span>' : `<button class="btn sm primary" data-act="use-project" data-id="${esc(p.id)}">进入项目</button>`}
          <span class="sp"></span>
          <button class="btn sm ghost" data-act="edit-project" data-id="${esc(p.id)}">${IC.edit} 编辑</button>
          <button class="btn sm ghost" data-act="delete-project" data-id="${esc(p.id)}" style="color:var(--bad)">${IC.trash} 删除</button>
        </div>
      </div>
    </div>`;
  }).join('');
  return `<div class="page">
    <div class="page-head"><div><h1 class="page-title">项目<span class="grad">管理</span></h1><div class="page-sub">${ps.length} 个项目 · 每个项目绑定一个本地 git 仓库、一套规约和默认验证命令</div></div>
    <div class="head-actions"><button class="btn primary" data-act="new-project">${IC.plus} 新建项目</button></div></div>
    ${ps.length ? `${strip}<div class="pgrid">${cards}</div>` : `<div class="glass empty" style="padding:60px 20px"><div style="font-size:30px;margin-bottom:8px">📁</div>还没有项目。点右上角「新建项目」登记第一个。</div>`}
  </div>`;
}

// ---------- 记忆 ----------

function renderMemory() {
  if (!S.projects.length) return renderOnboard();
  const counts = { candidate: 0, active: 0, rejected: 0, expired: 0 };
  for (const m of S.memories) counts[m.status] = (counts[m.status] || 0) + 1;
  const mq = (S.memQ || '').trim().toLowerCase();
  const list = S.memories.filter((m) => (S.memFilter === 'all' || m.status === S.memFilter) && (!mq || ((m.title || '') + ' ' + (m.content || '')).toLowerCase().includes(mq)));
  const filters = [['candidate', `候选 ${counts.candidate || 0}`], ['active', `生效中 ${counts.active || 0}`], ['all', `全部 ${S.memories.length}`], ['rejected', `已拒绝 ${counts.rejected || 0}`]];
  const cards = list.map((m) => {
    const acts = m.status === 'candidate'
      ? `<button class="btn good xs" data-act="mem-status" data-id="${esc(m.id)}" data-status="active">${IC.check} 采纳生效</button><button class="btn danger xs" data-act="mem-status" data-id="${esc(m.id)}" data-status="rejected">拒绝</button>`
      : m.status === 'active'
        ? `<button class="btn ghost xs" data-act="mem-status" data-id="${esc(m.id)}" data-status="expired">停用</button>`
        : `<button class="btn ghost xs" data-act="mem-status" data-id="${esc(m.id)}" data-status="candidate">放回候选</button>`;
    return `<div class="mem ${esc(m.status)}">
      <div class="mh"><span class="chip ${m.status === 'candidate' ? 'amber' : m.status === 'active' ? 'cyan' : ''}">${memKindLabel(m.kind)}</span><span class="mtitle">${esc(m.title)}</span>${m.pinned ? '<span class="chip pink">置顶</span>' : ''}</div>
      <div class="mcontent">${esc(m.content)}</div>
      <div class="mfoot"><span>${m.scope === 'global' ? '全局' : '项目'}</span><span>置信 ${Math.round((m.confidence || 0) * 100)}%</span><span>被引用 ${m.use_count || 0} 次</span><span>有效分 ${Number(m.decay_score || 0).toFixed(2)}</span>${m.supersedes_id ? '<span class="chip violet">取代旧版本</span>' : ''}<span>${esc(relTimeStable(m.updated_at || m.created_at))}</span></div>
      <div class="macts">${acts}</div>
    </div>`;
  }).join('') || `<div class="glass empty" style="grid-column:1/-1;padding:50px 20px">这里空着。候选记忆可从任务交接包里一键沉淀，或点右上角手动添加。</div>`;

  return `<div class="page">
    <div class="page-head"><div><h1 class="page-title">记忆<span class="grad">库</span></h1><div class="page-sub">先进候选，人工审校后生效；生效记忆会在派发任务时装入上下文包</div></div>
    <div class="head-actions"><button class="btn ghost" data-act="merge-memories">合并相似候选</button><button class="btn ghost" data-act="import-memory-md">${IC.file || IC.plus} 导入 Markdown</button><button class="btn primary" data-act="new-memory">${IC.plus} 新记忆</button></div></div>
    <div class="filter-row"><input id="memSearch" class="inp board-search" placeholder="搜索记忆标题 / 内容…" value="${esc(S.memQ || '')}" />${filters.map(([k, l]) => `<button class="fchip ${S.memFilter === k ? 'on' : ''}" data-act="mem-filter" data-f="${k}">${l}</button>`).join('')}</div>
    <div class="cards">${cards}</div>
  </div>`;
}

// ---------- B1 命令面板（⌘P / Ctrl+P） ----------

const PAL_CMDS = [
  ['总览', 'overview'], ['任务看板', 'board'], ['对话', 'chat'], ['审批', 'approvals'],
  ['记忆库', 'memory'], ['角色', 'roles'], ['活动', 'activity'], ['设置', 'settings'],
];

function paletteItems() {
  const p = S.palette || {};
  const q = (p.q || '').trim().toLowerCase();
  const out = [];
  for (const [label, page] of PAL_CMDS) {
    if (!q || label.toLowerCase().includes(q) || page.includes(q)) out.push({ type: 'cmd', label, page });
  }
  const res = p.res;
  if (res) {
    for (const t of res.tasks || []) out.push({ type: 'task', id: t.id, label: t.title, sub: `任务 · ${t.project_name || ''} · ${t.status}` });
    for (const m of res.memories || []) out.push({ type: 'memory', id: m.id, label: m.title, sub: `记忆 · ${m.status} · ${String(m.content || '').slice(0, 60)}` });
    for (const pr of res.projects || []) out.push({ type: 'project', id: pr.id, label: pr.name, sub: '项目' });
  }
  return out;
}

function openPalette() {
  S.palette = { open: true, q: '', res: null, idx: 0 };
  renderPalette();
  const el = document.getElementById('paletteInput');
  if (el) el.focus();
}

function closePalette() {
  if (S.palette) S.palette.open = false;
  const w = document.getElementById('paletteWrap');
  if (w) w.innerHTML = '';
}

function renderPalette() {
  const w = document.getElementById('paletteWrap');
  if (!w || !S.palette || !S.palette.open) return;
  w.innerHTML = `<div class="palette-mask" data-act="close-palette"></div><div class="palette glass-strong"><input id="paletteInput" class="palette-inp" placeholder="跳转页面、搜索任务 / 记忆 / 项目…" value="${esc(S.palette.q || '')}" autocomplete="off" /><div id="paletteList" class="palette-list"></div><div class="palette-foot">↑↓ 选择 · Enter 打开 · Esc 关闭</div></div>`;
  renderPaletteResults();
}

function paintPaletteSel() {
  const list = document.getElementById('paletteList');
  if (!list) return;
  for (const el of list.querySelectorAll('.pal-item')) el.classList.toggle('on', Number(el.dataset.idx) === S.palette.idx);
}

function renderPaletteResults() {
  const list = document.getElementById('paletteList');
  if (!list || !S.palette) return;
  const items = paletteItems();
  if (S.palette.idx >= items.length) S.palette.idx = 0;
  list.innerHTML = items.map((it, i) => `<div class="pal-item ${i === S.palette.idx ? 'on' : ''}" data-idx="${i}" data-act="palette-go" data-type="${it.type}" data-id="${esc(it.id || it.page || '')}"><div class="pal-t">${it.type === 'cmd' ? '⌘' : it.type === 'task' ? '▣' : it.type === 'memory' ? '◆' : '▤'} ${esc(it.label)}</div><div class="pal-s">${esc(it.sub || '')}</div></div>`).join('') || '<div class="pal-empty">没有匹配结果</div>';
  const q = (S.palette.q || '').trim();
  if (q && !S.palette.loading) {
    S.palette.loading = true;
    inv('search_all', { q }).then((r) => {
      S.palette.loading = false;
      if (S.palette && S.palette.open && S.palette.q === q) { S.palette.res = r; renderPaletteResults(); }
    }).catch(() => { S.palette.loading = false; });
  }
}

async function paletteGo(it) {
  if (!it) return;
  closePalette();
  if (it.type === 'cmd') { S.page = it.page; await tick(); return; }
  if (it.type === 'task') { S.page = 'board'; await tick(); S.drawerId = it.id; S.drawerTab = 'overview'; S.detail = null; try { S.detail = await inv('task_detail', { task_id: it.id }); renderDrawer(); } catch (e) { toast(e.message || String(e), 'err'); } return; }
  if (it.type === 'memory') { S.page = 'memory'; S.memFilter = 'all'; S.memQ = ''; await tick(); return; }
  if (it.type === 'project') { S.projectId = it.id; localStorage.setItem('flc.project', it.id); S.boot = await inv('bootstrap'); S.page = 'board'; await tick(); return; }
}

// ---------- 角色 ----------

function renderRoles() {
  const roles = S.roles || [];
  return `<div class="page">
    <div class="page-head"><div><h1 class="page-title">角色<span class="grad">团队</span></h1><div class="page-sub">每个角色一套规矩、沙箱与预算，派发任务时直接映射到 Codex 线程参数</div></div></div>
    <div class="cards">${roles.map((r) => `<div class="role">
      <div class="rn"><span class="orb">${ROLE_ICON[r.id] || '🤖'}</span>${esc(r.name)}${r.builtin ? '<span class="chip">内建</span>' : ''}</div>
      <div class="rmis">${esc(r.mission)}</div>
      <div style="display:flex;gap:6px;flex-wrap:wrap">
        <span class="chip ${r.sandbox === 'read-only' ? 'cyan' : 'violet'}">沙箱 ${esc(r.sandbox)}</span>
        <span class="chip amber">审批 ${esc(r.approval_policy)}</span>
        <span class="chip">预算 ${fmtNum(r.budget_tokens)} tok</span>
        <span class="chip mono">${esc(r.id)}</span>
      </div>
      <details><summary>查看角色规约</summary><div class="prose">${esc(r.rules_md)}</div></details>
    </div>`).join('') || '<div class="glass empty">加载中…</div>'}</div>
  </div>`;
}

// ---------- 活动 ----------

function renderPerf() {
  const p = S.perf || { empty: true };
  const pct = (x) => (x == null ? '—' : `${x}%`);
  const dur = (s) => (!s ? '—' : s >= 60 ? `${Math.floor(s / 60)}m ${s % 60}s` : `${s}s`);
  const tok = (n) => (!n ? '0' : n >= 1000000 ? `${(n / 1000000).toFixed(1)}M` : n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n));
  const money = (v) => `$${(Number(v) || 0).toFixed(4)}`;
  const head = `<div class="page-head"><div><h1 class="page-title">绩效<span class="grad">统计</span></h1><div class="page-sub">按角色、模型、项目统计通过率、tokens、成本与耗时${p.route_by_perf ? ' · 按绩效选模型：已开启' : ''}</div></div></div>`;
  if (p.empty) {
    return `<div class="page">${head}<div class="glass pf-card"><div class="empty">还没有运行记录。跑几个任务（或用 <code>flc-cli eval-run</code> 跑评测集）后这里会出现按模型/角色/项目的统计。</div></div></div>`;
  }
  const cards = [
    ['运行次数', p.runs_total],
    ['通过率', pct(p.pass_rate)],
    ['平均耗时', dur(p.avg_duration_secs)],
    ['总 tokens', tok((p.tokens && p.tokens.total) || 0)],
    ['估算成本', money(p.cost_usd)],
    ['自修轮次', p.self_fix || 0],
  ].map(([k, v]) => `<div class="glass pf-kpi"><div class="k">${esc(k)}</div><div class="v">${esc(String(v))}</div></div>`).join('');
  const tbl = (rows, cols) => !rows || !rows.length ? '<div class="empty">暂无数据</div>' :
    `<table class="pf-tbl"><thead><tr>${cols.map((c) => `<th>${esc(c[0])}</th>`).join('')}</tr></thead><tbody>${rows.map((r) => `<tr>${cols.map((c) => `<td>${esc(String(c[1](r)))}</td>`).join('')}</tr>`).join('')}</tbody></table>`;
  const modelCols = [['模型', (r) => r.model], ['运行', (r) => r.runs], ['通过率', (r) => pct(r.pass_rate)], ['输入', (r) => tok(r.tokens && r.tokens.in)], ['输出', (r) => tok(r.tokens && r.tokens.out)], ['成本', (r) => money(r.cost_usd)], ['平均耗时', (r) => dur(r.avg_duration_secs)], ['自修', (r) => r.self_fix || 0]];
  const roleCols = [['角色', (r) => r.name || r.role_id], ['运行', (r) => r.runs], ['通过率', (r) => pct(r.pass_rate)], ['自修', (r) => r.self_fix || 0], ['平均耗时', (r) => dur(r.avg_duration_secs)], ['tokens', (r) => tok(r.tokens && r.tokens.total)]];
  const projCols = [['项目', (r) => r.name || r.project_id], ['运行', (r) => r.runs], ['通过率', (r) => pct(r.pass_rate)], ['成本', (r) => money(r.cost_usd)], ['平均耗时', (r) => dur(r.avg_duration_secs)]];
  const abCols = [['模板', (r) => r.template_id], ['模型', (r) => r.model], ['运行', (r) => r.runs], ['通过率', (r) => pct(r.pass_rate)], ['平均耗时', (r) => dur(r.avg_duration_secs)], ['tokens', (r) => tok(r.tokens && r.tokens.total)]];
  const ev = S.evalReport || { empty: true, items: [] };
  const evs = ev.empty ? '<div class="empty">还没有评测任务。用 flc-cli eval-case-add 添加固定用例，再 eval-run --project <id> --model <模型>。</div>' :
    `<table class="pf-tbl"><thead><tr><th>用例</th><th>模型</th><th>任务</th><th>结果</th></tr></thead><tbody>${ev.items.map((x) => `<tr><td>${esc(x.case)}</td><td>${esc(x.model)}</td><td><a class="pf-link" data-act="open-task" data-id="${esc(x.task_id)}">${esc(x.status)}</a></td><td>${esc(x.verdict)}</td></tr>`).join('')}</tbody></table>`;
  return `<div class="page">${head}
    <div class="pf-kpis">${cards}</div>
    <div class="glass pf-card"><div class="card-head"><div class="card-title">按模型</div></div>${tbl(p.by_model || [], modelCols)}</div>
    <div class="pf-two">
      <div class="glass pf-card"><div class="card-head"><div class="card-title">按角色</div></div>${tbl(p.by_role || [], roleCols)}</div>
      <div class="glass pf-card"><div class="card-head"><div class="card-title">按项目</div></div>${tbl(p.by_project || [], projCols)}</div>
    </div>
    <div class="glass pf-card"><div class="card-head"><div class="card-title">模板 × 模型 A/B 对比</div></div>${tbl(p.ab || [], abCols)}</div>
    <div class="glass pf-card"><div class="card-head"><div class="card-title">评测集结果</div></div>${evs}</div>
  </div>`;
}

function renderActivity() {
  const rows = (S.activity || []).map((a) => `<div class="act" ${a.task_id ? `data-act="open-task" data-id="${esc(a.task_id)}"` : ''}>
    <div class="ic">${KIND_ICON[a.kind] || '•'}</div>
    <div class="body"><div class="t1">${esc(describeEvent(a.kind, a.payload))}</div><div class="t2">${esc(a.task_title || '系统')} · ${esc(a.actor)} · ${esc(a.kind)}</div></div>
    <div class="time">${esc(clockTime(a.at))}</div></div>`).join('') || '<div class="empty">暂无活动</div>';
  return `<div class="page"><div class="page-head"><div><h1 class="page-title">活动<span class="grad">审计</span></h1><div class="page-sub">最近 100 条全链路事件</div></div></div>
    <div class="glass act-wrap">${rows}</div></div>`;
}

// ---------- 任务抽屉 ----------

function renderDrawer() {
  const wrap = document.getElementById('drawerWrap');
  if (!S.drawerId) {
    if (wrap.innerHTML || wrap.className) { wrap.className = ''; wrap.innerHTML = ''; }
    _htmlCache.delete(wrap);
    return;
  }
  // 外壳（遮罩 + 抽屉容器）只建一次：实时事件触发重绘时只换内容，不重放滑入/淡入动画，也不丢滚动位置
  if (!wrap.querySelector('.drawer')) {
    wrap.className = 'open';
    wrap.innerHTML = '<div class="drawer-mask" data-act="close-drawer"></div><div class="drawer"><div class="drawer-head"></div><div class="tabs"></div><div class="drawer-body"></div></div>';
    _htmlCache.delete(wrap);
  }
  const headEl = wrap.querySelector('.drawer-head');
  const tabsEl = wrap.querySelector('.tabs');
  const bodyEl = wrap.querySelector('.drawer-body');
  const d = S.detail;
  if (!d) {
    setHtml(headEl, '<div class="drawer-top"><h2>加载中…</h2><button class="xbtn" data-act="close-drawer">' + IC.x + '</button></div>');
    setHtml(tabsEl, '');
    setHtml(bodyEl, '<div class="empty">加载中…</div>');
    return;
  }
  const t = d.task;
  const evTotal = d.events_total ?? d.events.length;
  const evLabel = evTotal > d.events.length ? `事件 ${d.events.length}/${evTotal}` : `事件 ${evTotal}`;
  const tabs = [['overview', '概览'], ['runs', `运行 ${d.runs.length}`], ['events', evLabel], ['handoff', `交接包 ${d.handoffs.length}`], ['approvals', `审批 ${d.approvals.length}`], ['a2a', `协作${d.delegation ? ' ●' : ''}`]];
  let body = '';
  if (S.drawerTab === 'overview') body = drawerOverview(d);
  else if (S.drawerTab === 'runs') body = drawerRuns(d);
  else if (S.drawerTab === 'events') body = drawerEvents(d);
  else if (S.drawerTab === 'handoff') body = drawerHandoffs(d);
  else if (S.drawerTab === 'a2a') body = drawerA2a(d);
  else body = drawerApprovals(d);

  const st = t.status;
  const activeRun = d.runs.find((r) => ['starting', 'running', 'waiting_approval', 'verifying'].includes(r.status));
  let acts = '';
  if (st === 'todo' || st === 'ready') acts += `<button class="btn primary sm" data-act="dispatch" data-id="${esc(t.id)}">${IC.send} 派发</button>`;
  if (st === 'blocked') acts += `<button class="btn primary sm" data-act="dispatch" data-id="${esc(t.id)}">${IC.send} 重新派发</button>`;
  if (t.archived_at) {
    acts += `<button class="btn ghost sm" data-act="unarchive-task" data-id="${esc(t.id)}">取消归档</button>`;
  } else if (st === 'cancelled') {
    acts += `<button class="btn primary sm" data-act="reopen-task" data-id="${esc(t.id)}">${IC.back || IC.send} 移回待办</button><button class="btn ghost sm" data-act="dispatch" data-id="${esc(t.id)}">${IC.send} 重新派发</button>`;
  }
  if (st === 'running' && activeRun) acts += `<button class="btn danger sm" data-act="interrupt" data-run="${esc(activeRun.id)}">${IC.stop} 中断运行</button>`;
  if (st === 'blocked' || st === 'todo' || st === 'ready' || st === 'review') acts += `<button class="btn ghost sm" data-act="ai-diagnose" data-id="${esc(t.id)}">AI 诊断</button>`;
  if (st === 'todo' || st === 'ready') acts += `<button class="btn ghost sm" data-act="decompose-task" data-id="${esc(t.id)}">一键拆卡</button>`;
  if (st === 'review') acts += `<button class="btn good sm" data-act="accept" data-id="${esc(t.id)}">${IC.check} 验收通过</button><button class="btn danger sm" data-act="reject" data-id="${esc(t.id)}">${IC.x} 打回</button><button class="btn ghost sm" data-act="ai-review" data-id="${esc(t.id)}">AI 预审</button>`;
  if ((d.runs || []).some((r) => r.branch)) {
    acts += t.pr_url
      ? `<button class="btn ghost sm" data-act="pr-refresh" data-id="${esc(t.id)}">刷新 PR</button>`
      : `<button class="btn ghost sm" data-act="pr-create" data-id="${esc(t.id)}">建 PR</button>`;
  }
  acts += `<button class="btn ghost sm" data-act="copy-summary" data-id="${esc(t.id)}">复制摘要</button>`;
  acts += `<button class="btn ghost sm" data-act="export-task" data-id="${esc(t.id)}">${IC.file || IC.download || ''} 导出 .md</button>`;
  if (st !== 'running') acts += `<button class="btn ghost sm" data-act="edit-task" data-id="${esc(t.id)}">${IC.edit || ''} 编辑</button>`;
  acts += `<button class="btn ghost sm" data-act="clone-task" data-id="${esc(t.id)}">复制</button>`;
  acts += `<button class="btn ghost sm" data-act="task-as-template" data-id="${esc(t.id)}">存为模板</button>`;
  if (st !== 'done' && st !== 'cancelled') acts += `<button class="btn ghost sm" data-act="cancel-task" data-id="${esc(t.id)}">取消任务</button>`;
  if ((st === 'done' || st === 'cancelled') && !t.archived_at) acts += `<button class="btn ghost sm" data-act="archive-task" data-id="${esc(t.id)}">归档</button>`;
  if (st !== 'running') acts += `<button class="btn ghost sm danger-text" data-act="delete-task" data-id="${esc(t.id)}">删除</button>`;

  setHtml(headEl, `<div class="drawer-top"><h2>${esc(t.title)}</h2><button class="xbtn" data-act="close-drawer">${IC.x}</button></div>
      <div class="drawer-id">${statusPill(st)}<span>${esc(t.id)}</span><span>·</span><span>${ROLE_ICON[t.role_id] || '🤖'} ${esc(t.role_name || '')}</span><span>·</span><span>沙箱 ${esc(t.sandbox || '')}</span>${t.pr_url ? `<span>·</span><a class="pr-link" href="${esc(t.pr_url)}" target="_blank" rel="noopener">PR ${esc(t.pr_state || '')}</a>` : ''}</div>
      <div class="drawer-actions">${acts}</div>`);
  setHtml(tabsEl, tabs.map(([k, l]) => `<button class="tab ${S.drawerTab === k ? 'on' : ''}" data-act="drawer-tab" data-tab="${k}">${l}</button>`).join(''));
  setHtml(bodyEl, body);
}

function drawerOverview(d) {
  const t = d.task;
  const acceptance = t.acceptance || [];
  const latest = d.handoffs[0];
  return `
    ${t.blocker_reason ? `<div class="alert red">${IC.alert} 阻塞原因：${esc(t.blocker_reason)}</div>` : ''}
    ${((d.dependencies || []).length || (d.dependents || []).length) ? `<div class="sect"><h4>依赖关系</h4>${(d.dependencies || []).length ? `<div class="dep-row"><span class="dep-label">前置</span>${d.dependencies.map((x) => `<button class="chip linkchip" data-act="open-task" data-id="${esc(x.id)}">${esc(x.title)} · ${esc((STATUS[x.status] && STATUS[x.status].label) || x.status)}</button>`).join('')}</div>` : ''}${(d.dependents || []).length ? `<div class="dep-row"><span class="dep-label">后续</span>${d.dependents.map((x) => `<button class="chip linkchip" data-act="open-task" data-id="${esc(x.id)}">${esc(x.title)} · ${esc((STATUS[x.status] && STATUS[x.status].label) || x.status)}</button>`).join('')}</div>` : ''}</div>` : ''}
    <div class="sect"><h4>任务简报</h4><div class="box prose">${esc(t.spec_md || '（未填写简报）')}</div></div>
    <div class="sect"><h4>验收标准</h4>
      ${acceptance.length ? acceptance.map((a) => `<div class="check"><span class="bx ${t.status === 'done' ? 'on' : ''}">${t.status === 'done' ? '✓' : ''}</span><span>${esc(a)}</span></div>`).join('') : '<div class="page-sub">未列验收标准</div>'}
    </div>
    <div class="sect"><h4>验证命令</h4><div class="box prose mono">${esc(t.verify_cmd || '（未指定，派发时回落到项目 test_cmd）')}</div></div>
    <div class="sect"><h4>上下文包</h4>${d.context_packs.length ? `<div class="box" style="font-size:12.5px;color:var(--fg-2)">第 ${d.context_packs[0].version} 版 · 约 ${fmtNum(d.context_packs[0].token_est)} tokens · 注入记忆 ${(d.context_packs[0].memory_ids || []).length} 条<br/><span style="font-family:var(--mono);font-size:11px;color:var(--muted)">${esc(JSON.stringify(d.context_packs[0].sections))}</span></div>` : '<div class="page-sub">每次派发时为该次尝试生成一个上下文包，记录注入了哪些记忆。</div>'}</div>
    ${(d.artifacts || []).filter((a) => a.kind === 'ai_diag').slice(0, 1).map((a) => { const g = a.meta || {}; return `<div class="sect"><h4>AI 诊断</h4><div class="box"><div class="prose">${esc(g.summary || '')}</div>${(g.causes || []).length ? `<ul class="diag-list">${g.causes.map((x) => `<li>${esc(x)}</li>`).join('')}</ul>` : ''}${(g.next_steps || []).length ? `<div class="page-sub" style="margin-top:4px">下一步</div><ul class="diag-list">${g.next_steps.map((x) => `<li>${esc(x)}</li>`).join('')}</ul>` : ''}${g.fix_task && g.fix_task.title ? `<div style="margin-top:8px"><button class="btn sm" data-act="diag-to-task" data-id="${esc(d.task.id)}">转修复子任务：${esc(g.fix_task.title)}</button></div>` : ''}</div></div>`; }).join('')}
    ${latest ? `<div class="sect"><h4>最近交接包</h4><div class="box"><div class="prose">${esc(latest.summary_md || '（无摘要）')}</div></div></div>` : ''}`;
}

function drawerRuns(d) {
  if (!d.runs.length) return '<div class="empty">还没有运行记录</div>';
  return d.runs.map((r) => `<div class="run-item">
    <div class="rt">${r.status === 'succeeded' ? '<span class="chip lime">成功</span>' : r.status === 'failed' ? '<span class="chip red">失败</span>' : r.status === 'interrupted' ? '<span class="chip amber">已中断</span>' : `<span class="chip cyan">${esc(RUN_STATUS[r.status] || r.status)}</span>`}
      <span>第 ${r.attempt} 次尝试</span><span class="chip mono" style="margin-left:auto">${esc(r.id)}</span></div>
    <div class="rm"><span>开始 ${esc(clockTime(r.started_at))}</span>${r.ended_at ? `<span>耗时 ${fmtDuration(r.ended_at - (r.started_at || r.ended_at))}</span>` : ''}<span>in ${fmtNum(r.tokens_in)}</span><span>out ${fmtNum(r.tokens_out)}</span><span>cached ${fmtNum(r.tokens_cached)}</span></div>
    <div class="rm"><span>分支 ${esc(r.branch || '—')}</span><span>${esc(r.worktree || '')}</span></div>
    ${r.exit_reason ? `<div class="rm" style="color:var(--fg-2)">${esc(r.exit_reason)}</div>` : ''}
  </div>`).join('');
}

function drawerEvents(d) {
  const evs = [...d.events].reverse();
  if (!evs.length) return '<div class="empty">暂无事件</div>';
  const total = d.events_total ?? evs.length;
  const more = total > d.events.length
    ? `<div class="ev-more"><span>已显示最新 ${d.events.length} 条，共 ${total} 条</span><button class="btn sm" data-act="events-more" data-id="${esc(d.task.id)}" ${S.eventsLoading ? 'disabled' : ''}>${S.eventsLoading ? '加载中…' : '加载更早的 300 条'}</button></div>`
    : '';
  return evs.map((e) => `<div class="ev"><span class="ek">${esc(e.kind)}</span><span class="eb">${esc(describeEvent(e.kind, e.payload))}<div style="font-family:var(--mono);font-size:10.5px;color:var(--muted);margin-top:2px">${esc(e.actor)} · ${esc(clockTime(e.at))}</div></span></div>`).join('') + more;
}

function drawerA2a(d) {
  const t = d.task;
  const dg = d.delegation;
  const peers = S.peers || [];
  const peerOpts = peers.map((p) => `<option value="${esc(p.id)}">${esc(p.name)}</option>`).join('');
  const opts = dg ? [`<option value="">重新选择伙伴…</option>`, peerOpts].join('') : peerOpts;
  const delegBox = dg
    ? `<div class="box"><div class="kv-row"><b>委派给</b><span>${esc(dg.peer_name || dg.peer_id)}（${esc(dg.peer_url || '')}）</span></div>
        <div class="kv-row"><b>对端任务</b><span class="mono">${esc(dg.remote_task_id)}</span></div>
        <div class="kv-row"><b>对端状态</b><span class="chip ${dg.remote_status === 'done' ? 'lime' : dg.remote_status === 'blocked' ? 'red' : ''}">${esc(dg.remote_status || '—')}</span></div>
        ${remoteSummary ? `<div class="box" style="margin-top:8px"><div class="kv-row"><b>对端完成摘要</b><span class="hint">可采纳为本地交接</span></div><div style="white-space:pre-wrap;font-size:12.5px;max-height:160px;overflow:auto;margin-top:6px">${esc(remoteSummary.slice(0, 1200))}</div></div>` : ''}
        <div class="set-foot" style="margin-top:10px"><button type="button" class="btn sm" data-act="sync-delegate" data-id="${esc(t.id)}">同步对端状态</button>${dg.remote_status === 'done' ? `<button type="button" class="btn primary sm" data-act="adopt-delegate" data-id="${esc(t.id)}">采纳对端结果</button>` : ''}<span class="hint">${(S.settings && S.settings.a2a_autosync === false) ? '自动同步已关闭' : '每 60 秒自动同步'}</span></div></div>`
    : `<div class="empty">这个任务还没有对外委派。选一个协作伙伴，把任务派给对方团队的 agent；委派不会改变本任务状态，对端进展可随时同步回来。</div>`;
  const msgs = (d.a2a_messages || []);
  let rj = {};
  try { rj = JSON.parse(dg?.remote_json || '{}'); } catch { rj = {}; }
  const remoteSummary = String((rj.handoff || {}).summary_md || '');
  return `
    <div class="sect"><h4>对外委派（A2A）</h4>${delegBox}
      <div class="set-grid" style="margin-top:12px">
        <div class="field"><label>协作伙伴 <span class="hint">在设置 → 协作伙伴 里管理</span></label>
          <select class="inp" id="delegatePeer">${opts || '<option value="">（还没有协作伙伴）</option>'}</select></div>
      </div>
      <div class="set-foot" style="margin-top:8px"><button type="button" class="btn primary sm" data-act="delegate-task" data-id="${esc(t.id)}" ${(!peers.length || t.status === 'running') ? 'disabled' : ''}>委派给外部 agent</button>
      ${t.status === 'running' ? '<span class="hint">任务正在本地运行，不能委派</span>' : ''}</div>
    </div>
    <div class="sect"><h4>协作消息 ${msgs.length ? `(${msgs.length})` : ''}</h4>
      ${msgs.length ? msgs.map((m) => `<div class="box" style="margin-bottom:8px;font-size:12.5px"><div class="kv-row"><b>${m.direction === 'in' ? '收到' : '发出'} · ${esc(m.kind)}</b><span>${esc(m.peer_name || '外部 agent')} · ${esc(clockTime(m.created_at))}</span></div>${m.payload?.title ? `<div style="color:var(--fg-2);margin-top:4px">${esc(m.payload.title)}</div>` : ''}</div>`).join('') : '<div class="empty">暂无协作消息</div>'}
    </div>`;
}

function drawerHandoffs(d) {
  if (!d.handoffs.length) return '<div class="empty">还没有交接包。每次尝试结束都会自动生成一份：改了什么、动了哪些文件、验证结果。</div>';
  return d.handoffs.map((h) => `<div class="sect">
    <h4>${esc(h.id)} · ${esc(clockTime(h.created_at))} · 本次上下文 ${fmtNum(h.context_tokens)} tok</h4>
    <div class="box"><div class="prose">${esc(h.summary_md || '（无摘要）')}</div></div>
    ${(h.files || []).length ? `<div class="sect" style="margin-top:10px"><h4>改动文件</h4><div class="box prose mono">${esc(h.files.join('\n'))}</div></div>` : ''}
    ${h.tests && h.tests.cmd ? `<div class="sect" style="margin-top:10px"><h4>验证结果</h4><div class="box"><span class="chip ${h.tests.ok ? 'lime' : 'red'}">${h.tests.ok ? '通过' : `失败 exit ${h.tests.exit}`}</span> <span style="font-family:var(--mono);font-size:11.5px;color:var(--fg-2)">${esc(h.tests.cmd)}</span><div class="prose mono" style="margin-top:8px;font-size:11.5px;color:var(--fg-2)">${esc((h.tests.output || '').slice(-800))}</div></div></div>` : ''}
    <div style="margin-top:10px"><button class="btn sm" data-act="handoff-to-memory" data-id="${esc(h.id)}">${IC.brain} 存为记忆候选</button></div>
  </div>`).join('') + drawerDiffAndReview(d);
}

function diffLineClass(l) {
  if (l.startsWith('+++') || l.startsWith('---') || l.startsWith('@@')) return 'meta';
  if (l.startsWith('+')) return 'add';
  if (l.startsWith('-')) return 'del';
  return '';
}

function drawerDiffAndReview(d) {
  const diffs = (d.artifacts || []).filter((a) => a.kind === 'diff');
  const reviews = (d.artifacts || []).filter((a) => a.kind === 'ai_review');
  const diff = diffs[0];
  let html = '';
  if (diff) {
    const m = diff.meta || {};
    const files = m.files || [];
    const patch = m.patch || '';
    const lines = patch.split('\n').slice(0, 400);
    html += `<div class="sect"><h4>变更 diff · +${m.added || 0} −${m.deleted || 0} · ${files.length} 个文件</h4>
      <div class="diff-files">${files.map((f) => `<span class="chip mono">${esc(f.path)} <span class="d-add">+${f.added}</span> <span class="d-del">−${f.deleted}</span></span>`).join('') || '<span class="page-sub">无文件</span>'}</div>
      ${patch ? `<div class="diff-view mono">${lines.map((l) => `<div class="dl ${diffLineClass(l)}">${esc(l)}</div>`).join('')}${m.truncated || patch.split('\n').length > 400 ? '<div class="dl meta">…（已截断）</div>' : ''}</div>` : '<div class="page-sub">本次运行没有可显示的 diff</div>'}</div>`;
  } else if ((d.artifacts || []).length || d.runs.length) {
    html += '<div class="sect"><h4>变更 diff</h4><div class="page-sub">这次运行没有产生代码改动。</div></div>';
  }
  if (reviews.length) {
    const v = reviews[0].meta || {};
    const verdict = v.verdict === 'pass' ? 'lime' : v.verdict === 'fail' ? 'red' : 'amber';
    html += `<div class="sect"><h4>AI 预审 <span class="chip ${verdict}">${esc(v.verdict || '')}</span></h4>
      <div class="box"><div class="prose">${esc(v.summary || '')}</div>
      ${(v.issues || []).length ? `<div style="margin-top:8px">${v.issues.map((it) => `<div class="issue"><span class="chip ${it.severity === 'high' ? 'red' : it.severity === 'medium' ? 'amber' : ''}">${esc(it.severity || '')}</span> <b class="mono">${esc(it.file || '')}</b> ${esc(it.message || '')}${it.suggestion ? `<div class="page-sub" style="margin-top:2px">建议：${esc(it.suggestion)}</div>` : ''}</div>`).join('')}</div>` : '<div class="page-sub" style="margin-top:6px">没有问题意见</div>'}</div>
      <div style="margin-top:8px"><button class="btn sm" data-act="ai-review" data-id="${esc(d.task.id)}">重新预审</button></div></div>`;
  } else {
    html += `<div class="sect"><h4>AI 预审</h4><div class="flex" style="gap:8px;align-items:center"><span class="page-sub">让只读沙箱里的 AI 对照验收标准审一遍改动。</span><button class="btn sm" data-act="ai-review" data-id="${esc(d.task.id)}">开始预审</button></div></div>`;
  }
  return html;
}

function drawerApprovals(d) {
  if (!d.approvals.length) return '<div class="empty">这个任务还没有审批记录</div>';
  return d.approvals.map((a) => `<div class="appr${a.status === 'pending' ? ' pending' : ''}">
    <div class="ah"><span class="chip ${a.status === 'pending' ? 'amber' : a.status === 'denied' ? 'red' : 'lime'}">${esc(approvalStatusLabel(a.status))}</span><span class="chip">${esc(a.kind)}</span><span class="chip mono">${esc(a.id)}</span><span style="margin-left:auto;font-family:var(--mono);font-size:11px;color:var(--muted)">${esc(clockTime(a.created_at))}</span></div>
    <pre>${esc(summarizeApproval(a.kind, a.request))}</pre>
    ${a.status === 'pending' ? `<div class="aa"><button class="btn good sm" data-act="approve" data-id="${esc(a.id)}" data-decision="accept">允许一次</button><button class="btn danger sm" data-act="approve" data-id="${esc(a.id)}" data-decision="decline">拒绝</button></div>` : ''}
  </div>`).join('');
}

// ---------- 弹窗 ----------

let _confirmResolve = null;
function closeModal() {
  S.modal = null;
  const w = document.getElementById('modalWrap'); w.className = ''; w.innerHTML = '';
  if (_confirmResolve) { const r = _confirmResolve; _confirmResolve = null; r(false); }
}

// 应用内确认框（替代原生 confirm()：Tauri 的 webview 不弹原生框，点了像没反应）
function askConfirm(text, opts = {}) {
  return new Promise((resolve) => {
    _confirmResolve = resolve;
    const ok = opts.okLabel || '确认';
    const cls = opts.danger === false ? 'btn primary' : 'btn danger';
    openModal(`<div class="modal"><h3>${esc(opts.title || '请确认')}</h3><div class="msub">${esc(text)}</div>
      <div class="mfoot"><button type="button" class="btn ghost" data-act="confirm-no">${esc(opts.cancelLabel || '取消')}</button><button type="button" class="${cls}" data-act="confirm-yes">${esc(ok)}</button></div></div>`);
  });
}

function openModal(html) {
  S.modal = { open: true };
  const w = document.getElementById('modalWrap');
  w.className = 'open';
  w.innerHTML = html;
  const first = w.querySelector('input,textarea,select');
  if (first) setTimeout(() => first.focus(), 30);
}

function openProjectModal(p = null) {
  const edit = !!p;
  const v = (k) => esc((p && p[k]) || '');
  openModal(`<form class="modal" data-form="project" data-id="${edit ? esc(p.id) : ''}">
    <h3>${edit ? '编辑项目' : '登记项目'}</h3><div class="msub">绑定一个本地 git 仓库。任务会在独立 worktree 里跑，不会弄脏主工作区。</div>
    <div class="field"><label>项目名称</label><input class="inp" name="name" value="${v('name')}" placeholder="例如：cloudpivot" required /></div>
    <div class="field"><label>仓库路径 <span class="hint">本地 git 仓库绝对路径</span></label><input class="inp" name="repo_path" value="${v('repo_path')}" placeholder="/Users/…/repo" required /></div>
    <div class="field"><label>一句话描述</label><input class="inp" name="description" value="${v('description')}" placeholder="可选" /></div>
    <div class="form-row">
      <div class="field"><label>构建命令</label><input class="inp" name="build_cmd" value="${v('build_cmd')}" placeholder="可选，如 pnpm build" /></div>
      <div class="field"><label>默认验证命令</label><input class="inp mono" name="test_cmd" value="${v('test_cmd')}" placeholder="可选，如 cargo test" /></div>
    </div>
    <div class="form-row">
      <div class="field"><label>默认分支</label><input class="inp mono" name="default_branch" value="${esc((p && p.default_branch) || 'main')}" placeholder="main" /></div>
      <div class="field"><label>项目 token 预算 <span class="hint">0 = 不限制</span></label><input class="inp mono" name="budget_tokens" value="${esc((p && p.budget_tokens) || '')}" placeholder="例如 2000000" /></div>
    </div>
    <div class="field"><label>项目规约 <span class="hint">会注入每次任务上下文</span></label><textarea class="inp" name="conventions_md" rows="3" placeholder="代码风格、禁区、常用命令…">${v('conventions_md')}</textarea></div>
    <div class="form-row">
      <div class="field"><label>技能白名单 <span class="hint">逗号分隔；留空 = 不限制</span></label><input class="inp mono" name="allowed_skills" value="${v('allowed_skills')}" placeholder="例如：rustfmt, review" /></div>
      <div class="field"><label>插件白名单 <span class="hint">逗号分隔；留空 = 不限制</span></label><input class="inp mono" name="allowed_plugins" value="${v('allowed_plugins')}" placeholder="例如：git, docs" /></div>
    </div>
    <div class="mfoot">${edit ? '<button type="button" class="btn ghost" data-act="scan-repo" data-id="' + esc(p.id) + '">扫描仓库生成规约</button>' : ''}<span class="grow"></span><button type="button" class="btn ghost" data-act="close-modal">取消</button><button class="btn primary" type="submit">${edit ? '保存修改' : '登记项目'}</button></div>
  </form>`);
}

function openTaskModal(parentId = '', opts = {}) {
  const edit = opts.edit || null;
  const deps0 = opts.depends_on || ((edit && S.detail && S.detail.task && S.detail.task.id === edit.id) ? (S.detail.dependencies || []).map((x) => x.id) : []);
  const src = edit || opts.prefill || {};
  const selRole = src.role_id || 'role-dev';
  const roleOpts = (S.roles || []).map((r) => `<option value="${esc(r.id)}" ${r.id === selRole ? 'selected' : ''}>${ROLE_ICON[r.id] || '🤖'} ${esc(r.name)}</option>`).join('');
  const curParent = parentId || src.parent_id || '';
  const parentOpts = `<option value="">（无，顶层任务）</option>` + sortTasksByTree(S.tasks).filter((t) => t.status !== 'done' && t.status !== 'cancelled' && (!edit || t.id !== edit.id)).map((t) => `<option value="${esc(t.id)}" ${t.id === curParent ? 'selected' : ''}>${esc(t.title)}</option>`).join('');
  const acc = (src.acceptance || []).join('\n');
  const titleVal = edit ? src.title : (opts.tpl ? (src.title || '') : (opts.prefill ? `${src.title || ''}（副本）` : ''));
  const stVal = src.status === 'ready' ? 'ready' : 'todo';
  openModal(`<form class="modal" data-form="task"${edit ? ` data-id="${esc(edit.id)}"` : ''}>
    <h3>${edit ? '编辑任务' : (opts.tpl ? '从模板新建任务' : (opts.prefill ? '复制为新任务' : '新建任务'))}</h3><div class="msub">${edit ? '改标题、简报、验收或验证命令；运行中的任务要先中断。' : '写清简报与验收标准；派发时自动生成上下文包并开独立 worktree。'}</div>
    <div class="field"><label>标题</label><input class="inp" name="title" value="${esc(titleVal)}" placeholder="动宾结构，例如：修复登录页刷新丢状态" required /></div>
    <div class="form-row">
      ${edit ? '' : `<div class="field"><label>父任务 <span class="hint">可选</span></label><select class="inp" name="parent_id">${parentOpts}</select></div>`}
      <div class="field"><label>角色</label><select class="inp" name="role_id">${roleOpts}</select></div>
    </div>
    <div class="field"><label>前置任务 <span class="hint">可选，可多选；前置全部完成后本任务自动从待办转就绪</span></label><select class="inp" name="depends_on" multiple size="4">${(S.tasks || []).filter((t) => t.id !== src.id && t.project_id === S.projectId).map((t) => `<option value="${esc(t.id)}" ${(deps0 || []).includes(t.id) ? 'selected' : ''}>${esc(t.title)}（${esc((STATUS[t.status] && STATUS[t.status].label) || t.status)}）</option>`).join('')}</select></div>
    <div class="form-row"><div class="field"><label>里程碑 <span class="hint">可选</span></label><select class="inp" name="milestone_id"><option value="">（无）</option>${(S.milestones || []).map((m) => `<option value="${esc(m.id)}" ${src.milestone_id === m.id ? 'selected' : ''}>${esc(m.title)}</option>`).join('')}</select></div><div class="field"><label>需求 <span class="hint">可选</span></label><select class="inp" name="requirement_id"><option value="">（无）</option>${(S.requirements || []).map((r) => `<option value="${esc(r.id)}" ${src.requirement_id === r.id ? 'selected' : ''}>${esc(r.title)}</option>`).join('')}</select></div></div>
    <div class="field"><label>任务简报</label><textarea class="inp" name="spec_md" rows="4" placeholder="背景、要改什么、约束…">${esc(src.spec_md || '')}</textarea></div>
    <div class="field"><label>验收标准 <span class="hint">每行一条</span></label><textarea class="inp" name="acceptance" rows="3" placeholder="构建通过&#10;单测全绿&#10;页面可打开">${esc(acc)}</textarea></div>
    <div class="form-row">
      <div class="field"><label>验证命令 <span class="hint">可选，覆盖项目默认</span></label><input class="inp mono" name="verify_cmd" value="${esc(src.verify_cmd || '')}" placeholder="如 cargo test --lib" /></div>
      <div class="field"><label>本次运行 token 预算 <span class="hint">可选</span></label><input class="inp mono" name="budget_tokens" value="${esc(src.budget_tokens || '')}" placeholder="0 = 不限制" /></div>
      ${edit ? '' : `<div class="field"><label>初始状态</label><select class="inp" name="status"><option value="todo" ${stVal === 'todo' ? 'selected' : ''}>待办</option><option value="ready" ${stVal === 'ready' ? 'selected' : ''}>就绪</option></select></div>`}
    </div>
    <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">取消</button><button class="btn primary" type="submit">${edit ? '保存修改' : '创建任务'}</button></div>
  </form>`);
}

async function openTemplatesModal() {
  let tpls = [];
  try { tpls = await inv('list_templates'); } catch (e) { toast(String(e), 'err'); }
  S.templates = tpls;
  const rows = tpls.length ? tpls.map((t) => `<div class="tpl-row">
      <div class="tpl-main">
        <div class="tpl-name">${esc(t.name)}</div>
        <div class="tpl-title">${esc(t.title)}</div>
        <div class="tpl-meta"><span class="chip">${ROLE_ICON[t.role_id] || '🤖'} ${esc(t.role_name || t.role_id)}</span><span class="chip">${(t.acceptance || []).length} 条验收</span>${t.verify_cmd ? `<span class="chip mono">${esc(t.verify_cmd)}</span>` : ''}</div>
      </div>
      <div class="tpl-acts"><button class="btn primary sm" data-act="use-template" data-id="${esc(t.id)}">用此新建</button><button class="btn ghost sm danger-text" data-act="del-template" data-id="${esc(t.id)}">删除</button></div>
    </div>`).join('') : '<div class="empty">还没有模板。把常做的任务存成模板，下次一键带出简报、验收和验证命令。</div>';
  openModal(`<div class="modal">
    <h3>任务模板</h3><div class="msub">常用任务一键复用：点「用此新建」会带着简报、验收标准、验证命令和角色打开新建任务表单。</div>
    <div class="tpl-list">${rows}</div>
    <div class="mfoot"><button type="button" class="btn primary" data-act="template-new">${IC.plus} 新建模板</button><button type="button" class="btn ghost" data-act="close-modal">关闭</button></div>
  </div>`);
}

function openTemplateFormModal() {
  const roleOpts = (S.roles || []).map((r) => `<option value="${esc(r.id)}" ${r.id === 'role-dev' ? 'selected' : ''}>${ROLE_ICON[r.id] || '🤖'} ${esc(r.name)}</option>`).join('');
  openModal(`<form class="modal" data-form="template">
    <h3>新建模板</h3><div class="msub">模板名称相同的会覆盖更新。验收标准每行一条，验证命令可留空。</div>
    <div class="form-row">
      <div class="field"><label>模板名称</label><input class="inp" name="name" placeholder="例如：回归自检" /></div>
      <div class="field"><label>角色</label><select class="inp" name="role_id">${roleOpts}</select></div>
    </div>
    <div class="field"><label>任务标题</label><input class="inp" name="title" required placeholder="例如：跑全量回归并汇总失败单" /></div>
    <div class="field"><label>任务简报</label><textarea class="inp" name="spec_md" rows="3"></textarea></div>
    <div class="field"><label>验收标准 <span class="hint">每行一条</span></label><textarea class="inp" name="acceptance" rows="3"></textarea></div>
    <div class="field"><label>验证命令 <span class="hint">可选</span></label><input class="inp mono" name="verify_cmd" placeholder="如 cargo test --lib" /></div>
    <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">取消</button><button class="btn primary" type="submit">保存模板</button></div>
  </form>`);
}

function openSaveTemplateModal(task) {
  const def = (task.title || '').slice(0, 24);
  openModal(`<form class="modal" data-form="save-template" data-id="${esc(task.id)}">
    <h3>存为模板</h3><div class="msub">把「${esc(task.title)}」的简报、验收标准、验证命令和角色存成模板，下次可一键复用。</div>
    <div class="field"><label>模板名称</label><input class="inp" name="name" value="${esc(def)}" required /></div>
    <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">取消</button><button class="btn primary" type="submit">存为模板</button></div>
  </form>`);
}

function openMemoryModal(prefill = {}) {
  openModal(`<form class="modal" data-form="memory">
    <h3>${prefill.title ? '存为记忆候选' : '新记忆'}</h3><div class="msub">先进候选区；在记忆库采纳后才进入后续任务的上下文包。</div>
    <div class="form-row">
      <div class="field"><label>类型</label><select class="inp" name="kind">${Object.entries({ pitfall: '坑点', convention: '规约', decision: '决策', fact: '事实', api: '接口', lesson: '教训' }).map(([k, l]) => `<option value="${k}" ${k === (prefill.kind || 'lesson') ? 'selected' : ''}>${l}</option>`).join('')}</select></div>
      <div class="field"><label>标题</label><input class="inp" name="title" value="${esc(prefill.title || '')}" required /></div>
    </div>
    <div class="field"><label>内容</label><textarea class="inp" name="content" rows="7" required>${esc(prefill.content || '')}</textarea></div>
    <input type="hidden" name="task_id" value="${esc(prefill.task_id || '')}" />
    <div class="field"><label>取代已有记忆 <span class="hint">可选：保存后旧条目自动标为「已取代」</span></label><select class="inp" name="supersedes_id"><option value="">不取代</option>${(S.memories || []).filter((m) => ['active', 'candidate'].includes(m.status)).map((m) => `<option value="${esc(m.id)}">${esc(m.title)}</option>`).join('')}</select></div>
    <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">取消</button><button class="btn primary" type="submit">存入候选区</button></div>
  </form>`);
}

function openImportMdModal() {
  openModal(`<form class="modal" data-form="import-md">
    <h3>导入 Markdown 记忆</h3><div class="msub">把已有的记忆/规约 md 文件导入成「生效中」的全局记忆：每个标题（#/##/###）切成一条，正文太短或已经存在的会跳过。</div>
    <div class="field"><label>文件或目录路径</label><input class="inp mono" name="path" required placeholder="例如 ~/.codex/AGENTS.md" /></div>
    <div class="msub">可填单个 .md 文件，也可填一个目录（读目录下所有 .md，不递归）。</div>
    <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">取消</button><button class="btn primary" type="submit">导入</button></div>
  </form>`);
}

function openRejectModal(taskId) {
  openModal(`<form class="modal" data-form="reject">
    <h3>打回任务</h3><div class="msub">说明哪里不合格，任务会进入阻塞队列，可以重新派发继续修。</div>
    <div class="field"><label>打回原因</label><textarea class="inp" name="note" rows="4" required placeholder="例如：单测虽然过了，但页面文案没按设计改"></textarea></div>
    <input type="hidden" name="task_id" value="${esc(taskId)}" />
    <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">取消</button><button class="btn danger" type="submit">确认打回</button></div>
  </form>`);
}

async function submitForm(form) {
  const f = form.dataset.form;
  const fd = new FormData(form);
  const g = (k) => String(fd.get(k) ?? '').trim();
  if (f === 'project') {
    const data = { name: g('name'), repo_path: g('repo_path'), description: g('description'), build_cmd: g('build_cmd'), test_cmd: g('test_cmd'), conventions_md: g('conventions_md'), allowed_skills: g('allowed_skills'), allowed_plugins: g('allowed_plugins'), default_branch: g('default_branch'), budget_tokens: g('budget_tokens') ? Number(g('budget_tokens')) : null };
    if (form.dataset.id) {
      await inv('update_project', { ...data, id: form.dataset.id });
      S.projects = await inv('list_projects');
      closeModal(); toast('项目已更新', 'ok');
      await tick();
    } else {
      const r = await inv('create_project', data);
      S.projects = await inv('list_projects');
      S.projectId = r.id;
      localStorage.setItem('flc.project', r.id);
      closeModal(); toast('项目已登记', 'ok');
      S.page = 'board';
      await tick();
    }
  } else if (f === 'task') {
    const acceptance = g('acceptance').split('\n').map((x) => x.trim()).filter(Boolean);
    if (form.dataset.id) {
      await inv('update_task', { id: form.dataset.id, milestone_id: g('milestone_id'), requirement_id: g('requirement_id'), title: g('title'), role_id: g('role_id'), spec_md: g('spec_md'), acceptance, verify_cmd: g('verify_cmd'), budget_tokens: g('budget_tokens') ? Number(g('budget_tokens')) : null, depends_on: Array.from(form.querySelector('[name="depends_on"]').selectedOptions).map((o) => o.value) });
      closeModal(); toast('任务已更新', 'ok');
      S.detail = await inv('task_detail', { task_id: form.dataset.id }).catch(() => S.detail);
      await tick();
    } else {
      await inv('create_task', { project_id: S.projectId, milestone_id: g('milestone_id'), requirement_id: g('requirement_id'), title: g('title'), parent_id: g('parent_id'), role_id: g('role_id'), spec_md: g('spec_md'), acceptance, verify_cmd: g('verify_cmd'), budget_tokens: g('budget_tokens') ? Number(g('budget_tokens')) : null, depends_on: Array.from(form.querySelector('[name="depends_on"]')?.selectedOptions || []).map((o) => o.value), status: g('status') });
      closeModal(); toast('任务已创建', 'ok');
      await tick();
    }
  } else if (f === 'milestone') {
    const due = g('due') ? Math.floor(new Date(g('due') + 'T00:00:00').getTime() / 1000) : null;
    await inv('upsert_milestone', { project_id: S.projectId, title: g('title'), due_at: due });
    closeModal(); toast('里程碑已创建', 'ok');
    S.milestones = await inv('list_milestones', { project_id: S.projectId });
    renderMain();
  } else if (f === 'template') {
    const acceptance = g('acceptance').split('\n').map((x) => x.trim()).filter(Boolean);
    const r = await inv('add_template', { name: g('name'), title: g('title'), role_id: g('role_id'), spec_md: g('spec_md'), acceptance, verify_cmd: g('verify_cmd') });
    toast(r.updated ? '同名模板已覆盖更新' : '模板已保存', 'ok');
    await openTemplatesModal();
  } else if (f === 'save-template') {
    const r = await inv('save_task_as_template', { task_id: form.dataset.id, name: g('name') });
    closeModal();
    toast(r.updated ? '同名模板已覆盖更新' : '已存为模板', 'ok');
  } else if (f === 'memory') {
    await inv('add_memory', { scope: 'project', scope_id: S.projectId, kind: g('kind'), title: g('title'), content: g('content'), status: 'candidate', source_run_id: '', supersedes_id: g('supersedes_id') });
    closeModal(); toast('已存入候选记忆', 'ok');
    S.memFilter = 'candidate';
    await tick();
  } else if (f === 'import-md') {
    try {
      const r = await inv('import_memories_md', { path: g('path') });
      closeModal();
      S.memFilter = 'active';
      toast(`已导入 ${r.created || 0} 条，跳过重复/过短 ${r.skipped || 0} 条`, 'ok');
      await tick();
    } catch (e) { toast(String(e && e.message ? e.message : e), 'err'); }
  } else if (f === 'reject') {
    await inv('review_task', { task_id: g('task_id'), pass: false, note: g('note') });
    closeModal(); toast('已打回', 'ok');
    await tick();
  } else if (f === 'chat') {
    await sendChat();
  } else if (f === 'settings') {
    const payload = { data_dir: g('data_dir'), codex_bin: g('codex_bin'), codex_args: g('codex_args'), daily_budget_tokens: g('daily_budget_tokens'), daily_budget_cost_usd: g('daily_budget_cost_usd'), weekly_report_auto: document.getElementById('weeklyAutoChk')?.checked ? '1' : '0', weekly_report_push: document.getElementById('weeklyPushChk')?.checked ? '1' : '0', auto_pre_review: document.querySelector('input[name="auto_pre_review"]')?.checked ? 'true' : 'false', wip_global: g('wip_global'), wip_per_project: g('wip_per_project'), webhook_url: g('webhook_url') };
    try {
      const r = await inv('update_settings', payload);
      S.settings = await inv('settings_info');
      S.settingsDirty = true;
      renderMain();
      if (r && r.restart_required) toast('已保存；数据目录将在重启应用后生效', 'ok');
      else toast('设置已保存', 'ok');
    } catch (e) { toast(String(e), 'err'); }
  }
}

// ---------- 动作 ----------

async function act(name, el, ev) {
  if (ev) ev.preventDefault();
  const id = el.dataset.id || '';
  switch (name) {
    case 'nav': {
      const to = el.dataset.page;
      const changed = S.page !== to;
      S.page = to; S.memFilter = S.memFilter || 'candidate';
      if (to === 'settings') {
        if (changed) { S.settings = null; S.settingsDirty = true; }
        try { S.settings = await inv('settings_info'); } catch (e) { toast(String(e), 'err'); }
      }
      await tick();
      if (to === 'chat') { await openChatPage(); }
      break;
    }
    case 'open-path': {
      try { await inv('open_path', { kind: el.dataset.kind || 'data' }); } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'new-milestone': {
      openModal(`<form class="modal" data-form="milestone"><h3>新建里程碑</h3><div class="msub">里程碑把一批任务归成一段交付目标，卡片上自动汇总完成进度。</div>
        <div class="field"><label>标题</label><input class="inp" name="title" placeholder="例如：v1.0 交付" required /></div>
        <div class="field"><label>截止日期 <span class="hint">可选</span></label><input class="inp" type="date" name="due" /></div>
        <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">取消</button><button class="btn primary" type="submit">创建</button></div></form>`);
      break;
    }
    case 'del-milestone': {
      try {
        await inv('delete_milestone', { id });
        S.milestones = await inv('list_milestones', { project_id: S.projectId });
        renderMain(); toast('里程碑已删除', 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'accept-ready': {
      try {
        const r = await inv('accept_ready_tasks', { project_id: S.projectId });
        toast(`已验收 ${r.accepted_count || 0} 个${(r.skipped || []).length ? `，跳过 ${r.skipped.length} 个（AI 预审未过）` : ''}`, 'ok');
        await tick();
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'chat-new': {
      try {
        const r = await inv('create_conversation', { project_id: S.projectId || '', title: '' });
        S.chat.convId = r.id; S.chat.msgs = []; S.chat.draft = '';
        await loadConvs(); S.chat.convId = r.id; S.chat.msgs = [];
        renderChatPage(true);
        const ta = document.getElementById('chatInput'); if (ta) ta.focus();
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'chat-select': {
      if (S.chat.convId === id) break;
      S.chat.convId = id; S.chat.draft = '';
      try { await loadMsgs(); } catch (e) { toast(String(e), 'err'); }
      renderChatPage(true);
      break;
    }
    case 'chat-del': {
      if (!(await askConfirm('删除这条对话？已创建的任务不受影响。', { title: '删除对话', okLabel: '删除' }))) break;
      try {
        await inv('delete_conversation', { id });
        if (S.chat.convId === id) { S.chat.convId = null; S.chat.msgs = []; }
        await loadConvs();
        renderChatPage(true);
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'chat-create': {
      await createFromProposal(id, Number(el.dataset.idx || 0));
      break;
    }
    case 'refresh': el.classList.add('spin'); await tick(); setTimeout(() => el.classList.remove('spin'), 800); break;
    case 'theme': setTheme(getTheme() === 'dark' ? 'light' : 'dark'); break;
    case 'new-project': openProjectModal(); break;
    case 'edit-project': { const p = (S.projects || []).find((x) => x.id === id); if (p) openProjectModal(p); break; }
    case 'use-project': {
      S.projectId = id;
      localStorage.setItem('flc.project', id);
      S.page = 'overview';
      resetChatState();
      await tick();
      break;
    }
    case 'delete-project': {
      const p = (S.projects || []).find((x) => x.id === id);
      if (!p) break;
      const extra = p.task_total > 0 ? `\n项目下 ${p.task_total} 个任务记录会保留在库里，但不再显示在界面上。` : '';
      if (!(await askConfirm(`删除项目「${p.name}」？${extra}`, { title: '删除项目', okLabel: '删除项目' }))) break;
      try {
        await inv('delete_project', { id });
        S.projects = await inv('list_projects');
        if (S.projectId === id) {
          S.projectId = S.projects[0]?.id || null;
          if (S.projectId) localStorage.setItem('flc.project', S.projectId); else localStorage.removeItem('flc.project');
        }
        S.drawerId = null; S.detail = null;
        toast('项目已删除', 'ok');
        await tick();
        renderDrawer();
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'new-task': openTaskModal(); break;
    case 'templates': await openTemplatesModal(); break;
    case 'template-new': openTemplateFormModal(); break;
    case 'use-template': {
      const tpl = (S.templates || []).find((x) => x.id === id);
      if (tpl) openTaskModal('', { tpl: true, prefill: { title: tpl.title, spec_md: tpl.spec_md || '', acceptance: tpl.acceptance || [], verify_cmd: tpl.verify_cmd || '', role_id: tpl.role_id } });
      break;
    }
    case 'del-template': {
      if (!(await askConfirm('删除这个模板？已用它创建的任务不受影响。', { title: '删除模板', okLabel: '删除' }))) break;
      try { await inv('delete_template', { id }); toast('模板已删除', 'ok'); await openTemplatesModal(); } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'task-as-template': {
      const t = S.detail && S.detail.task && S.detail.task.id === id ? S.detail.task : (S.tasks || []).find((x) => x.id === id);
      if (t) openSaveTemplateModal(t);
      break;
    }
    case 'edit-task': {
      const t = S.detail && S.detail.task && S.detail.task.id === id ? S.detail.task : (S.tasks || []).find((x) => x.id === id);
      if (t) openTaskModal('', { edit: t });
      break;
    }
    case 'clone-task': {
      const t = S.detail && S.detail.task && S.detail.task.id === id ? S.detail.task : (S.tasks || []).find((x) => x.id === id);
      if (t) openTaskModal('', { prefill: { title: t.title, spec_md: t.spec_md, acceptance: t.acceptance || [], verify_cmd: t.verify_cmd || '', role_id: t.role_id, parent_id: t.parent_id || '' } });
      break;
    }
    case 'delete-task': {
      if (!(await askConfirm('删除这个任务？它和子任务会从看板消失（数据库里只做标记，不物理删除）。', { title: '删除任务', okLabel: '删除' }))) break;
      try {
        await inv('delete_task', { task_id: id });
        S.drawerId = null; S.detail = null; renderDrawer();
        toast('任务已删除', 'ok'); await tick();
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'board-role': S.boardRole = el.dataset.role || ''; renderMain(); break;
    case 'toggle-embedding': {
      const on = el.dataset.on === '1' ? '0' : '1';
      try {
        await inv('update_settings', { embedding_enabled: on });
        S.settings = await inv('settings_info');
        renderMain();
        toast(on === '1' ? '已开启语义召回（本地 embedding）' : '已关闭语义召回，仅用关键词检索', 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'peer-save': {
      try {
        const r = await inv('a2a_peer_save', { payload: { name: g('peer_name') || '', url: g('peer_url') || '', token: g('peer_token') || '' } });
        S.peers = (await inv('a2a_peers')).peers || [];
        if (S.settings) S.settings = await inv('settings_info');
        renderMain();
        toast('已添加协作伙伴 ' + (g('peer_name') || r.id), 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'peer-del': {
      try {
        await inv('a2a_peer_delete', { id });
        S.peers = (await inv('a2a_peers')).peers || [];
        renderMain();
        toast('已删除协作伙伴', 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'delegate-task': {
      const peer_id = (g('delegatePeer') || '').trim();
      if (!peer_id) { toast('先选一个协作伙伴', 'err'); break; }
      el.disabled = true;
      try {
        await inv('a2a_delegate', { task_id: id, peer_id });
        S.detail = await inv('task_detail', { task_id: id });
        renderDrawer();
        toast('已委派给外部 agent', 'ok');
      } catch (e) { toast(String(e), 'err'); renderDrawer(); }
      break;
    }
    case 'sync-delegate': {
      el.disabled = true;
      try {
        await inv('a2a_sync', { task_id: id });
        S.detail = await inv('task_detail', { task_id: id });
        renderDrawer();
        toast('已同步对端状态', 'ok');
      } catch (e) { toast(String(e), 'err'); renderDrawer(); }
      break;
    }
    case 'toggle-a2a': {
      const on = el.dataset.on === '1' ? '0' : '1';
      if (on === '1' && !(S.settings && S.settings.a2a_token_set)) { toast('先在下面填一个 A2A token 并保存', 'err'); break; }
      try {
        await inv('update_settings', { a2a_enabled: on });
        S.settings = await inv('settings_info');
        renderMain();
        toast(on === '1' ? 'A2A 入口已开启（127.0.0.1 回环）' : 'A2A 入口已关闭', 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'save-a2a': {
      const payload = { a2a_port: g('a2a_port') || '8791' };
      const tok = g('a2a_token');
      if (tok) payload.a2a_token = tok;
      try {
        await inv('update_settings', payload);
        S.settings = await inv('settings_info');
        renderMain();
        toast('A2A 设置已保存', 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'toggle-a2a-autosync': {
      const on = el.dataset.on === '1' ? '0' : '1';
      try {
        await inv('update_settings', { a2a_autosync: on });
        S.settings = await inv('settings_info');
        renderMain();
        toast(on === '1' ? '委派任务已开启自动同步（60 秒）' : '委派任务自动同步已关闭', 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'save-backup-keep': {
      try {
        await inv('update_settings', { backup_keep: g('backup_keep') || '20' });
        S.settings = await inv('settings_info');
        renderMain();
        toast('备份保留份数已保存', 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'export-pack': {
      try {
        toast('正在导出数据包…', 'ok');
        const r = await inv('export_pack');
        toast(`已导出脱敏数据包（${fmtBytes(r.size || 0)}）：${r.path}`, 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'import-pack': {
      const f = window.prompt('输入数据包 .db 的完整路径（导出得到的 flowlens-export-*.db）：', '');
      if (!f) break;
      if (!window.confirm('确认导入这个数据包？当前数据会先自动留一份安全备份，导入后应用重启生效。')) break;
      try {
        await inv('import_pack', { file: f.trim() });
        toast('已安排导入，正在重启应用…', 'ok');
        setTimeout(() => { inv('restart_app').catch(() => {}); }, 800);
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'usage-detail': {
      try {
        const u = await inv('insights_detail');
        const row = (a,b,c,d,e) => `<tr><td>${esc(a)}</td><td>${b}</td><td>${c}</td><td>${d}</td><td>${e}</td></tr>`;
        const proj = (u.projects || []).map((p) => row(p.name, p.runs, fmtDuration(p.avg_duration_secs || 0), fmtNum(p.tokens || 0), `$${(p.cost_usd || 0).toFixed(2)}`)).join('') || '<tr><td colspan="5" class="hint">暂无运行记录</td></tr>';
        const role = (u.roles || []).map((p) => row(p.name, p.runs, fmtDuration(p.avg_duration_secs || 0), fmtNum(p.tokens || 0), p.failed)).join('') || '<tr><td colspan="5" class="hint">暂无运行记录</td></tr>';
        const fail = (u.failures || []).map((f) => `<div class="kv-row"><span class="grow" style="white-space:normal">${esc(f.reason)}</span><b>${f.n} 次</b></div>`).join('') || '<div class="hint">没有失败运行</div>';
        const days = (u.daily || []).slice(-7).map((d) => row(d.date, d.runs, fmtNum(d.tokens || 0), d.failed, '')).join('') || '<tr><td colspan="5" class="hint">近 14 天暂无运行</td></tr>';
        const tbl = (head, rows) => `<div class="box" style="overflow:auto;max-height:30vh"><table style="width:100%;font-size:12.5px;border-collapse:collapse"><thead><tr>${head.map((h) => `<th style="text-align:left;padding:4px 8px">${h}</th>`).join('')}</tr></thead><tbody>${rows}</tbody></table></div>`;
        openModal(`<div class="modal" style="width:min(760px,94vw)"><h3>耗时与用量明细</h3>
          <div class="sect"><h4>按项目</h4>${tbl(['项目','运行','平均耗时','Tokens','费用'], proj)}</div>
          <div class="sect"><h4>按角色</h4>${tbl(['角色','运行','平均耗时','Tokens','失败'], role)}</div>
          <div class="sect"><h4>失败原因排行</h4><div class="box">${fail}</div></div>
          <div class="sect"><h4>近 7 天趋势</h4>${tbl(['日期','运行','Tokens','失败',''], days)}</div>
          <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">关闭</button></div></div>`);
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'check-update': {
      try {
        const r = await inv('check_update');
        if (r.error) toast('检查更新失败：' + r.error, 'err');
        else if (r.newer) toast(`发现新版本 v${r.latest}（当前 v${r.current}）：${r.url}`, 'ok');
        else toast(r.note || `已是最新版本 v${r.current}`, 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'toggle-autostart': {
      try {
        const on = el.dataset.on !== '1';
        await inv('set_autostart', { on });
        toast(on ? '已开启开机自启（下次登录生效）' : '已关闭开机自启', 'ok');
        S.settings = await inv('settings_info');
        renderMain();
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'save-auto-approve': {
      const ta = document.querySelector('textarea[name="auto_approve_rules"]');
      try {
        const r = await inv('set_auto_approve_rules', { rules: ta ? ta.value : '' });
        toast(`已保存 ${r.count} 条自动放行规则`, 'ok');
        S.settings = await inv('settings_info');
        renderMain();
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'export-task': {
      try {
        const r = await inv('export_task_md', { task_id: id });
        toast(`已导出 ${fmtBytes(r.size)} → ${r.path}`, 'ok');
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'backup-db': {
      try {
        const r = await inv('backup_db');
        toast(`已备份 ${fmtBytes(r.size)} → ${r.path}`, 'ok');
        S.settings = await inv('settings_info');
        renderMain();
      } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'add-schedule': {
      try {
        const kind = (document.getElementById('schKind') || {}).value || 'daily_plan';
        const time_of_day = ((document.getElementById('schTime') || {}).value || '09:00').trim();
        const name = ((document.getElementById('schName') || {}).value || '').trim();
        const goal = ((document.getElementById('schGoal') || {}).value || '').trim();
        if (!S.projectId) { toast('请先选择项目', 'err'); break; }
        const night_only = !!((document.getElementById('schNight') || {}).checked);
        const period = (document.getElementById('schPeriod') || {}).value || 'daily';
        const weekday = Number((document.getElementById('schWeekday') || {}).value || 1);
        const monthday = Number((document.getElementById('schMonthday') || {}).value || 1);
        await inv('upsert_schedule', { project_id: S.projectId, kind, time_of_day, name, goal, enabled: true, night_only, period, weekday, monthday });
        S.schedules = await inv('list_schedules', { project_id: S.projectId });
        S.settingsDirty = true;
        renderMain(); toast('已添加定时项', 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'del-schedule': {
      try {
        await inv('delete_schedule', { id: id });
        S.schedules = await inv('list_schedules', { project_id: S.projectId });
        S.settingsDirty = true;
        renderMain(); toast('已删除', 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'run-schedules': {
      try {
        const r = await inv('run_due_schedules');
        const n = ((r && r.ran) || []).length;
        toast(n ? `已执行 ${n} 项到点计划` : '没有到点的定时项', 'ok');
        S.lastSchCheck = 0;
        await tick(true);
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'save-proj-budget': {
      if (!S.projectId) { toast('先选一个项目', 'err'); break; }
      try {
        await inv('set_project_budget', { project_id: S.projectId, tokens: document.getElementById('projBudgetTokens')?.value || '', cost: document.getElementById('projBudgetCost')?.value || '' });
        toast('项目预算已保存', 'ok'); await tick();
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'weekly-global': {
      try {
        const r = await inv('weekly_report');
        openModal(`<div class="modal" style="width:min(760px,92vw)"><h3>全局周报（最近 7 天）</h3><div class="box prose" style="white-space:pre-wrap;max-height:58vh;overflow:auto;font-size:13px">${esc(r.text || '')}</div><div class="mfoot"><button type="button" class="btn ghost" data-act="modal-close">关闭</button><span class="grow"></span><button type="button" class="btn" data-act="weekly-copy">复制 Markdown</button><button type="button" class="btn primary" data-act="weekly-export">导出文件</button></div></div>`);
        S._lastWeekly = r.text || '';
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'weekly-copy': {
      try { await navigator.clipboard.writeText(S._lastWeekly || ''); toast('已复制周报', 'ok'); } catch { toast('复制失败，请手动选中', 'err'); }
      break;
    }
    case 'weekly-export': {
      try { const r = await inv('export_weekly_report'); toast(`已导出：${r.path}`, 'ok'); await tick(); } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'adopt-delegate': {
      try {
        const r = await inv('a2a_adopt', { id: el.dataset.id });
        toast(r.duplicate ? '对端结果已经采纳过了' : '已采纳对端结果，写进交接包', 'ok');
        if (r.duplicate) break;
        S.drawerTab = 'handoff'; await tick();
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'global-search': {
      openSearchPalette();
      break;
    }
    case 'portfolio-view': {
      try {
        const r = await inv('portfolio_overview');
        const rows = (r.projects || []).map((x) => `<tr><td>${esc(x.name)}</td><td>${x.running}</td><td>${x.pending}</td><td>${x.blocked ? `<span class="chip red">${x.blocked}</span>` : 0}</td><td>${x.done_today}</td><td class="mono">${fmtNum(x.today_tokens)}${x.budget_tokens ? ' / ' + fmtNum(x.budget_tokens) : ''}</td><td class="mono">$${Number(x.today_cost_usd || 0).toFixed(2)}${x.budget_cost_usd ? ' / $' + Number(x.budget_cost_usd).toFixed(2) : ''}</td><td>${x.runs_today ? Math.round((1 - x.failed_today / x.runs_today) * 100) + '%' : '—'}</td></tr>`).join('');
        const g = r.global || {};
        openModal(`<div class="modal" style="width:min(900px,94vw)"><h3>跨项目总览 ${g.paused ? '<span class="chip red">预算已熔断</span>' : g.warn ? '<span class="chip amber">预算超 80%</span>' : ''}</h3><div class="set-desc">今日全局 tokens ${fmtNum(g.today_tokens || 0)}${g.daily_budget_tokens ? ' / ' + fmtNum(g.daily_budget_tokens) : ''} · 费用 $${Number(g.today_cost_usd || 0).toFixed(2)}${g.daily_budget_cost_usd ? ' / $' + Number(g.daily_budget_cost_usd).toFixed(2) : ''}</div><div style="overflow:auto;margin-top:10px"><table class="tbl"><thead><tr><th>项目</th><th>运行中</th><th>待办</th><th>阻塞</th><th>今日完成</th><th>今日 tokens</th><th>今日费用</th><th>今日成功率</th></tr></thead><tbody>${rows || '<tr><td colspan="8">还没有项目</td></tr>'}</tbody></table></div><div class="mfoot"><button type="button" class="btn ghost" data-act="modal-close">关闭</button></div></div>`);
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'gpick': {
      const typ = el.dataset.typ; const id = el.dataset.id;
      if (typ === 'task' || typ === 'event') {
        const tid = typ === 'task' ? id : (el.dataset.task || '');
        if (tid) {
          closeModal(); S.page = 'board'; await tick();
          S.drawerId = tid; S.drawerTab = 'overview'; S.detail = null;
          try { S.detail = await inv('task_detail', { task_id: tid }); renderDrawer(); } catch (e) { toast(e.message || String(e), 'err'); }
        }
      } else if (typ === 'project') {
        closeModal(); S.projectId = id; localStorage.setItem('flc.project', id); S.boot = await inv('bootstrap'); S.page = 'board'; await tick();
      } else if (typ === 'memory') {
        closeModal(); S.page = 'memory'; S.memFilter = 'all'; S.memQ = ''; await tick();
      }
      break;
    }
    case 'gen-report': {
      const days = Number(el.dataset.days || 1);
      try {
        const r = await inv('report', { project_id: S.projectId, days });
        const st = r.stats || {};
        openModal(`<div class="modal" style="width:min(680px,92vw)"><h3>${days > 1 ? '周报' : '日报'} <span class="chip ${st.regress ? 'red' : ''}">${st.regress ? '成功率回归' : '正常'}</span></h3>
          <div class="box prose" style="white-space:pre-wrap;max-height:56vh;overflow:auto;font-size:13px">${esc(r.text || '')}</div>
          <div class="mfoot"><button type="button" class="btn ghost" data-act="export-report" data-days="${days}">导出 Markdown</button><span class="grow"></span><button type="button" class="btn ghost" data-act="close-modal">关闭</button></div></div>`);
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'export-report': {
      try {
        const r = await inv('export_report', { project_id: S.projectId, days: Number(el.dataset.days || 1) });
        toast(`已导出：${r.path}`, 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'ack-alert': {
      try {
        await inv('ack_alert', { key: el.dataset.key || '' });
        S.alertsData = await inv('alerts', { project_id: S.projectId });
        renderMain(); toast('已忽略 6 小时', 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'restore-backup': {
      const nm = el.dataset.name || '';
      if (!nm) break;
      if (!window.confirm(`确认从备份 ${nm} 恢复？\n当前数据会被替换（会先自动留一份安全快照），应用随后自动重启。`)) break;
      try {
        await inv('schedule_restore', { name: nm });
        toast('已安排恢复，正在重启应用…', 'ok');
        setTimeout(() => { inv('restart_app').catch(() => {}); }, 800);
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'project-health': {
      try {
        const r = await inv('project_health', { project_id: S.projectId });
        openModal(`<div class="modal" style="width:min(640px,92vw)"><h3>项目体检 <span class="chip ${r.issues ? 'red' : ''}">${r.issues ? r.issues + ' 项关注' : '健康'}</span></h3>
          <div class="box prose" style="white-space:pre-wrap;max-height:56vh;overflow:auto;font-size:13px">${esc(r.text || '')}</div>
          <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">关闭</button></div></div>`);
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'verify-backup': {
      try {
        const r = await inv('verify_backup');
        const files = r.files || [];
        openModal(`<div class="modal" style="width:min(620px,92vw)"><h3>备份一致性校验 <span class="chip ${r.bad ? 'red' : ''}">${r.bad ? r.bad + ' 份异常' : '全部通过'}</span></h3>
          <div class="bk-list" style="max-height:50vh;overflow:auto">${files.length ? files.map((f) => `<div class="bk-row"><span class="mono">${esc(f.name)}</span><span>${fmtBytes(f.size)}</span><span class="chip ${f.ok ? '' : 'red'}">${f.ok ? '完整' : '损坏'}</span><span class="hint">${esc(relTimeStable(f.mtime))}</span>${f.ok ? `<button type="button" class="btn ghost sm" data-act="restore-backup" data-name="${esc(f.name)}">恢复</button>` : ''}</div>`).join('') : '<div class="hint">没有备份文件。</div>'}</div>
          <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">关闭</button></div></div>`);
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'new-memory': openMemoryModal(); break;
    case 'scan-repo': {
      toast('正在扫描仓库…', 'ok');
      try {
        const r = await inv('scan_repo', { project_id: id });
        S.scanResult = r;
        toast(`扫描完成：生成 ${r.created || 0} 条记忆候选，建议验证命令 ${r.suggest_test_cmd || '（未识别）'}`, 'ok');
        S.projects = await inv('list_projects');
        await tick();
        if (S.projects.length) openProjectModal(S.projects.find((p) => p.id === id) || null);
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'merge-memories': {
      try {
        const r = await inv('merge_similar_candidates', { project_id: S.projectId });
        S.memories = await inv('memories', { project_id: S.projectId });
        await tick(); toast(`已合并 ${r.merged || 0} 条重复候选`, 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'import-memory-md': openImportMdModal(); break;
    case 'goto-memories': S.page = 'memories'; S.memFilter = 'active'; await tick(); break;
    case 'close-modal': closeModal(); break;
    case 'close-palette': closePalette(); break;
    case 'decompose-task': {
      toast('正在让模型拆解任务…', 'ok');
      try {
        const r = await inv('decompose_task', { task_id: id });
        const list = r.tasks || [];
        if (!list.length) { toast('模型没有返回可用的子任务', 'err'); break; }
        S.splitProposal = { source: id, tasks: list };
        openModal(`<div class="modal"><h3>拆卡建议 <span class="chip">${list.length} 个子任务</span></h3><div class="msub">确认后按顺序创建为子任务，后一个自动依赖前一个。</div>
          <div style="max-height:50vh;overflow:auto">${list.map((x, i) => `<label style="display:flex;gap:8px;padding:8px 0;border-top:1px dashed var(--border)"><input type="checkbox" class="split-ck" data-idx="${i}" checked /><div><b>${i + 1}. ${esc(x.title)}</b><div class="page-sub">${esc(String(x.spec_md || '').slice(0, 200))}</div>${(x.acceptance || []).length ? `<div class="page-sub">验收：${esc((x.acceptance || []).join('；'))}</div>` : ''}</div></label>`).join('')}</div>
          <div class="mfoot"><button type="button" class="btn ghost" data-act="close-modal">取消</button><button type="button" class="btn primary" data-act="apply-split">创建子任务</button></div></div>`);
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'apply-split': {
      try {
        const prop = S.splitProposal;
        if (!prop) break;
        const picked = Array.from(document.querySelectorAll('.split-ck:checked')).map((x) => prop.tasks[Number(x.dataset.idx)]);
        if (!picked.length) { toast('至少选一个', 'err'); break; }
        const r = await inv('apply_split', { task_id: prop.source, tasks: picked });
        closeModal();
        S.boot = await inv('bootstrap');
        if (S.projectId) S.tasks = await inv('list_tasks', { project_id: S.projectId });
        if (S.drawerId) S.detail = await inv('task_detail', { task_id: S.drawerId });
        renderChrome(); renderMain(); if (S.drawerId) renderDrawer();
        toast(`已创建 ${(r.created || []).length} 个子任务`, 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'ai-diagnose': {
      toast('AI 诊断中…', 'ok');
      try {
        await inv('diagnose_task', { task_id: id });
        S.detail = await inv('task_detail', { task_id: S.drawerId });
        S.drawerTab = 'overview';
        renderDrawer(); toast('诊断完成', 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'diag-to-task': {
      try {
        const d = S.detail;
        const a = (d.artifacts || []).find((x) => x.kind === 'ai_diag');
        const ft = (a && a.meta && a.meta.fix_task) || {};
        if (!ft.title) break;
        await inv('create_task', { project_id: d.task.project_id, parent_id: d.task.id, title: ft.title, spec_md: ft.spec_md || (a.meta.summary || ''), acceptance: [], role_id: d.task.role_id || 'role-dev', status: 'todo' });
        S.boot = await inv('bootstrap');
        if (S.projectId) S.tasks = await inv('list_tasks', { project_id: S.projectId });
        renderChrome(); renderMain(); toast('已创建修复子任务', 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'palette-go': {
      const it = paletteItems()[Number(el.dataset.idx)];
      paletteGo(it);
      break;
    }
    case 'confirm-yes': { const r = _confirmResolve; _confirmResolve = null; S.modal = null; const w = document.getElementById('modalWrap'); w.className = ''; w.innerHTML = ''; if (r) r(true); break; }
    case 'confirm-no': closeModal(); break;
    case 'goto-approvals': S.page = 'approvals'; S.approvalsDismissed = false; await refreshPageData(); renderChrome(); renderMain(); break;
    case 'dismiss-alert': S.approvalsDismissed = true; renderChrome(); break;
    case 'expand-alert': S.approvalsDismissed = false; renderChrome(); break;
    case 'open-task': S.drawerId = id; S.drawerTab = 'overview'; S.detail = null; try { S.detail = await inv('task_detail', { task_id: id }); renderDrawer(); } catch (e) { toast(e.message || String(e), 'err'); } break;
    case 'events-more': {
      const d = S.detail;
      if (!d || !d.events?.length || S.eventsLoading) break;
      S.eventsLoading = true;
      renderDrawer();
      try {
        const before = d.events[d.events.length - 1].id;
        const r = await inv('task_events', { task_id: id, before_id: before, limit: 300 });
        const seen = new Set(d.events.map((e) => e.id));
        for (const e of r.events || []) if (!seen.has(e.id)) d.events.push(e);
        d.events_total = r.total ?? d.events_total;
      } catch (e) { toast(e.message || String(e), 'err'); }
      S.eventsLoading = false;
      renderDrawer();
      break;
    }
    case 'close-drawer': S.drawerId = null; S.detail = null; renderDrawer(); break;
    case 'drawer-tab': S.drawerTab = el.dataset.tab; renderDrawer(); break;
    case 'pr-create': {
      el.disabled = true; toast('推送分支并创建 PR…', 'ok');
      try {
        const q = await inv('pr_create_task', { task_id: id });
        S.detail = await inv('task_detail', { task_id: S.drawerId });
        renderDrawer(); toast('PR ' + (q.state || '') + '：' + (q.url || ''), 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); el.disabled = false; }
      break;
    }
    case 'pr-refresh': {
      try {
        const q = await inv('pr_refresh_task', { task_id: id });
        S.detail = await inv('task_detail', { task_id: S.drawerId });
        renderDrawer(); toast('PR 状态 ' + (q.state || ''), 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      break;
    }
    case 'ai-review': {
      if (S.reviewing) break;
      S.reviewing = true; toast('AI 预审进行中…', 'ok');
      try {
        await inv('pre_review', { task_id: id });
        S.detail = await inv('task_detail', { task_id: S.drawerId });
        renderDrawer(); toast('AI 预审完成', 'ok');
      } catch (e) { toast(String(e.message || e), 'err'); }
      S.reviewing = false; break;
    }
    case 'copy-summary': {
      try {
        const q = await inv('task_detail', { task_id: id });
        const t2 = q.task; const h = (q.handoffs || [])[0];
        const md = `# ${t2.title}\n\n状态：${t2.status}\n验收标准：\n${(t2.acceptance || []).map((x) => '- ' + x).join('\n')}\n\n## 交接摘要\n${h ? h.summary_md : ''}\n\n改动文件：\n${h ? (h.files || []).join('\n') : ''}\n`;
        await navigator.clipboard.writeText(md);
        toast('摘要已复制', 'ok');
      } catch (e) { toast('复制失败：' + (e.message || e), 'err'); }
      break;
    }
    case 'dispatch': {
      el.disabled = true;
      try { await inv('dispatch_task', { task_id: id }); toast('已派发', 'ok'); await tick(); } catch (e) { toast(String(e), 'err'); el.disabled = false; }
      break;
    }
    case 'interrupt': {
      if (!(await askConfirm('确定中断当前运行？任务会进入阻塞，可重新派发。', { title: '中断运行', okLabel: '中断运行' }))) break;
      try { await inv('interrupt_run', { run_id: el.dataset.run }); toast('已发送中断请求', 'ok'); await tick(); } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'answer-question': {
      const box = el.closest('.q-box');
      const answers = {};
      if (box) {
        box.querySelectorAll('.q-field').forEach((f) => {
          const qid = f.dataset.qgroup;
          const picked = f.querySelector('input[type="radio"]:checked');
          const other = (f.querySelector('.q-other')?.value || '').trim();
          const val = other || (picked ? picked.value : '');
          answers[qid] = { answers: [val] };
        });
      }
      el.disabled = true;
      try { await inv('answer_question', { payload: { approval_id: id, answers } }); toast('回答已提交', 'ok'); await tick(); } catch (e) { toast(String(e), 'err'); el.disabled = false; }
      break;
    }
    case 'approve': {
      el.disabled = true;
      try { await inv('approve_approval', { approval_id: id, decision: el.dataset.decision }); toast('审批已提交', 'ok'); await tick(); } catch (e) { toast(String(e), 'err'); el.disabled = false; }
      break;
    }
    case 'accept': {
      try { await inv('review_task', { task_id: id, pass: true, note: '' }); toast('已验收通过', 'ok'); await tick(); }
      catch (e) {
        const msg = String(e);
        if (msg.includes('自动合并') || msg.includes('冲突')) {
          const ok = await askConfirm(msg + '\n\n要强制验收通过吗？任务分支会保留、不合入默认分支，稍后可手动合并。', { title: '分支合并冲突', okLabel: '强制通过（不合入分支）', danger: false });
          if (ok) {
            try { await inv('review_task', { task_id: id, pass: true, note: '', force: true }); toast('已强制验收通过（分支已保留）', 'ok'); await tick(); } catch (e2) { toast(String(e2), 'err'); }
          }
        } else { toast(msg, 'err'); }
      }
      break;
    }
    case 'reject': openRejectModal(id); break;
    case 'reopen-task': {
      try { await inv('reopen_task', { task_id: id }); toast('已移回待办', 'ok'); await tick(); } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'archive-task': {
      try { await inv('archive_task', { task_id: id }); toast('已归档', 'ok'); await tick(); } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'unarchive-task': {
      try { await inv('unarchive_task', { task_id: id }); toast('已取消归档', 'ok'); await tick(); } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'cancel-task': {
      if (!(await askConfirm('取消这个任务？未完成的子任务会一起取消。', { title: '取消任务', okLabel: '取消任务' }))) break;
      try { await inv('cancel_task', { task_id: id }); toast('已取消', 'ok'); await tick(); } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'mem-status': {
      try { await inv('set_memory_status', { id, status: el.dataset.status }); await tick(); } catch (e) { toast(String(e), 'err'); }
      break;
    }
    case 'mem-filter': S.memFilter = el.dataset.f; renderMain(); break;
    case 'handoff-to-memory': {
      const h = (S.detail?.handoffs || []).find((x) => x.id === id);
      if (!h) break;
      const files = (h.files || []).join('\n');
      const content = `${h.summary_md || ''}${files ? `\n\n改动文件：\n${files}` : ''}`;
      openMemoryModal({ kind: 'lesson', title: `任务「${S.detail.task.title}」交接`, content, task_id: S.detail.task.id });
      break;
    }
  }
}

// ---------- 需求对话 ----------

function resetChatState() {
  S.chat = { convs: [], convId: null, msgs: [], busy: false, draft: '', created: {} };
}

async function loadConvs() {
  S.chat.convs = (await inv('list_conversations', { project_id: S.projectId || '' })) || [];
  if (S.chat.convId && !S.chat.convs.some((c) => c.id === S.chat.convId)) S.chat.convId = null;
  if (!S.chat.convId && S.chat.convs.length) S.chat.convId = S.chat.convs[0].id;
  await loadMsgs();
}

async function loadMsgs() {
  if (!S.chat.convId) { S.chat.msgs = []; return; }
  const r = await inv('chat_messages', { conversation_id: S.chat.convId });
  S.chat.msgs = (r && r.messages) || [];
}

async function openChatPage() {
  try { await loadConvs(); } catch (e) { toast(String(e), 'err'); }
  renderChatPage(true);
}

function convListHtml() {
  const list = S.chat.convs || [];
  if (!list.length) return '<div class="conv-empty">还没有对话。<br>点上面「新对话」，说说你想做什么。</div>';
  return list.map((c) => `<div class="conv ${c.id === S.chat.convId ? 'on' : ''}" data-act="chat-select" data-id="${esc(c.id)}">
    <div class="ct"><span class="cn">${esc(c.title || '新对话')}</span><button class="cx" data-act="chat-del" data-id="${esc(c.id)}" title="删除对话">✕</button></div>
    <div class="cp">${esc((c.preview || '').slice(0, 44) || '（空）')} · ${c.message_count || 0} 条</div>
  </div>`).join('');
}

function chatHeadHtml() {
  const conv = (S.chat.convs || []).find((c) => c.id === S.chat.convId);
  const p = project();
  if (!conv) return '<span class="ttl">需求对话</span><span class="sp"></span><span class="chip">对话只读，不改仓库</span>';
  return `<span class="ttl">${esc(conv.title || '新对话')}</span><span class="chip">${esc(p?.name || '未选项目')}</span><span class="sp"></span><span class="chip">对话只读，不改仓库</span>`;
}

function proposalCreated(pr, convId) {
  const key = `${convId || ''}::${pr.title}`;
  if (S.chat.created[key]) return S.chat.created[key];
  const t = (S.tasks || []).find((x) => x.title === pr.title && x.status !== 'cancelled');
  return t ? t.id : '';
}

function proposalsHtml(msg) {
  const tasks = msg.meta && Array.isArray(msg.meta.tasks) ? msg.meta.tasks : [];
  if (!tasks.length) return '';
  const cards = tasks.map((pr, i) => {
    const created = proposalCreated(pr, S.chat.convId);
    const roleName = (S.roles.find((r) => r.id === pr.role_id) || {}).name || pr.role_id || '开发';
    const deps = (pr.depends_on || []).map((n) => `依赖提案 #${Number(n) + 1}`).join(' · ');
    const acc = Array.isArray(pr.acceptance) ? pr.acceptance : [];
    return `<div class="proposal ${created ? 'created' : ''}">
      <div class="pt"><span class="idx">#${i + 1}</span><span>${esc(pr.title)}</span><span class="chip">${ROLE_ICON[pr.role_id] || '🤖'} ${esc(roleName)}</span>${deps ? `<span class="dep">${esc(deps)}</span>` : ''}</div>
      ${pr.spec_md ? `<div class="ps">${esc(pr.spec_md)}</div>` : ''}
      ${acc.length ? `<ul>${acc.map((a) => `<li>${esc(a)}</li>`).join('')}</ul>` : ''}
      ${pr.verify_cmd ? `<div class="pcmd">验证：${esc(pr.verify_cmd)}</div>` : ''}
      <div class="pf">${created
        ? `<span class="created-tag">${IC.check} 已创建到看板</span><button class="btn xs ghost" data-act="open-task" data-id="${esc(created)}">查看任务</button>`
        : `<button class="btn sm primary" data-act="chat-create" data-id="${esc(msg.id)}" data-idx="${i}">${IC.plus} 创建任务</button><span class="dep">创建后进看板「就绪」，可手动派发</span>`}</div>
    </div>`;
  }).join('');
  return `<div class="proposals"><div class="prop-head">任务提案 · ${tasks.length}</div>${cards}</div>`;
}

function memoriesSavedHtml(msg) {
  const list = msg.meta && Array.isArray(msg.meta.saved_memories) ? msg.meta.saved_memories : [];
  if (!list.length) return '';
  const names = list.map((x) => `「${esc(x.title)}」`).join(' ');
  return `<div class="mem-saved"><span class="chip cyan">${IC.check} 已记住 ${list.length} 条</span><span class="ms-t">${names}</span><button class="btn xs ghost" data-act="goto-memories">去记忆库看</button></div>`;
}

function chatMsgsHtml() {
  const msgs = S.chat.msgs || [];
  if (!msgs.length) return `<div class="chat-empty"><div class="ce-t">先用对话把需求聊清楚</div><div>说背景、要改什么、怎么算做完。<br>助手会整理成任务提案，你点「创建任务」才写入看板。</div></div>`;
  const body = msgs.map((m) => {
    const isErr = m.meta && m.meta.error;
    return `<div class="msg ${esc(m.role)} ${isErr ? 'err' : ''}">
      <div class="bubble">${esc(m.content)}</div>
      ${m.role === 'assistant' ? proposalsHtml(m) + memoriesSavedHtml(m) : ''}
      <div class="mm">${esc(clockTime(m.created_at))}</div>
    </div>`;
  }).join('');
  const typing = S.chat.busy ? '<div class="typing">助手正在思考 <i></i><i></i><i></i></div>' : '';
  return body + typing;
}

function chatShellHtml() {
  return `<div class="page chat-page">
    <div class="page-head"><div><h1 class="page-title">需求<span class="grad">对话</span></h1><div class="page-sub">先用对话把需求聊清楚：助手整理成任务提案，你点「创建任务」才写入看板。</div></div></div>
    <div class="chat-wrap">
    <aside class="conv-pane">
      <div class="conv-head"><span>对话</span><button class="btn xs primary" data-act="chat-new">${IC.plus} 新对话</button></div>
      <div class="conv-list" id="convList">${convListHtml()}</div>
    </aside>
    <section class="chat-pane">
      <div class="chat-head" id="chatHead">${chatHeadHtml()}</div>
      <div class="chat-msgs" id="chatMsgs">${chatMsgsHtml()}</div>
      <form class="composer" data-form="chat">
        <textarea id="chatInput" placeholder="说说你的需求：要做什么、限制是什么、怎样算完成。Enter 发送，Shift+Enter 换行。">${esc(S.chat.draft || '')}</textarea>
        <div class="composer-row">
          <span class="hint2">只读代码上下文，不会改仓库；任务提案经你确认后才创建。</span>
          <button class="btn primary sm" type="submit" id="chatSendBtn" ${S.chat.busy ? 'disabled' : ''}>${IC.send} ${S.chat.busy ? '思考中…' : '发送'}</button>
        </div>
      </form>
    </section>
    </div>
  </div>`;
}

function renderChatPage(force = false) {
  const el = document.getElementById('main');
  if (!el) return;
  const key = S.chat.convId || '';
  if (force || el.dataset.chatKey !== key || !document.getElementById('chatMsgs')) {
    el.dataset.chatKey = key;
    el.innerHTML = chatShellHtml();
    const box = document.getElementById('chatMsgs');
    if (box) box.scrollTop = box.scrollHeight;
    return;
  }
  setHtml('convList', convListHtml());
  setHtml('chatHead', chatHeadHtml());
  const changed = setHtml('chatMsgs', chatMsgsHtml());
  const btn = document.getElementById('chatSendBtn');
  if (btn) {
    btn.disabled = !!S.chat.busy;
    btn.innerHTML = `${IC.send} ${S.chat.busy ? '思考中…' : '发送'}`;
  }
  const box = document.getElementById('chatMsgs');
  if (box && changed) box.scrollTop = box.scrollHeight;
}

async function sendChat() {
  const ta = document.getElementById('chatInput');
  if (!ta || S.chat.busy) return;
  const text = ta.value.trim();
  if (!text) return;
  if (!S.projectId) { toast('先在「项目管理」登记一个项目', 'err'); return; }
  S.chat.busy = true;
  S.chat.draft = '';
  ta.value = '';
  try {
    if (!S.chat.convId) {
      const r = await inv('create_conversation', { project_id: S.projectId, title: '' });
      S.chat.convId = r.id;
    }
    S.chat.msgs = [...(S.chat.msgs || []), { id: '__tmp_u', role: 'user', content: text, meta: {}, created_at: Date.now() / 1000 }];
    renderChatPage(true);
    const r = await inv('send_chat', { conversation_id: S.chat.convId, text });
    if (r && r.conversation_id) S.chat.convId = r.conversation_id;
    S.chat.convs = (await inv('list_conversations', { project_id: S.projectId || '' })) || [];
    await loadMsgs();
    if (r && Array.isArray(r.memories) && r.memories.length) {
      const names = r.memories.map((x) => `「${x.title || x.content || ''}」`).join(' ');
      toast(`已写入记忆库：${names}`, 'ok');
    }
  } catch (e) {
    S.chat.msgs = [...(S.chat.msgs || []).filter((m) => m.id !== '__tmp_u'), { id: '__tmp_e', role: 'assistant', content: `发送失败：${e && e.message ? e.message : String(e)}`, meta: { error: true }, created_at: Date.now() / 1000 }];
    toast(String(e && e.message ? e.message : e), 'err');
  } finally {
    S.chat.busy = false;
    renderChatPage(true);
    const ta2 = document.getElementById('chatInput');
    if (ta2) ta2.focus();
    await tick();
  }
}

async function createFromProposal(msgId, idx) {
  const msg = (S.chat.msgs || []).find((m) => m.id === msgId) || (S.chat.msgs || [])[idx];
  const pr = msg && msg.meta && Array.isArray(msg.meta.tasks) ? msg.meta.tasks[idx] : null;
  if (!pr) { toast('找不到这条任务提案', 'err'); return; }
  if (!S.projectId) { toast('先在「项目管理」登记一个项目', 'err'); return; }
  try {
    let parent = '';
    for (const n of (pr.depends_on || [])) {
      const prev = msg.meta.tasks[Number(n)];
      if (!prev) continue;
      const pid = S.chat.created[`${S.chat.convId || ''}::${prev.title}`] || ((S.tasks || []).find((t) => t.title === prev.title) || {}).id;
      if (pid) { parent = pid; break; }
    }
    const r = await inv('create_task', {
      project_id: S.projectId, title: pr.title, parent_id: parent, role_id: pr.role_id || 'role-dev',
      spec_md: pr.spec_md || '', acceptance: pr.acceptance || [], verify_cmd: pr.verify_cmd || '', status: 'ready',
    });
    const tid = (r && (r.id || (r.task && r.task.id))) || '';
    if (tid) S.chat.created[`${S.chat.convId || ''}::${pr.title}`] = tid;
    toast(`已创建任务：${pr.title}`, 'ok');
    await tick();
    renderChatPage();
  } catch (e) { toast(String(e && e.message ? e.message : e), 'err'); }
}

// ---------- 设置 ----------

function fmtBytes(n) {
  const x = Number(n || 0);
  if (x < 1024) return `${x} B`;
  if (x < 1048576) return `${(x / 1024).toFixed(1)} KB`;
  if (x < 1073741824) return `${(x / 1048576).toFixed(1)} MB`;
  return `${(x / 1073741824).toFixed(2)} GB`;
}

function renderSettings() {
  const st = S.settings;
  if (!st) return '<div class="page"><div class="page-head"><div><h1 class="page-title">设<span class="grad">置</span></h1></div></div><div class="empty">读取设置中…</div></div>';
  const srcLabel = { env: '环境变量 FLC_DATA_DIR（优先级最高，会覆盖界面设置）', config: '设置界面写入的 config.json', default: '默认位置（~/.flowlens-codex）' }[st.data_dir_source] || st.data_dir_source || '—';
  const argsSrc = { env: '环境变量 FLC_CODEX_ARGS', setting: '设置界面保存的值', default: '内置默认' }[st.codex_args_source] || st.codex_args_source || '—';
  const bins = [];
  if (st.env_data_dir) bins.push(`<div class="banner warn">检测到环境变量 FLC_DATA_DIR = ${esc(st.env_data_dir)}，它比界面设置优先。要让这里的「数据目录」生效，请从启动环境里去掉它。</div>`);
  if (st.auto_dispatch !== undefined && S.boot?.active_run && st.data_dir_setting && st.data_dir_setting !== st.data_dir) bins.push(`<div class="banner warn">当前进程仍在用旧目录 ${esc(st.data_dir)}；新目录已保存，重启应用后生效（原目录文件不会自动搬迁）。</div>`);
  if (st.env_data_dir && st.data_dir_setting && st.data_dir_setting !== st.env_data_dir) bins.push(`<div class="banner warn">已保存的数据目录（${esc(st.data_dir_setting)}）被环境变量覆盖，当前实际目录是 ${esc(st.data_dir)}。</div>`);
  const codexBanner = st.codex_ok
    ? `<div class="banner ok">已找到 codex：${esc(st.codex_version)}</div>`
    : `<div class="banner err">找不到可用的 codex（路径「${esc(st.codex_bin)}」跑不起来）。请填写 codex 可执行文件的绝对路径。</div>`;
  const metaitem = (k, v) => `<div class="meta-item"><div class="mk">${k}</div><div class="mv">${esc(v || '—')}</div></div>`;
  return `<div class="page">
    <div class="page-head"><div><h1 class="page-title">设<span class="grad">置</span></h1><div class="page-sub">数据目录、配置文件、模型参数与 codex 路径。程序（.app）与数据目录都可以完全离开 ~/.hermes。</div></div></div>
    <form class="set-wrap" id="settingsRoot" data-form="settings">
      ${bins.join('')}
      <div class="set-card">
        <h3>数据目录</h3>
        <div class="set-desc">数据库、日志、worktree 都放在这里。保存后需重启应用生效；原目录里的文件不会自动搬过去。<br>留空＝恢复默认目录 ${esc(st.data_dir_default)}。支持绝对路径或以 ~/ 开头。</div>
        <div class="path-row">
          <div class="path-box">当前生效：${esc(st.data_dir)}</div>
          <button type="button" class="btn sm" data-act="open-path" data-kind="data">${IC.folder} 打开</button>
        </div>
        <div class="set-grid" style="margin-top:12px">
          <div class="field"><label>数据目录路径 <span class="hint">留空用默认</span></label><input class="inp mono" name="data_dir" value="${esc(st.data_dir_setting || '')}" placeholder="${esc(st.data_dir_default)}" /></div>
          <div class="field"><label>来源</label><div class="path-box">${esc(srcLabel)}</div></div>
        </div>
        <div class="set-foot"><span class="grow"></span><button class="btn primary" type="submit">保存设置</button></div>
      </div>

      <div class="set-card">
        <h3>落盘位置</h3>
        <div class="meta-grid">
          ${metaitem('数据库', st.db_path)}
          ${metaitem('数据库大小', fmtBytes(st.db_size))}
          ${metaitem('配置文件', st.config_file)}
          ${metaitem('worktrees', st.worktrees_dir)}
          ${metaitem('日志目录', st.logs_dir)}
          ${metaitem('程序可执行文件', st.app_exe)}
          ${metaitem('程序所在目录', st.app_dir)}
          ${metaitem('版本', `v${st.version} · 并发 ${st.wip_global ?? 2}/${st.wip_per_project ?? 1}`)}
        </div>
        <div class="set-desc" style="margin-top:12px">备份策略：点按钮立即备份；此外应用启动时若距上次备份超过 20 小时会自动备一份。快照写到数据目录 <code>backups/</code>，保留份数 <input id="backup_keep" type="number" min="5" max="100" value="${esc(st.backup_keep || '20')}" style="width:64px;display:inline-block;padding:2px 6px"> 份 <button type="button" class="btn sm ghost" data-act="save-backup-keep">保存</button>。也可以导出脱敏数据包（不含 token/密钥）带到另一台机器导入恢复。</div>
        ${(st.backups || []).length ? `<div class="bk-list">${(st.backups || []).slice(0, 5).map((b) => `<div class="bk-row"><span class="mono">${esc(b.name)}</span><span>${fmtBytes(b.size)}</span><span>${esc(relTimeStable(b.mtime))}</span></div>`).join('')}</div>` : '<div class="hint" style="margin-top:6px">还没有备份文件。</div>'}
        ${S.lastRestore && S.lastRestore.file ? `<div class="hint" style="margin-top:8px">上次恢复：<code>${esc(S.lastRestore.file)}</code> · ${S.lastRestore.ok ? '行数一致' : '校验未通过：' + esc((S.lastRestore.mismatched || []).join('；') || S.lastRestore.error || '')} · ${esc(relTimeStable(S.lastRestore.at || 0))}</div>` : ''}
        <div class="set-foot">
          <button type="button" class="btn sm" data-act="open-path" data-kind="config">${IC.folder} 配置目录</button>
          <button type="button" class="btn sm" data-act="open-path" data-kind="worktrees">${IC.folder} worktrees</button>
          <button type="button" class="btn sm primary" data-act="backup-db">立即备份数据库</button>
          <button type="button" class="btn sm" data-act="open-path" data-kind="backups">${IC.folder} 备份目录</button>
          <button type="button" class="btn sm" data-act="export-pack">导出脱敏数据包</button>
          <button type="button" class="btn sm" data-act="import-pack">导入数据包</button>
          <button type="button" class="btn sm" data-act="open-path" data-kind="exports">${IC.folder} 导出目录</button>
          <button type="button" class="btn sm" data-act="open-path" data-kind="app">${IC.folder} 程序目录</button>
        </div>
      </div>

      <div class="set-card">
        <h3>常驻与开机自启</h3>
        ${(() => {
          const a = st.autostart || {};
          if (!a.supported) return '<div class="set-desc">当前系统暂不支持一键开机自启。</div>';
          return `<div class="set-desc">${a.enabled ? '已开启开机自启：登录 macOS 后自动启动本应用（LaunchAgent）。' : '未开启开机自启。'}</div>
          <div class="path-box mono">${esc(a.path || '—')}</div>
          <div class="set-foot"><span class="grow"></span><button type="button" class="btn ${a.enabled ? '' : 'primary'}" data-act="toggle-autostart" data-on="${a.enabled ? '1' : '0'}">${a.enabled ? '关闭开机自启' : '开启开机自启'}</button></div>`;
        })()}
      </div>

      <div class="set-card">
        <h3>版本更新</h3>
        <div class="set-desc">当前版本 v${esc(st.version)}。检查 GitHub Releases 是否有更新版本（只读查询，不自动下载）。</div>
        <div class="set-foot"><span class="grow"></span><button type="button" class="btn" data-act="check-update">检查更新</button></div>
      </div>

      <div class="set-card">
        <h3>记忆语义召回（可选）</h3>
        <div class="set-desc">开启后搜索记忆会额外走本地 embedding 模型（默认 http://127.0.0.1:11434，qwen3-embedding:0.6b-4k）做相似度召回，服务不可用时自动退回关键词检索。默认关闭。</div>
        <div class="set-desc mono">${esc(st.embedding_enabled ? '已开启 · ' + st.embedding_model : '已关闭（仅关键词）')}</div>
        <div class="set-foot"><span class="grow"></span><button type="button" class="btn ${st.embedding_enabled ? '' : 'primary'}" data-act="toggle-embedding" data-on="${st.embedding_enabled ? '1' : '0'}">${st.embedding_enabled ? '关闭语义召回' : '开启语义召回'}</button></div>
      </div>

      <div class="set-card">
        <h3>A2A 协作入口（可选）</h3>
        <div class="set-desc">开启后在本机回环（127.0.0.1）提供 A2A-lite 接口：外部 agent 凭 token 可提交任务、查询任务状态（POST /tasks、GET /tasks/{id}、GET /tasks、GET /.well-known/agent-card.json）。必须配置 token 才能开启，默认关闭。对外委派的任务默认每 60 秒自动拉取一次对端状态，变化时写事件并弹桌面通知。</div>
        <div class="set-desc mono">${esc((st.a2a_enabled ? '已开启' : '已关闭') + ' · 端口 ' + (st.a2a_port || 8791) + (st.a2a_port_listening ? '（监听中）' : '') + (st.a2a_token_set ? ' · token 已配置' : ' · 未配置 token'))}</div>
        <div class="field"><label>端口</label><input id="a2a_port" type="number" value="${esc(st.a2a_port || 8791)}"></div>
        <div class="field"><label>Token <span class="hint">留空表示不修改</span></label><input id="a2a_token" type="password" placeholder="${st.a2a_token_set ? '已配置，留空不改' : '设置一个 token'}"></div>
        <div class="set-foot"><button type="button" class="btn" data-act="save-a2a">保存 A2A 设置</button><button type="button" class="btn sm" data-act="toggle-a2a-autosync" data-on="${st.a2a_autosync ? '1' : '0'}">委派自动同步：${st.a2a_autosync ? '已开启' : '已关闭'}</button><span class="grow"></span><button type="button" class="btn ${st.a2a_enabled ? '' : 'primary'}" data-act="toggle-a2a" data-on="${st.a2a_enabled ? '1' : '0'}">${st.a2a_enabled ? '关闭 A2A' : '开启 A2A'}</button></div>
      </div>

      <div class="set-card">
        <h3>协作伙伴（A2A 出站）</h3>
        <div class="set-desc">把任务委派给另一个团队/实例的 FlowLens Codex（对方需先开启 A2A 入口并提供地址和 token）。token 只保存在本机数据库，界面不回显。仅允许本机回环或 https 地址。</div>
        ${(S.peers || []).length ? `<div class="bk-list" style="margin-top:10px">${S.peers.map((p) => `<div class="bk-row"><span class="grow"><b>${esc(p.name)}</b> <span class="mono" style="color:var(--fg-2)">${esc(p.url)}</span> ${p.token_set ? '' : '<span class="chip red">缺 token</span>'}</span><button type="button" class="btn sm ghost danger-text" data-act="peer-del" data-id="${esc(p.id)}">删除</button></div>`).join('')}</div>` : '<div class="hint" style="margin-top:8px">还没有协作伙伴。</div>'}
        <div class="set-grid" style="margin-top:12px">
          <div class="field"><label>名称</label><input class="inp" id="peer_name" placeholder="例如：测试团队"></div>
          <div class="field"><label>地址 <span class="hint">http://127.0.0.1:端口 或 https://…</span></label><input class="inp mono" id="peer_url" placeholder="http://127.0.0.1:8792"></div>
          <div class="field"><label>Token</label><input class="inp mono" id="peer_token" type="password" placeholder="对方 A2A token"></div>
        </div>
        <div class="set-foot" style="margin-top:8px"><button type="button" class="btn" data-act="peer-save">添加协作伙伴</button></div>
      </div>

      <div class="set-card">
        <h3>审批自动放行</h3>
        <div class="set-desc">每行一条命令前缀。任务运行中请求审批的命令只要以某条规则开头（后缀为空白、<code>;</code>、<code>|</code>、<code>&amp;</code> 或 <code>(</code>），引擎就会自动接受并记事件与审计，不再弹审批横幅；不命中的仍照常人工确认。只对「命令执行」类审批生效，含删除/提权/强推等危险片段的规则会被拒绝保存。</div>
        <div class="field"><label>规则列表 <span class="hint">例如：cargo test / pnpm build / git status</span></label><textarea class="inp mono" name="auto_approve_rules" rows="4" placeholder="cargo test&#10;cargo fmt&#10;pnpm build">${esc(st.auto_approve_rules || '')}</textarea></div>
        <div class="set-foot"><span class="grow"></span><button type="button" class="btn primary" data-act="save-auto-approve">保存放行规则</button></div>
      </div>

      <div class="set-card">
        <h3>Codex 与模型</h3>
        <div class="set-desc">派发任务和需求对话都调用这个可执行文件。参数改动保存后对下一次派发/对话立即生效，无需重启。</div>
        ${codexBanner}
        <div class="set-grid" style="margin-top:12px">
          <div class="field"><label>codex 可执行文件 <span class="hint">留空＝PATH 里的 codex</span></label><input class="inp mono" name="codex_bin" value="${esc(st.codex_bin_setting || '')}" placeholder="${esc(st.codex_bin_env || 'codex')}" /></div>
          <div class="field"><label>生效路径</label><div class="path-box">${esc(st.codex_bin)}${st.codex_bin_env ? '（来自 FLC_CODEX_BIN）' : ''}</div></div>
        </div>
        <div class="field"><label>额外参数 <span class="hint">留空＝默认（${esc(st.codex_args_default)}）</span></label><input class="inp mono" name="codex_args" value="${esc(st.codex_args_setting || '')}" placeholder="${esc(st.codex_args_default)}" /></div>
        <div class="meta-grid">
          ${metaitem('当前生效参数', st.codex_args)}
          ${metaitem('参数来源', argsSrc)}
        </div>
        <div class="set-foot"><span class="grow"></span><button class="btn primary" type="submit">保存设置</button></div>
      </div>

      <div class="set-card">
        <h3>预算、并发上限与预审</h3>
        <div class="set-desc">每日 token / 费用上限（所有项目合计，UTC 零点重置；0 = 不限制）。用到 80% 预警一次，用尽后自动暂停派发新任务、写事件并通知。</div>
        <div class="set-grid" style="margin-top:12px">
          <div class="field"><label>每日 token 预算</label><input class="inp mono" name="daily_budget_tokens" value="${esc(st.daily_budget_tokens || '')}" placeholder="0" /></div>
          <div class="field"><label>每日费用预算（美元）</label><input class="inp mono" name="daily_budget_cost_usd" value="${esc(st.daily_budget_cost_usd || '')}" placeholder="0" /></div>
        </div>
        <div class="set-grid" style="margin-top:12px">
          <div class="field"><label>今日已用</label><div class="path-box">${fmtNum(st.today_tokens || 0)} tokens · $${Number(st.today_cost_usd || 0).toFixed(2)} ${st.budget_paused ? '<span class="chip red">已熔断</span>' : st.budget_warn ? '<span class="chip amber">超 80%</span>' : ''}</div></div>
          <div class="field"><label>当前项目每日预算 <span class="hint">${S.projectId ? esc(project()?.name || '') : '先选项目'}（0 = 不单独限制）</span></label><div style="display:flex;gap:6px"><input class="inp mono" id="projBudgetTokens" placeholder="tokens" value="${esc(((st.project_budgets || {})[S.projectId] || {}).tokens || '')}" /><input class="inp mono" id="projBudgetCost" placeholder="美元" value="${esc(((st.project_budgets || {})[S.projectId] || {}).cost || '')}" /><button type="button" class="btn sm" data-act="save-proj-budget" ${S.projectId ? '' : 'disabled'}>保存项目预算</button></div></div>
        </div>
        <div class="set-desc" style="margin-top:12px;padding-top:10px;border-top:1px solid var(--line,#2a2f3a)"><b>并发上限</b>（1–8）：全局上限 = 同时在跑的任务数；单项目上限默认 1（同项目串行，避免工作区互踩）。占满时新任务自动排队；两个项目共用同一仓库路径时仍强制串行。</div>
        <div class="set-grid" style="margin-top:12px">
          <div class="field"><label>全局并发上限</label><input class="inp mono" name="wip_global" value="${esc(st.wip_global || '2')}" placeholder="2" /></div>
          <div class="field"><label>单项目并发上限</label><input class="inp mono" name="wip_per_project" value="${esc(st.wip_per_project || '1')}" placeholder="1" /></div>
        </div>
        <div class="set-desc" style="margin-top:12px">通知 Webhook：审批请求、任务通过/阻塞时 POST 一条 JSON（飞书/Slack/自定义均可，含 flowlens-codex://task/&lt;id&gt; 跳转链接）；留空关闭。</div>
        <div class="set-grid" style="margin-top:12px">
          <div class="field"><label>Webhook 地址</label><input class="inp mono" name="webhook_url" value="${esc(st.webhook_url || '')}" placeholder="https://open.feishu.cn/open-apis/bot/v2/hook/…" /></div>
        </div>
        <label class="check-line" style="display:flex;gap:8px;align-items:center;margin-top:10px"><input type="checkbox" name="auto_pre_review" ${st.auto_pre_review === 'true' ? 'checked' : ''}/> 进入待验收时自动跑 AI 预审</label>
        <div class="set-foot"><span class="grow"></span><button class="btn primary" type="submit">保存设置</button></div>
      </div>

      <div class="set-card" id="scheduleCard">
        <h3>定时计划</h3>
        <div class="set-desc">到点自动执行，每个定时项每天只跑一次；应用开着时每分钟检查一次。${S.projectId ? '' : '先选一个项目。'}</div>
        ${(S.schedules || []).length ? `<div class="bk-list">${S.schedules.map((x) => `<div class="bk-row"><label style="display:flex;gap:6px;align-items:center"><input type="checkbox" class="sch-ck" data-id="${esc(x.id)}" ${x.enabled ? 'checked' : ''}/><span>${esc(x.name || ({ daily_plan: '每日推进任务', daily_report: '生成日报', project_health: '项目体检' }[x.kind] || x.kind))}</span></label><span class="mono">${esc(x.time_of_day || '09:00')}</span>${x.period === 'weekly' ? `<span class="chip">每${['','一','二','三','四','五','六','日'][x.weekday || 1]}</span>` : x.period === 'monthly' ? `<span class="chip">每月 ${x.monthday || 1} 号</span>` : ''}${x.night_only ? '<span class="chip">夜间</span>' : ''}<span class="hint">${x.last_run_at ? esc(relTimeStable(x.last_run_at)) : '未运行'}</span><button type="button" class="btn ghost sm" data-act="del-schedule" data-id="${esc(x.id)}">删除</button></div>`).join('')}</div>` : '<div class="hint" style="margin-top:6px">还没有定时项。</div>'}
        <div class="set-grid" style="margin-top:12px">
          <div class="field"><label>类型</label><select class="inp" id="schKind"><option value="daily_plan">每日推进任务</option><option value="daily_report">生成日报</option><option value="project_health">项目体检</option></select></div>
          <div class="field"><label>执行时间 <span class="hint">HH:MM（本地时间）</span></label><input class="inp mono" id="schTime" value="09:00" /></div>
          <div class="field"><label>名称 <span class="hint">可留空</span></label><input class="inp" id="schName" placeholder="例如：每日推进" /></div>
          <div class="field"><label>目标 / 说明 <span class="hint">daily_plan 时作为子任务简报</span></label><input class="inp" id="schGoal" placeholder="可选" /></div>
          <div class="field"><label>周期</label><select class="inp" id="schPeriod"><option value="daily">每天</option><option value="weekly">每周</option><option value="monthly">每月</option></select></div>
          <div class="field"><label>每周几 / 每月几号 <span class="hint">周几用左框(1=周一)，每月用右框(1–28)</span></label><div style="display:flex;gap:6px"><select class="inp" id="schWeekday"><option value="1">周一</option><option value="2">周二</option><option value="3">周三</option><option value="4">周四</option><option value="5">周五</option><option value="6">周六</option><option value="7">周日</option></select><input class="inp mono" id="schMonthday" type="number" min="1" max="28" value="1" style="width:80px"/></div></div>
          <div class="field"><label>时段</label><label style="display:flex;gap:6px;align-items:center;font-size:13px;height:34px"><input type="checkbox" id="schNight"/> 仅夜间（22:00–07:00）</label></div>
        </div>
        <div class="set-foot">
          <button type="button" class="btn sm" data-act="run-schedules">${IC.pulse} 立即检查到点项</button>
          <span class="grow"></span>
          <button type="button" class="btn primary sm" data-act="add-schedule">添加定时项</button>
        </div>
      </div>

      <div class="set-card">
        <h3>报告与体检</h3>
        <div class="set-desc">基于本地数据统计；成功率较上周期下降超过 10 个百分点会自动标出回归。</div>
        <div class="set-foot" style="justify-content:flex-start">
          <button type="button" class="btn sm" data-act="gen-report" data-days="1">生成日报</button>
          <button type="button" class="btn sm" data-act="gen-report" data-days="7">项目周报</button>
          <button type="button" class="btn sm" data-act="weekly-global">全局周报</button>
          <button type="button" class="btn sm" data-act="weekly-export">导出全局周报</button>
        </div>
        <label class="check-line" style="display:flex;gap:8px;align-items:center;margin-top:10px"><input type="checkbox" id="weeklyAutoChk" ${st.weekly_report_auto !== false ? 'checked' : ''}/> 每 7 天自动生成全局周报到 exports 目录 <span class="hint">上次：${st.weekly_report_last ? clockTime(Number(st.weekly_report_last)) : '还没有'}</span></label>
        <label class="check-line" style="display:flex;gap:8px;align-items:center;margin-top:6px"><input type="checkbox" id="weeklyPushChk" ${st.weekly_report_push !== false ? 'checked' : ''}/> 周报生成后推送通知（走已配置的 Webhook）</label>
        <div class="set-foot" style="justify-content:flex-start">
          <button type="button" class="btn sm" data-act="project-health">项目体检</button>
          <button type="button" class="btn sm" data-act="verify-backup">备份一致性校验</button>
        </div>
      </div>
    </form>
  </div>`;
}

// ---------- 事件绑定 ----------

function bind() {
  document.addEventListener('click', (e) => {
    const el = e.target.closest('[data-act]');
    if (!el) return;
    act(el.dataset.act, el, e);
  });
  document.addEventListener('submit', async (e) => {
    const f = e.target;
    if (!f.dataset || !f.dataset.form) return;
    e.preventDefault();
    try { await submitForm(f); } catch (err) { toast(String(err), 'err'); }
  });
  document.addEventListener('change', async (e) => {
    if (e.target.id === 'projSelect') {
      S.projectId = e.target.value;
      localStorage.setItem('flc.project', S.projectId);
      resetChatState();
      await tick();
    } else if (e.target.classList && e.target.classList.contains('sch-ck')) {
      const sid = e.target.dataset.id;
      const cur = (S.schedules || []).find((x) => x.id === sid) || {};
      try {
        await inv('upsert_schedule', { id: sid, project_id: S.projectId, name: cur.name || '', kind: cur.kind, time_of_day: cur.time_of_day || '09:00', goal: cur.goal || '', enabled: e.target.checked, night_only: !!cur.night_only, period: cur.period || 'daily', weekday: cur.weekday || 1, monthday: cur.monthday || 1 });
        S.schedules = await inv('list_schedules', { project_id: S.projectId });
        S.settingsDirty = true; renderMain();
      } catch (err) { toast(String(err.message || err), 'err'); }
    } else if (e.target.id === 'autoToggle') {
      try { await inv('set_auto_dispatch', { on: e.target.checked }); toast(e.target.checked ? '自动派发已开' : '自动派发已关', 'ok'); await tick(); } catch (err) { toast(String(err), 'err'); }
    }
  });
  document.addEventListener('input', (e) => {
    if (e.target && e.target.id === 'chatInput') S.chat.draft = e.target.value;
    if (e.target && e.target.id === 'boardSearch') {
      const pos = e.target.selectionStart;
      S.boardQ = e.target.value;
      renderMain();
      const el2 = document.getElementById('boardSearch');
      if (el2) { el2.focus(); el2.setSelectionRange(pos, pos); }
    }
    if (e.target && e.target.id === 'memSearch') {
      const pos = e.target.selectionStart;
      S.memQ = e.target.value;
      renderMain();
      const el2 = document.getElementById('memSearch');
      if (el2) { el2.focus(); el2.setSelectionRange(pos, pos); }
    }
  });
  document.addEventListener('input', (e) => {
    if (e.target && e.target.id === 'paletteInput') {
      const pos = e.target.selectionStart;
      if (!S.palette) S.palette = { q: '' };
      S.palette.q = e.target.value;
      S.palette.idx = 0;
      renderPaletteResults();
    }
  });
  document.addEventListener('keydown', (e) => {
    if (e.target && e.target.id === 'chatInput' && e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      if (!S.chat.busy) sendChat();
      return;
    }
    if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey) {
      const k = (e.key || '').toLowerCase();
      const typing = e.target && (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA' || e.target.isContentEditable);
      if (k === 'p' && !typing) { e.preventDefault(); openPalette(); return; }
      if (k === 'n' && !typing && S.projects.length && !S.modal) { e.preventDefault(); openTaskModal(); return; }
      if (k === 'k' && !typing) {
        e.preventDefault();
        S.page = 'board';
        tick().then(() => { const el = document.getElementById('boardSearch'); if (el) { el.focus(); el.select(); } });
        return;
      }
    }
    if (S.palette && S.palette.open) {
      const items = paletteItems();
      if (e.key === 'Escape') { e.preventDefault(); closePalette(); return; }
      if (e.key === 'ArrowDown') { e.preventDefault(); S.palette.idx = (S.palette.idx + 1) % Math.max(items.length, 1); paintPaletteSel(); return; }
      if (e.key === 'ArrowUp') { e.preventDefault(); S.palette.idx = (S.palette.idx - 1 + items.length) % Math.max(items.length, 1); paintPaletteSel(); return; }
      if (e.key === 'Enter') { e.preventDefault(); const it = items[S.palette.idx]; if (it) paletteGo(it); return; }
    }
    if (e.key === 'Escape') {
      const mw = document.getElementById('modalWrap');
      if (S.modal || (mw && mw.classList.contains('open'))) { closeModal(); return; }
      if (S.drawerId) { S.drawerId = null; S.detail = null; renderDrawer(); }
    }
  });
  // 实时流：监听 Rust 事件
  try {
    tauri().event.listen('flc-event', (e) => {
      const p = e.payload || {};
      if (p.type === 'delta' && S.boot?.active_run && p.run_id === S.boot.active_run.id) {
        if (S.live.runId !== p.run_id) { S.live.runId = p.run_id; S.live.text = ''; }
        S.live.text += p.delta || '';
        if (S.live.text.length > 60000) S.live.text = S.live.text.slice(-40000);
        updateLiveFeed();
      } else if (['dispatch', 'task_status', 'run_finished', 'approval', 'approval_done'].includes(p.type)) {
        setTimeout(() => tick(), 150);
      }
    });
  } catch (e) { console.warn('event listen failed', e); }
}

// ---------- 启动 ----------

async function init() {
  bind();
  try {
    await refreshBoot();
    S.projects = await inv('list_projects');
    S.roles = await inv('list_roles');
    const saved = localStorage.getItem('flc.project');
    S.projectId = S.projects.find((p) => p.id === saved)?.id || S.projects[0]?.id || null;
    S.page = S.projects.length ? 'overview' : 'overview';
    await refreshPageData();
    renderChrome(); renderMain();
  } catch (e) {
    document.getElementById('main').innerHTML = `<div class="onboard"><h1>初始化失败</h1><p>${esc(e.message || e)}</p></div>`;
    return;
  }
  setInterval(() => tick(), 2200);
  updateElapsed();
  updateClock();
  setInterval(() => {
    updateElapsed();
    updateClock();
    if (S.live.runId && S.boot?.active_run && S.live.runId !== S.boot.active_run.id) { S.live = { runId: null, text: '' }; }
  }, 1000);
}

init();
