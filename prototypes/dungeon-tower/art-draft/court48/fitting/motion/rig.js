// Native pixel frames. Rigid head, neck and chest. Joint positions in game pixels.
function sway48(v,wind) {return Math.round(Math.max(0,v-22)*(2-wind)/15)}
const poseSolver48=typeof module==='object'?require('./skeleton.js'):Skeleton48
function animate48(art,look,clip,frame,inspect){
  return paint48(art,poseSolver48.solve(art,look,clip,frame),inspect)
}
function paint48({heads,clothes,capes,gear,shadows,items,accessories},{joints:j,pixel,clip,frame,attachments},inspect,layerOnly=false) {
  const {head,suit,cape,item,angle,wind,aim,legs,prone,effects}=pixel
  const {nearElbow,farElbow}=j
  const h=heads[head], b=clothes[suit]
  const x=j.chest.x-21,y=j.chest.y-30
  const hx=j.brow.x-25,hy=j.brow.y-15
  const hips=j.pelvis.x-20-x
  const {x:wx,y:wy}=j.nearHand,{x:gx,y:gy}=j.farHand
  const {x:ex,y:ey}=nearElbow
  const rgba=new Uint8ClampedArray(48*48*4)
  const buffer=new DataView(rgba.buffer)
  const dot=(u,v,c)=>{
    if(u<0 || v<0 || u>=48 || v>=48) throw Error('Outside cell at '+u+','+v)
    buffer.setUint32((v*48+u)*4,c)
  }
  const stamp=(part,dx=x,dy=y)=>{
    for(const [u,v,c] of part) dot(u+dx,v+dy,c)
  }
  const line=(u,v,a,d,r,c)=>{
    const n=Math.max(1,Math.abs(a-u),Math.abs(d-v))
    for(let i=0;i<=n;i++) {
      const tx=Math.round(u+(a-u)*i/n),ty=Math.round(v+(d-v)*i/n)
      for(let j=-r;j<=r;j++) for(let k=-r;k<=r;k++)
        if(r<2 || Math.abs(j)+Math.abs(k)<2*r) dot(tx+j,ty+k,c)
    }
  }
  const arm=(sx,sy,ex,ey,wx,wy)=>{
    const [ink,dark,mid,light]=b.sleeve
    line(sx,sy,ex,ey,2,ink)
    line(ex,ey,wx,wy,2,ink)
    line(sx,sy,ex,ey,1,dark)
    line(ex,ey,wx,wy,1,mid)
    line(ex,ey-1,wx,wy-1,0,light)
    dot(ex-1,ey,dark)
    dot(ex,ey+1,dark)
  }
  // Glove shapes point along the forearm. The thumb is on the inside of
  // the grip and the knuckle edge faces the motion, even for a high guard.
  const hand=(elbow,wrist,grip,side)=>{
    const dx=wrist.x-elbow.x,dy=wrist.y-elbow.y
    const vertical=Math.abs(dy)>Math.abs(dx)
    const sx=vertical?0:Math.sign(dx)||1,sy=vertical?Math.sign(dy):0
    const pattern=grip?[' 0030 ','024430','013330','012220',' 0000 ']:
      ['  00  ',' 0340 ','023340','012320',' 0110 ','  00  ']
    for(let v=0;v<pattern.length;v++)for(let u=0;u<pattern[v].length;u++){
      const z=pattern[v][u]
      if(z===' ')continue
      const a=u-2,q=(v-2)*side
      dot(wrist.x+sx*a-sy*q,wrist.y+sy*a+sx*q,b.glove[+z])
    }
  }
  const attachment=part=>{
    const a=accessories[part.id]
    for(const [u,v,c] of a.pixels){
      const drift=a.slot==='backHair'?sway48(v+2,wind):0
      dot(u+part.x+drift,v+part.y,c)
    }
  }
  const show=(...slots)=>{
    for(const slot of slots)if(attachments?.[slot])attachment(attachments[slot])
  }
  const face=()=>show('bangs','ear','sideburn','features','pin','cap')
  if(layerOnly){
    if(layerOnly===true){
      show('tail','wing','backHair','farLock','farEar','scalp','crown','frontHair')
      face()
    }else show(layerOnly)
    return rgba
  }
  show('tail','wing','backHair')
  const tool=item ? gear[item-1][angle] : null
  // Turn the head as a rigid pixel layer. The bent knees, feet, fabric
  // and two bracing arms have separate contact poses on the floor.
  if(prone){
    const {nearShoulder:ns,farShoulder:fs}=j
    if(cape)for(const [u,v,c] of capes[cape].pixels){
      const t=(v-25)/18
      dot(ns.x-4+Math.round(18*t),Math.min(45,Math.round(fs.y+5+(22-u)*.46)),c)
    }
    const headLayer=part=>{
      for(const [u,v,c] of part)dot(j.brow.x+v-15,j.brow.y+25-u,c)
    }
    headLayer(h.hair)
    arm(fs.x,fs.y,farElbow.x,farElbow.y,gx,gy)
    if(tool)stamp(tool.pixels,gx,gy)
    hand(farElbow,j.farHand,!!tool,-1)
    for(const side of [1,0]){
      const foot=side?j.leadFoot:j.rearFoot,knee=side?j.leadKnee:j.rearKnee
      arm(j.pelvis.x,j.pelvis.y,knee.x,knee.y,foot.x-3,foot.y)
      const boot=side?b.lead:b.rear
      for(const [u,v,c] of boot)dot(foot.x+v-45,foot.y+b.feet[side]-u,c)
    }
    for(const part of [b.torso,b.chest,b.rim])
      for(const [u,v,c] of part)dot(v,j.chest.y+21-u,c)
    arm(ns.x,ns.y,ex,ey,wx,wy)
    hand(nearElbow,j.nearHand,false,1)
    headLayer(h.face)
    headLayer(h.fringe)
    return rgba
  }
  if(cape){
    const {nearShoulder:ns,farShoulder:fs}=j
    const edge=capes[cape].pixels
    // The fabric fans from the two clasps. Keep the hem off the ground
    // when the wearer crouches, and carry shoulder roll into the folds.
    const pin=(a,d)=>line(a.x,a.y-1,d.x,d.y-1,1,b.sleeve[1])
    pin(ns,fs)
    for(const [u,v,c] of edge){
      const t=(v-25)/18,s=Math.min(1,Math.max(0,(u-14)/8))
      const top=ns.y+(fs.y-ns.y)*s
      const shift=(ns.x-14)*(1-s)+(fs.x-26)*s
      const du=Math.round(shift*(1-.8*t)-Math.max(0,18-u)*wind*t/29)
      const row=v+Math.round((top-30)*(1-t)+Math.min(1,y)*t-t*wind)
      dot(Math.max(1,u+du),Math.min(45,row),c)
    }
  }
  if(!attachments?.scalp)for(const [u,v,c] of h.hair) dot(u+hx+sway48(v,wind),v+hy,c)
  // Cast the nape's silhouette behind the collar. Never use an old G hair
  // contact mask on a bare scalp, or paint over a replacement breastplate.
  if(attachments?.crown){
    const {id,x:left,y:top}=attachments.crown
    const {pixels,h:height}=accessories[id]
    for(const [u,v] of pixels)if(v>=height-7&&left+u<=j.neck.x+1)
      for(let d=1;d<=4;d++)dot(left+u,top+v+d,0x041e21ff)
  }else if(!attachments?.scalp)stamp(shadows[hx-x][head][suit][wind])
  // Two opposite support phases. The planted sole remains on row 45.
  for(const side of [1,0]) {
    const {hip,ankle,tilt}=legs[side]
    const {x:knee,y:ky}=side?j.leadKnee:j.rearKnee
    const {x:tx,y:sole}=side?j.leadFoot:j.rearFoot
    const base=b.feet[side], boot=side?b.lead:b.rear
    const top=j.pelvis.y
    for(const r of [2,1]){
      const c=r===2?b.sleeve[0]:b.sleeve[1]
      line(hip,top,knee,ky,r,c)
      line(knee,ky,tx,ankle,r,c)
    }
    // Heel leaves first. The lifted foot then tips up before landing.
    for(const [u,v,c] of boot){
      const heel=tilt && (u-base)*tilt<-1 ? 1 : 0
      dot(u+tx-base,v+sole-45-heel,c)
    }
  }
  show('farLock')
  arm(j.farShoulder.x,j.farShoulder.y,farElbow.x,farElbow.y,gx,gy)
  stamp(b.cuff,farElbow.x,farElbow.y)
  for(const [u,v,c] of b.torso) if(v+y<=44) dot(u+x+(v>=35?hips:0),v+y,c)

  if(tool) {
    for(const [u,v,c] of tool.pixels) {
      if(aim && u===-5 && v>=-7 && v<=5) continue
      dot(u+gx,v+gy,c)
    }
    if(aim) {
      const nock=frame===4 ? gx-4 : wx
      const height=frame===4 ? gy : wy
      const thread=0xf8df9bff
      line(gx-5,gy-8,nock,height,0,thread)
      line(gx-5,gy+6,nock,height,0,thread)
      line(nock,height-1,46,gy-1,0,0xe8fcdaff)
    }
  }
  hand(farElbow,j.farHand,!!tool,-1)
  arm(j.nearShoulder.x,j.nearShoulder.y,ex,ey,wx,wy)
  stamp(b.cuff,ex,ey)
  stamp(b.chest)
  stamp(h.throat,j.neck.x-21,j.neck.y-24)
  stamp(b.rim)
  if(inspect) inspect(rgba)
  // Optional offline probes only. Snapshots must be taken before drawing
  // the next layer, since the face and arm can hide errors in the final RGBA.
  // The near lock covers the collar. The drawing hand crosses its tip.
  show('farEar','scalp','crown','frontHair')
  if(inspect?.beforeArm)inspect.beforeArm(rgba)
  if(aim) {
    line(ex,ey,wx,wy,2,b.sleeve[0])
    line(ex,ey,wx,wy,1,b.sleeve[2])
    line(ex,ey-1,wx,wy-1,0,b.sleeve[3])
    stamp(b.cuff,ex,ey)
  }
  hand(nearElbow,j.nearHand,aim,1)
  if(inspect?.afterArm)inspect.afterArm(rgba)
  if(effects && clip==='attack'){
    // Fit the accent between the shifted wrist and the right canvas edge.
    const pad=j.root.x-21
    const fit=u=>u+Math.round(pad*(47-u)/17)
    glint48(item,frame,(u,v,c)=>dot(fit(u),v,c),
      (u,v,a,d,r,c)=>line(fit(u),v,fit(a),d,r,c),items[item].track)
  }
  if(attachments?.scalp)face()
  else{
    stamp(h.face,hx,hy)
    stamp(h.fringe,hx,hy)
  }
  return rgba
}
// Short, optional strike accents, composited beneath the head.
function glint48(item,i,dot,line,track) {
  const white=0xfff9dfff
  const gold=({draw:0x77edcaff,cast:0xe0a3ffff,bless:0xffef88ff,fan:0xff99bbff,
    shoot:0x97d5ffff,sweep:0xff8044ff,bash:0xb4e4ffff})[track]??0xffc061ff
  const spark=(u,v,r)=>{
    line(u-r,v,u+r,v,0,gold)
    line(u,v-r,u,v+r,0,gold)
    dot(u,v,white)
  }
  if(item>2){
    if(i<2 || i>6)return
    const d=i-4
    if(track==='shoot'){
      if(d<0)spark(36,30,1)
      else line(33+5*d,30-d,47,30-d,0,d?gold:white)
    }else if(track==='bash'){
      if(d<0)spark(33,32,1)
      else for(const k of [-1,0,1])line(40+2*d,32+k*3,44+d,32+k*(6+d),0,k?gold:white)
    }else if(track==='cast'||track==='bless'){
      const y=21-d*2,r=5-Math.abs(d)
      for(const s of [-1,1]){
        line(39,y-r,39+s*r,y,0,gold);line(39,y+r,39+s*r,y,0,gold)
      }
      spark(39,y,track==='bless'?r-1:1)
    }else if(track==='toss'){
      spark(38+d*3,21+d*d,2)
      if(d>=0)spark(35+d*2,28-d,1)
    }else{
      for(let k=0;k<3;k++){
        const u=36+k*3+d,v=24-(k%2)*5+d*(track==='sweep'?-2:3)
        line(u,v,u+1,v+2,0,gold)
        dot(u,v,white)
      }
    }
    return
  }
  if(i===2) spark(item===2?42:36,item===2?29:18,2)
  if(item===1 && i>=3 && i<=6){
    const path=[[36,10],[40,13],[43,17],[45,21],[46,25],[46,29],[45,33],[43,36],[39,39],[35,40]]
    const start=[0,0,0,0,1,4,7][i],end=[0,0,0,3,6,9,9][i]
    for(let k=start;k<end;k++){
      const [u,v]=path[k],[a,d]=path[k+1]
      if(k>start && i!==6) line(u-1,v,a-1,d,0,0xefa350ff)
      line(u,v,a,d,0,k===start?gold:white)
    }
  }
  if(i===4){
    if(item===2) {
      line(35,28,47,28,0,white)
      line(37,31,45,31,0,gold)
      spark(42,28,2)
    } else spark(43,30,3)
  }
  if(i===5) {
    spark(42,25,1)
    dot(45,33,white)
    dot(39,35,gold)
  }
}
if(typeof module==='object'&&module.exports)module.exports=Object.assign(animate48,{sway48,paint48})
