// Local single-file build. Run with node playtest/court.js [output directory].
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const {chromium} = require("playwright");
const output = process.argv[2] || "/tmp/court-play";
const html = fs.readFileSync(path.resolve(__dirname,"../dist/index.html"));
fs.mkdirSync(output, {recursive:true});

async function run(browser,width,height) {
  const phone = width < 760;
  const page = await browser.newPage({viewport:{width,height},isMobile:phone,hasTouch:phone});
  const errors = [];
  page.setDefaultTimeout(6000);
  page.on("pageerror",e=>errors.push(e.message.slice(0,120)));
  const url = "http://localhost:8243/court/";
  await page.route(url,r=>r.fulfill({contentType:"text/html",body:html}));
  const click = selector=>phone?page.tap(selector):page.click(selector);
  const shot = async key=>{
    await page.waitForTimeout(390);
    await page.screenshot({path:path.join(output,width+"-"+key+".png")});
    assert.deepEqual(errors,[]);
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
  };
  await page.goto(url);
  await click("#mbox [data-close]");
  await click('.target[data-huntset="village|item:spikes"]');
  await shot("formation");
  assert.equal(await page.locator('.milestone .xp-line').count(),4);
  assert.equal(await page.locator('#dk-grid').count(),0);
  await click('[data-dk=item]');
  await page.waitForSelector('#dk-grid .dk-none');
  assert.equal(await page.textContent('[data-dk=item] small'),"0");
  await click('[data-slot="item:0:0"]');
  await page.waitForSelector('.dk-bar [data-do=off]');
  await click('[data-dk=hunt]');
  await page.waitForSelector('#hunt-grid');
  assert.equal(await page.locator('.dk .cell.sel').count(),0);
  assert.equal(await page.locator('.dk [data-do=off]').count(),0);
  if (!phone) {
    const before=await page.evaluate(()=>__T.state.floors[0].items.slice());
    await page.dragAndDrop('[data-slot="item:0:0"]','#hunt-grid .target');
    await page.waitForTimeout(430);
    assert.deepEqual(await page.evaluate(()=>__T.state.floors[0].items),before);
  }
  assert.equal(await page.evaluate(()=>__T.huntInfo("village").key),"item:spikes");
  await click('[data-w=region]');
  await click('.target[aria-pressed=true]');
  await shot("region");
  assert.equal(await page.evaluate(()=>__T.huntInfo("village").key),"");
  await click('[data-w=team]');
  await click('[data-team="mob:skeleton"]');
  const portrait=page.locator('[data-team="mob:skeleton"] .art-icon');
  const model=page.locator('.team-pic .big .art-icon');
  for(const el of [portrait,model]) assert((await el.getAttribute("style")).includes("--atlas"));
  const source = el => el.evaluate(node => {
    const s = node.style;
    const scale = parseFloat(s.backgroundSize) / 1024;
    return [s.backgroundPositionX,s.backgroundPositionY].map(v=>Math.round(-parseFloat(v)/scale));
  });
  assert.notDeepEqual(await source(portrait),await source(model));
  await shot("skeleton");
  await click('[data-team="mob:moth"]');
  await shot("roster");
  const original=await page.evaluate(()=>{
    const g=__T,prev={mform:g.state.mform, mrec:g.state.mrec};
    g.state.mrec=Object.fromEntries(g.DATA.mobs.map(m=>[m.id,Object.fromEntries(m.forms.map(f=>[f.need.key,f.need.n]))]));
    g.state.mform=Object.fromEntries(g.DATA.mobs.map(m=>[m.id,m.forms.at(-1).id]));
    return prev;
  });
  await click('[data-team="mob:fox"]');
  await page.waitForSelector('.team-pic b:text("三尾狐仙")');
  const heads=page.locator('[data-team] .art-icon');
  assert.equal(new Set(await heads.evaluateAll(els=>els.map(el=>el.style.backgroundPosition))).size,11);
  assert.notDeepEqual(await source(page.locator('[data-team="mob:fox"] .art-icon')),await source(model));
  await shot("evolved");
  await page.evaluate(prev=>{__T.state.mform=prev.mform; __T.state.mrec=prev.mrec},original);
  await click('[data-w=rune]');
  await shot("tree");
  assert.equal(await page.locator(".tn[data-rune] .art-icon:not([style*=atlas])").count(),0);
  await click('[data-w=here]');
  await click("#pause");
  await page.evaluate(()=>{
    const g=__T,s=g.state;
    for(let i=0;i<4;i++)s.packs.push({region:"village",raid:false,tier:3,hunt:"item:spikes"});
    g.uninstall("item",s.floors[0].items[0]);
    g.uninstall("mob",s.floors[0].mobs[0]);
  });
  await click("#pack-chip");
  const best=page.locator("[data-gi][data-uid]:has(.c-tr.up)").first();
  await best.waitFor();
  const uid=Number(await best.getAttribute("data-uid")),kind=await best.getAttribute("data-k");
  assert.equal(await page.locator(".offer-panel.debut").count(),1);
  await best.click();
  assert.equal(await page.locator(".offer-panel.debut").count(),0);
  await shot("reward");
  assert.equal(await page.textContent(".live-tag"),"战斗已暂停");
  assert(await page.locator(".offer-panel").evaluate(el=>el.scrollWidth<=el.clientWidth));
  await click("#equip-drop");
  assert(await page.evaluate(([k,u])=>!!__T.placeOf(k,u),[kind,uid]));
  await page.evaluate(()=>{__T.state.magic=1e5});
  await click(".lt.dig");
  await page.waitForSelector('[data-slot="boss:1:0"]');
  const expected=await page.evaluate(()=>__T.deployCount());
  assert(expected>0);
  assert((await page.textContent('[data-td="deploy"]')).endsWith(" "+expected));
  await click('[data-td="deploy"]');
  await shot("second");
  await click('[data-dk=item]');
  await page.waitForSelector('#dk-grid [data-uid]');
  const reserve=page.locator('#dk-grid [data-uid]').first();
  await reserve.click();
  await page.waitForSelector('.dk[data-ready=item]');
  await click('[data-dk=mob]');
  await page.waitForSelector('[data-dk=mob][aria-pressed=true]');
  assert.equal(await page.locator('.dk .sel').count(),0);
  await click('[data-dk=hunt]');
  await click('[data-w=bag]');
  await shot("forge");
  await click("[data-w=here]");
  await page.evaluate(()=>{
    const g=__T,s=g.state;
    s.heatMax={village:10};s.stopsIn={village:40};
    if(!g.startRaid().ok)throw Error("raid");
  });
  // Resolve after entry, with no intervening paint. Final report must include the final hit.
  await page.evaluate(()=>{
    const g=__T;
    for(let i=0;i<50 && g.state.raid;i++){
      for(const v of g.state.visitors)if(v.isRaid && v.entered)v.hp=0;
      g.step(.1);
    }
  });
  await page.waitForSelector(".rl");
  await shot("report");
  assert.match(await page.locator(".rl tr").nth(1).textContent(),/→ 0%.*→ 0%/);
  await click("#mbox [data-close]");
  // Empty both lines for a loss. All raiders must figure in both rows.
  const n = await page.evaluate(()=>{
    const g=__T,s=g.state;
    s.raidCd.village=0;
    for (const f of s.floors) {
      f.mobs.fill(null); f.boss=null; f.items.fill(null);
    }
    if (!g.startRaid().ok) throw Error("retry");
    const count=s.visitors.filter(v=>v.isRaid&&!v.done).length;
    for(let i=0;i<200 && s.raid;i++)g.step(.1);
    return count;
  });
  await page.waitForSelector(".rl");
  await shot("breach");
  assert(n>0);
  assert.deepEqual(await page.locator(".rl small").allTextContents(),Array(2).fill("通过 "+n+"/"+n));
  await click('[data-review-floor="0"]');
  await page.waitForSelector('[data-slot="item:0:0"]');
  await click("#set-btn");
  await click("[data-rmtog]");
  await page.waitForSelector("html.still");
  await page.reload();
  assert(await page.evaluate(()=>document.documentElement.classList.contains("still")));
  assert.deepEqual(errors,[]);
  console.log(width,"OK: target, roster, tree, open + equip, deploy, forge, raid, motion, save");
  await page.close();
}
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CHROME||"/usr/bin/chromium",args:["--no-sandbox"]});
  try { for(const [w,h] of [[390,844],[1280,800],[350,680]])await run(browser,w,h); }
  finally { await browser.close(); }
})().catch(e=>{console.error(e.stack.slice(0,950));process.exitCode=1});
