// Optional interactive companion. Preview and refusal never need credentials or a network.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { createInterface } from 'node:readline/promises';
import { pathToFileURL } from 'node:url';
import { assess } from './adaptation-report.mjs';
import { history, preview, sensitive } from './adaptation-preview.mjs';

const upstream = 'youmikk/X-Battery';
const check = ok => { if (!ok) throw Error('check'); };
const run = (exe, args, input) => execFileSync(exe,args,{
  input, encoding:'utf8', stdio:'pipe', maxBuffer:8*1024*1024,
  env:{...process.env, GH_PROMPT_DISABLED:'1', GIT_TERMINAL_PROMPT:'0'},
}).trimEnd();

function description(record) {
  const {model,connection,source,issue} = record;
  for (const value of [model,connection,source]) {
    check(typeof value === 'string' && /^[\p{L}\p{N} ._+()（）/:-]{1,140}$/u.test(value)
      && value.trim() && !sensitive.test(value));
  }
  check(issue === null || (Number.isSafeInteger(issue) && issue > 0));
  return {
    title:'电量适配 ' + model + ' (' + connection + ')',
    body:['协议来源与样本性质 ' + source, '设备持有者实测', assess(record).table,
      issue ? 'Refs #' + issue : ''].join('\n\n').trimEnd(),
  };
}

export function prepare({owner,ref,record,...local}) {
  const base = ref.split('/').at(-1);
  const result = preview({owner,base,visibility:'public',record,...local});
  const {branch,baseSha,commits} = local;
  check(/^[a-f0-9]{40}$/.test(baseSha));
  const sha = commits.at(-1).sha;
  const action = !record ? '云构建' : result.ready ? '提交 PR' : null;
  const pr = result.ready ? description(record) : null;
  const review = commits.map(c=>[c.sha,c.message,c.patch].join('\n')).join('\n');
  const text = [review, '官方基线 ' + baseSha, '确认上传后会创建或复用公开 Fork，公开提交身份、历史和差异，Actions 构建产物也可公开下载。',
    pr?.title, pr?.body, result.text].filter(Boolean).join('\n\n');
  return {action,owner,repo:owner+'/X-Battery',branch,base,baseSha,sha,pr,text,goals:record?.goals};
}

function verifyFork(plan, repo) {
  check(repo?.full_name === plan.repo && repo.owner?.login === plan.owner && repo.fork === true
    && repo.parent?.full_name === upstream && repo.visibility === 'public'
    && repo.permissions?.push === true && !repo.archived);
}

export function contribute(plan, answer, reread, client) {
  if (!plan.action || answer !== plan.action + ' ' + plan.sha.slice(0,12)) return '保留本地改动。';
  const unchanged = () => check(JSON.stringify(reread()) === JSON.stringify(plan));
  unchanged();
  const {owner,repo,base,branch,sha,baseSha,pr} = plan;
  check(client.login() === owner && owner.toLowerCase() !== 'youmikk');
  check(client.head(upstream,base) === baseSha);
  let fork = client.repo(repo);
  if (!fork) {
    client.fork();
    fork = client.repo(repo);
  }
  verifyFork(plan,fork);
  const prior = client.head(repo,branch);
  // An existing PR would turn a cloud build push into an implicit PR update.
  const pulls = client.pulls(owner,branch);
  if (pulls.length) {
    const [existing] = pulls;
    check(pr && pulls.length === 1 && existing.base.ref === base && existing.head.repo?.full_name === repo
      && existing.head.ref === branch && prior === sha && existing.head.sha === sha);
    return existing.html_url;
  }
  check(prior === null || prior === sha);
  if (!prior) {
    unchanged();
    client.push(repo,sha,branch);
  }
  check(client.head(repo,branch) === sha);
  if (!pr) return '请检查 ' + sha + ' 的构建 https://github.com/' + repo + '/actions/workflows/checks.yml'
    + '\n若首次推送时 Actions 未启用，请自行启用并在 Run workflow 中选择 ' + branch + '。不必重复推送。';
  unchanged();
  check(client.head(upstream,base) === baseSha && client.head(repo,branch) === sha);
  const created = client.open({...pr,head:owner+':'+branch,base});
  check(created.head.sha === sha && created.base.ref === base);
  return created.html_url;
}

export function github(exec=run) {
  function api(path, data, optional=false) {
    const args = ['api','--hostname','github.com',path];
    if (data) args.push('--method','POST','--input','-');
    try { return JSON.parse(exec('gh',args,data && JSON.stringify(data))); }
    catch (e) {
      if (optional && /\(HTTP 404\)/.test(e.stderr)) return null;
      throw e;
    }
  }
  return {
    login:()=>api('user').login,
    repo:name=>api('repos/'+name,undefined,true),
    fork:()=>api('repos/'+upstream+'/forks',{default_branch_only:true}),
    head:(name,branch)=>api('repos/'+name+'/git/ref/heads/'+branch,undefined,true)?.object.sha ?? null,
    pulls:(owner,branch)=>api('repos/'+upstream+'/pulls?state=open&head='+encodeURIComponent(owner+':'+branch)),
    open:data=>api('repos/'+upstream+'/pulls',data),
    push:(name,sha,branch)=>{
      // Never let a configured remote, URL rewrite, extra tags or submodules expand the upload.
      const keys = exec('git',['config','--name-only','--list']);
      check(!/^url\..*\.(push)?insteadof$/im.test(keys));
      exec('git',['-c','credential.helper=','-c','credential.helper=!gh auth git-credential',
        'push','--no-follow-tags','--recurse-submodules=no',
        'https://github.com/'+name+'.git',sha+':refs/heads/'+branch]);
    },
    runs:(name,branch,sha)=>api('repos/'+name+'/actions/workflows/checks.yml/runs?branch='
      +encodeURIComponent(branch)+'&head_sha='+sha).workflow_runs,
    download:(name,id,sha,dir)=>exec('gh',['run','download',String(id),'--repo','github.com/'+name,
      '--name','x-battery-'+sha,'--dir',dir]),
  };
}

export function download(plan, client, target) {
  const {owner,repo,branch,sha} = plan;
  check(client.login() === owner);
  verifyFork(plan,client.repo(repo));
  check(client.head(repo,branch) === sha);
  const build = client.runs(repo,branch,sha).find(run=>['push','workflow_dispatch'].includes(run.event));
  check(build?.head_sha === sha && build.head_branch === branch
    && build.conclusion === 'success' && build.head_repository?.full_name === repo
    && Number.isSafeInteger(build.id));
  mkdirSync(target,{recursive:true});
  const dir = mkdtempSync(join(target,'adapt-'+sha.slice(0,12)+'-'));
  try {
    client.download(repo,build.id,sha,dir);
    const exe = join(dir,'x-battery.exe');
    const hash = createHash('sha256').update(readFileSync(exe)).digest('hex');
    check(readFileSync(exe+'.sha256','utf8').trim() === hash+'  x-battery.exe');
    return exe;
  } catch (e) {
    rmSync(dir,{recursive:true,force:true});
    throw e;
  }
}

async function main([mode,owner,ref,report,...rest]) {
  check(!rest.length && ['build','pr','download'].includes(mode) && Boolean(report) === (mode==='pr'));
  const read = () => {
    const record = report ? JSON.parse(readFileSync(report,'utf8').replace(/^\uFEFF/,'')) : undefined;
    check(!report || record);
    return prepare({owner,ref,record,...history(ref)});
  };
  const plan = read();
  if (mode === 'download') {
    console.log(download(plan,github(),'target'));
    return;
  }
  console.log(plan.text);
  if (!plan.action || !process.stdin.isTTY || !process.stdout.isTTY) return;
  const rl = createInterface({input:process.stdin,output:process.stdout});
  try {
    const answer = await rl.question('确认请输入「'+plan.action+' '+plan.sha.slice(0,12)+'」，输入「导出补丁」仅保存差异，回车取消\n> ');
    if (answer === '导出补丁') {
      const patch = execFileSync('git',['--no-replace-objects','diff','--no-ext-diff','--no-textconv',
        '--no-color',plan.baseSha,plan.sha],{maxBuffer:8*1024*1024});
      mkdirSync('target',{recursive:true});
      const path = join('target',plan.sha+'.patch');
      writeFileSync(path,patch,{flag:'wx'});
      console.log(path);
    } else console.log(contribute(plan,answer,read,github()));
  } finally { rl.close(); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch(()=>{
    console.error('操作停止。核对基线、实测版本、分支和 Fork 权限。若已确认上传，请检查 Fork、Actions 状态及 PR，勿重复推送。');
    process.exitCode = 1;
  });
}
