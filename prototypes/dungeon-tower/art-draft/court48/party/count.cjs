// Count only manual wardrobe choices. Role flags and animation frames are fixed.
const { read } = require('../sample.cjs')
const people = require('./people.json')
const rig = require('../../../web/party48.js')(people,read('../../web/party48.png').data,read('../../web/faces48.png').data)
const hash = bytes => require('node:crypto').createHash('sha256').update(bytes).digest('hex')
const kinds = people.map(r=>r[0])
const portraits=new Set(), models=new Set(), pairs=new Set()
let attempts=0
for(const [kind,,,,names] of people)for(let id=0;id<names.length;id++){
  const base=rig.identity({kind,id})
  for(const outfit of ['own',...kinds])for(const cape of ['none','court','moon','sun','pine','dusk'])for(const gear of ['none',...kinds]){
    const look={...base,outfit,cape,gear}
    const portrait=hash(rig.portrait(look))
    const model=hash(rig.render(look,'idle',0).pixels)
    portraits.add(portrait)
    models.add(model)
    pairs.add(portrait+model)
    attempts++
  }
}
console.log({attempts,portraits:portraits.size,models:models.size,pairs:pairs.size})
