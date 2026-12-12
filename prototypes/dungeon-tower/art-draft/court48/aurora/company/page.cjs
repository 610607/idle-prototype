const {out,ids,cast,views,dresser,compose}=require('./catalog.cjs')
const fs=require('node:fs')
const catalog=require(out+'/catalog.json')
const data=path=>fs.readFileSync(out+'/'+path+'.png').toString('base64')
const payload={
 catalog,checks:require(out+'/checks.json'),colors:require('../guide.cjs').tones.map(c=>c.name),
 atlases:views.map(v=>data(v+'-parts')),
 previous:ids.slice(0,3).map(i=>views.map(v=>data('four/'+v+'/'+cast[i].id)))
}
const renderer=[compose,dresser].map(fn=>fn.toString()).join('\n')
fs.writeFileSync(out+'/renderer.cjs',renderer+'\nmodule.exports={compose,dresser}\n')
const html=fs.readFileSync('viewer.html','utf8')
 .replace('/*RENDER*/',()=>renderer)
 .replace('/*DATA*/',()=>JSON.stringify(payload))
fs.writeFileSync(out+'/index.html',html)
