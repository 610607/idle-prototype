// Requires node party/studio.cjs and a current tower build (python3 web/build.py).
const fs=require('node:fs'),assert=require('node:assert/strict')
const {chromium}=require('playwright')
const {PNG}=require('pngjs')
const output='party/out/'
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
  assert.equal(await p.locator('#moods,#strip,#follow').count(),0)
  const facePixels=()=>p.evaluate(()=>document.getElementById('closeup').toDataURL())
  const initial=await facePixels()
  for(const clip of ['hurt','down','cheer','walk']){
    await click('#clips button[value='+clip+']')
    assert.equal(await facePixels(),initial)
  }
  for(const id of ['head','json','png']){
    const pending=p.waitForEvent('download')
    await click('#'+id)
    const blob=fs.readFileSync(await (await pending).path())
    if(id==='json'){
      const card=JSON.parse(blob),{look48,rows}=card
      assert(!('expression' in card || 'expressions' in card))
      assert.equal(look48.variant,2)
      assert.equal(look48.role,'lord')
      assert.equal(look48.gear,'hunter')
      assert.equal(rows[2].frames[4].event,'release')
    }else{
      const image=PNG.sync.read(blob)
      assert.equal(image.width,id==='head'?48:384)
      assert.equal(image.height,id==='png'?288:48)
    }
  }
  await p.selectOption('#kind','merchant')
  assert(await p.isDisabled('#roles button[value=guard]'))
  await click('#roles button[value=captive]')
  assert(await p.isDisabled('#gear'))
  assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))

  await load('../../dist/index.html')
  await click('#mbox [data-close]')
  // Freeze a real visitor on an unoccupied part of the lane. Check both the
  // tap target and the live response to separate HP and morale changes.
  await p.evaluate(()=>document.getElementById('pause').click())
  await p.evaluate(()=>{
    const game=__T
    for(let i=0;i<400&&!game.state.visitors.length;i++)game.step(.1)
    game.drainFx()
    const v=game.state.visitors[0]
    for(const other of game.state.visitors.slice(1))other.progress=-1
    v.progress=.41
    v.hp=v.hpMax
    v.sp=v.spMax
  })
  await p.waitForTimeout(350)
  const tower=await p.locator('#cv').boundingBox()
  const x=tower.x+tower.width*.214,y=tower.y+tower.height*.81
  if(mobile)await p.touchscreen.tap(x,y)
  else await p.mouse.click(x,y)
  const icon=p.locator('#toast.on .art-icon')
  const art=await icon.getAttribute('style')
  await p.evaluate(()=>__T.state.visitors[0].hp=1)
  await p.waitForFunction(()=>document.getElementById('toast').textContent.includes('生命 1 /'))
  assert.equal(await icon.getAttribute('style'),art)
  await p.evaluate(()=>__T.state.visitors[0].sp=1)
  await p.waitForFunction(()=>document.getElementById('toast').textContent.includes('士气 1 /'))
  assert.equal(await icon.getAttribute('style'),art)
  assert((await p.textContent('#toast')).includes('士气'))
  await p.evaluate(()=>document.getElementById('pause').click())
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
  assert(captive.includes('-head'))
  const face=captive.match(/--party-([a-z0-9-]+)-captive/)[1]
  assert(face.startsWith('crew-'))
  const suit=face.includes('-vio-')?'ivan':'vio'
  await click('[data-recruit="'+first[2]+'"]')
  assert((await style('.team-pic .art-icon')).includes('--party-'+face+'-guard'))
  await click('.team-pic [data-dress]')
  await click('[data-choice='+suit+']')
  await click('[data-cat=gear]')
  await click('[data-choice=mage]')
  await click('[data-wear]')
  await style('.team-pic .art-icon[style*="-guard-court-'+suit+'-mage"]')
  const mob=await p.evaluate(id=>{
    const g=__T,s=g.state
    const m=s.mobs.find(o=>o.visitorId===id)
    if(!g.install('mob',m.uid,0,0).ok)throw Error('deployment')
    s.jail=[{id:s.uidSeq++,visitorId:32,kind:'knight',leader:true,rar:3,bounty:10,region:'outpost',lv:6}]
    return [m.uid,s.jail[0].id]
  },first[0])
  await click('[data-recruit="'+mob[1]+'"]')
  const lord=await style('.team-pic .art-icon[style*="-lord-"]')
  await p.evaluate(()=>{
    const b=__T.state.bosses.find(o=>o.visitorId===32)
    b.aw=1
    b.hp=__T.bossMax(b).hp
  })
  await style('.team-head .art-icon[style*="-lord-court-"]')
  const restored=await p.evaluate(uid=>{
    const g=__T,b=g.state.bosses.find(o=>o.visitorId===32)
    if(!g.install('boss',b.uid,0,0).ok)throw Error('lord deployment')
    const ok=window.__import(window.__export())
    return [ok,g.findMob(uid).visitorId,g.findBoss(b.uid).visitorId]
  },mob[0])
  assert.deepEqual(restored,[true,first[0],32])
  await click('[data-w=here]')
  await p.waitForTimeout(350)
  assert((await style('.lm-pic .art-icon')).includes(lord.match(/--party-[a-z0-9-]+-lord/)[0]))
  assert(await p.locator('[data-slot^="mob:"] .art-icon[style*="--party-'+face+'-guard-court-'+suit+'-mage"]').count())
  await p.screenshot({path:output+'formation-'+width+'.png'})
  await click('[data-w=team]')
  await p.screenshot({path:output+'team-'+width+'.png'})
  assert.deepEqual(errors,[])
  console.log(width+' OK: stable portrait, live status, portrait, doll, export, capture, recruit, deploy, reload')
  await p.close()
}
async function main(){
  const b=await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',args:['--no-sandbox']})
  try{for(const w of [390,1280])await exercise(b,w)}finally{await b.close()}
}
main().catch(e=>{console.error(e.stack.slice(0,1100));process.exitCode=1})
