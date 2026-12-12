// Compare thin-line sampling on one character. Never write to the game atlas.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const { read, pix, save } = require('../sample.cjs')
process.chdir(__dirname)
const hero = require('../out/manifest.json').find(c => c.group === 'kind' && c.id === 'novice')
const study = read('src/lip.png')
const rgb = (im, x, y) => Array.from(im.data.subarray(pix(im,x,y), pix(im,x,y)+3))
const mean = rows => rows[0].map((_, i) => Math.round(rows.reduce((s, r) => s+r[i], 0)/rows.length))
const blend = (a, b, t) => a.map((v, i) => Math.round(v*(1-t) + b[i]*t))

// Select the darkest sample in each source column. A regular area average
// lets the cheek erase the thin seam. These source windows only fit slot 6.
function seam(sheet, [x,y,w,h]) {
  const line = []
  for (let i=x; i<x+w; i++) {
    let best
    for (let j=y; j<y+h; j++) {
      const color = rgb(sheet,i,j)
      if (color[1]<150 && (!best || color[1]<best.color[1])) best = {i,j,color}
    }
    if (best) line.push(best)
  }
  assert(line.length >= w*.6 && line.every((p,k) => p.i === line[0].i+k))
  return line
}

function variants(name, window, bounds) {
  const body = name === 'equipped'
  const base = '../'+hero.dir+'/'+name+'.png'
  const original = read(base)
  const sheet = read('../src/'+(body?'m':'p')+hero.sheet+'.png')
  const line = seam(sheet,window)
  // Map the original mouth to the frame using the same fit as build.cjs/still.
  const [left,top,w,h] = hero.sourceBoxes[body?1:0]
  const scale = (body?43:47)/Math.max(w,h)
  const W = Math.round(w*scale), H = Math.round(h*scale)
  const dx = body ? Math.max(1,20-Math.round(W/2)) : Math.round((48-W)/2)
  const dy = body ? 46-H : Math.floor((48-H)/2)
  const middle = line[Math.floor(line.length/2)]
  const x = dx + (middle.i+.5-left)*W/w
  const y = dy + Math.floor((middle.j+.5-top)*H/h)
  const corner = mean(line.slice(0,5).map(p => p.color))
  const lip = mean(line.slice(5,-4).map(p => p.color))
  const skin = rgb(original,Math.floor(x),y)
  const start = n => Math.round(x-n/2)
  const rise = Math.round((middle.j-line[0].j)*H/h)
  const short = [[start(2),y,blend(skin,corner,.78)], [start(2)+1,y,blend(skin,lip,.78)]]
  const options = {
    original: [],
    A: [[start(1),y,blend(skin,corner,.64)]],
    B: short,
    C: [[start(3),y-rise,blend(skin,corner,.81)], [start(3)+1,y,lip],
        [start(3)+2,y,blend(skin,lip,.7)]],
    // Only sample the two accent colors from the edited reference.
    D: [...short, [start(2)+1,y+1,rgb(study,898,702)],
        [start(2),y+1,blend(skin,rgb(study,902,720),.78)]]
  }
  for (const [key,changes] of Object.entries(options)) {
    const im = read(base)
    for (const [i,j,color] of changes) {
      assert(rgb(im,i,j)[1]>=200 && im.data[pix(im,i,j)+3]===255)
      im.data.set(color,pix(im,i,j))
    }
    let count = 0
    const [x0,y0,x1,y1] = bounds
    for (let j=0;j<48;j++) for (let i=0;i<48;i++) {
      const k = pix(im,i,j)
      assert.equal(im.data[k+3],original.data[k+3])
      if (im.data.readUInt32BE(k) === original.data.readUInt32BE(k)) continue
      assert(i>=x0 && i<=x1 && j>=y0 && j<=y1)
      count++
    }
    assert.equal(count,changes.length)
    console.log(name,key,changes.map(([i,j,c])=>[i,j,Buffer.from(c).toString('hex')]))
    save('out/'+key+'-'+name+'.png',im)
  }
}

fs.mkdirSync('out',{recursive:true})
variants('portrait', [516,475,30,14], [32,25,35,27])
variants('equipped', [502,456,24,11], [25,21,27,23])
