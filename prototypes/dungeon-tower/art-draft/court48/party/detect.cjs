// Fit a thin, dark lip stroke between two lighter bands on the original
// green-screen sheet. Reproject through the same crop as the 48 px portrait.
const {read,boxes,pix}=require('../sample.cjs')
const roster=require('./people.json'), cast=require('../src/cast.json')
function sources(){
  const sheets=['src/p3.png','party/src/p4.png'].map(path=>{
    const image=read(path)
    return {image,rects:boxes(image)}
  })
  const refs=[]
  let extra=0
  roster.forEach(([kind,,,,names],col)=>{
    names.forEach((name,row)=>{
      const {image,rects}=sheets[row?1:0]
      const slot=row?extra++:cast.find(c=>c.group==='kind'&&c.id===kind).slot-1
      const [x,y,w,h]=rects[slot],scale=47/Math.max(w,h)
      const W=Math.round(w*scale),H=Math.round(h*scale)
      const left=Math.round((48-W)/2),top=Math.floor((48-H)/2)
      const at=(u,v)=>{
        const k=pix(image,Math.floor(x+(u-left)*w/W),Math.floor(y+(v-top)*h/H))
        const r=image.data[k],g=image.data[k+1],b=image.data[k+2]
        return g>r+30?-100:(r+2*g+b)/4
      }
      refs[row*9+col]={kind,name,row,at}
    })
  })
  return refs
}
function findLip(at){
  let best={score:-Infinity}
  for(let x=31;x<=40;x+=.25)for(let y=22;y<=30;y+=.25)for(const slope of [0,.17,.33,.5]){
    let score=0
    for(let i=-6;i<=6;i++){
      const u=x+i*.25,v=y+slope*i*.25
      const hi=Math.min(at(u,v-.85),at(u,v+.85))
      const lo=Math.min(at(u,v-.1),at(u,v+.1))
      score+=hi<85||lo<0?-55:Math.min(125,hi-lo)
    }
    score/=13
    if(score>best.score)best={x:x-.5,y:y-.5,score}
  }
  return best
}

// In these right-facing portraits the sclera is left of the iris and the
// heavy upper lash crosses both. Search on the large original, before quantizing.
function findEye(at,lip){
  let best={score:-Infinity}
  for(let x=29;x<=38;x+=.25)for(let y=16;y<=23.5;y+=.25){
    let score=0
    for(const d of [-.45,0,.45]){
      const white=at(x-1.65,y+d), pupil=at(x,y+d)
      const lash=Math.min(at(x-1+d,y-1.65),at(x-1+d,y-2))
      const cheek=at(x+d,y+2.25)
      score+=(white<180||pupil<0||lash<0||cheek<95)?-100:
        (white-lash)*.45+(white-pupil)*.4+(cheek-lash)*.15
    }
    score/=3
    score-=12*Math.abs(lip.x-x+0.5-3)+10*Math.abs(lip.y-y+0.5-7.3)
    if(score>best.score)best={x:x-.5,y:y-.5,score}
  }
  return best
}
module.exports={sources,findLip,findEye}
