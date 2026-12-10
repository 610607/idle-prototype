// 同一套地面坐标同时用于作画、鼠标命中与触摸落牌。S 为菱形半宽，竖轴朝下。
const mapLayers = ["surface", "dungeon"];
let mapLayer = "dungeon";
const layerZoom = new Map();
// 这一层“没放大”时的缩放，竖拖切层按它判断放没放大。
let layerZ0 = 1;
const isoActorHitBoxes = new Map();
const isoObjects = [];
function isoPickBox(kind, room, slot, x, y, w, h) {
  // 地面上的道具向上伸出菱形，点击以屏幕中实际画出的物件为准。
  const t = isoViewTransform;
  isoObjects.push({kind, room, slot, left:(x+t.e)/dpr, top:(y+t.f)/dpr,
    right:(x+w+t.e)/dpr, bottom:(y+h+t.f)/dpr});
}
const isoEntrance = () => [V.entry * 4 + 1.5, 3.5];
// 引擎路线的第 3 行（从 0 起）是楼梯，两层在同一格交接人物。
const isSurfaceStep = routeY => routeY < 3;
function isoPoint(x, y, S) {
  const dx = x - (V.entry * 4 + 1.5), dy = y - 3.5;
  return [(dx - dy) * S, (dx + dy) * S / 2];
}
function mapWorld(clientX, clientY) {
  const rect = cv.getBoundingClientRect();
  const u = (clientX - rect.left - CX) / cs, v = (clientY - rect.top - CY) / cs;
  const [x,y] = isoEntrance();
  return [x + v + u / 2, y + v - u / 2];
}
function mapClient(x, y) {
  const [u,v] = isoPoint(x,y,cs), rect = cv.getBoundingClientRect();
  return [rect.left + CX + u, rect.top + CY + v];
}
window.__mapPoint = mapClient;
window.__mapLayer = () => mapLayer;

function isoSquareBounds(x, y, size, S) {
  const [u,v] = isoPoint(x,y,S);
  return {left:u-size*S, top:v, right:u+size*S, bottom:v+size*S};
}
function mapClientRect(x, y, size) {
  const [u,v] = mapClient(x,y), w = size*cs;
  return {left:u-w, top:v, right:u+w, bottom:v+w, width:2*w, height:w};
}
function isoMapBounds(dugOnly) {
  const out = {left:-1.5, top:-1.6, right:1.5, bottom:1};
  for (const r of V.rooms) {
    if (!r.usable && (dugOnly || !r.can_dig)) continue;
    const p = isoSquareBounds(r.x,r.y,3,1);
    out.left = Math.min(out.left,p.left-.3); out.right = Math.max(out.right,p.right+.3);
    out.top = Math.min(out.top,p.top-1.5); out.bottom = Math.max(out.bottom,p.bottom+.8);
  }
  return out;
}
function fit() {
  const board = $("board"), bw = Math.max(1,board.clientWidth), bh = Math.max(1,board.clientHeight);
  const fresh = !fit.bw, center = fresh ? null : [(fit.bw/2-CX)/cs,(fit.bh/2-CY)/cs];
  dpr = window.devicePixelRatio || 1;
  const pin=fit.pin;
  if (pin && (pin.width!==innerWidth || pin.height!==innerHeight)) fit.pin=null;
  if (bw!==fit.bw || bh!==fit.bh) fit.layerAnchor=null;
  fit.bw = bw; fit.bh = bh; fit.hv = visH8();
  fit.rk = V.rooms.filter(r => r.usable || r.can_dig).length;
  fit.dug = isoMapBounds(true);
  fit.bounds = isoMapBounds(false);
  const surface = isoSurfaceBounds();
  // 镜头范围有意覆盖两层，避免点按楼梯时落点从手指下跳走。
  const field = fit.bounds;
  field.left = Math.min(field.left,surface.left); field.right = Math.max(field.right,surface.right);
  field.top = Math.min(field.top,surface.top); field.bottom = Math.max(field.bottom,surface.bottom);
  const marginX = Math.min(30,bw*.07), marginY = Math.min(40,bh*.10);
  fit.base = Math.max(4,Math.min(36,(bw-2*marginX)/(field.right-field.left),
    (bh-2*marginY)/(field.bottom-field.top)));
  if (fresh) {
    CX = bw/2; CY = bh*.49;
    Z = Zt = layerZ0 = defaultLayerZoom(mapLayer);
  }
  cs = Math.max(4,Math.round(fit.base*Z*dpr))/dpr;
  if (cv.width !== Math.round(bw*dpr) || cv.height !== Math.round(bh*dpr)) {
    cv.width = Math.round(bw*dpr); cv.height = Math.round(bh*dpr);
    cv.style.width = bw+"px"; cv.style.height = bh+"px";
  }
  if (fit.pin) {
    const rect=cv.getBoundingClientRect();
    CX=fit.pin.x-rect.left; CY=fit.pin.y-rect.top;
    fit.layerAnchor=[CX,CY];
  } else if (center) { CX=bw/2-center[0]*cs; CY=bh/2-center[1]*cs; }
  camClamp(true);
  syncMapLayerUI(); zkeys();
}
function defaultLayerZoom(layer) {
  const b = layer === "surface" ? isoSurfaceBounds() : fit.dug;
  const pad = 14;
  const scale = Math.min(layer === "surface" ? 43 : (fit.bw<500 ? 26 : 36),
    (CX-pad)/Math.max(.1,-b.left), (fit.bw-CX-pad)/Math.max(.1,b.right),
    (CY-pad)/Math.max(.1,-b.top), (fit.bh-CY-pad)/Math.max(.1,b.bottom));
  return Math.max(1,Math.min(4,scale/fit.base));
}
function camBounds() {
  const b = fit.bounds;
  if (!b) return [[CX,CX],[CY,CY]];
  function axis(lo,hi,size) {
    const mid=(size-(lo+hi)*cs)/2;
    return [Math.min(mid,size-hi*cs-30,size*.5-22),Math.max(mid,30-lo*cs,size*.5+22)];
  }
  const x=axis(b.left,b.right,fit.bw), y=axis(b.top,b.bottom,fit.bh);
  if (fit.layerAnchor) {
    const [u,v]=fit.layerAnchor;
    x[0]=Math.min(x[0],u); x[1]=Math.max(x[1],u);
    y[0]=Math.min(y[0],v); y[1]=Math.max(y[1],v);
  }
  return [x,y];
}
function camFocus() {
  fit.pin=null; fit.layerAnchor=null;
  const b = mapLayer === "surface" ? isoSurfaceBounds() : fit.dug;
  CX=fit.bw/2-(b.left+b.right)*cs/2;
  CY=fit.bh/2-(b.top+b.bottom)*cs/2; camClamp(true);
}
// 切层动效：离开的那层顺着手势方向滑走变淡，要去的那层从背景位放大到前景。
// p 从 0 到 1；拖动中跟手，松手后按时间走到 target。
let layerAnim = null;
window.__layerAnim = () => layerAnim;
const LAYER_ANIM_MS = 300, LAYER_DRAG_PX = 180;
// 往下一层走（手指或滚轮向上）时 dir = -1，往上一层走时 dir = 1。
const layerDir = (from,to) => mapLayers.indexOf(to) > mapLayers.indexOf(from) ? -1 : 1;
function setMapLayer(next, opt) {
  if (!V || drag || !mapLayers.includes(next) || next === mapLayer) return;
  const from = mapLayer, fromCs = cs;
  layerZoom.set(mapLayer,Z);
  mapLayer = next;
  vel = null; zA = null; Zt = Z;
  if (pan) finishPan();
  selRoom = selEdge = selAdv = hoverRoom = hoverAdv = peekRoom = digArm = bossMove = fullRoom = fullSource = null;
  if (next === "surface" || selFac !== "tavern") selFac = null;
  peekOff(); rumorPopClose(); dockedVisit = null; barBox = null; nextOverlayRead = 0;
  // 入口仍在屏内就保持同一屏幕坐标。远处探图后切层则回到入口附近。
  if (CX<24 || CX>fit.bw-24 || CY<35 || CY>fit.bh-30) { CX=fit.bw/2; CY=fit.bh*.49; }
  const rect=cv.getBoundingClientRect();
  fit.pin={x:rect.left+CX,y:rect.top+CY,width:innerWidth,height:innerHeight};
  fit.layerAnchor=[CX,CY];
  layerZ0=defaultLayerZoom(next);
  Z=Zt=layerZoom.get(next) || layerZ0;
  cs=Math.max(4,Math.round(fit.base*Z*dpr))/dpr;
  zkeys();
  layerAnim = RM ? null : {from, to:next, p:opt?.p || 0, target:1, dir:opt?.dir || layerDir(from,next), cs:opt?.cs || fromCs, drag:false, last:0};
  syncMapLayerUI(); refresh(); fit(); draw(performance.now());
}
// 拖动中预演：还没换层，只把两层的画面摆到 p 的位置。
function previewLayer(next, dir, p) {
  if (RM) return;
  if (!layerAnim || layerAnim.to !== next || !layerAnim.drag) layerAnim = {from:mapLayer, to:next, dir, cs, drag:true, last:0};
  layerAnim.p = layerAnim.target = Math.max(0, Math.min(1, p));
}
function undoLayerPreview() {
  if (layerAnim && layerAnim.drag) { layerAnim.drag = false; layerAnim.target = 0; layerAnim.last = 0; }
}
// 松手：过三成（或甩得快）就换过去，否则弹回原层。
function releaseLayer(next, dir, fling) {
  const A = layerAnim;
  if (A && A.drag && (A.p >= .3 || fling)) { setMapLayer(next, {p:A.p, dir, cs:A.cs}); return true; }
  if (A && A.drag) { A.drag = false; A.target = 0; A.last = 0; }
  return false;
}
function actorAtEvent(e) {
  const rect = cv.getBoundingClientRect(), x = e.clientX-rect.left, y = e.clientY-rect.top;
  let id = null;
  for (const [key,[l,t,r,b]] of isoActorHitBoxes) if (x>=l && x<=r && y>=t && y<=b) id=key;
  return id;
}
function isoRoomOutline(r,S) {
  const [x,y] = isoPoint(r.x,r.y,S), w=3*S;
  ctx.beginPath(); ctx.moveTo(x,y); ctx.lineTo(x+w,y+w/2); ctx.lineTo(x,y+w); ctx.lineTo(x-w,y+w/2); ctx.closePath(); ctx.stroke();
}

function resetMapView() {
  mapLayer="dungeon"; fit.pin=null; layerZoom.clear(); fit.bw=0; vel=zA=null;
  if (pan) finishPan();
  fit();
}


// The atlas and folk strips both use yaw 22, -22, 158, 202.
// The engine retains the last travelled edge across pauses, fast-forward and loading a save.
function isoActorFrame(a) {
  const [dx,dy] = a.heading || [1,0];
  if (dx) return dx > 0 ? 1 : 2; // +x → lower right, −x → upper left
  return dy > 0 ? 0 : 3;          // +y → lower left,  −y → upper right
}

// 两个入口共用水平坐标。背景层沿竖向展开，同层距共用同一衰减曲线。
function layerStackPose(layer,distance,S) {
  if(!distance) return {x:0,y:0,scale:1,opacity:1};
  const b=layer==="surface"?isoSurfaceBounds():fit.dug;
  const w=fit.bw*S/cs, h=fit.bh*S/cs;
  const scale=Math.min(.81**distance,w*.91/((b.right-b.left)*S),h*.40/((b.bottom-b.top)*S));
  const y=Math.max(h*.14,h*(.29+.09*(distance-1))-(b.top+b.bottom)*S*scale/2);
  return {x:0,y,scale,opacity:.28**distance};
}

const passivePictures=new Map();
let mapArtRevision=0;
for(const im of Object.values(IMG)) im.addEventListener("load",()=>mapArtRevision++);

function drawPassiveLayer(layer,distance,now,S,k) {
  drawLayerPicture(layer,layerStackPose(layer,distance,S),now,S,k);
}
function drawLayerPicture(layer,pose,now,S,k) {
  const b=layer==="surface"?isoSurfaceBounds():fit.dug;
  const width=b.right-b.left,height=b.bottom-b.top;
  const unit=Math.min(34,1100/width,800/height);
  let pic=passivePictures.get(layer);
  if(!pic) {
    pic={canvas:document.createElement("canvas")};
    passivePictures.set(layer,pic);
  }
  const passiveAnimated=!NIGHT() && !pan?.moved && V.advs.some(a=>{
    const [,oldY]=prev[a.id]||[a.x,a.y];
    const onSurface=isSurfaceStep(oldY+(a.y-oldY)*k);
    return layer==="surface"?onSurface:!onSurface;
  });
  // 背景层先合成为一张透明画布，交叠处也只混合一次；无背景层人物或拖图时复用缓存。
  if(pic.view!==V || pic.art!==mapArtRevision || (passiveAnimated && now-pic.at>=125)) {
    const w=Math.ceil(width*unit),h=Math.ceil(height*unit);
    if(pic.canvas.width!==w) pic.canvas.width=w;
    if(pic.canvas.height!==h) pic.canvas.height=h;
    const main=ctx,mainTransform=isoViewTransform;
    ctx=pic.canvas.getContext("2d");
    try {
      ctx.setTransform(1,0,0,1,0,0);ctx.clearRect(0,0,w,h);
      ctx.translate(-b.left*unit,-b.top*unit);
      if(layer==="surface") drawIsoSurface(now,unit,k,true);
      else drawIsoDungeon(now,unit,k,true);
      pic.view=V;pic.art=mapArtRevision;pic.at=now;
    } finally {ctx=main;isoViewTransform=mainTransform;}
  }
  const u=S*pose.scale;
  ctx.save();ctx.globalAlpha=pose.opacity;ctx.imageSmoothingEnabled=false;
  ctx.drawImage(pic.canvas,pose.x+b.left*u,pose.y+b.top*u,width*u,height*u);
  ctx.restore();
}

const easeLayer = t => t<.5 ? 4*t*t*t : 1-Math.pow(-2*t+2,3)/2;
function lerpPose(a,b,t) {
  return {x:a.x+(b.x-a.x)*t, y:a.y+(b.y-a.y)*t, scale:a.scale+(b.scale-a.scale)*t, opacity:a.opacity+(b.opacity-a.opacity)*t};
}
function drawLayerAnim(now,S,k) {
  const A=layerAnim;
  if (!A.drag) {
    const dt=A.last ? now-A.last : 16; A.last=now;
    const step=dt/LAYER_ANIM_MS;
    A.p = A.target>A.p ? Math.min(A.target,A.p+step) : Math.max(A.target,A.p-step);
  }
  const e=easeLayer(A.p), h=fit.bh*S/cs;
  const id={x:0,y:0,scale:1,opacity:1};
  // 离开的那层按开始时的缩放画，换层时镜头缩放变了也不跳。
  const f=A.cs/cs;
  const fromId={x:0,y:0,scale:f,opacity:1};
  const away={x:0,y:A.dir*h*.42,scale:f*.86,opacity:0};
  drawLayerPicture(A.to,lerpPose(layerStackPose(A.to,1,S),id,e),now,S,k);
  drawLayerPicture(A.from,lerpPose(fromId,away,e),now,S,k);
  if (!A.drag && A.p===A.target) layerAnim=null;
}
function drawMapLayers(now,S,k) {
  isoViewTransform=ctx.getTransform();
  drawIsoBackdrop();
  if (layerAnim) { drawLayerAnim(now,S,k); return; }
  const active=mapLayers.indexOf(mapLayer);
  for(let distance=mapLayers.length-1;distance>0;distance--) {
    for(const index of [active-distance,active+distance]) {
      if(mapLayers[index]) drawPassiveLayer(mapLayers[index],distance,now,S,k);
    }
  }
  if(mapLayer==="surface") drawIsoSurface(now,S,k);
  else drawIsoDungeon(now,S,k);
}
