// Calibrations are in the native 48px frame. Search in the original sheet,
// before the area sampler and the palette reducer average a thin seam away.
const assert = require('node:assert/strict')
const {pix} = require('../sample.cjs')
const regions = require('./regions.json')
const mix = (a,b,t) => a.map((c,i)=>Math.round(c+(b[i]-c)*t))
const light = ([r,g,b]) => (r+2*g+b)/4
const rgb = (image,x,y) => {
  const k=pix(image,x,y)
  return Array.from(image.data.subarray(k,k+3))
}

// In a grin the dark upper arc, the light tooth and its outline occupy
// adjacent rows. Sample extrema on the original arc instead of averaging them.
function teeth(type,[x,y,n,rise],source,tile){
  for(let i=0;i<n;i++){
    const center=y+rise*i/(n-1)
    const colors=[]
    for(let u=0;u<6;u++)for(let v=-3;v<=5;v++){
      colors.push(source(x+i+(u+.5)/6,center+v/6))
    }
    colors.sort((a,b)=>light(a)-light(b))
    const shade=colors[1],white=colors.at(-2)
    const j=Math.floor(center)
    function tint(row,color,t){
      const k=pix(tile,x+i,row)
      assert.equal(tile.data[k+3],255)
      tile.data.set(mix(rgb(tile,x+i,row),color,t),k)
    }
    if(type==='teeth'){
      const gap=i%2===1
      tint(j,shade,gap ? .91 : .64)
      if(gap){
        tint(j-1,shade,.76)
        tint(j+1,shade,.62)
      }
    }else{
      const edge=i===0||i===n-1
      tint(j,shade,edge ? .83 : .64)
      if(!edge && (type==='grin'||i===1))tint(j+1,white,.94)
    }
  }
}

function restore(id,body,tile,[sheet,[sx,sy,w,h]]){
  const spec=regions[id]
  assert(spec,'Unreviewed character: '+id)
  if(typeof spec==='string')return
  const scale=(body?43:47)/Math.max(w,h)
  const W=Math.round(w*scale), H=Math.round(h*scale)
  const left=body?Math.max(1,20-Math.round(W/2)):Math.round((48-W)/2)
  const top=body?46-H:Math.floor((48-H)/2)
  const source=(u,v)=>rgb(sheet,sx+Math.floor((u-left)*w/W),sy+Math.floor((v-top)*h/H))
  if(spec.kind)return teeth(spec.kind,spec.cells[Number(body)],source,tile)
  const [x,y,n]=spec[Number(body)]
  const samples=[]
  // Reject hair, masks and silhouette edges. A mouth has light skin on both
  // sides of the stroke, including on green, blue and dark complexions.
  for(let i=0;i<n;i++){
    const ink=[]
    for(let k=0;k<7;k++){
      const u=x+i+(k+.5)/7
      let best
      for(let m=-7;m<=7;m++){
        const v=y+.5+m/7
        const color=source(u,v),above=source(u,v-.68),below=source(u,v+.68)
        const score=Math.min(light(above),light(below))-light(color)-Math.abs(m)*2
        if(score>16&&(!best||score>best.score))best={score,color,v}
      }
      if(best)ink.push(best)
    }
    ink.sort((a,b)=>b.score-a.score)
    if(ink.length) samples.push({...ink[Math.min(2,ink.length-1)],i})
  }
  const put=(u,v,color,t)=>{
    const k=pix(tile,u,v)
    assert.equal(tile.data[k+3],255,id+' outside face')
    const base=rgb(tile,u,v)
    assert(light(base)>55,id+' hits outline')
    tile.data.set(mix(base,color,t),k)
  }
  assert(samples.length>=n-1&&samples.length>=2,id+' weak stroke')
  // Keep a one-cell gap from a hard profile outline at native scale.
  const shift=light(rgb(tile,x+n,y))<75 ? -1 : 0
  const mid=samples[Math.floor(samples.length/2)]
  for(const {i,color,v} of samples){
    const raised=!body && i===0 && mid.v-v>.32
    if(raised)put(x+i+shift,y-1,color,.8)
    put(x+i+shift,y,color,raised ? .32 : .89)
  }
}

// Separate left-facing art. These original strokes span 1–3 cells.
// Each row stores the start column, output row and source heights.
const seams={
  37:[16,19,19.7,19.35,19.05],40:[16,20,20.35,20.05],
  41:[12,22,22.2,21.95],42:[14,20,20.9,20.65,20.35],
  43:[16,17,17.35,17.2],44:[10,23,23.55],45:[12,21,21.8,21.55],
  48:[17,22,22.75,22.5],50:[19,20,20.65,20.45,20.2]
}
function restoreForm(slot,tile,source,x0,y0,w,h){
  if(!seams[slot])return
  const [x,y,...heights]=seams[slot]
  const W=tile.width,H=tile.height,left=Math.floor((48-W)/2),top=47-H
  heights.forEach((v,i)=>{
    const colors=[]
    for(let a=0;a<5;a++)for(let b=-1;b<=1;b++){
      const u=x+i+(a+.5)/5
      const xx=x0+Math.floor((u-left)*w/W),yy=y0+Math.floor((v-top+b*.16)*h/H)
      colors.push(rgb(source,xx,yy))
    }
    colors.sort((a,b)=>light(a)-light(b))
    const k=pix(tile,x+i-left,y-top)
    assert.equal(tile.data[k+3],255)
    const base=rgb(tile,x+i-left,y-top)
    assert(light(base)>80)
    tile.data.set(mix(base,colors[1],.85),k)
  })
}
module.exports={restore,restoreForm}
