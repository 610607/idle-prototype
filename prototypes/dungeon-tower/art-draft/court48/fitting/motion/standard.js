// Coordinates are integer pixel centres. Parent links describe the rig, not
// image warp pivots. A second shoulder constrains the top edge of the cape.
const Standard48=(()=>{
  const parents={root:null,pelvis:'root',chest:'pelvis',neck:'chest',brow:'neck',
    nearShoulder:'chest',farShoulder:'chest',nearElbow:'nearShoulder',farElbow:'farShoulder',
    nearHand:'nearElbow',farHand:'farElbow',rearKnee:'pelvis',leadKnee:'pelvis',
    rearFoot:'rearKnee',leadFoot:'leadKnee'}
  const rest={root:[21,46],pelvis:[20,37],chest:[21,30],neck:[21,24],brow:[25,15],
    nearShoulder:[14,30],farShoulder:[26,30],nearElbow:[12,34],farElbow:[29,35],
    nearHand:[17,36],farHand:[32,33],rearKnee:[16,40],leadKnee:[26,40],
    rearFoot:[16,45],leadFoot:[27,45]}
  const mounts={scalp:'brow',features:'brow',crown:'brow',sideburn:'brow',bangs:'brow',ear:'brow',farEar:'brow',pin:'brow',cap:'brow',farLock:'brow',
    backHair:'brow',frontHair:'brow',tail:'pelvis',wing:'chest',cape:['nearShoulder','farShoulder'],hand:'farHand'}

  // Chest, pelvis, two knees, two soles, near elbow and hand, far elbow,
  // grip offset from the item track, shoulder tilt and trailing cloth.
  const keys={
    rest:    [[21,30],[20,37],[16,40],[26,40],[16,45],[27,45],[12,34],[17,36],[29,35],[0,0],0,0],
    inhale:  [[21,29],[20,36],[17,40],[26,40],[16,45],[27,45],[11,33],[16,34],[29,33],[1,-1],0,1],
    stride:  [[22,30],[21,37],[15,41],[28,39],[13,45],[30,45],[11,33],[ 8,36],[31,33],[2,-2],1,2],
    pass:    [[23,29],[21,36],[24,38],[24,40],[19,41],[23,45],[14,35],[18,37],[30,34],[1,0],0,3],
    reach:   [[22,30],[21,37],[28,39],[15,41],[30,45],[13,45],[18,34],[24,31],[27,35],[-2,1],-1,2],
    cross:   [[23,29],[21,36],[24,40],[24,38],[23,45],[19,41],[15,35],[20,36],[28,35],[0,1],0,3],
    gather:  [[18,33],[18,39],[16,40],[25,40],[14,45],[28,45],[12,37],[18,32],[28,36],[0,-2],1,-1],
    strike:  [[25,31],[22,38],[16,41],[31,39],[12,45],[33,45],[14,34],[ 9,32],[30,32],[1,0],-1,3],
    recover: [[24,32],[22,38],[17,41],[30,39],[13,45],[31,45],[15,36],[11,38],[29,35],[0,1],0,2],
    recoil:  [[17,32],[19,38],[15,40],[26,40],[13,45],[30,43],[ 9,33],[ 6,29],[26,36],[-1,1],-2,-1],
    buckle:  [[18,35],[19,41],[14,43],[27,41],[12,45],[29,45],[ 9,37],[ 7,42],[27,38],[0,0],-1,1],
    // Reclining contacts are authored in screen space, including the grip.
    fallen:  [[30,38],[37,39],[40,42],[38,31],[45,42],[44,35],[28,43],[22,43],[32,33],[34,38],0,0],
    crouch:  [[21,33],[20,39],[13,40],[28,40],[14,45],[29,45],[11,37],[17,37],[30,36],[0,2],0,-1],
    cheer:   [[21,29],[20,35],[16,38],[27,37],[13,41],[29,40],[ 9,29],[ 5,23],[33,28],[2,-5],-1,3]
  }
  // Timed samples reuse the original event clocks. An array blends two
  // authored keys, with an optional vertical dip at foot contact.
  const sequence={
    idle:['rest',['rest','inhale',.45],'inhale','inhale',['inhale','rest',.45],'rest'],
    walk:['stride',['stride','pass',.5,1],'pass',['pass','reach',.5],'reach',['reach','cross',.5,1],'cross',['cross','stride',.5]],
    attack:['rest',['rest','gather',.5],'gather',['gather','strike',.5],'strike','recover',['recover','rest',.5],'rest'],
    hurt:[['rest','recoil',.65],'recoil',['recoil','rest',.24],['recoil','rest',.72]],
    down:['recoil','buckle','fallen','fallen'],
    cheer:['rest','crouch',['crouch','cheer',.75],'cheer','cheer',['cheer','rest',.55],'rest']
  }
  function sample(entry){
    if(typeof entry==='string')return keys[entry]
    const [a,b,t,drop=0]=entry
    const mix=(v,w)=>Math.round(v+(w-v)*t)
    return keys[a].map((v,i)=>Array.isArray(v)?
      [mix(v[0],keys[b][i][0]),mix(v[1],keys[b][i][1])+([0,1,6,7,8].includes(i)?drop:0)]:
      mix(v,keys[b][i]))
  }
  const frames=Object.fromEntries(Object.entries(sequence).map(([c,list])=>[c,list.map(sample)]))
  return {version:2,size:48,parents,rest,mounts,keys,frames}
})()
if(typeof module==='object')module.exports=Standard48
