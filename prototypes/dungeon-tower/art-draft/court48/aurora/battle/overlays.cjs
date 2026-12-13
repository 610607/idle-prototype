// Artist layers live outside out/. Hash raw RGBA, not PNG container metadata.
// A recipe is scoped to an exact visible combination, not an actor instance.
const fs=require('node:fs'),path=require('node:path'),crypto=require('node:crypto')
const assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const roster=require('../../party/people.json')
const {solve}=require('../../fitting/motion/skeleton.js')
const {paint48}=require('../../fitting/motion/rig.js')
const companyRig=require('./adapter.js')
const sourceDir=path.join(__dirname,'overlays')
const digest=data=>crypto.createHash('sha256').update(data).digest('hex')
const jobs=['novice','priest','hunter','mage','knight','bounty']
function example(art,f){
  return {who:art.cast[f].id,hair:art.cast[f].id,outfit:art.cast[f].id,gear:jobs[f],
    hat:['none','pin','cap'][f%3],cape:['none','moon','court'][f%3]}
}
function source(art,spec){
  const {who,hair,outfit,gear,hat,cape,clip,frame}=spec
  const index=id=>art.cast.findIndex(c=>c.id===id)
  const f=index(who)
  assert(f>=0 && index(hair)>=0 && index(outfit)>=0,'Unknown actor, hair or outfit')
  assert(gear==='none'||roster.some(([id])=>id===gear),'Unknown gear')
  assert(['none','pin','cap'].includes(hat)&&['none','court','moon','sun','dusk','pine'].includes(cape))
  assert(Object.hasOwn(art.clips,clip)&&Number.isInteger(frame)&&art.clips[clip][frame],'Unknown clip/frame')
  const rig=companyRig({},roster,{...art,overlays:null},solve,paint48)
  const look={company:f,hair,outfit,gear,hat,cape}
  const pixels=rig.render(look,clip,frame,false).pixels
  return {pixels,key:rig.overlayKey(look,clip,frame),hash:digest(pixels)}
}
function create(art,spec,dir=sourceDir,proofDir='out/company/battle'){
  const {pixels,key,hash}=source(art,spec)
  fs.mkdirSync(dir,{recursive:true})
  const base=path.join(dir,key)
  const file=path.join(proofDir,key+'.source.png')
  fs.mkdirSync(path.dirname(file),{recursive:true})
  fs.writeFileSync(file,PNG.sync.write({width:48,height:48,data:Buffer.from(pixels)}))
  if(!fs.existsSync(base+'.json')&&!fs.existsSync(base+'.png')){
    fs.writeFileSync(base+'.png',PNG.sync.write(new PNG({width:48,height:48})),{flag:'wx'})
    fs.writeFileSync(base+'.json',JSON.stringify({...spec,sha256:hash},null,2)+'\n',{flag:'wx'})
  }
  return {base,file,hash}
}
function compile(art,dir=sourceDir){
  const changes={}
  if(!fs.existsSync(dir))return changes
  const names=fs.readdirSync(dir).sort()
  for(const name of names.filter(n=>n.endsWith('.png')))assert(names.includes(name.slice(0,-4)+'.json'),'缺少覆盖层配方 '+name)
  for(const name of names.filter(n=>n.endsWith('.json'))){
    const spec=JSON.parse(fs.readFileSync(path.join(dir,name)))
    const {key,hash}=source(art,spec)
    assert.equal(name,key+'.json','覆盖层文件名与配方不符')
    if(hash!==spec.sha256)throw Error('覆盖层过期 '+key+'，请先核对新源帧 '+hash)
    const {width,height,data}=PNG.sync.read(fs.readFileSync(path.join(dir,key+'.png')))
    assert(width===48&&height===48,'覆盖层必须是 48 × 48')
    const edits=[]
    for(let j=0;j<2304;j++)if(data[j*4+3])edits.push([j,data.readUInt32BE(4*j)])
    if(edits.length)changes[key]=edits
  }
  return changes
}
if(require.main===module){
  const art=require('../../out/company/battle/library.json')
  const [who,clip,i,gear,hat,cape,hair,outfit]=process.argv.slice(2)
  const f=art.cast.findIndex(c=>c.id===who)
  assert(f>=0 && i,'用法：node aurora/battle/overlays.cjs ivan attack 4 [gear hat cape hair outfit]')
  const spec={...example(art,f),clip,frame:Number(i)}
  for(const [k,v] of Object.entries({gear,hat,cape,hair,outfit}))if(v)spec[k]=v
  console.log(create(art,spec))
}
module.exports={create,compile,example,jobs}
