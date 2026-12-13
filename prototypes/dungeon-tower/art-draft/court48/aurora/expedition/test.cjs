const {pack,manifest,base,render}=require('./layers.cjs')
const {point,ids,out,save,hash}=require('./sample.cjs')
const {inspect}=require('../studio/heads.cjs')
const fs=require('node:fs'),assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const report={heads:[],frames:0,combinations:0,protectedPixels:0}
fs.mkdirSync(out+'/hd',{recursive:true})
for(const [n,{id}] of manifest.cast.entries()){
  const data=Buffer.alloc(627*627*4)
  for(let i=0;i<627*627;i++){
    const c=point('cranium',n,i%627,i/627|0)
    if(c)data.set(c.slice(0,4),i*4)
  }
  const hd=inspect(j=>data[4*j+3],627,627)
  report.heads.push({view:'hd',id,...hd})
  save('hd/'+id+'-head',data,627)
}
for(const v of Object.keys(pack))for(const [n,p] of pack[v].entries()){
  const {id,files,hits}=manifest.views[v][n]
  const rawHead=inspect(j=>p.visage[4*j+3]||p.fill[4*j+3],48,48)
  assert(ids.every(j=>!p.visage[4*j+3]||!p.fill[4*j+3]))
  const naked=render(v,{...base(n),mode:'head'})
  inspect(j=>naked[4*j+3],48,48)
  for(const [key,file] of Object.entries(files))assert.deepEqual(PNG.sync.read(fs.readFileSync(out+'/'+file)).data,p[key])
  assert.deepEqual(PNG.sync.read(fs.readFileSync(out+'/'+v+'/'+id+'-head.png')).data,Buffer.from(naked))
  const safe=ids.filter(i=>p.safe[4*i+3])
  for(const j of Object.values(hits).flat())assert(safe.includes(j))
  const ownership=[]
  const direct=Buffer.from(render(v,base(n),(j,key)=>ownership[j]=key))
  const diff=ids.filter(i=>p.direct[i*4+3]&&direct.readUInt32BE(i*4)!==p.direct.readUInt32BE(i*4))
  if(v==='bust')assert.deepEqual(direct,p.direct,id+' default reassembly')
  else for(const j of diff)assert(p.back[j*4+3]&&ownership[j]==='cloth','unexpected overlap')
  report.heads.push({view:v,id,...rawHead,diff:diff.length})
  console.log(v,id,rawHead,diff.length)
  for(const skin of [0,1,2,3]){
    const head=Buffer.from(render(v,{...base(n),mode:'head',skin}))
    for(const hair of [-1,0,1,2,3])for(const dress of [0,1,2,3]){
      const a={...base(n),skin,hair,dress}
      if(v==='bust')report.combinations++
      assert.equal(hash(head),hash(render(v,{...a,mode:'head'})))
      for(const [pose,t] of Object.entries(manifest.poses)){
        if(t.stride&&v==='bust')continue
        const at=[]
        const img=render(v,{...a,pose},(j,slot)=>at[j]=slot)
        const rgba=Buffer.from(img.buffer)
        const delta=t.head[1]*48
        for(const j of safe){
          assert.equal(at[j+delta],'visage')
          assert.equal(head.readUInt32BE(4*j),rgba.readUInt32BE(4*(j+delta)))
          report.protectedPixels++
        }
        const near=j=>[j-1,j+1,j-48,j+48,j].some(k=>['visage','fill'].includes(at[k]))
        assert(ids.some(j=>pack[v][dress].peg[4*j+3]&&near(j)),'neck '+JSON.stringify({v,n,hair,dress,pose}))
        assert(at.includes('cloth'))
        report.frames++
      }
    }
  }
}
console.log(report.combinations,report.frames,report.protectedPixels)
fs.writeFileSync(out+'/checks.json',JSON.stringify(report,null,2))
