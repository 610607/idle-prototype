const fs=require('fs'),assert=require('node:assert/strict'),{PNG}=require('pngjs')
const {read,png}=require('./sample.cjs'),cast=require('./out/manifest.json')
const requests=require('./prompts/v1/requests.json')
const keys=['body','front','held','equipped','portrait','icon']
const sheets=Object.fromEntries(keys.map(k=>[k,read('out/'+k+'.png')]))
// Compare uncompressed pixels so PNG encoder changes cannot invalidate the baseline.
const sha256=data=>require('node:crypto').createHash('sha256').update(data).digest('hex')
const rgba=require('./prompts/v1/rgba.json')
for(const key of keys)assert.equal(sha256(sheets[key].data),rgba[key],key+' baseline RGBA changed')
const manifestHash=fs.readFileSync('checksums.sha256','utf8').split('\n').find(row=>row.endsWith('  out/manifest.json')).split(' ')[0]
assert.equal(sha256(fs.readFileSync('out/manifest.json')),manifestHash,'character manifest changed')
assert.equal(new Set(cast.map(x=>x.id)).size,48)
const hashes={}
for(let c of cast){
 const layers={}
 for(let key of keys){
  let tile=png(),single=read(c.dir+'/'+key+'.png')
  PNG.bitblt(sheets[key],tile,...c.rect,0,0)
  assert.equal(single.width,48);assert.equal(single.height,48)
  assert.deepEqual(single.data,tile.data)
  layers[key]=tile.data
  assert(tile.data.every((v,i)=>i%4!==3||v===0||v===255))
  if(['portrait','body','equipped','icon'].includes(key)){
   let hash=require('crypto').createHash('sha256').update(tile.data).digest('hex')
   assert(!hashes[hash]);hashes[hash]=key+'-'+c.id
  }
 }
 const {body,front,held,equipped}=layers
 let foot=0,contact=0
 for(let j=0;j<48;j++)for(let i=0;i<48;i++){
  const k=4*(j*48+i)
  const layer=front[k+3]?front:held[k+3]?held:body
  assert.equal(layer.readUInt32BE(k),equipped.readUInt32BE(k))
  if(j<25&&i<33&&body[k+3])assert.equal(body.readUInt32BE(k),equipped.readUInt32BE(k))
  if(j>45)assert(!equipped[k+3])
  if(j===45&&body[k+3])foot++
  if(body[k+3]&&held[k+3]&&Math.hypot(i-c.hand[0],j-c.hand[1])<5)contact++
 }
 assert(foot&&contact,c.name+' no contact')
}
console.log('48 complete character sets, sheets, contact, overlap and 192 unique primary tiles verified')
if(process.argv.includes('--assets'))process.exit(0)
const {chromium}=require('playwright')
;(async()=>{
const b=await chromium.launch({executablePath:process.env.CHROME||'/usr/bin/chromium',args:['--no-sandbox']})
try{
 for(let width of [390,1200]){
  const p=await b.newPage({viewport:{width,height:width===390?844:970},isMobile:width===390,hasTouch:width===390})
  let errors=[]
  p.on('pageerror',e=>errors.push(e.message))
  await p.setContent(fs.readFileSync('index.html','utf8'))
  await p.waitForSelector('#grid button')
  assert.equal(await p.locator('#grid button').count(),48)
  await p.click('[data-id="slime"]')
  await p.mouse.move(1,1)
  await p.screenshot({path:'out/'+(width===390?'phone':'desktop')+'.png',fullPage:true})
  assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth),width)
  for(let [i,n] of [48,8,7,22,9,2].entries()){
   await p.locator('#cats button').nth(i).click()
   assert.equal(await p.locator('#grid button').count(),n)
  }
  await p.locator('#cats button').first().click()
  await p.fill('#search','鼠王')
  await p.click('[data-id="ratking"]')
  await p.click('#off')
  assert.equal(await p.inputValue('#layer'),'body')
  await p.click('#off')
  async function download(id){
   const [file]=await Promise.all([p.waitForEvent('download'),p.click('#'+id)])
   return fs.readFileSync(await file.path())
  }
  for(let k of keys){
   await p.selectOption('#layer',k)
   assert.deepEqual(PNG.sync.read(await download('save')).data,read('out/g/boss-ratking/'+k+'.png').data)
  }
  for(let [i,k] of ['p1','m1','g1'].entries()){
   await p.locator('#tabs button').nth(i).click()
   assert.equal((await download('txt')).toString(),requests[k].prompt)
  }
  await p.fill('#search','')
  const result=await p.evaluate(()=>{
    for(let c of data){
     document.querySelector('[data-id="'+c.id+'"]').click()
     for(let i=0;i<3;i++){
      $('tabs').children[i].click()
      let k='pmg'[i]+c.sheet
      if($('prompt').value!==requests[k].prompt)return false
      if(!one[c.id][k].prompt.includes(i===2?c.item:c.appearance))return false
     }
    }
    return true
  })
  assert(result);assert.deepEqual(errors,[])
  console.log('Verified gallery, downloads and all prompt links at',width)
  await p.close()
 }
 const p=await b.newPage()
 await p.setContent(fs.readFileSync('index.html','utf8'))
 await p.waitForSelector('#grid button')
 for(let n of [16,48]){
 const url=await p.evaluate(n=>{
 const a=document.createElement('canvas');a.width=1344;a.height=110+n/4*156
 const g=a.getContext('2d');g.imageSmoothingEnabled=false
 const box=(x,y,w,h,c)=>{g.fillStyle=c;g.fillRect(x,y,w,h)}
 const text=(s,x,y,b,col='#fff2cd',t=500)=>{g.fillStyle=col;g.font=t+' '+b+'px "Noto Sans CJK SC",sans-serif';g.fillText(s,x,y)}
 box(0,0,a.width,a.height,'#11101f')
 text('月蚀王庭',26,46,26,'#ffdc92',700);text(n===16?'第一组    /    部下、层主与宝箱娘':'全员图鉴    /    48 组角色与装备',166,45,19,'#e5defb',600)
 text('48 × 48      ·      头像     /     持装模型     /     装备',924,45,16,'#c4b5d8')
 for(let [i,c] of data.slice(0,n).entries()){
   const x=20+i%4*329,y=77+Math.floor(i/4)*156
   const color={mob:'#93cfe9',boss:'#f1bb74',item_leg:'#b7e4ca',kind:'#dfabed',extra:'#ddada0'}[c.group]
   box(x,y,317,144,'#242038')
   box(x,y+105,317,39,'#1c192c')
   box(x,y+105,3,39,color)
   text(String(i+1).padStart(2,'0'),x+13,y+131,14,color)
   text(c.name,x+46,y+131,16,'#efeafc',650)
   text(c.gear,x+224,y+131,15,color)
   for(let [j,k] of ['portrait','equipped','icon'].entries())g.drawImage(sprite(k,c),x+6+j*104,y+5,96,96)
 }
 return a.toDataURL().split(',')[1]
 },n)
 fs.writeFileSync('out/roster'+n+'.png',Buffer.from(url,'base64'))
 }
}finally{await b.close()}
})()
