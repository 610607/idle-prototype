// One palette per clip avoids flickering on the face. Scale the index
// buffer by whole pixels, so both exports contain the same colours.
const {GIFEncoder,quantize,applyPalette}=require('gifenc')
const fs=require('node:fs'),path=require('node:path')
const {PNG}=require('pngjs')
const {example}=require('./overlays.cjs')
function sampleFrames(art,rig){
  return art.cast.map((_,f)=>{
    const look={...example(art,f),company:f}
    return Object.fromEntries(Object.entries(art.clips).map(([clip,t])=>
      [clip,t.map((_,i)=>Buffer.from(rig.render(look,clip,i).pixels))]))
  })
}
function grid(images,cols){
  const width=cols*48,height=48*Math.ceil(images.length/cols)
  const data=Buffer.alloc(width*height*4)
  images.forEach((pixels,f)=>{
    const bg=f%2?[45,41,66,255]:[52,47,74,255]
    for(let y=0;y<48;y++)for(let x=0;x<48;x++){
      const src=(48*y+x)*4,dst=((Math.floor(f/cols)*48+y)*width+f%cols*48+x)*4
      data.set(pixels[src+3]?pixels.subarray(src,src+4):bg,dst)
    }
  })
  return {width,height,data}
}
function gif(file,frames,scale){
  const {width:w,height:h}=frames[0],enc=GIFEncoder()
  const palette=quantize(Buffer.concat(frames.map(f=>f.data)),256)
  for(const {delay,data} of frames){
    const src=applyPalette(data,palette),idx=new Uint8Array(w*h*scale*scale)
    for(let y=0;y<h*scale;y++)for(let x=0;x<w*scale;x++)
      idx[y*w*scale+x]=src[Math.floor(y/scale)*w+Math.floor(x/scale)]
    enc.writeFrame(idx,w*scale,h*scale,{palette,repeat:0,delay})
  }
  enc.finish()
  fs.writeFileSync(file,enc.bytes())
}
function exportLoops(out,art,rig){
  const snapshots=sampleFrames(art,rig)
  const range=(clip,indices)=>indices.map(i=>({clip,i,delay:art.clips[clip][i]}))
  const clips=Object.fromEntries(Object.entries(art.clips).map(([clip,t])=>[clip,range(clip,[...t.keys()])]))
  clips.windup=range('attack',[0,1,2,3,2,1])
  for(const [label,sequence] of Object.entries(clips)){
    const frames=sequence.map(({clip,i,delay})=>({...grid(snapshots.map(row=>row[clip][i]),3),delay}))
    for(const scale of [1,3])gif(path.join(out,label+'-'+scale+'x.gif'),frames,scale)
  }
  if(process.env.COURT48_COMPARE){
    const dir=process.env.COURT48_COMPARE,base=JSON.parse(fs.readFileSync(path.join(dir,'frames.json')))
    const frames=[]
    for(const name of ['idle','walk','walk','attack','hurt','cheer','down']){
      for(const {clip,i,delay} of clips[name]){
        const cells=[...base.map(row=>Buffer.from(row[clip][i],'base64')),...snapshots.map(row=>row[clip][i])]
        frames.push({...grid(cells,6),delay})
      }
    }
    gif(path.join(out,'comparison.gif'),frames,3)
    const rows=['idle','walk','attack','hurt','cheer','down'].map(c=>{
      const i={idle:0,walk:2,attack:4,hurt:2,cheer:3,down:3}[c]
      return snapshots.flatMap((r,n)=>[Buffer.from(base[n][c][i],'base64'),r[c][i]])
    })
    const board=grid(rows.flat(),12)
    const image=new PNG({width:board.width*2,height:board.height*2})
    for(let y=0;y<image.height;y++)for(let x=0;x<image.width;x++){
      const j=4*((y>>1)*board.width+(x>>1))
      image.data.set(board.data.subarray(j,j+4),4*(y*image.width+x))
    }
    fs.writeFileSync(path.join(out,'comparison.png'),PNG.sync.write(image))
  }
}
module.exports={sampleFrames,exportLoops}
if(require.main===module){
  const {art,rig}=require('./proof.cjs')
  const dir=process.argv[2]
  if(!dir)throw Error('Specify a new snapshot directory')
  const rows=sampleFrames(art,rig).map(row=>Object.fromEntries(
    Object.entries(row).map(([clip,list])=>[clip,list.map(p=>p.toString('base64'))])))
  fs.mkdirSync(dir,{recursive:true})
  fs.writeFileSync(path.join(dir,'frames.json'),JSON.stringify(rows),{flag:'wx'})
  fs.copyFileSync('out/company/battle/proof.png',path.join(dir,'proof.png'))
}
