// 手机宽度的固定场景截图，给合并请求出前后对比图用（docs/workflow.md“前后对比图”）。
//   node audit/shots.mjs --dist <vite 编出来的目录> --out <放图的目录>
// 对着编好的网页截，不起开发服务：改前、改后各编一份，用同一个脚本、同一个浏览器截，图才比得了。
// 时钟停在固定时刻、动画关掉，同一份网页两次截出来的图逐字节相同。
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { extname, join, normalize, resolve } from 'node:path';

const { chromium } = createRequire(import.meta.url)('playwright');
const args = process.argv.slice(2);
const flag = (k) => {
  const i = args.indexOf(k);
  if (i < 0 || !args[i + 1]) throw new Error(`缺 ${k}`);
  return resolve(args[i + 1]);
};
const dist = flag('--dist');
const out = flag('--out');
mkdirSync(out, { recursive: true });

/** 截哪些：文件名 → 地址后面的参数。场景是 engine/scenes/ 里的调试场景。 */
export const SHOTS = [
  ['start', '?nosave'],
  ['world_start', '?scene=world_start'],
  ['workshop_stock', '?scene=workshop_stock'],
  ['squad_places', '?scene=squad_places'],
  ['research_pick', '?scene=research_pick'],
  ['rescue_door', '?scene=rescue_door'],
];
const CLOCK = new Date('2026-12-01T12:00:00Z');
const STILL = '*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }';
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.png': 'image/png', '.svg': 'image/svg+xml', '.json': 'application/json' };

const server = createServer((req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname));
  const file = join(dist, path.endsWith('/') ? `${path}index.html` : path);
  try {
    if (!file.startsWith(dist)) throw new Error('outside');
    const body = readFileSync(file);
    res.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream' });
    res.end(body);
  } catch {
    res.writeHead(404);
    res.end();
  }
});
await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${server.address().port}/`;

const browser = await chromium.launch();
let failed = 0;
for (const [name, query] of SHOTS) {
  const ctx = await browser.newContext({ viewport: { width: 400, height: 800 }, deviceScaleFactor: 2 });
  // 不走外网：外链字体回空样式表，落回本地中文字体。
  await ctx.route(/^https?:\/\/fonts\.g(oogleapis|static)\.com\//, (r) => r.fulfill({ status: 200, contentType: 'text/css', body: '' }));
  await ctx.addInitScript(`Date.now = () => ${CLOCK.getTime()};`);
  const page = await ctx.newPage();
  await page.clock.install({ time: CLOCK.getTime() - 1000 });
  await page.clock.pauseAt(CLOCK);
  try {
    await page.goto(base + query);
    await page.waitForSelector('#root > *', { timeout: 30_000 });
    await page.addStyleTag({ content: STILL });
    await page.clock.runFor(800);
    // 胸像和棋子图在网页里现算（web/src/art/），等它们算完再拍
    await page.evaluate(() => window.__figures?.idle());
    await page.clock.runFor(100);
    await page.evaluate(() => Promise.all([...document.images].map((i) => (i.complete ? null : i.decode().catch(() => null)))));
    await page.clock.runFor(200);
    writeFileSync(join(out, `${name}.png`), await page.screenshot());
    console.log(`${name} ok`);
  } catch (e) {
    failed++;
    console.log(`${name} 失败：${String(e.message || e).split('\n')[0]}`);
  }
  await ctx.close();
}
await browser.close();
server.close();
process.exit(failed ? 1 : 0);
