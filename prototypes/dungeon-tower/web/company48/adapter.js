// Both the game and the clip tests call this function. No simulation RNG or
// clocks are consumed here. Visitor ids survive capture and recruitment.
function companyRig(native,roster,art,solve,paint,portraitAt){
  const {cast}=art
  const byName=new Map(cast.map(({id},i)=>[id,i]))
  const protectedAreas=art.safe.map(pair=>pair.map(list=>new Set(list)))
  const tools=roster.map(r=>r[0])
  const capes=['none','court','moon','sun','dusk','pine']
  const hues=[null,null,null,[252,165,55],[158,92,192],[36,181,137]]
  function dye(c,[r,g,b]){
    const value=((c>>>24)+2*(c>>>16&255)+(c>>>8&255))/4
    if(value<32||value>206)return c
    return [r,g,b].reduce((v,ch)=>v*256+Math.min(255,Math.round(ch*value/154)),0)*256+255
  }
  const library={...art,capes:art.capes.concat(hues.slice(3).map((h,i)=>({
    id:capes[i+3],pixels:art.capes[1].pixels.map(([x,y,c])=>[x,y,dye(c,h)])})))}
  // These heads have their own neck shading. No additional contact shadow.
  const blank={[-1]:[],0:[],1:[],2:[],3:[]}
  library.shadows={0:art.heads.map(()=>art.clothes.map(()=>blank))}
  const unknown=l=>l.company==null
  function identity(v,seed){
    const a=native.identity(v,seed)
    if(!a||v.legacy||v.look48)return a
    const company=((v.visitorId??v.id)-1) % cast.length
    if(!cast[company])return a
    return {...a,company,hair:cast[company].id,hat:'none'}
  }
  const face=l=>unknown(l)?native.face(l):['crew',l.company,l.hair,l.hat].join('-')
  function options(l){
    const f=l.company, h=byName.get(l.hair)??f,d=byName.get(l.outfit)??f
    const item=l.role==='captive'?0:tools.indexOf(l.gear)+1
    const cape=l.role==='captive'?0:Math.max(0,capes.indexOf(l.cape))
    return {head:f*6+h,suit:f*6+d,item,cape,mode:'base'}
  }
  function accessory(p,l,dx,dy,portrait=false,prone=false){
    if(l.hat==='none'||!l.hat)return
    const cap=l.hat==='cap',hat=art.hats[+cap]
    const scale=portrait?1.45:1
    const x=dx+(portrait?(cap?5:9):(cap?10:13))
    const y=dy+(portrait?(cap?1:9):(cap?1:6))
    const out=new DataView(p.buffer,p.byteOffset,p.byteLength)
    for(const [u,v,c] of hat.pixels)for(let a=Math.round(u*scale);a<Math.round((u+1)*scale);a++)
      for(let b=Math.round(v*scale);b<Math.round((v+1)*scale);b++){
        const px=prone?y+b-dy:x+a,py=prone?dy+40-(x+a-dx):y+b
        if(px<0||px>=48||py<0||py>=48)throw Error('Accessory outside sprite')
        const key=(y+b-dy)*48+x+a-dx
        if(protectedAreas[l.company][+portrait].has(key))continue
        out.setUint32((py*48+px)*4,c)
      }
  }
  const outline=new Uint32Array(Uint8Array.from([32,15,35,255]).buffer)[0]
  function overlayKey(l,clip,i,opt=options(l)){
    const f=cast[l.company].id
    return [f,clip,i,l.hair,cast[opt.suit%cast.length].id,l.hat||'none',
      capes[opt.cape],tools[opt.item-1]||'none'].join('-')
  }
  function render(l,clip,i,fx=true){
    if(unknown(l))return native.render(l,clip,i,fx)
    const opt=options(l)
    const pose=solve(library,{...opt,effects:fx},clip,i)
    const {brow,root,farHand}=pose.joints
    const pixels=paint(library,pose)
    accessory(pixels,l,brow.x-25,brow.y-15,false,pose.pixel.prone)
    // Restore the outer ink of the 48 px dolls once, after all limbs meet.
    const raw=new Uint32Array(pixels.buffer,pixels.byteOffset,2304)
    // Scan the immutable alpha mask. Writing into a second pass prevents
    // outline pixels from growing into the next row.
    const mask=new Uint8Array(2304)
    for(let j=0;j<2304;j++)mask[j]=pixels[j*4+3]
    for(let j=0;j<2304;j++){
      if(!mask[j] && (mask[j-48] || mask[j+48] || (j%48 && mask[j-1]) ||
          (j%48!==47 && mask[j+1])))raw[j]=outline
    }
    // Source-over at the very end, after headwear and outline. An empty
    // release has no overlay lookup, no hashing and no per-frame PNG decode.
    if(art.overlays)for(const [j,c] of art.overlays[overlayKey(l,clip,i,opt)]||[]){
      const a=c&255,k=j*4,under=pixels[k+3]*(255-a)/255
      for(let channel=0;channel<3;channel++)
        pixels[k+channel]=(((c>>>(24-channel*8))&255)*a+pixels[k+channel]*under)/(a+under)
      pixels[k+3]=a+under
    }
    return {pixels,prone:pose.pixel.prone,joints:pose.joints,brow:[brow.x,brow.y],pivot:[root.x,root.y],hand:[farHand.x,farHand.y],event:pose.event,
      track:art.items[opt.item].track,ms:pose.durationMs,slots:pose.slots}
  }
  function portrait(l,large){
    if(unknown(l))return native.portrait(l,large)
    const {head,suit}=options(l)
    const p=portraitAt(head,suit%6)
    accessory(p,l,0,0,true)
    return p
  }
  return {...native,face,identity,render,portrait,overlayKey}
}
if(typeof module==='object')module.exports=companyRig
