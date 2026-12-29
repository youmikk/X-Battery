import assert from 'node:assert/strict';
import test from 'node:test';
import { assess, fields, interview, saveRecord } from './adaptation-report.mjs';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const good = { testedCommit:'a'.repeat(40),goals:['battery'], ownerConfirmed:true,
  checks: Object.fromEntries(Object.keys(fields).map(k => [k,'pass'])) };
test('successful hardware verification permits a preview only, never echoes raw input', () => {
  const result = assess({...good, capture:'secret', checks:{...good.checks, charging:'untested'}});
  assert.ok(result.ready);
  assert.doesNotMatch(result.text, /secret/);
  assert.match(result.text, /未测/);
});
test('a successful cloud build or a PR preference cannot replace hardware confirmation', () => {
  assert.equal(assess({...good, ownerConfirmed:false, cloudApproved:true, submit:true}).ready,false);
  assert.throws(() => assess({...good, ownerConfirmed:'false'}));
});
test('every core check and selected additional goal must pass', () => {
  for (const k of ['build','replay','identity','battery','charging']) {
    for (const state of ['fail','untested','na']) {
      assert.equal(assess({...good, goals:['charging'], checks:{...good.checks,[k]:state}}).ready,false);
    }
  }
  assert.equal(assess({...good, checks:{...good.checks, wake:'fail'}}).ready,false);
  assert.throws(() => assess({...good, goals:['typo']}));
  assert.throws(() => assess({...good, goals:[['battery']]}));
});

async function fill(responses) {
  const shown = [];
  const record = await interview(async ()=>{
    assert.ok(responses.length>0);
    return responses.shift();
  },line=>shown.push(line));
  assert.equal(responses.length,0);
  return {record,shown:shown.join('\n')};
}

test('owner records local observations only, refuses overwrite and hides invalid answers',async t=>{
  const dir = mkdtempSync(join(tmpdir(),'xb-report-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const {record,shown} = await fill(['1234',good.testedCommit,'D:/private','Mouse','2.4 GHz',
    '实机样本，持有者核对','23','2，3','1','1','1','1','4','错误','1','1','','确认实测']);
  assert.deepEqual(record.goals,['battery','charging','reconnect']);
  assert.equal(record.checks.reference,'na');
  assert.equal(record.checks.wake,'untested');
  assert.equal(record.issue,23);
  assert.equal(assess(record).ready,true);
  assert.doesNotMatch(shown,/private|提交 PR/);
  const path = saveRecord(record,dir);
  assert.throws(()=>saveRecord({},dir),{code:'EEXIST'});
  assert.deepEqual(JSON.parse(readFileSync(path,'utf8')),record);
});

test('blank answers, failed tests and missing commit cannot qualify a contribution',async()=>{
  const head = [good.testedCommit,'M','USB','实测','',''];
  for (const answers of [['2','确认实测'],['','确认实测'],['1','']]) {
    const {record} = await fill([...head,'1','1','1',answers[0],'1','','','',answers[1]]);
    assert.equal(assess(record).ready,false);
  }
  assert.equal(assess({...good,testedCommit:''}).ready,false);
});

test('a cancelled interview never asks for upload or returns a confirmed record',async()=>{
  await assert.rejects(interview(async()=>{throw Error('cancelled');},()=>{}),/cancelled/);
});
