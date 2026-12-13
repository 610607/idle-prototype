// Reuse the G masters, before the defenders are mirrored. Two rows per layer.
const assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const {png,read,save,pix}=require('../sample.cjs')
const {mobs,bosses}=require('../treasury/layout.json')
const special=require('../treasury/evolution.cjs')
const result=png(9*48,6*48)
const ids=['mob-skeleton',...mobs.map(id=>'form-'+id),...bosses.map(id=>'boss-'+id)]
assert.equal(ids.length,18)
const cwd=process.cwd()
process.chdir('treasury')
const forms=special()
process.chdir(cwd)
for(const [i,id] of ids.entries()){
  const name=id.slice(5)
  const form=id.startsWith('form-') && forms[name]
  const base='out/g/'+id.replace('form-','mob-')+'/'
  const [portrait,body]=form||['portrait','body'].map(part=>read(base+part+'.png'))
  const equipped=form?body:read(base+'equipped.png')
  const empty=png(),held=png()
  for(let y=0;y<48;y++)for(let x=0;x<48;x++){
    const k=pix(body,x,y)
    // The knight was painted with the sword in hand. Keep his shield on the coat.
    const sword=id==='form-skeleton' && y>=19 && y<=35 && x>=(y<28?33:y<32?32:31)
    const pixel=body.data.readUInt32BE(k)
    if(!sword)empty.data.writeUInt32BE(pixel,k)
    const dressed=equipped.data.readUInt32BE(k)
    if(sword||pixel!==dressed)held.data.writeUInt32BE(dressed,k)
    assert.equal(held.data.readUInt32BE(k)||empty.data.readUInt32BE(k),dressed,id)
  }
  for(const [layer,p] of [empty,portrait,held].entries()){
    PNG.bitblt(p,result,0,0,48,48,i%9*48,(2*layer+Math.floor(i/9))*48)
  }
}
const target='../../web/wardrobe48.png'
if(process.argv.includes('--publish'))save(target,result)
else assert.deepEqual(read(target).data,result.data,'Wardrobe masters changed')
console.log('18 court costumes / portrait, body and held layers')
