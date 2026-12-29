import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fields } from './adaptation-report.mjs';
import { history } from './adaptation-preview.mjs';
import { prepare, contribute, download, github } from './adaptation-contribute.mjs';

const owner = 'sample';
const repo = owner+'/X-Battery';
const official = 'youmikk/X-Battery';
const ref = 'refs/remotes/upstream/v2';
const branch = 'adapt/sample';
const sha = 'a'.repeat(40);
const baseSha = 'b'.repeat(40);
const file = 'protocols/mice/sample.json';
const input = {owner,ref,branch,baseSha,commits:[{sha,message:'sample',patch:'+sample',
  changes:[{file,added:1,removed:0}]}]};
const record = {model:'Sample 2',connection:'2.4 GHz',source:'持有者实测',issue:12,
  testedCommit:sha,goals:['battery'],ownerConfirmed:true,
  checks:{...Object.fromEntries(Object.keys(fields).map(k=>[k,'pass'])),wake:'untested'}};
const pr = prepare({...input,record});
const build = prepare(input);
const consent = plan=>plan.action+' '+plan.sha.slice(0,12);
const fork = {full_name:repo,owner:{login:owner},fork:true,parent:{full_name:official},
  permissions:{push:true},visibility:'public'};
const existing = {head:{repo:fork,ref:branch,sha},base:{ref:'v2'},html_url:'link'};

function fixture() {
  let present = false, head = null;
  const writes = [];
  return {
    writes, login:()=>owner, repo:()=>present ? fork : null,
    fork:()=>{ writes.push('fork');present=true; },
    head:name=>name===official ? baseSha : head,
    pulls:()=>[],
    push:(name,id,ref)=>{writes.push(['push',name,id,ref]);head=id;},
    open:data=>{writes.push(['pr',data]);return existing;},
  };
}

test('confirmed PR includes only approved fields, reports untested checks and reuses the same PR',()=>{
  const client = fixture();
  assert.equal(contribute(pr,consent(pr),()=>pr,client),'link');
  assert.deepEqual(client.writes,['fork',['push',repo,sha,branch],['pr',{...pr.pr,head:owner+':'+branch,base:'v2'}]]);
  assert.match(pr.pr.body,/休眠唤醒 \| 未测/);
  assert.match(pr.pr.body,/Refs #12/);
  client.pulls = ()=>[existing];
  assert.equal(contribute(pr,consent(pr),()=>pr,client),'link');
  assert.equal(client.writes.length,3);
});

test('GitHub CLI requests are restricted to the selected public fork and one upstream PR',()=>{
  let created = false;
  const writes = [];
  const client = github((exe,args,input)=>{
    assert.equal(exe,'gh');
    assert.deepEqual(args.slice(0,3),['api','--hostname','github.com']);
    const path = args[3];
    if (input) {
      assert.deepEqual(args.slice(4),['--method','POST','--input','-']);
      writes.push([path,JSON.parse(input)]);
      if (path==='repos/'+official+'/forks') { created=true; return '{}'; }
      return JSON.stringify(existing);
    }
    if (path==='user') return JSON.stringify({login:owner});
    if (path==='repos/'+official+'/git/ref/heads/v2') return JSON.stringify({object:{sha:baseSha}});
    if (path==='repos/'+repo && created) return JSON.stringify(fork);
    if (path==='repos/'+repo+'/git/ref/heads/'+branch && writes.length===2) return JSON.stringify({object:{sha}});
    if (path==='repos/'+official+'/pulls?state=open&head=sample%3Aadapt%2Fsample') return '[]';
    if (path==='repos/'+repo || path==='repos/'+repo+'/git/ref/heads/'+branch) {
      throw Object.assign(Error('missing'),{stderr:'gh: Not Found (HTTP 404)'});
    }
    assert.fail(path);
  });
  client.push=(...args)=>writes.push(args);
  assert.equal(contribute(pr,consent(pr),()=>pr,client),'link');
  assert.deepEqual(writes,[['repos/'+official+'/forks',{default_branch_only:true}],
    [repo,sha,branch],['repos/'+official+'/pulls',{...pr.pr,head:owner+':'+branch,base:'v2'}]]);
});

test('refusal, incomplete testing, changed review and wrong approval never access GitHub',()=>{
  const failed = prepare({...input,record:{...record,checks:{...record.checks,battery:'fail'}}});
  assert.equal(failed.action,null);
  for (const answer of [null,'','仅保留本地','继续完善','导出补丁','提交 PR',consent(build)]) {
    assert.match(contribute(pr,answer,()=>pr,null),/保留/);
  }
  assert.match(contribute(failed,consent(pr),()=>failed,null),/保留/);
  assert.throws(()=>contribute(pr,consent(pr),()=>({...pr,text:'changed'}),null));
  for (const changes of [{testedCommit:baseSha},{model:'serial: ABC'},{source:'D:/private'},{issue:'12'}]) {
    assert.throws(()=>prepare({...input,record:{...record,...changes}}));
  }
});

test('cloud only, PR refused, wrong account, changed target, same branch and existing PR',()=>{
  const client = fixture();
  contribute(build,consent(build),()=>build,client);
  contribute(pr,'仅保留本地',()=>pr,client);
  assert.deepEqual(client.writes,['fork',['push',repo,sha,branch]]);
  for (const overrides of [{login:()=> 'other'}, {repo:()=>({...fork,fork:false})},
    {repo:()=>({...fork,visibility:'private'})},{head:()=>sha},{head:()=>baseSha},{pulls:()=>[existing]}]) {
    assert.throws(()=>contribute(build,consent(build),()=>build,{...client,...overrides}));
  }
  assert.equal(client.writes.length,2);
});

test('cloud download checks the latest push or manual run, repository, commit and checksum', t=>{
  const dir = mkdtempSync(join(tmpdir(),'xb-download-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const run = {id:9,head_sha:sha,head_branch:branch,head_repository:fork,event:'push',conclusion:'success'};
  const hash = createHash('sha256').update('sample').digest('hex');
  let payload = 'sample';
  const client = {login:()=>owner,repo:()=>fork,head:()=>sha,runs:()=>[run],
    download:(name,id,commit,path)=>{
      assert.deepEqual([name,id,commit],[repo,9,sha]);
      writeFileSync(join(path,'x-battery.exe'),payload);
      writeFileSync(join(path,'x-battery.exe.sha256'),hash+'  x-battery.exe\n');
    }};
  assert.match(download(build,client,dir),/x-battery\.exe$/);
  const manual = {...run,event:'workflow_dispatch'};
  assert.match(download(build,{...client,runs:()=>[manual]},dir),/x-battery\.exe$/);
  for (const changes of [{head_sha:baseSha},{conclusion:'failure'},{event:'pull_request'},
    {event:'workflow_dispatch',head_branch:'main'},{head_repository:{full_name:official}}]) {
    assert.throws(()=>download(build,{...client,runs:()=>[{...run,...changes}]},dir));
  }
  payload = 'bad';
  assert.throws(()=>download(build,client,dir));
});

test('real local Git transmits only reviewed history and no tags, rejects nonregular files',t=>{
  const dir = mkdtempSync(join(tmpdir(),'xb-contribute-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const cwd = join(dir,'work');
  const bare = join(dir,'fork.git');
  mkdirSync(cwd);
  const git = (...args)=>execFileSync('git',['-c','user.name=Test','-c','user.email=test@example.invalid',
    '-c','commit.gpgsign=false',...args],{cwd,encoding:'utf8',stdio:'pipe'}).trimEnd();
  git('init','-q','-b',branch);
  git('commit','-qm','baseline','--allow-empty');
  git('update-ref',ref,'HEAD');
  mkdirSync(join(cwd,'protocols/mice'),{recursive:true});
  writeFileSync(join(cwd,file),'{}');
  git('add',file);
  git('commit','-qm','sample');
  git('tag','-a','unrelated','-m','sample');
  git('init','--bare',bare);
  const plan = prepare({owner,ref,...history(ref,cwd)});
  const client = github((exe,args)=>{
    assert.equal(exe,'git');
    if (args[0]==='config') return '';
    assert.deepEqual(args,['-c','credential.helper=','-c','credential.helper=!gh auth git-credential',
      'push','--no-follow-tags','--recurse-submodules=no',
      'https://github.com/'+repo+'.git',plan.sha+':refs/heads/'+branch]);
    return git(...args.slice(0,-2),bare,args.at(-1));
  });
  let pushed = false;
  const local = {...fixture(),repo:()=>fork,head:name=>name===official ? plan.baseSha : pushed ? plan.sha : null,
    push:(...args)=>{client.push(...args); pushed=true;}};
  contribute(plan,consent(plan),()=>prepare({owner,ref,...history(ref,cwd)}),local);
  assert.equal(git('--git-dir',bare,'show-ref'),plan.sha+' refs/heads/'+branch);
  assert.equal(git('--git-dir',bare,'diff','--name-only',plan.baseSha,plan.sha),file);
  assert.throws(()=>github(()=> 'url.example.pushinsteadof').push(repo,plan.sha,branch));
  git('config','core.filemode','false');
  git('update-index','--chmod=+x',file);
  git('commit','-qm','change mode');
  assert.throws(()=>history(ref,cwd),/mode/);
});
