// Coverage of every face, clothing and equipment combination, independent of the browser.
const assert=require('node:assert/strict')
const {read}=require('../sample.cjs')
const roster=require('./people.json'), kinds=roster.map(row=>row[0])
const rig=require('../../../web/party48.js')(roster,read('../../web/party48.png').data,read('../../web/faces48.png').data)
const faces=new Set(), portraits=new Set()
let frames=0
for(const [kind,,,,names] of roster)for(let id=0;id<names.length;id++){
  const raw={kind,id,captain:true},look=rig.identity(raw)
  assert.deepEqual(rig.identity(raw),look)
  assert.equal(look.variant,id)
  assert.equal(rig.identity({...raw,look48:{...look,variant:-1}}).variant,id)
  const face=rig.face(look)
  faces.add(face)
  portraits.add(Buffer.from(rig.render(look,'idle',0).pixels.slice(0,26*48*4)).toString('hex'))
  const original=rig.portrait(look)
  assert.deepEqual(original,rig.portrait(look,true,'neutral'))
  const variants=new Set()
  for(const expression of rig.expressions){
    const image=rig.portrait(look,true,expression)
    const rgb=new Uint32Array(image.buffer),base=new Uint32Array(original.buffer)
    variants.add(Buffer.from(image).toString('hex'))
    for(let i=0;i<image.length;i+=4){
      const x=(i/4)%48,y=Math.floor(i/192)
      assert.equal(image[i+3],original[i+3])
      if(y<14||y>31||x<22||x>41)
        assert.equal(rgb[i/4],base[i/4])
    }
  }
  assert.equal(variants.size,6,kind+'-'+id)
  assert.equal(rig.mood(look),'proud')
  assert.equal(rig.mood(look,{hp:30,hpMax:100}),'hurt')
  assert.equal(rig.mood(look,{sp:20,spMax:100,hp:30,hpMax:100}),'afraid')
  assert.equal(rig.mood(rig.uniform(look,'captive'),{sp:0,spMax:100}),'yield')
  for(const role of ['visitor','captive','guard','lord']){
    const alt=rig.uniform(look,role)
    if(!alt)continue
    for(const gear of ['none',...kinds]){
      const changed=rig.portrait({...alt,gear,outfit:'priest'})
      // Fixed identity band includes eyes, nose and the hair framing the face.
      assert.deepEqual(changed.subarray(15*192,30*192),original.subarray(15*192,30*192))
      if(role==='captive')assert.deepEqual(changed,rig.portrait({...alt,gear:'none',outfit:'priest'}))
    }
  }
  const captive=rig.uniform(look,'captive'),guard=rig.uniform(captive,'guard')
  assert.equal(rig.render(captive,'idle',0).track,'unarmed')
  assert.equal(rig.uniform({...look,captain:false},'lord'),null)
  if(['merchant','noble'].includes(kind)){
    assert.equal(guard,null)
    assert.equal(rig.uniform(look,'lord'),null)
  }else{
    const lord=rig.uniform(guard,'lord')
    assert.equal(rig.mood(guard),'neutral')
    assert.equal(rig.mood({...lord,aw:1}),'awakened')
    for(const stage of [look,captive,guard,lord]){
      const saved=JSON.parse(JSON.stringify(stage))
      const next=rig.identity({id:930,kind:'other',look48:saved},200)
      assert.deepEqual(next,stage)
      assert.equal(next.origin,look.origin)
      assert.equal(rig.face(next),face)
      for(const [clip,seq] of Object.entries(rig.clips))for(let i=0;i<seq.length;i++)
        assert.equal(rig.render(next,clip,i).overflow,0,[kind,id,next.role,clip,i].join('/'))
    }
  }
  for(const outfit of ['own',...kinds])for(const gear of ['none',...kinds]){
    const dressed={...look,gear,outfit,cape:'pine'}
    for(const [clip,seq] of Object.entries(rig.clips)){
      let t=0,hits=0
      for(const [i,ms] of seq.entries()){
        const result=rig.render(dressed,clip,i)
        assert.equal(result.overflow,0,[kind,id,outfit,gear,clip,i].join('/'))
        assert.equal(result.track,gear==='none'?'unarmed':roster[kinds.indexOf(gear)][3])
        assert.equal(rig.frameAt(clip,t),i)
        if(clip==='attack'&&result.event){assert.equal(i,4);hits++}
        t+=ms
        frames++
      }
      if(clip==='attack')assert.equal(hits,1)
      assert.equal(rig.frameAt(clip,t),0)
      assert.equal(rig.frameAt(clip,t,false),seq.length-1)
    }
  }
}
assert.equal(faces.size,25)
assert.equal(portraits.size,25)
assert.equal(rig.identity({kind:'unknown'}),null)
console.log(faces.size+' distinct identities / '+frames+' frames, no clipping')

// Exercise alignment checks independently of the accepted pixel hashes.
const {inspect}=require('./check-faces.cjs')
const {sources,findEye,findLip}=require('./detect.cjs')
const refs=sources()
function audit(n,mutate,problem){
  const {kind,row,at}=refs[n],lip=findLip(at),eye=findEye(at,lip)
  const images=rig.expressions.map(k=>new Uint32Array(rig.portrait(rig.identity({kind,id:row}),false,k).buffer))
  const verify=()=>inspect(kind+'-'+row,images,lip,eye).problems
  assert.deepEqual(verify(),[])
  mutate(images[0],images[rig.expressions.indexOf('yield')])
  assert(verify().includes(problem),'missed '+problem)
}
audit(11,(base,p)=>{
  for(let y=23;y<=26;y++)for(let x=31;x<=38;x++)p[y*48+x]=base[y*48+x]
  p[27*48+35]=p[27*48+36]=0xff141214
},'lip:yield')
audit(4,(_,p)=>{p[19*48+31]=0xff261231},'occlusion')
audit(0,(base,p)=>{
  for(let y=16;y<22;y++)for(let x=27;x<=35;x++)p[y*48+x]=base[y*48+x]
},'eye:yield')
console.log('Caught shifted lip, covered rim and missing eyelid')
