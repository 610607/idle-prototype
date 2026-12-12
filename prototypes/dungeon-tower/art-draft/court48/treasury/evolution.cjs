// The four new forms come pre-equipped. Use the volume's native scale and palette.
const {read,boxes,still,save,png}=require('../sample.cjs')
const {reduce}=require('../palette.cjs')
const {restore}=require('../faces/resample.cjs')
const {PNG}=require('pngjs')
const {ids,output}=require('./evolution.json')
const regions={
  skeleton:'grin in source',
  zombie:'dark lip already visible',
  fox:[[32,27,3],[31,24,1]],
  moth:[[34,27,3],[30,24,1]]
}

module.exports=function evolution(){
  const source=read(output),rects=boxes(source,2),proof=png(192,96)
  const cast={}
  for(const [col,id] of ids.entries()){
    const pair=[still([source,rects[col]],47),still([source,rects[col+4]],43,true)]
    reduce(pair,62)
    pair.forEach((tile,body)=>{
      restore(id,body,tile,[source,rects[col+body*4]],regions[id])
      PNG.bitblt(tile,proof,0,0,48,48,48*col,48*body)
    })
    cast[id]=pair
  }
  save('../out/g/evolution.png',proof)
  return cast
}
