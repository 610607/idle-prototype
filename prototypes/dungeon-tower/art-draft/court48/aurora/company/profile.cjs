// Reuse the clean plates and body sockets. The new cut leaves the full
// shoulder exposed, so no part of Lyra's ponytail belongs to the collar.
const rig=structuredClone(require('../expedition/rig.cjs'))
rig[0].face.splice(rig[0].face.indexOf(485),6,486,361,461,410,426,455,400,455)
rig[1].shortPony=true
rig[2].lip=[416,338,471,355]
rig[2].face.splice(rig[2].face.indexOf(507),6,508,337,481,408,464,433,418,430)
module.exports={
  rig,source:'../company/source/master.png',original:[3],steps:16,
  out:'../../out/company/four',review:'../company/review.sha256',
  selection:require('./selection.json'),lipPercentile:.18
}
