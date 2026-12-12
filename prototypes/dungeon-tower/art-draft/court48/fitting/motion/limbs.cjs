// Bake a single limb convention for all outfits on the same mannequin.
const assert=require('node:assert/strict')
const {get,cx,collar,floor}=require('./parts.cjs')
const ink=0x1b0c24ff
function colors(pixels) {
  const light=c=>(c>>>24)+2*((c>>>16)&255)+((c>>>8)&255)
  const shades=pixels.map(p=>p[2]).filter(c=>light(c)>140).sort((a,b)=>light(a)-light(b))
  assert(shades.length>=4,'Insufficient material samples')
  return [ink,...[.14,.49,.86,.97].map(f=>shades[Math.floor(f*shades.length)])]
}
function split({layer,id,name},all) {
  const band=all.filter(([,v])=>v>=32 && v<=35)
  const left=Math.min(...band.map(([x])=>x)),right=Math.max(...band.map(([x])=>x))
  const sleeve=colors(band.filter(([x])=>x<=left+5))
  const glove=colors(band.filter(([x])=>x>=right-4))
  // Hold onto the glove highlight without picking up nearby belt gilding.
  const white=glove[4]
  const tint=f=>[24,16,8].reduce((c,k)=>c+Math.round(((white>>>k)&255)*f)*2**k,255)
  glove[1]=tint(.45)
  glove[2]=tint(.78)
  glove[3]=tint(.93)
  // Register each sole independently. At skirt height stop when a continuous
  // hem crosses the middle. Skirts are never attached to a moving boot.
  const feet=[-1,1].map(sign=>{
    const edge=all.filter(([u,v])=>v===floor-1 && sign*(u-cx)>0).map(p=>p[0])
    assert(edge.length>=2,'No sole on '+id)
    return Math.floor((Math.min(...edge)+Math.max(...edge))/2)
  })
  let bootTop=42
  while(bootTop>39 && [-1,0,1].some(dx=>!get(layer,cx+dx,bootTop-1))) bootTop--
  const b={id,name,feet,bootTop,sleeve,glove,cuff:[],torso:[],chest:[],rim:[],lead:[],rear:[],icon:all}
  for(const pixel of all) {
    const [u,v,c]=pixel
    if(v>=bootTop) {
      b[u<cx?'rear':'lead'].push(pixel)
    } else if(v<=31){
      b.chest.push(pixel)
    } else if(v<=36 && (u<=left+5 || u>=right-4)) {
      if(u<left+5 && v<=35) b.cuff.push([u-left-2,v-33,c])
      // Behind the old fist the tunic must have an edge, even in a full draw.
      if(u===left+5 || u===right-4) b.torso.push([u,v,ink])
      else if(u===left+4 || u===right-3) b.torso.push([u,v,sleeve[1]])
    } else b.torso.push(pixel)
    if(v>=collar && v<=collar+2 && Math.abs(u-cx)<=2) {
      const dark=(c>>>24)+((c>>>16)&255)+((c>>>8)&255) < 148
      if(v===collar+2 || !dark) b.rim.push(pixel)
    }
  }
  return b
}
module.exports=split
