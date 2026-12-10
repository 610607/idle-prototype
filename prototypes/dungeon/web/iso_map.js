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
  // 开局按这一层的实际范围横向居中（入口在地城右侧，按入口居中会整张图偏左）。
  if (fresh && !fit.pin) { const b = mapLayer === "surface" ? isoSurfaceBounds() : dungeonBounds(); CX = bw/2-(b.left+b.right)*cs/2; }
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
  if (!fit.bounds) return [[CX,CX],[CY,CY]];
  // 镜头范围含土层，按土层居中时不被夹回入口。
  const s = soilBounds(), f = fit.bounds;
  const b = {left:Math.min(f.left,s.left), right:Math.max(f.right,s.right), top:f.top, bottom:f.bottom};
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
// 楼层像一摞竖着排的平面：地表在最上，往下一层层排。layerPos 是镜头正对的位置，
// 可以是小数（拖动和吸附时）；停稳时等于当前层的下标，只有这时才画可点的前景层。
let layerPos = null, layerVel = 0, layerTarget = null, layerDragging = false, layerFix = null, layerT = 0, layerP0 = 0, layerSettledAt = -1e9;
window.__layerAnim = () => layerMoving() ? {pos:layerPos, target:layerTarget, drag:layerDragging} : null;
const layerChromeAlpha = now => RM ? 1 : Math.min(1, Math.max(.18, (now - layerSettledAt) / 140));
const LAYER_PX = 200;      // 拖多少像素走一层
const LAYER_DAMP_PX = 36;  // 起步这一段只跟四成，防止面内拖动被当成切层
const layerIndex = l => mapLayers.indexOf(l);
const layerMoving = () => !RM && (layerDragging || layerTarget !== null);
function setMapLayer(next, opt) {
  if (!V || drag || !mapLayers.includes(next) || next === mapLayer) return;
  const fromIdx = layerIndex(mapLayer), fromCs = cs;
  layerZoom.set(mapLayer,Z);
  mapLayer = next;
  vel = null; zA = null; Zt = Z;
  if (pan) finishPan();
  selRoom = selEdge = selAdv = hoverRoom = hoverAdv = peekRoom = digArm = bossMove = fullRoom = fullSource = replacement = null;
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
  // 两层中心对齐：新层的中心落在旧层中心原来的位置。
  { const shift=layerCx(mapLayers[fromIdx])*fromCs-layerCx(next)*cs; CX+=shift; fit.pin.x+=shift; fit.layerAnchor=[CX,CY]; }
  zkeys();
  if (RM) { layerPos = null; layerTarget = null; layerDragging = false; layerSettledAt = -1e9; }
  else {
    if (layerPos === null || (!opt?.keep && !layerMoving())) { layerPos = fromIdx; layerVel = 0; }
    layerTarget = layerIndex(next); layerT = 0;
    // 两层的镜头缩放不同：吸附途中从旧缩放过渡到新缩放，画面不跳。
    layerFix = {f0:fromCs/cs, d0:Math.max(.001, Math.abs(layerPos - layerTarget))};
  }
  syncMapLayerUI(); refresh(); fit(); draw(performance.now());
}
// 拖动切层：按下时记起点，拖动时整摞跟手，松手吸附。
function layerDragBegin() {
  if (!layerMoving() || layerPos === null) layerPos = layerIndex(mapLayer);
  layerDragging = true; layerTarget = null; layerVel = 0; layerFix = null; layerP0 = layerPos;
  return true;
}
// travel：手指往下为正。起步阻尼，到头再拖有橡皮筋。
function layerDragMove(travel) {
  const a = Math.abs(travel), d = LAYER_DAMP_PX;
  const eff = Math.sign(travel) * (a < d ? a * .4 : d * .4 + (a - d));
  let p = layerP0 - eff / LAYER_PX;
  const max = mapLayers.length - 1, band = x => .35 * x / (1 + x);
  if (p < 0) p = -band(-p); else if (p > max) p = max + band(p - max);
  layerPos = p;
}
// 松手：按位置加上甩的惯性挑一层。离起点不到三成又没甩，就弹回原层。
function layerDragEnd(velocity) {
  if (!layerDragging) return;
  layerDragging = false;
  const v = -(velocity || 0) / LAYER_PX, cur = layerIndex(mapLayer), max = mapLayers.length - 1;
  // 往拖的方向偏两成：从起点拖过三成就算到下一层。
  const go = layerPos + v * 160 - layerP0;
  let t = Math.round(layerPos + v * 160 + Math.sign(go) * .2);
  if (Math.abs(go) < .3 && Math.abs(v) < .0025) t = cur;
  t = Math.max(0, Math.min(max, t));
  layerVel = v; layerT = 0;
  if (t !== cur) setMapLayer(mapLayers[t], {keep:true});
  else { layerTarget = RM ? null : cur; layerFix = null; }
}
function layerDragCancel() {
  if (!layerDragging) return;
  layerDragging = false; layerTarget = RM ? null : layerIndex(mapLayer); layerVel = 0; layerT = 0; layerFix = null;
}
// 弹簧：略欠阻尼，吸到位时轻轻回弹并柔顺淡入前景标注。
function stepLayer(now) {
  if (layerTarget === null || layerDragging) return;
  const dt = layerT ? Math.min(32, now - layerT) : 16; layerT = now;
  const k = 3.0e-4, c = 2 * .74 * Math.sqrt(k);
  layerVel += (k * (layerTarget - layerPos) - c * layerVel) * dt;
  layerPos += layerVel * dt;
  if (Math.abs(layerTarget - layerPos) < .003 && Math.abs(layerVel) < 2.5e-4) { layerPos = layerTarget; layerTarget = null; layerFix = null; layerSettledAt = now; }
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
  fcFollow=fcHover=null;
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

// 两层共用同一个入口点。楼层像楼板一样上下紧挨着叠：下一层的上沿贴着上一层的下沿，
// 中间只留一条窄缝。rel = 这一层的下标 − 镜头位置：负的在上面，正的在下面。
const LAYER_GAP_U = -.6, LAYER_S1 = .9, LAYER_FADE = .3;
// 地下层的外框连土层一起算（土层比挖开的房大）。
function dungeonBounds() { const a=fit.dug, b=soilBounds(); return {left:Math.min(a.left,b.left), top:Math.min(a.top,b.top), right:Math.max(a.right,b.right), bottom:Math.max(a.bottom,b.bottom)}; }
const layerBounds = l => l==="surface" ? isoSurfaceBounds() : dungeonBounds();
// 每层在竖直方向上的位置（以菱形半宽为单位），第 0 层（地表）为 0。
function layerY(i) {
  let y = 0;
  for (let j = 0; j < i; j++) y += layerBounds(mapLayers[j]).bottom - layerBounds(mapLayers[j+1]).top + LAYER_GAP_U;
  return y;
}
function layerStackPose(layer,rel,S) {
  const a=Math.abs(rel);
  if(a<1e-4) return {x:0,y:0,scale:1,opacity:1};
  const i=layerIndex(layer), pos=i-rel, lo=Math.floor(pos), f=pos-lo;
  const yp=layerY(Math.max(0,lo))+(lo+1<mapLayers.length ? (layerY(lo+1)-layerY(Math.max(0,lo)))*f : 0);
  const scale=a<=1 ? 1-(1-LAYER_S1)*a : LAYER_S1**a;
  return {x:0, y:(layerY(i)-yp)*S*scale, scale, opacity:a<=1 ? 1-(1-LAYER_FADE)*a : LAYER_FADE**a};
}

const passivePictures=new Map();
let mapArtRevision=0;
for(const im of Object.values(IMG)) im.addEventListener("load",()=>mapArtRevision++);
document.fonts?.addEventListener("loadingdone",()=>mapArtRevision++);

// 各层横向按自身范围的中心对齐到当前层的中心（设计者 12-10）。
const layerCx = l => { const b=layerBounds(l); return (b.left+b.right)/2; };
function drawPassiveLayer(layer,rel,now,S,k,fix=1) {
  const pose=layerStackPose(layer,rel,S);
  if(fix!==1) { pose.scale*=fix; pose.y*=fix; }
  pose.x=layerCx(mapLayer)*S-layerCx(layer)*S*pose.scale;
  drawLayerPicture(layer,pose,now,S,k);
}
function drawLayerPicture(layer,pose,now,S,k) {
  const b=layerBounds(layer);
  const width=b.right-b.left,height=b.bottom-b.top;
  const unit=Math.min(34,1100/width,800/height);
  let pic=passivePictures.get(layer);
  if(!pic) {
    pic={canvas:document.createElement("canvas")};
    passivePictures.set(layer,pic);
  }
  const hasActors=!NIGHT() && V.advs.some(a=>{
    const [,oldY]=prev[a.id]||[a.x,a.y];
    const onSurface=isSurfaceStep(oldY+(a.y-oldY)*k);
    return layer==="surface"?onSurface:!onSurface;
  });
  // 白天每拍都会拿到新的 V；无人经过的地表只取决于地块、昼夜和已解码的素材。
  const scene=layer==="surface"?surfaceScenery():null;
  const changed=pic.view!==V && (!scene || pic.scene!==scene || hasActors || pic.hasActors);
  if(changed || pic.art!==mapArtRevision || pic.dpr!==dpr || (hasActors && !pan?.moved && now-pic.at>=125)) {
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
      pic.view=V;pic.scene=scene;pic.hasActors=hasActors;pic.art=mapArtRevision;pic.dpr=dpr;pic.at=now;
    } finally {ctx=main;isoViewTransform=mainTransform;}
  }
  const u=S*pose.scale;
  ctx.save();ctx.globalAlpha=pose.opacity;ctx.imageSmoothingEnabled=false;
  ctx.drawImage(pic.canvas,pose.x+b.left*u,pose.y+b.top*u,width*u,height*u);
  ctx.restore();
}

function drawMapLayers(now,S,k) {
  isoViewTransform=ctx.getTransform();
  drawIsoBackdrop();
  stepLayer(now);
  const moving=layerMoving(), pos=moving ? layerPos : layerIndex(mapLayer);
  const fix=moving && layerFix && layerTarget!==null ? 1+(layerFix.f0-1)*Math.min(1,Math.abs(layerPos-layerTarget)/layerFix.d0) : 1;
  // 远的先画，近的后画；停稳时当前层不走缓存，画成可点的前景。
  const order=mapLayers.map((l,i)=>[l,i-pos]).sort((a,b)=>Math.abs(b[1])-Math.abs(a[1]));
  for(const [layer,rel] of order) {
    if(!moving && layer===mapLayer) continue;
    drawPassiveLayer(layer,rel,now,S,k,fix);
  }
  if(moving) return;
  if(mapLayer==="surface") drawIsoSurface(now,S,k);
  else drawIsoDungeon(now,S,k);
}
