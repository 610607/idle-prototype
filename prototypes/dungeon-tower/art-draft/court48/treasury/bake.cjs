// Alpha-aware resampling. Keep 48px cells, integer anchors and small gutter adjustments in source space.
const fs=require('node:fs'), assert=require('node:assert/strict')
const {png,read,save}=require('../sample.cjs')
const {PNG}=require('pngjs')
process.chdir(__dirname)
const target='../../../web/'
const sheets={
  item:{cols:6,rows:4},
  mob:{cols:4,rows:3,ys:[0,351,705,1086],xs:[[0,368,728,1048,1448],[0,374,723,1057,1448],[0,364,707,1072,1448]]},
  form:{cols:4,rows:4,ys:[0,311,621,932,1254],xs:[[0,317,626,937,1254],[0,313,631,935,1254],[0,317,625,944,1254],[0,315,602,940,1254]]},
  icon:{cols:6,rows:4,ys:[0,269,517,754,1024],xs:[[0,278,527,767,1020,1278,1536],[0,272,512,769,1016,1225,1536]]},
  leg:{cols:6,rows:4,ys:[0,254,511,761,1024],xs:[null,[0,250,514,764,1018,1266,1536],[0,256,512,751,1014,1270,1536]]}
}
const {restoreForm}=require('../faces/resample.cjs')
const selected=require('../faces/selected.cjs')
const output=png(12*48,9*48)
function sample(p,x0,y0,w,h,W,H,opaque=false){
  const result=png(W,H), {data}=result
  for(let y=0;y<H;y++)for(let x=0;x<W;x++){
    let sum=0,r=0,g=0,b=0
    for(let j=0;j<5;j++)for(let i=0;i<5;i++){
      const u=Math.floor(x0+(x+.18+i*.16)*w/W), v=Math.floor(y0+(y+.18+j*.16)*h/H)
      const k=4*(u+v*p.width)
      if(p.data[k+3]<145)continue
      sum++;r+=p.data[k];g+=p.data[k+1];b+=p.data[k+2]
    }
    if(sum<11)continue
    const k=4*(x+W*y)
    for(const [c,s] of [r,g,b].entries()){
      const a=s/sum
      data[k+c]=Math.min(255,Math.max(0,Math.round((a+(a-100)*(opaque?.035:.13))/6)*6))
    }
    data[k+3]=255
  }
  return result
}
let slot=0
for(const [name,{cols,rows,xs,ys}] of Object.entries(sheets)){
  const p=read('src/'+name+'.png')
  for(let j=0;j<rows;j++)for(let i=0;i<cols;i++){
    if(slot===24){slot++;continue} // Replaced by the G model below.
    const X=k=>xs?.[j]?.[k]??k*p.width/cols,Y=k=>ys?.[k]??k*p.height/rows
    let l=X(i+1),r=0,t=Y(j+1),b=0
    for(let y=Y(j);y<Y(j+1);y++)for(let x=X(i);x<X(i+1);x++){
      if(p.data[(y*p.width+x)*4+3]<190)continue
      l=Math.min(l,x);r=Math.max(r,x);t=Math.min(t,y);b=Math.max(b,y)
    }
    const w=r-l+1,h=b-t+1,scale=46/Math.max(w,h)
    const W=Math.round(w*scale),H=Math.round(h*scale)
    assert(W>10&&H>10,name+' '+slot)
    const tile=sample(p,l,t,w,h,W,H)
    if(name==='form')restoreForm(slot,tile,p,l,t,w,h)
    PNG.bitblt(tile,output,0,0,W,H,(slot%12)*48+Math.floor((48-W)/2),Math.floor(slot/12)*48+47-H)
    slot++
  }
}
// Slot 24 faces invading parties on the left. Keep the last row clear
// as in the rest of the mob atlas. Slot 100 holds the unmirrored portrait.
assert.equal(slot,100)
const soldier=selected('skeleton',true)
for(let x=0;x<48;x++){
  assert.equal(soldier.data[4*(47*48+x)+3],0,'Foot would be clipped')
  PNG.bitblt(soldier,output,x,0,1,47,47-x,2*48+1)
}
PNG.bitblt(selected('skeleton'),output,0,0,48,48,4*48,8*48)
slot++
function publish(file,p){
  if(process.argv.includes('--publish'))save(target+file+'.png',p)
  else assert.deepEqual(read(target+file+'.png').data,p.data,file)
}
publish('treasury',output)
for(const id of ['battle','hall']){
  const p=read('src/'+id+'.png')
  publish(id,sample(p,0,0,p.width,p.height,432,144,true))
}
console.log(slot+' tiles + two backdrops')
