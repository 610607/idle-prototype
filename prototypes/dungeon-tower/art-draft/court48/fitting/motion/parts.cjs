// Offline cutout experiment. All coordinates in the output are native game pixels.
const fs = require('node:fs')
const assert = require('node:assert/strict')
const {png, read, save, pix, boxes, sample} = require('../../sample.cjs')
const {reduce} = require('../../palette.cjs')
const out = 'out/motion'
const {size:W,rest}=require('./standard.js')
const [cx,collar]=rest.neck, floor=rest.root[1]
const sheets = [...require('../batches.json'), {
  file:'wings', rows:2, cols:2, cells:[
    ['body','wing','翼肩甲'], ['body','fur','雪绒袍'],
    ['cape','ruby','绯红'], ['cape','sky','星蓝']
  ]
}]
// One-time separation of the two existing G masters. No per-costume or
// per-animation alignment. Beyond the ear, hair is placed behind the shoulder.
const identities = [
  {id:'xion', name:'希昂', profile:'compact',mouth:26,source:'novice', neck:21, jaw:25, ear:17},
  {id:'jade', name:'青羽', profile:'upright',mouth:29,source:'hunter', neck:22, jaw:26, ear:15, lock:33}
]
const get = (p,x,y)=>p.data.readUInt32BE(pix(p,x,y))
const set = (p,x,y,c)=>p.data.writeUInt32BE(c,pix(p,x,y))
const ink = 0x200f21ff
function separate({id,name,source,neck,jaw,ear,lock=48}) {
  const p = read('out/g/kind-'+source+'/body.png')
  const face=png(), hair=png(), fringe=png(), throat=png()
  const dx=cx-neck+1, dy=24-jaw
  for(let y=0;y<38;y++) for(let x=0;x<W;x++) {
    const c=get(p,x,y)
    if(!c) continue
    if(x<ear && y>=21) {
      if(y<=24 || (lock<W && y<=36 && (x<12 || y<29))) set(hair,x+dx,y+dy,c)
    } else if(x>=lock && y>=20 && y<=30) {
      set(fringe,x+dx,y+dy,c)
    } else if(y<jaw || (y===jaw && x>=neck && x<=neck+10)) {
      set(face,x+dx,y+dy,c)
    }
  }
  // Continue the jaw shadow only where the cut ends on a light cheek.
  for(let x=cx+2;x<cx+11;x++) {
    const y=jaw+dy, c=get(face,x,y)
    if((c>>>24)>145) set(face,x,y+1,ink)
  }
  // The stem sits under the jaw. Its base ends inside the socket, with
  // the lower lip of the collar drawn in front of it.
  const tone=get(p,neck+4,jaw-2)
  function shade(f) {
    return [24,16,8].reduce((color,k,j)=>{
      const v=(tone>>>k)&255
      return color+(Math.round(v*(f-[0,.18,.14][j]))*2**k)
    },255)
  }
  for(let y=22;y<=25;y++) {
    const row=y===25?[ink,shade(.61),shade(.79),ink,ink]:[ink,shade(.74),shade(.91),shade(.68),ink]
    row.forEach((c,i)=>set(throat,cx+i-2,y,c))
  }
  return {id,name,face,hair,fringe,throat,dx,dy}
}

// Register from the middle opening, ignoring all raised decoration on the sides.
// Find the first silhouette in the centre, then the largest dark run inside
// the rim at 7–9% of the remaining height, in the unscaled source.
function opening(src,[x,y,w,h]) {
  const at=(u,v)=>pix(src,x+u,y+v)
  let top=0
  for(;top<h*.25;top++){
    const k=at(Math.floor(w/2),top)
    if(src.data[k+1]<180 || src.data[k+2]>70) break
  }
  assert(top<h*.25,'Missing central neckline')
  const left=Math.floor(w*.32),right=Math.ceil(w*.68)
  let best=[]
  for(let i=7;i<=9;i++) {
    const v=top+Math.round((h-top)*i/100)
    let run=[]
    for(let u=left;u<right;u++) {
      const k=at(u,v)
      if(src.data[k]+src.data[k+1]+src.data[k+2] < 142) run.push(u)
      else run=[]
      if(run.length>best.length) best=run.slice()
    }
  }
  assert(best.length>w*.09 && best.length<w*.35,'Ambiguous opening')
  const scale=(floor-collar)/(h-top)
  const height=Math.round(scale*h),width=Math.round(scale*w*.88)
  const axis=Math.round((best[0]+best.at(-1))*width/(2*w)-.5)
  return {x:cx-axis,y:floor-height,width,height}
}
function pieces(extra=[],capesOnly=false) {
  const clothes=[],capes=[],heads=capesOnly?[]:identities.map(separate)
  for(const {file,rows,cols,cells,source} of [...sheets,...extra]) {
    if(capesOnly&&!cells.some(([type])=>type==='cape'))continue
    const src=source??read('fitting/'+(file==='wings'?'motion':'src')+'/'+file+'.png')
    const rects=boxes(src,rows,cols)
    for(const [i,[type,id,name]] of cells.entries()) {
      const rect=rects[i]
      if(type==='head'||capesOnly&&type!=='cape') continue
      const cape=type==='cape'
      const reg=cape?{x:2,y:25,width:21,height:19}:opening(src,rect)
      const {x,y,width,height}=reg
      const layer=sample(src,rect,width,height,{x,y,focus:.238,contrast:1.16})
      reduce([layer],48)
      if(cape) capes.push({id,name,layer})
      else {
        assert(y>=19 && y<=collar && x>4 && x+width<40)
        clothes.push({id,name,layer})
      }
    }
  }
  return {heads,clothes,capes}
}
function exportParts({heads,clothes,capes}) {
  fs.mkdirSync(out,{recursive:true})
  for(const head of heads) for(const part of ['face','hair','fringe','throat'])
    save(out+'/'+head.id+'-'+part+'.png',head[part])
  for(const {id,layer} of [...clothes,...capes]) save(out+'/'+id+'.png',layer)
}
module.exports={pieces,exportParts,out,get,set,cx,collar,floor,identities}
