// 换用基本部件前后，画面是不是一模一样（docs/ui-kit.md “换用顺序”）：把每个调试场景 × 手机、桌面两种宽度 ×
// 底栏每个导航键、打开的页面里每个页签，各记一份页面的结构（HTML，类名排好序，去掉和样子无关的东西），
// 写进一个文件；换用前后各跑一次，再拿两份比。样式表没动、结构一样，画面就一样。
//
//   node audit/same_dom.mjs dump <文件>            记一份（自己起开发服务，钟停在固定时刻）
//   node audit/same_dom.mjs dump <文件> --scenes a,b
//   node audit/same_dom.mjs diff <换前> <换后>     比两份：有不同就列出来并以 1 退出
import { createRequire } from 'node:module';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const web = resolve(here, '..');
const [mode, a, b] = process.argv.slice(2);
const flag = (name) => {
  const k = process.argv.indexOf(name);
  return k < 0 ? '' : process.argv[k + 1];
};

if (mode === 'diff') {
  const x = JSON.parse(readFileSync(a, 'utf8'));
  const y = JSON.parse(readFileSync(b, 'utf8'));
  let bad = 0;
  for (const k of new Set([...Object.keys(x), ...Object.keys(y)])) {
    if (x[k] === y[k]) continue;
    bad++;
    if (x[k] === undefined || y[k] === undefined) {
      console.log(`${k}: 只在${x[k] === undefined ? '换后' : '换前'}有`);
      continue;
    }
    let i = 0;
    while (i < x[k].length && x[k][i] === y[k][i]) i++;
    console.log(`${k}: 第 ${i} 个字起不同\n  换前 …${x[k].slice(Math.max(0, i - 80), i + 120)}\n  换后 …${y[k].slice(Math.max(0, i - 80), i + 120)}`);
  }
  console.log(bad ? `${bad} / ${Object.keys(x).length} 个画面不同` : `${Object.keys(x).length} 个画面全部相同`);
  process.exit(bad ? 1 : 0);
}
if (mode !== 'dump' || !a) {
  console.error('用法：node audit/same_dom.mjs dump <文件> [--scenes a,b] | diff <换前> <换后>');
  process.exit(2);
}

const { chromium } = createRequire(import.meta.url)('playwright');
const { createServer } = await import('vite');
const server = await createServer({ root: web, logLevel: 'error', server: { host: '127.0.0.1', port: 5181, strictPort: false, hmr: false, ws: false } });
await server.listen();
const base = server.resolvedUrls.local[0];
const browser = await chromium.launch();
const CLOCK = new Date('2026-12-01T12:00:00Z').getTime();
const VPS = [
  ['phone', { width: 400, height: 800 }],
  ['desktop', { width: 1280, height: 800 }],
];

/** 页面结构：类名排好序（换用后类名的先后会变，样子不变），去掉 React 的临时 id 和出图的临时地址
 *  （美术出的图先是 data: 后换 blob:，什么时候换看出图快慢）。 */
const SNAP = () => {
  const root = document.getElementById('root').cloneNode(true);
  // 棋子的图是美术现出的，出完前后棋子画法不同：棋子不在换用范围里，拿掉。
  for (const el of root.querySelectorAll('[data-piece], image')) el.remove();
  for (const el of root.querySelectorAll('*')) {
    const c = el.getAttribute('class');
    if (c !== null) el.setAttribute('class', c.split(/\s+/).filter(Boolean).sort().join(' '));
  }
  return root.innerHTML.replace(/«[^»]*»|:r[0-9a-z]+:/g, '#id').replace(/(blob:[^"]*|data:image\/[^"]*)/g, '#img');
};

async function open(vp, query) {
  const ctx = await browser.newContext({ viewport: vp });
  const page = await ctx.newPage();
  await page.clock.install({ time: CLOCK - 1000 });
  await page.clock.pauseAt(CLOCK);
  await page.goto(base + query);
  await page.waitForSelector('.app', { timeout: 30_000 });
  await page.clock.runFor(600);
  return { ctx, page };
}
/** 走一小段钟，再等头像这类现出的图出完（出图快慢每次不一样，出完了画面才定）。 */
const settle = async (page) => {
  await page.clock.runFor(200);
  for (let k = 0; k < 200 && (await page.locator('[class*="-wait"]').count()); k++) await page.waitForTimeout(50);
  await page.waitForTimeout(30);
};

const out = {};
const first = await open(VPS[0][1], '?scene=world_start');
let scenes = await first.page.evaluate(async () => (await import('/src/engine/client.ts')).Game.scenes());
await first.ctx.close();
const only = flag('--scenes');
if (only) scenes = scenes.filter((s) => only.split(',').includes(s));
for (const scene of scenes) {
  for (const [vpName, vp] of VPS) {
    const { ctx, page } = await open(vp, `?scene=${encodeURIComponent(scene)}`);
    const key = (s) => `${scene}|${vpName}|${s}`;
    await settle(page);
    out[key('load')] = await page.evaluate(SNAP);
    const navs = await page.locator('.nav-key, .column-nav .tab').count();
    for (let i = 0; i < navs; i++) {
      const nav = page.locator('.nav-key, .column-nav .tab').nth(i);
      if (!(await nav.isVisible())) continue;
      await nav.click();
      await settle(page);
      out[key(`nav${i}`)] = await page.evaluate(SNAP);
      const tabs = await page.locator('.work .tab').count();
      for (let j = 0; j < tabs; j++) {
        const tab = page.locator('.work .tab').nth(j);
        if (!(await tab.isVisible())) continue;
        await tab.click();
        await settle(page);
        out[key(`nav${i}.tab${j}`)] = await page.evaluate(SNAP);
      }
    }
    await ctx.close();
  }
  process.stdout.write(`${scene} `);
}
writeFileSync(a, JSON.stringify(out));
console.log(`\n记了 ${Object.keys(out).length} 个画面 → ${a}`);
await browser.close();
await server.close();
