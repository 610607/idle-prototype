const fs = require('node:fs')
process.chdir(__dirname)
const names = {novice:'见习剑士',hunter:'精灵弓手',skeleton:'骷髅兵'}
const labels = {base:'初版',E:'E　简练',F:'F　立体',G:'G　原稿走向'}
const modes = {portrait:'头像',equipped:'全身',detail:'脸部特写'}
const focus = {
  novice:[[32,23],[25,21]], hunter:[[36,24],[28,22]], skeleton:[[32,22],[27,19]]
}
const uri = path=>'data:image/png;base64,'+fs.readFileSync(path).toString('base64')
function card(id,version){
  const images = ['portrait','equipped'].map((type,i)=>{
    const path = [id,version,type].join('-')+'.png'
    const [x,y]=focus[id][i]
    return `<img class="${type}" style="--x:${24-x}em;--y:${24-y}em" alt="${names[id]} ${labels[version]} ${modes[type]}" src="${uri('out/'+path)}">`
  }).join('')
  return `<article><div class="tag">${labels[version]}</div><div class="zoom">${images}</div><div class="pair">${images}</div></article>`
}
const rows = Object.keys(names).map(id=>`<section><h2>${names[id]}</h2><div class="cards">${Object.keys(labels).map(v=>card(id,v)).join('')}</div></section>`).join('')
const options = Object.entries(modes).map(([key,label])=>`<button type="button" data-mode="${key}" aria-pressed="${key==='portrait'}">${label}</button>`).join('')
fs.writeFileSync('out/index.html',`<!doctype html>
<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>月蚀王庭 · 三种面部处理</title>
<style>
*{box-sizing:border-box}
body{background:#100f1c;color:#f1ebfa;font:15px/1.45 "Noto Sans CJK SC",system-ui,sans-serif;margin:0}
main{max-width:960px;margin:auto;padding:16px 20px}
header,nav,.pair,.zoom,.cards{display:flex;align-items:center}
header{justify-content:space-between;flex-wrap:wrap;gap:8px;margin-bottom:12px}
nav{gap:5px}button{font:inherit;color:#d9cee7;background:#2d2841;cursor:pointer;border-radius:6px;border:0;padding:9px 18px}
button[aria-pressed=true]{color:#20182a;background:#ffda96;font-weight:700}
h1,h2{margin:0;color:#ffdc98}h1{font-size:22px}h2{font-size:17px}
small{color:#bcb2d0;font-size:13px}
section{display:grid;grid-template-columns:108px 1fr;align-items:center;margin-top:8px}
.cards{gap:8px}article{text-align:center;width:192px;background:#1e1b30;border-radius:6px;overflow:hidden}
.tag{padding:6px 0;color:#ffdc98;font-weight:600}
article:first-child .tag{color:#d2cadf}
.zoom,.pair{justify-content:center}
.zoom{height:192px;background:#28233b;overflow:hidden;font-size:4px}
.pair{gap:12px;padding:5px 0;font-size:1px}
img{width:48em;height:48em;image-rendering:pixelated;flex-shrink:0}
main:not([data-mode=equipped]) .zoom .equipped,main[data-mode=equipped] .zoom .portrait{display:none}
main[data-mode=detail] .zoom{font-size:8px}
main[data-mode=detail] .zoom img{transform:translate(var(--x),var(--y))}
footer{margin-top:12px;color:#c5bbda;font-size:13px}
@media(min-width:960px){section+section .tag{display:none}}
@media(max-width:959px){
  main{max-width:448px;padding:10px}
  header{display:block;position:sticky;top:0;z-index:1;background:#100f1c;padding:6px 0 10px}
  nav{margin-top:8px}button{flex:1;padding:10px 6px}h1{font-size:20px}
  section{display:block;margin-top:18px}h2{margin-bottom:6px}
  .cards{display:grid;grid-template-columns:repeat(2,minmax(0,1fr))}
  article{width:auto}.tag{font-size:14px}
}
@media(max-width:411px){.zoom{height:144px;font-size:3px}main[data-mode=detail] .zoom{font-size:6px}}
@media(max-width:315px){.zoom{height:96px;font-size:2px}main[data-mode=detail] .zoom{font-size:4px}}
</style>
<main data-mode="portrait">
<header><div><h1>月蚀王庭　/　面部对照</h1><small>每张下方均为 48 × 48 原尺寸头像与全身</small></div><nav aria-label="放大显示">${options}</nav></header>
${rows}
<footer>E 保留短线与清晰齿缝　·　F 加深下颌和颧骨　·　G 沿第一卷原稿取样，保留嘴角和牙列的倾斜</footer>
</main>
<script>
const main=document.querySelector('main')
const buttons=document.querySelectorAll('button')
for(const b of buttons)b.onclick=()=>{
  main.dataset.mode=b.dataset.mode
  for(const opt of buttons)opt.setAttribute('aria-pressed',String(b===opt))
}
</script></html>`)
