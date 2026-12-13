// Integer, absolute cell coordinates. Stance offsets persist through clip changes.
const Skeleton48=(()=>{
  const {parents,rest}=typeof module==='object'?require('./standard.js'):Standard48
  const stances={
    base:{head:0,hips:0,feet:0}, compact:{head:-1,hips:0,feet:0},
    forward:{head:0,hips:1,feet:2}, upright:{head:-1,hips:1,feet:2}
  }
  const modes={base:'base',A:'compact',B:'forward',C:null}
  // Optional slots are named in recipes. The scalp and G features always travel together.
  function layers(h,selected){
    if(!h.kit || !Array.isArray(selected))throw Error('Invalid head kit')
    const allowed=['pony','crown','sideburn','bangs','ear','farEar','pin','cap','farLock']
    if(new Set(selected).size!==selected.length || selected.some(k=>!allowed.includes(k)||(k==='pony'?!h.pony:!h.kit[k])))
      throw Error('Unknown head layer')
    return allowed.filter(k=>selected.includes(k))
  }
  function assemble({heads,clothes,capes,items,accessories},look) {
    const {head,suit,cape,item,mode='base'}=look
    if(!Object.hasOwn(modes,mode)) throw Error('Unknown variant '+mode)
    const h=heads[head], b=clothes[suit]
    const profile=modes[mode]??look.profile??h.profile
    if(!Object.hasOwn(stances,profile)) throw Error('Unknown stance '+profile)
    const slots={face:h.id,hair:h.hair.length?h.id:null,fringe:h.fringe.length?h.id:null,body:b.id,cape:capes[cape]?.id??null,
      hand:items[item].id}
    const parts=(h.rear??[]).map(key=>accessories[key])
    if(look.layers!=null){
      const enabled=layers(h,look.layers)
      slots.hair=slots.fringe=null
      if(!enabled.includes('pony')){
        const i=parts.findIndex(a=>a.slot==='backHair')
        if(i>=0)parts.splice(i,1)
      }
      for(const [slot,id] of Object.entries(h.kit)){
        slots[slot]=null
        if(slot==='pin'&&enabled.includes('cap'))continue
        if(slot==='scalp'||slot==='features'||enabled.includes(slot))parts.push(accessories[id])
      }
    }
    const lock=h.locks?.[look.lock]
    if(lock)parts.push(accessories[lock])
    for(const slot of ['tail','wing','backHair','frontHair'])slots[slot]=null
    for(const part of parts)slots[part.slot]=part.id
    return {head,suit,cape,item,mode,h,b,profile,slots,parts}
  }
  function solve(art,look,clip,frame) {
    const {poses,gear,clips,items}=art
    const {head,suit,cape,item,mode,h,b,profile,slots,parts}=assemble(art,look)
    const stance=stances[profile]
    const p=poses[item][clip][frame]
    const {wind,stride,lift,angle,event}=p
    const padX=h.padX??0,padY=h.padY??0
    const x=p.x+padX,y=p.y+padY
    const strike=clip==='attack',walking=clip==='walk'
    const aim=strike && item===2 && frame>=1 && frame<=4
    const track=items[item].track
    const dash=strike && ['slash','unarmed','sweep','bash','fan'].includes(track) && frame>=3 && frame<=5
    const point=(x,y)=>({x,y})
    // Weight shifts before the strike. The trailing hand and hips settle later
    // than the chest. The original 2-character study retains its old poses.
    const motion=h.group && look.motion!==false
    const brace=motion && strike ? (dash?[0,0,1,0,-1,-1,0,0]:[0,0,0,0,0,1,0,0])[frame]:0
    const twist=motion && walking?Math.round((stride-5)/5):0
    const pelvis=point(rest.pelvis[0]+x+stance.hips+brace+twist,Math.min(42,rest.pelvis[1]+y))
    const chest=point(rest.chest[0]+x,rest.chest[1]+y)
    const neck=point(rest.neck[0]+x,rest.neck[1]+y)
    const brow=point(rest.brow[0]+x+stance.head,rest.brow[1]+y)
    const legs=b.feet.map((base,side)=>{
      const sign=side?1:-1
      const travel=walking ? Math.round(stride*(b.feet[1]-b.feet[0])/10)
        : dash ? (side ? -3 : -1) : 0
      const plant=motion && dash && side?[0,0,0,1,3,2,0,0][frame]:0
      const tx=base+padX-sign*travel+stance.feet+plant,up=Math.max(0,-sign*lift)
      const hip=pelvis.x+sign*3
      const ankle=Math.min(43,b.bootTop+2)-up
      const knee=Math.round((hip+tx)*.5)+Math.ceil(up/2)
      const ky=Math.min(41,Math.round((37+y+ankle)/2))
      return {hip,knee,ky,ankle,tilt:up ? (tx-stance.feet-padX<21 ? 1 : -1) : 0,foot:point(tx,45-up)}
    })
    const tool=item ? gear[item-1][angle] : null
    const gx=Math.min(45,p.gx+padX+(walking ? Math.round((stride-5)/4) : 0),47-(tool?.right||0))
    const settle=clip==='idle'?[0,0,1,0,-1,0][frame]:0
    const gy=Math.min(p.gy+padY+settle-(!item && !strike ? 1 : 0),45-(tool?.bottom||0))
    const farElbow=point(Math.round((26+x+gx)/2)-1,Math.round((31+y+gy)/2)+1)
    const swing=walking?Math.round((stride-5)*.55):0
    let wx=17+x-swing,wy=35+Math.min(y,8)-settle-Math.floor(Math.abs(swing)*.7)
    if(strike){
      wx+=item===2?[0,7,10,7,4,1,0,0][frame]:[0,2,4,2,-2,-2,0,0][frame]
      wy-=item===2?[0,3,5,5,6,3,1,0][frame]:[0,1,3,2,1,0,0,0][frame]
    }
    if(clip==='cheer' && frame>=2 && frame<=4){wx-=6;wy-=8}
    if(motion && strike && !aim) {
      const casting=['cast','bless','toss','fan'].includes(track)
      wx+=(casting?[0,0,1,2,3,2,1,0]:[0,0,0,-1,-2,-1,0,0])[frame]
      wy-=(casting?[0,1,2,3,4,3,1,0]:[0,1,1,0,0,0,0,0])[frame]
    }
    if(motion && clip==='idle' && profile==='upright' && frame>1 && frame<5)wx-=1
    const nearElbow=point(Math.round((14+x+wx)/2)-2,Math.min(43,Math.round((30+y+wy)/2)+1))
    const joints={root:point(rest.root[0]+padX,rest.root[1]),pelvis,chest,neck,brow,nearShoulder:point(rest.nearShoulder[0]+x,rest.nearShoulder[1]+y),
      farShoulder:point(rest.farShoulder[0]+x,rest.farShoulder[1]+y),nearHand:point(wx,wy),farHand:point(gx,gy),
      rearFoot:legs[0].foot,leadFoot:legs[1].foot}
    for(const leg of legs) delete leg.foot
    const attachments={}
    for(const accessory of parts){
      const {joint,offset,id,slot,h:height}=accessory
      const anchor=joints[joint]
      // A planted tail cannot pass through the floor when the wearer falls.
      attachments[slot]={id,x:anchor.x+offset[0],y:Math.min(46-height,anchor.y+offset[1])}
    }
    return {version:1,mode,profile,clip,frame,durationMs:clips[clip][frame],event,joints,slots,attachments,
      pixel:{head,suit,cape,item,angle,wind,aim,legs,nearElbow,farElbow,effects:!!look.effects}}
  }
  return {layers,assemble,solve,parents,stances,modes}
})()
if(typeof module==='object')module.exports=Skeleton48
