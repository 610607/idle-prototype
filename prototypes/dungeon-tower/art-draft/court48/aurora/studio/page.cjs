const fs=require('node:fs')
const {out}=require('./scan.cjs')
const {manifest,pack}=require('./layers.cjs')
const toneNames=require('../guide.cjs').tones.map(t=>t.name)
const {tones,cast,poses}=manifest
const sheet='data:image/png;base64,'+fs.readFileSync(out+'/candidates.png').toString('base64')
const checks=JSON.parse(fs.readFileSync(out+'/checks.json'))
const hd=manifest.design.cast.map(id=>'data:image/png;base64,'+fs.readFileSync(out+'/hd/'+id+'-head.png').toString('base64'))
for(const pp of Object.values(pack))for(const p of pp){
  delete p.direct
  for(const key in p)if(Buffer.isBuffer(p[key]))p[key]=p[key].toString('base64')
}
const html=fs.readFileSync('viewer.html','utf8')
  .replace('/*COMPOSE*/',require('./assemble.cjs').toString())
  .replace('/*PACK*/',JSON.stringify({tones,cast,poses,pack,checks,toneNames,sheet,hd}))
fs.writeFileSync(out+'/index.html',html)
