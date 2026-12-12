// Smoke test the ordinary game build, including a pre-company costume.
const assert=require('node:assert/strict')
const path=require('node:path')
const {chromium}=require('playwright')
const url='http://localhost:8243/release/'
async function run(browser,width,height){
  const mobile=width<760,errors=[]
  const p=await browser.newPage({viewport:{width,height},isMobile:mobile,hasTouch:mobile})
  const click=s=>mobile?p.tap(s):p.click(s)
  p.on('pageerror',e=>errors.push(e.message))
  p.setDefaultTimeout(9000)
  await p.route(url,r=>r.fulfill({path:path.resolve(__dirname,'../../../../dist/index.html'),contentType:'text/html'}))
  await p.goto(url)
  await click('#mbox [data-close]')
  assert(await p.evaluate(()=>!__T.captureOpen() && __T.state.floors[0].mobs.every(Boolean)))
  await p.evaluate(()=>{
    const s=__T.state
    s.open.push('border','trade')
    s.magic=500
    s.jail=[{id:s.uidSeq++,visitorId:1,kind:'novice',rar:0,ilvl:1,bounty:12,region:'village'}]
  })
  await click('[data-w=team]')
  await p.waitForSelector('.jail-c [style*="party-crew-0-ivan-none-captive"]')
  await click('[data-recruit]')
  await p.waitForSelector('.team-pic [style*="party-crew-0-ivan-none-guard"]')
  const oldSave=await p.evaluate(()=>{
    const old=JSON.parse(window.__export())
    old.S.mobs.find(m=>m.visitorId===1).costumes={base:{outfit:'noble',cape:'dusk',gear:'mage'}}
    return window.__import(JSON.stringify(old))
  })
  assert(oldSave)
  await click('[data-team="mob:novice"]')
  await p.waitForSelector('.team-pic [style*="guard-dusk-noble-mage"]')
  await click('.team-pic [data-dress]')
  await click('[data-restore]')
  await click('[data-wear]')
  await p.waitForSelector('.team-pic [style*="party-crew-0-ivan-none-guard"]')
  assert(await p.evaluate(()=>localStorage.getItem('dicheng-tower-idle-v5') && !localStorage.getItem('dicheng-company48-preview-v1')))
  assert.deepEqual(errors,[])
  console.log(width,'OK: normal start, visitor identity, legacy outfit, reset, separate saves')
  await p.close()
}
;(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',args:['--no-sandbox']})
  try{for(const [w,h] of [[390,844],[1280,800]])await run(browser,w,h)}
  finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
