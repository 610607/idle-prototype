// Read the same sprite layers and masks as the standalone company viewer.
// A new buffer per portrait keeps temporary hats out of the cached layers.
function companyPortraits(sheet,catalog,dresser,compose){
  const {cast,batches,files,poses,anchor,tones}=catalog
  const row=48*cast.length*4
  if(sheet.length!==row*48*files.bust.rows.length)throw Error('Wrong portrait atlas dimensions')
  const bust=cast.map(({tone},f)=>{
    const part={tone,batch:batches[f],doll:false}
    files.bust.rows.forEach((key,y)=>{
      const layer=part[key]=new Uint8ClampedArray(9216)
      for(let i=0;i<48;i++){
        const start=(48*y+i)*row+192*f
        layer.set(sheet.subarray(start,start+192),192*i)
      }
    })
    return part
  })
  const draw=dresser({bust},tones,poses,anchor,compose)
  return (head,dress)=>{
    const face=Math.floor(head/cast.length)
    return draw('bust',{face,dress,hair:head%cast.length,skin:cast[face].tone,jewel:cast[face].earring?face:-1})
  }
}
if(typeof module==='object')module.exports=companyPortraits
