const {chromium}=require('playwright')
const {out,render,base,cast,ids}=require('./catalog.cjs')
const fs=require('node:fs'),assert=require('node:assert/strict')
const {PNG}=require('pngjs')
async function main(){
 const browser=await chromium.launch(process.env.CHROME?{executablePath:process.env.CHROME}:{})
 try{
  for(const [width,height] of [[390,844],[1280,800]]){
   const page=await browser.newPage({viewport:{width,height},acceptDownloads:true})
   page.setDefaultTimeout(4500)
   const errors=[]
   page.on('pageerror',e=>{console.error(e);errors.push(e.message)})
   await page.setContent(fs.readFileSync(out+"/index.html","utf8"))
   await page.waitForSelector('body[data-ready=true]')
   const click=(id,i)=>page.locator('#'+id+' button').nth(i).click()
   async function check(a){
    assert.deepEqual(errors,[])
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    for(const v of ['bust','doll']){
     const png=await page.locator('#'+v).evaluate(c=>c.toDataURL().split(',')[1])
     const b=PNG.sync.read(Buffer.from(png,'base64')).data
     assert(b.equals(Buffer.from(render(v,a))),v+' '+JSON.stringify(a))
     const pin=await page.locator(v==='bust'?'#pinB':'#pinD').evaluate(c=>c.toDataURL().split(',')[1])
     assert.equal(pin,png)
    }
   }
   async function download(id){
    const evt=page.waitForEvent('download')
    await page.click('#'+id)
    return fs.readFileSync(await (await evt).path())
   }
   await check(base(0))
   await page.screenshot({path:out+'/view-'+width+'.png',fullPage:true})
   for(const i of ids){await click('team',i);await check(base(i))}
   await click('mode',0);assert(await page.locator('#movie').isDisabled());await check({...base(5),mode:'head'})
   await click('hair',1);await check({...base(5),mode:'wig',hair:1})
   await click('dress',0);await click('face',4);await click('skin',3);await click('pose',1)
   const a={...base(4),skin:3,dress:0,hair:1,jewel:5,pose:'rise'}
   await check(a)
   for(const [id,v] of [['saveB','bust'],['saveD','doll']])
    assert.deepEqual(PNG.sync.read(await download(id)).data,Buffer.from(render(v,a)))
   const movie=PNG.sync.read(await download('movie'))
   assert.equal(movie.width,288);assert.equal(movie.height,48)
   for(const [frame,pose] of require(out+'/catalog.json').frames.entries()){
    const raw=Buffer.from(render('doll',{...a,pose}))
    for(let y=0;y<48;y++){
     const pos=(288*y+48*frame)*4
     assert.deepEqual(movie.data.subarray(pos,pos+192),raw.subarray(y*192,y*192+192))
    }
   }
   const saved=await download('save')
   assert.equal(JSON.parse(saved).hair,cast[1].id)
   await page.click('#reset');await check(base(4))
   const upload=buffer=>page.locator('#file').setInputFiles({name:'sample.json',mimeType:'application/json',buffer})
   await upload(saved)
   await page.waitForFunction(()=>opt.dress===0&&opt.face===4)
   await check({...a,pose:'idle'})
   await upload(Buffer.from('{}'))
   await page.waitForFunction(()=>document.getElementById('status').textContent.includes('无效'))
   await check({...a,pose:'idle'})
   await page.click('#light');await click('pose',3)
   await page.waitForFunction(()=>tick>=4)
   await page.click('#reset')
   await page.locator('details summary').nth(1).click();await page.click('#switch')
   await check(base(4))
   if(width>1000){
    for(const c of [false,true]){
     await page.evaluate(compare=>proof(compare),c)
     await page.locator('#board').screenshot({path:out+(c?'/comparison.png':'/board.png')})
     await page.locator('#board').evaluate(el=>el.remove())
    }
   }
   await page.close()
   console.log(width,'ok')
  }
 }finally{await browser.close()}
}
main().catch(e=>{console.error(e);process.exitCode=1})
