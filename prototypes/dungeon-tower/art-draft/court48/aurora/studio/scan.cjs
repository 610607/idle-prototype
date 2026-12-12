const {PNG}=require('pngjs')
const fs=require('node:fs'), crypto=require('node:crypto'),assert=require('node:assert/strict')
const {people,views}=require('./rig.cjs')
process.chdir(__dirname)
const out='../../out/studio'
fs.mkdirSync(out,{recursive:true})
const hash=b=>crypto.createHash('sha256').update(b).digest('hex')
for(const line of fs.readFileSync('sources.sha256','utf8').trim().split('\n')){
  const [h,file]=line.split('  ')
  assert.equal(hash(fs.readFileSync(file)),h,file)
}
const read=name=>PNG.sync.read(fs.readFileSync(name+'.png'))
const imgs=['duo','under','cranium','rear'].map(n=>read('source/'+n))
const suits=read('../raw/team-sockets')
for(const p of [...imgs,suits])assert(p.width===1774&&p.height===887)
const square=()=>Buffer.alloc(48*48*4)
function save(name,data){
  fs.writeFileSync(out+'/'+name+'.png',PNG.sync.write({width:48,height:48,data}))
}
function key(p,x,y,left=0,width=887){
  x=Math.floor(x);y=Math.floor(y)
  if(x<0||x>=width||y<0||y>=887)return
  const k=(y*1774+left+x)*4,d=p.data,r=d[k],g=d[k+1],b=d[k+2]
  if(r>95&&b>105&&g<.52*Math.min(r,b))return
  return [r,g,b,255,x,y,.299*r+.587*g+.114*b]
}
// Each returned point identifies one real source pixel and its position in
// the HD mask. No local warping, extra facial lines or resampling of parts.
function sample(p,side,x,y,sx,sy=sx,q=.36){
  const a=[]
  for(let j=-2;j<=2;j++)for(let i=-2;i<=2;i++){
    const c=key(p,x+i*sx/7,y+j*sy/7,side*887,p===suits?1774:887)
    if(c)a.push(c)
  }
  if(a.length<12)return
  return a.sort((a,b)=>a[6]-b[6])[Math.floor(q*a.length)]
}
const inside=(x,y,[l,t,r,b])=>x>=l&&x<=r&&y>=t&&y<=b
function grid(view,n,dx,dy){
  const [pitch,left,top]=views[view]
  return {pitch,left:left+people[n].offset+pitch*dx/8,top:top+pitch*dy/8,dx,dy}
}
function get(g,n,j,layer=0){
  const x=g.left+(j%48+.5)*g.pitch,y=g.top+((j/48|0)+.5)*g.pitch
  return sample(imgs[layer],n,x,y,g.pitch)
}
function rank(view,n){
  const p=people[n],list=[]
  const slots=['iris','far','nose','lip']
  for(let dy=-4;dy<4;dy++)for(let dx=-4;dx<4;dx++){
    const g=grid(view,n,dx,dy),hits={iris:[],far:[],nose:[],lip:[]}
    let glint=0,white=0,ink=0
    for(let j=0;j<2304;j++){
      const x=g.left+(j%48+.5)*g.pitch,y=g.top+((j/48|0)+.5)*g.pitch
      if(x<374||x>720||y<316||y>590)continue
      const c=get(g,n,j)
      if(!c)continue
      const [r,h,b,,u,v,Y]=c
      for(const k of slots){
        if(!inside(u,v,p[k]))continue
        if(k==='nose'||k==='lip'){
          if(Y<(n?110:166))hits[k].push(j)
        }else if((n?h-r:b-r)>25)hits[k].push(j)
        else if(k==='iris'&&Math.min(r,h,b)>200)glint++
      }
      if(inside(u,v,[404+p.offset,345,555+p.offset,452])){
        if(Y<65)ink++
        if(Math.min(r,h,b)>187)white++
      }
    }
    const {lip,nose,iris,far}=hits
    const joined=lip.some(a=>lip.some(b=>b%48===a%48+1&&Math.abs((a/48|0)-(b/48|0))<=1))
    const gap=lip.length&&nose.length?Math.min(...lip.map(a=>a/48|0))-Math.max(...nose.map(a=>a/48|0)):0
    const score=24*joined+14*(gap>=2)+10*!!nose.length+12*!!far.length+
      8*!!white+6*!!ink+8*!!glint+4*Math.min(iris.length,4)-2*Math.abs(lip.length-(view==='bust'?4:3))-.18*(dx*dx+dy*dy)
    list.push({g,score:+score.toFixed(2),hits,gap,joined,white,glint,ink})
  }
  return list.sort((a,b)=>b.score-a.score)
}
function scan(){
  const result={}
  for(const v of Object.keys(views)){
    result[v]=people.map((_,n)=>rank(v,n))
  }
  fs.writeFileSync(out+'/ranks.json',JSON.stringify(result))
  return result
}
module.exports={key,out,save,square,grid,get,scan,sample,suits,imgs,hash,inside}
if(require.main===module)scan()
