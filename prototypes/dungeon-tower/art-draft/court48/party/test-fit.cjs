// Run from court48. Test the actual pixels, not just the rig's metadata.
const assert = require('node:assert/strict')
const {png,read,save}=require('../sample.cjs')
const people=require('./people.json')
const rig=require('../../../web/party48.js')(people,...['party48','faces48','wardrobe48'].map(s=>read('../../web/'+s+'.png').data))
const variants=people.flatMap(([kind,,,,names])=>names.map((_,id)=>rig.identity({kind,id})))
const royals=Array.from({length:18},(_,court)=>({court,variant:0,role:court>=11?'lord':'guard'}))
// The six knight-uniform examples with long hair, tails and wings. Compare
// to each character's own head, independently of the renderer's anchor table.
const examples=[1,9,13,36,37,42]
const strike=[4,1]
const proof=png(48*10,48*43)
let checked=0
for(const [i,model] of variants.concat(royals).entries()){
  const sample=examples.includes(rig.face(model))
  const own=rig.render({...model,outfit:'own',cape:'none',gear:'none'},'idle',0,false).pixels
  for(const [j,outfit] of ['own',...people.map(row=>row[0])].entries()){
    const look={...model,outfit,cape:'none',gear:'none'}
    const rest=rig.render(look,'idle',0,false).pixels
    for(let y=0;y<48;y++)proof.data.set(rest.subarray(192*y,192*(y+1)),4*((48*i+y)*proof.width+48*j))
    // A full forward strike must move the entire head and shoulder together.
    // Sample the face independently of the moving hands and feet.
    for(const [clip,times] of Object.entries(rig.clips)){
      for(const index of times.keys()){
        const {pixels}=rig.render(look,clip,index,false)
        const name=[i,outfit,clip,index].join('/')
        const offsets=[]
        for(let y= -1;y<=9;y++)for(let x= -1;x<=4;x++){
          let matches=true
          for(const row of [10,16,20]){
            if(!Buffer.from(rest.buffer,(row*48+10)*4,72).equals(
              Buffer.from(pixels.buffer,((row+y)*48+10+x)*4,72))){matches=false;break}
          }
          if(matches)offsets.push([x,y])
        }
        assert.equal(offsets.length,1,'head registration '+name)
        const [[x,y]]=offsets
        if(sample && outfit==='knight'){
          const at=(col,row)=>((row+y)*48+col+x)*4
          const color=(col,row)=>Buffer.from(pixels.buffer).readUInt32LE(at(col,row))
          // Preserve the original eyes and mouth, two pixels higher than the
          // old crop. The eyes must not slip as the weapon arm moves.
          const match=[-4,-3,-2,-1,0].some(dx=>[14,18,22,23].every(row=>{
            const src=(row*48+17)*4, dst=at(17+dx,row-2)
            return Buffer.from(own.buffer,src,48).equals(Buffer.from(pixels.buffer,dst,48))
          }))
          assert(match,'jaw crowded against breastplate '+name)
          assert.notEqual(color(22,26),color(23,26),'missing shaded throat '+name)
          assert.equal(color(21,28),0xff50c9ff,'missing gold rim '+name)
        }
        for(let row=24;row<=29;row++){
          let width=0
          for(let col=17;col<=27;col++)if(pixels[((row+y)*48+col+x)*4+3])width++
          assert(width>=5,'open collar '+name+' row '+row)
        }
        if(clip==='attack' && index===4){
          assert.deepEqual([x,y],strike,'head lag '+name)
          // A stationary rear shoulder would reveal the head sliding ahead.
          for(let row=27;row<=30;row++){
            const at=(row*48+14)*4
            const shifted=at+(48*y+x)*4
            assert.deepEqual(pixels.slice(shifted,shifted+24),rest.slice(at,at+24),'shoulder lag '+name)
          }
        }
        checked++
      }
    }
  }
}
save('party/out/fit.png',proof)
console.log(checked+' postures checked for face alignment and collar coverage')
