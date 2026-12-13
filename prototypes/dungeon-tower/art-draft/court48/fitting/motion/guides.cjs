// Standard registration space, before stance offsets and canvas padding.
// The same regions are consumed by sampling, pre-composite QA and ImageGen.
const {rest,size}=require('./standard.js')
const {png,save}=require('../../sample.cjs')
const fs=require('node:fs')
const [bx,by]=rest.brow,[nx,ny]=rest.neck,[cx,cy]=rest.chest
const boxes={
  scalp:[bx-10,by-9,18,19],crown:[bx-13,by-11,23,20],bangs:[bx-9,by-9,19,13],
  sideburn:[bx-6,by-3,5,9],ear:[bx-14,by,11,7],cap:[bx-15,by-14,27,13],pin:[bx-14,by-10,10,9],
  farLock:[bx+7,by-4,5,18],frontHair:[bx-5,by+4,5,15],backHair:[bx-22,by-13,19,33]
}
const regions={
  eyes:[bx,by,6,4],mouth:[bx+2,by+5,4,2],jaw:[nx+1,ny-2,9,3],
  collar:[nx-2,ny,5,3],plate:[cx-6,cy-4,12,6],
  roots:[bx-12,by-10,17,9],temple:[bx-7,by-2,7,10]
}
const inside=([l,t,w,h],x,y)=>x>=l&&x<l+w&&y>=t&&y<t+h
const protectedAt=(x,y)=>inside(regions.eyes,x,y)||inside(regions.mouth,x,y)
const colors={ink:0x302b49ff,shadow:0x847cafff,body:0xbfbadaff,head:0xe6dff6ff,
  collar:0xffd17cff,near:0x6cdcc4ff,far:0x768ce2ff,front:0xfc8da5ff,hand:0xffbc70ff}
const names={body:'全身人台',scalp:'无发头底',face:'五官保护区',hair:'头发分区',armor:'服装覆盖',action:'前臂遮挡'}
function guide(key){
  if(!Object.hasOwn(names,key))throw Error('Unknown guide '+key)
  const p=png(size)
  const dot=(x,y,c)=>p.data.writeUInt32BE(colors[c],4*(y*size+x))
  const rect=([x,y,w,h],c)=>{for(let j=0;j<h;j++)for(let i=0;i<w;i++)dot(x+i,y+j,c)}
  const oval=(x,y,w,h,c)=>{
    for(let j=-h;j<=h;j++)for(let i=-w;i<=w;i++)if((i/w)**2+(j/h)**2<=1)dot(x+i,y+j,c)
  }
  const line=([x,y],[u,v],r,c)=>{
    const n=Math.max(1,Math.abs(x-u),Math.abs(y-v))
    for(let i=0;i<=n;i++)oval(Math.round(x+(u-x)*i/n),Math.round(y+(v-y)*i/n),r,r,c)
  }
  const limb=(a,b,c)=>{line(a,b,3,'ink');line(a,b,2,c)}
  const hand=(xy,c)=>{oval(...xy,3,3,'ink');oval(...xy,2,2,c)}
  const skull=()=>{
    oval(bx-2,by-1,10,9,'ink');oval(bx,by+4,8,6,'ink')
    oval(bx-2,by-1,9,8,'head');oval(bx,by+4,7,5,'head')
  }
  const full=['body','armor','action'].includes(key)
  if(full){
    for(const foot of [rest.leadFoot,rest.rearFoot]){
      const [fx,fy]=foot,boot=[fx,fy-3]
      limb(rest.pelvis,boot,foot===rest.rearFoot?'body':'shadow')
      rect([fx-3,fy-3,8,4],'ink');rect([fx-2,fy-2,6,2],'body')
    }
    const far=key==='action'?[cx+17,cy]:rest.farHand
    limb(rest.farShoulder,far,'far');hand(far,'far')
    oval(cx,cy+2,8,8,'ink');oval(cx,cy+2,7,7,'body')
    rect([nx-2,ny-2,5,6],'shadow')
    for(const xy of [rest.nearShoulder,rest.farShoulder])oval(...xy,4,4,'shadow')
    if(key==='armor'){
      rect(regions.plate,'near')
      for(const [x,y] of [rest.nearShoulder,rest.farShoulder])oval(x,y-1,4,3,'far')
    }
  }
  if(key==='hair'){
    const [x,y]=boxes.backHair
    oval(x+8,y+12,7,10,'far');line([x+6,y+12],[x+4,y+27],4,'far')
    line([bx+8,by-3],[bx+10,by+12],2,'far')
  }
  skull()
  if(full){
    const elbow=[nx-6,cy+4],wrist=key==='action'?[nx+6,cy-1]:rest.nearHand
    limb(rest.nearShoulder,elbow,'shadow')
    if(key==='action')line([bx-5,by+2],[nx+2,cy+4],2,'front')
    limb(elbow,wrist,'near');hand(wrist,'hand')
    if(key==='armor')rect(regions.collar,'collar')
    if(key==='body')for(const id of ['neck','brow','chest','pelvis'])oval(...rest[id],1,1,'collar')
  }
  if(key==='hair'){
    oval(bx-5,by-5,9,7,'shadow');line([bx-9,by-6],[bx-8,by+3],4,'shadow')
    line([bx-6,by-5],[bx+5,by-7],3,'near')
    for(let i=0;i<3;i++)line([bx-3+4*i,by-5],[bx-5+4*i,by-2-i],2,'near')
    line([bx-5,by+1],[bx-3,by+15],2,'front')
    line([bx-5,by-2],[bx-3,by+5],2,'hand')
    oval(bx-9,by-7,2,2,'collar')
  }
  if(key==='face'){
    rect(regions.jaw,'shadow');rect(regions.eyes,'near');rect(regions.mouth,'front')
    rect(regions.collar,'collar')
  }
  return p
}
function large(key){
  const p=guide(key),scale=12,o=png(size*scale)
  for(let y=0;y<o.height;y++)for(let x=0;x<o.width;x++)
    o.data.writeUInt32BE(p.data.readUInt32BE(4*(Math.floor(y/scale)*size+Math.floor(x/scale)))||0x80ff00ff,4*(y*o.width+x))
  return o
}
function dump(dir){
  fs.mkdirSync(dir,{recursive:true})
  for(const id of Object.keys(names)){
    save(dir+'/'+id+'.png',guide(id))
    save(dir+'/'+id+'-ref.png',large(id))
  }
  fs.writeFileSync(dir+'/regions.json',JSON.stringify({version:1,size,rest,names,boxes,regions,colors},null,2)+'\n')
}
if(require.main===module)dump('out/guides')
module.exports={guide,large,names,boxes,regions,inside,protectedAt,dump}
