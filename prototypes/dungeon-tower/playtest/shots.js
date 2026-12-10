// 第二版截图：桌面 1280×800 和手机 390×844，各截开局、开卡包、右栏、地区页。node playtest/shots.js [输出目录]，先 python3 web/build.py
const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch();
  const out = process.argv[2] || '/tmp/tower-shots';
  require('fs').mkdirSync(out, { recursive: true });
  for (const [name, vp] of [['desk', { width: 1280, height: 800 }], ['phone', { width: 390, height: 844 }]]) {
    const p = await b.newPage({ viewport: vp });
    const errs = [];
    p.on('pageerror', e => errs.push(e.message)); p.on('console', m => { if (m.type() === 'error') errs.push(m.text()); });
    await p.goto('file://' + require('path').resolve(__dirname, '../dist/index.html'));
    await p.waitForTimeout(1500);
    await p.evaluate(() => window.__speed(10));
    await p.waitForTimeout(9000);
    await p.evaluate(() => window.__speed(1));
    await p.waitForTimeout(800);
    await p.screenshot({ path: `${out}/${name}-1.png` });
    // 开卡包
    const hasPack = await p.evaluate(() => window.__T.state.packs.length);
    if (hasPack) { await p.click('#shelf .pack[data-open]'); await p.waitForTimeout(1500); await p.screenshot({ path: `${out}/${name}-pack.png` }); await p.click('#take-all'); }
    if (name === 'phone') await p.evaluate(() => window.__drawer('half'));
    await p.waitForTimeout(400);
    await p.screenshot({ path: `${out}/${name}-2.png` });
    await p.click('#region-btn'); await p.waitForTimeout(300);
    await p.screenshot({ path: `${out}/${name}-region.png` });
    await p.click('[data-close]');
    console.log(name, 'errors:', errs.slice(0, 5), 'state', await p.evaluate(() => { const s = window.__T.state; return { t: Math.round(s.time), magic: Math.round(s.magic), stop: s.partiesStopped, packs: s.packsGot }; }));
  }
  await b.close();
})();
