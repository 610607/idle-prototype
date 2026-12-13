const {scan,get,out}=require('./scan.cjs')
const {PNG}=require('pngjs')
const fs=require('node:fs')
const ranks=scan()
const p=new PNG({width:6*192,height:4*192})
p.data.fill(Buffer.from('373550ff','hex'))
for(const [vi,v] of ['bust','doll'].entries())for(let n=0;n<2;n++){
  ranks[v][n].slice(0,6).forEach(({g},i)=>{
    for(let j=0;j<2304;j++){
      const c=get(g,n,j)
      if(!c)continue
      for(let a=0;a<4;a++)for(let b=0;b<4;b++){
        const k=4*((192*(2*vi+n)+(j/48|0)*4+b)*p.width+192*i+j%48*4+a)
        p.data.set(c.slice(0,4),k)
      }
    }
  })
}
fs.writeFileSync(out+'/candidates.png',PNG.sync.write(p))
