const fs=require('node:fs'),assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const {chromium}=require('playwright')
const {out}=require('./scan.cjs')
const {render,base}=require('./layers.cjs')
async function test(){
  const browser=await chromium.launch(process.env.CHROME?{executablePath:process.env.CHROME}:{})
  try{
    for(const [width,height] of [[390,844],[1280,800]]){
      const page=await browser.newPage({viewport:{width,height},acceptDownloads:true})
      const errors=[]
      page.on('pageerror',e=>errors.push(e.message))
      await page.setContent(fs.readFileSync(out+'/index.html','utf8'))
      const click=(id,i=0)=>page.locator('#'+id+' button').nth(i).click({timeout:2000})
      async function check(a){
        assert.deepEqual(errors,[])
        assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
        for(const v of ['bust','doll']){
          const b=await page.locator('#'+v).evaluate(c=>Array.from(c.getContext('2d').getImageData(0,0,48,48).data))
          assert.deepEqual(b,Array.from(render(v,a)))
        }
      }
      await check({...base(0),mode:'head'})
      await page.screenshot({path:out+'/view-'+width+'.png',fullPage:true})
      await page.locator('#hd summary').click()
      for(const [i,id] of ['mira','suri'].entries()){
        const download=page.waitForEvent('download')
        await page.locator('#plates a').nth(i).click()
        const d=await download
        assert.deepEqual(fs.readFileSync(await d.path()),fs.readFileSync(out+'/hd/'+id+'-head.png'))
      }
      await page.locator('#hd summary').click()
      await click('face',1);await click('skin',2)
      await check({...base(1),mode:'head'})
      await click('hair',1);await click('jewel',1)
      await check({...base(1),dress:0,hair:0,mode:'wig'})
      await click('dress',0);await click('skin',1);await click('pose',1)
      const outfit={...base(1),hair:0,dress:0,skin:1,pose:'rise'}
      await check(outfit)
      for(const [id,v] of [['saveB','bust'],['saveD','doll']]){
        const evt=page.waitForEvent('download')
        await page.click('#'+id)
        const d=await evt
        assert.deepEqual(PNG.sync.read(fs.readFileSync(await d.path())).data,Buffer.from(render(v,outfit)))
      }
      await page.click('#switch');await page.click('#light')
      await click('pose',3)
      await page.waitForFunction(()=>tick>=4,null,{timeout:4000})
      await page.click('#reset');await check(base(1))
      if(width>1000){
        await page.evaluate(()=>proof())
        await page.locator('#proof').screenshot({path:out+'/proof.png'})
      }
      await page.close()
      console.log(width,'ok')
    }
  }finally{await browser.close()}
}
test().catch(err=>{console.error(err);process.exitCode=1})
