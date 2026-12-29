// A local preflight only. Never pushes, creates a PR or contacts a remote.
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { assess } from './adaptation-report.mjs';

const allowed = /^(?:protocols\/(?:mice|keyboards|headsets|gamepads)\/[a-z0-9_-]+\.json|src\/backends\/[a-z0-9_/-]+\.(?:rs|in)|src\/compatibility\.rs|docs\/(?:passive|query-models|COMPATIBILITY|PROTOCOLS)\.md)$/;
export const sensitive = /(?:\b[A-Z]:[\\/]|\/(?:Users|home)\/|(?:[a-f\d]{2}[:_-]){5}[a-f\d]{2}|(?:serial(?:[ _-]?number)?|序列号|password|access_token|api_key|bluetooth_address|mac_address|s\/n)["']?\s*[:=：]\s*["']?[^\s"',}]+|github_pat_|gh[pousr]_[a-z\d]{20}|BEGIN [A-Z ]*PRIVATE KEY|[\x00-\x08\x0b\x0c\x0e-\x1f\x7f\u202a-\u202e\u2066-\u2069])/i;

export function preview({owner, visibility, base, branch, commits, record}) {
  if (!/^[a-z0-9][a-z0-9-]{0,38}$/i.test(owner) || /^youmikk$/i.test(owner)
      || !['public','private'].includes(visibility) || !['main','v2'].includes(base)
      || !/^adapt\/[\p{Letter}\p{Number}_.-]{1,80}$/u.test(branch) || sensitive.test(branch)) {
    throw Error('请核对个人 Fork、可见范围、目标分支及 adapt/ 分支');
  }
  if (!commits.length || commits.length > 50) throw Error('请检查本次适配提交范围');
  const rows = [];
  for (const {sha, changes, patch, message} of commits) {
    if (!/^[a-f0-9]{40}$/.test(sha) || !changes.length || changes.some(
      ({file, added, removed}) => !allowed.test(file) || !Number.isSafeInteger(added) || !Number.isSafeInteger(removed)
    )) throw Error('包含非设备适配文件、二进制或空提交，请逐项人工审查');
    if (sensitive.test(message) || sensitive.test(patch)) {
      throw Error('历史中可能包含隐私信息，请先在本机检查，已隐藏内容');
    }
    rows.push(sha, ...changes.map(c => '  ' + c.file + '  +' + c.added + '  −' + c.removed));
  }
  const target = owner + '/X-Battery ' + branch + ' (' + visibility + ') → youmikk/X-Battery ' + base;
  const result = record ? assess(record) : null;
  if (result?.ready && record.testedCommit !== commits.at(-1).sha) throw Error('请核对实测版本');
  const question = !result ? '是否允许上传这些提交到个人 Fork 并运行一次云端构建？不包含 PR 授权。'
    : result.ready ? '本机已验证本次适配。是否将以上改动提交到 GitHub，向 youmikk/X-Battery 创建 PR？\n提交 PR ｜ 仅保留本地 ｜ 继续完善 ｜ 导出补丁'
    : '继续排查，保留本地改动。';
  return {ready: result?.ready ?? false, text: [target, ...rows,
    '尚未上传。请另行核对每次提交的完整差异、作者信息和实际可见范围。',
    result?.text, question].filter(Boolean).join('\n')};
}

export function history(ref, cwd = process.cwd()) {
  const git = (...args) => execFileSync('git', ['--no-pager','--no-replace-objects', ...args],
    {cwd, encoding:'utf8', stdio:['ignore','pipe','pipe'], maxBuffer: 4 * 1024 * 1024}).trimEnd();
  if (!/^refs\/remotes\/[a-z0-9_-]+\/(?:main|v2)$/i.test(ref)) throw Error('base');
  const branch = git('branch','--show-current');
  const head = git('rev-parse','HEAD');
  const base = git('rev-parse','--verify',ref);
  git('merge-base','--is-ancestor',base,head);
  const range = base + '..' + head;
  if (git('status','--porcelain','--untracked-files=all') || git('rev-list','--merges',range)
      || git('rev-parse','--is-shallow-repository') !== 'false') throw Error('history');
  const ids = git('rev-list','--reverse','--max-count=51',range).split('\n').filter(Boolean);
  if (ids.length > 50) throw Error('history');
  const commits = ids.map(sha => {
    const diff = ['diff-tree','--no-commit-id','--no-ext-diff','--no-textconv','--no-renames','--no-color','-r',sha];
    const modes = git(...diff,'--raw').split('\n');
    if (modes.some(line=>!/^:(000000|100644) (000000|100644) /.test(line))) throw Error('mode');
    const changes = git(...diff,'--numstat','-z').split('\0').filter(Boolean).map(line => {
      const [a,r,...file] = line.split('\t');
      return {file:file.join('\t'),added:Number(a),removed:Number(r)};
    });
    return {sha,changes,patch:git(...diff,'-p','-U0'),message:git('show','-s','--format=%an <%ae>%n%cn <%ce>%n%B',sha)};
  });
  if (git('rev-parse','HEAD') !== head || git('branch','--show-current') !== branch) throw Error('changed');
  return {branch, commits, baseSha:base};
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const [owner,visibility,ref,report] = process.argv.slice(2);
    if (![5,6].includes(process.argv.length)) throw Error('arguments');
    const record = report ? JSON.parse(readFileSync(report,'utf8').replace(/^\uFEFF/,'')) : undefined;
    if (report && !record) throw Error('record');
    const result = preview({owner,visibility,base:ref.split('/').at(-1),...history(ref),record});
    console.log(result.text);
    if (report && !result.ready) process.exitCode = 2;
  } catch {
    console.error('预览未通过。请检查参数、工作区、分支历史、敏感信息与实测记录。未上传任何内容。');
    process.exitCode = 1;
  }
}
