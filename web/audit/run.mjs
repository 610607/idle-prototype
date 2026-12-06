// 网页巡检（docs/web-audit.md）：自己起 vite 开发服务，用预装的 Playwright 打开每个调试场景
// （场景表从引擎读）× 每个能自动走到的页面和弹层 × 手机、桌面两种视口，逐个画面做通用检查：
// 看得清、点得到、没被裁、棋盘点哪格选哪格、层级、不报错、弹层的规矩、同一概念同一元件。
//
//   node audit/run.mjs                 跑一遍，和基线（audit/baseline.json）比：问题变多就以 1 退出
//   node audit/run.mjs --bless         跑一遍，把现在的问题记成新基线
//   node audit/run.mjs --scenes midgame,surge_eve --vp phone   只跑一部分（不比基线）
//   node audit/run.mjs --out <目录>    结果放哪（默认系统临时目录下的 web-audit/）
//   node audit/run.mjs --jobs 4        同时开几个页面
//   node audit/run.mjs --react-dev     换 React 开发版走同样的路，只收开发期警告（第 6 项），每日整套跑
//
// 平时用 React 生产版（玩家拿到的就是它，页面进程的算力约省一半）；React 开发版才有的警告（列表缺 key 等）
// 由 --react-dev 那一遍单独收。
// 输出：<out>/result.json（机器读）、<out>/summary.md（中文摘要）、<out>/shots/*.png（有问题的画面）。
import { createRequire } from 'node:module';
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';
import { coverage, coverageLines } from './coverage.mjs';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const web = resolve(here, '..');
const BASELINE = join(here, 'baseline.json');
const PROBE = readFileSync(join(here, 'probe.js'), 'utf8');

const args = process.argv.slice(2);
const flag = (name, dflt) => {
  const k = args.indexOf(name);
  if (k < 0) return dflt;
  const v = args[k + 1];
  args.splice(k, 2);
  return v;
};
const has = (name) => {
  const k = args.indexOf(name);
  if (k >= 0) args.splice(k, 1);
  return k >= 0;
};
const bless = has('--bless');
// 快检（scripts/check.sh 用）：同样的场景、视口和检查，少做几样慢的重复动作（见 docs/web-audit.md）。
const quick = has('--quick');
// React 开发版那一遍：不截图、不做画面检查，只收报错和开发期警告；和基线比也只比第 6 项。
const reactDev = has('--react-dev');
const only = flag('--scenes', '');
const vpOnly = flag('--vp', '');
const out = resolve(flag('--out', join(tmpdir(), 'web-audit')));
const JOBS = Number(flag('--jobs', '4'));
const WATCHDOG = 180_000;
const BREAK = new Set((process.env.AUDIT_BREAK ?? '').split(',').filter(Boolean));
const partial = !!only || !!vpOnly;
if (bless && (partial || quick || reactDev)) {
  console.error('--bless 要跑全检（不能和 --quick / --scenes / --vp / --react-dev 一起用）');
  process.exit(2);
}

const VIEWPORTS = [
  ['phone', { width: 400, height: 800 }],
  // 平板宽：窄于 1024 走手机排法，但地图比顶栏的最大宽度宽，顶栏居中，最容易各自贴边（设计者 12-05 试玩时撞上）
  ['tablet', { width: 1000, height: 800 }],
  ['desktop', { width: 1280, height: 800 }],
].filter(([n]) => !vpOnly || n === vpOnly);
// 快检里桌面宽度只走这几个场景（加上场景以外的几个画面），点格子只在这几个场景里点：两种宽度、各个场景的
// 点击框和排版毛病大多是同一个，挑教学关地图、随机地图，建筑多的、小队在外的、来潮和战报的各一个。
// 全检和点名的场景（--scenes）照旧都走。名单里的场景没了，巡检报错退出（改名单，别让它悄悄变短）。
const QUICK_DESKTOP = ['tutorial_start', 'chapter4_heart', 'collapse_eve', 'tide_entry'];
const QUICK_BOARD = ['chapter4_heart', 'collapse_eve', 'midgame'];
const trimmed = quick && !only;
// 假的钟：计时器（战报回放、横幅和提示条的计时）只在巡检让它走的时候走，每一步走固定的毫秒数；
// 场景从同一个 Date.now 开始；走计时器时，页面和游戏读到的时间一起向前。每次跑出来的画面一样。
const CLOCK = new Date('2026-12-01T12:00:00Z');
// 关掉动画和过渡：画面停在元素本来的样子（横幅不淡出、闪光不闪）。
const STILL =
  '*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; scroll-behavior: auto !important; }' +
  // 游戏自己放的横幅、飞向资源牌的战利品，出不出现看钟走到哪一步，会让结果一次一个样：藏起来。
  // 横幅盖东西的规则只在“规划栏 + 两条巡检横幅”那个画面查（body.audit-fx）。
  ' body:not(.audit-fx) .fx-layer > *, body:not(.audit-fx) .notice-area > .banner { display: none !important; }';

rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, 'shots'), { recursive: true });

// React 生产版：预打包依赖时把 NODE_ENV 定成 production（react、react-dom 走生产版），组件编译出来的
// react/jsx-dev-runtime 换成生产版的 jsx（audit/jsx-prod.js）。预打包放另一个缓存目录，不和开发版互相顶掉。
// 调试钩子 window.__idle 看的是 vite 的开发模式（import.meta.env.DEV），和 React 是哪一版无关。
const prodReact = reactDev
  ? {}
  : {
      cacheDir: join(web, 'node_modules/.vite-audit-prod'),
      optimizeDeps: { esbuildOptions: { define: { 'process.env.NODE_ENV': '"production"' } } },
      resolve: { alias: [{ find: /^react\/jsx-dev-runtime$/, replacement: join(here, 'jsx-prod.js') }] },
    };
const server = await createServer({ root: web, logLevel: 'error', ...prodReact, server: { host: '127.0.0.1', port: 5180, strictPort: false, hmr: false, ws: false } });
await server.listen();
const base = server.resolvedUrls.local[0];
const browser = await chromium.launch();
const t0 = Date.now();

const findings = [];
const walkNotes = [];

// ---------------------------------------------------------------- 5 层级：z-index 只从层级表取
// 样式表和组件里写 z-index 只能用层级表的变量（style.css 开头的 --z-*），写数字的报出来；
// 层级表自己那几行（--z-… : 数字）不算。
{
  const files = [join(web, 'src/style.css'), ...readdirSync(join(web, 'src/ui')).filter((f) => f.endsWith('.tsx')).map((f) => join(web, 'src/ui', f))];
  for (const f of files) {
    readFileSync(f, 'utf8')
      .split('\n')
      .forEach((line, k) => {
        for (const m of line.matchAll(/z-?index\s*:\s*([^;,}]+)/gi)) {
          const v = m[1].trim().replace(/['"]/g, '');
          if (/^var\(--z-[\w-]+\)$/.test(v) || v === 'auto' || v === 'inherit') continue;
          const file = f.slice(web.length + 1);
          findings.push({ check: 'layer', kind: 'raw-z', where: `${file}:${v}`, text: line.trim().slice(0, 60), detail: `${file} 第 ${k + 1} 行写了裸的 z-index（${v}），要从层级表（--z-*）取`, scene: '-', vp: '-', page: 'source' });
        }
      });
  }
}
const looks = [];
let shotN = 0;
/** 各步花了多少毫秒（所有页面加起来），看哪里慢。 */
const timing = {};
const timed = async (k, f) => {
  const t = Date.now();
  try {
    return await f();
  } finally {
    timing[k] = (timing[k] ?? 0) + Date.now() - t;
  }
};

/** 开着的页面（看门狗用）。 */
const live = new Set();
async function newPage(vp, key = '') {
  const ctx = await browser.newContext({ viewport: vp[1], deviceScaleFactor: 1 });
  // 巡检不走外网：外链字体直接回空样式表（落回本地中文字体），不卡超时也不报断网错。
  await ctx.route(/^https?:\/\/fonts\.g(oogleapis|static)\.com\//, (r) => r.fulfill({ status: 200, contentType: 'text/css', body: '' }));
  await ctx.addInitScript(PROBE);
  // 巡检期间不改文件：把 @vite/client 的热更新连接短接掉，免得并发跑满 CPU 时断线重刷页面。
  await ctx.addInitScript(`
    Date.now = () => ${CLOCK.getTime()};
    const __WS = window.WebSocket;
    window.WebSocket = function (url, proto) {
      if (proto === 'vite-hmr' || proto === 'vite-ping')
        return { url, readyState: 1, OPEN: 1, addEventListener() {}, removeEventListener() {}, send() {}, close() {} };
      return new __WS(url, proto);
    };
  `);
  const page = await ctx.newPage();
  // 调试连接先开好：页面卡死时 within 靠它停下来取调用栈。卡住以后再开就晚了，新连接要等页面空下来才答应。
  const cdp = await ctx.newCDPSession(page);
  await cdp.send('Debugger.enable');
  // 停在 CLOCK 开局，之后只在巡检调用 settle 时推进。
  await page.clock.install({ time: CLOCK.getTime() - 1000 });
  await page.clock.pauseAt(CLOCK);
  const job = { ctx, page, cdp, vp: vp[0], key, label: 'load', errors: [] };
  live.add(job);
  ctx.on('close', () => live.delete(job));
  page.on('pageerror', (e) => job.errors.push({ at: job.label, text: String(e.message || e) }));
  page.on('console', (m) => {
    const text = m.text();
    if (m.type() === 'error' || /same key|unique "key"/i.test(text)) job.errors.push({ at: job.label, text });
  });
  return job;
}

const boot = (...a) => timed('boot', () => boot_(...a));
async function boot_(job, query) {
  await job.page.goto(base + query);
  await job.page.waitForSelector('.app', { timeout: 30_000 });
  await job.page.addStyleTag({ content: STILL });
  // 样式表里的图（九宫格贴图、底图）先全部载入：否则第一次出现的面板截图时还没有底。
  await job.page.evaluate(async () => {
    const urls = new Set();
    for (const sh of document.styleSheets) {
      let rules = [];
      try {
        rules = [...sh.cssRules];
      } catch {
        continue;
      }
      const baseHref = sh.href || new URL('/src/style.css', location.href).href;
      for (const r of rules) for (const m of r.cssText.matchAll(/url\(["']?([^"')]+)["']?\)/g)) urls.add(new URL(m[1], baseHref).href);
    }
    await Promise.all(
      [...urls].map((u) => {
        const i = new Image();
        i.src = u;
        return i.decode().catch(() => null);
      }),
    );
  });
  await settle(job, 600);
}

/** 让钟走 `ms` 毫秒（页面里的计时器、动画帧照这个走），再等图片解码完、页面把手上的事做完。 */
async function settle(job, ms = 120) {
  await within(job, 'clock', job.page.clock.runFor(ms));
  await within(
    job,
    'images',
    job.page.evaluate(async () => {
      // 现算的人物图（web/src/art/figures.ts）先等算完，图换上了再等它解码。
      await window.__figures?.idle();
      await Promise.all([...document.images].map((i) => (i.complete ? null : i.decode().catch(() => null))));
      await window.__audit.tick();
    }),
  );
}

/** 一步最多等多久（毫秒）。超时就查清是页面卡死（主线程不回应）还是巡检在等一个不来的东西，
 *  记下来再抛出去（这一组画面停在这里，别的照跑），不再干等到看门狗。 */
const STEP_MS = 30_000;
const STALL = '（10 秒停不下来：不在脚本里，是浏览器自己卡住了）';
async function within(job, what, p) {
  let timer;
  const late = new Promise((_, no) => (timer = setTimeout(() => no(new Error('late')), STEP_MS)));
  try {
    return await Promise.race([p, late]);
  } catch (e) {
    if (e.message !== 'late') throw e;
    const alive = await Promise.race([job.page.evaluate(() => 1).then(() => true), new Promise((r) => setTimeout(() => r(false), 5000))]).catch(() => false);
    // 主线程卡死：用调试协议停下来，看它卡在哪几个函数里。调试连接在开页面时就备好了（newPage）：卡住以后才新开的
    // 连接，要等页面手上的脚本跑完才答应，卡在脚本里时永远停不下来（#140）。
    let stack = '';
    if (!alive)
      stack = await Promise.race([
        (async () => {
          const cdp = job.cdp;
          const paused = new Promise((r) => cdp.once('Debugger.paused', r));
          await cdp.send('Debugger.pause');
          const ev = await paused;
          const s = ev.callFrames.slice(0, 12).map((f) => `${f.functionName || '(匿名)'}@${(f.url || '').split('/').pop().split('?')[0]}:${f.location.lineNumber + 1}`).join(' < ');
          await cdp.send('Debugger.resume').catch(() => null);
          return s;
        })(),
        new Promise((r) => setTimeout(() => r(STALL), 10_000)),
      ]).catch((e) => String(e.message || e));
    const err = new Error(`「${job.label}」这一步（${what}）${STEP_MS / 1000} 秒没完：${alive ? '页面还回应，巡检在等的东西没来' : '页面主线程卡死' + (stack ? `，卡在 ${stack}` : '')}`);
    // 停不下来 = 主线程不在脚本里，是浏览器自己卡住了（#140：主线程睡着等一个永远不来的信号，别的线程都闲着；
    // 时有时无，和页面做了什么无关）。这种整组换个新页面重跑一次（排队那里），脚本里的死循环照旧算中断。
    if (!alive && stack.startsWith(STALL)) Object.assign(err, { stall: true, at: job.label, vp: job.vp });
    throw err;
  } finally {
    clearTimeout(timer);
  }
}
/** 点完、按完以后：钟走一点，页面的更新落地。 */
const pause = (job, ms) => settle(job, ms);

/** 这一个画面：截图、跑页内检查，有问题就把截图留下。 */
const snap = (...a) => timed('snap', () => snap_(...a));
async function snap_(job, scene, label, opts = {}) {
  job.label = label;
  await settle(job);
  if (reactDev) return null;
  const buf = await within(job, 'screenshot', job.page.screenshot());
  const res = await within(job, 'scan', job.page.evaluate((o) => window.__audit.scan(o), { shot: 'data:image/png;base64,' + buf.toString('base64'), terms: !!opts.terms }));
  let file = null;
  if (res.findings.length) {
    file = join(out, 'shots', `${String(++shotN).padStart(4, '0')}_${scene}_${job.vp}_${label.replace(/[^\w一-鿿-]+/g, '_')}.png`);
    writeFileSync(file, buf);
  }
  for (const f of res.findings) findings.push({ ...f, scene, vp: job.vp, page: label, shot: file });
  laneFindings(await within(job, 'lane', laneMeasure(job.page)), scene, job.vp, label, file);
  for (const l of res.looks) looks.push({ ...l, scene, vp: job.vp, page: label });
  return res;
}

// 走查记录（coverage.mjs）：note 是场景里本来就没有的可选入口，只记下来；broke 是必查的画面组没走完
// （异常、超时、看门狗），命令最后以非零退出。
const note = (scene, job, what) => walkNotes.push({ group: job.key, scene, vp: job.vp, at: job.label, what, broken: false });
const broke = (scene, job, what) => walkNotes.push({ group: job.key, scene, vp: job.vp, at: job.label, what, broken: true });
const visible = (job, sel) => job.page.evaluate((s) => [...document.querySelectorAll(s)].filter((e) => e.getClientRects().length && (!e.checkVisibility || e.checkVisibility())).length, sel);
const overlays = (job) => visible(job, '[data-layer=popover], [data-layer=modal]');

async function clickCenter(job, handle) {
  const box = await handle.boundingBox();
  if (!box) return false;
  await job.page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  return true;
}

/** 回到地图、什么都没选、没开弹层。 */
const home = (...a) => timed('home', () => home_(...a));
async function home_(job) {
  const state = () =>
    job.page.evaluate(() => {
      const over = [...document.querySelectorAll('[data-layer=popover], [data-layer=modal]')].filter((e) => e.getClientRects().length).length;
      const key = document.querySelector('.navkeys .nav-key');
      return { over, sel: window.__audit.selected(), map: !key || key.getAttribute('aria-selected') === 'true' };
    });
  for (let k = 0; k < 7; k++) {
    const st = await state();
    if (!st.over && st.sel === null && st.map) return;
    if (k < 4 && (st.over || st.sel !== null)) await job.page.keyboard.press('Escape');
    // 不听 Escape 的弹层：点它的遮罩。
    else if (st.over) await job.page.evaluate(() => [...document.querySelectorAll('.scrim, .term-veil')].pop()?.click());
    else
      await job.page.evaluate(() => {
        window.__idle?.open(null);
        document.querySelector('.navkeys .nav-key')?.click();
      });
    await settle(job, 30);
  }
}

// ---------------------------------------------------------------- 4 棋盘点哪格选哪格
const boardCheck = (...a) => timed('boardCheck', () => boardCheck_(...a));
async function boardCheck_(job, scene) {
  job.label = 'board';
  const res = await job.page.evaluate(async () => {
    const A = window.__audit;
    const sc = document.querySelector('.board-scroll');
    if (!sc) return { tried: 0, wrong: [], hidden: 0 };
    const tiles = A.tiles(true);
    const wrong = [];
    let tried = 0;
    let hidden = 0;
    /** 点一下这格地面中心，读选中的格子，再按 Escape 放下、把地图滚回原处。 */
    const tap = async (i, back = false) => {
      const [l, tp] = [sc.scrollLeft, sc.scrollTop];
      // 先把这一格挪到棋盘可见部分的正中（每格都在同一个位置上点，和地图停在哪无关）。
      const t1 = A.tiles(true, i)[0];
      if (!t1) return { t: null, got: undefined };
      const r = sc.getBoundingClientRect();
      sc.scrollLeft += Math.round(t1.x - (r.left + r.right) / 2);
      sc.scrollTop += Math.round(t1.y - (r.top + r.bottom) / 2);
      const t0 = A.tiles(false, i)[0];
      // back：点地面靠后的那一点（见 probe.js tiles）
      const t = t0 && back ? { ...t0, x: t0.back.x, y: t0.back.y, free: t0.back.free } : t0;
      if (!t || !t.free) return { t, got: undefined };
      const target = document.elementFromPoint(t.x, t.y);
      target.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, clientX: t.x, clientY: t.y, button: 0, view: window }));
      // React 把这一下的更新排在下一轮消息里提交
      await A.tick();
      const got = A.selected();
      const covers = got !== null && got !== i ? await A.pieceCovers(got, t.x, t.y) : null;
      if (got !== null) {
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        for (let k = 0; k < 10 && A.selected() !== null; k++) await A.tick();
      }
      sc.scrollLeft = l;
      sc.scrollTop = tp;
      await A.tick();
      return { t, got, covers };
    };
    for (const t0 of tiles) {
      let r = await tap(t0.i);
      if (r.got === undefined) {
        hidden++;
        continue;
      }
      tried++;
      // 选错的再点一次，两次一样才报（排除页面还在动的那一下）。
      if (r.got !== t0.i) {
        const again = await tap(t0.i);
        if (again.got !== r.got) continue;
        const gotLabel = r.got === null ? null : document.querySelector(`g[data-tile="${r.got}"]`)?.dataset.label;
        wrong.push({ i: t0.i, label: r.t.label, got: r.got, gotLabel, covers: r.covers });
        continue;
      }
      // 地面靠后的那一点：选中别的格只在那一格的立像真画在这一点上时才对（前排真盖住了点前排）。
      const b = await tap(t0.i, true);
      if (b.got === undefined || b.got === t0.i || b.covers) continue;
      const again = await tap(t0.i, true);
      if (again.got !== b.got) continue;
      const gotLabel = b.got === null ? null : document.querySelector(`g[data-tile="${b.got}"]`)?.dataset.label;
      wrong.push({ i: t0.i, label: b.t.label + '↑', got: b.got, gotLabel, covers: b.covers });
    }
    return { tried, wrong, hidden };
  });
  for (const w of res.wrong)
    findings.push({
      check: 'board',
      kind: w.got === null ? 'none' : 'other',
      where: `${w.label}→${w.gotLabel ?? '无'}`,
      text: w.label,
      detail: w.got === null ? `点 ${w.label.replace("↑", "")} ${w.label.endsWith("↑") ? "地面靠后处" : "地面中心"}，什么都没选上` : `点 ${w.label.replace("↑", "")} ${w.label.endsWith("↑") ? "地面靠后处" : "地面中心"}，选中的是 ${w.gotLabel}${w.covers === false ? '（那一点上 ' + w.gotLabel + ' 的立像没有画像素：隐形点击框）' : w.covers ? '（' + w.gotLabel + ' 的立像真盖在这一点上）' : ''}`,
      invisible: w.covers === false,
      scene,
      vp: job.vp,
      page: 'board',
    });
  return res;
}

// ---------------------------------------------------------------- 7 弹层的规矩
/** 开着弹层（`open` 打开它）：Escape 能关；点每一个底部导航键，一下就生效。 */
const popoverRules = (...a) => timed('popoverRules', () => popoverRules_(...a));
async function popoverRules_(job, scene, name, open) {
  if (quick && job.vp !== 'phone') return;
  job.label = name;
  if (!(await open())) return;
  // 打开它以前已经开着的层（比如从地块面板里点开词条卡，面板还在下面）
  const below = (await overlays(job)) - 1;
  const kinds = await job.page.evaluate(() => [...document.querySelectorAll('[data-layer=popover], [data-layer=modal]')].filter((e) => e.getClientRects().length).map((e) => e.dataset.layer));
  await job.page.keyboard.press('Escape');
  await pause(job, 80);
  const left = await overlays(job);
  if (left > below) findings.push({ check: 'popover', kind: 'escape', where: name, text: '', detail: `「${name}」开着时按 Escape 关不掉`, scene, vp: job.vp, page: name });
  else if (left < below) findings.push({ check: 'popover', kind: 'escape-too-far', where: name, text: '', detail: `「${name}」开着时按一下 Escape，连它下面的层也一起关了`, scene, vp: job.vp, page: name });
  if (below > 0) return home(job);
  if (!kinds.includes('popover')) return home(job);
  const keys = await job.page.locator('.navkeys .nav-key').count();
  // 快检只试“队伍”一个键（第一下被吞是遮罩的事，哪个键都一样）。
  for (let k = quick ? 1 : 0; k < (quick ? Math.min(2, keys) : keys); k++) {
    await home(job);
    if (!(await open())) break;
    const key = job.page.locator('.navkeys .nav-key').nth(k);
    const keyName = ((await key.innerText().catch(() => '')) || '').trim().split('\n')[0];
    const was = await job.page.evaluate(() => document.querySelector('.navkeys .nav-key[aria-selected=true]')?.innerText.trim().split('\n')[0]);
    await clickCenter(job, key);
    await pause(job, 80);
    const still = await overlays(job);
    const on = (await key.getAttribute('aria-selected')) === 'true';
    // 生效 = 切到了那一页。已经在这一页的键看不出生没生效，不查。（弹层留着不算错：桌面上地图和页面并排。）
    if (was !== keyName && !on)
      findings.push({ check: 'popover', kind: 'nav', where: `${name} → ${keyName}`, text: keyName, detail: `「${name}」开着时点底部「${keyName}」：没切过去（第一下被吞${still ? '，弹层还开着' : ''}）`, scene, vp: job.vp, page: name });
  }
  await home(job);
}

// ---------------------------------------------------------------- 8(b) 引用元件点了按 open 行为打开（词条卡 / 详情页 / 飞到格子）
const termClicked = new Set();
const termClicks = (...a) => timed('termClicks', () => termClicks_(...a));
async function termClicks_(job, scene, label) {
  if (quick && job.vp !== 'phone') return;
  const saved = await job.page.evaluate(() => window.__idle?.snapNav?.() ?? null);
  // 先试就地开卡的，再试会切页的（panel / fly）：切过去再恢复，页面可能重排（比如战报回放从头播、页面滚到当前一条），
  // 所以恢复以后每个元件都重新量一次位置，量不到（被滚出去了）就跳过。
  const rank = { card: 0, panel: 1, fly: 2 };
  const measure = () => job.page.evaluate(() => window.__audit.termTargets());
  const targets = (await measure()).sort((a, b) => rank[a.open || 'card'] - rank[b.open || 'card']);
  let moved = false;
  for (let t of targets) {
    const open = t.open || 'card';
    // 弹层开着时只就地试弹层里的 card：panel / fly 会切换详情页或收起弹层，弹层外面的元件一点就先把
    // 弹层关了（点外面收起是弹层的规矩），这些都在外层页面上试。
    if ((open !== 'card' || !t.layered) && (await overlays(job)) > 0) continue;
    const k = `${job.vp}|${open}|${t.id.split('.')[0]}|${t.where}`;
    if (termClicked.has(k)) continue;
    if (moved) {
      const was = t;
      t = (await measure()).find((x) => x.id === was.id && (x.open || 'card') === open && x.where === was.where);
      if (!t) continue;
    }
    termClicked.add(k);
    if (open === 'card') {
      const before = await job.page.evaluate(() => [...document.querySelectorAll('.term-card')].filter((e) => e.getClientRects().length).length);
      await job.page.mouse.click(t.x, t.y);
      await pause(job, 60);
      const card = await job.page.evaluate(() => [...document.querySelectorAll('.term-card')].filter((e) => e.getClientRects().length).length);
      if (card <= before) findings.push({ check: 'term', kind: 'dead', where: t.where, text: t.id, detail: `词条元件 ${t.id} 点了没打开词条卡`, scene, vp: job.vp, page: label });
      // 点卡外的底关掉（Escape 会连下面的弹层一起关，那一条在“弹层的规矩”里查）
      for (let n = 0; n < 4 && (await visible(job, '.term-card')); n++) {
        await job.page.evaluate(() => [...document.querySelectorAll('.term-veil')].pop()?.click());
        await pause(job, 40);
      }
    } else if (open === 'panel') {
      await job.page.mouse.click(t.x, t.y);
      await pause(job, 60);
      const ok = await job.page.evaluate((id) => {
        const pages = [...document.querySelectorAll('.page[data-self-term]')].filter((e) => e.getClientRects().length);
        return pages.some((p) => p.dataset.selfTerm === id);
      }, t.id);
      if (!ok) findings.push({ check: 'term', kind: 'dead', where: t.where, text: t.id, detail: `引用元件 ${t.id} 点了没打开对应详情页`, scene, vp: job.vp, page: label });
      if (saved) {
        await job.page.evaluate(() => window.__idle?.restoreNav?.());
        await pause(job, 50);
        moved = true;
      }
    } else if (open === 'fly') {
      await job.page.mouse.click(t.x, t.y);
      await pause(job, 60);
      const want = Number(t.id.split('.')[1]);
      const { got, inSight } = await job.page.evaluate((i) => ({ got: window.__audit.selected(), inSight: window.__audit.tileInSight(i) }), want);
      if (got !== want) findings.push({ check: 'term', kind: 'dead', where: t.where, text: t.id, detail: `坐标元件 ${t.id} 点了没选中对应格子（选中了 ${got}）`, scene, vp: job.vp, page: label });
      else if (!inSight) findings.push({ check: 'term', kind: 'offscreen', where: t.where, text: t.id, detail: `坐标元件 ${t.id} 点了以后那一格不在棋盘可见视口内`, scene, vp: job.vp, page: label });
      if (saved) {
        await job.page.evaluate(() => window.__idle?.restoreNav?.());
        await pause(job, 50);
        moved = true;
      }
    }
  }
}

/** 快检验一次自动播放，再用进度条走到最后一条；全检让每条战报自然播放。 */
async function finishReplay(job) {
  const { page } = job;
  const future = page.locator('.log-entry.future');
  let remaining = await future.count();
  while (remaining) {
    // 下一步最长等 900 毫秒；让 React 提交后应至少播过一条。
    await settle(job, 1000);
    const next = await future.count();
    if (next >= remaining) {
      job.errors.push({ at: job.label, text: '战报自动回放没有前进' });
      if (!quick) return;
    }
    if (quick && next) {
      const seek = page.locator('.work input[type=range]');
      if (await seek.isVisible()) {
        await seek.press('End');
        await pause(job, 50);
        await seek.blur();
      }
      if (await future.count()) job.errors.push({ at: job.label, text: '战报未到末帧' });
      return;
    }
    remaining = next;
  }
}

// ---------------------------------------------------------------- 11 对齐
// 地图上浮着的块（顶栏、任务卡、地图工具、底栏）和手机排法里从下面升起来的页，在代码里用 data-lane 说自己
// 靠哪条边：l 左、r 右、lr 两边、c 居中。它们共用一条左右边线（style.css“边线”），以顶栏为准，边差 1px
// 以上记一条。每张截图都量；宽屏的右栏是另一列，只量地图那一列。手机宽度的场景另在平板宽（LANE_EXTRA，
// 窄于 1024、顶栏居中的那一档）把地图量一遍：快检不走平板宽，这一档又最容易各自贴边。
const LANE_EXTRA = [['tablet', { width: 1000, height: 800 }]];
const laneMeasure = (page) =>
  page.evaluate(() => {
    const wide = window.innerWidth >= 1024;
    const scope = document.querySelector(wide ? '.stage' : '.main');
    if (!scope) return [];
    const all = [...scope.querySelectorAll('[data-lane]')].filter((e) => e.getClientRects().length && (!e.checkVisibility || e.checkVisibility()));
    const ref = all.find((e) => e.classList.contains('pills')) ?? all.find((e) => e.dataset.lane === 'lr');
    if (!ref) return [];
    const R = ref.getBoundingClientRect();
    const out = [];
    for (const e of all) {
      if (e === ref) continue;
      const b = e.getBoundingClientRect();
      const side = e.dataset.lane;
      const where = window.__audit.where(e);
      if (side.includes('l') && Math.abs(b.left - R.left) > 1) out.push({ where, kind: 'left', d: Math.round(b.left - R.left) });
      if (side.includes('r') && Math.abs(b.right - R.right) > 1) out.push({ where, kind: 'right', d: Math.round(b.right - R.right) });
      if (side === 'c' && Math.abs((b.left + b.right) / 2 - (R.left + R.right) / 2) > 1) out.push({ where, kind: 'center', d: Math.round((b.left + b.right - R.left - R.right) / 2) });
    }
    return out;
  });
const LANE_SAY = { left: '左边', right: '右边', center: '中线' };
function laneFindings(list, scene, vp, label, shot = null) {
  for (const x of list)
    findings.push({ check: 'align', kind: x.kind, where: x.where, text: '', detail: `${x.where} 的${LANE_SAY[x.kind]}没落在顶栏的边线上（差 ${x.d}px）`, scene, vp, page: label, shot });
}
async function laneCheck(job, scene) {
  if (job.vp !== 'phone' || reactDev) return;
  const { page } = job;
  const size = page.viewportSize();
  for (const [name, v] of LANE_EXTRA) {
    await page.setViewportSize(v);
    await settle(job, 60);
    laneFindings(await laneMeasure(page), scene, name, 'map');
  }
  await page.setViewportSize(size);
  await settle(job, 60);
}

// ---------------------------------------------------------------- 一个场景走一遍
async function walkScene(scene, vp) {
  const job = await newPage(vp, `${scene}/${vp[0]}`);
  const { page } = job;
  try {
    await boot(job, `?scene=${encodeURIComponent(scene)}`);
    await snap(job, scene, 'map', { terms: true });
    await termClicks(job, scene, 'map');
    // 任务的小地图（#288）整屏盖着家：家的栏、页面、棋盘都藏着，只查这一屏（上面已经扫过、点过词条）。
    if (await page.evaluate(() => !!document.querySelector('.skirmish-screen'))) return;
    await home(job);
    await laneCheck(job, scene);
    // 快检只在手机宽度、只在 QUICK_BOARD 的场景里点格子（两种宽度的毛病是同一个点击框）。
    if (!quick || (job.vp === 'phone' && (!trimmed || QUICK_BOARD.includes(scene)))) await boardCheck(job, scene);
    await home(job);

    // 栏上会展开弹层的键（aria-expanded）：库存、挂机、菜单、图例……（调试键不算：玩家看不到）
    const openers = await page.evaluate(() =>
      [...document.querySelectorAll('[data-layer=bar] [aria-expanded=false]')]
        .filter((e) => e.getClientRects().length && !e.closest('.dock') && !e.closest('[data-audit=debug]'))
        // 名字取它的说明的头一段（“挂机信息：3 样可以顺手收”里的数会变）
        .map((e) => (e.getAttribute('aria-label') || e.title || e.innerText || window.__audit.where(e)).trim().split('\n')[0].split(/[:：]/)[0]),
    );
    for (let k = 0; k < openers.length; k++) {
      const name = `pop:${openers[k]}`;
      const open = async () => {
        const h = (await page.$$('[data-layer=bar] [aria-expanded=false]')).filter(Boolean);
        const list = [];
        for (const e of h) if (await e.evaluate((x) => x.getClientRects().length > 0 && !x.closest('.dock') && !x.closest('[data-audit=debug]'))) list.push(e);
        const el = list[k];
        if (!el) return false;
        await el.click();
        await pause(job, 80);
        return (await overlays(job)) > 0;
      };
      job.label = name;
      if (!(await open())) {
        await home(job);
        continue;
      }
      await snap(job, scene, name, { terms: true });
      await home(job);
      await popoverRules(job, scene, name, open);
    }

    // 长按导航键的速览
    {
      const name = 'pop:peek';
      const open = async () => {
        const key = page.locator('.navkeys .nav-key').nth(1);
        if (!(await key.count())) return false;
        const b = await key.boundingBox();
        await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
        await page.mouse.down();
        await pause(job, 520);
        await page.mouse.up();
        await pause(job, 60);
        return (await overlays(job)) > 0;
      };
      job.label = name;
      if (await open()) {
        await snap(job, scene, name);
        await home(job);
        await popoverRules(job, scene, name, open);
      } else note(scene, job, '长按导航键没有出速览');
    }

    // 地块：己方有建筑的格（没有就总部），它的行动栏和详情面板
    const pickTiles = await page.evaluate(() => {
      const v = window.__idle.view();
      const own = v.tiles.find((x) => x.owned && (x.usage_ref || x.usage_state === 'housing')) ?? v.tiles.find((x) => x.terrain === 'hq');
      const foes = v.tiles.filter((x) => !x.owned && x.revealed && x.terrain !== 'barrier' && x.terrain !== 'hq').map((x) => x.i);
      return { own: own?.i ?? null, foes };
    });
    if (pickTiles.own !== null) {
      const sel = async () => {
        await page.evaluate((i) => window.__idle.open({ kind: 'tile', tile: i }), pickTiles.own);
        await settle(job, 60);
      };
      await sel();
      await snap(job, scene, 'tile', { terms: true });
      const openPanel = async () => {
        if (!(await page.evaluate(() => window.__audit.selected()))) await sel();
        const plus = page.locator('.bar-plus');
        if (!(await plus.count())) return false;
        await plus.click();
        await pause(job, 80);
        return (await overlays(job)) > 0;
      };
      if (await openPanel()) {
        await snap(job, scene, 'tile-panel', { terms: true });
        await termClicks(job, scene, 'tile-panel');
        // 面板里挑一样要建的：主操作（建造）该在首屏的红色主按钮上（第 9 条）
        const opt = page.locator('.more-sheet .list > button.list-item').first();
        if (await opt.count()) {
          await opt.click({ position: { x: 14, y: 14 } });
          await pause(job, 80);
          await snap(job, scene, 'tile-panel+pick');
        }
        await home(job);
        await popoverRules(job, scene, 'tile-panel', async () => (await sel(), openPanel()));
        // 面板里点开词条卡：Escape 只该关卡
        await popoverRules(job, scene, 'tile-panel>term-card', async () => {
          await sel();
          if (!(await openPanel())) return false;
          const t = await page.evaluate(() => window.__audit.termTargets().find((x) => (x.open || 'card') === 'card' && document.elementFromPoint(x.x, x.y)?.closest('[data-layer=popover]')) ?? null);
          if (!t) return false;
          await page.mouse.click(t.x, t.y);
          await pause(job, 60);
          return (await visible(job, '.term-card')) > 0;
        });
      } else note(scene, job, '地块没有详情面板（+）');
      await home(job);
    }

    if (scene === 'tide_entry') {
      const mismatch = (text) => findings.push({ check: 'error', kind: 'surge-entry', scene, vp: job.vp, text });
      const tile = await page.evaluate(() => window.__idle.view().tiles.find((x) => x.surge_direction && x.muster?.length)?.i);
      if (tile === undefined) mismatch('守城入场场景没有预报支援');
      else {
        await page.evaluate((i) => window.__idle.open({ kind: 'tile', tile: i }), tile);
        await settle(job, 60);
        const marks = await page.evaluate((i) => {
          const v = window.__idle.view().tiles[i];
          const direction = document.querySelector('[data-surge-entry]')?.getAttribute('data-surge-entry');
          const support = [...document.querySelectorAll('[data-surge-support]')].map((e) => Number(e.getAttribute('data-surge-support')));
          return direction === v.surge_direction && support.join() === [...new Set(v.muster.map((m) => m.tile))].join();
        }, tile);
        if (!marks) mismatch('棋盘守城标记与引擎预报不一致');
        await page.locator('.bar-plus').click();
        await pause(job, 80);
        if (!(await page.locator('.surge-entry .tile-chip').count())) mismatch('地块面板未显示入场来处');
        await home(job);
      }
    }

    // 敌格：行动栏、规划栏（同时来两条横幅）、出击后的提示条
    let planned = false;
    for (const i of pickTiles.foes) {
      await page.evaluate((x) => window.__idle.open({ kind: 'tile', tile: x }), i);
      await settle(job, 40);
      if (!(await page.locator('.bar-go.alt').count())) continue;
      await snap(job, scene, 'tile-foe', { terms: true });
      await page.locator('.bar-go.alt').click();
      await settle(job, 80);
      await snap(job, scene, 'plan', { terms: true });
      await page.evaluate(async () => {
        document.body.classList.add('audit-fx');
        const { fx } = await import('/src/ui/Fx.tsx');
        fx.emit({ kind: 'banner', text: '巡检横幅一', sub: '巡检', icon: 'unlock', tone: 'unlock' });
        fx.emit({ kind: 'banner', text: '巡检横幅二', sub: '巡检', icon: 'star', tone: 'good' });
      });
      await snap(job, scene, 'plan+banner');
      // 巡检自己放的横幅：看完就藏回去，别留到后面的画面里。
      await page.evaluate(() => document.body.classList.remove('audit-fx'));
      await home(job);
      await page.evaluate((x) => window.__idle.open({ kind: 'tile', tile: x }), i);
      await settle(job, 40);
      const go = page.locator('.bar-go:not(.alt):not([disabled])');
      if (await go.count()) {
        await go.first().click();
        await settle(job, 80);
        await snap(job, scene, 'toast');
        // 提示条过几秒自己走：让钟走过去，别留到后面的画面里。
        await settle(job, 5000);
      }
      planned = true;
      break;
    }
    if (!planned) note(scene, job, '没有能规划出击的敌格');
    await home(job);

    // 底部导航的每一页，和页里的分页
    const keys = await page.locator('.navkeys .nav-key').count();
    for (let k = 1; k < keys; k++) {
      await home(job);
      const key = page.locator('.navkeys .nav-key').nth(k);
      const name = 'nav:' + (await key.innerText()).trim().split('\n')[0];
      await key.click();
      await settle(job, 80);
      await snap(job, scene, name, { terms: true });
      await termClicks(job, scene, name);
      const tabs = await page.locator('.work-tabs [role=tab]').count();
      for (let j = 0; j < tabs; j++) {
        const tab = page.locator('.work-tabs [role=tab]').nth(j);
        if (!(await tab.isVisible()) || (await tab.getAttribute('aria-selected')) === 'true') continue;
        const tn = (await tab.innerText()).trim().split('\n')[0];
        await tab.click();
        await settle(job, 80);
        await snap(job, scene, `${name}/${tn}`, { terms: true });
        await termClicks(job, scene, `${name}/${tn}`);
      }
    }
    await home(job);

    // 详情页：第一个队员、小队、候选人、街区，来潮表，一份战报
    const sheets = await page.evaluate(() => {
      const v = window.__idle.view();
      const owned = v.tiles.find((x) => x.owned && x.terrain !== 'hq');
      const rep = v.events.find((e) => e.report != null)?.report;
      return {
        op: v.operatives[0]?.id,
        squad: v.squads[0]?.id,
        candidate: v.candidates?.[0]?.id,
        district: v.districts.find((d) => d.owned)?.id,
        report: rep ?? null,
        surge: owned?.i ?? null,
      };
    });
    for (const kind of ['op', 'squad', 'candidate', 'district', 'tide', 'report']) {
      const id = sheets[kind];
      if (kind !== 'tide' && kind !== 'report' && id == null) continue;
      job.label = `sheet:${kind}`;
      const okOpen = await page.evaluate(
        ([kind, s]) => {
          const h = window.__idle;
          if (kind === 'report') {
            const load = s.report != null ? () => h.game.report(s.report) : s.surge != null ? () => h.game.previewSurge(s.surge, undefined) : null;
            if (!load || !load()) return false;
            h.open({ kind: 'report', title: 'report', load }, true);
          } else if (kind === 'tide') h.open({ kind: 'tide' }, true);
          else h.open({ kind, [kind]: s[kind] }, true);
          return true;
        },
        [kind, sheets],
      );
      if (!okOpen) continue;
      await settle(job, 100);
      // 战报要等末帧落地再检查。
      if (kind === 'report') {
        await timed('replay', () => finishReplay(job));
        // 回放跟着当前一条把页面滚到了底：滚回顶上再看。
        await page.evaluate(() => document.querySelectorAll('.work *').forEach((e) => e.scrollTop > 0 && (e.scrollTop = 0)));
        await settle(job, 50);
      }
      await snap(job, scene, `sheet:${kind}`, { terms: true });
      await termClicks(job, scene, `sheet:${kind}`);
      await home(job);
    }

    // 词条卡本身（模态）：Escape 能关
    const firstTerm = await page.evaluate(() => window.__audit.termTargets().find((x) => (x.open || 'card') === 'card') ?? null);
    if (firstTerm) {
      const openCard = async () => {
        const t = await page.evaluate(() => window.__audit.termTargets().find((x) => (x.open || 'card') === 'card') ?? null);
        if (!t) return false;
        await page.mouse.click(t.x, t.y);
        await pause(job, 60);
        return (await visible(job, '.term-card')) > 0;
      };
      if (await openCard()) {
        await snap(job, scene, 'term-card');
        await home(job);
        await popoverRules(job, scene, 'term-card', openCard);
      }
    }
  } catch (e) {
    if (e.stall) throw e;
    broke(scene, job, `走到一半出错：${String(e.message || e).split('\n')[0]}`);
  } finally {
    for (const e of job.errors) findings.push({ check: 'error', kind: /same key|unique "key"/i.test(e.text) ? 'key' : 'error', where: e.at, text: e.text.slice(0, 160), detail: e.text.slice(0, 300), scene, vp: job.vp, page: e.at });
    await job.ctx.close();
  }
}

// ---------------------------------------------------------------- 场景以外的几个画面
async function walkExtra(name, vp) {
  const job = await newPage(vp, `${name}/${vp[0]}`);
  const { page } = job;
  try {
    if (name === 'start') {
      await boot(job, '');
      await snap(job, 'start', 'start');
    } else if (name === 'mapchoice') {
      await boot(job, '?scene=collapse_eve');
      await page.evaluate(() => {
        const h = window.__idle;
        h.game.command({ cmd: 'collapse' });
        h.refresh();
      });
      await settle(job, 300);
      await snap(job, 'collapse_eve', 'mapchoice', { terms: true });
    } else if (name === 'chapterend') {
      await boot(job, '?scene=chapter4_heart');
      // 第四章：打下折光之心（每人带破盾器，硬打，往后推三小时）。
      const ok = await page.evaluate(() => {
        const h = window.__idle;
        const g = h.game;
        const s = h.view().squads[0];
        for (const m of s.members) g.debug({ dbg: 'op', op: m, set: { item: 'shield_breaker', hp_pct: 100 } });
        g.debug({ dbg: 'patch', patch: { armory: { arms: 5, armor: 5, drills: 5 } } });
        g.command({ cmd: 'assault', squad: s.id });
        g.debug({ dbg: 'skip', hours: 3 });
        h.refresh();
        return !!h.view().chapter_end;
      });
      if (!ok) broke('chapter4_heart', job, '没打下折光之心，章末弹窗没出来');
      await settle(job, 300);
      await snap(job, 'chapter4_heart', 'chapter-end', { terms: true });
      await page.keyboard.press('Escape');
      await settle(job, 100);
      if (await visible(job, '.ending-dialog')) {
        findings.push({ check: 'popover', kind: 'escape', where: 'chapter-end', text: '', detail: '「章末弹窗」开着时按 Escape 关不掉', scene: 'chapter4_heart', vp: job.vp, page: 'chapter-end' });
        await page.locator('.ending-dialog .btn.ghost').click().catch(() => null);
      }
      await settle(job, 100);
      await snap(job, 'chapter4_heart', 'chapter-end-closed', { terms: true });
    }
  } catch (e) {
    if (e.stall) throw e;
    broke(name, job, `走到一半出错：${String(e.message || e).split('\n')[0]}`);
  } finally {
    for (const e of job.errors) findings.push({ check: 'error', kind: /same key|unique "key"/i.test(e.text) ? 'key' : 'error', where: e.at, text: e.text.slice(0, 160), detail: e.text.slice(0, 300), scene: name, vp: job.vp, page: e.at });
    await job.ctx.close();
  }
}

// ---------------------------------------------------------------- 排队跑
let scenes;
{
  const job = await newPage(VIEWPORTS[0] ?? ['phone', { width: 400, height: 800 }]);
  await boot(job, '?scene=tutorial_start');
  scenes = await job.page.evaluate(async () => (await import('/src/engine/client.ts')).Game.scenes());
  await job.ctx.close();
}
if (only) scenes = scenes.filter((s) => only.split(',').includes(s));
if (trimmed) {
  const gone = [...QUICK_DESKTOP, ...QUICK_BOARD].filter((s) => !scenes.includes(s));
  if (gone.length) {
    console.error(`快检名单（run.mjs 的 QUICK_DESKTOP / QUICK_BOARD）里的场景不存在了：${gone.join('、')}`);
    process.exit(2);
  }
}
const queue = [];
for (const vp of VIEWPORTS) {
  const some = trimmed && vp[0] !== 'phone' ? scenes.filter((s) => QUICK_DESKTOP.includes(s)) : scenes;
  for (const s of some) queue.push([`${s}/${vp[0]}`, () => walkScene(s, vp)]);
  if (!only) for (const x of ['start', 'mapchoice', 'chapterend']) queue.push([`${x}/${vp[0]}`, () => walkExtra(x, vp)]);
}
// 慢的组（要点格子的）排在前面，免得最后剩一组慢的单独跑。
if (trimmed) queue.sort(([a], [b]) => Number(QUICK_BOARD.includes(b.replace(/\/phone$/, ''))) - Number(QUICK_BOARD.includes(a.replace(/\/phone$/, ''))));
const groupKeys = queue.map(([k]) => k);
let done = 0;
/** 浏览器卡死后重跑过的组（摘要里列出来，看它多常见）。 */
const stalls = [];
await Promise.all(
  Array.from({ length: Math.min(JOBS, queue.length) }, async () => {
    while (queue.length) {
      const [key, walk0] = queue.shift();
      // 自检用（AUDIT_BREAK=all 或逗号分隔的组键）：让这些组一开始就抛异常，看中断能不能报出来。
      const walk = BREAK.has('all') || BREAK.has(key) ? async () => { throw new Error('AUDIT_BREAK 故意中断'); } : walk0;
      // 限制整组画面的总用时；某一步是否卡住由 within 单独判断。
      const watch = () =>
        setTimeout(() => {
          for (const j of live)
            if (j.key === key) {
              walkNotes.push({ group: key, scene: key, vp: j.vp, at: j.label, what: `整组巡检超过 ${WATCHDOG / 1000} 秒，已结束本组`, broken: true });
              j.ctx.close().catch(() => null);
            }
        }, WATCHDOG);
      let dog = watch();
      const gone = (e) => walkNotes.push({ group: key, scene: key, vp: e.vp ?? '', at: e.at ?? '', what: `走到一半出错：${String(e.message || e).split('\n')[0]}`, broken: true });
      await walk().catch(async (e) => {
        if (!e.stall) return gone(e);
        // 浏览器卡死（见 within）：丢掉这一组已经记下的，换新页面重跑一次；再卡就算中断。
        const [scene, vp] = key.split('/');
        const mine = (x) => x.scene === scene && x.vp === vp;
        for (const list of [findings, looks]) list.splice(0, list.length, ...list.filter((x) => !mine(x)));
        walkNotes.splice(0, walkNotes.length, ...walkNotes.filter((x) => x.group !== key));
        stalls.push(`${key}　${e.at}`);
        clearTimeout(dog);
        dog = watch();
        await walk().catch(gone);
      });
      clearTimeout(dog);
      done++;
      process.stderr.write(`\r巡检 ${done} 个画面组…`);
    }
  }),
);
process.stderr.write('\n');
await browser.close();
await server.close();

// ---------------------------------------------------------------- 归并、棘轮、摘要
const cov = coverage(groupKeys, walkNotes);
/** 一个问题的签名：同一个原因在不同场景里出现算同一条（数出现几次）。 */
const sig = (f) => {
  switch (f.check) {
    case 'board':
      return `board|${f.vp}|${f.scene}|${f.where}`;
    case 'error':
      return `error|${f.kind}|${f.text.replace(/\d+/g, '#').slice(0, 100)}`;
    case 'contrast':
      // 浮在棋盘上的字底色随场景变，签名只记字色和“看不清 / 偏淡”。
      return `contrast|${f.vp}|${f.where}|${f.ink}|${f.hard ? '<3' : '<4.5'}`;
    case 'term':
      return f.kind === 'bare' ? `term|bare|${f.where}|${f.term}` : `term|${f.kind}|${f.where}|${f.text.split('.')[0]}`;
    case 'popover':
      return `popover|${f.kind}|${f.vp}|${f.where.replace(/：\d+.*$/, '')}`;
    default:
      return `${f.check}|${f.kind}|${f.vp}|${f.where}|${f.by ?? ''}`;
  }
};
if (reactDev) findings.splice(0, findings.length, ...findings.filter((f) => f.check === 'error'));
const counts = {};
for (const f of findings) {
  f.sig = sig(f);
  counts[f.sig] = (counts[f.sig] ?? 0) + 1;
}
const NAMES = {
  contrast: '1 看得清（对比度）',
  click: '2 点得到（遮挡）',
  clip: '3 没被裁',
  board: '4 棋盘点哪格选哪格',
  layer: '5 层级',
  error: '6 不报错',
  popover: '7 弹层的规矩',
  term: '8 同一概念同一元件',
  primary: '9 主操作在首屏',
  'chip-spec': '10 牌高和盒子中线',
  align: '11 对齐',
};
let baseline = {};
try {
  baseline = JSON.parse(readFileSync(BASELINE, 'utf8')).counts ?? {};
  if (reactDev) baseline = Object.fromEntries(Object.entries(baseline).filter(([k]) => k.startsWith('error|')));
} catch {
  // 还没有基线
}
// 棘轮按“条”算：基线里没有的签名就是新问题（同一条在更多场景里出现不算变多，加场景不用重记基线）。
const worse = Object.entries(counts).filter(([k]) => !(k in baseline));
const better = quick ? [] : Object.keys(baseline).filter((k) => !(k in counts)).map((k) => [k, baseline[k]]);

// 摘要：按检查分组，同一签名合并，列出场景和截图。
const groups = new Map();
for (const f of findings) {
  const g = groups.get(f.sig) ?? { sig: f.sig, f, scenes: new Set(), pages: new Set(), n: 0, shot: f.shot };
  g.n++;
  g.scenes.add(`${f.scene}/${f.vp}`);
  g.pages.add(f.page);
  g.shot ??= f.shot;
  groups.set(f.sig, g);
}
const stallLines = stalls.length ? [`浏览器卡死后换新页面重跑过 ${stalls.length} 组（#140，不是页面的毛病）：${stalls.join('；')}`] : [];
const lines = [`# 网页巡检摘要${reactDev ? '（React 开发版，只收报错和开发期警告）' : ''}`, '', `用时 ${Math.round((Date.now() - t0) / 1000)} 秒；场景 ${scenes.length} 个 × 视口 ${VIEWPORTS.length} 种；问题 ${findings.length} 处，归并后 ${groups.size} 条。`, '', ...coverageLines(cov), ...stallLines, ''];
if (!partial) lines.push(worse.length ? `**比基线多了 ${worse.length} 条**（见文末）。` : '没有比基线多的问题。', better.length ? `比基线少了 ${better.length} 条：修好了就用 \`node audit/run.mjs --bless\` 记新基线。` : '', '');
for (const [check, title] of Object.entries(NAMES)) {
  const gs = [...groups.values()].filter((g) => g.f.check === check).sort((a, b) => b.n - a.n);
  lines.push(`## ${title}：${gs.length} 条`, '');
  for (const g of gs.slice(0, 200)) {
    const sc = [...g.scenes];
    lines.push(`- ${g.f.detail}　— 位置 \`${g.f.where}\`${g.f.text ? `「${g.f.text}」` : ''}；${g.n} 处，页面 ${[...g.pages].slice(0, 4).join('、')}；场景 ${sc.slice(0, 4).join('、')}${sc.length > 4 ? ` 等 ${sc.length} 个` : ''}${g.shot ? `；截图 ${g.shot}` : ''}`);
  }
  if (gs.length > 200) lines.push(`- ……还有 ${gs.length - 200} 条，见 result.json`);
  lines.push('');
}
if (walkNotes.length) {
  lines.push('## 没走到的', '');
  for (const n of walkNotes) lines.push(`- ${n.broken ? '【中断】' : '（可选入口没有）'}${n.group || `${n.scene}/${n.vp}`} ${n.at}：${n.what}`);
  lines.push('');
}
if (!partial && worse.length) {
  lines.push('## 比基线多的', '');
  for (const [k, n] of worse) lines.push(`- \`${k}\`（${n} 处）`);
}
// 8(c) 元件外观：同一种词条在不同地方长得不一样。
const lookBy = new Map();
for (const l of looks) {
  const m = lookBy.get(l.kind) ?? new Map();
  const v = m.get(l.look) ?? new Set();
  v.add(l.where);
  m.set(l.look, v);
  lookBy.set(l.kind, m);
}
lines.push('', '## 8(c) 词条元件的外观（同一种东西有几种样子）', '');
for (const [kind, m] of lookBy) {
  lines.push(`- ${kind}：${m.size} 种样子`);
  for (const [lk, ws] of m) lines.push(`  - ${lk}：${[...ws].slice(0, 6).map((w) => '`' + w + '`').join('、')}${ws.size > 6 ? ` 等 ${ws.size} 处` : ''}`);
}
writeFileSync(join(out, 'summary.md'), lines.join('\n') + '\n');
writeFileSync(join(out, 'result.json'), JSON.stringify({ scenes, viewports: VIEWPORTS.map((v) => v[0]), findings, walkNotes, coverage: { total: cov.total, done: cov.done, broken: cov.broken.map((n) => n.group), skipped: cov.skipped.length }, looks: [...lookBy].map(([k, m]) => ({ kind: k, looks: [...m].map(([l, w]) => ({ look: l, where: [...w] })) })), counts }, null, 1));

console.log(`巡检${reactDev ? '（React 开发版，只收报错和开发期警告）' : ''}：${findings.length} 处问题，归并 ${groups.size} 条（${Math.round((Date.now() - t0) / 1000)} 秒）`);
for (const [check, title] of Object.entries(NAMES)) console.log(`  ${title}：${[...groups.values()].filter((g) => g.f.check === check).length} 条`);
console.log(`各步用时（秒，所有页面加起来）：${Object.entries(timing).map(([k, v]) => `${k} ${Math.round(v / 1000)}`).join('，')}`);
console.log(`摘要 ${join(out, 'summary.md')}，明细 ${join(out, 'result.json')}`);
for (const l of [...coverageLines(cov), ...stallLines]) console.log(l);
if (cov.skipped.length) {
  console.log(`可选入口没有的 ${cov.skipped.length} 处：`);
  for (const n of cov.skipped) console.log(`  ${n.group} ${n.at}：${n.what}`);
}
if (!cov.ok) {
  // 必查的画面没走完：视觉问题少不代表没问题，不记基线，以非零退出（issue #165）。
  console.log(`有 ${cov.broken.length} 组必查画面没走完${bless ? '，不记基线' : ''}：见上面的“中断”。`);
  process.exit(1);
}
if (bless) {
  writeFileSync(BASELINE, JSON.stringify({ note: '网页巡检的基线（docs/web-audit.md）：签名 → 出现次数。只许变少；修好以后 node audit/run.mjs --bless', counts: Object.fromEntries(Object.entries(counts).sort()) }, null, 1) + '\n');
  console.log(`基线已更新：${Object.keys(counts).length} 条`);
} else if (!partial) {
  if (better.length) console.log(`比基线少了 ${better.length} 条：修好了就用 node audit/run.mjs --bless 记新基线`);
  if (worse.length) {
    console.log(`比基线多了 ${worse.length} 条：`);
    for (const [k, n] of worse.slice(0, 30)) {
      const { f } = groups.get(k);
      console.log(`  ${k}（${n} 处），例如 ${f.scene}/${f.vp} ${f.page}：${f.detail}「${f.text}」`);
    }
    process.exit(1);
  }
}
