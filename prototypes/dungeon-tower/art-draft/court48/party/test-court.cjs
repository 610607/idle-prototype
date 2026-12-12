const assert=require('node:assert/strict')
const {read,save,png}=require('../sample.cjs')
const {PNG}=require('pngjs')
const people=require('./people.json')
const rig=require('../../../web/party48.js')(people,...['party48','faces48','wardrobe48'].map(s=>read('../../web/'+s+'.png').data))
const options=people.map(row=>row[0])
const proof=png(9*48,6*48)
let frames=0
for(let court=0;court<18;court++){
  const base={court,variant:0,role:court>=11?'lord':'guard',gear:'own',outfit:'own',cape:'none'}
  const original=rig.portrait(base)
  for(const [i,outfit] of ['own',...options].entries())for(const [j,gear] of ['own','none',...options].entries()){
    const look={...base,outfit,gear,cape:['none','court','moon','dusk','pine','sun'][(i+j)%6]}
    assert.deepEqual(rig.portrait(look).slice(14*192,30*192),original.slice(14*192,30*192))
    for(const [clip,times] of Object.entries(rig.clips)) for(const k of times.keys()){
      const pose=rig.render(look,clip,k)
      assert.equal(pose.overflow,0,[court,outfit,gear,clip,k].join('/'))
      frames++
      if(clip==='idle' && k===0 && (i===0&&j===0||i===5&&j===6||i===7&&j===4)){
        const tile=png();tile.data.set(pose.pixels)
        PNG.bitblt(tile,proof,0,0,48,48,court%9*48,(Math.floor(court/9)+(i===0?0:i===5?2:4))*48)
      }
    }
  }
}
save('party/out/court.png',proof)
console.log(frames+' court frames checked')
