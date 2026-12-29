// Local verification. No GitHub client, hardware access or subprocesses.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createInterface } from 'node:readline/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

export const sensitive = /(?:\b[A-Z]:[\\/]|\/(?:Users|home)\/|(?:[a-f\d]{2}[:_-]){5}[a-f\d]{2}|(?:serial(?:[ _-]?number)?|序列号|password|access_token|api_key|bluetooth_address|mac_address|s\/n)["']?\s*[:=：]\s*["']?[^\s"',}]+|github_pat_|gh[pousr]_[a-z\d]{20}|BEGIN [A-Z ]*PRIVATE KEY|[\x00-\x08\x0b\x0c\x0e-\x1f\x7f\u202a-\u202e\u2066-\u2069])/i;

function safeField(value) {
  return typeof value === 'string' && /^[\p{L}\p{N} ._+()（）/,:，、：-]{1,140}$/u.test(value)
    && value.trim() && !sensitive.test(value);
}

export function validateDetails({model,connection,source,issue}) {
  for (const value of [model,connection,source]) {
    if (!safeField(value)) throw Error('请核对型号、连接方式和公开来源');
  }
  if (issue !== null && !(Number.isSafeInteger(issue) && issue > 0)) throw Error('议题编号无效');
}

export const fields = {
  build: '测试版编译', replay: '离线回放', identity: '实机识别',
  battery: '实机电量', reference: '官方读数对照', charging: '充电',
  reconnect: '断连重连', wake: '休眠唤醒',
};
const statuses = new Map([['pass','通过'], ['fail','失败'], ['untested','未测'], ['na','不适用']]);
const required = ['build', 'replay', 'identity', 'battery'];

export function assess(record) {
  const { checks, goals, ownerConfirmed } = record;
  if (!Array.isArray(goals) || !goals.length || goals.some(k => typeof k !== 'string' || !Object.hasOwn(fields,k))
      || typeof ownerConfirmed !== 'boolean' || !checks
      || Object.keys(checks).some(k => !Object.hasOwn(fields,k))) {
    throw Error('核对验证表的目标与设备持有者确认项');
  }
  const rows = Object.entries(fields).map(([key,label]) => {
    const state = statuses.get(checks[key]);
    if (!state) throw Error(label + ' 缺少有效结果');
    return '| ' + label + ' | ' + state + ' |';
  });
  const pending = [...new Set([...required,...goals])].filter(k => checks[k] !== 'pass');
  const commitKnown = typeof record.testedCommit === 'string' && /^[a-f0-9]{40}$/.test(record.testedCommit);
  const ready = commitKnown && ownerConfirmed && !pending.length && !Object.values(checks).includes('fail');
  const notes = [];
  if (!commitKnown) notes.push('请核对测试版对应的完整提交号。');
  if (!ownerConfirmed) notes.push('设备持有者尚未确认实测。');
  if (pending.length) notes.push('缺少通过结果：' + pending.map(k => fields[k]).join('、'));
  if (Object.values(checks).includes('fail')) notes.push('仍有失败项，请继续排查。');
  notes.push(ready ? '可预览差异并询问是否贡献。尚未获得提交许可。' : '暂不询问提交 PR。');
  const table = ['| 验证项 | 结果 |','|---|---|',...rows].join('\n');
  return { ready, table, text: [table,'',...notes].join('\n') };
}

export async function interview(ask, show) {
  const input = async (question, valid) => {
    for (;;) {
      const answer = (await ask(question)).trim();
      if (valid(answer)) return answer;
      show('请重新填写本项。请勿输入个人路径、地址、序列号或凭据。');
    }
  };
  const testedCommit = (await input('测试版对应的 40 位提交号',v=>/^[a-f0-9]{40}$/i.test(v))).toLowerCase();
  const model = await input('设备型号，不填序列号',safeField);
  const connection = await input('连接方式，如 2.4 GHz',safeField);
  const source = await input('协议和样本来源，如持有者实测，或公开项目及固定提交和许可',safeField);
  const number = await input('关联议题编号，没有请回车',v=>!v || (/^[1-9][0-9]*$/.test(v) && Number.isSafeInteger(Number(v))));
  const details = {model,connection,source,issue:number ? Number(number) : null};
  validateDetails(details);
  const optional = Object.keys(fields).filter(k=>!required.includes(k));
  const extra = (await input('本次额外承诺的能力，按编号选择，可多选，回车跳过\n'
    +optional.map((k,i)=>(i+1)+' '+fields[k]).join(' ｜ '),v=>/^[1-4 ,，]*$/.test(v))).replace(/[ ,，]/g,'');
  const goals = ['battery', ...new Set([...extra].map(n=>optional[Number(n)-1]))];
  const checks = {};
  show('1 通过 ｜ 2 失败 ｜ 3 未测 ｜ 4 不适用。回车保留未测。请根据设备实际表现填写，编译或回放不能代替实测。');
  for (const [key,label] of Object.entries(fields)) {
    const answer = await input(label + (required.includes(key) || goals.includes(key) ? '（本次目标）' : ''),
      v=>/^[1-4]?$/.test(v));
    checks[key] = answer ? [...statuses.keys()][Number(answer)-1] : 'untested';
  }
  const record = {...details,testedCommit,goals,checks,ownerConfirmed:false};
  show([model,connection,source,number ? '#'+number : '',testedCommit,
    '适配目标 '+goals.map(k=>fields[k]).join('、'),assess(record).table].filter(Boolean).join('\n'));
  record.ownerConfirmed = (await ask('设备持有者已核对以上实测结果时输入「确认实测」，回车保存未确认记录。此操作不会上传')).trim() === '确认实测';
  return record;
}

export function saveRecord(record, dir='target') {
  mkdirSync(dir,{recursive:true});
  const path = join(dir, 'verification.json');
  writeFileSync(path, JSON.stringify(record,null,2)+'\n', {flag:'wx'});
  return path;
}

async function recordLocally() {
  if (!process.stdin.isTTY || !process.stdout.isTTY) throw Error('请在交互终端中填写');
  if (existsSync('target/verification.json')) throw Object.assign(Error('existing record'),{code:'EEXIST'});
  const rl = createInterface({input:process.stdin,output:process.stdout});
  try {
    const record = await interview(q=>rl.question(q+'\n> '),console.log);
    console.log('仅保存在本机 ' + saveRecord(record));
    const result = assess(record);
    console.log(result.text);
    if (!result.ready) process.exitCode = 2;
  } finally { rl.close(); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  if (!process.argv[2]) {
    console.log(JSON.stringify({ testedCommit:'', model:'', connection:'', source:'', issue:null,
      goals:['battery'], ownerConfirmed:false,
      checks:Object.fromEntries(Object.keys(fields).map(k => [k,'untested'])) }, null, 2));
  } else if (process.argv[2]==='--record' && process.argv.length===3) {
    recordLocally().catch(error=>{
      console.error(error.code==='EEXIST' ? '已有 target/verification.json，未覆盖。请先另存旧记录。'
        : '记录未完成。请在交互终端核对提交号和各项输入。');
      process.exitCode = 1;
    });
  } else {
    try {
      const result = assess(JSON.parse(readFileSync(process.argv[2], 'utf8').replace(/^\uFEFF/,'')));
      console.log(result.text);
      if (!result.ready) process.exitCode = 2;
    } catch {
      console.error('验证表无效。请根据 node tools/adaptation-report.mjs 生成的模板填写。');
      process.exitCode = 1;
    }
  }
}
