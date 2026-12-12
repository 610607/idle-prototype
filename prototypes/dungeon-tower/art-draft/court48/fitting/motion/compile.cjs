const assert=require('node:assert/strict')
const {read}=require('../../sample.cjs')
const {get,cx,identities}=require('./parts.cjs')
const roster=require('../../party/people.json')
const atlas=read('../../web/party48.png')
const game=require('../../../../web/party48.js')(roster,atlas.data)
const animate=require('./rig.js')
const skeleton=require('./skeleton.js')
const gaps=require('./seam.cjs')
function pixels(tile,x0=0,y0=0) {
  const result=[]
  for(let y=0;y<48;y++) for(let x=0;x<48;x++){
    const c=get(tile,x+x0,y+y0)
    if(c&255) result.push([x,y,c])
  }
  return result
}
const split=require('./limbs.cjs')
const {rest}=require('./standard.js')
function contact(h,b,dx,wind,accessories={}) {
  const solid=new Set([...h.throat,...b.torso,...b.chest].map(([x,y])=>x+48*y))
  for(const [x,y] of [...h.face,...h.fringe]) solid.add(x+dx+48*y)
  for(const [x,y] of h.hair) solid.add(x+dx+animate.sway48(y,wind)+48*y)
  // Include rear hair as an enclosure boundary. A gap that opens to the
  // background without a ponytail can close when the ponytail swings in.
  for(const id of h.rear??[]){
    const part=accessories[id]
    if(part?.slot!=='backHair')continue
    const [ox,oy]=part.offset
    for(const [u,v] of part.pixels){
      const x=u+ox+rest.brow[0]+dx+animate.sway48(v+2,wind)
      const y=v+oy+rest.brow[1]
      solid.add(x+48*y)
    }
  }
  return solid
}
function compile(data,extended=false,accessories={}) {
  const kits=extended?roster:roster.slice(0,2)
  const bind=(h,layer)=>pixels(layer).map(([x,y,c])=>[x-(h.meta?.padX??0),y-(h.meta?.padY??0),c])
  const heads=data.heads.map((h,i)=>({
    ...(h.meta??{profile:identities[i].profile,mouth:identities[i].mouth+h.dx}),
    id:h.id,name:h.name,face:bind(h,h.face),hair:bind(h,h.hair),
    fringe:bind(h,h.fringe),throat:pixels(h.throat)
  }))
  const gear=kits.map((_,i)=>Array.from({length:9},(_,angle)=>{
    const list=pixels(atlas,48*i,48*(angle+3)).map(([u,v,c])=>[u-24,v-24,c])
    return {pixels:list,right:Math.max(...list.map(p=>p[0])),bottom:Math.max(...list.map(p=>p[1]))}
  }))
  const poses=['unarmed',...kits.map(r=>r[3])].map(track=>
    Object.fromEntries(Object.entries(game.clips).map(([key,durations])=>
      [key,durations.map((_,i)=>game.pose(key,i,track))])))
  const clothes=data.clothes.map(b=>split(b,pixels(b.layer)))
  const winds=new Set(poses.flatMap(p=>Object.values(p).flat().map(f=>f.wind)))
  const shadows={}
  for(const dx of new Set(Object.values(skeleton.stances).map(s=>s.head))) {
    shadows[dx]=heads.map(h=>clothes.map(b=>Object.fromEntries([...winds].map(wind=>{
      const solid=contact(h,b,dx,wind,accessories)
      const holes=gaps((x,y)=>solid.has(x+48*y))
      // A shifted hair edge can uncover one column across the four seam rows.
      assert(holes.length<=8+4*Math.abs(dx) && holes.filter(([x])=>x>=cx).length<=8,'Review large gap '+h.name+' / '+b.name)
      for(const [x,y] of holes) solid.add(x+48*y)
      assert.deepEqual(gaps((x,y)=>solid.has(x+48*y)),[])
      return [wind,holes.map(([x,y])=>[x,y,0x200f21ff])]
    }))))
  }
  return {heads,gear,poses,items:[{id:null,name:"空手",track:"unarmed"},...kits.map(([kind,,name,track],i)=>({id:["sword","bow"][i]??kind,name,track}))],clips:game.clips,clothes,shadows,
    capes:[null,...data.capes.map(c=>({id:c.id,name:c.name,pixels:pixels(c.layer)}))]}
}
module.exports={compile,contact}
