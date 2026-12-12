const {pack,render,base,manifest}=require('./layers.cjs')
const {ids,save}=require('./sample.cjs')
function sheet(name,rows,z){
  const w=rows[0].length*z*48,h=rows.length*z*48,d=Buffer.alloc(w*h*4)
  d.fill(Buffer.from('39364fff','hex'))
  rows.forEach((row,y)=>row.forEach((rgba,x)=>{
    for(const j of ids)if(rgba[j*4+3]){
      const k=((48*y+(j/48|0))*w+48*x+j%48)*z
      for(let a=0;a<z;a++)for(let b=0;b<z;b++)
        d.set(rgba.subarray(4*j,4*j+4),4*(k+w*a+b))
    }
  }))
  save(name,d,w,h)
}
const rows=[],cross=[]
for(const [n] of manifest.cast.entries()){
  const a=base(n)
  rows.push(['bust','doll'].flatMap(v=>['head','wig','all'].map(mode=>render(v,{...a,mode}))))
  cross.push(manifest.cast.flatMap((_,hair)=>['bust','doll'].map(v=>render(v,{...a,hair,dress:(hair+1)%4}))))
}
sheet('proof',rows,4)
sheet('cross',cross,3)
