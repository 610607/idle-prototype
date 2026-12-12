// One shared rest pose for mannequin, registration, assembly and clips.
const Standard48=(()=>{
  const parents={root:null,pelvis:'root',chest:'pelvis',neck:'chest',brow:'neck',
    nearShoulder:'chest',farShoulder:'chest',nearHand:'nearShoulder',farHand:'farShoulder',
    rearFoot:'pelvis',leadFoot:'pelvis'}
  const rest={root:[21,46],pelvis:[20,37],chest:[21,30],neck:[21,24],brow:[25,15],
    nearShoulder:[14,30],farShoulder:[26,30],nearHand:[17,35],farHand:[32,33],
    rearFoot:[15,45],leadFoot:[26,45]}
  const mounts={scalp:'brow',features:'brow',crown:'brow',sideburn:'brow',bangs:'brow',ear:'brow',farEar:'brow',pin:'brow',cap:'brow',farLock:'brow',
    backHair:'brow',frontHair:'brow',tail:'pelvis',wing:'chest',cape:'chest',hand:'farHand'}
  return {version:1,size:48,parents,rest,mounts}
})()
if(typeof module==='object')module.exports=Standard48
