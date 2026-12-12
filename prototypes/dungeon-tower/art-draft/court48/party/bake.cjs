// Run from court48 after the first volume has been built.
const {PNG}=require('pngjs'),fs=require('node:fs'),assert=require('node:assert/strict')
const {createHash}=require('node:crypto')
const {boxes,read,png,sample,save}=require('../sample.cjs')
const {reduce}=require('../palette.cjs')
const {restore}=require('../faces/resample.cjs')
const people=require('./people.json'),fit=require('../src/fit.json')
const cast=require('../out/manifest.json')
const web='../../web/'
for(const entry of fs.readFileSync('party/sources.sha256','utf8').trim().split('\n')){
 const [sha,name]=entry.split('  ')
 assert.equal(createHash('sha256').update(fs.readFileSync('party/'+name)).digest('hex'),sha,name)
}
const pair=path=>{const pic=read(path);return boxes(pic).map(box=>[pic,box])}
const portraits=pair('party/src/p4.png'),bodies=pair('party/src/m4.png'),items=pair('src/g3.png')
const sheet=png(48*9,48*12),faces=png(48*9,48*4)
function add(dest,i,p){PNG.bitblt(p,dest,0,0,48,48,i%9*48,Math.floor(i/9)*48)}
function cut([pic,box],body){
 const [,,w,h]=box,ratio=(body?43:47)/Math.max(w,h)
 const W=Math.round(w*ratio),H=Math.round(h*ratio)
 return sample(pic,box,W,H,{x:body?Math.max(1,20-Math.round(W/2)):Math.round((48-W)/2),y:body?46-H:Math.floor((48-H)/2),focus:body?.31:.30,contrast:1.125})
}
fs.mkdirSync('party/out/before',{recursive:true})
let n=0
people.forEach(([id,,,,names],col)=>{
 const idx=cast.findIndex(c=>c.group==='kind'&&c.id===id),c=cast[idx]
 const dir='out/g/kind-'+id
 add(sheet,col,read(dir+'/body.png'))
 add(faces,col,read(dir+'/portrait.png'))
 add(faces,col+27,read(c.dir+'/icon.png'))
 for(let row=1;row<names.length;row++,n++){
  const portrait=cut(portraits[n],false),body=cut(bodies[n],true)
  reduce([body,portrait],62)
  const key=id+'-'+row
  save('party/out/before/'+key+'-portrait.png',portrait)
  save('party/out/before/'+key+'-body.png',body)
  restore(key,false,portrait,portraits[n])
  restore(key,true,body,bodies[n])
  add(sheet,col+row*9,body);add(faces,col+row*9,portrait)
 }
 // Sample each orientation from the source, with identical hand origin [24,24].
 const [pic,box]=items[c.slot-1]
 const [w,h,x,y]=fit[idx]
 const angles=[-28,0,18,34,55,76,96,118,143]
 const gear=angles.map(deg=>{
  const a=deg*Math.PI/180,cs=Math.cos(a),sn=Math.sin(a)
  return sample(pic,box,w,h,{angle:a,x:24-w*x*cs+h*y*sn,y:24-w*x*sn-h*y*cs,focus:.3,contrast:1.17})
 })
 reduce(gear,40)
 gear.forEach((s,i)=>add(sheet,(3+i)*9+col,s))
})
assert.equal(n,16)
save('party/out/portraits.png',faces)
save('party/out/atlas.png',sheet)
for(const [name,image] of [['party48',sheet],['faces48',faces]]){
  const file=web+name+'.png'
  if(process.argv.includes('--publish'))save(file,image)
  else assert.deepEqual(read(file).data,image.data,name+' differs, review before --publish')
}
console.log('25 identities / 9 kits / 9 orientations')
