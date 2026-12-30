import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { parseRows, profileFor, compare } from './sync-batteryhub.mjs';

const table = rows => 'const ROWS: &[Row] = &[\r\n'+rows+'\r\n];';
const sample = '    row(0x373b, 0x11dc, Bitmouse, "ATK", false),';
const load = file => readFileSync(new URL('../'+file, import.meta.url), 'utf8');

test('only parse literal receiver data and reject changed syntax or duplicates', () => {
    assert.deepEqual(parseRows(table('// example\n'+sample)),[
        {id:'373B:11DC',family:'Bitmouse',name:'ATK',cable:false}]);
    for (const bad of ['',sample+'\n'+sample,sample.replace('11dc','0000'),
        sample.replace('373b','FFFF'),sample.replace('ATK','a|b'),
        sample.replace('"ATK"','include_str!("a")'),sample+'\nrun()']) {
        assert.throws(()=>parseRows(table(bad)));
    }
    assert.throws(()=>parseRows('no table'));
});

test('only approved family mappings can be selected', () => {
    const [r]=parseRows(table(sample));
    assert.equal(profileFor(r),'bh-bitmouse-373b');
    assert.equal(profileFor({...r,family:'Constructor'}),null);
    assert.equal(profileFor({...r,family:'Hecate',cable:true}),'bh-hecatecable-373b');
    assert.equal(profileFor({...r,family:'SemicoMouse'}),'bh-semico-373b');
});

test('report additions, changes and removals separately', () => {
    const [r]=parseRows(table(sample));
    const old=[r,{...r,id:'373B:11DD'}];
    assert.deepEqual(compare(old,old),{added:[],changed:[],removed:[]});
    assert.deepEqual(compare(old,[{...r,cable:true},{...r,id:'373B:11DE'}]),
        {added:['373B:11DE'],changed:['373B:11DC'],removed:['373B:11DD']});
});

test('tracked models are deterministic and bound to compiled profiles', () => {
    const entries=JSON.parse(load('protocols/upstream/batteryhub/models.json'));
    const source=JSON.parse(load('protocols/upstream/batteryhub/source.json'));
    const known=load('src/backends/readonly_table/templates/profiles.in');
    assert.match(source.commit,/^[0-9a-f]{40}$/);
    assert.match(source.drivers['src/drivers/known_receivers.rs'],/^[0-9a-f]{40}$/);
    assert.equal(source.repo,'ferloom/Wireless-Device-Battery-Monitor');
    let previous='';
    for(const row of entries) {
        assert.ok(row.id>previous);
        previous=row.id;
        const profile=profileFor(row);
        assert.equal(row.profile,(row.name && profile && known.includes('profile!("'+profile+'"'))?profile:null);
    }
    const {exclude}=JSON.parse(load('protocols/overrides/batteryhub.json'));
    assert.equal(exclude.length,new Set(exclude).size);
    for(const id of exclude) assert.match(id,/^[0-9A-F]{4}:[0-9A-F]{4}$/);
});

test('isolated sync only writes reviewed metadata and rejects a mismatched tree', async t => {
    const { mkdtempSync, mkdirSync, copyFileSync, writeFileSync, rmSync, existsSync } = await import('node:fs');
    const { tmpdir } = await import('node:os');
    const { join, dirname } = await import('node:path');
    const { createHash } = await import('node:crypto');
    const { spawnSync } = await import('node:child_process');
    const root=mkdtempSync(join(tmpdir(),'xb-batteryhub-'));
    t.after(()=>rmSync(root,{recursive:true,force:true}));
    const copy = file => {
        const dest=join(root,file);
        mkdirSync(dirname(dest),{recursive:true});
        copyFileSync(new URL('../'+file,import.meta.url),dest);
    };
    copy('tools/sync-batteryhub.mjs');
    copy('protocols/overrides/batteryhub.json');
    copy('src/backends/readonly_table/templates/profiles.in');
    const commit='a'.repeat(40);
    const dir=join(root,commit);
    const out=join(root,'protocols/upstream/batteryhub');
    mkdirSync(dir);
    mkdirSync(out,{recursive:true});
    const run=()=>spawnSync(process.execPath,['tools/sync-batteryhub.mjs',root,commit],
        {cwd:root,encoding:'utf8',env:{...process.env,BATTERYHUB_REPORT:join(root,'summary.md')}});
    function fixture(bytes) {
        writeFileSync(join(dir,'known_receivers.rs'),bytes);
        const sha=createHash('sha1').update('blob '+Buffer.byteLength(bytes)+'\0'+bytes).digest('hex');
        writeFileSync(join(dir,'tree.json'),JSON.stringify({tree:[
            {type:'blob',path:'src/drivers/known_receivers.rs',sha}]}));
    }
    const source=table(sample+'\n'+sample.replace('11dc','11dd').replace('Bitmouse','FutureProtocol'));
    fixture(source);
    writeFileSync(join(dir,'known_receivers.rs'),source+'\n');
    assert.notEqual(run().status,0);
    const models=join(out,'models.json');
    assert.ok(!existsSync(models));
    fixture(source);
    const first=run();
    assert.equal(first.status,0,first.stderr);
    const original=readFileSync(models,'utf8');
    assert.deepEqual(JSON.parse(original).map(row=>row.profile),['bh-bitmouse-373b',null]);
    assert.match(run().stdout,/新增 0，变更 0，移除 0/);
    fixture(table(sample));
    assert.match(run().stderr,/Large deletion/);
    assert.equal(readFileSync(models,'utf8'),original);
    assert.equal(readFileSync(join(root,'protocols/overrides/batteryhub.json'),'utf8'),
        load('protocols/overrides/batteryhub.json'));
});
