// Local decision support only. No GitHub client, subprocess or write access needed.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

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
  const ready = ownerConfirmed && !pending.length && !Object.values(checks).includes('fail');
  const notes = [];
  if (!ownerConfirmed) notes.push('设备持有者尚未确认实测。');
  if (pending.length) notes.push('缺少通过结果：' + pending.map(k => fields[k]).join('、'));
  if (Object.values(checks).includes('fail')) notes.push('仍有失败项，请继续排查。');
  notes.push(ready ? '可预览差异并询问是否贡献。尚未获得提交许可。' : '暂不询问提交 PR。');
  const table = ['| 验证项 | 结果 |','|---|---|',...rows].join('\n');
  return { ready, table, text: [table,'',...notes].join('\n') };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  if (!process.argv[2]) {
    console.log(JSON.stringify({ testedCommit:'', model:'', connection:'', source:'', issue:null,
      goals:['battery'], ownerConfirmed:false,
      checks:Object.fromEntries(Object.keys(fields).map(k => [k,'untested'])) }, null, 2));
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
