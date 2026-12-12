// Publish only the data required by the Python game build. Compare decoded
// bytes so different Node/zlib versions can verify the same release.
const fs=require('node:fs')
const path=require('node:path')
const {gzipSync,gunzipSync}=require('node:zlib')
const {PNG}=require('pngjs')
const assert=require('node:assert/strict')
const src=path.resolve(__dirname,'../../out/company')
const dest=path.resolve(__dirname,'../../../../web/company48')
const write=process.argv.includes('--write')
if(write)fs.mkdirSync(dest,{recursive:true})
for(const name of ['catalog.json','bust-parts.png','battle/library.json']){
  const raw=fs.readFileSync(path.join(src,name))
  const compress=name.startsWith('battle/')
  const file=path.join(dest,path.basename(name)+(compress?'.gz':''))
  if(write)fs.writeFileSync(file,compress?gzipSync(raw,{level:9}):raw)
  const stored=fs.readFileSync(file)
  const decode=data=>name.endsWith('.png')?PNG.sync.read(data).data:data
  assert(decode(raw).equals(decode(compress?gunzipSync(stored):stored)),name+' is out of date')
  console.log(path.basename(file),stored.length,'bytes')
}
