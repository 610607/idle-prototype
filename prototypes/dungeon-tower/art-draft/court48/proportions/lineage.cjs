// Read existing PNGs at native resolution and display at 4x. No new sampling or retouch.
const fs=require('node:fs')
const {chromium}=require('playwright')
process.chdir(__dirname)
const url=file=>'data:image/png;base64,'+fs.readFileSync(file).toString('base64')
const units=[['见习剑士','kind-novice',0],['骷髅兵','mob-skeleton',1],['鼠王','boss-ratking',4]]
const body=units.map(([label,id,col])=>{
  const original=file=>'<img width="192" height="192" src="'+url('../out/'+id+'/'+file+'.png')+'">'
  const frame=row=>'<div class="tile" style="background-position:-'+192*col+'px -'+192*row+'px"></div>'
  return '<article><strong>'+label+'</strong>'+original('portrait')+original('equipped')+frame(3)+frame(1)+'</article>'
}).join('')
const html=`<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><title>月蚀王庭 · 画风溯源</title>
<style>
*{box-sizing:border-box}
body{margin:0;background:#100e1a;color:#ece4f5;font:16px/1.5 system-ui,"Noto Sans CJK SC",sans-serif}
main{width:976px;padding:20px 24px}
h1{display:flex;align-items:center;font-size:24px;color:#ffda95;margin:0 0 15px}
small{font-size:14px;font-weight:400;margin-left:auto;color:#c5bbd5}
article,header{display:grid;grid-template-columns:120px repeat(4,192px);gap:10px;align-items:center;text-align:center}
header{margin-bottom:10px}header span:first-of-type{color:#f8d28d}
article{background:#1b182b;margin-top:7px}
strong{font-size:18px;font-weight:600;color:#ffd997}
img,.tile{image-rendering:pixelated;background-color:#241f35;width:192px;height:192px}
.tile{background-image:url(${url('out/sheet.png')});background-size:960px 768px}
footer{color:#beb4cb;margin-top:14px;font-size:14px}
</style>
<main><h1>月蚀王庭　画风溯源<small>48 × 48　 /　原像素放大 4 倍</small></h1>
<header><b></b><span>第一卷 · 头像</span><span>第一卷 · 全身</span><span>游戏现版</span><span>上轮 B 稿</span></header>
${body}
<footer>前三列取自仓库已有素材，末列是上轮比例试稿。保留原始朝向，未改色、改眼或重绘。</footer></main></html>`
;(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',args:['--no-sandbox']})
  try{
    const page=await browser.newPage({viewport:{width:976,height:700}})
    await page.setContent(html)
    await page.locator('main').screenshot({path:'out/lineage.png'})
  }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
