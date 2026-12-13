const fs=require('node:fs')
const assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const {cast,render,base,ids,pack,tones}=require('../company/catalog.cjs')
const split=require('../../fitting/motion/limbs.cjs')
const out='out/company/battle'
fs.mkdirSync(out,{recursive:true})
function extract(image,mask=()=>true){
  const pixels=[]
  const src=Buffer.from(image)
  for(let i=0;i<2304;i++)if(src[i*4+3]&&mask(i))pixels.push([i%48,i/48|0,src.readUInt32BE(i*4)])
  return pixels
}
function head(face,hair){
  const t=[]
  const img=render('doll',{...base(face),hair,mode:'wig'},(i,k)=>t[i]=k)
  const h={id:cast[face].id,group:'company',hair:extract(img,i=>t[i]==='back'),
    face:extract(img,i=>t[i]&&t[i]!=='back'),fringe:[],throat:[]}
  return h
}
function suit(face,dress){
  const p=pack.doll[dress],tile=new PNG({width:48,height:48})
  // Rebuild the complete torso before covering it with a head. The hidden
  // portion of the throat must also follow the wearer's palette.
  for(const slot of ['cloth','arms','peg']){
    const layer=p[slot],shade=p[slot+'Index']
    for(let i=0;i<2304;i++){
      const offset=i*4
      if(!layer[offset+3])continue
      const tone=cast[face].tone
      const dyed=shade?.[offset+3] && (tone!==p.tone || slot!=='cloth')
      const pixel=dyed?[...tones[tone][shade[offset]/35],255]:layer.subarray(offset,offset+4)
      tile.data.set(pixel,offset+192)
    }
  }
  const b=split({layer:tile,id:cast[dress].id},extract(tile.data))
  delete b.icon
  return b
}
function bake(motion){
  const {gear,poses,items,clips,capes,accessories}=motion
  const heads=ids.flatMap(f=>ids.map(h=>head(f,h)))
  const clothes=ids.flatMap(f=>ids.map(d=>suit(f,d)))
  const hats=['jade-pin','jade-cap'].map(id=>accessories[id])
  assert(hats.every(Boolean))
  const safe=ids.map(f=>['doll','bust'].map(v=>extract(pack[v][f].safe).map(([x,y])=>48*y+x)))
  const data={heads,clothes,capes,items,poses,clips,gear,hats,safe,cast}
  const overlays=require('./overlays.cjs').compile(data)
  if(Object.keys(overlays).length)data.overlays=overlays
  fs.writeFileSync(out+'/library.json',JSON.stringify(data))
  return data
}
// Share only the motion tracks, capes and ornaments. The two historical
// character kits and their intermediate out/g images are not build inputs.
function equipment(){
  const {read,boxes}=require('../../sample.cjs')
  const {pieces,get}=require('../../fitting/motion/parts.cjs')
  const {compile}=require('../../fitting/motion/compile.cjs')
  const {sampleParts}=require('../../fitting/motion/head-kit.cjs')
  const {mounts,rest}=require('../../fitting/motion/standard.js')
  const config=require('../../fitting/motion/attachments/jade.json')
  const request=require('../../fitting/motion/attachments/jade-request.json')
  const src=read('fitting/motion/attachments/'+request.output)
  const rects=boxes(src,config.rows,config.cols)
  const slots=config.order.filter(Boolean)
  const layers=sampleParts(src,rects,config,config.cells,slots)
  const accessories={}
  for(const slot of ['pin','cap']){
    const [x,y,w,h]=config.cells[slot],joint=mounts[slot],[bx,by]=rest[joint]
    const owner=config.owner,id=owner+'-'+slot,layer=layers[slots.indexOf(slot)]
    const pixels=[]
    for(let v=0;v<h;v++)for(let u=0;u<w;u++){
      const c=get(layer,u,v)
      if(c&255)pixels.push([u,v,c])
    }
    accessories[id]={id,owner,slot,joint,offset:[x-bx,y-by],w,h,pixels}
  }
  return {...compile(pieces([],true),true),accessories}
}
if(require.main===module)bake(equipment())
module.exports={out,bake}
