const {png,save,read}=require('../../sample.cjs')
const {rest,size,parents}=require('./standard.js')
const {PNG}=require('pngjs')
const dir='fitting/motion/attachments/'
// Neutral right-facing mannequin. The silhouette and colored attachment pins
// come from the same rest frame that the solver uses.
function mannequin(){
  const scale=12,guide=png(size*scale)
  const pixels=png()
  pixels.data.fill(0)
  const dot=(x,y,c)=>pixels.data.writeUInt32BE(c,4*(y*size+x))
  const disc=(x,y,rx,ry,c)=>{
    for(let i=-rx;i<=rx;i++)for(let j=-ry;j<=ry;j++)
      if((i/rx)**2+(j/ry)**2<=1)dot(x+i,y+j,c)
  }
  for(const [key,parent] of Object.entries(parents)){
    if(!parent || key==='root'||key==='pelvis')continue
    const [x,y]=rest[key],[u,v]=rest[parent]
    for(let k=0;k<=16;k++)disc(Math.round(x+(u-x)*k/16),Math.round(y+(v-y)*k/16),2,2,0x948aaaff)
  }
  const [cx,cy]=rest.chest
  disc(cx,cy+2,7,7,0xbeb5d1ff)
  const [x,y]=rest.brow
  disc(x-3,y-2,12,11,0xdcd8eaff)
  disc(x+5,y+1,1,2,0x372d48ff)
  for(const [key,c] of Object.entries({neck:0xffcf65ff,brow:0xffcf65ff,chest:0x57ccecff,pelvis:0xff7d97ff}))
    disc(...rest[key],1,1,c)
  for(let y=0;y<guide.height;y++)for(let x=0;x<guide.width;x++){
    const c=pixels.data.readUInt32BE(4*(Math.floor(y/scale)*size+Math.floor(x/scale)))
    guide.data.writeUInt32BE(c||0x80ff00ff,4*(y*guide.width+x))
  }
  return guide
}
module.exports=mannequin
if(require.main===module){
  save(dir+'mannequin.png',mannequin())
  const ref=png(96)
  for(const [i,name] of ['jade','party-novice-1','form-fox','form-moth'].entries()){
    const p=read('out/workshop/'+name+'/original.png')
    PNG.bitblt(p,ref,0,0,size,size,i%2*size,Math.floor(i/2)*size)
  }
  save(dir+'style.png',ref)
}
