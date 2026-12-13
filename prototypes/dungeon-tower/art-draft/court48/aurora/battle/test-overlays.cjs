const fs=require('node:fs'),os=require('node:os'),path=require('node:path'),assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const {create,compile,example}=require('./overlays.cjs')
const {solve}=require('../../fitting/motion/skeleton.js')
const {paint48}=require('../../fitting/motion/rig.js')
const adapter=require('./adapter.js'),roster=require('../../party/people.json')
module.exports=function testOverlays(art){
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'court48-'))
  const spec={...example(art,0),clip:'attack',frame:4}
  const {base,file}=create(art,spec,dir,path.join(dir,'proof'))
  try{
    assert.deepEqual(compile(art,dir),{})
    const patch=PNG.sync.read(fs.readFileSync(base+'.png'))
    patch.data.writeUInt32BE(0x00ffabff,0)
    patch.data.writeUInt32BE(0x77bbaacc,4)
    fs.writeFileSync(base+'.png',PNG.sync.write(patch))
    create(art,spec,dir,path.join(dir,'proof'))
    const overlays=compile(art,dir)
    const rig=adapter({},roster,{...art,overlays},solve,paint48)
    const look={...spec,company:0,outfit:'own'}
    const frame=(l,i)=>Buffer.from(rig.render(l,'attack',i,false).pixels)
    const expected=PNG.sync.read(fs.readFileSync(file)).data
    expected.set(patch.data.subarray(0,8))
    assert.deepEqual(frame(look,4),expected)
    assert.equal(frame({...look,hat:'cap'},4)[3],0)
    assert.equal(frame(look,3)[3],0)
    const changed=structuredClone(art)
    changed.heads[0].face.push([2,2,0xff2200ff])
    assert.throws(()=>compile(changed,dir),/覆盖层过期/)
  }finally{
    for(const ext of ['.json','.png'])fs.unlinkSync(base+ext)
    fs.unlinkSync(file)
    fs.rmdirSync(path.dirname(file))
    fs.rmdirSync(dir)
  }
}
