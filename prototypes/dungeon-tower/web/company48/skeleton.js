// Integer, absolute cell coordinates. Stance offsets persist through clip changes.
const Skeleton48=(()=>{
  const {parents,rest,frames}=typeof module==='object'?require('./standard.js'):Standard48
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
    const key=frames[clip][frame]
    const [body,hips,rk,lk,rf,lf,ne,nh,fe,grip,tilt,wind]=key
    const stance=stances[profile]
    const p=poses[item][clip][frame]
    const track=items[item].track
    const aim=clip==='attack' && track==='draw' && frame>=1 && frame<=4
    const ranged=clip==='attack' && !['slash','unarmed','bash','sweep','fan'].includes(track)
    const prone=clip==='down' && frame>=2
    const point=(x,y)=>({x,y})
    const xy=([x,y])=>point(x,y)
    const root=xy(rest.root)
    // Recoil and a planted back foot replace the melee lunge on ranged tracks.
    const x=ranged?p.x:body[0]-21,y=ranged?p.y:body[1]-30
    const chest=prone?xy(body):point(21+x,30+y)
    const pelvis=prone?xy(hips):point((ranged?20:hips[0])+stance.hips,ranged?37:hips[1])
    const neck=prone?point(24,37):point(21+x,24+y)
    const bounce=prone && frame===2?1:0
    const brow=prone?point(15,28-bounce):point(25+x+stance.head,15+y)
    const nearShoulder=prone?point(30,43):point(14+x,30+y+tilt)
    const farShoulder=prone?point(30,32):point(26+x,30+y-tilt)
    const angle=prone?3:p.angle
    const tool=item?gear[item-1][angle]:null
    const gx=Math.min(44,prone?grip[0]:p.gx+(ranged?0:grip[0]),46-(tool?.right||0))
    const gy=Math.min(43,prone?grip[1]:p.gy+(ranged?0:grip[1]),46-(tool?.bottom||0))
    const farHand=point(gx,gy)
    const farElbow=prone?xy(fe):point(
      Math.round((fe[0]+(farShoulder.x+gx)/2)/2),
      Math.round((fe[1]+(farShoulder.y+gy)/2+1)/2))
    let nearElbow=xy(ne),nearHand=xy(nh)
    if(aim){
      nearHand=point([0,24,27,24,21][frame],gy+1)
      nearElbow=point(nearHand.x-7,gy+4)
    }else if(ranged){
      nearElbow=point(12+x,34+y)
      nearHand=point(18+x,32+y-(frame>=2&&frame<=5?3:0))
    }
    const legs=b.feet.map((base,side)=>{
      const sole=side?lf:rf,knee=side?lk:rk
      const sign=side?1:-1
      const tx=(ranged?rest[side?'leadFoot':'rearFoot'][0]:sole[0])+stance.feet
      const ty=ranged?45:sole[1]
      const joint=ranged?point(side?26:16,40):xy(knee)
      return {hip:pelvis.x+3*sign,knee:joint.x,ky:joint.y,
        ankle:Math.min(ty-1,b.bootTop+ty-43),tilt:!prone&&ty<45?1:0,foot:point(tx,ty)}
    })
    const joints={root,pelvis,chest,neck,brow,nearShoulder,farShoulder,nearElbow,farElbow,nearHand,farHand,
      rearKnee:point(legs[0].knee,legs[0].ky),leadKnee:point(legs[1].knee,legs[1].ky),
      rearFoot:legs[0].foot,leadFoot:legs[1].foot}
    const attachments={}
    for(const accessory of parts){
      const {joint,offset,id,slot,h:height}=accessory
      const anchor=joints[joint]
      attachments[slot]={id,x:anchor.x+offset[0],y:Math.min(46-height,anchor.y+offset[1])}
    }
    return {version:2,mode,profile,clip,frame,durationMs:clips[clip][frame],event:p.event,joints,slots,attachments,
      pixel:{head,suit,cape,item,angle,wind,aim,legs,prone,effects:!!look.effects}}
  }
  return {layers,assemble,solve,parents,stances,modes}
})()
if(typeof module==='object')module.exports=Skeleton48
