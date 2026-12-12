const {sample,suits,inside,get,square,save,out,hash}=require('./scan.cjs')
const {people,poses}=require('./rig.cjs')
const guide=require('../guide.cjs'),compose=require('./assemble.cjs')
const fs=require('node:fs'),assert=require('node:assert/strict')
const tones=guide.tones.map(t=>t.colors.map(c=>Array.from(Buffer.from(c,'hex'))))
const design=require('./registry.json')
assert.deepEqual(design.cast,people.map(p=>p.id))
assert.equal(design.size,48)
for(const line of fs.readFileSync('review.sha256','utf8').trim().split('\n')){
  const [h,file]=line.split('  ')
  assert.equal(hash(fs.readFileSync(file)),h,'review grid and palette after changing '+file)
}
const selection=require('./selection.json')
const ranks=JSON.parse(fs.readFileSync(out+'/ranks.json'))
const manifest={design,review:hash(fs.readFileSync('review.sha256')),poses,tones,cast:people.map(p=>p.name),views:{},sha256:hash(fs.readFileSync('sources.sha256'))}
function polygon(p,x,y){
  let yes=false
  for(let i=0,j=p.length-2;i<p.length;j=i,i+=2){
    if((p[i+1]>y)!==(p[j+1]>y)&&x<(p[j]-p[i])*(y-p[i+1])/(p[j+1]-p[i+1])+p[i])yes=!yes
  }
  return yes
}
function lower(p,x,y){
  for(let i=1;i<p.length;i++){
    const [a,b]=p[i-1],[c,d]=p[i]
    if(x<=c)return y>b+(d-b)*(x-a)/(c-a)
  }
  return false
}
function role(n,c){
  const [r,g,b,,x,y]=c,p=people[n]
  if(n===1 && inside(x,y,[294,496,401,610]) &&
     ((r>135&&g>70&&g>b*1.5&&r<g*2.1)||
      (x>342&&y<551&&b>134&&g>176)))return 'jewel'
  if(polygon(p.face,x,y))return 'visage'
  if(polygon(p.throat,x,y))return 'peg'
  if(lower(p.cloth,x,y))return 'cloth'
  if(x>p.offset+315&&x<460+p.offset&&y>340&&y<536)return 'side'
  if(x>p.offset+650&&y>458||y>532&&x<313)return 'back'
  if(y>530&&x>495&&x<600+p.offset&&y<655)return 'visage'
  return 'front'
}
// Reconcile the annotated hairline with the clean plate. Cast shadows on
// the upper forehead follow the fringe, never the identity underneath.
function ownership(n,c,skull){
  const slot=role(n,c)
  if(slot!=='visage'||!skull)return slot
  const [,,, ,x,y,Y]=c
  if((y<310||y<326&&x>564+n*22)&&Y<skull[6]-35)return Y<(n?65:108)?'front':'shade'
  if(x>350+n*28&&x<405+n*30&&y>344&&y<535&&Y<skull[6]-48)
    return 'side'
  if(x>318+n*31&&x<372+n*28&&y>405&&y<535&&Y<skull[6]-82)
    return 'side'
  if(x>580+n*23&&x<647+n*22&&y>341&&y<387&&Y<skull[6]-100)
    return 'front'
  return slot
}
function pigment(n,c,kind){
  const [r,g,b,,x,y,Y]=c,off=people[n].offset
  if(kind==='visage'||kind==='fill'){
    const eye=inside(x-off,y,[380,306,690,486])
    if(eye&&(r<150||g>r||b>r||b>172))return -1
    if(inside(x-off,y,[505,520,612,575])&&Y<(n?101:155))return -1
  }
  const cuts=n?[38,66,87,110,138,179,221]:[46,92,132,166,195,224,241]
  return cuts.filter(t=>Y>t).length
}
function outfit(n,j){
  const suit=people[n].suit,k=guide.necks[suit]
  const x=k+(j%48-22)*21.5,y=119+((j/48|0)-22)*30.4
  const c=sample(suits,0,x,y,21.5,30.4,.39)
  if(Math.abs(x-k)>207)return
  if(y>=86&&y<154&&Math.abs(x-k)<28){
    const peg=sample(suits,0,k+(x-k)*.48,114+(y-87)*.51,8,10)
    if(peg)return ['peg',peg,0]
  }
  if(!c)return
  const [r,g,b,,u,v]=c
  if(v<169&&Math.abs(u-k)<34&&r>g*1.12&&g>b&&b>g*.48)return ['peg',c,0]
  if(v>342&&v<525&&guide.hands[suit].some(poly=>polygon(poly,u,v)))return ['arms',c,n]
  return ['cloth',c,n]
}
function bake(v,n){
  const p=people[n],doll=v==='doll'
  const [dx,dy]=selection[v][n]
  const choice=ranks[v][n].find(({g})=>g.dx===dx&&g.dy===dy)
  assert(choice&&choice.joined&&choice.hits.iris.length&&choice.gap>=2,'review candidate '+p.id)
  const {g,hits}=choice
  const dst={tone:p.tone,doll}
  const names=['visage','fill','back','front','side','jewel','cloth','peg','arms','safe','occlusion','direct','shade']
  for(const slot of names)dst[slot]=square()
  for(const slot of ['fill','visage','peg','arms','shade'])dst[slot+'Index']=square()
  function add(j,slot,c,palette=n){
    dst[slot].set(c.slice(0,4),j*4)
    if(dst[slot+'Index']){
      const shade=pigment(palette,c,slot)
      if(shade>=0)dst[slot+'Index'].set([shade*35,shade*35,shade*35,255],j*4)
    }
  }
  const white=[255,255,255,255]
  for(let j=0;j<2304;j++){
    const c=get(g,n,j),skull=get(g,n,j,2)
    const slot=c?ownership(n,c,skull):null
    if(slot==='visage'){
      add(j,slot,c)
      const [, , , ,x,y]=c
      if(inside(x-p.offset,y,[407,311,575,454])||inside(x-p.offset,y,[614,427,651,482])||inside(x-p.offset,y,[506,483,649,574]))add(j,'safe',white)
    }else if(skull){
      add(j,'fill',skull)
    }
    if(slot && slot!=='visage'&&slot!=='peg'&&slot!=='cloth')add(j,slot,c)
    if(!slot||['peg','cloth','jewel','back'].includes(slot))add(j,'occlusion',white)
    if(skull&&slot!=='back'&&skull[4]<p.offset+475&&skull[5]<540){
      const behind=get(g,n,j,3)
      if(behind)add(j,'back',behind)
    }
    if(doll){
      const item=outfit(n,j)
      if(item)add(j,...item)
    }else if(slot==='cloth'||slot==='peg'){
      add(j,slot,c)
    }else{
      const plate=get(g,n,j,1)
      if(plate&&c){
        const x=plate[4],y=plate[5]
        if(lower(p.cloth,x,y)&&x>225&&x<500)add(j,'cloth',plate)
        else if(polygon(p.throat,x,y))add(j,'peg',plate)
      }
    }
    if(!doll&&slot==='visage'&&c[4]>335+p.offset&&c[4]<464+p.offset&&c[5]>502){
      const k=guide.necks[p.suit]
      const neck=sample(suits,0,k+(c[4]-400-p.offset)*.14,138,5)
      if(neck)add(j,'peg',[...tones[p.tone][2],255,0,0,n?80:105])
    }
    if(c&&(!doll||!['cloth','peg'].includes(slot)))add(j,'direct',c)
  }
  for(const points of Object.values(hits))for(const j of points){
    assert(dst.visage[j*4+3],p.id+' feature lost '+j)
    add(j,'safe',white)
  }
  const prefix=v+'/'+p.id+'-'
  const files={}
  for(const [name,data] of Object.entries(dst))if(Buffer.isBuffer(data)){
    save(prefix+name,data)
    files[name]=prefix+name+'.png'
  }
  manifest.views[v][n]={...choice,files,id:p.id,tone:p.tone}
  return dst
}
const pack={}
for(const v of ['bust','doll']){
  manifest.views[v]=[]
  fs.mkdirSync(out+'/'+v,{recursive:true})
  pack[v]=people.map((_,n)=>bake(v,n))
}
const base=n=>({face:n,hair:n,jewel:n,dress:n,skin:people[n].tone})
const render=(view,options,trace)=>compose(pack[view],tones,poses,options,trace)
for(const v of Object.keys(pack))for(let n=0;n<2;n++){
  const name=v+'/'+people[n].id
  save(name,Buffer.from(render(v,base(n))))
  save(name+'-head',Buffer.from(render(v,{...base(n),mode:'head'})))
}
fs.writeFileSync(out+'/manifest.json',JSON.stringify(manifest,null,2))
module.exports={base,pack,render,manifest}
