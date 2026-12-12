// 地块以两层共用的楼梯为原点。固定地契与人物的真实进城横路分开绘制。
const surfaceLots = {
  smithy: [-5.65, -.85],
  tavern: [-3, -3],
  guild: [.45, -4.35],
};
const surfaceCrop = {
  grass:[5,39,64,31], meadow:[5,39,64,31], cobble:[5,39,64,31], stone:[5,39,64,31],
  oak:[33,31,61,80], pine:[19,32,36,51], keg:[16,32,32,32], board:[25,26,23,34],
  anvil:[21,37,28,22], lantern:[30,17,14,40], bush:[20,39,27,24], barrel:[27,33,20,26],
  forge:[14,20,37,46], flowers:[25,42,16,18],
};
const surfaceSigns = new Map();
let surfaceScene = null;
function isoSurfaceBounds() { return {left:-9.05,top:-8.7,right:8.1,bottom:2.9}; }

function syncMapLayerUI() {
  const btn = $("layer-btn"), menu = $("layer-menu");
  $("board").dataset.mapLayer = mapLayer;
  const hint=ui(matchMedia("(pointer:coarse)").matches ? "map_layer_swipe" : "map_layer_wheel");
  menu.setAttribute("aria-label",ui("map_layers"));
  btn.textContent = ui("map_"+mapLayer);
  btn.title = hint; btn.setAttribute("aria-description",hint);
  if (!btn.onclick) {
    btn.onclick = e => { e.stopPropagation(); layerMenu(menu.hidden); };
    document.addEventListener("pointerdown", e => { if (!menu.hidden && !$("map-layers").contains(e.target)) layerMenu(false); });
    document.addEventListener("keydown", e => { if (e.key === "Escape" && !menu.hidden) layerMenu(false); });
  }
  for (const b of menu.children) {
    if (!b.onclick) b.onclick = () => { layerMenu(false); setMapLayer(b.dataset.layer); };
    b.textContent = ui("map_"+b.dataset.layer);
    b.setAttribute("aria-selected",String(mapLayer === b.dataset.layer));
  }
}
function layerMenu(open) {
  const btn = $("layer-btn"), menu = $("layer-menu");
  menu.hidden = !open; btn.setAttribute("aria-expanded",String(open));
}
function surfaceStamp(g, id, x, y, w, h) {
  const image = IMG["surface-"+id];
  if (image?.complete && image.naturalWidth) g.drawImage(image,...surfaceCrop[id],x,y,w,h);
}
function surfaceProp(g, id, x, y, height, S) {
  const h = height*S, w = h*surfaceCrop[id][2]/surfaceCrop[id][3];
  surfaceStamp(g,id,(x-y)*S-w/2,(x+y)*S/2-h,w,h);
}
function surfacePoly(g, color, pts) {
  g.fillStyle = color; g.beginPath();
  pts.forEach(([x,y],i) => i ? g.lineTo(x,y) : g.moveTo(x,y));
  g.closePath(); g.fill();
}

// 屋瓦、山墙和梁柱共用一个局部坐标系，酒桶、砧台、布告板采用现有城镇原画。
function surfaceHouse(g,id,x,y,S) {
  const smith = id === "smithy", hall = id === "guild";
  const a = hall ? 1.04 : 1.13, b = smith ? .69 : .83, eave = smith ? .92 : 1.13, ridge = eave+(hall ? .95 : .81);
  const roof = smith ? ["#384d5e","#60778b","#8b9da6"] : hall ? ["#345852","#557b68","#89a084"] : ["#8a4137","#b85743","#ef9873"];
  const p = (u,v,z) => [Math.round((x-y+u-v)*S),Math.round(((x+y+u+v)/2-z)*S)];
  const poly = (color,world) => surfacePoly(g,color,world.map(q=>p(...q)));
  const beam = (color,width,...world) => {
    g.beginPath(); g.strokeStyle=color; g.lineWidth=width*S;
    world.map(q=>p(...q)).forEach(([u,v],i)=>i?g.lineTo(u,v):g.moveTo(u,v)); g.stroke();
  };
  const wall = (color,u0,u1,z0,z1,side=false) => {
    const q = side ? (u,z)=>[a,u,z] : (u,z)=>[u,b,z];
    poly(color,[q(u0,z0),q(u1,z0),q(u1,z1),q(u0,z1)]);
  };
  poly("#403b36",[[-a,b,0],[a,b,0],[a,-b,0],[a+.15,-b+.15,0],[a+.18,b+.15,0],[-a,b+.17,0]]);
  wall(smith?"#b3a086":"#d5b890",-a,a,0,eave);
  wall(smith?"#81776e":"#a18a72",-b,b,0,eave,true);
  wall("#776b62",-a,a,0,.18); wall("#5e5756",-b,b,0,.18,true);
  wall("#554439",-a,a,.24,.31); wall("#554439",-a,a,eave-.08,eave);
  for (const u of [-a,-.48,.31,a-.06]) wall("#574336",u,u+.07,.18,eave);
  for (const v of [-b,-.07,b-.07]) wall("#644e3e",v,v+.07,.16,eave,true);
  for (const [u0,u1] of [[-.98,-.55],[.41,.91]]) {
    beam("#735a44",.052,[u0,b,.34],[u1,b,eave-.08]);
  }
  wall("#513d32",-.34,.19,.05,.89);
  wall("#815a39",-.28,.13,.07,.82);
  for (const u of [-.19,-.07,.05]) wall("#664832",u,u+.018,.06,.8);
  wall("#e8b94f",.04,.10,.39,.45);
  for (const [u,side] of [[-.85,false],[.55,false],[-.52,true],[.16,true]]) {
    wall("#483e39",u-.045,u+.34,.39,.88,side);
    wall("#ffd38b",u,u+.29,.45,.82,side);
    wall("#72564b",u+.12,u+.155,.43,.83,side);
    wall("#796049",u,u+.29,.61,.65,side);
  }
  // 屋脊沿 x 轴，下方可见三角山墙。
  poly("#c5af89",[[a,-b,eave],[a,b,eave],[a,0,ridge]]);
  beam("#604a40",.075,[a,-b,eave],[a,0,ridge],[a,b,eave]);
  beam("#715742",.055,[a,0,eave],[a,0,ridge-.08]);
  const A=a+.16,B=b+.15,E=eave-.015;
  poly(roof[0],[[-A,-B,E],[A,-B,E],[A,0,ridge],[-A,0,ridge]]);
  poly(roof[1],[[-A,0,ridge],[A,0,ridge],[A,B,E],[-A,B,E]]);
  for (let row=1;row<=4;row++) {
    const v=B*row/5, z=ridge+(E-ridge)*row/5;
    beam(roof[0],.025,[-A,v,z],[A,v,z]);
    for (let u=-A+.12+(row%2)*.23;u<A-.04;u+=.48) {
      beam(roof[2],.025,[u,v-.08,z+.055],[u,v,z]);
    }
  }
  beam(roof[2],.065,[-A,0,ridge],[A,0,ridge]); beam("#483c39",.082,[-A,B,E],[A,B,E],[A,0,ridge]);
  if (smith) {
    const u=-.62,v=-.38,Z=ridge+.71,t=.21;
    poly("#80594b",[[u,v,E],[u+t,v,E],[u+t,v,Z],[u,v,Z]]);
    poly("#b17f61",[[u,v,E],[u,v+t,E],[u,v+t,Z],[u,v,Z]]);
    poly("#514a49",[[u-.07,v-.07,Z],[u+t+.07,v-.07,Z],[u+t+.07,v+t+.07,Z],[u-.07,v+t+.07,Z]]);
    surfaceProp(g,"forge",x+.8,y+b+.12,1.0,S);
    surfaceProp(g,"anvil",x-.45,y+b+.57,.50,S);
  } else if (hall) {
    for (const v of [-.57,.17]) {
      poly("#2d5668",[[a,v,.98],[a,v+.30,.98],[a,v+.30,.40],[a,v+.15,.26],[a,v,.40]]);
      beam("#d4b778",.043,[a,v+.15,.83],[a,v+.15,.44]);
    }
    surfaceProp(g,"board",x+.71,y+b+.30,.78,S);
  } else {
    surfaceProp(g,"keg",x+.9,y+b+.26,.62,S);
    surfaceProp(g,"barrel",x+.59,y+b+.52,.48,S);
    const [sx,sy]=p(-a+.12,b+.32,eave-.12), unit=S/40;
    g.fillStyle="#47362c";g.fillRect(sx-7*unit,sy-8*unit,16*unit,2*unit);
    g.fillRect(sx-5*unit,sy-7*unit,unit,5*unit);g.fillRect(sx+4*unit,sy-7*unit,unit,5*unit);
    g.fillStyle="#93613b";g.fillRect(sx-8*unit,sy-3*unit,16*unit,14*unit);
    g.fillStyle="#f4dba0";g.fillRect(sx-5*unit,sy,7*unit,8*unit);g.fillRect(sx+2*unit,sy+unit,4*unit,2*unit);g.fillRect(sx+4*unit,sy+2*unit,2*unit,4*unit);g.fillRect(sx+2*unit,sy+5*unit,4*unit,2*unit);
  }
}

function surfaceGround(g,S) {
  const coords=[];
  for (let x=-7;x<=2;x++) for (let y=-5;y<=1;y++) {
    if ((x===-7 && y===-5) || (x===2 && (y===1 || y===-5))) continue;
    coords.push([x,y]);
  }
  coords.sort((a,b)=>a[0]+a[1]-b[0]-b[1]);
  const ground=new Set(coords.map(([x,y])=>x+","+y));
  for (const [x,y] of coords) {
    const u=(x-y)*S,v=(x+y)*S/2;
    const south=!ground.has(x+","+(y+1)),east=!ground.has((x+1)+","+y);
    // 露出地层边缘，显示固定地块的高度。
    for (const [edge,left,color] of [[south,true,"#685542"],[east,false,"#4a413a"]]) {
      if (!edge) continue;
      const side=left?-1:1,corner=[u+side*S,v],front=[u,v+S/2];
      surfacePoly(g,color,[corner,front,[u,v+.98*S],[corner[0],v+.48*S]]);
      surfacePoly(g,left?"#928066":"#776854",[corner,front,[u,v+.64*S],[corner[0],v+.14*S]]);
      surfacePoly(g,left?"#635343":"#393730",[[u+side*.63*S,v+.43*S],[u+side*.32*S,v+.59*S],[u+side*.32*S,v+.64*S],[u+side*.63*S,v+.49*S]]);
    }
    const road=y===0 && x<=0 || x===-3 && y>=-3 && y<=0 || x===0 && y<0;
    const lot=Object.values(surfaceLots).some(([lx,ly])=>Math.abs(x-lx)<1.23 && Math.abs(y-ly)<1.02);
    const id=road?"cobble":lot?"stone":(x-y)%3?"grass":"meadow";
    surfacePoly(g,road?"#9b8d77":"#737d56",[[u,v-S/2],[u+S,v],[u,v+S/2],[u-S,v]]);
    surfaceStamp(g,id,u-S-.4,v-S/2-.4,2*S+.8,S+.8);
  }
}
function surfaceStair(g,S) {
  const pt=(x,y,z=0)=>[(x-y)*S,(x+y)*S/2-z*S];
  const quad=(c,x0,x1,y0,y1,z)=>surfacePoly(g,c,[pt(x0,y0,z),pt(x1,y0,z),pt(x1,y1,z),pt(x0,y1,z)]);
  quad("#736a60",-.82,.82,-.64,.64,.02);
  quad("#cfbca0",-.81,.81,-.63,.63,.08);
  quad("#29292c",-.68,.68,-.49,.49,.09);
  for(let i=0;i<5;i++){
    const x=-.66+i*.23,z=.085-i*.035;
    quad(["#c4b39a","#b2a18a","#958b7e","#766e66","#5a5754"][i],x,x+.21,-.46,.46,z);
  }
  for(const y of [-.62,.54]) {
    quad("#796e60",-.81,.81,y,y+.09,.13);
    quad("#e8d5b0",-.81,.81,y,y+.09,.19);
  }
  surfaceProp(g,"lantern",.80,-.60,.87,S);
}
function surfaceScenery() {
  const open=(V.town?.facilities||[]).filter(f=>f.open).map(f=>f.id);
  const ready=Object.keys(surfaceCrop).filter(id=>IMG["surface-"+id]?.naturalWidth).length;
  const key=[open.join(","),ready].join("/");
  if(surfaceScene?.key!==key) {
    surfaceScene={key,day:{canvas:bakeSurface(open)},night:null};
  }
  if(!NIGHT()) return surfaceScene.day;
  if(!surfaceScene.night) {
    // 夜幕只给已有地块染色，透明像素继续露出后面的楼层。
    const day=surfaceScene.day.canvas, canvas=document.createElement("canvas");
    canvas.width=day.width;canvas.height=day.height;
    const g=canvas.getContext("2d");
    g.drawImage(day,0,0);
    g.globalCompositeOperation="source-atop";g.fillStyle="rgba(40,38,66,.17)";
    g.fillRect(0,0,canvas.width,canvas.height);
    surfaceScene.night={canvas};
  }
  return surfaceScene.night;
}
function bakeSurface(open) {
  const S=42, b=isoSurfaceBounds(), canvas=document.createElement("canvas");
  canvas.width=Math.ceil((b.right-b.left)*S); canvas.height=Math.ceil((b.bottom-b.top)*S);
  const g=canvas.getContext("2d");g.imageSmoothingEnabled=false;g.translate(-b.left*S,-b.top*S);
  surfaceGround(g,S);
  const props=[
    ["oak",-6.55,-4.36,2.6],["pine",-5.05,-4.8,1.83],["pine",-6.55,-3.0,1.50],
    ["bush",-4.60,-4.4,.57],["bush",1.72,-3.1,.58],["pine",1.66,-2.28,1.47],
    ["flowers",-3.12,1.06,.29],["bush",1.14,.91,.61],["flowers",-1.78,1.0,.27],
    ["lantern",-4.34,.65,1],["lantern",-.13,-2.05,.90],
  ].map(([id,x,y,h])=>({x,y,draw:()=>surfaceProp(g,id,x,y,h,S)}));
  for (const [id,[x,y]] of Object.entries(surfaceLots)) {
    if(open.includes(id)) props.push({x,y,draw:()=>surfaceHouse(g,id,x,y,S)});
  }
  props.push({x:0,y:0,draw:()=>surfaceStair(g,S)});
  props.sort((a,b)=>a.x+a.y-b.x-b.y).forEach(prop=>prop.draw());
  return canvas;
}

function surfaceLabel(id, text, u, v, S, active) {
  const size=Math.max(11*dpr,Math.min(15*dpr,.49*S));
  ctx.font=`700 ${size}px "Noto Sans SC",sans-serif`;ctx.textBaseline="middle";ctx.textAlign="center";
  const w=Math.ceil(ctx.measureText(text).width+size*1.25), h=Math.ceil(size*1.55);
  const x=Math.round(u-w/2),y=Math.round(v);
  ctx.fillStyle="#231e23";ctx.fillRect(x,y+dpr,w,h);
  ctx.fillStyle=active?"#e4bd70":id==="stairs"?"#beab7e":"#887b64";ctx.fillRect(x,y,w,h);
  ctx.fillStyle=active?"#674b33":id==="stairs"?"#3f3931":"#34302c";ctx.fillRect(x+dpr,y+dpr,w-2*dpr,h-2*dpr);
  ctx.fillStyle=id==="stairs"||active?"#fff0bc":"#f5e8cd";ctx.fillText(text,u,y+h/2);
  surfaceSigns.set(id,{left:x/S,top:y/S,right:(x+w)/S,bottom:(y+h)/S});
}
function drawIsoSurface(now,S,k,passive=false) {
  const [ex,ey]=isoEntrance(),[ox,oy]=isoPoint(ex,ey,S),b=isoSurfaceBounds(),scene=surfaceScenery();
  ctx.save();ctx.translate(ox,oy);ctx.imageSmoothingEnabled=false;
  ctx.drawImage(scene.canvas,b.left*S,b.top*S,(b.right-b.left)*S,(b.bottom-b.top)*S);
  // 城门到楼梯由 Rust 的实际路线驱动，进入地下后交给地下层画。
  const tr=ctx.getTransform(), groups=new Map();
  for(const a of V.advs) {
    const old=prev[a.id]||[a.x,a.y], gx=old[0]+(a.x-old[0])*k,gy=old[1]+(a.y-old[1])*k;
    if(!isSurfaceStep(gy)) continue;
    const x=gx-V.stairs_x, desc=Math.max(0,(gy-1)/2.5);
    const fr=isoActorFrame(a), crop=lookRect(a,fr);
    const im=crop?IMG.atlas:IMG["folk-"+(KIND_LOOK[a.kind]||3)];
    if(!im?.naturalWidth) continue;
    const hop=RM || (old[0]===a.x && old[1]===a.y)?0:Math.abs(Math.sin(k*Math.PI))*.085;
    // 同格同行的队员占小队的不同站位，保持各自可见、可点。
    const tile=a.x+","+a.y, n=groups.get(tile)||0;
    groups.set(tile,n+1);
    const [px,py]=isoPoint(ex+x,ey,S),spread=1-desc*.8;
    const u=px+[0,-.55,.54,-.29,.31][n%5]*S*spread;
    const v=py+[0,.13,.14,.33,.35][n%5]*S*spread,h=(1-desc*.22)*1.12*S;
    const [ix,iy,iw,ih]=crop||[fr*im.width/4,0,im.width/4,im.height],w=h*iw/ih;
    ctx.fillStyle="#2b272b66";ctx.beginPath();ctx.ellipse(u,v,w*.50,S*.10,0,0,2*Math.PI);ctx.fill();
    ctx.save();
    if(desc>0){ctx.beginPath();ctx.rect(u-w,v-2*S,2*w,2*S);ctx.clip();}
    const top=v-h+(desc*.72-hop)*S;
    ctx.drawImage(im,ix,iy,iw,ih,u-w/2,top,w,h);ctx.restore();
    if(passive) continue;
    const l=(u-w/2+tr.e)/dpr,r=(u+w/2+tr.e)/dpr,t=(top+tr.f)/dpr;
    const bottom=(Math.min(v,top+h)+tr.f)/dpr;
    isoActorHitBoxes.set(a.id,[l,t,r,bottom]);
    advScr[a.id]=[(l+r)/2+cv.offsetLeft,t+cv.offsetTop];
  }
  if(passive) {ctx.restore();return;}
  surfaceSigns.clear();
  for(const f of V.town?.facilities||[]) {
    const lot=surfaceLots[f.id];if(!lot) continue;
    const [u,v]=isoPoint(ex+lot[0],ey+lot[1],S);
    const name=ui("fac_"+f.id)+(f.open?"":" · "+ui("fac_closed"));
    surfaceLabel(f.id,name,u,v+1.13*S,S,selFac===f.id);
  }
  surfaceLabel("stairs",ui("map_descend"),0,.92*S,S,false);
  ctx.restore();
}
function surfaceSignAt(id,u,v) {
  const box=surfaceSigns.get(id);
  return box && u>=box.left && u<=box.right && v>=box.top && v<=box.bottom;
}
function isoSurfaceStairsAt(x,y) {
  const [u,v]=isoPoint(x,y,1);
  return surfaceSignAt("stairs",u,v) || Math.abs(u)/1.52+Math.abs(v)/.85<=1;
}
function isoFacilityAt(x,y) {
  const [u,v]=isoPoint(x,y,1);
  for(const f of V.town?.facilities||[]) {
    const lot=surfaceLots[f.id];if(!lot) continue;
    if(surfaceSignAt(f.id,u,v)) return f.id;
    const dx=u-(lot[0]-lot[1]),dy=v-(lot[0]+lot[1])/2;
    if(f.open && Math.abs(dx)<2.12 && dy<1.13-Math.abs(dx)*.38 && dy> -2.94+Math.abs(dx+.45)*.44) return f.id;
    if(!f.open && Math.abs(dx)+2*Math.abs(dy)<1.85) return f.id;
  }
  return null;
}
