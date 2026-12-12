// Shared, deterministic cosmetic layer. Does not read the game RNG or mutate a character.
function createParty48(roster, rgba, portraits, court) {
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
    if (Number.isInteger(look.court) && courtParts[look.court]) return 27 + look.court;
    const c = index(look.kind);
    if (look.version !== 1 || c < 0 || !Number.isInteger(look.variant) || !roster[c][4][look.variant])
      throw Error('Invalid appearance');
    return look.variant * 9 + c;
  }

  // Metal inlay follows the wearer. Keep the original contour, gems and gilding.
  const inlays = [null, [0xff905c3b,0xffffc07a,0xffffedd0], [0xff705599,0xffac9ff8,0xffddedff]];
  function inlay(c, variant){
    if(!variant || !c) return c;
    const r=c&255,g=(c>>>8)&255,b=(c>>>16)&255;
    const value=(r+g+b)/3;
    return value<78 || value>239 || Math.max(r,g,b)-Math.min(r,g,b)>48 ? c
      : inlays[variant][value<124 ? 0 : value<187 ? 1 : 2];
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
  // Court heads keep their original crowns and distinctive silhouettes.
  const native = court && new Uint32Array(court.buffer,court.byteOffset,court.byteLength/4);
  const royalPixel = (n,x,y) => native[(Math.floor(n/9)*48+y)*432+n%9*48+x];
  const courtParts = [];
  if (native) {
    if (native.length !== 432*288) throw Error("Invalid court atlas");
    for (let n=0;n<18;n++) {
      const part={head:[],back:[],body:[],far:[],near:[],hand:[],gear:[],right:0,bottom:0};
      for (let y=0;y<48;y++) for (let x=0;x<48;x++) {
        const c=royalPixel(n,x,y), held=royalPixel(n+36,x,y);
        if (held) {
          part.gear.push([x-32,y-34,held]);
          part.right=Math.max(part.right,x-32);
          part.bottom=Math.max(part.bottom,y-34);
        }
        if (!c) continue;
        // Wings and tails move with the head rather than with borrowed clothing.
        const rear = (n===9 || n===10) && x<14 && y>=27;
        const zone = rear?'back':y<27?'head':y>=39?(x<22?'far':'near'):
          x>=29 && y>=30?'hand':'body';
        part[zone].push([x,y,c]);
      }
      courtParts.push(part);
    }
  }
  // Neck x, last jaw row, rear lock right/bottom edges, optional front lock.
  // A single registration per identity, shared by every outfit and motion.
  const neckline = [
    [21,25], [23,26,15,35,33], [22,26], [21,25], [22,26], [22,25], [22,26,10,27], [22,26], [23,25,14,36],
    [23,26,15,36,32], [22,26,13,35,31], [22,26,14,31], [23,26,14,36,33], [23,26,14,35,33],
    [23,26,15,36,33], [24,26,15,35,33], [22,26,14,36,32], [22,26,13,34],
    [21,25], [23,27,15,31,33], [22,26], [22,27], [22,26], [24,26,13,31], [22,25],
    null,null,
    [23,26], [22,26,10,28], [22,25], [23,26,14,29], [21,25], [23,27,16,35,32],
    [23,26,14,33,33], [22,26], [23,26,14,36,33], [25,26,14,38,35], [23,26,15,38,33],
    [22,26,14,29], [22,27,13,34], [23,26,14,35,33], [22,26,14,32], [22,26,14,35,33],
    [21,26], [23,26,15,37,33]
  ];
  function fitHead(part,n){
    if(!neckline[n])return;
    const [cx,jaw,left=0,bottom=0,right=48]=neckline[n];
    const front=[],back=[];
    for(const pixel of [...part.head,...(part.back||[]),...part.body,...part.hand,...part.near,...part.far]){
      const [u,v]=pixel;
      if(v<25 || v<=jaw && u>=14 && u<right) front.push(pixel);
      else if((v<=bottom && u<left) || (u>=right && v<=29) || (v<=jaw && u<14)) back.push(pixel);
    }
    // Keep a one-pixel shadow under the jaw where the cut removed its outline.
    const under=[];
    for(const [u,v,c] of front){
      const light=(c&255)+((c>>8)&255)+((c>>16)&255);
      if(v===jaw && u>cx+1 && u<cx+10 && light>255) under.push([u,v+1,ink]);
    }
    // Only retain strands that join the head. Isolated ends of sleeves stay behind.
    const connected=new Set(front.map(([u,v])=>u+v*48));
    for(let i=0;i<back.length;i++){
      const [u,v]=back[i], k=u+48*v;
      if(connected.has(k-49)||connected.has(k-48)||connected.has(k-47)||connected.has(k-1))connected.add(k);
    }
    const hair=back.filter(([u,v])=>connected.has(u+v*48));
    // Prepare the garment only once. Exclude its original wearer's hair and chin.
    // Trim the old neckline and any disconnected tips left by the crop.
    part.garment=part.body.filter(([u,v])=>!((u<left && v<=bottom) ||
      (u>=right && v<=29) || (v<=jaw && u>=18) ||
      (v<=28 && (u<10 || u>=v)) || (v===29 && u>29)));
    // The shared collar is centered on column 21. Reserve room for movement
    // before fitting, so that a lunge never shifts the head relative to the chest.
    const all=front.concat(hair);
    const minX=(n<27?1:0)-Math.min(...all.map(p=>p[0]));
    const maxX=43-Math.max(...all.map(p=>p[0]));
    const minY=1-Math.min(...all.map(p=>p[1]));
    const dx=Math.min(maxX,Math.max(minX,21-cx)),dy=Math.max(minY,24-jaw);
    part.fit={dx,dy,front:under.concat(front),back:hair,neck:neckPixels(n,front,cx,jaw)};
  }
  function neckPixels(n,front,cx,jaw){
    // Scarves, helmets, exposed bone and hoods already cover the throat.
    if([3,6,24,27,28,30,39,41].includes(n)) return [];
    // Use the dominant cheek colour in shadow, including non-human palettes.
    const counts=new Map();
    let tone=ink, best=0;
    for(const [u,v,c] of front){
      if(u<cx+1 || u>cx+7 || v<jaw-4 || v>jaw) continue;
      if(Math.max(c&255,(c>>8)&255,(c>>16)&255)<112) continue;
      const count=(counts.get(c)||0)+1;
      counts.set(c,count);
      if(count>best){ tone=c; best=count; }
    }
    const mix=(a,b)=>(((a&0xfefefe)>>>1)+((b&0xfefefe)>>>1)+0xff000000)>>>0;
    const shade=mix(tone,ink), light=mix(tone,shade);
    return [[21,25,light],[22,25,shade],[22,26,light],[23,26,shade]];
  }
  slices.slice(0,27).forEach(fitHead);
  courtParts.forEach((part,i)=>fitHead(part,i+27));
  const colors={
    court:[0xff641650,0xffb53f82,0xffe191e0],
    moon:[0xff642931,0xffb84c59,0xfff4a683],
    sun:[0xff293368,0xff314bcc,0xff418aff],
    dusk:[0xff42111c,0xff5720a2,0xff7154ef],
    pine:[0xff3e2a10,0xff7a6313,0xffc7cb45]
  };
  // Stamp these small inserts over the donor's cut neckline, below hands and hair.
  function collar(pattern,bright,mid,shade,startX=16){
    const parts=[],colors={'#':ink,'+':shade,'-':mid,'*':bright,'o':gold};
    pattern.forEach((row,j)=>{
      for(let i=0;i<row.length;i++)if(colors[row[i]])parts.push([i+startX,j+24,colors[row[i]]]);
    });
    return parts;
  }
  const metal=[
    "  #######     ",
    "  #*#++#      ",
    "  #o*#+++#    ",
    "   #o*#++##   ",
    "   #+oo*o#-#  ",
    "    #--+#     ",
    "      ##      "
  ];
  const cloth=[
    "  #######     ",
    " #**##++##    ",
    "  #***####    ",
    "  #+-****-#   ",
    "   #++---+o#  ",
    "     ##++#o#  ",
    "       ## #   "
  ];
  const mantle=[
    "   #######",
    "  #**##++##",
    "## #***####",
    "+*o#+-****-#",
    "*o##++---+o#",
    "o#   ##++#o#",
    "#      ## #"
  ];
  const collars={
    novice:collar(cloth,0xff5358fa,0xff2618bf,0xff421665),
    hunter:collar(mantle,0xff93e8a6,0xff4b9b43,0xff355328,15),
    torchbearer:collar(cloth,0xff53cbff,0xff406bcc,0xff28266e),
    bounty:collar(cloth,0xfff975df,0xff8b1977,0xff490e40),
    mage:collar(metal,0xfff5aa7f,0xffa05238,0xff541e2a),
    priest:collar(metal,0xffeef6ff,0xff61aff5,0xff4c3b7b),
    knight:collar(metal,0xfffbdcff,0xff95628d,0xff4e2449),
    merchant:collar(cloth,0xffee7cbd,0xff9e486a,0xff4b174a),
    noble:collar(metal,0xfff4ecff,0xff5139b0,0xff431656),
  };
  function render(look,clip,i,fx=true){
    const who=face(look), royal=courtParts[who-27], person=royal||slices[who], captive=look.role==='captive';
    const kit=captive||look.gear==='none'?-1:index(look.gear);
    const original=royal&&look.gear==='own';
    const track=original&&royal.gear.length?'slash':tracks[kit]||'unarmed';
    const coat=look.outfit==='own'?person:slices[index(look.outfit)];
    if(!coat||!clips[clip]?.[i])throw Error('Invalid outfit or pose');
    const p=pose(clip,i,track),{y,wind}=p;
    const x=royal?Math.max(0,p.x):p.x;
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
    const changed=coat!==person, fit=person.fit;
    const hx=changed ? x+fit.dx : x;
    const hy=changed ? y+fit.dy : y;
    if(changed){
      stamp(fit.back,hx,hy);
    }else if(royal) stamp(royal.back,x,Math.min(y,4));
    if(cape&&!captive){
      for(let j=0;j<16;j++){
        const u=18+x-j, v=26+y+Math.round(j*.36)-Math.round(wind*j/10);
        const h=Math.min(45-v,12-Math.floor(j/6)+(j%6<2?1:0));
        for(let k=0;k<=h;k++)dot(u,v+k,k===0||k===h?ink:k===h-1?gold:k===1?cape[2]:cape[j%7<4?1:0]);
      }
    }
    // Opposing steps, with the planted foot anchored to the floor.
    const gap=clip==='attack'&&p.pull>=3&&p.pull<=5?2:0;
    const rear=coat===royal?Math.max(0,p.stride-gap):p.stride-gap,lead=-p.stride+gap;
    // Bridge the hips and the legs through the passing pose, keeping both soles intact.
    for (const [dx,lift,u] of [[rear,Math.max(0,p.lift),16],[lead,Math.max(0,-p.lift),26]]) {
      const bend=Math.round((x+dx)*.5);
      line(u+x,35+y,u+bend,37-lift,ink,2);
      line(u+bend,37-lift,u+dx,40-lift,ink,2);
      line(u+x,35+y,u+dx,40-lift,0xff5d3852,1);
    }
    stamp(coat.far,rear,-Math.max(0,p.lift));
    stamp(coat.near,lead,-Math.max(0,-p.lift));
    const gear=original?royal:kit<0?null:slices[(3+p.angle)*9+kit];
    const gx=Math.min(p.gx,47-(gear?.right||0)),gy=Math.min(p.gy,45-(gear?.bottom||0));
    const band=cape?.[1]||0xff714337;
    const arm=(a,b,u,v)=>{
      line(a,b,u,v,ink,2);line(a,b,u,v,band,1);line(a,b-1,u,v-1,gold);
    };
    arm(25+x,31+y,gx,gy);
    // A kneeling pose tucks the lower hem behind the boots.
    for(const [u,v,c] of changed ? coat.garment : coat.body){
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
    if(changed){
      stamp(collars[look.outfit],x,y);
      stamp(fit.neck,x,y);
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
    const resting=original && coat===royal && clip==='idle';
    if(gear&&!resting)for(const [u,v,c] of gear.gear)dot(gx+u,gy+v,inlay(c,look.variant));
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
    if(resting){
      stamp(person.hand,x,y);
      stamp(royal.gear,32+x,34+y);
    }
    if(changed) stamp(fit.front,hx,hy);
    else stamp(person.head,x,y);
    if((look.role==='lord' && look.court==null) || (look.captain && look.role==='visitor')){
      // Crown fixed to the rear hairline, clear of the eye line.
      for(let j=0;j<12;j++){
        const u=hx+6+j,v=Math.max(-1,hy)+12-Math.floor(j/3);
        const h=1+[5,3,1,2,4,6,4,2,1,3,5,7][j];
        line(u,v-h,u,v,ink);line(u,v-h+1,u,v-1,gold);
        if(j>1&&j<10)dot(u,v-2,cape?.[1]||0xffb64d90);
      }
      star(hx+12,hy+6,white);
    }else if(look.elite)star(hx+10,hy+12,gold);
    if(captive){
      line(x+16,35+y,x+28,34+y,ink,1);
      for(let j=0;j<13;j++)dot(x+16+j,35+y-Math.round(j/12),j%2?0xff877080:0xffe7c9c7);
    }
    if(fx&&active){
      const accent = inlays[look.variant]?.[1] || gold;
      if(i===2)star(40,24,white);
      if(i>=3&&i<=5){
        const k=i-3;
        if(track==='slash'||track==='fan'||track==='sweep'){
          const a=[[37,16],[43,21],[46,29],[44,36],[38,41],[29,43]];
          for(let j=k;j<k+3;j++)line(...a[j],...a[j+1],track==='sweep'?0xff3586ff:accent,1);
          for(let j=k;j<k+3;j++)line(...a[j],...a[j+1],white);
        }else if(track==='draw'||track==='shoot'){
          if(k>0){line(31+k*4,gy,47,gy,white);line(39,gy-2,46,gy-4,0xff85ff82)}
        }else if(track==='bash'){
          // Shield contact compresses, then throws a fan of steel chips.
          for(let j=-2;j<=2;j++){
            const u=39+k*2-Math.abs(j), v=31+j*(k+2);
            line(u,v,u+2,v+j,0xffffce6b);
            dot(u+3,v+j,white);
          }
        }else if(track==='bless'){
          const u=38,v=30-k*3;
          line(u-4,v,u+4,v,gold,1);line(u,v-5,u,v+5,gold,1);
          line(u-4,v,u+4,v,white);line(u,v-5,u,v+5,white);
        }else{
          const c=track==='cast'?0xfffd9ab8:accent;
          for(let j=0;j<6;j++){
            const a=j*Math.PI/3+k*.2,r=3+k*2;
            const u=39+Math.round(Math.cos(a)*r),v=29+Math.round(Math.sin(a)*r);
            if(track==='cast'){
              const b=a+Math.PI/3;
              line(u,v,39+Math.round(Math.cos(b)*r),29+Math.round(Math.sin(b)*r),0xffc24797);
            }
            star(u,v,c);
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
  function portrait(look,showItem=true){
    const n=face(look), layer=new Uint32Array(2304);
    const put=(x,y,c)=>{layer[x+y*48]=c};
    for(let y=0;y<48;y++)for(let x=0;x<48;x++)put(x,y,n>=27?royalPixel(n-27+18,x,y):at(n,x,y));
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
    if((look.role==='lord' && look.court==null) || (look.captain && look.role==='visitor')){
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
        if(c)icons.push([31+k,31+j,inlay(c,look.variant)]);
      }
      for(const [x,y] of icons)for(let dx=-1;dx<=1;dx++)for(let dy=-1;dy<=1;dy++)put(x+dx,y+dy,ink);
      for(const p of icons)put(...p);
    }
    return new Uint8ClampedArray(layer.buffer);
  }
  return {identity,uniform,face,render,frameAt,clips,pose,portrait, hasGear: i => !!courtParts[i]?.gear.length};
}
if(typeof module==='object'&&module.exports)module.exports=createParty48;
