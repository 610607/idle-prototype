#!/usr/bin/env node
// 合并请求的前后对比图（docs/workflow.md）：比对改前、改后两组截图（web/audit/shots.mjs 截的），
// 把有变化的拷进放图分支的目录，打印要贴到合并请求下面的那条评论。
//   node scripts/pr_shots.mjs <改前目录> <改后目录> <拷到哪个目录> <这个目录对外的地址前缀>
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const [before, after, dest, url] = process.argv.slice(2);
/** 评论里靠这一行认出自己上一次发的那条，更新它而不是再发一条。 */
export const MARK = '<!-- pr-shots -->';
const names = readdirSync(after).filter((n) => n.endsWith('.png')).sort();
const changed = [];
const same = [];
for (const n of names) {
  const b = join(before, n);
  if (existsSync(b) && readFileSync(b).equals(readFileSync(join(after, n)))) same.push(n);
  else changed.push(n);
}
const lines = [MARK, '## 手机宽度的前后对比', ''];
if (!changed.length) {
  lines.push(`固定的 ${names.length} 个场景截图和 main 上逐字节相同：这次改动在这些场景里看不出变化。`);
} else {
  mkdirSync(dest, { recursive: true });
  lines.push('| 场景 | 改前（main） | 改后（这个分支） |', '|---|---|---|');
  for (const n of changed) {
    const id = n.replace(/\.png$/, '');
    let left = '（没有）';
    if (existsSync(join(before, n))) {
      copyFileSync(join(before, n), join(dest, `${id}-before.png`));
      left = `<img src="${url}/${id}-before.png" width="300">`;
    }
    copyFileSync(join(after, n), join(dest, `${id}-after.png`));
    lines.push(`| ${id} | ${left} | <img src="${url}/${id}-after.png" width="300"> |`);
  }
  if (same.length) lines.push('', `没变化的场景：${same.map((n) => n.replace(/\.png$/, '')).join('、')}。`);
}
lines.push('', '自动截的固定场景，只看得出这些场景里的变化；新加的面板、弹层仍要作者自己附图。');
console.log(lines.join('\n'));
