// Re-import Ivan from the approved quartet. Shared work runs once, including
// the other three expedition actors. Do not divide batch time by cast size.
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict')
const {execFileSync}=require('node:child_process')
const {chromium}=require('playwright')
const root=path.resolve(__dirname,'../..'),out=path.join(root,'out/company/battle')
const ms=value=>Math.round(value*100)/100
const steps=[]
async function step(stage,scope,run){
  const start=performance.now()
  const value=await run()
  steps.push({stage,scope,ms:ms(performance.now()-start)})
  return value
}
async function time(){
  process.chdir(root)
  const sample=await step('校验并解码母图','expedition',()=>require('../expedition/sample.cjs'))
  for(const [name,label,run] of [
    ['scan','候选网格采样',sample.scan],
    ['bake','按选稿切层和组装',()=>require('../expedition/layers.cjs')]
  ]){
    await step(label,'expedition',run)
    const actor={}
    for(const view of ['bust','doll']){
      const [entry]=performance.getEntriesByName(name+'-'+view+'-0')
      actor[view]=ms(entry.duration)
    }
    steps.at(-1).ivanWithinMs=actor
  }
  process.chdir(root)
  const catalog=await step('合并两批角色并打图集','company',()=>{
    const c=require('../company/catalog.cjs')
    c.publish()
    return c
  })
  assert.equal(catalog.cast[0].id,'ivan')
  const node=file=>execFileSync(process.execPath,['aurora/battle/'+file+'.cjs'])
  await step('绑定骨架与装备，核对覆盖层','company',()=>node('bake'))
  const {art,rig}=await step('装入动作库并生成复核图','company',()=>require('./proof.cjs'))
  await step('合成头像与全部动作样本','ivan',()=>{
    const l=rig.identity({kind:'novice',id:1},0)
    assert.equal(l.company,0)
    assert.equal(rig.portrait(l,true).length,9216)
    for(const [clip,times] of Object.entries(art.clips))for(const i of times.keys())
      assert.equal(rig.render(l,clip,i).pixels.length,9216)
  })
  await step('打包独立试玩页','company',()=>execFileSync('python3',['../../web/build.py','--company']))
  const browser=await step('启动 Chromium','browser',()=>
    chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',args:['--no-sandbox']}))
  try{
    await step('打开试玩页，开门并等待伊凡入场','browser',async()=>{
      const page=await browser.newPage({viewport:{width:390,height:844},hasTouch:true,isMobile:true})
      page.setDefaultTimeout(12000)
      const url='http://localhost:8243/timing/'
      await page.route(url,r=>r.fulfill({path:path.join(out,'game.html'),contentType:'text/html'}))
      await page.goto(url)
      await page.tap('#mbox [data-close]')
      await page.waitForFunction(()=>__T.state.visitors.some(v=>v.id===1))
      await page.screenshot({path:path.join(out,'timing-ivan.png')})
    })
  }finally{await browser.close()}
  const data={actor:'ivan',node:process.version,platform:process.platform,chromium:browser.version(),
    start:'已有母图、标定、选稿和 studio 双人产物。未计生成和人工审稿。',
    scope:'expedition 为四人，company 为六人。ivanWithinMs 是本步内单人用时，已包含在 ms 中。浏览器含游戏等待和截图。',
    steps,totalMs:ms(steps.reduce((sum,s)=>sum+s.ms,0))}
  fs.writeFileSync(path.join(out,'timing.json'),JSON.stringify(data,null,2)+'\n')
  console.log(data)
}
time().catch(e=>{console.error(e);process.exitCode=1})
