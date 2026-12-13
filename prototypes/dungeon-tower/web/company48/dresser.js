function dresser(pack,tones,poses,anchor,compose){
  const cache=new Map()
  function shift(buf,x,y,mask){
    const target=new Uint8Array(9216)
    if(mask)target.fill(255)
    for(let i=0;i<2304;i++){
      const u=i%48+x,v=(i/48|0)+y
      if(u>=0&&u<48&&v>=0&&v<48)target.set(buf.subarray(4*i,4*i+4),4*(u+48*v))
      else if(!mask&&buf[4*i+3])throw Error('layer overflow')
    }
    return target
  }
  return function render(v,opt,trace){
    const batch=pack[v][opt.face].batch
    const key=v+batch
    if(!cache.has(key)){
      const [x,y]=anchor[v][batch]
      const layers=pack[v].map(p=>{
        if(batch===p.batch)return p
        const [u,w]=anchor[v][p.batch]
        const a={...p}
        // Keep the full hair silhouette if the ponytail already reaches the
        // canvas edge. The same delta applies to its fringe, shadows and mask.
        const hair=['back','shade','shadeIndex','front','side','occlusion']
        let dx=x-u,dy=y-w
        for(const k of hair){
          if(k==='occlusion'||!p[k])continue
          for(let j=0;j<2304;j++)if(p[k][4*j+3]){
            dx=Math.max(-(j%48),Math.min(47-j%48,dx))
            dy=Math.max(-(j/48|0),Math.min(46-(j/48|0),dy))
          }
        }
        for(const k of hair)if(p[k])a[k]=shift(p[k],dx,dy,k==='occlusion')
        a.jewel=shift(p.jewel,x-u,y-w,false)
        return a
      })
      cache.set(key,layers)
    }
    return compose(cache.get(key),tones,poses,opt,trace)
  }
}
if(typeof module==='object')module.exports=dresser
