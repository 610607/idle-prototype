// The browser, PNG export and tests all use this renderer.
function compose(parts,tones,poses,opt,trace){
  const {face,hair,dress,skin,jewel,mode='all',pose='idle'}=opt
  const result=new Uint8ClampedArray(9216)
  const isolated=mode==='head'
  const hairOn=!isolated && hair>=0
  const {head,body,stride=0}=poses[pose]
  function layer(n,slot,at=head,mask){
    const part=parts[n],pixels=part[slot]
    const shade=part[slot+'Index']
    const delta=at[0]+at[1]*48
    for(let i=0;i<2304;i++){
      if(!pixels[i*4+3]||mask?.[i*4+3])continue
      // Hip stays fixed. Hinge the two lower legs in opposite directions.
      const leg=part.doll&&slot==='cloth'&&stride&&i>=36*48
      const swing=leg?stride*(i%48<22?-1:1):0
      const j=i+delta+Math.round(swing*((i/48|0)-36)/5)-(swing>0?48:0)
      if(j<0||j>=2304||i%48+at[0]<0||i%48+at[0]>=48)throw Error('clipped '+slot)
      const idx=shade?.[4*i+3]?shade[4*i]/35:-1
      if(idx>=0 && (skin!==part.tone||slot==='arms'||(slot==='peg'&&part.doll))){
        result.set(tones[skin][idx],4*j)
      }else result.set(pixels.subarray(4*i,4*i+3),4*j)
      result[4*j+3]=255
      if(trace)trace(j,slot,n,i,idx)
    }
  }
  if(hairOn)layer(hair,'back')
  if(mode==='all'){
    layer(dress,'cloth',body)
    layer(dress,'arms',body)
    layer(dress,'peg',body)
  }
  layer(face,'fill',head,hairOn?parts[hair].occlusion:null)
  layer(face,'visage')
  if(hairOn){
    layer(hair,'shade',head,parts[face].safe)
    layer(hair,'front',head,parts[face].safe)
    layer(hair,'side',head,parts[face].safe)
  }
  if(!isolated&&jewel>=0)layer(jewel,'jewel')
  if(parts[0].doll||isolated){
    const border=new Set()
    for(let i=0;i<2304;i++)if(result[i*4+3]){
      for(const j of [i-48,i+48,i-1,i+1]){
        if(j>=0&&j<2304&&Math.abs(i%48-j%48)<2&&!result[4*j+3])border.add(j)
      }
    }
    for(const j of border)result.set([32,15,35,255],4*j)
  }
  return result
}
if(typeof module!=='undefined')module.exports=compose
