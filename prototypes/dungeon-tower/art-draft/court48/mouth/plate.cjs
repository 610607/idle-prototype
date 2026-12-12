const fs = require('node:fs')
process.chdir(__dirname)
const versions = [
  ['original','初版','原始缩图'],
  ['A','单点','1 px'],
  ['B','双色短线','2 px'],
  ['C','保留嘴角','3 px'],
  ['D','下唇明暗','2 + 2 px']
]
const buttons = versions.slice(1).map(([key]) =>
  `<button aria-pressed="${key==='B'}" type="button">${key}</button>`).join('')
const cards = versions.map(([key,title,sub])=>{
  const url = name => 'data:image/png;base64,'+fs.readFileSync('out/'+key+'-'+name+'.png').toString('base64')
  const portrait = `<img alt="${title}头像" src="${url('portrait')}">`
  const unit = `<img alt="${title}全身" src="${url('equipped')}">`
  return `<article data-key="${key}" ${key==="B"?"class=selected":""}><h2>${key==='original'?'':key+'　'}${title}</h2><small>${sub}</small>
    <div class="native">${portrait}${unit}</div>
    <div class="big">${portrait}</div>
    <div class="big">${unit}</div>
    <div class="detail" aria-hidden="true">${portrait}</div></article>`
}).join('')
fs.writeFileSync('out/index.html',`<!doctype html>
<html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>月蚀王庭 · 见习剑士嘴部对照</title>
<style>
*{box-sizing:border-box}
body{background:#100f1b;color:#f2edfd;font:15px/1.5 system-ui,"Noto Sans CJK SC",sans-serif;margin:0}
main{max-width:1048px;margin:auto;padding:20px 24px}
h1{font-size:22px;color:#ffda93;letter-spacing:1px;margin:0}
header{display:flex;align-items:center;justify-content:space-between;gap:4px;flex-wrap:wrap;margin-bottom:14px}
span,small{color:#c4bad6;font-size:14px}
section{display:grid;grid-template-columns:repeat(5,192px);gap:10px;justify-content:center}
article{background:#1c192b;text-align:center;overflow:hidden}
h2{font-size:17px;color:#ffdfa8;margin:10px 0 0}
img{image-rendering:pixelated;display:block;width:48px;height:48px}
.native{display:flex;gap:14px;justify-content:center;margin:10px auto 12px}
.big,.detail{background:#282339;display:flex;justify-content:center;margin-top:3px}
.big img{width:192px;height:192px}
.detail{height:144px;overflow:hidden;align-items:center;margin-top:10px}
.detail img{width:576px;height:576px;flex-shrink:0;transform:translate(-96px,0)}
nav{display:none}
@media(max-width:1047px){
  main{padding:14px 10px;max-width:430px}
  h1{font-size:19px}
  span{font-size:13px}
  nav{display:flex;gap:6px;margin:0 0 12px}
  button{flex:1;background:#272437;border:none;border-radius:4px;color:#f6ebff;font:bold 16px system-ui;height:42px}
  [aria-pressed=true]{background:#ffda93;color:#211529}
  section{grid-template-columns:repeat(2,minmax(0,192px));gap:6px}
  article:not([data-key="original"]):not(.selected){display:none}
  h2{font-size:15px}
}
@media(max-width:409px){.big img{width:144px;height:144px}}
@media(max-width:319px){.big img{width:96px;height:96px}}
</style>
<main>
<header><h1>见习剑士　/　嘴部对照</h1><span>48 × 48 原尺寸　·　头像与全身放大　·　局部 12 倍</span></header>
<nav aria-label="右侧版本">${buttons}</nav>
<section>${cards}</section>
</main>
<script>
const buttons=document.querySelectorAll('button')
const cards=document.querySelectorAll('article')
for(const button of buttons)button.onclick=()=>{
  for(const b of buttons)b.setAttribute('aria-pressed',String(b===button))
  for(const card of cards)card.classList.toggle('selected',card.dataset.key===button.textContent)
}
</script></html>`)
