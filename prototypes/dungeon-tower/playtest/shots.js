// 第二版截图：桌面 1280×800 和手机 390×844，各截开局、开卡包、右栏、地区页。node playtest/shots.js [输出目录]，先 python3 web/build.py
const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
  const out = process.argv[2] || '/tmp/tower-shots';
  require('fs').mkdirSync(out, { recursive: true });
  for (const [name, vp] of [['desk', { width: 1280, height: 800 }], ['phone', { width: 390, height: 844 }]]) {
    const p = await b.newPage({ viewport: vp, hasTouch: name === 'phone' });
    const errs = [];
    p.on('pageerror', e => errs.push(e.message)); p.on('console', m => { if (m.type() === 'error') errs.push(m.text()); });
    await p.goto(process.env.TOWER_URL || 'file://' + require('path').resolve(__dirname, '../dist/index.html'));
    await p.locator('#mbox [data-close]').click();
    await p.evaluate(() => window.__speed(10));
    await p.waitForTimeout(9000);
    await p.evaluate(() => window.__speed(1));
    await p.waitForTimeout(800);
    await p.screenshot({ path: `${out}/${name}-1.png` });
    // 开卡包
    const hasPack = await p.evaluate(() => window.__T.state.packs.length);
    if (hasPack) { await p.click('#pack-chip'); await p.waitForTimeout(1500); await p.screenshot({ path: `${out}/${name}-pack.png` }); await p.click('#take-all'); }
    if (name === 'phone') await p.evaluate(() => window.__drawer('half'));
    await p.waitForTimeout(400);
    await p.screenshot({ path: `${out}/${name}-2.png` });
    await p.click('[data-w="region"]'); await p.locator('select[data-hunt]').waitFor();
    await p.screenshot({ path: `${out}/${name}-region.png` });
    if (errs.length) throw new Error(errs.join('\n'));
    console.log(name, 'errors:', errs.slice(0, 5), 'state', await p.evaluate(() => { const s = window.__T.state; return { t: Math.round(s.time), magic: Math.round(s.magic), stop: s.partiesStopped, packs: s.packsGot }; }));
  }
  await b.close();
})();
