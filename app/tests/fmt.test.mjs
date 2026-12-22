import test from 'node:test';
import assert from 'node:assert/strict';
import {
  esc, fmtNum, fmtDuration, relTime, relTimeStable, STATUS, groupBoard, sortTasksByTree, summarizeApproval,
  describeEvent, memKindLabel, approvalStatusLabel,
} from '../src/fmt.js';

test('esc 转义 HTML 特殊字符', () => {
  assert.equal(esc('<b a="1">&\'</b>'), '&lt;b a=&quot;1&quot;&gt;&amp;&#39;&lt;/b&gt;');
  assert.equal(esc(null), '');
});

test('fmtNum 千分位缩写', () => {
  assert.equal(fmtNum(0), '0');
  assert.equal(fmtNum(999), '999');
  assert.equal(fmtNum(1500), '1.5k');
  assert.equal(fmtNum(2300000), '2.30M');
});

test('fmtDuration 时分秒', () => {
  assert.equal(fmtDuration(0), '0s');
  assert.equal(fmtDuration(65), '1m05s');
  assert.equal(fmtDuration(3725), '1h02m');
});

test('relTime 相对时间', () => {
  const now = 1000000;
  assert.equal(relTime(now - 1, now), '刚刚');
  assert.equal(relTime(now - 30, now), '30 秒前');
  assert.equal(relTime(now - 300, now), '5 分钟前');
  assert.equal(relTime(now - 7200, now), '2 小时前');
  assert.equal(relTime(now - 200000, now), '2 天前');
  assert.equal(relTime(0), '—');
});

test('relTimeStable 一分钟内不逐秒变化', () => {
  const now = 1000000;
  assert.equal(relTimeStable(now - 1, now), '刚刚');
  assert.equal(relTimeStable(now - 59, now), '刚刚');
  assert.equal(relTimeStable(now - 300, now), '5 分钟前');
  assert.equal(relTimeStable(0), '—');
});

test('groupBoard 合并 todo/ready，已取消与已归档各自独立成列', () => {
  const cols = groupBoard([
    { id: 'a', status: 'todo' }, { id: 'b', status: 'ready' }, { id: 'c', status: 'running' },
    { id: 'd', status: 'review' }, { id: 'e', status: 'done' }, { id: 'f', status: 'cancelled' },
    { id: 'g', status: 'blocked' },
  ]);
  assert.deepEqual(cols.todo.map((t) => t.id), ['a', 'b']);
  assert.equal(cols.running.length, 1);
  assert.equal(cols.review.length, 1);
  assert.deepEqual(cols.done.map((t) => t.id), ['e']);
  assert.deepEqual(cols.cancelled.map((t) => t.id), ['f']);
  assert.equal(cols.blocked.length, 1);
});

test('sortTasksByTree 父任务在前、子任务紧随', () => {
  const out = sortTasksByTree([
    { id: 'c', parent_id: 'a' }, { id: 'b', parent_id: null }, { id: 'a', parent_id: null }, { id: 'd', parent_id: 'c' },
  ]);
  assert.deepEqual(out.map((t) => t.id), ['b', 'a', 'c', 'd']);
});

test('sortTasksByTree 孤儿任务不丢', () => {
  const out = sortTasksByTree([{ id: 'x', parent_id: 'ghost' }, { id: 'y', parent_id: null }]);
  assert.equal(out.length, 2);
});

test('summarizeApproval 提取命令数组与 cwd', () => {
  const s = summarizeApproval('command', { command: ['bash', '-lc', 'ls'], cwd: '/tmp' });
  assert.match(s, /bash -lc ls/);
  assert.match(s, /cwd: \/tmp/);
  const s2 = summarizeApproval('other', { foo: 1 });
  assert.match(s2, /"foo": 1/);
});

test('summarizeApproval file_change 拼接变更', () => {
  const s = summarizeApproval('file_change', { changes: [{ kind: 'update', path: 'a.rs' }] });
  assert.match(s, /update: a\.rs/);
});

test('describeEvent 覆盖关键事件', () => {
  assert.match(describeEvent('dispatch', { attempt: 2, role: '开发', branch: 'codex/x-a2' }), /第 2 次尝试/);
  assert.match(describeEvent('verify', { ok: false, exit: 101, output: 'boom' }), /验证失败.*exit 101/);
  assert.match(describeEvent('accepted', { note: '' }), /验收通过/);
  assert.match(describeEvent('rejected', { note: '不合格' }), /打回：不合格/);
  assert.match(describeEvent('run_end', { status: 'failed', reason: 'boom' }), /失败/);
  assert.equal(describeEvent('unknown_kind', { a: 1 }), '{"a":1}');
});

test('标签映射', () => {
  assert.equal(memKindLabel('pitfall'), '坑点');
  assert.equal(memKindLabel('weird'), 'weird');
  assert.equal(approvalStatusLabel('pending'), '待审批');
  assert.equal(approvalStatusLabel('allowed_always'), '本会话允许');
  assert.equal(STATUS.running.col, 'running');
  assert.equal(STATUS.ready.col, 'todo');
});
