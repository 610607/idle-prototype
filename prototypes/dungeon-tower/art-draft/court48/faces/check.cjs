const fs = require('node:fs')
const assert = require('node:assert/strict')
const { chromium } = require('playwright')
const {read,pix} = require('../sample.cjs')
process.chdir(__dirname)
const bounds = {
  'kind-novice':[[24,23,37,30],[20,21,28,24]],
  'kind-hunter':[[32,25,41,31],[25,21,31,25]],
  'mob-skeleton':[[29,23,36,30],[24,20,30,23]]
}
for(const [id,boxes] of Object.entries(bounds)){
  for(const [i,kind] of ['portrait','equipped'].entries()){
    const base=read('../out/'+id+'/'+kind+'.png')
    const [l,t,r,b]=boxes[i]
    const unique=new Set()
    for(const variant of ['base','E','F','G']){
      const img=read('out/'+id.split('-')[1]+'-'+variant+'-'+kind+'.png')
      assert.equal(img.width,48)
      assert.equal(img.height,48)
      unique.add(img.data.toString('base64'))
      for(let y=0;y<48;y++)for(let x=0;x<48;x++){
        const k=pix(base,x,y)
        assert.equal(img.data[k+3],base.data[k+3])
        if(variant==='base'||x<l||x>r||y<t||y>b)assert.equal(img.data.readUInt32BE(k),base.data.readUInt32BE(k))
      }
    }
    assert.equal(unique.size,4)
  }
}
;(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',args:['--no-sandbox']})
  try{
    const page=await browser.newPage()
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    await page.setContent(fs.readFileSync('out/index.html','utf8'))
    assert(await page.evaluate(()=>Array.from(document.images).every(i=>i.naturalWidth===48&&i.naturalHeight===48)))
    for(const width of [960,390,350]){
      await page.setViewportSize({width,height:844})
      for(const mode of ['portrait','equipped','detail']){
        await page.locator('button[data-mode='+mode+']').click()
        assert.equal(await page.locator('main').getAttribute('data-mode'),mode)
        assert.equal(await page.locator('.zoom .'+(mode==='equipped'?mode:'portrait')+':visible').count(),12)
        assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
        if(width===960||width===390&&mode==='portrait')await page.locator('main').screenshot({path:'out/'+(width===390?'mobile':mode)+'.png'})
      }
    }
    assert.deepEqual(errors,[])
  }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
