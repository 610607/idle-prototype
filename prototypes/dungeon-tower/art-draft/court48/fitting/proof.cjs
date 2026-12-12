// Run after npm run build and node fitting/build.cjs. No network at preview time.
const fs = require('node:fs')
const {PNG} = require('pngjs')
const {read,png} = require('../sample.cjs')
const cells = require('./batches.json').flatMap(b=>b.cells)
const bodies = cells.filter(([type])=>type==='body')
const heads = cells.filter(([type])=>type==='head')
const atlas = read('out/fitting/fitting.png')
const src = p=>'data:image/png;base64,'+PNG.sync.write(p).toString('base64')
const rows = [['G 版原稿','原全身图'],['衣装层','独立生成'],...heads.map(([_,id,name])=>[name,'同一头部'])]
const panel = rows.map(([title,detail],j)=>{
  const tiles = bodies.map(([,id,name],i)=>{
    const ref='out/g/kind-'+id+'/body.png'
    if(!j && !fs.existsSync(ref)) return '<div class="empty">无原稿</div>'
    const tile = j ? png() : read(ref)
    if(j) PNG.bitblt(atlas,tile,i*48,(j-1)*48,48,48,0,0)
    return `<div class="tile ${j===1?'suit':''}"><img alt="${title} · ${name}" src="${src(tile)}"></div>`
  })
  return `<section><label>${title}<small>${detail}</small></label>${tiles.join('')}</section>`
}).join('')
const page = `<!doctype html><html lang="zh"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>王庭衣橱 · 跨批次换装对照</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#100f1e;color:#fff4de;font:16px/1.4 system-ui,sans-serif;--zoom:4}
main{width:max-content;margin:auto;padding:22px 24px}
header,footer,nav{display:flex;align-items:center;justify-content:space-between;gap:10px}
h1{font-size:22px;color:#ffda91;margin:0}header{margin-bottom:16px}
nav{gap:6px}button{font:inherit;font-size:14px;border:1px solid #47425d;border-radius:5px;color:#ddd8ed;background:#222035;padding:6px 10px;cursor:pointer}
button.active{background:#ffd48a;color:#271c2b;border-color:#ffd48a}
section{display:grid;grid-template-columns:100px repeat(${bodies.length},calc(48px * var(--zoom)));text-align:center;align-items:stretch;gap:3px;margin-bottom:3px}
label,div{display:flex;flex-direction:column;align-items:center;justify-content:center;background:#242139;overflow:hidden}
label{background:#1a182d;color:#f2d09c;font-size:15px}
small,footer{font-size:13px;color:#b7b0ce}small{margin-top:4px}section>*:last-child{background:#213437}section:first-of-type>*:last-child{color:#94ebce}
img{display:block;width:100%;height:auto;image-rendering:pixelated}
.suit img{margin-top:calc(-20px * var(--zoom))}.suit{height:calc(28px * var(--zoom))}
section:first-of-type>*{font-size:15px;padding:8px 0;background:#1a182d}
.empty{color:#928cae;font-size:13px}
footer{margin-top:13px}body.light .tile{background:#f6edde}
@media(max-width:850px){main{padding:12px 6px}body{--zoom:1}section{grid-template-columns:72px repeat(${bodies.length},calc(48px * var(--zoom)))}h1{font-size:16px}header,footer{align-items:flex-start;flex-direction:column}label,section:first-of-type>*{font-size:12px}small,footer{font-size:10px}small{margin:0}button{padding:4px 8px}.suit{min-height:40px}}
</style>
<main><header><h1>王庭衣橱　/　跨批次换装</h1><nav><button data-z="1">原大</button><button data-z="2">2 倍</button><button data-z="4">4 倍</button><button id="bg">切换底色</button></nav></header>
<section><label>48 × 48</label>${bodies.map(([,id,name])=>'<div>'+name+'</div>').join('')}</section>
${panel}
<footer><span>首批　训练服、骑士、弓手、见习剑士</span><span>第二批　贵族装沿用相同的颈点和缩放规则</span></footer>
</main><script>
const buttons=[...document.querySelectorAll('[data-z]')]
function zoom(z){
 document.body.style.setProperty('--zoom',z)
 buttons.forEach(b=>b.classList.toggle('active',b.dataset.z===z))
}
buttons.forEach(b=>b.onclick=()=>zoom(b.dataset.z))
zoom(getComputedStyle(document.body).getPropertyValue('--zoom').trim())
document.querySelector('#bg').onclick=()=>document.body.classList.toggle('light')
</script></html>`
fs.writeFileSync('out/fitting/index.html',page)
