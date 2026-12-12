const {rig,base,jobs,art}=require('./proof.cjs')
const assert=require('node:assert/strict')
const clips=Object.entries(art.clips).flatMap(([name,times])=>times.map((_,i)=>[name,i]))
function report(renderer){
 const looks=jobs.map((kind,i)=>renderer.identity({kind,id:i+1},1))
 const times=[]
 for(let n=0;n<9;n++){
   const start=performance.now()
   for(const look of looks)for(const [clip,i] of clips)
     assert.equal(renderer.render(look,clip,i).pixels.length,9216)
   if(n>1)times.push((performance.now()-start)*1000/(looks.length*clips.length))
 }
 return Math.round(times.sort((a,b)=>a-b)[3])
}
console.log('Median µs/pose, no canvas cache', {original:report(base),company:report(rig)})
