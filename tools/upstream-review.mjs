// Treat upstream patches as inert text. Never load a checkout or run a contributor's code.
import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const sha = /^[a-f0-9]{40}$/;
const safeRepo = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;
const api = endpoint => JSON.parse(execFileSync('gh', ['api', endpoint], {
  encoding: 'utf8', maxBuffer: 32 * 1024 * 1024, timeout: 30_000, stdio: ['ignore', 'pipe', 'pipe'],
}));

function category(name) {
  if (/(?:^|[./_-])(?:tests?|fixtures?|replay|captures?)(?:[./_-]|$)/i.test(name)) return '测试/样本';
  if (/\.md$|^docs\//i.test(name)) return '文档';
  if (/(?:^|\/)(?:engine|drivers?|hid|protocols?|backends?|core)\//i.test(name)
      || /poller|protocol|devices?\.(rs|ts|js|c|cs)$/i.test(name)) return '设备/协议';
  if (/widget|ui\/|dashboard|tray|menu|settings|\.css$/i.test(name)) return '界面/设置';
  return '其他';
}

function hints(file) {
  // Added and removed lines both matter. An identifier isn't proof of support.
  const patch = file.patch || '';
  const lines = patch.split('\n').filter(l => /^[+-]/.test(l)).join('\n').slice(0, 160000);
  // Prefer model-like tokens (X23SE, VT9 Pro, GS3104T). Skip control flow,
  // language types, USB interface labels and bare hexadecimal identifiers.
  const models = lines.match(/\b[A-Z]{1,8}-?\d{1,5}[A-Za-z]{0,3}\b(?:[ -](?:Pro|PRO|Max|MAX|Ultra|ULTRA|V\d+))?/g) || [];
  const ids = [...lines.matchAll(/\b(?:0x)?([0-9a-f]{4})(?:\s*:\s*|,\s*0x)([0-9a-f]{4})\b/gi)]
    .map(m => (m[1] + ':' + m[2]).toUpperCase());
  const keywords = ['battery','charging','pairing','receiver','sleep','polling','dpi','hidpp','bluetooth','电量','休眠','回报率'];
  const terms = keywords.filter(k => lines.toLowerCase().includes(k));
  return {
    models: [...new Set(models.filter(m => !/^(?:(?:u|i|f|x|int|uint|sha|win|mi|col|v|rev)\d+|[a-f0-9]{4})$/i.test(m)))].slice(0, 8),
    ids: [...new Set(ids)].slice(0, 8), terms,
    missing: !file.patch && file.changes > 0,
  };
}

export function classify(entry, head, license, compare) {
  const url = 'https://github.com/' + entry.repo;
  const base = { ...entry, head, license, url, files: [], problems: [] };
  if (head === entry.commit) return base;
  if (compare.status !== 'ahead' || !Number.isInteger(compare.total_commits)
      || compare.total_commits <= 0 || !Array.isArray(compare.files)) {
    throw Error('无法确认提交历史连续，请核查固定版本与 HEAD');
  }
  const files = compare.files.map(f => ({
    name: f.filename, kind: category(f.filename), ...hints(f),
  }));
  // Compare may silently cap file lists or omit patches. Don't report a clean scan.
  if (files.length >= 300 || compare.commits?.length !== compare.total_commits
      || compare.commits?.at(-1)?.sha !== head) base.problems.push('提交或文件清单可能截断');
  if (files.some(f => f.missing && f.kind === '设备/协议')) base.problems.push('部分协议补丁缺失');
  return { ...base, url: url + '/compare/' + entry.commit + '...' + head,
    count: compare.total_commits, files };
}

// Bisect only along a verified commit range. The resulting list describes
// touched paths (including intermediate changes), not just the net patch.
function range(entry, head, license, fetch, budget) {
  if (--budget.remaining < 0) throw Error('Compare request limit');
  const diff = fetch('repos/' + entry.repo + '/compare/' + entry.commit + '...' + head);
  const result = classify(entry, head, license, diff);
  if (!result.problems.length || !diff.commits || diff.commits.length < 2) return result;
  // Chronological order may include a side branch which diverged before
  // the pinned SHA. Split along the first-parent chain of the compared tip.
  const parents = new Map(diff.commits.map(c => [c.sha, c.parents?.[0]?.sha]));
  const chain = [];
  let cursor = head;
  while (parents.has(cursor) && chain.length < parents.size) {
    chain.push(cursor);
    cursor = parents.get(cursor);
  }
  if (chain.length < 2) return result;
  const mid = chain[Math.floor(chain.length / 2)];
  if (!sha.test(mid) || mid === head || mid === entry.commit) return result;
  let left, right;
  try {
    left = range(entry, mid, license, fetch, budget);
    right = range({...entry, commit:mid}, head, license, fetch, budget);
  } catch {
    // Keep the original, visibly incomplete report if the split cannot be verified.
    result.problems.push('分段查询失败，保留初次对比结果');
    return result;
  }
  if (left.count + right.count !== result.count) return result;
  const merged = new Map();
  for (const file of [...left.files, ...right.files]) {
    const prev = merged.get(file.name);
    if (!prev) { merged.set(file.name, file); continue; }
    for (const k of ['terms','ids','models']) prev[k] = [...new Set([...prev[k], ...file[k]])];
    prev.missing ||= file.missing;
  }
  return { ...result, files:[...merged.values()], split:true,
    problems:[...new Set([...left.problems, ...right.problems])] };
}

export function inspect(entry, fetch = api) {
  const { repo, commit } = entry;
  if (!safeRepo.test(repo) || !sha.test(commit) || repo.split('/').some(x => /^\.{1,2}$/.test(x))) {
    throw Error('无效的仓库或固定提交');
  }
  const root = 'repos/' + repo;
  const head = fetch(root + '/commits/HEAD').sha;
  if (!sha.test(head)) throw Error('HEAD 查询失败');
  if (head === commit) return classify(entry, head, null);
  const license = fetch(root).license?.spdx_id || '待核查';
  return range(entry, head, license, fetch, {remaining: 25});
}

// Escape all untrusted text. Never write raw patch excerpts to the Actions summary.
const clean = s => String(s).replace(/[^\p{L}\p{N} .,:/_+-]/gu, ' ').slice(0, 150);
export function render(row) {
  const { repo, commit, head, problems, files } = row;
  const title = '### [' + repo + '](' + row.url + ') · ' + commit.slice(0, 8) + ' → ' + head.slice(0, 8);
  if (head === commit) return [title + ' · 无变更'];
  const counts = new Map();
  for (const f of files) counts.set(f.kind, (counts.get(f.kind) || 0) + 1);
  const out = [title, '', row.count + ' 个提交 · ' + [...counts].map(([k,n]) => k+' '+n).join('，'),
    '', '仓库许可 ' + clean(row.license) + ' · 待核查议题 ' + (row.issues?.match(/#\d+/g)?.join(' ') || '无'),
    '', '证据等级为上游代码差异，型号与接口是候选线索，未实机验证。'];
  for (const p of problems) out.push('', '**未完成** ' + p);
  if (row.split) out.push('', '按提交区间分段核对，统计触及过的文件，含中途撤销的改动。');
  const relevant = files.filter(f => f.kind === '设备/协议' || f.kind === '测试/样本' || f.ids.length)
    .sort((a,b) => Number(b.missing) - Number(a.missing) || Number(b.kind === '设备/协议') - Number(a.kind === '设备/协议'));
  if (relevant.length) out.push('', '| 类别 | 文件 | 型号线索 | 标识或接口 | 变化线索 |',
    '|---|---|---|---|---|');
  for (const f of relevant.slice(0, 40)) {
    out.push('| '+[f.kind, f.name, f.models.join(', '), f.ids.join(' '), f.missing ? '无补丁' : f.terms.join(' ')]
      .map(x => clean(x) || '—').join(' | ')+' |');
  }
  if (relevant.length > 40) out.push('', '其余 ' + (relevant.length - 40) + ' 项见上方完整差异。');
  return out;
}

export function review(entries, fetch = api) {
  const lines = ['## 上游待审查清单', '', '议题来自跟踪表。逐项确认型号、接口和许可后再移植，本工具不会推进固定提交。'];
  let failed = 0;
  for (const entry of entries) {
    try {
      const result = inspect(entry, fetch);
      lines.push('', ...render(result));
      if (result.problems.length) failed++;
    } catch {
      failed++;
      lines.push('', '**未完成** ' + clean(entry.repo) + ' 查询失败或提交历史不连续。');
    }
  }
  return { markdown: lines.join('\n') + '\n', failed };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const entries = JSON.parse(readFileSync(new URL('./upstreams.json', import.meta.url), 'utf8'));
  const selected = entries.filter(e => !process.argv[2] || e.repo === process.argv[2]);
  if (!selected.length) throw Error('No matching upstream');
  const { markdown, failed } = review(selected);
  process.stdout.write(markdown);
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, markdown);
  if (failed) process.exitCode = 1;
}
