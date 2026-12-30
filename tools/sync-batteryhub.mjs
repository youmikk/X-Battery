// Import data only. Never build, evaluate or interpolate an upstream program.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, '..');
const repo = 'ferloom/Wireless-Device-Battery-Monitor';
const table = 'src/drivers/known_receivers.rs';
const directory = join(root, 'protocols/upstream/batteryhub');
const read = path => readFileSync(path, 'utf8');
const digest = bytes => createHash('sha1').update('blob '+bytes.length+'\0').update(bytes).digest('hex');
const revision = /^[0-9a-f]{40}$/;

export function parseRows(text) {
    const block = text.replaceAll('\r\n','\n').match(/^const ROWS: &\[Row\] = &\[\n([\s\S]*?)^\];/m);
    if (!block) throw Error('Unknown ROWS format');
    const rows = new Map();
    for (const line of block[1].split('\n').map(x=>x.trim())) {
        if (!line || line.startsWith('//')) continue;
        const match = line.match(/^row\(0x([\dA-Fa-f]{4}), 0x([\dA-Fa-f]{4}), ([A-Za-z]\w{0,40}), "([^"\\|\p{C}]{0,96})", (true|false)\),$/u);
        if (!match) throw Error('Unrecognized receiver row. Manual review required.');
        const [,v,p,family,name,cable] = match;
        const id = (v+':'+p).toUpperCase();
        if (rows.has(id) || /(^|:)(0000|FFFF)(:|$)/.test(id) || Buffer.byteLength(name)>96)
            throw Error('Duplicate or invalid receiver '+id);
        rows.set(id,{id,family,name,cable:cable==='true'});
    }
    if (!rows.size || rows.size>4096) throw Error('Unexpected table size');
    return [...rows.values()].sort((a,b)=>a.id.localeCompare(b.id,'en'));
}

export function profileFor({id,family,cable}) {
    // Only audited upstream families have a mapping. Neither a vendor
    // name nor an attacker-controlled family can designate a Rust symbol.
    if (!/^(Compx|Bitmouse|BitmouseCable|Holtek|DriverCore|DriverCoreNear|Launcher|Icarus|Raigor|Telink|Sinowealth|NearLink|Yjx|EvisionMouse|HecateMouse|Crociris|Scyrox|DeluxM800|SemicoMouse|Evision|EvisionAtk|Hecate|Blk|Xiberia)$/.test(family)) return null;
    if (family === 'SemicoMouse') family='Semico';
    if (cable && (family==='Hecate' || family==='HecateMouse')) family+='Cable';
    return 'bh-'+family.toLowerCase()+'-'+id.slice(0,4).toLowerCase();
}

export function compare(previous, current) {
    const old = new Map(previous.map(x=>[x.id,x]));
    const result = {added:[], changed:[], removed:[]};
    for(const entry of current) {
        if(!old.has(entry.id)) result.added.push(entry.id);
        else if(JSON.stringify(old.get(entry.id))!==JSON.stringify(entry)) result.changed.push(entry.id);
        old.delete(entry.id);
    }
    result.removed.push(...old.keys());
    return result;
}

async function fetchJson(path) {
    const headers={Accept:'application/vnd.github+json'};
    if(process.env.GH_TOKEN) headers.Authorization='Bearer '+process.env.GH_TOKEN;
    const response=await fetch('https://api.github.com/repos/'+repo+'/'+path,
        {headers,redirect:'error',signal:AbortSignal.timeout(30000)});
    if(!response.ok) throw Error('GitHub HTTP '+response.status);
    return response.json();
}

async function sync() {
    const fixture=process.argv[2];
    const commit=fixture ? process.argv[3] : (await fetchJson('commits/main')).sha;
    if(!revision.test(commit)) throw Error('Invalid commit');
    const tree=fixture? JSON.parse(read(join(fixture,commit,'tree.json'))) : await fetchJson('git/trees/'+commit+'?recursive=1');
    if(tree.truncated || !tree.tree.length) throw Error('Incomplete tree');
    const drivers=Object.fromEntries(tree.tree.filter(e=>e.type==='blob' && /^src\/drivers\/[\w/]+\.rs$/.test(e.path))
        .map(e=>[e.path,e.sha]).sort(([a],[b])=>a<b?-1:a>b?1:0));
    if(!drivers[table] || !Object.values(drivers).every(h=>revision.test(h))) throw Error('No verified model table');
    const bytes=fixture ? readFileSync(join(fixture,commit,'known_receivers.rs')) :
        Buffer.from((await fetchJson('contents/'+table+'?ref='+commit)).content,'base64');
    if(bytes.length>1024*1024 || digest(bytes)!==drivers[table]) throw Error('Table does not match tree');
    const entries=parseRows(new TextDecoder('utf-8',{fatal:true}).decode(bytes));
    const profiles=read(join(root,'src/backends/readonly_table/templates/profiles.in'));
    const supported=new Set([...profiles.matchAll(/profile!\("(bh-[a-z0-9-]+)"/g)].map(m=>m[1]));
    const models=entries.map(r=>({...r,profile:r.name && supported.has(profileFor(r)) ? profileFor(r) : null}));
    const snapshot=join(directory,'models.json');
    const lock=join(directory,'source.json');
    const previous=existsSync(snapshot)?JSON.parse(read(snapshot)):[];
    const baseline=existsSync(lock)?JSON.parse(read(lock)):{drivers:{}};
    const delta=compare(previous,models);
    const changed=[...new Set([...Object.keys(drivers),...Object.keys(baseline.drivers)])].filter(p=>drivers[p]!==baseline.drivers[p]);
    if(previous.length && delta.removed.length>previous.length/4) throw Error('Large deletion. Check upstream format before updating.');
    const exceptions=new Set(JSON.parse(read(join(root,'protocols/overrides/batteryhub.json'))).exclude);
    const excluded=models.filter(x=>x.profile && exceptions.has(x.id)).map(x=>x.id);
    const manual=models.filter(x=>!x.profile).map(x=>x.id);
    const report=['## BatteryHub · '+repo,'','上游提交 '+commit,
        '','新增 '+delta.added.length+'，变更 '+delta.changed.length+'，移除 '+delta.removed.length+'，缺少名称或已审核协议 '+manual.length+'。','',
        ...Object.entries({...delta,manual,excluded,drivers:changed}).map(([k,v])=>'- '+k+' · '+(v.join(', ')||'—')),
        '','仅同步接收器数据。原生适配优先，例外表和用户本机规则保持不变。驱动逻辑变更需单独审查。合并版本号变更后独立发布扩展包。'].join('\n');
    console.log(report);
    if(process.env.BATTERYHUB_REPORT) writeFileSync(process.env.BATTERYHUB_REPORT,report+'\n');
    if(!changed.length && !Object.values(delta).some(v=>v.length)) return;
    writeFileSync(snapshot,'[\n'+models.map(m=>'  '+JSON.stringify(m)).join(',\n')+'\n]\n');
    writeFileSync(lock,JSON.stringify({repo,commit,drivers},null,2)+'\n');
}

if(process.argv[1] && resolve(process.argv[1])===fileURLToPath(import.meta.url)) await sync();
