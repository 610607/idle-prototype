// Alpha-aware resampling. Keep 48px cells, integer anchors and small gutter adjustments in source space.
const assert=require('node:assert/strict')
const fs=require('node:fs'),{createHash}=require('node:crypto')
const {png,read,save,boxes,sample:chroma}=require('../sample.cjs')
const {PNG}=require('pngjs')
process.chdir(__dirname)
for(const line of fs.readFileSync('sources.sha256','utf8').trim().split(/\r?\n/)){
  const [expected,file]=line.split('  ')
  assert.equal(createHash('sha256').update(fs.readFileSync(file)).digest('hex'),expected,file)
}
const target='../../../web/'
const sheets={
  item:{cols:6,rows:4},
  mob:{cols:4,rows:3,ys:[0,351,705,1086],xs:[[0,368,728,1048,1448],[0,374,723,1057,1448],[0,364,707,1072,1448]]},
  icon:{cols:6,rows:4,ys:[0,269,517,754,1024],xs:[[0,278,527,767,1020,1278,1536],[0,272,512,769,1016,1225,1536]]},
}
const {items,mobs,bosses,kinds}=require('./layout.json')
const output=png(12*48,12*48)
const used=new Set()
function put(index,tile,defender=false){
  assert(!used.has(index)&&index<144,'duplicate or out of bounds: '+index)
  assert(tile.width<=48&&tile.height<=48)
  let visible=0
  for(let k=3;k<tile.data.length;k+=4){
    assert(tile.data[k]===0||tile.data[k]===255,'partial alpha: '+index)
    if(tile.data[k])visible++
  }
  assert(visible>80,'empty cell: '+index)
  used.add(index)
  const left=index%12*48,top=Math.floor(index/12)*48
  if(!defender){
    PNG.bitblt(tile,output,0,0,tile.width,tile.height,left+Math.floor((48-tile.width)/2),top+(tile.height===48?0:47-tile.height))
    return
  }
  for(let x=0;x<48;x++){
    assert.equal(tile.data[4*(47*48+x)+3],0,'Foot would be clipped')
    PNG.bitblt(tile,output,x,0,1,47,left+47-x,top+1)
  }
}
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
const offsets={item:0,mob:24,icon:52}
for(const [name,{cols,rows,xs,ys}] of Object.entries(sheets)){
  const p=read('src/'+name+'.png')
  for(let j=0;j<rows;j++)for(let i=0;i<cols;i++){
    const slot=offsets[name]+j*cols+i
    if([24,34,35].includes(slot))continue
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
    put(slot,tile)
  }
}
const art=(id,key='equipped')=>read('../out/g/'+id+'/'+key+'.png')
const special=require('./evolution.cjs')()
put(24,art('mob-skeleton'),true)
put(100,art('mob-skeleton','portrait'))
mobs.forEach((id,i)=>{
  const [head,body]=special[id]||[art('mob-'+id,'portrait'),art('mob-'+id)]
  put(36+i,body,true)
  put(101+i,head)
})
bosses.forEach((id,i)=>{
  put(i<2?34+i:44+i,art('boss-'+id),true)
  put(111+i,art('boss-'+id,'portrait'))
})
items.forEach((id,i)=>put(76+i,art('item_leg-'+id),true))
kinds.forEach((id,i)=>put(118+i,art('kind-'+id)))
const talents=read(require("./talents.json").output)
boxes(talents).forEach((rect,i)=>{
  const scale=46/Math.max(rect[2],rect[3])
  const w=Math.round(rect[2]*scale),h=Math.round(rect[3]*scale)
  put(128+i,chroma(talents,rect,w,h,{x:Math.round((48-w)/2),y:Math.round((48-h)/2)}))
})
function publish(file,p){
  if(process.argv.includes('--publish'))save(target+file+'.png',p)
  else assert.deepEqual(read(target+file+'.png').data,p.data,file)
}
assert.equal(used.size,140)
publish('treasury',output)
for(const id of ['battle','hall']){
  const p=read('src/'+id+'.png')
  publish(id,sample(p,0,0,p.width,p.height,432,144,true))
}
console.log(used.size+' tiles + two backdrops')
