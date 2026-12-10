// A floor cell has a 64 × 32 top; upright models share the town kit's (37, 54.5) floor anchor.
const isoFloorCache = new Map();
const isoRoomMaterial = { hall:"flag", crypt:"cobble", cellar:"plank", cistern:"water", chapel:"carpet" };
function isoPolygon(g, points, fill, stroke, width) {
  g.beginPath();
  for (let i=0;i<points.length;i++) i ? g.lineTo(...points[i]) : g.moveTo(...points[i]);
  g.closePath();
  if (fill) { g.fillStyle=fill; g.fill(); }
  if (stroke) { g.strokeStyle=stroke; g.lineWidth=width; g.stroke(); }
}
function isoDiamond(g, x, y, half, fill, stroke, width) {
  isoPolygon(g, [[x,y-half/2],[x+half,y],[x,y+half/2],[x-half,y]],fill,stroke,width);
}
function isoModel(g, image, x, y, width) {
  const im = IMG[image];
  if (!im?.naturalWidth) return;
  g.drawImage(im,Math.round(x-width*37/64),Math.round(y-width*54.5/64),
    Math.round(width*im.naturalWidth/64),Math.round(width*im.naturalHeight/64));
}
function isoFloorTile(g,x,y,width,material,salt) {
  isoDiamond(g,x,y+width*.11,width*.5,"#332b2c");
  isoDiamond(g,x,y+width*.075,width*.5,"#615448");
  isoDiamond(g,x,y,width*.5,"#716353"); // Covers seams at fractional zoom.
  isoModel(g,"floor-"+material+["","-2","-3"][salt%3],x,y,width);
}
function isoRoomPicture(material,westDoor,northDoor,salt) {
  const key=[material,westDoor,northDoor,salt].join(":");
  let picture=isoFloorCache.get(key);
  if (picture) return picture;
  picture=document.createElement("canvas");picture.width=200;picture.height=150;
  const g=picture.getContext("2d");g.imageSmoothingEnabled=false;
  const tiles=[];
  for(let x=0;x<3;x++) for(let y=0;y<3;y++) tiles.push({x,y,u:100+32*(x-y),v:80+16*(x+y-2)});
  tiles.sort((a,b)=>a.v-b.v||a.u-b.u);
  for(const t of tiles) isoFloorTile(g,t.u,t.v,64,material,(t.x+2*t.y+salt)%3);
  for(const t of tiles) {
    if(t.x===0 && !(westDoor&&t.y===1)) isoModel(g,"wall-stone-w",t.u,t.v,64);
    if(t.y===0 && !(northDoor&&t.x===1)) isoModel(g,"wall-stone-n",t.u,t.v,64);
    if(t.x===0 && t.y===2 && salt%2) isoModel(g,"mount-torch-w",t.u,t.v,64);
    if(t.x===2 && t.y===0 && !(salt%2)) isoModel(g,"mount-torch-n",t.u,t.v,64);
  }
  // Sprites may decode one RAF after the simulation becomes available.
  if(["floor-"+material,"floor-"+material+"-2","floor-"+material+"-3","wall-stone-n","wall-stone-w","mount-torch-n","mount-torch-w"].every(id=>IMG[id]?.naturalWidth))
    isoFloorCache.set(key,picture);
  return picture;
}
function isoRoomPoint(room,S) { return isoPoint(room.x+1.5,room.y+1.5,S); }
function isoRoomRing(room,S,color,fill) {
  const [x,y]=isoRoomPoint(room,S);
  isoDiamond(ctx,x,y,2.96*S,fill,color,2*dpr);
}
function isoSegment(p,q,color,width,dash) {
  ctx.save();
  if(dash) ctx.setLineDash(dash);
  ctx.strokeStyle=color;ctx.lineWidth=width;
  ctx.beginPath();ctx.moveTo(...p);ctx.lineTo(...q);ctx.stroke();ctx.restore();
}
function isoPlate(text,x,y,ink,bg,px=10) {
  ctx.font=`700 ${Math.round(px*dpr)}px "Noto Sans SC",sans-serif`;
  const w=ctx.measureText(text).width+8*dpr,h=(px+5)*dpr;
  ctx.fillStyle=bg;ctx.fillRect(Math.round(x-w/2),Math.round(y-h/2),Math.ceil(w),Math.ceil(h));
  ctx.textAlign="center";ctx.textBaseline="alphabetic";ctx.fillStyle=ink;
  ctx.fillText(text,Math.round(x),Math.round(y+(px*.35)*dpr));
}
// 头顶的收成数：反应飞进来才涨，涨一下放大、发亮，倍率跃迁时炸出 ×N 徽章。
const tally={}, advHead={};
let tallySparks=[], linkArcs=[], settleBursts=[];
function isoTally(a,now) {
  const want=a.base*a.mult, t=tally[a.id]||(tally[a.id]={v:want,mult:a.mult,at:-1e9,multAt:-1e9});
  if(!reactionMarks.some(m=>m.id===a.id&&!m.muted&&!m.absorbed)&&t.v!==want) {
    t.v=want;
    if(a.mult>t.mult){t.mult=a.mult;t.multAt=now;}
  }
  return t;
}
function spawnTallySparks(x,y,color,n=5,now=performance.now()) {
  if(RM)return;
  for(let i=0;i<n;i++){
    const ang=Math.PI*2*(i/n)+Math.random()*.5, spd=.9+Math.random()*1.4;
    tallySparks.push({x,y,vx:Math.cos(ang)*spd,vy:Math.sin(ang)*spd-.6,c:color,t:now,ttl:280+Math.random()*120});
  }
}
function tallyInk(v){return v<20?"#e0b456":v<200?"#ffc27a":v<2000?"#ff8a45":"#fff6e0";}
function isoTallyDraw(t,x,y,now) {
  const age=now-t.at, bump=RM?0:Math.max(0,1-age/280), fs=Math.min(27,13+4.8*Math.log10(t.v+1));
  const px=fs*(1+.58*bump*bump)*dpr, ink=tallyInk(t.v);
  ctx.save();
  ctx.font=`900 ${Math.round(px)}px "Noto Sans SC",sans-serif`;ctx.textAlign="center";ctx.lineJoin="round";
  const s=nf(t.v), yy=Math.round(y);
  if(t.v>=200||bump>0){ctx.shadowColor=t.v>=2000?"#ff5a2e":ink;ctx.shadowBlur=(t.v>=2000?12:t.v>=200?6:0)*dpr+bump*16*dpr;}
  ctx.lineWidth=(t.v>=2000?5:4)*dpr;ctx.strokeStyle=t.v>=2000?"#b8361f":"#120d0c";ctx.strokeText(s,x,yy);
  ctx.shadowBlur=0;ctx.fillStyle=ink;ctx.fillText(s,x,yy);
  if(bump>0){ctx.globalAlpha=bump*.85;ctx.fillStyle="#fff";ctx.fillText(s,x,yy);}
  const mAge=now-(t.multAt||-1e9);
  if(t.mult>1 && mAge>=0 && mAge<650) {
    const mp=mAge/650, msc=RM?1:(mp<.2 ? 1.45-mp*2.25 : 1), lift=mp*14*dpr;
    ctx.globalAlpha=mp<.65 ? 1 : (1-mp)/.35;
    ctx.font=`900 ${Math.round(12*msc*dpr)}px "Noto Sans SC",sans-serif`;
    const ms="×"+nf(t.mult), mx=x+ctx.measureText(s).width*.5+12*dpr, my=yy-px*.42-lift;
    ctx.lineWidth=3*dpr;ctx.strokeStyle="#2a1208";ctx.strokeText(ms,mx,my);
    ctx.fillStyle="#ffe58f";ctx.fillText(ms,mx,my);
  }
  ctx.restore();
  return px;
}
function isoStairs(S,passive=false) {
  const [x,y]=isoEntrance(),T=2*S;
  const left=x-.48,right=x+.48;
  const [u,v]=isoPoint(x,y,S);
  if(!passive) isoPickBox("stairs",null,null,u-.93*S,v-1.08*S,1.86*S,1.53*S);
  for(let i=0;i<5;i++){
    const back=y-.55+i*.2,front=back+.2,h=(4-i)*T*.075;
    const quad=[[left,back],[right,back],[right,front],[left,front]].map(([a,b])=>{
      const [u,v]=isoPoint(a,b,S);return [u,v-h];
    });
    const [far,p,q]=quad;
    isoPolygon(ctx,[p,q,[q[0],q[1]+.09*T],[p[0],p[1]+.09*T]],"#3d3030");
    isoPolygon(ctx,quad,i%2?"#ac9b7f":"#92816a","#55463d",Math.max(dpr,T*.022));
    isoSegment(far,p,"#cfbc96",Math.max(dpr,T*.025));
  }
}
function isoDigLot(room,i,S) {
  const [x,y]=isoRoomPoint(room,S),T=2*S,armed=digArm===i;
  const hover=hoverRoom===i || armed, ink=hover?"#ffe095":"#aa947e", h=1.22*T;
  ctx.save();ctx.setLineDash([4*dpr,4*dpr]);
  isoDiamond(ctx,x,y,h,"#2b272a",hover?"#dcae52":"#554b48",1.5*dpr);ctx.restore();
  isoModel(ctx,"prop-rocks",x,y-.03*T,T*.98);
  if(T>=22*dpr || hover) isoPlate(armed?ui(V.magic>=V.dig_cost?"dig_click":"dig_poor_s"):ui("dig",{n:V.dig_cost}),
    x,y+.40*T,ink,"#211d21");
}
function isoVisible(point,T) {
  const x=point[0]+isoViewTransform.e,y=point[1]+isoViewTransform.f;
  return x>-2*T && x<ctx.canvas.width+2*T && y>-1.6*T && y<ctx.canvas.height+2.6*T;
}
let isoViewTransform;
function isoRoutes(S,now) {
  const F=V.forecast, rows=fcHover?.sq?F?.list.filter(e=>e.squad===fcHover.sq.i):fcHover?[fcHover]:[];
  for(const e of rows||[]) {
    if(!NIGHT() || !e.path?.length) continue;
    const points=[isoPoint(...isoEntrance(),S), ...e.path.filter(i=>V.rooms[i]).map(i=>isoRoomPoint(V.rooms[i],S))];
    if(e.end==="home") points.push(points[0]);
    const c=e.raid?"#f58c72":"#ffda7f";
    ctx.save();ctx.strokeStyle=c;ctx.lineWidth=2.5*dpr;ctx.setLineDash([6*dpr,4*dpr]);ctx.lineDashOffset=RM?0:-now/55;
    ctx.beginPath();points.forEach((p,i)=>i?ctx.lineTo(...p):ctx.moveTo(...p));ctx.stroke();ctx.restore();

  }
  const a=V.advs.find(a=>a.id===selAdv);
  if(a) for(const ri of a.next) isoSegment(isoPoint(a.x+.5,a.y+.5,S),isoRoomPoint(V.rooms[ri],S),"#e6be77",2*dpr,[4*dpr,4*dpr]);
}
function isoCrown(x,y,w,color="#e6ad39") {
  const p=[[-.49,-.44],[-.22,-.16],[0,-.53],[.22,-.16],[.49,-.44],[.38,.1],[-.38,.1]].map(([a,b])=>[x+a*w,y+b*w]);
  isoPolygon(ctx,p,color,"#513524",Math.max(dpr,w*.065));
  ctx.fillStyle="#ffe19b";ctx.fillRect(x-w*.33,y-w*.035,w*.66,w*.07);
}
// 折返只占一个签（如 1·3）。在人物之后画终点外圈和步序，让首领不会遮住它。
function isoRouteStops(S) {
  const f=V.forecast;
  if (!NIGHT() || !fcHover || !f) return;
  const trips=fcHover.sq ? f.list.filter(t=>t.squad===fcHover.sq.i) : [fcHover];
  const stops=new Map();
  for (const trip of trips) {
    const path=trip.path || [];
    path.forEach((room,i)=>{
      if (!stops.has(room)) stops.set(room,{steps:new Set(),raid:false,end:false});
      const stop=stops.get(room); stop.steps.add(i+1); stop.raid ||= trip.raid;
      stop.end ||= i===path.length-1 && trip.end!=="home";
    });
  }
  for (const [room,stop] of stops) {
    const r=V.rooms[room]; if (!r) continue;
    const [x,y]=isoRoomPoint(r,S), ink=stop.raid?"#ff9c81":"#ffdc88";
    if(stop.end) isoRoomRing(r,S,ink);
    const steps=[...stop.steps].sort((a,b)=>a-b).join("·");
    isoPlate(steps,x+1.48*S,y+.44*S,ink,"#292325",11);
  }
}
function isoNightReadouts(now,S,rooms,selectedCard) {
  const F=NIGHT()&&V.forecast;
  if(!F)return;
  // The route list already identifies the selected person. Label only their actual room reactions.
  if(fcHover) {
    const visitors=fcHover.sq?F.list.filter(e=>e.squad===fcHover.sq.i):[fcHover];
    const perRoom=new Map();
    for(const v of visitors) for(const hit of v.steps||[]) {
      let rules=perRoom.get(hit.room);
      if(!rules)perRoom.set(hit.room,rules=new Set());
      if(hit.row)rules.add(RULE(hit.row));
    }
    for(const {r,i,p:[x,y]} of rooms) {
      const rules=perRoom.get(i);
      if(!rules?.size)continue;
      const names=[...rules],short=names.length>1?names[0]+" +"+(names.length-1):names[0];
      roomBadge(names.join("、"),short,x,y+1.66*S,Math.max(5.4*S,66*dpr),"#30272b","#f5e0b1");
    }
  }
  if(isoNightReadouts.data!==F) {
    const counts=new Map(),marks=new Map();
    for(const [id,rows] of Object.entries(fcRooms(F))) counts.set(+id,Object.values(rows).reduce((a,b)=>a+b,0));
    for(const m of F.marks||[]) {
      let list=marks.get(m.room);
      if(!list)marks.set(m.room,list=[]);
      if(list.length<4&&!list.some(v=>v.tag===m.tag&&v.off===m.off))list.push(m);
    }
    Object.assign(isoNightReadouts,{data:F,counts,marks});
  }
  if(!selKey&&!fcHover) {
    for (const {r,i} of rooms) {
      const n=isoNightReadouts.counts.get(i);
      if(!n)continue;
      const [x,y]=isoRoomPoint(r,S);
      roomBadge(ui("map_reactions",{n:nf(n)}),ui("map_reactions_short",{n:compactMapNumber.format(n)}),
        x,y+1.66*S,4.8*S,"#302720","#e0cba1");
    }
  }
  for(const {r,i} of rooms) {
    const marks=isoNightReadouts.marks.get(i);
    if(!marks?.length)continue;
    const [x,y]=isoPoint(r.x+2.25,r.y+2.25,S);
    const u=Math.max(4*dpr,Math.min(S*.25,7*dpr));
    marks.forEach((m,j)=>{
      const xx=x+(j-(marks.length-1)/2)*(u+2*dpr);
      ctx.fillStyle=ATC[m.tag]||"#a39286";ctx.fillRect(xx,y,u,u);
      ctx.strokeStyle=m.off?"#e07b68":"#c6a5dd";ctx.lineWidth=dpr;ctx.strokeRect(xx,y,u,u);
      if(m.off)isoSegment([xx,y],[xx+u,y+u],"#ffd7c3",dpr);
    });
  }
  if (prevw && !fcHover) for(const {i,r} of rooms) {
    const p=prevw[i];if(!p?.ok)continue;
    // 这组数字只预演往空位加家具；指向已有家具时，实际动作是升级或试换。
    if(selectedCard?.kind==="furn" && (fullRoom===i || hoverRoom===i && hoverSlot!=null))continue;
    const [x,y]=isoRoomPoint(r,S),width=4.8*S;
    if(p.rows.length)roomBadge(ui("map_new_rows",{n:p.rows.length}),ui("map_new_short",{n:p.rows.length}),x,y+1.43*S,width,"#413824","#ffd36a");
    if(SHOW_NUM&&p.gain)roomBadge(ui("map_income",{n:signedGain(p.gain.delta)}),signedGain(p.gain.delta,true),x,y+1.43*S+15*dpr,width,"#353a32","#e3dcbc");
    if(p.gain?.held!=null&&p.gain.held!==p.gain.was) {
      const s=ui(p.gain.held?"fc_held":"fc_lost");roomBadge(s,s,x,y+1.43*S+30*dpr,width,"#514228","#fff2c9");
    }
  }
  if(placementCue?.kind==="fork" && !fcHover && !drag && now<forkTrafficUntil) {
    const [wx,wy]=wayTile(placementCue.fromRoom,placementCue.room), [x,y]=isoPoint(wx+.5,wy+.5,S);
    ctx.save();
    ctx.globalAlpha=RM ? .8 : Math.min(1,(forkTrafficUntil-now)/520);
    isoDiamond(ctx,x,y,.85*S,null,"#dbc18a",2*dpr);
    ctx.restore();
  }
  if(SHOW_NUM && placementCue?.kind==="fork" && !fcHover && !selKey && !drag && now<forkTrafficUntil) {
    for(const f of placementCue.flow||[]) {
      const [wx,wy]=wayTile(placementCue.fromRoom,f.room),[x,y]=isoPoint(wx+.5,wy+.5,S);
      const n={before:f.before,after:f.after};
      roomBadge(ui("fork_flow_count",n),ui("fork_flow_short",n),x,y,Math.max(3*S,48*dpr),"#384254","#fcf1cc");
    }
  }
}
function drawIsoActor(a,foot,T,now,k,passive=false) {
  const [x,y]=foot, [oldX,oldY]=prev[a.id]||[a.x,a.y];
  const dx=a.x-oldX, dy=a.y-oldY;
  const frame=isoActorFrame(a), cut=lookRect(a,frame);
  const image=IMG[cut?"atlas":"folk-"+(KIND_LOOK[a.kind]||3)];
  if(!image?.naturalWidth)return;
  const [sx,sy,sw,sh]=cut||[frame*image.width/4,0,image.width/4,image.height];
  const h=T*1.04,w=h*sw/sh, step=!RM&&(dx||dy)?T*.07*Math.sin(Math.PI*k):0;
  const flare=hits[a.id],age=flare?now-flare.t:Infinity;
  const lift=!RM && age>=0 && age<180?Math.sin(Math.PI*age/180)*T*.065:0;
  const top=y-h-step-lift;
  const ellipse=(rx,ry,color)=>{ctx.fillStyle=color;ctx.beginPath();ctx.ellipse(x,y,rx,ry,0,0,Math.PI*2);ctx.fill();};
  ellipse(T*.27,T*.105,a.raid?"#904f38":a.foe?"#7d673a":"#322b2a");
  if(!passive && (a.id===selAdv || a.id===placementHighlight?.id || (fcFollow?.day===V.day.no && fcFollow.id===a.id))) {
    ctx.strokeStyle="#ffd77b";ctx.lineWidth=2*dpr;ctx.beginPath();ctx.ellipse(x,y,T*.38,T*.17,0,0,Math.PI*2);ctx.stroke();
  }
  ctx.drawImage(image,sx,sy,sw,sh,Math.round(x-w/2),Math.round(top),Math.round(w),Math.round(h));
  if(passive) return;
  if(!RM && age>=0 && age<65) {
    ctx.globalAlpha=.3;ctx.drawImage(whiteOf(cut?"atlas":"folk-"+(KIND_LOOK[a.kind]||3))||image,sx,sy,sw,sh,x-w/2,top,w,h);ctx.globalAlpha=1;
  }
  const tr=isoViewTransform;
  const l=(x-w/2+tr.e)/dpr,r=(x+w/2+tr.e)/dpr,t=(top+tr.f)/dpr,b=(y+tr.f)/dpr;
  isoActorHitBoxes.set(a.id,[l,t,r,b]);
  advScr[a.id]=[(l+r)/2+cv.offsetLeft,t+cv.offsetTop];
  const selected=a.id===selAdv||a.id===hoverAdv;
  const harm=a.st.filter(([tag])=>HARM.has(tag)), layers=harm.reduce((n,v)=>n+v[1],0);
  const grave=harm.length>=2&&layers>=V.grave_at;
  const inspecting=selected||a.id===barFor;
  let badgeTop=top-8*dpr;
  {
    // 数字尾随在人身后（设计者 12-10）：目标点在走向的反方向，带一点拖拽。
    const tl=isoTally(a,now), S1=T/2;
    if(dx||dy){const ux=dx-dy,uy=(dx+dy)/2,n=Math.hypot(ux,uy)||1;tl.dir=[ux/n,uy/n];}
    const d=tl.dir||[.7,.35], gx=(x-d[0]*T*.62)/S1, gy=(y-d[1]*T*.62-h*.82)/S1;
    const dt=Math.min(100,now-(tl.lt||now));tl.lt=now;
    if(!tl.p||RM)tl.p=[gx,gy];else{const q=1-Math.exp(-dt/140);tl.p[0]+=(gx-tl.p[0])*q;tl.p[1]+=(gy-tl.p[1])*q;}
    const px=tl.p[0]*S1,py=tl.p[1]*S1;
    if(tl.v>0)isoTallyDraw(tl,px,py,now);
    advHead[a.id]=[px,py-6*dpr];
  }
  if(grave) {
    isoPlate(ui("grave_s"),x,badgeTop,"#ffe5d9","#852f29",10);
    badgeTop-=14*dpr;
  }
  if(selected && advName(a)) isoPlate(advName(a),x,badgeTop,"#fff0ce","#221c1f");
  if(a.back) isoPlate(ui("back_mark"),x-w*.62-5*dpr,top+h*.49,"#f1e0ff","#594069");
  if(a.st.length) {
    const u=Math.max(3*dpr,Math.round(T*.085)), left=x+w*.42;
    a.st.forEach(([tag,n],i)=>{
      const sy=top+i*(u+2*dpr);
      ctx.fillStyle="#241b20";ctx.fillRect(left-dpr,sy-dpr,u+2*dpr,u+2*dpr);
      ctx.fillStyle=ATC[tag]||"#a19487";ctx.fillRect(left,sy,u,u);
      if(n>1 && (inspecting||HARM.has(tag))) {
        ctx.font=`700 ${Math.round(8*dpr)}px sans-serif`;ctx.textAlign="left";
        ctx.strokeStyle="#282026";ctx.lineWidth=2*dpr;ctx.strokeText(String(n),left+u+dpr,sy+u);
        ctx.fillStyle="#f6e4cc";ctx.fillText(String(n),left+u+dpr,sy+u);
      }
    });
  }
  if(layers) {
    const pw=Math.max(14*dpr,w*.83), ph=3*dpr;
    const sx=x-pw/2, sy=top-2*dpr;
    ctx.fillStyle="#2b2224";ctx.fillRect(sx-dpr,sy-dpr,pw+2*dpr,ph+2*dpr);
    let previous=0;
    for(const [tag,n] of harm) {
      const next=Math.min(1,(previous+n)/V.grave_at);
      ctx.fillStyle=grave?"#e9684e":ATC[tag]||"#b76452";
      ctx.fillRect(sx+pw*Math.min(1,previous/V.grave_at),sy,pw*(next-Math.min(1,previous/V.grave_at)),ph);
      previous+=n;
    }
  }
  if(a.st.some(([tag])=>tag==="laden")) {
    const bx=x+((frame&1)?-.37:.33)*w,by=top+.6*h,u=Math.max(dpr,T*.035);
    ctx.fillStyle="#483328";ctx.fillRect(bx-u,by,4*u,4*u);
    ctx.fillStyle="#dfae57";ctx.fillRect(bx,by+u,2*u,2*u);
  }
}
function isoFurn(room,ri,f,slot,foot,T,now,passive=false) {
  const [x,y]=foot,unit=Math.max(dpr,T*.024);
  const landing=landings.find(m=>m.room===ri&&m.slot===slot&&m.card===f.id);
  const slotHit=jolts[ri+":"+slot],roomHit=jolts[ri];
  const hitAt=Math.max(slotHit?.t??-Infinity,roomHit?.slot===slot?roomHit.t:-Infinity);
  const age=now-hitAt;
  const fall=landing && !landing.upgrade && !RM && speed<16 ? Math.max(0,1-(now-landing.at)/200)**2*T*.65:0;
  const active=!RM && age>=0 && age<200?Math.sin(Math.PI*age/200):0;
  const size=(f.id==="spikes" ? .81 : .86)*T;
  isoDiamond(ctx,x,y+.015*T,.23*T,"#423a36");
  const off=room.off.find(o=>(FURN_ATTRS[f.id]||[]).includes(o.tag));
  ctx.save();
  if(off) ctx.globalAlpha=.45;
  const centerY=y-size*.34-fall-active*T*.06;
  drawFurn(f.id,x,centerY,size);ctx.restore();
  if(passive) return;
  // 命中随落牌移动；裁掉图集周围的留白，避免相邻槽位抢走点击。
  isoPickBox("furn",ri,slot,x-size*.36,centerY-size*.37,size*.72,size*.74);
  if(off) {
    const l=[x+size*.14,y-size*.45],r=[x+size*.36,y-size*.64];
    isoSegment(l,r,"#33262a",4*dpr);isoSegment(l,r,"#e59c80",2*dpr);
  }
  const mob=room.mobs?.[slot];if(mob) {
    if(mob.down!=null)isoPlate(ui("mob_down",{s:secsOf(mob.down)}),x,y-size*.78,"#bab0a6","#31282b");
    else pips(x,y-size*.83,mob.hp,Math.max(mob.hp,CT.mobs?.[f.id]?.hp||1),T*.65,"#da8a6c");
  } else if(f.lv>1) {
    ctx.font=`700 ${Math.round(9*dpr)}px sans-serif`;ctx.textAlign="center";
    ctx.strokeStyle="#2c2426";ctx.lineWidth=2*unit;ctx.strokeText(String(f.lv),x+size*.28,y-size*.4);
    ctx.fillStyle="#ffe39c";ctx.fillText(String(f.lv),x+size*.28,y-size*.4);
  }
}
function drawIsoSpikeStrike(m,source,foot,T,now) {
  // Only the front teeth cross the actor's boots. The base stays attached to the real source slot.
  const age=now-m.at, fast=RM || speed>=16, span=fast?150:285;
  if(age<0 || age>=span)return;
  const phase=age/span, raise=fast ? .83 : Math.min(1,phase/.27)*Math.min(1,(1-phase)/.49);
  const u=Math.max(dpr,Math.round(T*.032));
  const sx=source[0],sy=source[1], x=foot[0],y=foot[1];
  const side=sx>x?1:-1;
  const teeth=(cx,cy,scale)=>{
    for(let i=0;i<3;i++){
      const px=cx+(i-1)*T*.113*scale,py=cy+(i%2)*u, height=(i===1 ? .31 : .23)*T*raise*scale;
      isoPolygon(ctx,[[px-2*u,py],[px-u,py-height],[px+2*u,py]],"#556071","#28252c",u);
      isoPolygon(ctx,[[px-u,py-height],[px+2*u,py],[px,py-u]],"#dfe6de");
    }
  };
  teeth(sx,sy+.045*T,1);
  if(Math.hypot(x-sx,y-sy)>T*.32) {
    // Short moving glints connect plate and impact even when the actor is between two floor cells.
    for(let j=0;j<3;j++){
      const p=fast?(j+1)/4:Math.max(0,Math.min(1,phase*2.7-j*.18));
      const gx=sx+(x-sx)*p,gy=sy+(y-sy)*p;
      ctx.fillStyle=j?"#9a9fa6":"#f4d78b";ctx.fillRect(Math.round(gx),Math.round(gy),3*u,u);
    }
  }
  const toeX=x+side*.14*T,toeY=y+.10*T;
  teeth(toeX,toeY,.72);
  if(raise>.45) for(const [dx,dy] of [[.13,-.2],[.20,-.06],[.11,.07]])
    isoSegment([toeX+side*dx*T*.52,toeY+dy*T*.55],[toeX+side*dx*T,toeY+dy*T],"#ffe59c",1.5*u);
}
function isoBattle(now,S,feet,front) {
  const T=2*S,short=RM||speed>=16;
  if(NIGHT()&&fcHover)return;
  for(const m of reactionMarks){
    const r=V.rooms[m.room], age=now-m.at;
    if(!m.started||age<0||age>(short?155:290)||!r || m.slot==null || r.furn[m.slot]?.id!==m.card)continue;
    const source=isoPoint(m.sx,m.sy,S);
    if(!isoVisible(source,T))continue;
    const realFoot=m.tx!=null&&m.ty!=null?isoPoint(m.tx,m.ty,S):null;
    const actor=feet.get(m.id);
    const foot=actor&&realFoot&&Math.hypot(actor[0]-realFoot[0],actor[1]-realFoot[1])<T*.7?actor:realFoot;
    const isSpike=m.card==="spikes" && m.trail==="blade";
    if(front) { if(isSpike&&foot)drawIsoSpikeStrike(m,source,foot,T,now);continue; }
    const style=trailStyles[m.trail]||trailStyles.relay;
    isoDiamond(ctx,source[0],source[1],T*.31,null,style.light,Math.max(dpr,T*.025));
    if(!foot || isSpike || RM)continue;
    const p=Math.min(1,age/(short?80:155));
    for(let q=0;q<(short?1:3);q++){
      const f=Math.max(0,p-q*.12),u=source[0]+(foot[0]-source[0])*f;
      const v=source[1]+(foot[1]-source[1])*f-T*(.12+Math.sin(Math.PI*f)*style.arc+.20*f);
      trailPixel(style,u,v,Math.max(dpr,Math.round(T/30)));
    }
  }
}
function isoLandingMarks(now,S){
  const short=RM||speed>=16,span=short?280:520;
  landings=landings.filter(m=>{
    if(!m.upgrade)return now-m.at<span;
    const r=V.rooms[m.room],placed=m.slot===null ? r?.rtype : r?.furn[m.slot];
    return now-m.at<1450 && placed?.id===m.card && placed.lv===m.upgrade;
  });
  if(fcHover || drag?.moved)return;
  for(const m of landings){
    if(m.slot!=null && V.rooms[m.room]?.furn[m.slot]?.id!==m.card)continue;
    const [x,y]=isoPoint(m.x,m.y,S),p=(now-m.at)/span;
    if(m.upgrade) {
      if(m.slot===null)isoRoomRing(V.rooms[m.room],S,"#b0eb86");
      else isoDiamond(ctx,x,y,.91*S,"#93d26944","#b0eb86",2.5*dpr);
      continue;
    }
    isoDiamond(ctx,x,y,S*(short ? .78 : .46+.55*Math.sin(Math.PI*p)),null,"#e7c176",2*dpr);
    if(!short)for(const sign of [-1,1]){ctx.fillStyle="#c8a976";ctx.fillRect(x+sign*S*(.65+p*.5),y-.3*S*Math.sin(Math.PI*p),3*dpr,2*dpr);}
  }
}
function isoPlacementMark(mark,S,now) {
  const r=V.rooms[mark.room],from=V.rooms[mark.fromRoom];
  if(!r && !mark.position)return;
  const p=r?isoRoomPoint(r,S):isoPoint(mark.position[0]+.5,mark.position[1]+.5,S);
  if(r)isoRoomRing(r,S,"#ffdf90");
  if(from&&r&&mark.kind==="fork"){
    const start=isoRoomPoint(from,S), dx=p[0]-start[0],dy=p[1]-start[1],len=Math.hypot(dx,dy),ux=dx/len,uy=dy/len;
    const head=[start[0]+dx*.7,start[1]+dy*.7];
    isoSegment([start[0]+dx*.31,start[1]+dy*.31],head,"#ffe095",3*dpr);
    isoPolygon(ctx,[head,[head[0]-ux*S*.38-uy*S*.24,head[1]-uy*S*.38+ux*S*.24],[head[0]-ux*S*.38+uy*S*.24,head[1]-uy*S*.38-ux*S*.24]],"#ffe095");
  }
  roomBadge(mark.badge,mark.badge,p[0],p[1]+1.78*S,Math.max(5*S,80*dpr),"#674820","#fff5d7");
}
// 岩屑只烘焙一次，镜头平移时让纹理跟着地面移动。
function drawIsoBackdrop() {
  const left=-isoViewTransform.e, top=-isoViewTransform.f;
  const tint=NIGHT()?"#211e29":"#2d252a";
  ctx.fillStyle=tint;ctx.fillRect(left,top,cv.width,cv.height);
  const side=Math.max(128,Math.round(256*dpr));
  if (drawIsoBackdrop.side!==side) {
    const tile=document.createElement("canvas");tile.width=tile.height=side;
    const g=tile.getContext("2d"), pitch=side/5;
    for (let x=0;x<5;x++) for(let y=0;y<5;y++) {
      const h=hsh(x,y,3);
      g.fillStyle=h<.5?"#30292c":"#322b30";
      g.fillRect(Math.round((x+h*.83)*pitch),Math.round((y+hsh(x,y,7)*.88)*pitch),Math.ceil(2*dpr),Math.ceil(dpr));
    }
    drawIsoBackdrop.pattern=ctx.createPattern(tile,"repeat"); drawIsoBackdrop.side=side;
  }
  ctx.fillStyle=drawIsoBackdrop.pattern;ctx.fillRect(left,top,cv.width,cv.height);
}
// 土层：挖开的房和能挖的地块连成一块有厚度的土方，房间和通道挖在里面；挖得越多土方越大。
const SOIL_DEPTH = 1.15; // 侧面厚度，以格宽 T 计
function soilRect() {
  let x0=Infinity,y0=Infinity,x1=-Infinity,y1=-Infinity;
  for (const r of V.rooms) { if (!r.usable && !r.can_dig) continue; x0=Math.min(x0,r.x); y0=Math.min(y0,r.y); x1=Math.max(x1,r.x+3); y1=Math.max(y1,r.y+3); }
  const [ex,ey]=isoEntrance();
  x0=Math.min(x0,ex-1); y0=Math.min(y0,ey-.5);
  return [x0-.7,y0-.4,x1+.7,y1+.7];
}
// 以菱形半宽为单位的外框，给镜头和背景层缓存用。
function soilBounds() {
  const [x0,y0,x1,y1]=soilRect(), pts=[[x0,y0],[x1,y0],[x1,y1],[x0,y1]].map(([x,y])=>isoPoint(x,y,1));
  return {left:Math.min(...pts.map(p=>p[0])), right:Math.max(...pts.map(p=>p[0])),
    top:Math.min(...pts.map(p=>p[1])), bottom:Math.max(...pts.map(p=>p[1]))+SOIL_DEPTH*2};
}
// 土的纹理只随可挖地界变化；两层、所有镜头倍率共用一张有限尺寸的底图。
let soilPicture=null;
function isoSoil(S) {
  const rect=soilRect(), key=[V.entry,dpr,...rect].join(",");
  if(soilPicture?.key!==key) {
    const bounds=soilBounds(), w=bounds.right-bounds.left, h=bounds.bottom-bounds.top;
    const unit=Math.min(32,1200/w,900/h), pad=Math.ceil(dpr*2);
    const canvas=document.createElement("canvas");
    canvas.width=Math.ceil(w*unit)+pad*2; canvas.height=Math.ceil(h*unit)+pad*2;
    const g=canvas.getContext("2d");
    const left=bounds.left-pad/unit, top=bounds.top-pad/unit;
    g.translate(-left*unit,-top*unit);
    paintSoil(g,unit,rect);
    soilPicture={key,canvas,left,top,unit};
  }
  const {canvas,left,top,unit}=soilPicture;
  ctx.drawImage(canvas,left*S,top*S,canvas.width*S/unit,canvas.height*S/unit);
}
function paintSoil(g,S,[x0,y0,x1,y1]) {
  const T=2*S, d=SOIL_DEPTH*T;
  const N=isoPoint(x0,y0,S), E=isoPoint(x1,y0,S), Sx=isoPoint(x1,y1,S), W=isoPoint(x0,y1,S);
  const down=p=>[p[0],p[1]+d];
  // 两个侧面：左前（西→南）、右前（南→东），越往下越暗，画几道土层线。
  isoPolygon(g,[W,Sx,down(Sx),down(W)],"#2a1f19");
  isoPolygon(g,[Sx,E,down(E),down(Sx)],"#211913");
  g.save(); g.lineWidth=Math.max(1,dpr);
  for (const [f,c] of [[.3,"#3a2b21"],[.58,"#1d1510"],[.82,"#33261d"]]) {
    g.strokeStyle=c; g.beginPath();
    g.moveTo(W[0],W[1]+d*f); g.lineTo(Sx[0],Sx[1]+d*f); g.lineTo(E[0],E[1]+d*f); g.stroke();
  }
  // 侧面上零星的石块。
  for (let i=0;i<28;i++) {
    const t=hsh(i,1,11), f=.15+.75*hsh(i,2,13), left=t<.5, a=left?W:Sx, b=left?Sx:E, u=left?t*2:(t-.5)*2;
    const x=a[0]+(b[0]-a[0])*u, y=a[1]+(b[1]-a[1])*u+d*f;
    g.fillStyle=hsh(i,3,17)<.5?"#46362a":"#5a4838";
    g.fillRect(Math.round(x),Math.round(y),Math.ceil(T*.07),Math.ceil(T*.035));
  }
  g.restore();
  // 顶面：深色夯土，边上一道亮边。
  isoPolygon(g,[N,E,Sx,W],"#3a2d24","#5b4533",1.5*dpr);
  g.save();
  for (let x=Math.ceil(x0);x<x1;x++) for (let y=Math.ceil(y0);y<y1;y++) {
    for (let j=0;j<2;j++) {
      const h=hsh(x,y,21+j); if (h<.35) continue;
      const [px,py]=isoPoint(x+hsh(x,y,31+j),y+hsh(x,y,41+j),S);
      g.fillStyle=h<.7?"#47372b":"#2f241d";
      g.fillRect(Math.round(px),Math.round(py),Math.ceil(T*.06),Math.ceil(T*.03));
    }
  }
  g.restore();
}
function drawLinkArcs(now,S) {
  linkArcs=linkArcs.filter(a=>now-a.t<720);
  if(!linkArcs.length)return;
  ctx.save();
  for(const a of linkArcs){
    const r=V.rooms[a.room]; if(!r||!r.usable)continue;
    const f=(now-a.t)/720, p0=isoPoint(a.ax,a.ay,S), p1=isoPoint(a.bx,a.by,S);
    const mx=(p0[0]+p1[0])/2, my=(p0[1]+p1[1])/2-S*.55;
    ctx.globalAlpha=f<.25 ? f/.25 : 1-(f-.25)/.75;
    ctx.strokeStyle=a.c||"#ffd97a"; ctx.lineWidth=2.5*dpr;
    ctx.beginPath(); ctx.moveTo(p0[0],p0[1]); ctx.quadraticCurveTo(mx,my,p1[0],p1[1]); ctx.stroke();
    const t=Math.min(1,f*1.8), it=1-t;
    const gx=it*it*p0[0]+2*it*t*mx+t*t*p1[0], gy=it*it*p0[1]+2*it*t*my+t*t*p1[1];
    ctx.fillStyle="#fff6d0"; ctx.fillRect(Math.round(gx-2.5*dpr),Math.round(gy-2.5*dpr),5*dpr,5*dpr);
  }
  ctx.restore();
}
function drawTallySparks(now) {
  tallySparks=tallySparks.filter(s=>now-s.t<s.ttl);
  if(!tallySparks.length)return;
  ctx.save();
  for(const s of tallySparks){
    const dt=(now-s.t)/16, f=(now-s.t)/s.ttl;
    const x=s.x+s.vx*dt*dpr*2.2, y=s.y+(s.vy*dt+.06*dt*dt)*dpr*2.2;
    const u=Math.max(dpr,(1-f)*3.2*dpr);
    ctx.globalAlpha=1-f; ctx.fillStyle=s.c||"#ffe49c";
    ctx.fillRect(Math.round(x-u/2),Math.round(y-u/2),Math.ceil(u),Math.ceil(u));
  }
  ctx.restore();
}
function drawSettleBursts(now,S) {
  settleBursts=settleBursts.filter(b=>now-b.t<1250);
  if(!settleBursts.length)return;
  ctx.save();
  for(const b of settleBursts){
    const age=now-b.t, f=age/1250;
    const [u,v]=isoPoint(b.x,b.y,S);
    const big=b.total>=Math.max(20,(V.best||0)*.5)||b.endX>1||b.record;
    const ink=tallyInk(b.total);
    if(!RM && age<340) {
      const rp=age/340, rad=S*(.35+rp*(big ? 1.25 : .8));
      ctx.globalAlpha=(1-rp)*(big ? .8 : .45);
      isoDiamond(ctx,u,v,rad,null,b.record?"#fff1b8":ink,(big?2.5:1.5)*dpr);
    }
    const pop=RM ? 1 : age<130 ? 1.7-.7*(1-Math.pow(1-age/130,3)) : 1;
    const rise=RM ? 0 : Math.pow(f,.65)*S*1.15;
    const fs=Math.min(34,(big ? 16 : 13)+5.2*Math.log10(b.total+1));
    const yy=v-S*.95-rise;
    ctx.globalAlpha=age<820 ? 1 : Math.max(0,1-(age-820)/430);
    ctx.textAlign="center"; ctx.lineJoin="round";
    ctx.font=`900 ${Math.round(fs*pop*dpr)}px "Noto Sans SC",sans-serif`;
    const main="+"+nf(b.total);
    if(big){ctx.shadowColor=b.total>=200?"#ff6835":ink;ctx.shadowBlur=12*dpr;}
    ctx.lineWidth=(big?5:4)*dpr; ctx.strokeStyle=b.total>=2000?"#b8361f":"#120d0c";
    ctx.strokeText(main,u,yy);
    ctx.shadowBlur=0; ctx.fillStyle=ink; ctx.fillText(main,u,yy);
    if(age<150 && !RM){ctx.globalAlpha*=(1-age/150)*.75;ctx.fillStyle="#fff";ctx.fillText(main,u,yy);}
    const tag=b.record ? ui("settle_record")
      : (b.endX>1 || b.mult>1) ? (b.endX>1 ? ui("settle_formula",{base:nf(b.base),mult:nf(b.mult),end:nf(b.endX)}) : nf(b.base)+"×"+nf(b.mult)) : "";
    if(tag) {
      ctx.globalAlpha=age<760 ? .95 : Math.max(0,1-(age-760)/380);
      isoPlate(tag,u,yy-fs*pop*dpr*.92-6*dpr,b.record?"#fff4c2":"#f4dfac",b.record?"#7a311e":"#241b1a",10);
    }
  }
  ctx.restore();
}
// 空闲夜晚的地下层没有走动的人。连同命中框烘在同一像素比例，平移只改变投影原点。
// 选择、预演和正在演出的帧继续直接绘制，保证遮挡、落牌及鼠标悬停与当帧一致。
const nightPicture={canvas:document.createElement("canvas")};
function canReuseNight(now) {
  if(!NIGHT() || V.advs.length || shake>0 || Z!==Zt || pan?.ids.size>1 || drag || selKey || fcHover ||
     selRoom!=null || hoverRoom!=null || peekRoom!=null || digArm!=null || selEdge || fullRoom!=null ||
     fullSource || bossMove!=null || activeRaidTarget!=null || prevw || placementHighlight || now<forkTrafficUntil) return false;
  if(layerChromeAlpha(now)<1 || landings.length || reactionMarks.length || linkArcs.length ||
     settleBursts.length || tallySparks.length) return false;
  return !Object.values(flashes).some(t=>now-t<500) && !Object.values(bossHit).some(t=>now-t<260) &&
         !Object.values(jolts).some(hit=>now-hit.t<200);
}
function drawIsoDungeon(now,S,k,passive=false) {
  if(passive || !canReuseNight(now)) {paintDungeon(now,S,k,passive);return;}
  const pic=nightPicture, main=ctx, view=main.getTransform(), tile=pic.canvas;
  const x=Math.round(view.e), y=Math.round(view.f);
  // 给平移留出余量。大地图也只占一个视口加四边余量。
  const pad=Math.ceil(Math.min(cv.width,cv.height)*.22), w=cv.width+2*pad,h=cv.height+2*pad;
  if(w*h>4*1024*1024) {paintDungeon(now,S,k,false);return;}
  const dx=x-pic.x, dy=y-pic.y;
  if(pic.view!==V || pic.scale!==S || pic.dpr!==dpr || pic.art!==mapArtRevision ||
     pic.coach!==coachRoom || w!==tile.width || h!==tile.height || Math.abs(dx)>pad || Math.abs(dy)>pad) {
    if(tile.width!==w)tile.width=w;
    if(tile.height!==h)tile.height=h;
    const start=isoObjects.length;
    try {
      ctx=tile.getContext("2d");
      ctx.setTransform(1,0,0,1,0,0);ctx.clearRect(0,0,w,h);ctx.translate(x+pad,y+pad);
      paintDungeon(now,S,k,false);
    } finally {ctx=main;isoViewTransform=view;}
    Object.assign(pic,{view:V,scale:S,dpr,art:mapArtRevision,coach:coachRoom,x,y,boxes:isoObjects.splice(start)});
  }
  const left=x-pic.x-pad, top=y-pic.y-pad;
  main.drawImage(tile,-left,-top,cv.width,cv.height,-view.e,-view.f,cv.width,cv.height);
  for(const box of pic.boxes) isoObjects.push({...box,left:box.left+left/dpr,right:box.right+left/dpr,
    top:box.top+top/dpr,bottom:box.bottom+top/dpr});
}
function paintDungeon(now,S,k,passive) {
  const T=2*S, rooms=[], unopened=[], layer=[], feet=new Map(), doors=new Set();
  const chromeAlpha=passive ? 1 : layerChromeAlpha(now);
  isoViewTransform=ctx.getTransform();
  ctx.save();ctx.imageSmoothingEnabled=false;
  isoSoil(S);
  for(let i=0;i<V.rooms.length;i++){
    const r=V.rooms[i];if(!r.usable&&!r.can_dig)continue;
    const p=isoRoomPoint(r,S);if(!isoVisible(p,T))continue;
    (r.usable?rooms:unopened).push({r,i,p});
  }
  if(!passive) { ctx.save(); ctx.globalAlpha*=chromeAlpha; for(const {r,i} of unopened)isoDigLot(r,i,S); ctx.restore(); }
  const pass=selCard()?.kind==="pass";
  for(const [a,b] of V.adj) {
    const [x,y]=wayTile(a,b), p=isoPoint(x+.5,y+.5,S);
    doors.add(x+","+y);
    if(!isoVisible(p,T))continue;
    isoFloorTile(ctx,...p,T,"cobble",(a+b)%3);
    const e=edgeOf(a,b);
    if(e) {
      const ink=ATC[e.attrs?.[0]]||"#ae9e88";
      isoDiamond(ctx,...p,.86*S,ink+"44",ink,1.5*dpr);
      layer.push({y:p[1],draw:()=>drawFurn(e.id,p[0],p[1]-.24*T,T*.68)});
    }
    if(!passive && (pass || selEdge?.[0]===a && selEdge?.[1]===b || peekRoom==="w"+a+"-"+b))
      isoDiamond(ctx,...p,.98*S,null,"#ffe2a1",2*dpr);
  }
  const [ex,ey]=isoEntrance();doors.add(Math.floor(ex)+","+Math.floor(ey));
  rooms.sort((a,b)=>a.p[1]-b.p[1]);
  const sel=selCard(), held=drag?.moved ? hoverRoom : fullRoom;
  const swapMode=sel?.kind==="furn" || fullSource || drag?.src?.kind==="map";
  const bossSrc=hoverRoom!=null&&V.rooms[hoverRoom]?.boss?hoverRoom:selRoom;
  const range=V.rooms[bossSrc]?.boss?.range||[];
  for(const {r,i,p:[x,y]} of rooms) {
    const west=doors.has((r.x-1)+","+(r.y+1)),north=doors.has((r.x+1)+","+(r.y-1));
    const img=isoRoomPicture(isoRoomMaterial[r.rtype?.id]||"flag",west,north,i%3);
    ctx.drawImage(img,Math.round(x-100*T/64),Math.round(y-80*T/64),Math.round(img.width*T/64),Math.round(img.height*T/64));
    let color=null,fill=null;
    const isFull=r.furn.length>=r.slots;
    if(r.on.some(o=>o.tag==="fire"))fill="#e07f392f";
    else if(r.on.some(o=>o.tag==="death"))fill="#a589cc2f";
    if(sel && !prevw?.[i]?.ok && sel.kind!=="foe" && sel.kind!=="pass" && !(sel.kind==="furn" && isFull))fill="#1a172066";
    if(flashes[i]!=null && now-flashes[i]<500)color=flashC[i]||"#ffdc78";
    if(prevw?.[i]?.ok)color="#d9ba77";
    else if(sel?.kind==="furn" && isFull)color="#a98a54";
    if(range.includes(i))color="#b993b0";
    if(i===activeRaidTarget || i===bossMove)color="#e88865";
    if(i===selRoom || i===coachRoom || prevw?.[i]?.ok && prevw[i].rows.length)color="#e7bc6d";
    if(i===hoverRoom || i===peekRoom || i===fullRoom)color="#f4e3bd";
    const placement=i===hoverRoom && !fullSource ? handPlacement(sel,r,hoverSlot) : null;
    if(placement==="stack" && sel.kind==="room"){ color="#b0eb86";fill="#93d26924"; }
    if(!passive && (color||fill))isoRoomRing(r,S,color,fill);
    for(let q=0;q<r.slots;q++){
      const [fx,fy]=slotPos(q,r.slots),foot=isoPoint(r.x+fx,r.y+fy,S);
      if(q>=r.furn.length){
        if(!passive && (sel||hoverRoom===i||selRoom===i))isoDiamond(ctx,...foot,T*.19,null,"#ad9e80",dpr);
        continue;
      }
      const f=r.furn[q];
      const upgrade=placement==="stack" && sel.kind==="furn" && hoverSlot===q;
      const targetSlot=(fullRoom===i && replacement?.slot===q) || (hoverRoom===i && hoverSlot===q && swapMode);
      if(!passive && (targetSlot || ((held===i || (sel?.kind==="furn" && hoverRoom===i)) && isFull && swapMode))) {
        const pulse=RM ? 1 : .92+.08*Math.sin(now/120);
        const fill=upgrade ? "#93d26955" : targetSlot ? "#ffd36a2c" : null;
        const stroke=upgrade ? "#b0eb86" : targetSlot ? "#fff2b2" : "#ffd36a";
        isoDiamond(ctx,...foot,T*(targetSlot ? .44 : .37)*pulse,fill,stroke,(targetSlot?2.5:1.8)*dpr);
      }
      layer.push({y:foot[1],draw:()=>isoFurn(r,i,f,q,foot,T,now,passive)});
    }
    if(r.boss){
      const b=r.boss, [bx,by]=isoPoint(r.x+1.48,r.y+1.29,S);
      layer.push({y:by,draw:()=>{
        drawBoss(b.id,bx,by-.46*T,T*.97,b.down,bossHit[i],now);
        if(passive) return;
        pips(bx,by-T*1.0,b.hp,b.max_hp,T*.76,"#ed8055");
        if(i===selRoom || i===hoverRoom)isoPlate(ui("lv",{n:b.lv}),bx,by-T*1.12,"#ffdb8f","#32272c");
        if(b.quiet)isoPlate("?",bx+T*.34,by-.78*T,"#e1c6f5","#342839");
      }});
    }
    if(passive) continue;
    const inspected=i===selRoom || i===hoverRoom;
    if(inspected) {
      const [ux,uy]=isoPoint(r.x+2.42,r.y+.46,S);
      const tags=[...new Set([...(r.attrs||[]),...r.on.map(o=>o.tag),...r.off.map(o=>o.tag)])];
      tags.slice(0,6).forEach((tag,n)=>{
        const off=r.off.some(o=>o.tag===tag), on=r.on.some(o=>o.tag===tag);
        const dot=4*dpr,dx=ux+(n-(Math.min(tags.length,6)-1)/2)*7*dpr;
        ctx.fillStyle=ATC[tag]||"#8e827f";ctx.fillRect(dx,uy,dot,dot);
        if(off)isoSegment([dx-dpr,uy-dpr],[dx+dot+dpr,uy+dot+dpr],"#ec9778",dpr);
        else if(on){ctx.strokeStyle="#d0a9ea";ctx.lineWidth=dpr;ctx.strokeRect(dx-dpr,uy-dpr,dot+2*dpr,dot+2*dpr);}
      });
      if(r.under?.length) {
        r.under.forEach((ri,j)=>{
          const boss=V.rooms[ri]?.boss;
          if(boss)isoCrown(ux+j*9*dpr,uy-8*dpr,10*dpr,BOSS_C[boss.id]||"#aa7b79");
        });
      }
    }
    if(r.relic){const [u,v]=isoPoint(r.x+.5,r.y+.45,S);isoDiamond(ctx,u,v,.13*T,"#ead69f","#6d5337",dpr);}
    if(r.stock>0){const [u,v]=isoPoint(r.x+2.6,r.y+1.15,S);for(let j=0;j<Math.min(6,r.stock);j++){ctx.fillStyle="#dfbb69";ctx.fillRect(u+j*2*dpr,v-dpr,1.5*dpr,3*dpr);}}
    const label=ui("room_tag",{n:r.no})+(r.rtype?" · "+CN(r.rtype.id)+(r.rtype.lv>1?" "+r.rtype.lv:""):"");
    if(T>=33*dpr || i===selRoom || i===hoverRoom) {
      ctx.save(); ctx.globalAlpha*=chromeAlpha;
      const [lx,ly]=isoPoint(r.x+.29,r.y+.38,S);
      isoPlate(label,lx,ly-.78*T,"#e5d2b1","#302924",10);
      ctx.restore();
    }
    if(i===V.lord){
      const [u,v]=isoPoint(r.x+.2,r.y+1.15,S);isoCrown(u,v-.55*T,.43*T);
      isoPickBox("lord",i,null,u-.28*T,v-.85*T,.56*T,.41*T);
    }
  }
  isoStairs(S,passive);
  if(!passive) {isoRoutes(S,now);isoLandingMarks(now,S);drawLinkArcs(now,S); }
  for(const a of V.advs){
    const [oldX,oldY]=prev[a.id]||[a.x,a.y],gx=oldX+(a.x-oldX)*k+.5,gy=oldY+(a.y-oldY)*k+.5;
    if(isSurfaceStep(gy-.5))continue;
    const foot=isoPoint(gx,gy,S);if(!isoVisible(foot,T))continue;
    feet.set(a.id,foot);
    layer.push({y:foot[1]+dpr,draw:()=>drawIsoActor(a,foot,T,now,k,passive)});
  }
  if(!passive) isoBattle(now,S,feet,false);
  layer.sort((a,b)=>a.y-b.y);
  for(const item of layer)item.draw();
  if(!passive) {
    isoBattle(now,S,feet,true);
    drawTallySparks(now);
    drawSettleBursts(now,S);
    isoRouteStops(S);
    for(const m of landings) if(m.upgrade) {
      const [x,y]=isoPoint(m.x,m.y,S);
      isoPlate(ui("lv_up_s",{n:m.upgrade}),x,y-1.52*S,"#e4ffcc","#365231",11);
    }
    ctx.save(); ctx.globalAlpha*=chromeAlpha;
    isoNightReadouts(now,S,rooms,sel);
    if(placementHighlight)isoPlacementMark(placementHighlight,S,now);
    ctx.restore();
  }
  ctx.restore();
}
