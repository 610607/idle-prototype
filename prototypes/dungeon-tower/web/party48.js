// Shared, deterministic cosmetic layer. Does not read the game RNG or mutate a character.
function createParty48(roster, rgba, portraits) {
  const kinds = roster.map(row => row[0]);
  const tracks = roster.map(row => row[3]);
  const index = kind => kinds.indexOf(kind);
  function identity(visitor, seed = 0) {
    const saved = visitor.look48;
    if (saved && saved.version === 1 && typeof saved.origin === 'string' &&
        Number.isInteger(saved.variant) && roster[index(saved.kind)]?.[4][saved.variant] &&
        (saved.outfit === 'own' || index(saved.outfit) >= 0) &&
        (saved.gear === 'none' || index(saved.gear) >= 0) &&
        (saved.cape === 'none' || Object.hasOwn(colors, saved.cape)) &&
        ['visitor','captive','guard','lord'].includes(saved.role) && uniform(saved,saved.role))
      return { ...saved };
    const col = index(visitor.kind);
    if (col < 0) return null;
    const number = (visitor.visitorId ?? visitor.id) >>> 0;
    const variant = ((seed >>> 0) % 97 + number) % roster[col][4].length;
    return { version: 1, origin: [seed, visitor.kind, number].join('/'), kind: visitor.kind,
      variant, elite: !!(visitor.elite || visitor.rar && !visitor.leader), captain: !!(visitor.captain || visitor.leader), role: 'visitor',
      outfit: 'own', cape: visitor.captain || visitor.leader || visitor.elite ? 'sun' : 'none', gear: visitor.kind };
  }
  // A host game chooses which roles have been unlocked. Only change the visible uniform.
  function uniform(look, role) {
    if (!['visitor','captive','guard','lord'].includes(role)) throw Error('Unknown uniform');
    if (['guard','lord'].includes(role) && (['merchant','noble'].includes(look.kind) ||
        (role === 'lord' && !look.captain))) return null;
    return { ...look, role, cape: role === 'lord' ? 'moon' : role === 'guard' ? 'court'
      : role === 'visitor' && (look.elite || look.captain) ? 'sun' : 'none' };
  }
  function face(look) {
    const c = index(look.kind);
    if (look.version !== 1 || c < 0 || !Number.isInteger(look.variant) || !roster[c][4][look.variant])
      throw Error('Invalid appearance');
    return look.variant * 9 + c;
  }

  const clips = {
    idle: [200,170,180,160,170,180],
    walk: [95,80,85,85,95,80,85,85],
    attack: [70,100,115,48,88,68,100,120],
    hurt: [55,70,95,120],
    down: [70,90,110,390],
    cheer: [90,100,120,110,135,170,90],
  };
  function frameAt(clip, ms, loop = true) {
    const seq = clips[clip], total = seq.reduce((a,b) => a+b,0);
    let t = loop ? Math.max(0,ms) % total : Math.max(0,ms);
    for (let i=0;i<seq.length;i++) { if (t < seq[i]) return i; t -= seq[i]; }
    return seq.length - 1;
  }

  // Coordinates for the lead wrist and pre-sampled item direction, in order of windup to recovery.
  const moves = {
    slash: [[32,34,3],[31,32,2],[34,30,1],[34,30,2],[32,31,5],[31,35,7],[31,36,6],[32,34,3]],
    draw:  [[32,34,1],[33,32,1],[36,30,1],[36,29,1],[37,29,1],[35,30,1],[33,32,1],[32,34,1]],
    sweep: [[32,34,2],[32,35,3],[31,36,4],[33,32,4],[35,29,2],[35,29,1],[33,31,2],[32,34,2]],
    shoot: [[32,34,4],[31,33,5],[32,31,6],[34,30,6],[35,30,6],[32,29,5],[32,32,5],[32,34,4]],
    cast:  [[32,34,1],[31,33,1],[32,31,1],[34,30,1],[36,29,1],[36,30,1],[34,32,1],[32,34,1]],
    bless: [[32,34,2],[33,33,2],[35,29,1],[36,28,1],[36,30,2],[35,32,3],[33,33,2],[32,34,2]],
    bash:  [[32,34,1],[28,34,1],[26,34,1],[32,33,1],[39,33,1],[37,33,1],[33,34,1],[32,34,1]],
    toss:  [[32,34,1],[30,34,1],[28,34,1],[32,33,0],[37,30,2],[36,32,1],[34,34,1],[32,34,1]],
    fan:   [[32,34,2],[30,34,1],[31,32,0],[33,31,1],[36,30,3],[35,33,5],[31,34,3],[32,34,2]],
    unarmed: [[32,34,1],[29,35,1],[28,34,1],[32,32,1],[39,32,1],[36,33,1],[33,34,1],[32,34,1]]
  };
  const impact = {slash:'hit', draw:'release', sweep:'flare', shoot:'release', cast:'cast',
    bless:'bless', bash:'bash', toss:'toss', fan:'gust', unarmed:'hit'};
  function pose(clip, i, track) {
    let x=0, y=0, wind=0, stride=0, lift=0, pull=0, event=null;
    let [gx,gy,angle]=moves[track][0];
    if (clip === 'idle') {
      y=[0,0,-1,-1,0,0][i]; wind=[0,1,2,1,0,-1][i]; gy+=y;
    } else if (clip === 'walk') {
      y=[0,1,0,-1,0,1,0,-1][i]; stride=[0,2,5,8,10,8,5,2][i];
      lift=[0,1,3,2,0,-2,-3,-1][i]; wind=[1,2,2,3,2,1,1,2][i];
      gx+=[0,-1,-1,0,1,1,1,0][i]; gy+=y;
    } else if (clip === 'attack') {
      [gx,gy,angle]=moves[track][i];
      const rush=['slash','sweep','bash','fan','unarmed'].includes(track);
      x=(rush ? [0,-1,-1,1,4,3,1,0] : [0,0,-1,-1,0,-1,0,0])[i];
      y=(rush ? [0,1,2,0,1,2,1,0] : [0,1,0,-1,-1,0,0,0])[i];
      wind=[0,0,-1,1,3,3,2,0][i]; pull=i;
      if (i===4) event=impact[track];
    } else if (clip==='hurt' || clip==='down') {
      x=[-1,-1,-1,0][i];
      y=(clip==='down'?[0,3,6,9]:[-1,1,2,0])[i];
      wind=[1,3,2,0][i]; gx+=x; gy+=Math.min(6,y);
      if(i===0) event='hurt';
    } else if (clip==='cheer') {
      y=[0,1,-1,0,-1,0,0][i]; wind=[0,1,2,1,2,1,0][i];
      if(i>=2&&i<=4){gx=36;gy=27;angle=1;}
      if(i===5){gx=34;gy=30;}
    }
    return {x,y,stride,lift,wind,pull,gx,gy,angle,event};
  }

  // Slice once. The face is always the same unmodified block, even when changing uniforms.
  const W=48, src=new Uint32Array(rgba.buffer,rgba.byteOffset,rgba.byteLength/4);
  if(src.length!==432*576)throw Error('Invalid sprite atlas');
  const ink=0xff241023, gold=0xff50c9ff, white=0xffeaffff;
  function split(slot){
    const item=slot>=27, data={head:[],body:[],far:[],near:[],hand:[],gear:[],right:0,bottom:0};
    for(let y=0;y<W;y++)for(let x=0;x<W;x++){
      const color=src[(Math.floor(slot/9)*48+y)*432+(slot%9)*48+x];
      if(!color)continue;
      if(item){
        data.gear.push([x-24,y-24,color]);
        data.right=Math.max(data.right,x-24);data.bottom=Math.max(data.bottom,y-24);
      }else{
        const key=y<26?'head':y>=38?(x<22?'far':'near'):
          (x>=29&&y>=30?'hand':'body');
        data[key].push([x,y,color]);
      }
    }
    return data;
  }
  const slices=Array.from({length:108},(_,i)=>split(i));
  const colors={
    court:[0xff641650,0xffb53f82,0xffe191e0],
    moon:[0xff642931,0xffb84c59,0xfff4a683],
    sun:[0xff293368,0xff314bcc,0xff418aff],
    dusk:[0xff42111c,0xff5720a2,0xff7154ef],
    pine:[0xff3e2a10,0xff7a6313,0xffc7cb45]
  };
  function render(look,clip,i,fx=true){
    const who=face(look), person=slices[who], captive=look.role==='captive';
    const kit=captive||look.gear==='none'?-1:index(look.gear);
    const track=tracks[kit]||'unarmed';
    const coat=look.outfit==='own'?person:slices[index(look.outfit)];
    if(!coat||!clips[clip]?.[i])throw Error('Invalid outfit or pose');
    const p=pose(clip,i,track),{x,y,wind}=p;
    const layer=new Uint32Array(2304);
    let overflow=0;
    const dot=(u,v,c)=>{
      if(u>=0&&u<48&&v>=0&&v<48)layer[u+v*48]=c;
      else overflow++;
    };
    const line=(a,b,u,v,c,r=0)=>{
      const n=Math.max(1,Math.abs(a-u),Math.abs(b-v));
      for(let j=0;j<=n;j++){
        let cx=Math.round(a+(u-a)*j/n),cy=Math.round(b+(v-b)*j/n);
        for(let dx=-r;dx<=r;dx++)for(let dy=-r;dy<=r;dy++)dot(cx+dx,cy+dy,c);
      }
    };
    const stamp=(pixels,dx,dy)=>{for(const [u,v,c] of pixels)dot(u+dx,v+dy,c)};
    const star=(a,b,c)=>{line(a-1,b,a+1,b,c);line(a,b-1,a,b+1,c);dot(a,b,white)};
    const cape=colors[look.cape];
    const active=clip==='attack'&&i>=1&&i<=6;
    const reaches=active&&['draw','shoot','cast','bless'].includes(track);
    if(cape&&!captive){
      for(let j=0;j<16;j++){
        const u=18+x-j, v=26+y+Math.round(j*.36)-Math.round(wind*j/10);
        const h=Math.min(45-v,12-Math.floor(j/6)+(j%6<2?1:0));
        for(let k=0;k<=h;k++)dot(u,v+k,k===0||k===h?ink:k===h-1?gold:k===1?cape[2]:cape[j%7<4?1:0]);
      }
    }
    // Opposing steps, with the planted foot anchored to the floor.
    const gap=clip==='attack'&&p.pull>=3&&p.pull<=5?2:0;
    const rear=p.stride-gap,lead=-p.stride+gap;
    // Bridge the hips and the legs through the passing pose, keeping both soles intact.
    for (const [dx,lift,u] of [[rear,Math.max(0,p.lift),16],[lead,Math.max(0,-p.lift),26]]) {
      const bend=Math.round((x+dx)*.5);
      line(u+x,35+y,u+bend,37-lift,ink,2);
      line(u+bend,37-lift,u+dx,40-lift,ink,2);
      line(u+x,35+y,u+dx,40-lift,0xff5d3852,1);
    }
    stamp(coat.far,rear,-Math.max(0,p.lift));
    stamp(coat.near,lead,-Math.max(0,-p.lift));
    const gear=kit<0?null:slices[(3+p.angle)*9+kit];
    const gx=Math.min(p.gx,47-(gear?.right||0)),gy=Math.min(p.gy,45-(gear?.bottom||0));
    const band=cape?.[1]||0xff714337;
    const arm=(a,b,u,v)=>{
      line(a,b,u,v,ink,2);line(a,b,u,v,band,1);line(a,b-1,u,v-1,gold);
    };
    arm(25+x,31+y,gx,gy);
    // A kneeling pose tucks the lower hem behind the boots.
    for(const [u,v,c] of coat.body){
      if(v+y>44)continue;
      const oldFist=reaches&&u>=10&&u<=18&&v>=32;
      dot(u+x,v+y,oldFist?0xff472c44:c);
    }
    if(cape&&!captive){
      for(let j=0;j<12;j++){
        const u=x+12+j,v=26+y+Math.round(j/6);
        dot(u,v,cape[2]);dot(u,v+1,cape[1]);dot(u,v+2,cape[0]);
      }
      // The shoulder plate and two swallowtails remain visible over long hair.
      for(let j=0;j<13;j++){
        const u=14+x-j,v=Math.min(41,28+y+Math.round(2*Math.sin(j/3))-Math.round(wind*j/8));
        line(u,v,u,v+4,ink);
        line(u,v+1,u,v+3,cape[1]);dot(u,v+1,cape[2]);
        if(j%5===0)dot(u,v+3,gold);
      }
      line(x+12,y+28,x+16,y+29,ink,2);
      line(x+12,y+28,x+16,y+29,cape[1],1);
      line(x+11,y+27,x+16,y+28,gold);
      star(x+15,y+29,white);
    }
    const grip=(u,v)=>{
      // Keep the original hand complexion when mixing outfits.
      const skin=person.hand.find(([a,b,c])=>b===34&&a>29&&(c&255)>120)?.[2]||0xffaacaef;
      for(let j=-2;j<=2;j++)for(let k=-2;k<=2;k++){
        const z=Math.max(Math.abs(j),Math.abs(k));
        if(j*j+k*k>5)continue;
        dot(u+k,v+j,z===2?ink:j===1?band:skin);
      }
    };
    if(gear)stamp(gear.gear,gx,gy);
    if(!['bash','cast'].includes(track))grip(gx,gy);
    if(active&&track==='draw'){
      const ox=[0,27,22,16,13,14,16,0][i];
      if(i<4){
        line(gx-5,gy-9,ox,gy,0xffccaf9c);line(gx-5,gy+9,ox,gy,0xffccaf9c);
        line(ox,gy,44,gy,white);dot(43,gy-1,gold);dot(43,gy+1,gold);
      }
      arm(15+x,32+y,ox,gy);grip(ox,gy);
    } else if(active&&['cast','bless','shoot'].includes(track)){
      const u=x+[0,18,21,23,25,22,18,0][i],v=y+(track==='shoot'?33:30);
      arm(14+x,32+y,u,v);grip(u,v);
    }
    stamp(person.head,x,y);
    if(look.role==='lord'||look.captain&&look.role==='visitor'){
      // Crown fixed to the rear hairline, clear of the eye line.
      for(let j=0;j<12;j++){
        const u=x+6+j,v=y+12-Math.floor(j/3);
        const h=1+[5,3,1,2,4,6,4,2,1,3,5,7][j];
        line(u,v-h,u,v,ink);line(u,v-h+1,u,v-1,gold);
        if(j>1&&j<10)dot(u,v-2,cape?.[1]||0xffb64d90);
      }
      star(x+12,y+6,white);
    }else if(look.elite)star(x+10,y+12,gold);
    if(captive){
      line(x+16,35+y,x+28,34+y,ink,1);
      for(let j=0;j<13;j++)dot(x+16+j,35+y-Math.round(j/12),j%2?0xff877080:0xffe7c9c7);
    }
    if(fx&&active){
      if(i===2)star(40,24,white);
      if(i>=3&&i<=5){
        const k=i-3;
        if(track==='slash'||track==='fan'||track==='sweep'){
          const a=[[37,16],[43,21],[46,29],[44,36],[38,41],[29,43]];
          for(let j=k;j<k+3;j++)line(...a[j],...a[j+1],track==='sweep'?0xff3586ff:gold,1);
          for(let j=k;j<k+3;j++)line(...a[j],...a[j+1],white);
        }else if(track==='draw'||track==='shoot'){
          if(k>0){line(31+k*4,gy,47,gy,white);line(39,gy-2,46,gy-4,0xff85ff82)}
        }else{
          const c=track==='cast'?0xfffd9ab8:track==='bash'?0xffffce6b:gold;
          for(let j=0;j<6;j++){
            const a=j*Math.PI/3+k*.2,r=3+k*2;
            star(39+Math.round(Math.cos(a)*r),29+Math.round(Math.sin(a)*r),c);
          }
        }
      }
    }
    if(fx&&clip==='cheer'&&i>=2&&i<=4){star(6,16-i,gold);star(39,13+i,white)}
    if(fx&&clip==='hurt'&&i===0){
      for(let j=0;j<layer.length;j++)if(layer[j])layer[j]=0xff000000|((layer[j]>>>1)&0x7f7f7f)+0x62657f;
    }
    return {pixels:new Uint8ClampedArray(layer.buffer),hand:[gx,gy],pivot:[20,46],overflow,event:p.event,track,ms:clips[clip][i]};
  }
  // Keep the portrait's native face pixels. Only the shoulder, back hair and icon corner
  // accept overlays. Never rescale a face from a combat sprite.
  const art = portraits && new Uint32Array(portraits.buffer,portraits.byteOffset,portraits.byteLength/4);
  const at=(n,x,y)=>art[(Math.floor(n/9)*48+y)*432+n%9*48+x];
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
  function expressionLayer(layer,n,expression){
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
  function portrait(look,showItem=true,expression="neutral"){
    const n=face(look), layer=new Uint32Array(2304);
    const put=(x,y,c)=>{layer[x+y*48]=c};
    for(let y=0;y<48;y++)for(let x=0;x<48;x++)put(x,y,at(n,x,y));
    expressionLayer(layer,n,expression);
    const captive=look.role==='captive',cape=!captive&&colors[look.cape];
    if(look.outfit!=='own'){
      const uniform=index(look.outfit);
      for(let y=35;y<48;y++)for(let x=0;x<48;x++){
        const c=at(uniform,x,y);
        if(c&&y>=35+Math.floor(Math.abs(16-x)*.23))put(x,y,c);
      }
    }
    if(cape){
      for(let x=0;x<30;x++){
        const v=33+Math.floor(Math.abs(12-x)*.55)+Math.max(0,x-21);
        for(let y=v;y<48;y++){
          const d=y-v;
          put(x,y,!d?ink:d===1?gold:d===2?cape[2]:d%6<2?cape[0]:cape[1]);
        }
      }
    }
    if(captive||cape||look.elite){
      const u=13,v=39;
      for(let j=-4;j<=4;j++)for(let k=-4;k<=4;k++){
        const r=Math.abs(k)+Math.abs(j);
        if(r<=4)put(u+k,v+j,r===4?ink:r===3?(captive?0xffb0a89e:gold):r===1?white:cape?.[0]||ink);
      }
      if(captive)for(let x=0;x<27;x++)put(x,40+Math.floor(Math.abs(13-x)*.32),x%2?ink:0xffd6ccc6);
    }
    if(look.role==='lord'||look.captain&&look.role==='visitor'){
      for(let x=0;x<15;x++){
        const y=13-Math.floor(x/3),h=[7,5,3,2,3,5,7,9,7,5,3,2,3,5,7][x];
        for(let j=0;j<=h;j++)put(5+x,y-j,!j||j===h?ink:j===1?0xff3284bf:gold);
        if(x>4&&x<10)put(5+x,y-3,cape?.[1]||0xff8128bb);
      }
    }
    const kit=index(look.gear);
    if(showItem&&!captive&&kit>=0){
      const icons=[];
      for(let j=0;j<16;j++)for(let k=0;k<16;k++){
        let c=0;
        for(const [a,b] of [[1,1],[0,1],[1,0],[2,1],[1,2]])c ||= at(27+kit,k*3+a,j*3+b);
        if(c)icons.push([31+k,31+j,c]);
      }
      for(const [x,y] of icons)for(let dx=-1;dx<=1;dx++)for(let dy=-1;dy<=1;dy++)put(x+dx,y+dy,ink);
      for(const p of icons)put(...p);
    }
    return new Uint8ClampedArray(layer.buffer);
  }
  return {identity,uniform,face,render,frameAt,clips,portrait,expressions,mood};
}
if(typeof module==='object'&&module.exports)module.exports=createParty48;
