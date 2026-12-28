import assert from 'node:assert/strict';
import test from 'node:test';
import { assess, fields } from './adaptation-report.mjs';

const good = { goals:['battery'], ownerConfirmed:true,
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
