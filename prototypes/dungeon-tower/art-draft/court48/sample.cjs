const {edge}=require('./palette.cjs')
const fs=require("fs"),{PNG}=require("pngjs")
const png=(w=48,h=w)=>new PNG({width:w,height:h})
const read=path=>PNG.sync.read(fs.readFileSync(path))
const save=(path,p)=>fs.writeFileSync(path,PNG.sync.write(p))
const clamp=(v,l,h)=>Math.min(h,Math.max(l,v))
const pix=(s,x,y)=>4*(y*s.width+x)
const key=(r,g,b)=>g>70&&g-r>29&&g-b>53&&r<g*.81&&b<g*.22&&r>g*.26
// Keep the nominal grid but find a nearby empty gutter when a row is off by a few pixels.
function boxes(p,rows=4,cols=4,{adaptive=false}={}){
 const area=(vertical,a,b,c)=>{
  let n=0
  for(let i=a;i<b;i++){
   let z=vertical?pix(p,c,i):pix(p,i,c)
   if(!key(p.data[z],p.data[z+1],p.data[z+2]))n++
  }
  return n
 }
 function edge(k,vertical,a,b){
  const m=vertical?p.width:p.height
  if(!k||k===(vertical?cols:rows))return k?m:0
  let c=Math.round(k*m/(vertical?cols:rows)),best=c,low=Infinity
  // Multi-owner sheets often drift by more than 32 px. Prefer a clean
  // full gutter within this row, without moving an already clean cut.
  const radius=adaptive?Math.floor(m/(vertical?cols:rows)*.4):32
  for(let i=Math.max(0,c-radius);i<=Math.min(m-1,c+radius);i++){
   const v=area(vertical,a,b,i)+Math.abs(i-c)*(adaptive?1/(radius+1):.025)
   if(v<low){low=v;best=i}
  }
  if(adaptive&&low>=1)throw Error('No empty gutter at '+(vertical?'column ':'row ')+k)
  return best
 }
 let cells=[]
 for(let j=0;j<rows;j++){
  const u=edge(j,false,0,p.width),v=edge(j+1,false,0,p.width)
  for(let i=0;i<cols;i++){
   const l=edge(i,true,u,v),r=edge(i+1,true,u,v)
   let x0=r,x1=l,y0=v,y1=u
   for(let y=u;y<v;y++)for(let x=l;x<r;x++){
    const k=pix(p,x,y)
    if(key(p.data[k],p.data[k+1],p.data[k+2]))continue
    x0=Math.min(x,x0);x1=Math.max(x,x1);y0=Math.min(y,y0);y1=Math.max(y,y1)
   }
   cells.push([x0,y0,x1+1-x0,y1+1-y0])
  }
 }
 return cells
}
function sample(p,[x0,y0,w,h],W,H,{x=0,y=0,angle=0,canvas=png(),focus=0.31,contrast=1.12}={}){
 const d=canvas.data,c=Math.cos(angle),s=Math.sin(angle)
 for(let j=0;j<canvas.height;j++)for(let i=0;i<canvas.width;i++){
  let xx=i+.5-x,yy=j+.5-y
  let u=(xx*c+yy*s)/W,v=(yy*c-xx*s)/H
  if(u<0||v<0||u>1||v>1)continue
  let cx=x0+u*w,cy=y0+v*h,rx=w/W,ry=h/H
  let raw=[],a=0,z=0,R=0,G=0,B=0
  for(let b=Math.floor(cy-ry);b<cy+ry;b++)for(let t=Math.floor(cx-rx);t<cx+rx;t++){
   let dist=((b+.5-cy)/ry)**2+((t+.5-cx)/rx)**2
   if(dist>.85)continue
   let weight=Math.exp(-.5*dist/focus**2)
   z+=weight
   if(t<x0||b<y0||t>=x0+w||b>=y0+h)continue
   let k=pix(p,t,b),r=p.data[k],g=p.data[k+1],bl=p.data[k+2]
   if(key(r,g,bl))continue
   if(g-r>14&&g-bl>18&&bl<55&&r>g*.26)g=Math.min(g,Math.max(r,bl)+8)
   raw.push([r,g,bl,weight]);a+=weight;R+=r*weight;G+=g*weight;B+=bl*weight
  }
  if(a/z<.44||!a)continue
  ;[R,G,B]=edge(raw,[R/a,G/a,B/a],a);a=1
  const q=t=>clamp(Math.round(((t/a-120)*contrast+120)/8)*8,0,255)
  d.set([q(R),q(G),q(B),255],pix(canvas,i,j))
 }
 return canvas
}
function still(pair,size,body=false){
 const [pic,box]=pair,[,,w,h]=box,d=size/Math.max(w,h)
 const W=Math.round(w*d),H=Math.round(h*d)
 const x=body?Math.max(1,20-Math.round(W/2)):Math.round((48-W)/2)
 return sample(pic,box,W,H,{x,y:body?46-H:Math.floor((48-H)/2),focus:body?.31:.30,contrast:1.125})
}
module.exports={still,png,read,save,pix,boxes,sample}
