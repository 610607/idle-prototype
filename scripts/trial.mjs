#!/usr/bin/env node
// 编出试玩页要发的文件（docs/workflow.md“试玩页”一节）。
//   node scripts/trial.mjs
// 试玩页是一个 claude.ai 的 Artifact：一页 page.html（样式内联）加 assets/ 里的脚本和 WebAssembly。
// 这里只管编和拼；发布由有 Artifact 工具的会话照打印出来的清单做。
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const web = join(root, 'web');
const out = join(web, 'dist', 'trial');

// 编出来的 WebAssembly 不进仓库（#391）：每次自己用 release 现编（增量，没改引擎时几秒）。
execFileSync('npm', ['run', '-s', 'wasm'], { cwd: web, stdio: ['ignore', 'ignore', 'inherit'] });
if (existsSync(join(web, 'src/engine/pkg/CHECK_BUILD'))) throw new Error('release 编完 pkg/ 里还有快档标记 CHECK_BUILD');
rmSync(out, { recursive: true, force: true });
// 试玩页总带调试面板（VITE_DEBUG_PANEL，web/src/engine/client.ts）。
execFileSync('npx', ['vite', 'build', '--outDir', out], {
  cwd: web,
  env: { ...process.env, VITE_DEBUG_PANEL: '1' },
  stdio: ['ignore', 'ignore', 'inherit'],
});

const assets = readdirSync(join(out, 'assets'));
const one = (re) => {
  const hit = assets.filter((n) => re.test(n));
  if (hit.length !== 1) throw new Error(`assets/ 里要正好一个 ${re}，现在是 ${hit.length} 个`);
  return hit[0];
};
const js = one(/^index-.*\.js$/);
const css = one(/^index-.*\.css$/);
const built = readFileSync(join(out, 'index.html'), 'utf8');
const font = built.match(/<link href="https:\/\/fonts\.googleapis\.com[^>]*>/)?.[0] ?? '';
// Artifact 发布时自己包一层页面骨架：这里不写 doctype、html、head、body。
const page = [
  '<title>裂隙城原型</title>',
  font,
  // 样式里的非 ASCII 字（反应牌前的 ✦）写成 CSS 转义：页面没写 charset 时内联样式会按 Latin-1 读成乱码“âœ¦”
  // （第五轮试玩在研究页、横幅里看到）；网页其余文字从脚本来，不受影响。
  `<style>${readFileSync(join(out, 'assets', css), 'utf8').replace(/[^\x00-\x7f]/gu, (c) => `\\${c.codePointAt(0).toString(16)} `)}</style>`,
  '<div id="root"></div>',
  `<script type="module" src="./assets/${js}"></script>`,
  '',
].join('\n');
writeFileSync(join(out, 'page.html'), page);

const files = {};
for (const n of assets) {
  if (n === css) continue;
  files[`assets/${n}`] = n.endsWith('.wasm') ? { from: `assets/${n}`, contentType: 'application/wasm' } : `assets/${n}`;
}
const commit = execFileSync('git', ['rev-parse', '--short', 'HEAD'], { cwd: root, encoding: 'utf8' }).trim();
console.log(JSON.stringify({ file_path: join(out, 'page.html'), root: out, files, commit }, null, 2));
