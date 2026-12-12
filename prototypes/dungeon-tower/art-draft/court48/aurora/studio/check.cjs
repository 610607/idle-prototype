const {base,render,pack}=require('./layers.cjs')
const {PNG}=require('pngjs')
const {out}=require('./scan.cjs')
const fs=require('fs')
function draw(items,cols,z,name){
  const w=48*z
  const sheet=new PNG({width:w*cols,height:w*Math.ceil(items.length/cols)})
  sheet.data.fill(Buffer.from('575370ff','hex'))
  for(let n=0;n<items.length;n++){
    const p=items[n]
    for(let j=0;j<2304;j++)if(p[j*4+3]){
      const x=n%cols*w+j%48*z,y=Math.floor(n/cols)*w+(j/48|0)*z
      for(let a=0;a<z;a++)for(let b=0;b<z;b++)
        sheet.data.set(p.subarray(j*4,j*4+4),((y+a)*sheet.width+x+b)*4)
    }
  }
  fs.writeFileSync(out+'/'+name+'.png',PNG.sync.write(sheet))
}
const arr=[],pieces=[]
for(let n=0;n<2;n++){
 for(const v of ['bust','doll']){
  const p=pack[v][n],a=base(n)
  arr.push(render(v,{...a,mode:'head'}),render(v,{...a,hair:-1,jewel:0}),render(v,a),render(v,{...a,hair:1-n,dress:1-n}),render(v,{...a,hair:1-n,dress:1-n,skin:n?1:3}))
  pieces.push(p.visage,p.fill,p.front,p.side,p.back,p.jewel,p.cloth,p.peg)
  let diff=0
  const b=Buffer.from(render(v,a))
  for(let j=0;j<2304;j++)if((!p.doll||p.direct[j*4+3])&&p.direct.readUInt32BE(j*4)!==b.readUInt32BE(j*4))diff++
  console.log(n,v,diff)
 }
}
draw(arr,5,5,'check')
draw(pieces,8,3,'parts')
