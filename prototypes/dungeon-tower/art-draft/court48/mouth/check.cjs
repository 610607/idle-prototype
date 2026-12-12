const { chromium } = require('playwright')
const fs = require('node:fs')
const assert = require('node:assert/strict')
process.chdir(__dirname)
;(async()=>{
  const browser = await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium', args:['--no-sandbox']})
  try {
    const page = await browser.newPage()
    const errors = []
    page.on('pageerror', e=>errors.push(e.message))
    await page.setContent(fs.readFileSync('out/index.html','utf8'))
    assert(await page.evaluate(()=>Array.from(document.images).every(i=>i.naturalWidth===48 && i.naturalHeight===48)))
    for (const width of [390,350,1048]) {
      await page.setViewportSize({width,height:844})
      const visible = () => page.locator('article:visible').evaluateAll(cards=>cards.map(el=>el.dataset.key))
      if (width<1048) {
        for (const key of 'ACDB') {
          await page.getByRole('button',{name:key,exact:true}).click()
          assert.deepEqual(await visible(),['original',key])
        }
      } else assert.equal((await visible()).length,5)
      assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
      if (width!==350) await page.locator('main').screenshot({path:width===390?'out/phone.png':'out/comparison.png'})
    }
    assert.deepEqual(errors,[])
  } finally {await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
