import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { fields } from './adaptation-report.mjs';
import { preview } from './adaptation-preview.mjs';

const record = {testedCommit:'a'.repeat(40),ownerConfirmed:true, goals:['battery'],checks:Object.fromEntries(Object.keys(fields).map(k=>[k,'pass']))};
const commit = {sha:'a'.repeat(40),changes:[{file:'protocols/mice/vxe.json',added:1,removed:0}],patch:'+sample',message:'sample'};
const input = {owner:'example',visibility:'public',base:'v2',branch:'adapt/我的鼠标',commits:[commit]};

test('only owner-confirmed tests reach the four choices, never an automatic PR',()=>{
  const ok = preview({...input,record});
  assert.equal(ok.ready,true);
  assert.match(ok.text,/提交 PR ｜ 仅保留本地 ｜ 继续完善 ｜ 导出补丁/);
  assert.match(ok.text,/尚未上传/);
  for(const r of [{...record,ownerConfirmed:false},{...record,checks:{...record.checks,battery:'fail'}}]){
    const blocked = preview({...input,record:r});
    assert.equal(blocked.ready,false);
    assert.doesNotMatch(blocked.text,/提交 PR ｜/);
  }
  const build = preview({...input,cloudApproved:true});
  assert.equal(build.ready,false);
  assert.match(build.text,/不包含 PR 授权/);
});
test('rejects sensitive intermediate commits, unrelated files and official pushes',()=>{
  for(const bad of [
    {...commit,patch:'+serial = "private"'},
    {...commit,patch:'+序列号：private'},
    {...commit,patch:'+D:\\private\\owner'},
    {...commit,message:'AA:BB:CC:DD:EE:FF'},
    {...commit,changes:[{...commit.changes[0],file:'report.txt'}]},
    {...commit,changes:[{...commit.changes[0],added:NaN}]},
  ]) assert.throws(()=>preview({...input,commits:[bad,commit]}));
  assert.throws(()=>preview({...input,owner:'youmikk'}));
  assert.throws(()=>preview({...input,branch:'main'}));
  assert.throws(()=>preview({...input,branch:'adapt/aa-bb-cc-dd-ee-ff'}));
});
test('CLI only reads a clean local history and lists each commit without remote operations', t=>{
  const cwd=mkdtempSync(join(tmpdir(),'xb-preview-'));
  t.after(()=>rmSync(cwd,{recursive:true,force:true}));
  const run=(exe,...args)=>execFileSync(exe,args,{cwd,encoding:'utf8',stdio:'pipe'});
  const git=(...args)=>run('git','-c','user.name=Test','-c','user.email=test@example.invalid','-c','commit.gpgsign=false',...args);
  git('init','-q','-b','adapt/mouse');
  git('commit','-qm','baseline','--allow-empty');
  git('update-ref','refs/remotes/upstream/v2','HEAD');
  mkdirSync(join(cwd,'protocols','mice'),{recursive:true});
  const file=join(cwd,'protocols','mice','sample.json');
  for(const revision of [1,2]){
    writeFileSync(file,JSON.stringify({revision}));
    git('add','protocols/mice/sample.json');
    git('commit','-qm','sample');
  }
  const cli=()=>run(process.execPath,fileURLToPath(new URL('./adaptation-preview.mjs',import.meta.url)),
    'example','public','refs/remotes/upstream/v2');
  const before=git('rev-parse','HEAD');
  assert.equal(cli().match(/sample\.json/g).length,2);
  assert.equal(git('rev-parse','HEAD'),before);
  assert.equal(git('remote'),'');
  writeFileSync(file,'{}');
  assert.throws(cli);
});
