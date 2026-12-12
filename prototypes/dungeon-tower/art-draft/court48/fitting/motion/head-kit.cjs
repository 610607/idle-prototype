// Register a complete head in the same local coordinate space as other attachments.
// The face window belongs to the G identity. Garments never participate in sampling.
const assert=require('node:assert/strict')
const {read,boxes,sample}=require('../../sample.cjs')
const {reduce}=require('../../palette.cjs')
const {rest,mounts}=require('./standard.js')
const {get}=require('./parts.cjs')
const mannequin=require('./mannequin.cjs')
const {fitBox,faceWindow,featureWindow}=require('./estimate.cjs')
const guides=require('./guides.cjs')
const {layers:select}=require('./skeleton.js')
// Shared only inside a single batch read. A subsequent import rechecks
// hashes and creates new source objects, even if the path is the same.
const decoded=new WeakMap()
function sheet(source,rows,cols,adaptive){
  const key=[rows,cols,adaptive].join('/')
  if(!decoded.has(source)){
    const src=read(source.output)
    decoded.set(source,{src,key,all:boxes(src,rows,cols,{adaptive})})
  }
  const entry=decoded.get(source)
  assert.equal(entry.key,key,'Conflicting grid for shared sheet')
  return entry
}
const grid=n=>Number.isInteger(n)&&n>=1&&n<=48
const coordinate=n=>Number.isInteger(n)&&n>=0&&n<48
function checkBox(box){
  assert(box?.length===4&&box.every(coordinate)&&box[2]&&box[3]&&
    box[0]+box[2]<=48&&box[1]+box[3]<=48,'Invalid head box')
}
function sampleParts(src,rects,config,cells,slots){
  const {order}=config
  const layers=slots.map(slot=>{
    const [,,w,h]=cells[slot],rect=rects[order.indexOf(slot)]
    assert(rect[2]>0&&rect[3]>0,'Empty cell '+slot)
    return sample(src,rect,w,h,{focus:.27,contrast:1.1})
  })
  // A reviewed palette is immutable. Otherwise reduce each component on
  // its own so adding a hat to a batch cannot change the skin or hair.
  if(config.palette){
    assert(config.palette.length&&config.palette.every(c=>/^[0-9a-f]{6}$/.test(c)),'Invalid skin palette')
    reduce(layers,48,config.palette.map(c=>Array.from(Buffer.from(c,'hex'))))
  }else for(const layer of layers)reduce([layer],48)
  return layers
}
module.exports=function register(art,originals,{config,source,far}){
  const {owner,rows,cols,order,row,styles,defaultStyle}=config
  const shared=row!==undefined
  if(shared)assert(Number.isInteger(row)&&row>=0&&row<rows,'Invalid identity row')
  const cells={...config.cells}
  const head=art.heads.find(h=>h.id===owner)
  assert(head&&!head.kit,'Unknown or duplicate kit owner '+owner)
  assert(grid(rows)&&grid(cols)&&order.length===(shared?1:rows)*cols,'Invalid kit grid')
  const slots=order.filter(k=>k!==null)
  assert(slots.includes('scalp')&&slots.length===new Set(slots).size&&
    slots.length===Object.keys(cells).length,'Missing or duplicate kit slots')
  const {src,all}=sheet(source,rows,cols,shared)
  const rects=shared?all.slice(row*cols,(row+1)*cols):all
  for(const slot of slots){
    assert(['scalp','crown','sideburn','bangs','ear','pin','cap','farLock'].includes(slot),'Invalid slot '+slot)
    const spec=cells[slot]
    if(spec==='auto'||spec?.auto){
      if(spec?.auto)checkBox(spec.auto)
      cells[slot]=fitBox(slot,src,rects[order.indexOf(slot)],spec.auto,shared?spec.auto:undefined)
    }
    checkBox(cells[slot])
  }
  const faceRows=config.faceRows==='features'?featureWindow(head):config.faceRows==='auto'?faceWindow(head):config.faceRows
  assert(faceRows.length&&faceRows.every(r=>r.length===3&&r.every(coordinate)&&r[1]<=r[2]),'Invalid face window')
  const guide=mannequin()
  for(const sheet of [source,far].filter(Boolean)){
    const ref=read(sheet.refs[0])
    assert(ref.width===guide.width&&ref.height===guide.height&&guide.data.equals(ref.data),'Mannequin mismatch')
    for(const [i,key] of (sheet.guides??[]).entries()){
      const extra=read(sheet.refs[i+2]),expected=guides.large(key)
      assert(extra.width===expected.width&&extra.height===expected.height&&extra.data.equals(expected.data),'Guide mismatch '+key)
    }
  }
  const ref=read(source.refs[1])
  const g=originals[art.heads.indexOf(head)]
  // The G strip uses the same order as the rows in the generated sheet.
  const scale=ref.height/48
  assert(Number.isInteger(scale)&&ref.width===ref.height*(shared?rows:1),'Invalid G strip')
  const start=(row??0)*ref.height
  for(let y=0;y<48;y++)for(let x=0;x<48;x++){
    const c=get(g,x,y)
    const pixel=ref.data.readUInt32BE(4*(y*scale*ref.width+x*scale+start))
    if(shared||c&255)assert.equal(pixel,c,'G style mismatch '+owner)
  }
  const kit=head.kit={}
  head.styles=styles
  assert(Object.hasOwn(styles,defaultStyle),'Unknown default style')
  head.defaultStyle=defaultStyle
  const palette=[...new Set(head.face.map(p=>p[2]))]
  const rgb=c=>[c>>>24,c>>>16&255,c>>>8&255]
  const dist=(a,b)=>rgb(a).reduce((n,c,i)=>n+(c-rgb(b)[i])**2,0)
  const match=c=>palette.reduce((a,b)=>dist(c,a)<dist(c,b)?a:b)
  function bind(slot,[x,y,w,h],pixels){
    const id=owner+'-'+slot,joint=mounts[slot],[bx,by]=rest[joint]
    assert(!art.accessories[id] && pixels.length>0,id)
    kit[slot]=id
    art.accessories[id]={id,owner,slot,joint,offset:[x-bx,y-by],w,h,pixels}
  }
  const layers=sampleParts(src,rects,config,cells,slots)
  slots.forEach((slot,i)=>{
    const box=cells[slot]
    const [,,w,h]=box,pixels=[]
    for(let y=0;y<h;y++)for(let x=0;x<w;x++){
      const c=get(layers[i],x,y)
      if(c&255)pixels.push([x,y,['pin','cap'].includes(slot)?c:match(c)])
    }
    assert(pixels.length>w*h*.3,slot)
    bind(slot,box,pixels)
  })
  // Preserve a signature ornament from the registered G head without
  // carrying a second ear or the rest of that hairstyle into the new kit.
  if(config.pinFromG){
    assert(!kit.pin,'Duplicate pin source')
    checkBox(config.pinFromG)
    const [x,y]=config.pinFromG
    const pixels=head.face.filter(([u,v])=>guides.inside(config.pinFromG,u,v))
      .map(([u,v,c])=>[u-x,v-y,c])
    bind('pin',config.pinFromG,pixels)
  }
  // One source cell can supply both animal ears. Resample at the far
  // ear's own perspective size, then reflect it behind the scalp.
  if(config.mirrorEar){
    assert(kit.ear,'Missing ear source')
    checkBox(config.mirrorEar)
    const [,,w,h]=config.mirrorEar
    const layer=sample(src,rects[order.indexOf('ear')],w,h,{focus:.27,contrast:1.1})
    const pixels=[]
    for(let y=0;y<h;y++)for(let x=0;x<w;x++){
      const c=get(layer,x,y)
      if(c&255)pixels.push([w-1-x,y,match(c)])
    }
    bind('farEar',config.mirrorEar,pixels)
  }
  // The temple belongs to the head, not the length of the hanging lock.
  // Use G pixels in a taper from the brow to the front of the ear. A kit
  // with a separate generated sideburn cell bypasses this extraction.
  if(config.sideburnSource!=null){
    assert(config.sideburnSource==='g'&&!kit.sideburn,'Duplicate or unknown temple source')
    const box=guides.boxes.sideburn,[x,y,w,h]=box
    const pixels=[]
    for(const [u,v,c] of head.face){
      if(!guides.inside(box,u,v))continue
      const i=u-x,j=v-y
      const inset=Math.max(0,Math.min(w-2,Math.round((j-3)*.75)))
      if(i>=inset&&!(j>=h-2&&i===w-1))pixels.push([i,j,c])
    }
    bind('sideburn',box,pixels)
  }
  // The far temple needs an uncut root even with the bangs removed.
  if(far){
    const {rows,cols,index,mirror}=config.far
    assert(grid(rows)&&grid(cols)&&Number.isInteger(index)&&index>=0&&index<rows*cols,'Invalid far lock cell')
    const locks=read(far.output),rect=boxes(locks,rows,cols)[index],pixels=[]
    const box=config.far.box==='auto'?fitBox('farLock',locks,rect):config.far.box
    checkBox(box)
    const [,,w,h]=box
    const lock=sample(locks,rect,w,h,{focus:.27})
    for(let y=0;y<h;y++)for(let x=0;x<w;x++){
      const c=get(lock,x,y)
      if(c&255)pixels.push([mirror?w-1-x:x,y,match(c)])
    }
    bind('farLock',box,pixels)
  }
  const feature=head.face.filter(([u,v])=>faceRows.some(([row,l,r])=>v===row&&u>=l&&u<=r))
  assert(feature.length&&faceRows.every(([row])=>feature.some(p=>p[1]===row)),'Empty G face window')
  const xs=feature.map(p=>p[0]),ys=feature.map(p=>p[1])
  const left=Math.min(...xs),top=Math.min(...ys)
  bind('features',[left,top,Math.max(...xs)-left+1,Math.max(...ys)-top+1],
    feature.map(([u,v,c])=>[u-left,v-top,c]))
  head.pony=head.rear?.some(id=>art.accessories[id].slot==='backHair')??false
  const reserved=['g','sheet','frames','kit','original','portrait','face','hair','fringe','throat','constructor']
  for(const [key,style] of Object.entries(styles)){
    assert(/^[a-z][a-z0-9-]*$/.test(key)&&!reserved.includes(key)&&style.label?.trim(),'Invalid preset '+key)
    select(head,style.layers)
    if(style.lock)assert(head.locks?.[style.lock],'Missing near lock '+key)
    assert(Object.keys(style).every(k=>['label','layers','lock'].includes(k)),'Invalid preset fields')
  }
}

module.exports.sampleParts=sampleParts
