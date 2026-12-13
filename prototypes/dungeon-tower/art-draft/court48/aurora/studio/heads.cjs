// Split the ImageGen head-only plate on its own grid. Keep the registration
// and every foreground RGB value. Never close gaps by painting extra pixels.
const fs=require('node:fs')
const assert=require('node:assert/strict')
const {PNG}=require('pngjs')
function inspect(alpha,w,h) {
  const group=new Uint8Array(w*h)
  let count=0
  const bounds=[w,h,0,0]
  for(let i=0;i<w*h;i++)if(alpha(i)){
    group[i]=1
    count++
    const x=i%w,y=i/w|0
    bounds[0]=Math.min(bounds[0],x)
    bounds[1]=Math.min(bounds[1],y)
    bounds[2]=Math.max(bounds[2],x)
    bounds[3]=Math.max(bounds[3],y)
  }
  assert(count>0&&bounds[0]>0&&bounds[1]>0&&bounds[2]<w-1&&bounds[3]<h-1,'empty or clipped head')
  const q=new Int32Array(w*h)
  function flood(first){
    const target=group[first]
    group[first]=2
    q[0]=first
    let end=1
    for(let i=0;i<end;i++){
      const j=q[i]
      for(const k of [j-w,j+w,j-1,j+1]){
        if(group[k]!==target||Math.abs(j%w-k%w)>1)continue
        group[k]=2
        q[end++]=k
      }
    }
    return end
  }
  assert.equal(flood(group.indexOf(1)),count,'disconnected head')
  assert.equal(flood(0),w*h-count,'hole in head')
  return {count,bounds}
}
function split(){
  const {imgs,key,out}=require('./scan.cjs')
  const {people}=require('./rig.cjs')
  fs.mkdirSync(out+'/hd',{recursive:true})
  return people.map(({id},n)=>{
    const head=new PNG({width:887,height:887})
    for(let j=0;j<887*887;j++){
      const c=key(imgs[2],j%887,j/887|0,n*887)
      if(c)head.data.set(c.slice(0,4),j*4)
    }
    const result=inspect(j=>head.data[j*4+3],887,887)
    fs.writeFileSync(out+'/hd/'+id+'-head.png',PNG.sync.write(head))
    return {id,...result}
  })
}
module.exports={inspect,split}
if(require.main===module)console.log(split())
