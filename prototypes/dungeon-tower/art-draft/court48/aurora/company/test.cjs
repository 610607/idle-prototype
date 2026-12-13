const {pack,views,base,render,poses,tones,references,cast,out,ids,publish}=require('./catalog.cjs')
const fs=require('node:fs'),assert=require('node:assert/strict'),{PNG}=require('pngjs')
const {inspect}=require('../studio/heads.cjs')
publish()
const catalog=require(out+'/catalog.json')
const {components}=require('./seams.cjs')
const report={connectedPortraits:0,sets:0,crossBatchSets:0,frames:0,samples:0,heads:[]}
const all=Array.from({length:2304},(_,j)=>j)
const rgba=img=>new Uint32Array(img.buffer,img.byteOffset,2304)
const png=f=>PNG.sync.read(fs.readFileSync(out+'/'+f))
function tile(sheet,row,col){
  const data=Buffer.alloc(9216)
  for(let y=0;y<48;y++){
    const pos=4*((48*row+y)*sheet.width+col*48)
    sheet.data.copy(data,y*192,pos,pos+192)
  }
  return data
}
const actions=png('actions.png')
for(const [i,c] of cast.entries())for(const [j,pose] of catalog.frames.entries())
 assert.deepEqual(tile(actions,i,j),Buffer.from(render('doll',{...base(i),pose})))
for(const v of views){
 const file=catalog.files[v],atlas=png(file.atlas)
 assert.equal(atlas.width,6*48)
 assert.equal(atlas.height,file.rows.length*48)
 for(const [face,p] of pack[v].entries()){
  const ref=references[v][face]
  assert.equal(ref.id,cast[face].id)
  assert.deepEqual(Buffer.from(render(v,base(face))),ref.full)
  assert.deepEqual(Buffer.from(render(v,{...base(face),mode:'head'})),ref.head)
  const bounds=inspect(j=>p.visage[4*j+3]||p.fill[4*j+3],48,48)
  report.heads.push({v,id:ref.id,...bounds})
  for(const [r,slot] of file.rows.entries())assert.deepEqual(tile(atlas,r,face),p[slot]||Buffer.alloc(9216))
  const protect=all.filter(i=>p.safe[i*4+3])
  for(const k of ['iris','far','nose','lip']){
   assert(ref.hits[k].length)
   for(const i of ref.hits[k])assert(protect.includes(i))
  }
  for(let skin=0;skin<tones.length;skin++){
   const naked=rgba(render(v,{...base(face),skin,mode:'head'}))
   for(const hair of [-1,...ids])for(const dress of ids)for(const jewel of [-1,5]){
    const opt={face,hair,dress,jewel,skin}
    if(v==='bust'){
     report.sets++
     if([hair,dress,jewel].some(k=>k>=0&&pack[v][k].batch!==p.batch))report.crossBatchSets++
    }
    assert.deepEqual(rgba(render(v,{...opt,mode:'head'})),naked)
    for(const [pose,bones] of Object.entries(poses)){
     if(v==='bust'&&bones.stride)continue
     const trace=[]
     const result=rgba(render(v,{...opt,pose},(j,k)=>trace[j]=k))
     const shift=bones.head[0]+48*bones.head[1]
     for(const i of protect){
      assert.equal(trace[i+shift],'visage')
      assert.equal(result[i+shift],naked[i])
      report.samples++
     }
     const near=j=>[j,j-1,j+1,j-48,j+48].some(i=>trace[i]==='visage'||trace[i]==='fill')
     assert(all.some(j=>pack[v][dress].peg[j*4+3]&&near(j)),'neck '+JSON.stringify({v,pose,...opt}))
     assert(trace.includes('cloth'))
     if(v==='bust'&&skin===0){
      assert.equal(components(i=>result[i]!==0).length,1,'detached pixel '+JSON.stringify({...opt,pose}))
      report.connectedPortraits++
     }
     assert.equal(trace.includes('jewel'),jewel>=0)
     if(v==='doll')assert(!all.some(i=>trace[i]&&(i<48||i>=47*48||i%48===0||i%48===47)),'clipped '+JSON.stringify({pose,...opt}))
     report.frames++
    }
   }
  }
 }
}
assert.equal(report.sets,2016)
assert.equal(report.frames,report.sets*8)
fs.writeFileSync(out+'/checks.json',JSON.stringify(report,null,2))
console.log(report.sets,report.crossBatchSets,report.frames,report.samples)
