// From the source sheet into the same 48px cells as the game. No face retouch.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const { PNG } = require('pngjs')
const { png, read, save, pix } = require('../sample.cjs')
const { edge, reduce } = require('../palette.cjs')
process.chdir(__dirname)
fs.mkdirSync('out', { recursive: true })
const sources = [
  { sheet:read('src/abc.png'), xs:[0,310,611,905,1219,1536], bottom:322 },
  { sheet:read('src/compact.png'), xs:[0,392,789,1175,1588,1983], bottom:390 },
  { sheet:read('src/tall.png'), xs:[0,433,847,1285,1720,2172], bottom:724 },
]
const old = read('src/treasury.png')
const ids = ['novice','skeleton','fox','moth-luna','ratking']
// Keep the height consistent across rows. The wings and fire also need horizontal space.
const heights = [42,38,36,39,44]

function bounds({sheet,xs,bottom,top=0},col){
  let l=xs[col+1], r=0, t=bottom, b=0
  for(let y=top;y<bottom;y++) for(let x=xs[col];x<xs[col+1];x++){
    if(sheet.data[pix(sheet,x,y)+3] < 170)continue
    l=Math.min(l,x); r=Math.max(r,x); t=Math.min(t,y); b=Math.max(b,y)
  }
  assert(l>xs[col] && r<xs[col+1]-1 && t>top && b<bottom-1)
  return [l,t,r-l+1,b-t+1]
}

function tile(sheet,[left,top,w,h],col,height=heights[col]){
  const img=png(), s=Math.min(46/w,height/h)
  const W=Math.round(w*s), H=Math.round(h*s)
  const dx=Math.floor((48-W)/2), dy=46-H
  for(let j=0;j<H;j++)for(let i=0;i<W;i++){
    const raw=[], mean=[0,0,0]
    let total=0, visible=0
    for(let y=-3;y<=3;y++)for(let x=-3;x<=3;x++){
      const u=Math.floor(left+(i+.5+x/7)*w/W)
      const v=Math.floor(top+(j+.5+y/7)*h/H)
      const k=pix(sheet,u,v)
      const wt=Math.exp(-(x*x+y*y)/6)
      total+=wt
      if(sheet.data[k+3]<145)continue
      visible+=wt
      const rgb=Array.from(sheet.data.subarray(k,k+3))
      raw.push([...rgb,wt])
      rgb.forEach((c,a)=>{mean[a]+=wt*c})
    }
    if(visible<total*.43)continue
    const rgb=edge(raw,mean.map(c=>c/visible),visible)
    img.data.set([...rgb.map(c=>Math.max(0,Math.min(255,Math.round((c-112)*1.08+112)))),255],pix(img,i+dx,j+dy))
  }
  return img
}

const atlas=png(240,192)
for(const [col,id] of ids.entries()){
  const variants=sources.map((source,i)=>{
    if(i===0 && col===0)source={...sources[1],top:390,bottom:793}
    if(i===1 && [1,2,4].includes(col))source={...sources[0],top:322,bottom:620}
    if(i===2 && col===0)source={...sources[0],top:620,bottom:1024}
    return tile(source.sheet,bounds(source,col),col)
  })
  reduce(variants,46)
  for(const [row,p] of variants.entries()){
    PNG.bitblt(p,atlas,0,0,48,48,col*48,row*48)
    save('out/'+ 'ABC'[row]+'-'+id+'.png',p)
  }
  const n=[0,24,32,45,34][col]
  PNG.bitblt(col?old:read('src/novice.png'),atlas,n%12*48,Math.floor(n/12)*48,48,48,col*48,144)
}
save('out/sheet.png',atlas)
const uri=file=>'data:image/png;base64,'+fs.readFileSync(file).toString('base64')
if(fs.existsSync("board.html")){
  const html=fs.readFileSync('board.html','utf8').replace('@@SPRITES@@',uri('out/sheet.png'))
    .replace('@@HALL@@',uri('src/battle.png')).replace('@@ITEMS@@',uri('src/treasury.png'))
  fs.writeFileSync('out/index.html',html)
}

// Reverse study. Only the swordsman changes. Each reference keeps its original pixels.
const hero=read('src/hero.png'), heroes=png(240,48)
PNG.bitblt(atlas,heroes,0,144,48,48,0,0)
const set=Array.from({length:4},(_,i)=>{
  const top=i<2?0:596
  const source={sheet:hero,xs:[0,620,hero.width],top,bottom:top?hero.height:596}
  return tile(hero,bounds(source,i%2),0,43)
})
reduce(set,76)
set.forEach((p,i)=>{
  PNG.bitblt(p,heroes,0,0,48,48,48*(i+1),0)
  save('out/hero-'+(i+1)+'.png',p)
})
save('out/heroes.png',heroes)
const comparison=fs.readFileSync('hero.html','utf8')
  .replace('@@HEROES@@',uri('out/heroes.png')).replace('@@SPRITES@@',uri('out/sheet.png'))
  .replace('@@HALL@@',uri('src/battle.png')).replace('@@ITEMS@@',uri('src/treasury.png'))
fs.writeFileSync('out/hero.html',comparison)
