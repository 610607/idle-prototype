// Offline reference only. The runtime and standard exports use the original portrait.
module.exports = function experimentalFaces(rig) {
  const ink=0xff241023, gold=0xff50c9ff, white=0xffeaffff;
  // Native 48 px positions, calibrated against p3/p4 before downsampling.
  // For each eye: iris x/y, top row, then inclusive left/right pairs, one per row.
  // The spans follow the eyelash and exclude the fringe, bridge and eyepatch.
  // Lip marks the left corner. Cheek anchors sweat and highlights. Far eyes
  // that remain visible use a separate two-row strip [left, top, width].
  const landmarks = [
    // First set, including the helmet, scarf and moustache.
    {eye:[32,19,17,[28,34,28,33,29,33,30,33]], lip:[32,26], cheek:[29,21]},
    {eye:[35,21,18,[31,34,31,37,32,37,33,36,34,36]], lip:[36,27], cheek:[32,23]},
    {eye:[33,20,17,[29,33,29,35,30,35,31,35,32,34]], lip:[35,27], cheek:[31,23], far:[39,22,2]},
    {eye:[31,20,19,[27,33,28,33,29,32,30,32]], cheek:[28,23]},
    {eye:[32,21,19,[28,34,28,33,29,33,31,33]], lip:[32,27], cheek:[28,22], rim:[[31,19],[30,20],[30,21]]},
    {eye:[31,21,19,[26,32,27,32,28,32,29,32]], lip:[32,28], cheek:[27,23], far:[36,22,3]},
    {visor:true},
    {eye:[29,19,18,[26,30,26,30,27,30]], cheek:[24,19], moustache:true},
    {eye:[32,20,18,[28,34,28,34,29,34,30,34]], lip:[35,26], cheek:[29,22], far:[38,21,2]},
    // Second set.
    {eye:[33,21,19,[28,33,29,35,29,35,30,34]], lip:[35,28], cheek:[30,23], far:[39,22,2]},
    {eye:[32,20,18,[27,33,27,33,28,33,29,33]], lip:[33,27], cheek:[28,22], far:[37,21,2]},
    {eye:[34,18,16,[29,34,29,35,30,35,31,35]], lip:[33,25], cheek:[29,20], grin:true},
    {eye:[31,21,19,[26,31,27,33,28,33,29,33]], lip:[33,28], cheek:[27,23]},
    {eye:[33,22,20,[28,33,28,34,29,34,30,34]], lip:[34,28], cheek:[29,24]},
    {eye:[32,21,19,[27,33,28,34,29,34,30,34]], lip:[34,28], cheek:[28,23], far:[38,22,3]},
    {eye:[35,20,18,[30,35,30,36,31,36,32,36]], lip:[36,26], cheek:[31,22]},
    {eye:[30,19,17,[26,31,27,32,28,32,29,30]], lip:[33,26], cheek:[27,21], rim:[[31,18],[31,19]]},
    {eye:[32,17,16,[28,35,29,34,30,34,31,34]], lip:[34,24], cheek:[28,20]},
    // Third set. Leave the diagonal scars, cheek bandage and the beard intact.
    {eye:[31,18,17,[26,33,27,33,29,32]], lip:[31,25], cheek:[26,19]},
    {eye:[30,22,20,[25,31,26,32,27,32,28,31]], lip:[32,29], cheek:[27,24]},
    {eye:[33,20,18,[28,34,29,35,30,35,31,34]], lip:[34,27], cheek:[30,21], far:[39,22,2]},
    {eye:[34,19,18,[30,36,31,36,32,35]], lip:[34,27], cheek:[29,19]},
    {eye:[32,19,18,[27,34,28,34,29,33,30,33]], lip:[33,27], cheek:[28,22], far:[36,20,2]},
    {eye:[37,20,18,[32,38,33,38,34,38,35,38]], lip:[37,26], cheek:[32,22]},
    {eye:[32,16,15,[29,35,29,34,30,34]], lip:[33,23], cheek:[29,18], beard:true}
  ];
  const expressions = ['neutral','proud','hurt','afraid','yield','awakened'];
  function mood(look,actor){
    if(look.role==='captive')return 'yield';
    if(actor && actor.spMax>0 && actor.sp<=actor.spMax*.3)return 'afraid';
    if(actor && (actor.revive>0 || actor.hpMax>0 && actor.hp<=actor.hpMax*.35))return 'hurt';
    if(look.role==='lord' && look.aw>0)return 'awakened';
    return look.role==='visitor'?'proud':'neutral';
  }
  function expressionLayer(layer,n,expression,at){
    if(expression==='neutral')return;
    if(!expressions.includes(expression))throw Error('Unknown expression');
    const {eye,lip,cheek,rim,far,visor,moustache,grin,beard}=landmarks[n];
    const closed=expression==='yield',pain=expression==='hurt',fear=expression==='afraid';
    const awake=expression==='awakened';
    const red=0xff4c287b, ruby=0xff6739fe, pink=0xffcca6ff, ice=0xffffca81;
    const put=(x,y,c)=>{if(layer[y*48+x])layer[y*48+x]=c};
    if(visor){
      // The lower edge of the slit slopes down. Keep the silver bevel.
      const tint=closed?0xff775343:pain?ruby:fear?ice:awake?pink:gold;
      for(const [x,y] of [[34,20],[35,20],[34,21],[35,21],[36,21],[35,22],[36,22]])
        put(x,y,ink);
      put(35,21,tint);
      if(!closed){
        put(36,pain?20:21,white);
        if(fear||awake){put(35,20,tint);put(36,22,tint)}
        if(awake)for(let i=32;i<39;i++)put(i,21,i===35?white:ruby);
      }
      return;
    }
    const [cx,cy,top,rows]=eye,[tx,ty]=cheek;
    const mix=(a,b,k)=>[0,8,16].reduce((c,shift)=>
      c|(Math.round(((a>>>shift)&255)*(1-k)+((b>>>shift)&255)*k)<<shift),0xff000000);
    const skin=at(n,cx,cy+3),shade=mix(skin,red,.38),line=mix(skin,red,.84);
    const inEye=(x,y)=>x>=rows[2*(y-top)] && x<=rows[2*(y-top)+1];
    const paint=(x,y,c)=>{if(inEye(x,y))put(x,y,c)};
    if(closed||pain||fear){
      for(let j=0;j<rows.length;j+=2)
        for(let x=rows[j];x<=rows[j+1];x++)put(x,top+j/2,skin);
      const left=rows[2],right=rows[3];
      if(fear){
        for(let x=left;x<=right;x++){
          paint(x,cy-1,ink);
          paint(x,cy,x===left||x===right?line:white);
          paint(x,cy+1,x===cx?ink:shade);
        }
        paint(cx-1,cy,white);paint(cx,cy,ink);
        put(tx,ty,ice);put(tx,ty+1,white);put(tx+1,ty+1,0xffdb985a);
      }else{
        for(let x=left;x<=right;x++){
          const tip=x===left||x===right;
          const y=cy+(pain?(x<cx?-1:0):(tip?-1:0));
          paint(x,y-1,shade);paint(x,y,ink);
          if(pain)paint(x,cy+(x<cx?1:0),line);
        }
        if(closed){put(tx+1,ty,ice);put(tx+1,ty+1,white)}
        else{put(tx,ty+1,line);put(tx+1,ty,shade)}
      }
    }else{
      // Keep the original lash line and gaze, especially under a hat or fringe.
      paint(cx-1,cy,white);
      if(awake){
        paint(cx-2,cy,ruby);paint(cx-1,cy,pink);paint(cx,cy,white);
        paint(cx,cy-1,ruby);paint(cx+1,cy,ruby);paint(cx,cy+1,ruby);
        put(tx,ty,ruby);put(tx+1,ty+1,red);
      }else{
        paint(cx,cy-1,ink);
        put(tx,ty,shade);put(tx+1,ty,shade);
      }
    }
    for(const [x,y] of rim||[])put(x,y,at(n,x,y));
    if(far && (closed||pain)){
      const [left,y,width]=far;
      for(let u=0;u<width;u++){
        put(left+u,y,shade);
        put(left+u,y+1,u===width-1?line:ink);
      }
    }
    if(moustache){
      // Match the far eye, then shade only the exposed teeth under the moustache.
      if(closed||pain||fear){
        put(35,19,skin);put(36,19,skin);put(37,20,skin);
        put(35,20,ink);put(36,fear?19:20,ink);
        for(let x=34;x<=36;x++){
          put(x,25,closed?line:fear?red:white);
          put(x,26,closed?skin:shade);
        }
      }
      return;
    }
    if(!lip)return;
    const [mx,my]=lip;
    const mouth=(dx,dy,c)=>put(mx+dx,my+dy,c);
    if(grin){
      // The source smile spans three rows, including both corners.
      for(let x=32;x<=37;x++)for(let y=24;y<=26;y++)put(x,y,skin);
    }
    if(beard){
      // The upper lip is obscured. Don't paint across the moustache.
      if(closed||pain||fear)for(let i=0;i<4;i++)mouth(i,0,pain?white:fear?red:shade);
      return;
    }
    if(closed){
      mouth(1,0,shade);mouth(2,0,line);mouth(3,0,shade);
    }else if(pain){
      for(let i=0;i<4;i++)mouth(i,0,line);
      mouth(1,1,white);mouth(2,1,white);mouth(3,1,shade);
    }else if(fear){
      mouth(2,-1,shade);mouth(1,0,red);mouth(2,0,line);mouth(2,1,shade);
    }else{
      mouth(0,-1,line);mouth(1,0,line);mouth(2,0,line);mouth(3,0,shade);
      if(awake){mouth(1,-1,white);mouth(2,-1,white);mouth(3,0,line)}
    }
  }
  function portrait(look,showItem,expression){
    const pixels=rig.portrait(look,showItem)
    const layer=new Uint32Array(pixels.buffer), original=layer.slice()
    expressionLayer(layer,rig.face(look),expression,(_,x,y)=>original[y*48+x])
    return pixels
  }
  return {...rig,portrait,expressions,mood}
}
