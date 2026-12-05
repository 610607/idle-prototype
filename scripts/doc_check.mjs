#!/usr/bin/env node
// 文档的链接检查（scripts/check.sh 的 docs 一步，#214）：改动的 markdown 里，相对链接和图片指向的文件要在。
// 不查网址（http:、mailto: 等）和只有页内锚点的链接；代码块和行内代码里的不算链接。
//   node scripts/doc_check.mjs <文件> …    只查给的文件（check.sh 传改动的 .md）
//   node scripts/doc_check.mjs --all        查仓库里全部的 .md
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

const root = execFileSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).trim();
let files = process.argv.slice(2);
if (files.includes('--all')) {
  files = execFileSync('git', ['ls-files', '*.md'], { cwd: root, encoding: 'utf8' }).split('\n').filter(Boolean);
}
files = files.filter((f) => f.endsWith('.md') && existsSync(join(root, f)));

const bad = [];
for (const f of files) {
  let fence = null;
  readFileSync(join(root, f), 'utf8')
    .split('\n')
    .forEach((line, i) => {
      const m = line.match(/^\s*(`{3,}|~{3,})/);
      if (m) {
        if (!fence) fence = m[1][0];
        else if (m[1][0] === fence) fence = null;
        return;
      }
      if (fence) return;
      const text = line.replace(/`+[^`]*`+/g, '');
      const targets = [];
      for (const l of text.matchAll(/!?\[[^\]]*\]\(\s*(<[^>]*>|[^)\s]+)/g)) targets.push(l[1]);
      const def = text.match(/^\s*\[[^\]]+\]:\s*(\S+)/);
      if (def) targets.push(def[1]);
      for (let t of targets) {
        t = t.replace(/^<|>$/g, '');
        if (/^[a-z][a-z0-9+.-]*:/i.test(t) || t.startsWith('#')) continue;
        let path = t.split('#')[0].split('?')[0];
        try {
          path = decodeURIComponent(path);
        } catch {}
        const abs = path.startsWith('/') ? join(root, path) : resolve(root, dirname(f), path);
        if (!existsSync(abs)) bad.push(`${f}:${i + 1}  ${t}`);
      }
    });
}
if (bad.length) {
  console.log(`文档里有 ${bad.length} 个链接指向不存在的文件：`);
  for (const b of bad) console.log(`  ${b}`);
  process.exit(1);
}
console.log(`查了 ${files.length} 个文档，链接都在。`);
