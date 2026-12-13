const fs=require('node:fs'),assert=require('node:assert/strict')
const {profile,rig,get,save,out,ids,sample,hash,verify}=require('./sample.cjs')
const {cast}=require('./registry.json')
const compose=require('../studio/assemble.cjs')
const {poses}=require('../studio/rig.cjs')
const tones=require('../guide.cjs').tones.map(t=>t.colors.map(c=>Array.from(Buffer.from(c,'hex'))))
const selection=profile.selection||require('./selection.json')
const ranks=JSON.parse(fs.readFileSync(out+'/ranks.json'))
const reviewFile=profile.review||'review.sha256'
verify(reviewFile)
const manifest={cast,poses,tones,review:hash(fs.readFileSync(reviewFile)),views:{}}
function inside(p,x,y){
  let yes=false
  if(p)for(let i=0,j=p.length-2;i<p.length;j=i,i+=2)
    if((p[i+1]>y)!==(p[j+1]>y)&&x<(p[j]-p[i])*(y-p[i+1])/(p[j+1]-p[i+1])+p[i])yes=!yes
  return yes
}
function below(points,x,y){
  for(let i=1;i<points.length;i++){
    const [a,b]=points[i-1],[c,d]=points[i]
    if(x<=c)return y>=b+(d-b)*(x-a)/(c-a)
  }
  return false
}
function part(n,c){
  const p=rig[n],[r,g,b,,x,y,Y]=c
  const side=x>p.iris[0]-148&&x<p.iris[0]-58&&y>p.iris[1]-62&&y<p.iris[1]+154
  if(inside(p.face,x,y)||inside(p.cheek,x,y)){
    // Keep iris, mouth, eyebrows and face contour on one plate.
    if((side||y<p.iris[1]-80||x>p.iris[0]+60&&y<p.iris[1]-6)&&
       (b>r+3||g>r+10||b>g+25&&r<130&&Y>30))return side?'side':'front'
    if(y<p.iris[1]-69&&x>p.iris[0]-84&&Y<(n===2?132:178))return 'shade'
    return 'visage'
  }
  if(side&&((n===1&&g>r)||(n!==1&&b>r)||Y<50))return 'side'
  if(below(p.collar,x,y)){
    if(n===1&&!p.shortPony&&y>486&&x<Math.max(109,211-(y-492)*.84))return 'back'
    if(n===3&&x>405&&y<446)return 'back'
    return 'cloth'
  }
  if(inside(p.neck,x,y))return 'peg'
  if(side)return 'side'
  if(x<215||y>p.iris[1]+54)return 'back'
  return 'front'
}
function toneIndex(c,dark,feature){
  const [r,g,b,,,,Y]=c
  if(feature&&(b>=r||g>r||b>g+12||Y<60||g>197&&b>180))return -1
  return (dark?[40,67,91,112,139,180,221]:[45,85,127,162,194,224,241]).filter(q=>Y>q).length
}
function outfit(n,j){
  const k=rig[n].suit,x=k+(j%48-22)*21.5,y=119+((j/48|0)-22)*30.4
  if(Math.abs(x-k)>209)return
  if(y>=86&&y<=152&&Math.abs(x-k)<27){
    const peg=sample('suits',0,k+(x-k)*.45,114+(y-87)*.51,8,10)
    if(peg)return ['peg',peg]
  }
  const c=sample('suits',0,x,y,21.5,30.4)
  if(!c)return
  if(y<170&&Math.abs(x-k)<42&&c[0]>c[1]*1.12&&c[1]>c[2]&&c[2]>c[1]*.48)return ['peg',c]
  return ['cloth',c]
}
function bake(view,n){
  const start=performance.now()
  const doll=view==='doll',p=rig[n],who=cast[n],[dx,dy]=selection[view][n]
  const choice=ranks[view][n].find(({g})=>dx===g.dx&&dy===g.dy)
  assert(choice?.joined&&choice.gap>=2&&Object.values(choice.hits).every(a=>a.length),who.id+' grid')
  const {g,hits}=choice,protectedIds=new Set(Object.values(hits).flat())
  const dst={doll,tone:who.tone},files={}
  for(const key of ['front','side','back','visage','fill','cloth','peg','shade','safe','occlusion','arms','direct','visageIndex','fillIndex','pegIndex','shadeIndex'])dst[key]=Buffer.alloc(9216)
  const white=[255,255,255,255]
  function put(j,key,c,safe=false){
    dst[key].set(c.slice(0,4),4*j)
    const index=dst[key+'Index']
    if(index){
      const shade=toneIndex(c,n===2&&!(doll&&key==='peg'),safe)
      if(shade>=0)index.set([shade*35,shade*35,shade*35,255],4*j)
    }
  }
  for(const j of ids){
    const c=get(g,j),skull=get(g,j,'cranium')
    let slot=protectedIds.has(j)?'visage':c&&part(n,c)
    const x=c?.[4],y=c?.[5]
    const safe=protectedIds.has(j)||slot==='visage'&&x>p.iris[0]-64&&y>p.iris[1]-60&&y<p.lip[3]+11
    // Compare with the hairless bust at the same master coordinates. Isolate
    // flyaways and their shadows that cross the coarse temple boundary.
    if(slot==='visage'&&skull&&!safe){
      const u=get(g,j,'under')
      const dx=x-p.iris[0],dy=y-p.iris[1]
      if(u&&u[6]-c[6]>60&&u[6]>130&&
        ((dx>=-115&&dx<-64&&dy<67)||(dy<-59&&dx>-75&&dx<80))){
        slot=c[6]<65?'side':'shade'
      }
    }
    if(safe)put(j,'safe',white)
    if(slot==='visage')put(j,slot,c,safe)
    else if(skull)put(j,'fill',skull)
    if(['side','front','back','shade'].includes(slot))put(j,slot,c)
    if(!slot||['cloth','peg','back'].includes(slot))put(j,'occlusion',white)
    if(slot!=='back'&&skull&&x<286&&y<375){
      const rear=get(g,j,'rear')
      if(rear)put(j,'back',rear)
    }
    if(doll){
      const item=outfit(n,j)
      if(item)put(j,...item)
    }else if(slot==='cloth'||slot==='peg')put(j,slot,c)
    else{
      const u=get(g,j,'under')
      if(u&&inside(p.neck,u[4],u[5])&&!below(p.collar,u[4],u[5]))put(j,'peg',u)
      else if(u&&below(p.collar,u[4],u[5])&&u[4]<260&&slot==='back'){
        // This lock falls over the shoulder. Preserve its hidden collar under it.
        put(j,'cloth',u)
        put(j,'side',c)
      }
    }
    if(c&&(!doll||!['cloth','peg'].includes(slot)))put(j,'direct',c)
  }
  const name=view+'/'+who.id
  for(const [slot,data] of Object.entries(dst))if(Buffer.isBuffer(data)&&data.some(Boolean)){
    save(name+'-'+slot,data)
    files[slot]=name+'-'+slot+'.png'
  }
  manifest.views[view].push({...choice,files,id:who.id})
  performance.measure(`bake-${view}-${n}`,{start})
  return dst
}
const pack={},base=face=>({face,skin:cast[face].tone,hair:face,dress:face,jewel:-1,pose:'idle',mode:'all'})
const render=(view,opt,trace)=>compose(pack[view],tones,poses,opt,trace)
for(const v of ['bust','doll']){
  fs.mkdirSync(out+'/'+v,{recursive:true})
  manifest.views[v]=[]
  pack[v]=cast.map((_,i)=>bake(v,i))
  for(const [i,{id}] of cast.entries()){
    save(v+'/'+id,Buffer.from(render(v,base(i))))
    save(v+'/'+id+'-head',Buffer.from(render(v,{...base(i),mode:'head'})))
  }
}
fs.writeFileSync(out+'/manifest.json',JSON.stringify(manifest,null,2))
module.exports={pack,render,base,manifest}
