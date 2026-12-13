const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const compose=require('../studio/assemble.cjs')
const out=path.resolve(__dirname,'../../out/company')
const read=(dir,file)=>PNG.sync.read(fs.readFileSync(path.join(dir,file))).data
const source=d=>path.resolve(out,d)
const batches=[source('../expedition'),source('../studio')]
const manifests=batches.map(dir=>JSON.parse(fs.readFileSync(dir+'/manifest.json')))
const {poses,tones}=manifests[0]
assert.deepEqual(tones,manifests[1].tones)
assert.deepEqual(poses,manifests[1].poses)
const cast=[...manifests[0].cast,
 {id:'mira',name:'弥拉',job:'制图师',hair:'月牙短发',dress:'星纹斗篷',tone:0},
 {id:'suri',name:'苏梨',job:'寻宝家',hair:'头巾卷发',dress:'寻宝短衣',tone:2,earring:true}]
const views=['bust','doll']
const base=face=>({face,hair:face,dress:face,skin:cast[face].tone,jewel:cast[face].earring?5:-1,pose:'idle',mode:'all'})
const pack={},references={}
for(const view of views){
  references[view]=[]
  pack[view]=manifests.flatMap((manifest,batch)=>manifest.views[view].map(info=>{
    const who=cast.find(p=>p.id===info.id)
    const part={tone:who.tone,doll:view==='doll',batch}
    for(const key of ['back','front','shade','side','occlusion','fill','visage','safe','cloth','arms','jewel','peg']){
      for(const slot of [key,key+'Index']){
        const file=info.files[slot]
        if(!file&&slot!==key)continue
        part[slot]=file?read(batches[batch],file):Buffer.alloc(9216)
      }
    }
    const readRef=post=>read(batches[batch],view+'/'+who.id+post+'.png')
    references[view].push({id:info.id,full:readRef(''),head:readRef('-head'),hits:info.hits})
    return part
  }))
}
// Positions of the shared eye line in the two registrations. Apply a single
// integer translation to all hair layers and their masks, never to the face.
const collarEdits=pack.bust.map(require("./seams.cjs").assignCollar)
const anchor={bust:[[28,22],[27,23]],doll:[[26,16],[26,16]]}
const dresser=require('./dresser.js')
const render=dresser(pack,tones,poses,anchor,compose)
function grid(name,cells,cols,scale=1,bg){
  const width=48*scale*cols,height=48*scale*Math.ceil(cells.length/cols)
  const data=Buffer.alloc(width*height*4)
  if(bg)data.fill(Buffer.from(bg,'hex'))
  for(const [i,img] of cells.entries())for(let j=0;j<2304;j++){
    if(!img[4*j+3])continue
    const x=(i%cols*48+j%48)*scale,y=((i/cols|0)*48+(j/48|0))*scale
    for(let dy=0;dy<scale;dy++)for(let dx=0;dx<scale;dx++)
      data.set(img.subarray(4*j,4*j+4),4*(x+dx+width*(y+dy)))
  }
  fs.writeFileSync(out+'/'+name+'.png',PNG.sync.write({width,height,data}))
}
const ids=cast.map((_,i)=>i)
function publish(){
  const frames=['idle','left','idle','right','rise','nod']
  const files={}
  for(const v of views){
    const all=ids.map(i=>render(v,base(i)))
    grid(v,all,6)
    grid(v+'-heads',ids.map(i=>render(v,{...base(i),mode:'head'})),6)
    grid(v+'-swap',ids.flatMap(face=>ids.map(hair=>render(v,{...base(face),hair,dress:(hair+2)%6,jewel:-1}))),6,3,'393650ff')
    for(const i of ids){
      const name=cast[i].id
      grid(name+'-'+v,[all[i]],1)
      grid(name+'-'+v+'-head',[render(v,{...base(i),mode:'head'})],1)
    }
    files[v]={}
    const keys=[...new Set(pack[v].flatMap(p=>Object.keys(p).filter(k=>Buffer.isBuffer(p[k])&&(!k.endsWith('Index')||p[k].some(Boolean)))))]
    grid(v+'-parts',keys.flatMap(k=>pack[v].map(p=>p[k]||Buffer.alloc(9216))),6)
    files[v]={atlas:v+'-parts.png',rows:keys}
  }
  grid('actions',ids.flatMap(i=>frames.map(pose=>render('doll',{...base(i),pose}))),frames.length)
  fs.writeFileSync(out+'/catalog.json',JSON.stringify({cast,poses,tones,anchor,files,frames,collarEdits,size:48,batches:pack.bust.map(p=>p.batch)},null,2))
}
module.exports={pack,cast,views,base,render,poses,tones,anchor,references,dresser,out,grid,ids,publish,compose}
if(require.main===module)publish()
