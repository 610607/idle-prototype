// Run after npm run party. Review the decoded, published faces, with the
// original gear-free bases beside them to avoid changes in hand pose.
const fs=require('node:fs'),assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const {png,read,pix}=require('../sample.cjs')
const regions=require('./regions.json')
const cast=require('../out/manifest.json')
const party=require('../party/people.json')
const cards=[]
const reasons={approved:'G 定稿',beard:'保留胡须',helm:'保留面甲',hood:'保留兜帽',laugh:'保留笑口',
  grin:'露齿',teeth:'齿缝',fang:'尖牙'}
const uri=p=>'data:image/png;base64,'+PNG.sync.write(p).toString('base64')

function card(id,name,group,pairs){
  const spec=regions[id]
  const tag=reasons[spec.kind||spec]||'嘴线'
  const cells=pairs.map(([a,b],i)=>{
    let count=0
    for(let y=0;y<48;y++)for(let x=0;x<48;x++){
      const k=pix(a,x,y)
      assert.equal(a.data[k+3],b.data[k+3],id)
      if(a.data.readUInt32BE(k)===b.data.readUInt32BE(k))continue
      count++
      if(spec==='approved')continue
      assert.notEqual(typeof spec,'string',id)
      const [u,v,n,rise=0]=(spec.cells||spec)[i]
      assert(x>=u-1&&x<u+n&&y>=Math.floor(v)-1&&y<=Math.floor(v+rise)+1,id)
    }
    assert.equal(count>0,typeof spec!=='string'||spec==='approved',id)
    return '<div class="'+(i?'body':'head')+'"><img alt="第一卷原始采样" src="'+uri(a)+'"><img alt="当前版本" src="'+uri(b)+'"></div>'
  })
  cards.push('<article data-group="'+group+'"><h2>'+name+'<small>'+tag+'</small></h2>'+cells.join('')+'</article>')
}
const labels={mob:'部下',boss:'层主',item_leg:'道具化身',kind:'冒险者',extra:'特别角色'}
for(const c of cast){
  const path='out/g/'+c.dir.slice(4)
  const pairs=['portrait','body'].map(key=>[read(c.dir+'/'+key+'.png'),read(path+'/'+key+'.png')])
  const layers=['body','held','front','equipped'].map(key=>read(path+'/'+key+'.png'))
  const [body,held,front,equipped]=layers
  for(let k=0;k<body.data.length;k+=4){
    const layer=front.data[k+3]?front:held.data[k+3]?held:body
    assert.equal(layer.data.readUInt32BE(k),equipped.data.readUInt32BE(k))
    if(front.data[k+3])assert.equal(front.data.readUInt32BE(k),body.data.readUInt32BE(k))
  }
  if(regions[c.id]==='approved'){
    for(const key of ['portrait','equipped'])assert.deepEqual(read(path+'/'+key+'.png').data,read('faces/out/'+c.id+'-G-'+key+'.png').data)
  }
  card(c.id,c.name,labels[c.group],pairs)
}
const sheets=['faces48','party48'].map(name=>read('../../web/'+name+'.png'))
for(const [col,[kind,,,,names]] of party.entries()){
  for(const [row,name] of names.entries()){
    const id=kind+'-'+row
    const pairs=['portrait','body'].map((key,i)=>{
      const p=png()
      PNG.bitblt(sheets[i],p,48*col,48*row,48,48,0,0)
      if(!row){
        assert.deepEqual(p.data,read('out/g/kind-'+kind+'/'+key+'.png').data)
        return
      }
      return [read('party/out/before/'+id+'-'+key+'.png'),p]
    })
    if(row)card(id,name,'冒险者',pairs)
  }
}
assert.equal(cards.length,Object.keys(regions).length)
console.log(cards.length+' portraits and bodies checked')
const opts=Object.values(labels).map(s=>'<option>'+s+'</option>').join('')
fs.writeFileSync('out/g/review.html',`<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>月蚀王庭 · G 版复查</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#11101d;color:#f9edf2;font:15px/1.5 "Noto Sans CJK SC",sans-serif}
main{max-width:968px;margin:auto;padding:12px}header,h2,article div,nav{display:flex;justify-content:space-between;align-items:center}
header{position:sticky;top:0;background:#11101d;padding:8px 0 12px;flex-wrap:wrap;gap:8px}
h1{font-size:21px;margin:0;color:#ffdc98}small{font-size:13px;font-weight:400;color:#c3bad6}
nav{gap:5px}select,button{font:inherit;background:#2e2940;color:inherit;border:0;padding:9px 12px;border-radius:5px}
button[aria-pressed=true]{background:#ffdc98;color:#231833}
section{display:grid;grid-template-columns:repeat(auto-fit,minmax(298px,1fr));gap:12px}
article{background:#201d30;border-radius:5px;overflow:hidden}h2{margin:6px 12px;font-size:16px}
article div{justify-content:center;gap:4px}img{image-rendering:pixelated;width:144px;height:144px;background:#29243b}
.body,body.full .head{display:none}body.full .body{display:flex}
@media(max-width:344px){main{padding:4px}section{grid-template-columns:1fr}img{width:96px;height:96px}}
</style><main><header><div><h1>月蚀王庭　/　G 版复查</h1><small>左侧为原始采样，右侧为本次定稿。全身按未持装底图比对。</small></div>
<nav><select aria-label="角色分组"><option value="">全部角色</option>${opts}</select>
<button aria-pressed="true">头像</button><button aria-pressed="false">全身</button></nav></header>
<section>${cards.join('')}</section></main>
<script>
const menu=document.querySelector('select')
menu.onchange=()=>{for(const item of document.querySelectorAll('article'))item.hidden=!!menu.value&&item.dataset.group!==menu.value}
const buttons=document.querySelectorAll('button')
buttons.forEach((button,i)=>button.onclick=()=>{
  document.body.classList.toggle('full',i===1)
  for(const opt of buttons)opt.setAttribute('aria-pressed',String(opt===button))
})
</script></html>`)
