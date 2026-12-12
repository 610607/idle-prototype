const fs=require('node:fs')
const {out}=require('./sample.cjs')
const {manifest,pack}=require('./layers.cjs')
const {cast,poses,tones}=manifest
const toneNames=require('../guide.cjs').tones.map(t=>t.name)
const uri=name=>'data:image/png;base64,'+fs.readFileSync(out+'/'+name+'.png').toString('base64')
const hd=cast.map(c=>uri('hd/'+c.id+'-head'))
const checks=JSON.parse(fs.readFileSync(out+'/checks.json'))
for(const pp of Object.values(pack))for(const p of pp){
  delete p.direct
  for(const key in p)if(Buffer.isBuffer(p[key]))p[key]=p[key].toString('base64')
}
fs.writeFileSync(out+'/index.html',fs.readFileSync('viewer.html','utf8')
  .replace('/*COMPOSE*/',require('../studio/assemble.cjs').toString())
  .replace('/*PACK*/',JSON.stringify({cast,poses,tones,pack,hd,checks,toneNames,candidates:uri('candidates')})))
