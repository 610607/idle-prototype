const {PNG}=require('pngjs'),fs=require('fs'),assert=require('node:assert/strict')
const {png,read,pix,boxes,sample,save}=require('./sample.cjs')
const cast=require('./src/cast.json'),params=require('./src/fit.json')
const sheets={},out={},info=[]
function source(key,index){
 if(!sheets[key]){
  let data=read('src/'+key+'.png')
  sheets[key]={data,rects:boxes(data)}
 }
 let {data,rects}=sheets[key]
 return [data,rects[index]]
}
function alpha(p,x,y){return p.data[pix(p,x,y)+3]===255}
function blit(p,q,x,y){
 for(let j=0;j<q.height;j++)for(let i=0;i<q.width;i++){
  if(!alpha(q,i,j))continue
  assert.ok(x+i>=0&&x+i<p.width&&y+j>=0&&y+j<p.height,'clip')
  const k=pix(q,i,j)
  p.data.set(q.data.subarray(k,k+4),pix(p,x+i,y+j))
 }
 return p
}
function still(pair,size,body=false){
 const [pic,box]=pair,[,,w,h]=box,d=size/Math.max(w,h)
 const W=Math.round(w*d),H=Math.round(h*d)
 const x=body?Math.max(1,20-Math.round(W/2)):Math.round((48-W)/2)
 return sample(pic,box,W,H,{x,y:body?46-H:Math.floor((48-H)/2),focus:body?.31:.30,contrast:1.125})
}
function fist(p){
 let max=0
 for(let y=32;y<=36;y++)for(let x=27;x<44;x++)if(alpha(p,x,y))max=Math.max(x,max)
 assert(max>29)
 let best=0,gy=34
 for(let y=31;y<38;y++){
  let n=0
  for(let x=max-3;x<=max;x++)if(alpha(p,x,y))n++
  n-=.12*Math.abs(34-y)
  if(n>best){best=n;gy=y}
 }
 return [max-2,gy]
}
function held(pair,tune,[x,y]){
 const [p,box]=pair,[w,h,gx,gy,deg]=tune,a=deg*Math.PI/180
 const l=gx*w*Math.cos(a)-gy*h*Math.sin(a),t=gx*w*Math.sin(a)+gy*h*Math.cos(a)
 const raw=sample(p,box,w,h,{x:24-l,y:24-t,angle:a,focus:.3,contrast:1.19})
 const visible=[]
 for(let j=0;j<48;j++)for(let i=0;i<48;i++)if(alpha(raw,i,j))visible.push([i-24,j-24])
 const right=Math.max(...visible.map(a=>a[0])),bottom=Math.max(...visible.map(a=>a[1]))
 const u=Math.min(x+1,47-right),v=Math.min(y,45-bottom)
 return {layer:blit(png(),raw,u-24,v-24),grip:[u,v]}
}
fs.mkdirSync('out',{recursive:true})
for(let [i,c] of cast.entries()){
 const src=t=>source(t+c.sheet,c.slot-1),body=still(src('m'),43,true),portrait=still(src('p'),47),icon=still(src('g'),43)
 const hand=fist(body),{layer,grip}=held(src('g'),params[i],hand)
 require('./palette.cjs').reduce([body,portrait],62);require('./palette.cjs').reduce([icon,layer],40)
 const front=png()
 for(let y=0;y<48;y++)for(let x=0;x<48;x++){
  if(!alpha(body,x,y)||!alpha(layer,x,y))continue
  let at=pix(body,x,y)
  if(y<=24&&x<33||((x-hand[0])**2+(y-hand[1])**2<=4&&![31,44].includes(i))){
   front.data.set(body.data.subarray(at,at+4),at)
  }
 }
 const equipped=blit(blit(blit(png(),body,0,0),layer,0,0),front,0,0)
 const assets={portrait,body,icon,held:layer,front,equipped}
 const dir='out/'+c.group+'-'+c.id
 fs.mkdirSync(dir,{recursive:true})
 for(let [k,p] of Object.entries(assets)){
  save(dir+'/'+k+'.png',p)
  if(!out[k])out[k]=png(384,288)
  PNG.bitblt(p,out[k],0,0,48,48,i%8*48,Math.floor(i/8)*48)
 }
 info.push({...c,hand,grip,pivot:[20,46],dir,rect:[i%8*48,Math.floor(i/8)*48,48,48],sourceBoxes:['p','m','g'].map(k=>src(k)[1])})
}
for(let [k,p] of Object.entries(out))save('out/'+k+'.png',p)
fs.writeFileSync('out/manifest.json',JSON.stringify(info,null,2))
