// The selected atlas is shared by the two independent publishers.
// Row 0: native portraits. Row 1: paper-doll bases or static equipped monsters.
const {PNG}=require('pngjs')
const {png,read,save}=require('../sample.cjs')
const assert=require('node:assert/strict')
const ids=['novice','hunter','skeleton']
const file=__dirname+'/selected.png'

let atlas
function cell(id,body=false){
  const col=ids.indexOf(id)
  if(col<0)return null
  const result=png()
  atlas ??= read(file)
  PNG.bitblt(atlas,result,48*col,body?48:0,48,48,0,0)
  return result
}

if(require.main===module){
  process.chdir(__dirname)
  const sheet=png(48*ids.length,96)
  for(const [col,id] of ids.entries()){
    const study=kind=>read('out/'+id+'-G-'+kind+'.png')
    const equipped=study('equipped')
    let pose=equipped
    if(id!=='skeleton'){
      // Transfer just the G face changes. The character's normal gear is
      // already animated by the rig, so it must not be baked into the body.
      const original=read('out/'+id+'-base-equipped.png')
      const body=read('../out/kind-'+id+'/body.png')
      for(let k=0;k<equipped.data.length;k+=4){
        const ref=original.data.readUInt32BE(k)
        const pixel=equipped.data.readUInt32BE(k)
        if(pixel===ref)continue
        assert.equal(body.data.readUInt32BE(k),ref,'Face overlaps equipment')
        body.data.writeUInt32BE(pixel,k)
      }
      pose=body
    }
    PNG.bitblt(study('portrait'),sheet,0,0,48,48,col*48,0)
    PNG.bitblt(pose,sheet,0,0,48,48,col*48,48)
  }
  if(process.argv.includes('--publish'))save(file,sheet)
  else assert.deepEqual(read(file).data,sheet.data,'Selected faces differ from G')
}
module.exports=cell
