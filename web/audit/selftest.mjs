// 巡检自己的自检（docs/web-audit.md）：在一个场景里故意造坏例子（临时改样式、塞元素、报错），
// 确认每一类检查都报得出来；再确认没造坏的时候同一处不报（不是什么都报）。
//
//   node audit/selftest.mjs
//
// 每一类打印“通过 / 没报出来”，有一类没报出来就以 1 退出。
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';

const { chromium } = createRequire(import.meta.url)('playwright');
const here = dirname(fileURLToPath(import.meta.url));
const web = resolve(here, '..');
const PROBE = readFileSync(join(here, 'probe.js'), 'utf8');
const STILL = '*, *::before, *::after { animation: none !important; transition: none !important; }';

const server = await createServer({ root: web, logLevel: 'error', server: { host: '127.0.0.1', port: 5181, strictPort: false } });
await server.listen();
const base = server.resolvedUrls.local[0];
const browser = await chromium.launch();
const results = [];
const expect = (name, ok, info = '') => {
  results.push(ok);
  console.log(`${ok ? '通过' : '没报出来'}  ${name}${info ? '　' + info : ''}`);
};

async function page(scene = 'world_start', viewport = { width: 400, height: 800 }) {
  const ctx = await browser.newContext({ viewport, deviceScaleFactor: 1 });
  await ctx.route(/^https?:\/\/fonts\.g(oogleapis|static)\.com\//, (r) => r.fulfill({ status: 200, contentType: 'text/css', body: '' }));
  await ctx.addInitScript(PROBE);
  const p = await ctx.newPage();
  await p.clock.setFixedTime(new Date('2026-12-01T12:00:00Z'));
  const errors = [];
  p.on('pageerror', (e) => errors.push(String(e.message)));
  p.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  await p.goto(`${base}?scene=${scene}`);
  await p.waitForSelector('.app');
  await p.addStyleTag({ content: STILL });
  await p.waitForTimeout(800);
  return { ctx, p, errors };
}
const scan = async (p, terms = false) => {
  const shot = 'data:image/png;base64,' + (await p.screenshot()).toString('base64');
  return (await p.evaluate((o) => window.__audit.scan(o), { shot, terms })).findings;
};
// 总部旁边一格的标签：标签是“列字母 + 行号”，往右 dx 列、往下 dy 行。
const near = async (p, tile, dx, dy) => {
  const label = await p.locator(`svg.board [data-tile="${tile}"]`).first().getAttribute('data-label');
  const [, col, row] = label.match(/^([A-Z]+)(\d+)$/);
  return String.fromCharCode(col.charCodeAt(0) + dx) + (Number(row) + dy);
};
const has = (fs, check, pred) => fs.some((f) => f.check === check && pred(f));

try {
  const { ctx, p, errors } = await page();
  // 4 棋盘：每格点得中自己；前排立像的实像素点中前排（issue 3：点后排一格选中了前排那格）
  const board = await p.evaluate(async () => {
    const A = window.__audit;
    const out = {};
    const sc = document.querySelector('.board-scroll');
    for (const t0 of A.tiles()) {
      const [l, tp] = [sc.scrollLeft, sc.scrollTop];
      const t = A.tiles(false, t0.i)[0];
      if (!t?.free) continue;
      document.elementFromPoint(t.x, t.y).dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: t.x, clientY: t.y, view: window }));
      await new Promise((r) => setTimeout(r, 0));
      const got = A.selected();
      out[t.label] = got === null ? null : document.querySelector(`g[data-tile="${got}"]`)?.dataset.label;
      if (got !== null) {
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
        await new Promise((r) => setTimeout(r, 20));
      }
      [sc.scrollLeft, sc.scrollTop] = [l, tp];
    }
    return out;
  });
  const right = Object.entries(board).filter(([a, b]) => a === b).length;
  const all = Object.keys(board).length;
  // 前排立像真画了像素的地方点中它自己（按像素判定，不是一刀切的框）
  const front = await p.evaluate(async () => {
    const A = window.__audit;
    const j8 = A.tiles().find((x) => document.querySelector(`g[data-piece="${x.i}"] image`));
    const g = document.querySelector(`g[data-piece="${j8.i}"]`);
    const im = [...g.querySelectorAll('image')].pop();
    if (!im) return null;
    const r = im.getBoundingClientRect();
    for (let y = r.top + 2; y < r.top + r.height * 0.5; y += 2) {
      const x = r.left + r.width / 2;
      if (!(await A.pieceCovers(j8.i, x, y))) continue;
      document.elementFromPoint(x, y).dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: x, clientY: y, view: window }));
      await new Promise((r) => setTimeout(r, 0));
      const got = A.selected();
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      await new Promise((r) => setTimeout(r, 20));
      return got === j8.i;
    }
    return null;
  });
  // 坏例子：一格地面中心上压一块看不见的点击框，点了选中另一格（issue 3 那样）
  const [badAt, badTo] = await p.evaluate(() => {
    const free = window.__audit.tiles().filter((x) => x.free);
    return [free[0].label, free[1].label];
  });
  const bad = await p.evaluate(async ([at, to]) => {
    const A = window.__audit;
    const t = A.tiles().find((x) => x.label === at);
    const j8 = A.tiles().find((x) => x.label === to);
    const a = document.createElement('div');
    Object.assign(a.style, { position: 'fixed', left: `${t.x - 10}px`, top: `${t.y - 10}px`, width: '20px', height: '20px', zIndex: 999 });
    a.onclick = () => window.__idle.open({ kind: 'tile', tile: j8.i });
    document.body.appendChild(a);
    document.elementFromPoint(t.x, t.y).dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: t.x, clientY: t.y, view: window }));
    await new Promise((r) => setTimeout(r, 0));
    const got = A.selected();
    a.remove();
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await new Promise((r) => setTimeout(r, 20));
    return got === j8.i;
  }, [badAt, badTo]);
  expect(`4 棋盘：隐形点击框让点 ${badAt} 选中 ${badTo}`, bad && board[badAt] === badAt && right === all && front === true, `没造坏时 ${right}/${all} 格点中自己，前排立像的实像素点中前排：${front}`);

  const clean = await scan(p, true);

  // 4(b) 棋盘：任何棋子的底座不越出本格菱形（塞一块越出菱形的底座就报 footprint，平时 0 处）
  await p.evaluate(() => {
    const tg = document.querySelector('svg.board g[data-tile]');
    const pg = document.querySelector(`svg.board g[data-piece="${tg.dataset.tile}"]`);
    const [cx, cy] = tg.dataset.seat.split(',').map(Number);
    const r = document.createElementNS('http://www.w3.org/2000/svg', 'rect');
    r.id = 'audit-bad-foot';
    r.setAttribute('x', String(cx - 22));
    r.setAttribute('y', String(cy));
    r.setAttribute('width', '44');
    r.setAttribute('height', '10');
    r.setAttribute('fill', '#000');
    pg.appendChild(r);
  });
  let fs = await scan(p);
  expect('4 棋盘：棋子底座越出本格菱形', has(fs, 'board', (f) => f.kind === 'footprint') && !has(clean, 'board', (f) => f.kind === 'footprint'));
  await p.evaluate(() => document.getElementById('audit-bad-foot')?.remove());
  const mobileNotice = await p.evaluate(async () => {
    const { notify, clearNotices } = await import('/src/ui/layers.ts');
    const controls = document.querySelector('.map-zoom').getBoundingClientRect();
    const spacer = document.createElement('div');
    Object.assign(spacer.style, { position: 'fixed', top: `${controls.bottom + 6}px`, height: '1px' });
    document.querySelector('.dock-play').appendChild(spacer);
    notify({ kind: 'toast', text: '巡检提示条', icon: 'check', tone: 'ok' });
    try {
      const toast = () => document.querySelector('.notice-area > .toast').getBoundingClientRect();
      const settle = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      await settle();
      const raised = toast();
      spacer.remove();
      window.dispatchEvent(new Event('resize'));
      await settle();
      const resting = toast();
      return raised.top < controls.bottom && raised.bottom > controls.top && raised.right < controls.left
        && resting.top > controls.bottom && resting.right > controls.left;
    } finally {
      spacer.remove();
      clearNotices();
    }
  });
  expect('2 手机提示条只在与地图控件同高时横向让开', mobileNotice);

  // 1 看得清：底部导航键的字改成和键面差不多的浅色
  const st1 = await p.addStyleTag({ content: '.navkeys .nav-key .nav-name { color: #e8e0cc !important; }' });
  fs = await scan(p);
  expect('1 看得清：导航键的字改成浅色', has(fs, 'contrast', (f) => f.where.includes('nav-name')) && !has(clean, 'contrast', (f) => f.where.includes('nav-name')));
  await st1.evaluate((e) => e.remove());
  // 1(b) 表面登记：一块没登记成纸的浅底卡片（issue 2 的开局卡那样），里面的字用墨色变量
  await p.evaluate(() => {
    const a = document.createElement('div');
    a.id = 'audit-bad-s';
    Object.assign(a.style, { position: 'fixed', left: '20px', top: '120px', padding: '8px', background: '#e5d8bc', zIndex: 999 });
    a.innerHTML = '<span style="color: var(--ink)">巡检自检浅底</span>';
    document.body.appendChild(a);
  });
  fs = await scan(p);
  expect('1 看得清：浅底没登记成纸', has(fs, 'contrast', (f) => f.kind === 'surface' && f.where.includes('div')) && !has(clean, 'contrast', (f) => f.kind === 'surface'));
  await p.evaluate(() => document.getElementById('audit-bad-s').remove());

  const inlineLooks = await p.evaluate(() => {
    const looks = ['ref-chip', 'tile-chip', 'tag', 'rx-chip', 'rx-chip unseen second', 'ref-chip doc-chip', 'ref-chip bad'];
    const box = document.createElement('div');
    box.id = 'audit-inline-contrast';
    box.className = 'card flat';
    Object.assign(box.style, { position: 'fixed', left: '20px', top: '120px', width: '250px', padding: '8px', zIndex: 999 });
    box.innerHTML = looks.map((look) => `<span class="prose-ref"><span class="chip ${look}"><span class="chip-name">巡检正文牌</span></span></span>`).join(' ')
      + ' <span class="chip rx-chip unseen"><span class="chip-name">巡检结构牌</span></span>';
    document.body.appendChild(box);
    const chips = [...box.querySelectorAll('.prose-ref > .chip')];
    const fill = getComputedStyle(chips[0]).backgroundColor;
    return {
      sharedPalette: chips.every((el) => getComputedStyle(el).color === getComputedStyle(box).color && getComputedStyle(el).backgroundColor === fill),
      structuredInk: getComputedStyle(box.lastElementChild).color,
    };
  });
  const goodInline = await scan(p);
  const stInline = await p.addStyleTag({ content: '#audit-inline-contrast .prose-ref > .unseen { color: #a89c86; }' });
  const badInline = await scan(p);
  const inlineFinding = (f) => f.text === '巡检正文牌';
  expect('1 正文牌各变体用正文墨色，浅底浅字会被报出', inlineLooks.sharedPalette && inlineLooks.structuredInk === 'rgb(168, 156, 134)'
    && !has(goodInline, 'contrast', inlineFinding)
    && has(badInline, 'contrast', (f) => inlineFinding(f) && f.where.includes('unseen') && f.ratio < 3));
  await stInline.evaluate((e) => e.remove());
  await p.locator('#audit-inline-contrast').evaluate((e) => e.remove());

  // 2 点得到：一条不透明的横条盖在导航键上（点不到），一条点得穿的盖在上面（看不见）
  await p.evaluate(() => {
    const k = document.querySelector('.navkeys .nav-key').getBoundingClientRect();
    const a = document.createElement('div');
    a.id = 'audit-bad-a';
    Object.assign(a.style, { position: 'fixed', left: '0', width: '100vw', top: `${k.top}px`, height: `${k.height}px`, background: '#333', zIndex: 999 });
    document.body.appendChild(a);
  });
  fs = await scan(p);
  expect('2 点得到：不透明横条盖住导航键', has(fs, 'click', (f) => f.kind === 'blocked' && f.where.includes('nav-key')));
  await p.evaluate(() => {
    const a = document.getElementById('audit-bad-a');
    a.style.pointerEvents = 'none';
  });
  fs = await scan(p);
  expect('2 点得到：点得穿的横条盖住导航键（看不见）', has(fs, 'click', (f) => f.kind === 'covered' && f.where.includes('nav-key')));
  await p.evaluate(() => document.getElementById('audit-bad-a').remove());

  // 3 没被裁：导航键压成 8 像素高、溢出藏起来
  const st3 = await p.addStyleTag({ content: '.navkeys .nav-key { height: 8px !important; min-height: 0 !important; overflow: hidden !important; }' });
  fs = await scan(p);
  expect('3 没被裁：导航键压扁、溢出藏起来', has(fs, 'clip', (f) => f.kind === 'cut' && f.by.includes('nav-key')) && !has(clean, 'clip', (f) => f.by?.includes('nav-key')));
  await st3.evaluate((e) => e.remove());
  const st3b = await p.addStyleTag({ content: '.app { min-width: 2400px !important; }' });
  fs = await scan(p);
  expect('3 没被裁：页面能横向滚动', has(fs, 'clip', (f) => f.kind === 'page-x'));
  await st3b.evaluate((e) => e.remove());

  // 5 层级：词条卡（模态）开着时，一条标成常驻栏的横条压在它上面；再在遮罩下面放一份卡的内容
  // （从地块面板里点开一张词条卡）
  const own = await p.evaluate(() => window.__idle.view().tiles.find((x) => x.owned && (x.usage_ref || x.usage_state === 'housing')).i);
  await p.evaluate((i) => window.__idle.open({ kind: 'tile', tile: i }), own);
  await p.waitForTimeout(100);
  await p.click('.bar-plus');
  await p.waitForTimeout(100);
  const t = await p.evaluate(() => window.__audit.termTargets().find((x) => (x.open || 'card') === 'card'));
  await p.mouse.click(t.x, t.y);
  await p.waitForTimeout(100);
  const modal = await scan(p);
  await p.evaluate(() => {
    const c = document.querySelector('.term-card').getBoundingClientRect();
    const a = document.createElement('div');
    a.dataset.layer = 'bar';
    a.textContent = '巡检自检';
    Object.assign(a.style, { position: 'fixed', left: `${c.left}px`, width: `${c.width}px`, top: `${c.top + 10}px`, height: '30px', background: '#222', color: '#fff', zIndex: 9999 });
    a.id = 'audit-bad-b';
    document.body.appendChild(a);
  });
  fs = await scan(p);
  expect('5 层级：常驻栏压在模态框上', has(fs, 'layer', (f) => f.kind === 'over-modal' || f.kind === 'order') && !has(modal, 'layer', () => true));
  await p.evaluate(() => {
    document.getElementById('audit-bad-b').remove();
    const copy = document.querySelector('.term-card').cloneNode(true);
    copy.id = 'audit-bad-c';
    Object.assign(copy.style, { position: 'fixed', left: '0', top: '0', zIndex: 1 });
    document.querySelector('.stage').appendChild(copy);
  });
  fs = await scan(p);
  expect('5 层级：遮罩下面又有一份同样的内容（重影）', has(fs, 'layer', (f) => f.kind === 'ghost'));
  await p.evaluate(() => document.getElementById('audit-bad-c').remove());
  for (let k = 0; k < 3; k++) {
    await p.keyboard.press('Escape');
    await p.waitForTimeout(80);
  }

  // 6 不报错：页面里报一条错、抛一个没接住的异常
  const before = errors.length;
  await p.evaluate(() => {
    console.error('巡检自检：故意报的错');
    setTimeout(() => {
      throw new Error('巡检自检：故意抛的异常');
    });
  });
  await p.waitForTimeout(100);
  expect('6 不报错：控制台错误和未接住的异常', errors.length - before === 2 && before === 0, `场景本身 ${before} 条`);

  // 7 弹层的规矩：地块面板、库存弹层（走浮层栈）按 Escape 关得掉；一个不走浮层栈的弹层
  // （issue 4 那样自己挂一层透明底、不听 Escape）报得出来
  const tile = await p.evaluate(() => window.__idle.view().tiles.find((x) => x.owned && (x.usage_ref || x.usage_state === 'housing')).i);
  await p.evaluate((i) => window.__idle.open({ kind: 'tile', tile: i }), tile);
  await p.waitForTimeout(100);
  await p.click('.bar-plus');
  await p.waitForTimeout(100);
  await p.keyboard.press('Escape');
  await p.waitForTimeout(100);
  const panelGone = !(await p.$('.more-sheet'));
  await p.click('.res-pill');
  await p.waitForTimeout(100);
  await p.keyboard.press('Escape');
  await p.waitForTimeout(100);
  const resGone = !(await p.$('.res-pop'));
  await p.evaluate(() => {
    const scrim = document.createElement('div');
    scrim.id = 'audit-bad-e';
    Object.assign(scrim.style, { position: 'fixed', inset: '0', zIndex: 999 });
    const pop = document.createElement('div');
    pop.dataset.layer = 'popover';
    pop.textContent = '巡检自检弹层';
    Object.assign(pop.style, { position: 'fixed', left: '20px', top: '80px', background: '#eee', color: '#000', padding: '8px', zIndex: 1000 });
    scrim.appendChild(pop);
    document.body.appendChild(scrim);
  });
  await p.keyboard.press('Escape');
  await p.waitForTimeout(100);
  const badStays = !!(await p.$('#audit-bad-e [data-layer=popover]'));
  const key = await p.locator('.navkeys .nav-key').nth(1).boundingBox();
  await p.mouse.click(key.x + key.width / 2, key.y + key.height / 2);
  await p.waitForTimeout(100);
  const swallowed = (await p.locator('.navkeys .nav-key').nth(1).getAttribute('aria-selected')) !== 'true';
  expect('7 弹层的规矩：不走浮层栈的弹层不听 Escape、吞掉导航键的点击', badStays && swallowed && resGone && panelGone, '地块面板、库存弹层按 Escape 关得掉');
  await p.evaluate(() => document.getElementById('audit-bad-e')?.remove());

  // 8 同一概念同一元件：塞一个裸写的标签名，一个标了词条却点不开的元件
  await p.waitForTimeout(100);
  const tagName = await p.evaluate(() => window.__idle.game.glossary().terms.find((x) => x.kind === 'tag').name);
  await p.evaluate((name) => {
    const a = document.createElement('div');
    a.id = 'audit-bad-d';
    Object.assign(a.style, { position: 'fixed', left: '120px', top: '200px', zIndex: 999, background: '#000', color: '#fff', padding: '4px' });
    a.innerHTML = `${name}<span data-term="tag.audit" role="button" style="margin-left:8px">点不开</span>`;
    document.body.appendChild(a);
  }, tagName);
  fs = await scan(p, true);
  // 和 run.mjs 一样的判断：点了以后有没有词条卡。真的元件点得开（对照），塞进去的点不开。
  const opens = async (sel) =>
    p.evaluate(async (s) => {
      document.querySelector(s).click();
      await new Promise((r) => setTimeout(r, 50));
      const on = !!document.querySelector('.term-card');
      document.querySelector('.term-veil')?.click();
      await new Promise((r) => setTimeout(r, 50));
      return on;
    }, sel);
  const real = await opens('[data-term][data-open="card"]:not(#audit-bad-d *)');
  const dead = real && !(await opens('#audit-bad-d [data-term]'));
  expect('8 同一概念同一元件：裸写的标签名', has(fs, 'term', (f) => f.kind === 'bare' && f.name === tagName));
  expect('8 同一概念同一元件：点不开的词条元件', dead);
  await p.evaluate(() => document.getElementById('audit-bad-d')?.remove());

  // 8(b) 坐标引用点了以后那一格飞进视口：先把地图放大再拖到左上角让东边敌格离开视口，点真坐标元件会飞回来，点假元件仍在视口外
  const foeTile = await p.evaluate(() => window.__idle.view().tiles.find((x) => !x.owned && x.revealed && x.terrain === 'city')?.i ?? 0);
  await p.evaluate((i) => window.__idle.open({ kind: 'tile', tile: i }), foeTile);
  await p.waitForTimeout(80);
  await p.locator('.map-zoom button').first().click();
  await p.locator('.map-zoom button').first().click();
  await p.waitForTimeout(60);
  const flyOk = await p.evaluate(async (i) => {
    const sc = document.querySelector('.board-scroll');
    sc.scrollLeft = 0;
    sc.scrollTop = 0;
    await new Promise((r) => setTimeout(r, 40));
    const wasOut = !window.__audit.tileInSight(i);
    // 塞一个只改选中却不飞镜头的假坐标元件：点了仍在视口外
    const fake = document.createElement('button');
    fake.dataset.term = `tile.${i}`;
    fake.dataset.open = 'fly';
    fake.textContent = '假坐标';
    document.body.appendChild(fake);
    fake.click();
    await new Promise((r) => setTimeout(r, 40));
    const fakeStillOut = !window.__audit.tileInSight(i);
    fake.remove();
    // 点底栏上的真坐标元件：镜头飞过去，格子进视口
    const realChip = document.querySelector(`.actionbar [data-term="tile.${i}"][data-open="fly"]`);
    realChip?.click();
    await new Promise((r) => setTimeout(r, 80));
    const nowIn = window.__audit.tileInSight(i);
    return { ok: wasOut && fakeStillOut && nowIn, wasOut, fakeStillOut, nowIn };
  }, foeTile);
  expect('8 同一概念同一元件：坐标元件点了飞进视口', flyOk.ok, `${JSON.stringify(flyOk)}`);

  // 9 主操作在首屏：地块面板里挑一样建筑，底栏红键变成“建造”且不报；坏例子是面板底下要滚动才看得到的主操作
  const plot = await p.evaluate(() => window.__idle.view().tiles.find((x) => x.owned && x.terrain === 'city')?.i ?? null);
  await p.evaluate((i) => window.__idle.open({ kind: 'tile', tile: i }), plot);
  await p.waitForTimeout(100);
  await p.click('.bar-plus');
  await p.waitForTimeout(100);
  await p.locator('.more-sheet .list > button.list-item').first().click({ position: { x: 14, y: 14 } });
  await p.waitForTimeout(100);
  const label = await p.evaluate(() => document.querySelector('.bar-go[data-primary]')?.textContent ?? '');
  const okScan = await scan(p);
  await p.evaluate(() => {
    const box = document.createElement('div');
    box.id = 'audit-bad-f';
    Object.assign(box.style, { position: 'fixed', left: '20px', top: '100px', width: '200px', height: '120px', overflow: 'auto', background: '#e5d8bc', zIndex: 999 });
    box.innerHTML = '<div style="height: 400px"></div><button data-primary style="height: 40px">巡检自检主操作</button>';
    document.body.appendChild(box);
  });
  fs = await scan(p);
  expect('9 主操作在首屏：要滚动才看得到的主操作', has(fs, 'primary', (f) => f.text.includes('巡检自检')) && !has(okScan, 'primary', () => true) && label.length > 0, `挑了建筑后红键是「${label}」`);
  await p.evaluate(() => {
    const row = document.createElement('span');
    row.className = 'row cost';
    row.innerHTML = '<span class="chip ref-chip" style="height: 31px">巡检测高</span><span class="chip ref-chip compact" style="transform: translateY(3px)">巡检测中线</span>';
    document.body.appendChild(row);
    const prose = document.createElement('p');
    prose.innerHTML = '（<span class="prose-ref" data-before data-after><span class="chip ref-chip">巡检测括号太远</span></span>）。<span class="prose-ref"><span class="chip ref-chip">巡检测句号太近</span></span>。（<span class="prose-ref" data-before="punctuation" data-after="punctuation"><span class="chip ref-chip">巡检测正常间距</span></span>）。';
    document.body.appendChild(prose);
    for (const broken of [true, false]) {
      const lines = document.createElement('p');
      lines.textContent = broken ? '巡检测行距不足' : '巡检测正常行距';
      const style = broken ? ' style="padding-block:0"' : '';
      const chip = `<span class="prose-ref"${style}><span class="chip ref-chip">牌</span></span>`;
      lines.insertAdjacentHTML('beforeend', `${chip}<br>${chip}`);
      document.body.appendChild(lines);
      const tags = document.createElement('div');
      tags.className = 'row wrap tag-io';
      tags.style.width = '48px';
      if (broken) tags.style.rowGap = '4px';
      tags.innerHTML = `<span class="tiny"${broken ? ' style="font-size:11px"' : ''}>${broken ? '字号小' : '字号对'}</span><span class="chip ref-chip">${broken ? '距不足' : '距离对'}</span><span class="chip ref-chip">标签牌</span>`;
      document.body.appendChild(tags);
    }
    const mismatched = document.createElement('p');
    mismatched.innerHTML = '<span class="prose-ref"><span class="chip ref-chip" style="font-size:9px">正文牌字号错</span></span>';
    document.body.appendChild(mismatched);
  });
  fs = await scan(p);
  expect('10 牌高和盒子中线', !has(okScan, 'chip-spec', () => true)
    && has(fs, 'chip-spec', (f) => f.kind === 'height' && f.text === '巡检测高')
    && has(fs, 'chip-spec', (f) => f.kind === 'center' && f.text.includes('巡检测中线')));
  expect('10 正文牌与括号和标点相隔 2px', fs.filter((f) => f.check === 'chip-spec' && f.kind === 'punctuation' && f.text === '巡检测括号太远').length === 2
    && has(fs, 'chip-spec', (f) => f.kind === 'punctuation' && f.text === '巡检测句号太近')
    && !has(fs, 'chip-spec', (f) => f.kind === 'punctuation' && f.text === '巡检测正常间距'));
  expect('10 相邻正文行的牌留出 8px', has(fs, 'chip-spec', (f) => f.kind === 'line-gap' && f.text.includes('巡检测行距不足'))
    && !has(fs, 'chip-spec', (f) => f.kind === 'line-gap' && f.text.includes('巡检测正常行距')));
  expect('10 结构化行换行时的牌留出 8px', has(fs, 'chip-spec', (f) => f.kind === 'line-gap' && f.text.includes('距不足'))
    && !has(fs, 'chip-spec', (f) => f.kind === 'line-gap' && f.text.includes('距离对')));
  expect('10 牌与说明词字号一致', has(fs, 'chip-spec', (f) => f.kind === 'font-size' && f.text === '正文牌字号错')
    && has(fs, 'chip-spec', (f) => f.kind === 'font-size' && f.text === '字号小')
    && !has(fs, 'chip-spec', (f) => f.kind === 'font-size' && f.text === '字号对'));

  await p.evaluate(() => document.getElementById('audit-bad-f')?.remove());

  // 11 缩小时格子头顶只标“事”：在大领地场景缩到最小档，点 .matter-pin 打开 .matter-pop，按 Escape 收起；点待办条的地图键也能打开
  await p.goto(`${base}?scene=workshop_stock`);
  await p.waitForSelector('svg.board g[data-tile]');
  await p.addStyleTag({ content: STILL });
  await p.waitForTimeout(200);
  for (let k = 0; k < 4; k++) {
    const outBtn = p.locator('.map-zoom button').nth(1);
    if (await outBtn.isDisabled()) break;
    await outBtn.click();
  }
  await p.waitForTimeout(80);
  const matterOk = await p.evaluate(async () => {
    const A = window.__audit;
    const pin = document.querySelector('.matter-pin');
    if (!pin) return { ok: false, why: 'no-pin' };
    pin.click();
    await A.tick();
    await A.tick();
    const popOpen = !!document.querySelector('.matter-pop');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await A.tick();
    await A.tick();
    const popClosed = !document.querySelector('.matter-pop');
    const mapBtn = document.querySelector('.todo-pin');
    let fromTodo = false;
    if (mapBtn) {
      mapBtn.click();
      await A.tick();
      await A.tick();
      fromTodo = !!document.querySelector('.matter-pop');
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      await A.tick();
      await A.tick();
    }
    return { ok: popOpen && popClosed && fromTodo, popOpen, popClosed, fromTodo };
  });
  expect('11 缩小时头顶“事”图标：点开详情弹层、按 Escape 关、待办条可跳回', matterOk.ok, `${JSON.stringify(matterOk)}`);
  await ctx.close();

  const codex = await page('workshop_stock');
  await codex.p.locator('.nav-key').filter({ has: codex.p.getByText('总部', { exact: true }) }).click();
  await codex.p.getByRole('tab', { name: /^研究/ }).click();
  const pict = codex.p.locator('#codex-panel .rx-icon[src*="react-lock-on"]').first();
  await pict.waitFor({ state: 'attached', timeout: 5000 });
  const loaded = await pict.evaluate(async (img) => {
    await img.decode();
    return img.naturalWidth === 16 && img.naturalHeight === 16;
  });
  const hidden = codex.p.locator('#codex-panel .rx-chip.unseen');
  expect('图鉴：已知反应显示 16 像素图标，未知反应不透露图标',
    loaded && (await hidden.count()) > 0 && (await hidden.locator('.rx-icon').count()) === 0);
  await codex.ctx.close();

  const portraits = await page();
  const foe = portraits.p.locator('svg.board image[href*="foe-"]').first();
  await foe.waitFor({ state: 'attached' });
  await portraits.p.locator('.nav-key').filter({ hasText: '队伍' }).click();
  const member = portraits.p.locator('.niche.filled').filter({ has: portraits.p.locator('.op-portrait') }).first();
  const bust = member.locator('.op-portrait');
  const size = (img) => img.evaluate(async (el) => {
    await el.decode();
    return el.naturalWidth === el.naturalHeight ? el.naturalWidth : 0;
  });
  const small = await size(bust);
  await member.locator('button.niche-name').click();
  const large = await size(portraits.p.locator('.op-hero-art .op-portrait'));
  expect('编队和队员页用原生尺寸胸像', small === 48 && large === 96 && (await foe.getAttribute('width')) === '24');
  await portraits.ctx.close();

  const seals = await page('workshop_stock');
  const lensKey = seals.p.locator('.lens-key');
  await lensKey.click();
  const hq = seals.p.locator('svg.board [data-seal="tok-hq"]');
  await hq.waitFor({ state: 'attached' });
  const bed = (tile) => tile.evaluate(async (g) => {
    const [cx, cy] = g.dataset.seat.split(',').map(Number);
    const sprite = g.firstElementChild;
    const img = new Image();
    img.src = sprite.getAttribute('href');
    await img.decode();
    return img.naturalWidth === 74 && img.naturalHeight === 60
      && sprite.width.baseVal.value === 74 && sprite.height.baseVal.value === 60
      && sprite.x.baseVal.value === cx - 37 && sprite.y.baseVal.value === cy - 31;
  });
  const hqTile = await hq.getAttribute('data-tile');
  const aligned = await bed(hq) && await bed(seals.p.locator('svg.board [data-seal="tok-work"]').first());
  const sunk = await seals.p.locator(`[data-piece="${hqTile}"] image[href*="tile-hq"]`).count() === 0;
  const legend = seals.p.locator('.board-legend image[href*="tok-work"]');
  await lensKey.click();
  const standing = await seals.p.locator(`[data-piece="${hqTile}"] image[href*="tile-hq"]`).count() === 1;
  expect('街区镜头：总部、工坊都按原尺寸贴合地格，关闭后总部复原',
    aligned && sunk && standing && await hq.count() === 0);
  await lensKey.click();
  expect('街区镜头的图例使用底座图', await legend.count() === 1);
  await seals.p.locator('.map-zoom button').first().click();
  const clickSealPixel = async (p, seal, x, y) => {
    const point = await seal.locator('image').first().evaluate((sprite, [x, y]) => {
      const p = new DOMPoint(sprite.x.baseVal.value + x, sprite.y.baseVal.value + y)
        .matrixTransform(sprite.ownerSVGElement.getScreenCTM());
      return { x: p.x, y: p.y };
    }, [x, y]);
    await p.mouse.click(point.x, point.y);
    return p.locator('svg.board').getAttribute('data-selected');
  };
  const corner = await clickSealPixel(seals.p, hq, 8.5, 27.5);
  const transparent = await clickSealPixel(seals.p, hq, 5.5, 27.5);
  const adjacent = await seals.p.locator(`svg.board [data-tile][data-label="${await near(seals.p, hqTile, -1, -1)}"]`).getAttribute('data-tile');
  expect('棋盘判点：总部底座露出菱形的边角归总部，透明像素仍归邻格',
    corner === hqTile && transparent === adjacent, JSON.stringify({ corner, hqTile, transparent, adjacent }));
  await seals.ctx.close();

  const overlap = await page('workshop_stock');
  await overlap.p.locator('.lens-key').click();
  const coveredHq = overlap.p.locator('svg.board [data-seal="tok-hq"]');
  await coveredHq.waitFor({ state: 'attached' });
  await overlap.p.locator('.map-zoom button').first().click();
  const face = await clickSealPixel(overlap.p, coveredHq, 21.5, 54.5);
  const foreground = await overlap.p.locator(`svg.board [data-tile][data-label="${await near(overlap.p, await coveredHq.getAttribute('data-tile'), 1, 0)}"]`).getAttribute('data-tile');
  expect('棋盘判点：前景的石地轮廓优先于被遮挡的底座',
    face === foreground, JSON.stringify({ face, foreground }));
  await overlap.ctx.close();
} finally {
  await browser.close();
  await server.close();
}
const bad = results.filter((x) => !x).length;
console.log(bad ? `自检：${bad} 项没报出来` : `自检：${results.length} 项全部报得出来`);
process.exit(bad ? 1 : 0);
