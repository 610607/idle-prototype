function sequence(rig,look,effects,write){
  const card={look48:look,cell:48,expression:rig.mood(look),expressions:rig.expressions,pivot:[20,46],effects,rows:[]}
  for(const [key,seq] of Object.entries(rig.clips)){
    const frames=[]
    for(let i=0;i<seq.length;i++){
      const pose=rig.render(look,key,i,card.effects)
      write(pose,i*48,card.rows.length*48)
      frames.push({ms:pose.ms,hand:pose.hand,event:pose.event})
    }
    card.rows.push({clip:key,frames})
  }
  return card
}
if(typeof module==='object'&&module.exports)module.exports=sequence
