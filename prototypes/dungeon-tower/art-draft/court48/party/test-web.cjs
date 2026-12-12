// Requires node party/studio.cjs and a current tower build (python3 web/build.py).
const fs=require('node:fs'),assert=require('node:assert/strict')
const {chromium}=require('playwright')
const {PNG}=require('pngjs')
async function exercise(browser,width){
  const mobile=width===390
  const p=await browser.newPage({viewport:{width,height:mobile?844:800},isMobile:mobile,hasTouch:mobile})
  const errors=[]
  p.on('pageerror',e=>errors.push(e.message.slice(0,140)))
  p.setDefaultTimeout(5000)
  const click=async selector=>mobile?p.tap(selector):p.click(selector)
  const load=async file=>{
    const path='http://localhost:8243/'+width+'/'+file.split('/').at(-2)+'/'
    const body=fs.readFileSync(file,'utf8')
    await p.route(path,r=>r.fulfill({contentType:'text/html',body}))
    await p.goto(path)
  }
  await load('party/out/index.html')
  await click('#faces button[value="2"]')
  await click('#roles button[value=lord]')
  await p.selectOption('#outfit','priest')
  await p.selectOption('#gear','hunter')
  await click('#step')
  await click('#flip')
  for(const id of ['head','json','png']){
    const pending=p.waitForEvent('download')
    await click('#'+id)
    const blob=fs.readFileSync(await (await pending).path())
    if(id==='json'){
      const {look48,rows}=JSON.parse(blob)
      assert.equal(look48.variant,2)
      assert.equal(look48.role,'lord')
      assert.equal(look48.gear,'hunter')
      assert.equal(rows[2].frames[4].event,'release')
    }else{
      const image=PNG.sync.read(blob)
      assert.equal(image.width,id==='head'?48:384)
      assert.equal(image.height,id==='head'?48:288)
    }
  }
  await p.selectOption('#kind','merchant')
  assert(await p.isDisabled('#roles button[value=guard]'))
  await click('#roles button[value=captive]')
  assert(await p.isDisabled('#gear'))
  assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))

  await load('../../dist/index.html')
  await click('#mbox [data-close]')
  // Speed up the first encounter and force simultaneous depletion, as in ten-minute.test.
  const first=await p.evaluate(()=>{
    const g=window.__T
    g.startNew(5)
    const s=g.state
    s.open.push('trade','outpost')
    s.magic=1e8
    for(let i=0;i<600;i++){
      g.step(.1)
      const v=s.visitors.find(x=>!x.done&&x.state==='fight'&&g.KINDS[x.kind]&&!g.KINDS[x.kind].ransom_x)
      if(!v)continue
      v.hp=v.sp=0
      for(let a=0;a<20&&!s.jail?.length;a++)g.step(.1)
      return [v.id,v.kind,s.jail[0].id,s.jail[0].visitorId]
    }
  })
  assert.equal(first[0],first[3])
  await click('[data-w=team]')
  const style=async selector=>{
    await p.waitForFunction(s=>document.querySelector(s)?.getAttribute('style')?.includes('--party-'),selector)
    return p.getAttribute(selector,'style')
  }
  const captive=await style('.jail-c .art-icon')
  const face=captive.match(/--party-(\d+)-captive/)[1]
  await click('[data-recruit="'+first[2]+'"]')
  assert((await style('.team-pic .art-icon')).includes('--party-'+face+'-guard'))
  const mob=await p.evaluate(id=>{
    const g=__T,s=g.state
    const m=s.mobs.find(o=>o.visitorId===id)
    if(!g.install('mob',m.uid,0,0).ok)throw Error('deployment')
    s.jail=[{id:s.uidSeq++,visitorId:32,kind:'knight',leader:true,rar:3,bounty:10,region:'outpost',lv:6}]
    return [m.uid,s.jail[0].id]
  },first[0])
  await click('[data-recruit="'+mob[1]+'"]')
  const lord=await style('.team-pic .art-icon[style*="-lord-"]')
  const restored=await p.evaluate(uid=>{
    const g=__T,b=g.state.bosses.find(o=>o.visitorId===32)
    if(!g.install('boss',b.uid,0,0).ok)throw Error('lord deployment')
    const ok=window.__import(window.__export())
    return [ok,g.findMob(uid).visitorId,g.findBoss(b.uid).visitorId]
  },mob[0])
  assert.deepEqual(restored,[true,first[0],32])
  await click('[data-w=here]')
  await p.waitForTimeout(350)
  assert((await style('.lm-pic .art-icon')).includes(lord.match(/--party-\d+-lord/)[0]))
  assert(await p.locator('[data-slot^="mob:"] .art-icon[style*="--party-'+face+'-guard"]').count())
  await p.screenshot({path:'party/out/formation-'+width+'.png'})
  await click('[data-w=team]')
  await p.screenshot({path:'party/out/team-'+width+'.png'})
  assert.deepEqual(errors,[])
  console.log(width+' OK: portrait, doll, export, capture, recruit, deploy, reload')
  await p.close()
}
async function main(){
  const b=await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',args:['--no-sandbox']})
  try{for(const w of [390,1280])await exercise(b,w)}finally{await b.close()}
}
main().catch(e=>{console.error(e.stack.slice(0,1100));process.exitCode=1})
