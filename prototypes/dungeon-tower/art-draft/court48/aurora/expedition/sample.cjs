const {PNG}=require('pngjs')
const fs=require('node:fs'),assert=require('node:assert/strict'),crypto=require('node:crypto')
const profile=process.argv.includes('--company')?require('../company/profile.cjs'):{}
const rig=profile.rig||require('./rig.cjs')
const {masters}=require('./registry.json')
process.chdir(__dirname)
const out=profile.out||'../../out/expedition'
fs.mkdirSync(out,{recursive:true})
const hash=b=>crypto.createHash('sha256').update(b).digest('hex')
const verify=file=>{
  for(const line of fs.readFileSync(file,'utf8').trim().split('\n')){
    const [digest,name]=line.split('  ')
    assert.equal(hash(fs.readFileSync(name)),digest,name)
  }
}
verify('sources.sha256')
const plates=Object.fromEntries(masters.map(name=>{
  const p=PNG.sync.read(fs.readFileSync('source/'+name+'.png'))
  assert.deepEqual([p.width,p.height],name==='suits'?[1774,887]:[1254,1254])
  return [name,p]
}))
const save=(name,data,width=48,height=width)=>fs.writeFileSync(out+'/'+name+'.png',PNG.sync.write({data,width,height}))
if(profile.source){
  verify('../company/sources.sha256')
  plates.master=PNG.sync.read(fs.readFileSync(profile.source))
  assert.deepEqual([plates.master.width,plates.master.height],[1254,1254])
}
function point(name,n,x,y){
  if(name==='quartet'&&profile.source&&!profile.original.includes(n))name='master'
  const p=plates[name],suit=name==='suits'
  x=Math.floor(x);y=Math.floor(y)
  if(x<0||y<0||x>=(suit?p.width:627)||y>=(suit?p.height:627))return
  const i=((x+(suit?0:n%2*627))+(y+(suit?0:(n>>1)*627))*p.width)*4
  const d=p.data,r=d[i],g=d[i+1],b=d[i+2]
  if(r>182&&b>196&&g<.30*Math.min(r,b)&&Math.abs(r-b)<82)return
  return [r,g,b,255,x,y,.299*r+.587*g+.114*b]
}
function sample(name,n,x,y,w,h=w){
  const pixels=[]
  for(let a=-2;a<=2;a++)for(let b=-2;b<=2;b++){
    const c=point(name,n,x+w*a/7,y+h*b/7)
    if(c)pixels.push(c)
  }
  if(pixels.length<12)return
  let q=name==='quartet'&&n===2 ? .29 : .36
  // Very fine ink strokes disappear under the normal 36th percentile.
  // Keep the same grid, taking a darker real source sample in the lip box.
  if(profile.lipPercentile&&name==='quartet'&&!profile.original.includes(n)){
    const [x0,y0,x1,y1]=rig[n].lip
    if(x>=x0&&x<=x1&&y>=y0-h*.22&&y<=y1+h*.22)q=profile.lipPercentile
  }
  return pixels.sort((a,b)=>a[6]-b[6])[Math.floor(q*pixels.length)]
}
function get(g,i,name='quartet'){
  const {n,pitch:s,left,top}=g
  const x=left+(i%48+.5)*s,y=top+((i/48|0)+.5)*s
  if(name!=='cranium')return sample(name,n,x,y,s)
  const {skull:[a,b,w,h],iris:[u,v]}=rig[n]
  return sample(name,n,a+(x-u)/w,b+(y-v)/h,s/w,s/h)
}
const ids=Array.from({length:2304},(_,j)=>j)
function candidate(n,doll,dx,dy){
  const {iris,far,nose,lip}=rig[n],pitch=doll?20.6:14.25
  const left=iris[0]-pitch*((doll?26.5:29)+dx/8)
  const top=iris[1]-pitch*((doll?15.5:22.25)+dy/8)
  const g={n,pitch,left,top,dx,dy}
  const hits={iris:[],far:[],nose:[],lip:[]}
  let white=0,ink=0,shine=0
  for(const i of ids){
    if(Math.abs(i%48-(doll?26:29))>10||Math.abs((i/48|0)-(doll?15:22))>10)continue
    const c=get(g,i)
    if(!c)continue
    const [r,a,b,,x,y,Y]=c
    const near=([u,v],w,h)=>Math.abs(u-x)<=w&&Math.abs(v-y)<=h
    const eye=n===1?a-r>25:b-r>28
    if(near(iris,16,19)&&eye)hits.iris.push(i)
    if(near(far,11,16)&&eye)hits.far.push(i)
    if(near(iris,19,20)&&Math.min(r,a,b)>206)shine++
    if(near(iris,52,24)){
      if(Y>210)white++
      if(Y<60)ink++
    }
    if(near(nose,14,11)&&Y<(n===2?103:156))hits.nose.push(i)
    if(x>=lip[0]&&y>=lip[1]&&x<=lip[2]&&y<=lip[3]&&Y<(n===2?136:164))hits.lip.push(i)
  }
  const joined=hits.lip.some(j=>hits.lip.some(k=>k%48===j%48+1&&Math.abs((j/48|0)-(k/48|0))<=1))
  const gap=Math.min(...hits.lip.map(i=>i/48|0))-Math.max(...hits.nose.map(i=>i/48|0))
  const score=20*joined+18*!!hits.iris.length+15*!!hits.nose.length+14*!!hits.far.length+
      8*(Number.isFinite(gap)&&gap>=2)+8*!!white+8*!!ink+6*!!shine+2*Math.min(hits.iris.length,4)-
      2*Math.abs(hits.lip.length-(doll?3:4))-.22*(dx*dx+dy*dy)
  return {g,hits,score:+score.toFixed(2),gap,joined}
}
function scan(){
  const ranks={}
  const sheet=new PNG({width:8*144,height:8*144})
  sheet.data.fill(Buffer.from('38344dff','hex'))
  for(const [v,view] of ['bust','doll'].entries()){
    ranks[view]=rig.map((_,n)=>{
      const start=performance.now()
      const steps=profile.steps||8
      const all=Array.from({length:steps*steps},(_,k)=>candidate(n,v,(k%steps)*8/steps-4,Math.floor(k/steps)*8/steps-4)).sort((a,b)=>b.score-a.score)
      all.slice(0,8).forEach(({g},k)=>{
        for(const j of ids){
          const c=get(g,j)
          if(!c)continue
          const x=k*144+3*(j%48),y=(v*4+n)*144+3*(j/48|0)
          for(let a=0;a<3;a++)for(let b=0;b<3;b++)sheet.data.set(c.slice(0,4),4*((y+a)*sheet.width+x+b))
        }
      })
      performance.measure(`scan-${view}-${n}`,{start})
      return all
    })
  }
  save('candidates',sheet.data,sheet.width)
  fs.writeFileSync(out+'/ranks.json',JSON.stringify(ranks))
}
module.exports={scan,profile,rig,get,point,sample,save,out,ids,verify,hash}
if(require.main===module)scan()
