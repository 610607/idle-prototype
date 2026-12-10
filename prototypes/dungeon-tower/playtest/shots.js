const { chromium } = require('playwright');
(async () => {
  const b = await chromium.launch();
  for (const [w,h,tag] of [[1280,800,'d'],[390,844,'p']]) {
    const p = await b.newPage({ viewport:{width:w,height:h} });
    const errs=[]; p.on('pageerror',e=>errs.push(e.message)); p.on('console',m=>{if(m.type()==='error')errs.push(m.text())});
    await p.goto('file://'+require('path').join(__dirname,'../dist/index.html'));
    await p.waitForTimeout(500);
    await p.evaluate(()=>{ const s=document.querySelector('#spd button[data-s="4"]'); s.click(); });
    await p.waitForTimeout(4000);
    await p.screenshot({path:require('path').join(process.argv[2]||'/tmp',`tower_${tag}_1.png`)});
    // drag a hand card to map center
    const card = await p.$('.scard');
    const cv = await p.$('#cv'); const cb = await cv.boundingBox();
    if (card) { const bb = await card.boundingBox();
      await p.mouse.move(bb.x+30,bb.y+30); await p.mouse.down(); await p.mouse.move(bb.x+60,bb.y-40,{steps:4});
      await p.mouse.move(cb.x+cb.width*0.55, cb.y+cb.height*0.35,{steps:8}); await p.waitForTimeout(150);
      await p.screenshot({path:require('path').join(process.argv[2]||'/tmp',`tower_${tag}_drag.png`)}); await p.mouse.up(); }
    await p.waitForTimeout(600);
    const st = await p.evaluate(()=>({casts:__T.state.casts, mana:__T.state.mana, hand:__T.state.hand.length, spell:__T.state.floors[0].spell, traps:__T.state.traps.length}));
    console.log(tag, JSON.stringify(st));
    // phone: open drawer
    if (tag==='p') { await p.evaluate(()=>__drawer('half')); await p.waitForTimeout(300); }
    // drag storage trap to map
    const tr = await p.$('#trap-tab .trap');
    if (tr) { const bb = await tr.boundingBox();
      await p.mouse.move(bb.x+20,bb.y+20); await p.mouse.down(); await p.mouse.move(bb.x-30,bb.y-30,{steps:4});
      await p.mouse.move(cb.x+cb.width*0.4, cb.y+cb.height*0.45,{steps:8}); await p.waitForTimeout(150);
      await p.screenshot({path:require('path').join(process.argv[2]||'/tmp',`tower_${tag}_tdrag.png`)}); await p.mouse.up(); }
    await p.waitForTimeout(400);
    console.log(tag, 'slots', JSON.stringify(await p.evaluate(()=>__T.state.floors[0].slots)));
    await p.evaluate(()=>{__T.state.magic+=500;}); await p.waitForTimeout(400);
    await p.mouse.click(cb.x+cb.width*0.5, cb.y+cb.height*0.4); await p.waitForTimeout(300);
    await p.screenshot({path:require('path').join(process.argv[2]||'/tmp',`tower_${tag}_sheet.png`)});
    await p.keyboard.press('Escape');
    await p.click('#raid-go-btn'); await p.waitForTimeout(300);
    await p.screenshot({path:require('path').join(process.argv[2]||'/tmp',`tower_${tag}_raid.png`)});
    await p.keyboard.press('Escape');
    if (tag==='p') { await p.evaluate(()=>__drawer('half')); }
    await p.click('.tab[data-w="spell"]'); await p.waitForTimeout(200);
    await p.click('#spack'); await p.waitForTimeout(800);
    await p.screenshot({path:require('path').join(process.argv[2]||'/tmp',`tower_${tag}_offer.png`)});
    console.log(tag,'errs',errs.slice(0,5));
    await p.close();
  }
  await b.close();
})();
