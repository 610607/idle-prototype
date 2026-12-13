// Study only. Source rectangles are [x,y,w,h] in the unscaled edit sheet
// (E/F) or relative to the individual first-volume source crop (G).
const fs = require('node:fs')
const assert = require('node:assert/strict')
const {read,save,pix} = require('../sample.cjs')
process.chdir(__dirname)
const edit = read('src/studies.png')
const roster = require('../out/manifest.json')
const people = {
  novice: {
    E:[338,278,43,17], F:[338,790,43,17],
    cheek:[268,787], nose:[382,779], lip:[362,813],
    portrait:{G:[193,157,30,14], box:[24,23,37,30], mouth:[31,26,4], natural:[31,26,5],
      // [y,x,span] samples along the inner contour, from ear to chin.
      jaw:[[24,24,2],[25,24,3],[26,24,4],[27,25,5],[28,27,5],[29,30,4],[30,32,3]], tip:[36,24]},
    equipped:{G:[143,129,24,11], box:[20,21,28,24], mouth:[24,22,3], natural:[25,22,3],
      jaw:[[21,20,1],[22,20,2],[23,21,3],[24,23,3]], tip:[28,21]}
  },
  hunter: {
    E:[892,293,37,13], F:[892,805,37,13],
    cheek:[851,821], nose:[936,792], lip:[916,823],
    portrait:{G:[223,168,27,13], box:[32,25,41,31], mouth:[35,27,4], natural:[36,27,4],
      jaw:[[26,33,1],[27,33,1],[28,32,3],[29,32,4],[30,33,5],[31,35,4]], tip:[40,25]},
    equipped:{G:[185,140,21,9], box:[25,21,31,25], mouth:[28,23,2], natural:[28,23,3],
      jaw:[[22,26,1],[23,25,2],[24,25,3],[25,26,3]], tip:[31,21]}
  },
  skeleton:{
    E:[1333,262,65,23], F:[1333,774,65,23],
    portrait:{G:[176,138,40,21], box:[29,23,36,30], mouth:[30,25,7]},
    equipped:{G:[141,114,36,16], box:[24,20,30,23], mouth:[25,21,6]}
  }
}
const get = (im,x,y) => Array.from(im.data.subarray(pix(im,x,y),pix(im,x,y)+3))
const mix = (a,b,t) => a.map((v,i)=>Math.round(v+(b[i]-v)*t))
const mean = colors => colors.reduce((a,b)=>a.map((v,i)=>v+b[i]),[0,0,0]).map(v=>Math.round(v/colors.length))

// Follow the thin original seam, retaining both its slope and its color.
// Use column minima before reducing resolution, so skin cannot erase the line.
function trace(im,[x,y,w,h],n) {
  const columns = []
  for(let i=x;i<x+w;i++){
    const col = Array.from({length:h},(_,j)=>({y:y+j,color:get(im,i,y+j)}))
    columns.push(col.sort((a,b)=>a.color[1]-b.color[1])[0])
  }
  return Array.from({length:n},(_,i)=>{
    const group = columns.slice(Math.floor(i*w/n),Math.floor((i+1)*w/n))
    return {y:mean(group.map(p=>[p.y]))[0],color:mean(group.map(p=>p.color))}
  })
}

function human({im,rect,profile,frame,variant,small,base,put}) {
  const [x,y,w] = frame.mouth
  const [u,v] = frame.tip
  const skin = get(base,x-1,y)
  const cheek = get(edit,...profile.cheek)
  const sculpt = variant==='F'
  const original = variant==='G'
  // Clear the washed-out remnants on both ends before resampling the seam.
  for(let j=y-1;j<=y+1;j++)for(let i=x;i<=x+w;i++){
    if(get(base,i,j)[1]>=205) put(i,j,skin)
  }
  for(const [j,i,span] of frame.jaw){
    const len = sculpt ? span : 1
    for(let k=0;k<len;k++) put(i+k,j,mix(skin,cheek,(sculpt?1:.55)*(1-.55*k/len)))
  }
  if(sculpt){
    put(u,v,mix(skin,get(edit,...profile.nose),.67))
    if(!small){
      put(u-1,v,mix(skin,get(edit,...profile.nose),.3))
      put(x+2,y+2,mix(skin,get(edit,...profile.lip),.32))
      put(x+3,y+2,mix(skin,get(edit,...profile.lip),.20))
    }
  }
  const [left,row,n] = original ? frame.natural : [x,y,w + Number(sculpt && !small && profile===people.novice)]
  const samples = trace(im,rect,n)
  const ink = mean(samples.map(p=>p.color))
  samples.forEach((p,i)=>{
    const end = i===0 || i===n-1
    const raised = original && !small && i===0 && p.y<samples[Math.floor(n/2)].y
    const dye = original ? p.color : ink
    const weight = original ? .9 : (end ? .54 : .86)
    if(raised) put(left,row-1,mix(skin,dye,.90))
    put(left+i,row,mix(skin,dye,raised ? .31 : weight))
  })
}

function skull({im,rect,frame,small,variant,put}){
  const [x,y,n] = frame.mouth
  const [a,b,w,h] = rect
  const bone = get(edit,1372,777), violet = get(edit,1310,807)
  const dark = mean(trace(im,rect,n).map(p=>p.color))
  // Vertical ridges are too close to be represented individually at 48px.
  // Rank gaps by darkness above the seam and keep a full tooth between gaps.
  const gaps = Array.from({length:n},(_,i)=>{
    const band = Array.from({length:Math.floor(w/n)},(_,k)=>get(im,a+Math.floor(w*i/n)+k,b+Math.floor(h*.24)))
    return {i,score:Math.min(...band.map(c=>c[1]))}
  }).sort((a,b)=>a.score-b.score)
  const keep = []
  for(const {i} of gaps) if(i>0 && i<n-1 && keep.every(k=>Math.abs(i-k)>1)) keep.push(i)
  if(!small && variant==='E') keep.splice(0,keep.length,1,3,5)
  const shade = variant==='F', tilt = variant==='G'
  for(let i=0;i<n;i++){
    const j = y + Number(tilt && i>=n-2)
    const light = shade ? mix(bone,violet,(1-i/n)*.7) : bone
    const level = small ? .65 : .87
    const notch = keep.includes(i)
    put(x+i,j-1,notch ? mix(light,dark,level) : light)
    put(x+i,j,mix(light,dark,notch || i===0 ? .98 : .54))
    put(x+i,j+1,notch ? mix(light,dark,level*.93) : light)
  }
  if(shade){
    for(let i=0;i<(small?3:5);i++)put(x+i,y+2,mix(bone,violet,.95-i*.13))
    if(!small){
      put(30,23,violet)
      put(31,23,mix(violet,bone,.45))
      put(33,30,mix(violet,bone,.4))
    }
  }
}

fs.mkdirSync('out',{recursive:true})
for(const [id,profile] of Object.entries(people)){
  const hero = roster.find(a=>a.id===id)
  for(const name of ['portrait','equipped']){
    const frame = profile[name],small = name==='equipped'
    const base = read('../'+hero.dir+'/'+name+'.png')
    const source = read('../src/'+(small?'m':'p')+hero.sheet+'.png')
    const [sx,sy] = hero.sourceBoxes[Number(small)]
    const [u,v,w,h] = frame.G
    const [l,t,r,b] = frame.box
    for(const variant of ['base','E','F','G']){
      const result = read('../'+hero.dir+'/'+name+'.png')
      const put = (x,y,color)=>{
        assert(x>=l && x<=r && y>=t && y<=b, [id,name,variant,x,y].join(' '))
        const p = pix(result,x,y)
        assert.equal(base.data[p+3],255)
        result.data.set(color,p)
      }
      const im = variant==='G'?source:edit
      const rect = variant==='G'?[sx+u,sy+v,w,h]:profile[variant]
      if(variant!=='base') (id==='skeleton'?skull:human)({im,rect,profile,frame,variant,small,base,put})
      save('out/'+[id,variant,name].join('-')+'.png',result)
    }
  }
}
