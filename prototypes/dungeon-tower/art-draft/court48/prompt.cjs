const fs=require('node:fs'),assert=require('node:assert/strict'),crypto=require('node:crypto')
const hash=x=>crypto.createHash('sha256').update(x).digest('hex')
const reference=require('./prompts/v1/requests.json')
const base=require('./src/cast.json'),templates=require('./prompts/templates.json')
const [mode='check',file,from]=process.argv.slice(2)
const cast=file?JSON.parse(fs.readFileSync(file,'utf8')):base
const requests={}
function fill(list,key){
 return Array.from({length:4},(_,row)=>'Row '+(row+1)+': '+list.slice(row*4,row*4+4).map((o,i)=>{
  const d=o[key].trim()
  assert(d)
  return (row*4+i+1)+'. '+d+(d.endsWith('.')?'':'.')
 }).join(' ')).join('\n')
}
const locks={}
for(let n=1;n<=3;n++){
 const group=cast.filter(c=>c.sheet===n).sort((a,b)=>a.slot-b.slot)
 assert.deepEqual(group.map(g=>g.slot),Array.from({length:16},(_,i)=>i+1))
 const p=(n===1?templates.portraitFirst:templates.portrait)+fill(group,'appearance')
 const m=n===1?templates.bodyFirst:templates.body
 const g=templates.gear+fill(group,'item')
 for(let [code,prompt,inputs] of [['p',p,n===1?['reference']:['p1']],['m',m,n===1?['p1']:['p'+n,'m1']],['g',g,['p'+n]]]){
  const k=code+n,refs=inputs.map(x=>'src/'+x+'.png'),output='src/'+k+'.png'
  const req=requests[k]={tool:'image_gen.imagegen',transparent_background:false,referenced_image_paths:refs,output,prompt}
  if(mode==='check'){
   assert.deepEqual(req,reference[k],k+' text or reference order changed')
   locks[k]={prompt:hash(prompt),refs:refs.map(src=>hash(fs.readFileSync(src))),result:hash(fs.readFileSync(output))}
   assert.equal(fs.readFileSync('prompts/v1/'+k+'.txt','utf8'),prompt)
  }
 }
}
if(mode==='check'){
 assert.deepEqual(locks,require('./prompts/v1/sha256.json'))
 console.log('Verified 9 exact prompts, 9 outputs and all ordered references')
}else if(mode==='render'){
 console.log(JSON.stringify(requests,null,2))
}else if(mode==='one'){
 const c=cast.find(c=>c.id===from)
 assert(c,'Pass cast file followed by character id')
 const batch=cast.filter(x=>x.sheet===c.sheet).sort((a,b)=>a.slot-b.slot)
 const slot=c.slot-1
 const result={}
 for(const [type,key] of [['p','appearance'],['m','appearance'],['g','item']]){
  const id=type+c.sheet
  const spec=requests[id]
  const subject=type==='m'?'the same character as in the portrait, shown as a full-body chibi sprite':type==='p'?'a bust portrait':'an inventory icon'
  result[id]={prompt:'Generate one single square illustration of '+subject+'. This is a single tile, no grid, no border. Match the reference style, silhouette scale, lighting, viewpoint and margins. Use uniform #70ff00 background. Confident dark outlines and crisp anime pixel clusters. '+(type==='g'?'Only the item, straight upright. ':type==='m'?'Show both feet, left fist down and right fist forward at belt level. No held item. Facing right. ':'Right-facing 3/4 view, head and shoulders, leave a clear margin. ')+c[key],reference:type==='m'?'new portrait + src/'+id+'.png':'src/'+id+'.png',cell:[1+Math.floor(slot/4),1+slot%4]}
 }
 console.log(JSON.stringify(result,null,2))
}else throw Error('Use check, render or one')
