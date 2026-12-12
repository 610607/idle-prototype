// Return only enclosed background cells near the contact of jaw and collar.
// Four-connected flood from the surrounding air keeps natural notches open.
function gaps(occupied) {
  const seen=new Set(), queue=[]
  function visit(x,y) {
    if(x<9||x>33||y<19||y>30||occupied(x,y)||seen.has(x+y*48)) return
    seen.add(x+y*48)
    queue.push([x,y])
  }
  for(let x=9;x<=33;x++) {visit(x,19);visit(x,30)}
  for(let y=19;y<=30;y++) {visit(9,y);visit(33,y)}
  for(const [x,y] of queue) {
    visit(x+1,y); visit(x-1,y); visit(x,y+1); visit(x,y-1)
  }
  const holes=[]
  for(let y=23;y<=26;y++) for(let x=13;x<=29;x++)
    if(!occupied(x,y)&&!seen.has(x+y*48)) holes.push([x,y])
  return holes
}
module.exports=gaps
