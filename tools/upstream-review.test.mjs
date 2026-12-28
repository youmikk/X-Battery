import test from 'node:test';
import assert from 'node:assert/strict';
import { inspect, review } from './upstream-review.mjs';

const head = 'b'.repeat(40);
const row = { repo: 'example/drivers', commit: 'a'.repeat(40), issues: '#146 #159' };
const data = { status: 'ahead', total_commits: 1, commits: [{ sha: head }], files: [
  { filename: 'src/drivers/rapoo.rs', changes: 2,
    patch: '@@ ...\n-context VT9 Pro 24AE:185A FF00:0002\n+return 0; // M350 0x24ae, 0x187b battery' },
  { filename: 'tests/unsafe|<img>\n# [bad](link)', patch: '+case', changes: 1 },
]};
const mock = (compare = data) => path => path.endsWith('/HEAD') ? { sha: head }
  : path.includes('/compare/') ? compare : {license:{spdx_id:'MIT'}};

test('removed and added model hints keep source, issue candidates and unverified status', () => {
  const result = inspect(row, mock());
  assert.deepEqual(result.files[0].ids, ['24AE:185A','FF00:0002','24AE:187B']);
  assert.deepEqual(result.files[0].models, ['VT9 Pro','M350']);
  const report = review([row], mock());
  assert.equal(report.failed, 0);
  for (const s of [row.commit, head, '#146 #159', 'MIT', '未实机验证', 'battery']) {
    assert.ok(report.markdown.includes(s));
  }
  assert.doesNotMatch(report.markdown, /<img>|\[bad\]|return 0/);
});

test('no comparison for an unchanged revision', () => {
  let calls = 0;
  const result = review([row], () => { calls++; return {sha:row.commit}; });
  assert.equal(calls, 1);
  assert.equal(result.failed, 0);
});

test('a failed split retains initial evidence but cannot pass review', () => {
  const mid = 'c'.repeat(40);
  const report = review([row], path => {
    if (path.endsWith('...' + mid)) throw Error('private response');
    return mock({...data, total_commits: 2,
      commits:[{sha:mid},{sha:head,parents:[{sha:mid}]}],
      files:Array(300).fill(data.files[0])})(path);
  });
  assert.equal(report.failed, 1);
  assert.match(report.markdown, /分段查询失败/);
  assert.match(report.markdown, /M350/);
  assert.doesNotMatch(report.markdown, /private response/);
});

test('partial results, history rewrites and missing driver patches remain incomplete', () => {
  for (const diff of [{status:'diverged'}, {total_commits:251}, {files:Array(300).fill(data.files[0])},
      {files:[{filename:'engine/frame.c', changes:10}]}]) {
    assert.equal(review([row], mock({...data,...diff})).failed, 1);
  }
});

test('failed lookup cannot stop the next project or expose response data', () => {
  const result = review([row, {...row,repo:'next/driver'}], p => {
    if (p.includes(row.repo)) throw new Error('private response');
    return mock()(p);
  });
  assert.equal(result.failed, 1);
  assert.doesNotMatch(result.markdown, /private response/);
  assert.match(result.markdown, /next\/driver/);
});

test('a capped comparison splits and merges repeated paths without losing either half', () => {
  const mid = 'c'.repeat(40);
  const result = inspect(row, p => {
    if (p.endsWith(row.commit + '...' + head)) return {...data, total_commits: 2,
      commits:[{sha:mid},{sha:head,parents:[{sha:mid}]}], files:Array(300).fill(data.files[0])};
    if (p.endsWith('...' + mid)) return {...data, commits:[{sha:mid}],
      files:[{filename:data.files[0].filename, patch:'+ K99 05AC:024F'}]};
    return mock()(p);
  });
  assert.deepEqual(result.problems, []);
  assert.equal(result.files.length, 2);
  assert.deepEqual(result.files[0].models, ['K99','VT9 Pro','M350']);
});
