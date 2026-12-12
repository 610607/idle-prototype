// Read only the unregistered model. The catalog's marks are held out for comparison.
const assert=require('node:assert/strict')
const {rest,size}=require('./standard.js')
const {boxes,regions,inside,protectedAt}=require('./guides.cjs')
const {sample}=require('../../sample.cjs')
const median=ns=>ns.slice().sort((a,b)=>a-b)[Math.floor(ns.length/2)]
const rgb=c=>[c>>>24,c>>>16&255,c>>>8&255]
const skin=c=>{
  const [r,g,b]=rgb(c)
  return (c&255)&&r>=152&&g>=85&&b>=72&&r-g>5&&r-b>8&&g>b*.86&&r-g<130
}
const color=(img,x,y)=>x<0||y<0||x>=size||y>=size?0:img.data.readUInt32BE(4*(x+y*size))
const range=(a,b)=>Array.from({length:b-a+1},(_,i)=>i+a)
function estimate(img,covered=false){
  assert(img.width===size&&img.height===size,'Expected 48 px model')
  const [cx,cy]=rest.neck
  // Find the lower cheek in a small band above the shoulders, ignoring outer hair.
  const rows=range(cy-6,cy+5).map(y=>{
    const xs=range(cx-1,cx+15).filter(x=>skin(color(img,x,y)))
    return {xs,y,right:xs.at(-1)}
  })
  const cheeks=rows.filter(r=>r.y>=cy-3&&r.y<=cy+1&&r.xs.length>=4)
  const right=median(cheeks.map(r=>r.right))
  if(right==null)return {anchors:null,confidence:'review',reasons:['noCheek']}
  const widths=rows.map(r=>r.xs.filter(x=>x>=right-7&&x<=right+1).length)
  const candidates=[]
  for(let i=5;i<rows.length-1;i++){
    const y=rows[i].y
    const lower=widths[i]+widths[i+1]
    const upper=widths[i-2]+widths[i-1]
    const dark=range(right-6,right).filter(x=>Math.max(...rgb(color(img,x,y)))<95).length
    candidates.push({y,score:upper-lower+dark*.45-Math.abs(y-(cy+2))*.9})
  }
  const best=candidates.sort((a,b)=>b.score-a.score)[0]
  const eyeBand=rows.slice(0,4).flatMap(r=>r.xs.filter(x=>x>right-8&&x<=right+1))
  const sole=range(0,size-1).filter(x=>color(img,x,rest.root[1]-1)&255)
  const axis=sole.length?(sole[0]+sole.at(-1))/2:null
  const reasons=[]
  if(covered)reasons.push('covered')
  if(axis==null||sole.length<4||sole.at(-1)-sole[0]<8)reasons.push('noSupport')
  // The feet bracket the torso, the cheek lies forward of it. Reduce the
  // influence of either cue on asymmetric poses and very broad silhouettes.
  const jaw=best.y,neck=Math.round(((axis??cx+1)+(right-8)+(cx+1))/3)
  if(axis!=null&&Math.abs(axis-(right-8))>3)reasons.push('conflict')
  if(cheeks.length<3||eyeBand.length<5)reasons.push('weakCheek')
  if(best.score<6||best.y===cy-1||best.y===cy+4)reasons.push('weakJaw')
  if(Math.max(...cheeks.map(r=>r.right))-Math.min(...cheeks.map(r=>r.right))>2)reasons.push('unstableEdge')
  if(Math.abs(neck-cx-1)>3)reasons.push('offAxis')
  return {anchors:[neck,jaw],confidence:reasons.length?'review':'candidate',reasons,
    support:axis,cheekRows:cheeks.length,edge:right,contrast:+best.score.toFixed(2)}
}
// Standard face window, clipped to real G pixels. Keep dark lines in the
// interior, but do not pull a detached side lock into the face.
function faceWindow(head){
  const [x,y]=rest.brow,[,neck]=rest.neck
  const rows=[]
  for(let v=y-1;v<=neck+1;v++){
    const line=head.face.filter(([u,w])=>w===v&&u>=x-1&&u<=x+7)
    const skinXs=line.filter(p=>skin(p[2])).map(p=>p[0])
    const min=skinXs.length?Math.min(...skinXs):x
    const xs=line.filter(([u])=>u>=min||protectedAt(u,v)).map(p=>p[0])
    if(xs.length)rows.push([v,Math.min(...xs),Math.max(...xs)])
  }
  return rows
}
// Use the darkest horizontal lash line to locate the eyes. A rectangular
// crop of the whole brow would bake strands into a removable fringe.
// Keep the iris intact even if its hue is identical to the actor's hair.
function featureWindow(head){
  const [x,y]=rest.brow
  const scores=range(y+1,y+3).map(v=>{
    const line=head.face.filter(([u,w])=>w===v&&u>=x-1&&u<=x+2)
    return {v,n:line.filter(p=>Math.max(...rgb(p[2]))<100).length}
  })
  const {v:lash,n}=scores.sort((a,b)=>b.n-a.n)[0]
  assert(n>=2,'Review eye line '+head.id)
  return faceWindow(head).filter(([v])=>v>=lash-1).map(([v,l,r])=>{
    if(v<lash)return [v,lash===y+3?x-2:x,Math.min(x+3,r)]
    if(v<=lash+2)return [v,x-2,Math.min(x+3,r)]
    return [v,l,Math.min(x+5,r)]
  })
}
function scorePlacement(slot,box,pixels,ref=boxes[slot]){
  const [l,t,w,h]=box
  let hit=0,contact=0,outline=0
  for(const [u,v] of pixels){
    const x=u+l,y=v+t
    if(slot!=='scalp'&&protectedAt(x,y))hit++
    if(inside(regions.roots,x,y)||inside(regions.temple,x,y))contact++
    if(x<2||y<1||x>43||y>36)outline++
  }
  const distance=Math.abs(l-ref[0])+Math.abs(t-ref[1])+Math.abs(w-ref[2])+Math.abs(h-ref[3])
  const root=['crown','bangs','pin','cap'].includes(slot)&&(!contact||distance>4)
  return {hit,outline,cost:100*(hit+outline)+distance+(root?200:0)}
}
// Retry small translations and two neighbouring sampling widths. Never
// silently change a fixed box. Alpha comes from actual chroma-key sampling.
function fitBox(slot,src,rect,start=boxes[slot],target=boxes[slot]){
  assert(start&&rect[2]>0&&rect[3]>0,'Invalid source '+slot)
  const [x,y,width,height]=start
  let best
  for(const dw of [0,-1,1]){
    const w=width+dw
    const layer=sample(src,rect,w,height,{focus:.27,contrast:1.1}),pixels=[]
    for(let v=0;v<height;v++)for(let u=0;u<w;u++)if(color(layer,u,v)&255)pixels.push([u,v])
    if(pixels.length<w*height*.3)continue
    for(const dy of [0,-1,1,-2,2])for(const dx of [0,-1,1,-2,2]){
      const box=[x+dx,y+dy,w,height],score=scorePlacement(slot,box,pixels,target)
      if(!best||score.cost<best.cost)best={box,...score}
    }
  }
  assert(best&&best.cost<100,'Review placement '+slot)
  return best.box
}
module.exports={estimate,faceWindow,featureWindow,fitBox,scorePlacement,skin,rgb}
