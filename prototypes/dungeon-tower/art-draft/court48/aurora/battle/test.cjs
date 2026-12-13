const assert=require('node:assert/strict')
const {rig,art,jobs,base:native}=require('./proof.cjs')
const roster=require('../../party/people.json')
const {render,base}=require('../company/catalog.cjs')
const tools=['none',...roster.map(r=>r[0])]
const capes=['none','court','moon','sun','dusk','pine']
const hats=['none','pin','cap']
const begin=performance.now()
let count=0,portraits=0,events=0
for(const [n,[kind]] of roster.entries()){
 const v={kind,id:n+1}
 for(const [clip,times] of Object.entries(art.clips))for(const frame of times.keys()){
   const a=native.render(native.identity(v,1),clip,frame)
   const b=rig.render(rig.identity(v,1),clip,frame)
   assert.equal(a.ms,b.ms)
   assert.equal(a.event,b.event)
   events++
 }
}
for(const [f,kind] of jobs.entries()){
 const origin=render('doll',{...base(f),mode:'head'})
 const protectedInk=new Uint32Array(origin.buffer)
 const l=rig.identity({kind,id:f+1},1)
 assert.equal(l.company,f)
 for(const role of ['captive','guard']){
   const after=rig.uniform(rig.identity({kind,id:93,visitorId:f+1},1),role)
   assert.equal(rig.face(l),rig.face(after))
   assert.deepEqual(rig.portrait(l),rig.portrait(after))
 }
 for(const [h,hair] of art.cast.entries())for(const [d,dress] of art.cast.entries()){
   const o={...l,hair:hair.id,outfit:dress.id}
   const portrait=rig.portrait(o)
   assert.deepEqual(portrait,render('bust',{...base(f),hair:h,dress:d}))
   portraits++
   for(const [i,gear] of tools.entries()){
     const look={...o,gear,hat:hats[(h+d+i)%3],cape:capes[(h+f+i)%6]}
     const dressed=rig.portrait(look)
     for(const point of art.safe[f][1]){
       const k=point*4
       for(let n=0;n<4;n++)assert.equal(dressed[k+n],portrait[k+n])
     }
     for(const [clip,times] of Object.entries(art.clips))for(const frame of times.keys()){
       try{
         const {pixels,pivot,brow}=rig.render(look,clip,frame)
         assert.equal(pixels.length,9216)
         assert(pivot.every(Number.isInteger))
         const offset=brow[0]-25+48*(brow[1]-15)
         const ink=new Uint32Array(pixels.buffer)
         for(const point of art.safe[f][0])assert.equal(ink[point+offset],protectedInk[point])
         // The baked 3 x 3 peg is one row below the studio rest pose.
         for(let y=22;y<=24;y++)for(let x=21;x<=23;x++)assert(ink[y*48+x+offset])
         count++
       }catch(e){console.error({look,clip,frame});throw e}
     }
   }
 }
}
console.log({portraits,events,count,ms:Math.round(performance.now()-begin)})
