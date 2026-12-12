const fs=require('node:fs'),assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const {pack,base,render,manifest}=require('./layers.cjs')
const {out,get,hash}=require('./scan.cjs')
const {inspect,split}=require('./heads.cjs')
const report={combinations:0,frames:0,protectedSamples:0,heads:[],reference:[],highResolution:split()}
const adjacent=j=>[j-1,j+1,j-48,j+48].filter(k=>k>=0&&k<2304&&Math.abs(j%48-k%48)<2)
const all=Array.from({length:2304},(_,k)=>k)
const raw=(img,j)=>Buffer.from(img.buffer,img.byteOffset+4*j,4).readUInt32BE()
const near=(a,b)=>a.some(j=>b.has(j)||adjacent(j).some(k=>b.has(k)))
for(const [v,pp] of Object.entries(pack))for(const [face,p] of pp.entries()){
  const info=manifest.views[v][face]
  for(const [slot,file] of Object.entries(info.files)){
    const png=PNG.sync.read(fs.readFileSync(out+'/'+file))
    assert.equal(png.width,48);assert.equal(png.height,48)
    assert.deepEqual(png.data,p[slot])
  }
  const full=render(v,{...base(face),mode:'head'})
  // Test BEFORE adding the outline, then verify the actual exported file.
  const model=inspect(j=>p.fill[j*4+3]||p.visage[j*4+3],48,48)
  const isolated=model.count
  const saved=PNG.sync.read(fs.readFileSync(out+'/'+v+'/'+info.id+'-head.png'))
  assert.deepEqual(saved.data,Buffer.from(full))
  inspect(j=>saved.data[j*4+3],48,48)
  for(const j of all){
    if(get(info.g,face,j,2))assert(p.fill[j*4+3]||p.visage[j*4+3],'missing skull pixel '+j)
  }
  // The occiput extends significantly behind the ear, with a dome above the brow.
  const box=all.filter(i=>p.fill[i*4+3]).map(i=>get(info.g,face,i,2))
  const back=box.filter(c=>c[4]<210&&c[5]>200&&c[5]<470).length
  const crown=box.filter(c=>c[5]<170).length
  const jaw=box.filter(c=>c[5]>539&&c[4]<411).length
  assert(back>=6&&crown>=6&&jaw>0,'missing skull volume')
  assert(all.every(i=>!p.fill[i*4+3]||!p.visage[i*4+3]),'overlapping face fill')
  assert.equal(hash(full),hash(render(v,{...base(1-face),face,skin:p.tone,mode:'head'})))
  report.heads.push({view:v,id:info.id,isolated,crown,back,jaw})
  const trace=[]
  const balanced=render(v,base(face),(j,key)=>trace[j]=key)
  let overlaps=0
  for(const i of all){
    if(v==='bust')assert.equal(raw(p.direct,i),raw(balanced,i),'bust reassembly')
    if(v==='doll'&&p.direct[4*i+3]&&raw(balanced,i)!==raw(p.direct,i)){
      assert(p.back[i*4+3]&&trace[i]==='cloth','unexplained occlusion')
      overlaps++
    }
  }
  report.reference.push({view:v,id:info.id,collarOverlap:overlaps})
  const safe=all.filter(j=>p.safe[4*j+3])
  for(const [k,a] of Object.entries(info.hits)){
    assert(a.length>0,'missing '+k)
    for(const j of a)assert(safe.includes(j))
  }
  for(const hair of [-1,0,1])for(const dress of [0,1])for(const skin of [0,1,2,3])for(const jewel of [0,1]){
    const opt={face,dress,hair,skin,jewel}
    const bare=render(v,{...opt,mode:'head'})
    assert.equal(hash(bare),hash(render(v,{...base(face),skin,mode:'head'})),'head depends on equipment')
    if(v==='bust')report.combinations++
    for(const [pose,t] of Object.entries(manifest.poses)){
      if(t.stride&&v==='bust')continue
      const at=[]
      const b=render(v,{...opt,pose},(j,slot,n,i,idx)=>at[j]={slot,n,i,idx})
      const shift=t.head[0]+48*t.head[1]
      for(const j of safe){
        assert.equal(at[j+shift]?.slot,'visage')
        assert.equal(raw(b,j+shift),raw(bare,j))
        report.protectedSamples++
      }
      for(const [j,via] of at.entries()){
        if(!via)continue
        const {slot,n,i,idx}=via
        if(idx>=0&&(skin!==pp[n].tone||v==='doll'&&slot==='peg'||slot==='arms'))
          assert.deepEqual([...b.subarray(j*4,j*4+3)],manifest.tones[skin][idx])
        assert(j%48>0&&j%48<47&&j>=48&&(v==='bust'||j<47*48),'cropped content')
      }
      const on=slot=>all.filter(i=>at[i]?.slot===slot)
      const neck=all.filter(i=>pp[dress].peg[4*i+3])
      const head=new Set(on('visage').concat(on('fill')))
      assert(near(neck,head),'disjoint neck '+JSON.stringify({...opt,pose,v}))
      if(v==='doll')assert(on('arms').length>0&&on('cloth').length>0)
      report.frames++
    }
  }
}
fs.writeFileSync(out+'/checks.json',JSON.stringify(report,null,2)+'\n')
console.log(report)
