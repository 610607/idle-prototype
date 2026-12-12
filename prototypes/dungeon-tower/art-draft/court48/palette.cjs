// Re-select the local edge color from the source, then share a character palette.
const delta=(a,b)=>.28*(a[0]-b[0])**2+.53*(a[1]-b[1])**2+.19*(a[2]-b[2])**2
function edge(raw,avg,z){
 const spread=Math.sqrt(raw.reduce((s,c)=>s+c[3]*delta(c,avg),0)/z)
 if(spread<9)return avg
 const t=Math.min(1,(spread-9)/40)
 let best=Infinity,med=avg
 const colors=new Map()
 for(const c of raw){
  const key=((c[0]>>4)*256+(c[1]>>4)*16+(c[2]>>4))
  if(!colors.has(key)||c[3]>colors.get(key)[3])colors.set(key,c)
 }
 const candidates=[...colors.values()].sort((a,b)=>b[3]-a[3]).slice(0,9)
 for(const c of candidates){
  const cost=raw.reduce((s,v)=>s+v[3]*Math.min(82,Math.sqrt(delta(c,v))),0)/z+4*(1-c[3])
  if(cost<best){med=c;best=cost}
 }
 return avg.map((v,i)=>v+(med[i]-v)*(.31+.31*t))
}
function reduce(pics,count=56,fixed){
 const points=[]
 for(let p of pics){
  for(let k=0;k<p.data.length;k+=4)if(p.data[k+3])points.push([p.data[k],p.data[k+1],p.data[k+2],p.data,k])
 }
 let pal=fixed??[[16,8,30]],dist=points.map(()=>Infinity)
 while(!fixed&&pal.length<count){
  let next=0
  for(let i=0;i<points.length;i++){
   dist[i]=Math.min(dist[i],delta(points[i],pal.at(-1)))
   if(dist[i]>dist[next])next=i
  }
  if(dist[next]<16)break
  pal.push(points[next].slice(0,3))
 }
 for(let r=fixed?6:0;r<7;r++){
  const bins=pal.map(()=>[0,0,0,0])
  for(let col of points){
   let m=0,d=Infinity
   for(let i=0;i<pal.length;i++){
    const v=delta(col,pal[i])
    if(v<d){m=i;d=v}
   }
   if(r===6)col[3].set(pal[m],col[4])
   for(let k=0;k<3;k++)bins[m][k]+=col[k]
   bins[m][3]++
  }
  if(r===6)return pal
  pal=bins.map((b,i)=>b[3]?b.slice(0,3).map(k=>Math.round(k/b[3])):pal[i])
 }
}
module.exports={edge,reduce}
