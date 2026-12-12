// Audit final RGBA, not the renderer's own landmark table.
// Run in court48. No browser, network access or model required.
const fs=require('node:fs'),{createHash}=require('node:crypto')
const {PNG}=require('pngjs')
const {read,png,save}=require('../sample.cjs')
const {sources,findLip,findEye}=require('./detect.cjs')
const people=require('./people.json')
const rig=require('./experimental-faces.cjs')(require('../../../web/party48.js')(people,read('../../web/party48.png').data,read('../../web/faces48.png').data))
const dir='party/out',file='party/face-lock.json'
const digest=data=>createHash('sha256').update(data).digest('hex').slice(0,24)

// Independent canaries on the surfaces which the old rectangle pass overwrote.
// [left, top, right, bottom], inclusive. The grid is always in portrait pixels.
const protect={
  'bounty-0':[[25,27,36,30]],                         // scarf
  'mage-0':[[31,19,31,19],[30,20,30,22],[31,23,34,23]], // spectacles
  'merchant-1':[[31,18,31,21],[32,22,34,22]],
  'merchant-0':[[28,22,39,23],[29,24,34,24]],        // moustache
  'knight-0':[[29,22,34,22],[33,23,38,23]],           // helmet
  'knight-2':[[32,22,37,22],[32,23,32,23]],           // moustache
  'novice-2':[[27,22,27,22],[26,23,26,23]],           // scar
  'bounty-2':[[32,22,32,22],[30,23,31,23],[39,19,41,21]],
  'torchbearer-2':[[27,23,30,25]]                    // dressing
}
function inspect(id,frames,lip,eye){
  const problems=new Set(),base=frames[0]
  const mask=id==='bounty-0'||id==='knight-0'
  const uncertain=eye.score<170||lip.score<85||id==='merchant-0'
  const index=(x,y)=>y*48+x
  for(let i=1;i<frames.length;i++){
    const image=frames[i],key=rig.expressions[i]
    const changed=(x,y)=>image[index(x,y)]!==base[index(x,y)]
    for(const [l,t,r,b] of protect[id]||[])for(let y=t;y<=b;y++)for(let x=l;x<=r;x++)
      if(changed(x,y))problems.add('occlusion')
    // Test the centre of the new stroke, ignoring the two ends of a smile.
    if(!mask&&lip.score>=85&&!['merchant-0','knight-2'].includes(id)){
      const dots=[]
      for(let y=Math.ceil(lip.y-2.5);y<=lip.y+3;y++)
        for(let x=Math.ceil(lip.x-3);x<=lip.x+3;x++){
          const c=image[index(x,y)]
          if(changed(x,y)&&((c>>>8)&255)<112)dots.push([x,y])
        }
      const mean=j=>dots.reduce((s,p)=>s+p[j],0)/dots.length
      if(!dots.length||Math.abs(mean(1)-lip.y)>1.05||Math.abs(mean(0)-lip.x)>1.6)
        problems.add('lip:'+key)
    }
    if(key==='yield'&&!uncertain){
      let eyelid=0
      for(let x=Math.round(eye.x)-2;x<=Math.round(eye.x)+1;x++)
        for(let y=Math.round(eye.y)-1;y<=Math.round(eye.y)+1;y++){
          const c=image[index(x,y)]
          if((c&255)<90&&((c>>>8)&255)<60&&changed(x,y))eyelid++
        }
      if(eyelid<2)problems.add('eye:'+key)
    }
  }
  return {uncertain,problems:[...problems]}
}
function run(){
  const reviewed=fs.existsSync(file)?JSON.parse(fs.readFileSync(file)):{}
  const report=[],queue=[],hashes={}
  for(const {kind,name,row,at} of sources()){
    const id=kind+'-'+row,look=rig.identity({kind,id:row})
    const lip=findLip(at),eye=findEye(at,lip)
    const frames=rig.expressions.map(k=>new Uint32Array(rig.portrait(look,false,k).buffer))
    const {uncertain,problems}=inspect(id,frames,lip,eye)
    // A change to a collar, a name or the background should not trigger face review.
    const bytes=Buffer.concat(frames.flatMap(p=>Array.from({length:18},(_,i)=>
      Buffer.from(p.buffer,4*((14+i)*48+22),20*4))))
    hashes[id]=digest(bytes)
    const changed=hashes[id]!==reviewed[id]
    const review=problems.length>0||changed||process.argv.includes('--candidates')&&uncertain
    const suggestion=uncertain ? null : {
      iris:[Math.round(eye.x),Math.round(eye.y)],
      lipLeft:[Math.round(lip.x-1.5),Math.round(lip.y)]
    }
    const result={id,name,eye,lip,suggestion,uncertain,changed,problems,review:!!review}
    report.push(result)
    if(review)queue.push({result,frames})
  }
  fs.mkdirSync(dir,{recursive:true})
  fs.writeFileSync(dir+'/alignment.json',JSON.stringify(report,null,2)+'\n')
  // Always replace the previous contact sheet, including when the queue is empty.
  const sheet=png(48*rig.expressions.length,Math.max(1,queue.length)*48)
  queue.forEach(({result,frames},j)=>{
    console.log(j+1,result.id,result.name,result.problems.join(' ')||(result.uncertain?'check reference':'changed'))
    frames.forEach((pixels,i)=>{
      const tile=png()
      tile.data.set(new Uint8Array(pixels.buffer))
      PNG.bitblt(tile,sheet,0,0,48,48,i*48,j*48)
    })
  })
  save(dir+'/review.png',sheet)
  console.log(report.length+' faces, '+report.filter(r=>r.uncertain).length+' uncertain, '+queue.length+' for review')
  if(report.some(r=>r.problems.length))process.exitCode=1
  else if(process.argv.includes('--accept'))fs.writeFileSync(file,JSON.stringify(hashes,null,2)+'\n')
  else if(report.some(r=>r.changed))process.exitCode=1
}
if(require.main===module){
  run()
  selfTest()
}
function selfTest(){
  const assert=require('node:assert/strict')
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
}
module.exports={inspect}
