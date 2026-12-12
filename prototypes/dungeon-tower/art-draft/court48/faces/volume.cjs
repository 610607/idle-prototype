// Keep the first-volume baselines intact. Recompose the foreground and
// equipment from the corrected body so a bow cannot restore the old mouth.
const fs=require('node:fs')
const assert=require('node:assert/strict')
const {PNG}=require('pngjs')
const {read,save}=require('../sample.cjs')
const selected=require('./selected.cjs')
const {restore}=require('./resample.cjs')
const sheets={},originals={}
for(const key of ['body','front','equipped','portrait','icon','held'])sheets[key]=read('out/'+key+'.png')
for(const hero of require('../out/manifest.json')){
  const {id,dir,sheet,sourceBoxes,rect}=hero
  const load=key=>read(dir+'/'+key+'.png')
  const body=load('body'),portrait=load('portrait')
  for(const [i,tile] of [portrait,body].entries()){
    const ref=selected(id,!!i)
    if(ref){
      if(id==='skeleton'&&i){
        const equipped=load('equipped')
        for(let k=0;k<body.data.length;k+=4){
          if(ref.data.readUInt32BE(k)===equipped.data.readUInt32BE(k))continue
          assert.equal(body.data.readUInt32BE(k),equipped.data.readUInt32BE(k))
          body.data.writeUInt32BE(ref.data.readUInt32BE(k),k)
        }
      }else tile.data.set(ref.data)
    }else{
      const name='pm'[i]+sheet
      originals[name]??=read('src/'+name+'.png')
      restore(id,!!i,tile,[originals[name],sourceBoxes[i]])
    }
  }
  const front=load('front'),held=load('held'),equipped=load('equipped')
  for(let k=0;k<body.data.length;k+=4){
    if(front.data[k+3])front.data.writeUInt32BE(body.data.readUInt32BE(k),k)
    const layer=front.data[k+3]?front:held.data[k+3]?held:body
    equipped.data.writeUInt32BE(layer.data.readUInt32BE(k),k)
  }
  const output='out/g/'+dir.slice(4)
  fs.mkdirSync(output,{recursive:true})
  for(const [key,img] of Object.entries({body,portrait,front,equipped,held,icon:load('icon')})){
    PNG.bitblt(img,sheets[key],0,0,48,48,rect[0],rect[1])
    save(output+'/'+key+'.png',img)
  }
}
for(const [key,img] of Object.entries(sheets))save('out/g/'+key+'.png',img)
