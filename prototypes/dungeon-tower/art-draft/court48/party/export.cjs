const fs=require('node:fs'),{PNG}=require('pngjs')
const {png,read,save}=require('../sample.cjs'),roster=require('./people.json')
const sequence=require('./sequence.cjs')
const leaders=require('../../../content/tower.json').bosses.map(b=>b.from).filter(Boolean)
const rig=require('../../../web/party48.js')(roster,read('party/out/atlas.png').data,read('party/out/portraits.png').data)
const root='party/out/cards'
const manifest=[]
for(const [kind,title,,,names] of roster)for(let id=0;id<names.length;id++){
  const base=rig.identity({kind,id})
  const roles=['visitor','captive','guard']
  if(leaders.includes(kind))roles.push('lord')
  for(const role of roles){
    const look=rig.uniform({...base,captain:role==='lord'},role)
    if(!look)continue
    const path=kind+'-'+id+'/'+role
    fs.mkdirSync(root+'/'+path,{recursive:true})
    const tile=png(),sheet=png(384,288)
    const strip=png(48*rig.expressions.length,48)
    rig.expressions.forEach((key,i)=>{
      tile.data.set(rig.portrait(look,true,key))
      PNG.bitblt(tile,strip,0,0,48,48,i*48,0)
    })
    save(root+'/'+path+'/expressions.png',strip)
    tile.data.set(rig.portrait(look,true,rig.mood(look)))
    save(root+'/'+path+'/face.png',tile)
    const card=sequence(rig,look,true,(pose,x,y)=>{
      tile.data.set(pose.pixels)
      PNG.bitblt(tile,sheet,0,0,48,48,x,y)
    })
    save(root+'/'+path+'/sheet.png',sheet)
    fs.writeFileSync(root+'/'+path+'/card.json',JSON.stringify(card,null,2)+'\n')
    manifest.push({path,title,name:names[id],role})
  }
}
fs.writeFileSync(root+'/manifest.json',JSON.stringify(manifest,null,2)+'\n')
console.log(manifest.length+' role sets in '+root)
