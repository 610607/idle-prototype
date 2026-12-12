// From court48. Layout is shared across batches. Cells only declare type and identity.
const fs = require('node:fs')
const assert = require('node:assert/strict')
const {png, read, save, boxes, sample, pix} = require('../sample.cjs')
const {reduce} = require('../palette.cjs')
const batches = require('./batches.json')
const out = 'out/fitting'
fs.mkdirSync(out, {recursive:true})
const neckX = 22, collarY = 24, feetY = 46
const heads = [], bodies = []
const solid = (p,x,y) => p.data[pix(p,x,y)+3] === 255

function place(src, rect, type) {
  const head = type === 'head'
  const h = head ? 24 : feetY - collarY
  const w = Math.round(rect[2] * h / rect[3])
  assert(w >= 16 && w <= 38, 'Unexpected proportions or key colour')
  const tile = sample(src, rect, w, h, {canvas:png(w,h),focus:head ? 0.225 : 0.29,contrast:1.125})
  reduce([tile], 48)
  // Head template measures to the neck behind the chin. On an outfit
  // the centre of the topmost occupied run gives the collar position.
  const top = Array.from({length:w}, (_,x)=>x).filter(x=>solid(tile,x,0))
  assert(top.length, 'Empty top edge')
  const anchor = head ? Math.round(w*0.60) : Math.round((top[0]+top.at(-1))/2)
  const x = neckX-anchor, y = head ? 2 : collarY
  assert(x>0 && x+w<48, 'Layer overflows its cell')
  const layer = png()
  for(let j=0; j<h; j++) {
    tile.data.copy(layer.data, pix(layer,x,y+j), j*w*4, (j+1)*w*4)
  }
  return layer
}

for(const {file,rows,cols,cells} of batches) {
  const src = read('fitting/src/'+file+'.png')
  assert.equal(cells.length, rows*cols)
  boxes(src,rows,cols).forEach((rect,i)=>{
    const [type,id,name] = cells[i]
    assert(type==='head'||type==='body')
    assert(![...heads,...bodies].some(p=>p.id===id))
    const layer = place(src,rect,type)
    save(out+'/'+id+'.png',layer)
    const list = type==='head' ? heads : bodies
    list.push({id,name,layer})
  })
}

// One shared neck insert. Only the first two rows of the outfit may
// be occluded. Keep the complete garment and the face as separate files.
const neck = png()
const rows = [
  [0x24142aff,0xa54f52ff,0xd37862ff,0xd37862ff,0xd37862ff,0x24142aff],
  [0x24142aff,0x7e3947ff,0xb35651ff,0xd37862ff,0xd37862ff,0x24142aff]
]
rows.forEach((row,j)=>row.forEach((color,i)=>{
  neck.data.writeUInt32BE(color,pix(neck,neckX-4+i,collarY+j))
}))
save(out+'/neck.png',neck)

function join(head,body) {
  const pair = png()
  body.data.copy(pair.data)
  let chin = 0, collar = 0
  for(let y=0;y<48;y++) for(let x=0;x<48;x++) {
    const k = pix(pair,x,y)
    if(solid(neck,x,y)) {
      if(y===collarY && solid(head,x,y-1)) chin++
      if(y===collarY+1 && solid(body,x,y+1)) collar++
      neck.data.copy(pair.data,k,k,k+4)
    }
    if(solid(head,x,y)) head.data.copy(pair.data,k,k,k+4)
  }
  assert(chin>=3 && collar>=4, 'Disconnected neck')
  const chest = pix(pair,0,collarY+2)
  assert(pair.data.subarray(chest).equals(body.data.subarray(chest)), 'Chest changed')
  return pair
}

const atlas = png(48*bodies.length,48*(heads.length+1))
for(const [i,body] of bodies.entries()) {
  for(const [j,head] of [null,...heads].entries()) {
    const p = head ? join(head.layer,body.layer) : body.layer
    for(let row=0;row<48;row++) {
      p.data.copy(atlas.data,pix(atlas,i*48,j*48+row),row*192,(row+1)*192)
    }
  }
}
save(out+'/fitting.png',atlas)
console.log(heads.length+' heads × '+bodies.length+' outfits, collar overlap and chest checked')
