// Isolated ink touching a solid row of cloth below is a collar edge. Give it
// to the outfit so that swapping the hair cannot leave flecks in mid-air.
function components(occupied){
  const todo=new Set()
  for(let i=0;i<2304;i++)if(occupied(i))todo.add(i)
  const pieces=[]
  while(todo.size){
    const group=[todo.values().next().value]
    todo.delete(group[0])
    for(const i of group)for(const d of [-49,-48,-47,-1,1,47,48,49]){
      if(Math.abs(i%48-(i+d)%48)<=1&&todo.delete(i+d))group.push(i+d)
    }
    pieces.push(group)
  }
  return pieces.sort((a,b)=>b.length-a.length)
}
function assignCollar(part){
  const slots=['side','front','shade','back']
  const clumps=components(i=>slots.some(k=>part[k][i*4+3]))
  const moved=[]
  for(const g of clumps.slice(1)){
    if(g.length>3||!g.every(i=>[47,48,49].every(d=>part.cloth[4*(i+d)+3])))continue
    for(const i of g){
      const first=slots.find(k=>part[k][4*i+3])
      part[first].copy(part.cloth,4*i,4*i,4*i+4)
      for(const key of [...slots,'shadeIndex','peg','pegIndex'])part[key]?.fill(0,4*i,4*i+4)
      part.occlusion.fill(255,4*i,4*i+4)
      moved.push(i)
    }
  }
  return moved
}
module.exports={components,assignCollar}
