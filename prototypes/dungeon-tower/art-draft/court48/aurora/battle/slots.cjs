// Exercise the alternate path where the reserve takes the empty position.
const {chromium}=require('playwright')
const assert=require('node:assert/strict'),path=require('node:path')
const folder=path.resolve(__dirname,'../../out/company/battle')
async function play(browser,width,height){
 const phone=width<760,url='http://localhost:8243/slots/'
 const page=await browser.newPage({viewport:{width,height},isMobile:phone,hasTouch:phone})
 page.setDefaultTimeout(12000)
 const errs=[]
 page.on('pageerror',e=>errs.push(e.message))
 await page.route(url,r=>r.fulfill({path:path.join(folder,'game.html'),contentType:'text/html'}))
 const click=s=>phone?page.tap(s):page.click(s)
 const snap=name=>page.screenshot({path:path.join(folder,width+'-'+name+'.png')})
 await page.goto(url)
 await click('[data-close]')
 await click('.fillk')
 await click('[data-w=team]')
 await click('[data-recruit]')
 await page.waitForSelector('[data-replace]')
 await snap('full')
 const unit=await page.evaluate(()=>__T.state.mobs.find(m=>m.visitorId===1))
 const slots=()=>page.evaluate(()=>__T.state.floors[0].mobs)
 assert.deepEqual(await slots(),[3,4])
 await click('[data-replace]')
 await page.waitForSelector('.dk[data-ready=mob]')
 assert.deepEqual(await slots(),[3,4])
 await click('[data-slot="mob:0:1"]')
 assert.deepEqual(await slots(),[3,unit.uid])
 // Simulate an additional prisoner of the same profession, then use real UI.
 await page.evaluate(()=>{
   const s=__T.state
   s.jail=[{id:s.uidSeq++,visitorId:2,kind:"novice",rar:0,ilvl:1,bounty:12,region:"village"}]
   s.magic=1000
 })
 await click('[data-w=team]')
 await click('[data-recruit]')
 await page.waitForSelector('[data-buy="mob:0"]')
 await click('[data-buy="mob:0"]')
 await click('[data-field]')
 assert.equal((await slots()).length,3)
 await click('.crew-owner [data-dress]')
 await click('[data-cat=hair]')
 await click('[data-choice=suri]')
 await click('[data-wear]')
 const members=await page.evaluate(()=>__T.state.mobs.filter(m=>m.visitorId))
 assert(!members[0].costumes)
 assert.equal(Object.values(members[1].costumes)[0].hair,"suri")
 assert.equal((await slots())[2],members[1].uid)
 await click('[data-w=here]')
 await click('[data-dk=hunt]')
 await page.waitForTimeout(450)
 await snap('tracking')
 const size=await page.locator('#hunt-grid').evaluate(el=>[el.clientHeight,el.scrollHeight])
 console.log(width,'swap, expand, second recruit, separate outfit, tracking',size,errs)
 assert.deepEqual(errs,[])
 assert(size[1]<=size[0]+1)
 await page.close()
}
;(async()=>{
 const b=await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',args:['--no-sandbox']})
 try{await Promise.all([play(b,390,844),play(b,1280,800)])}finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
