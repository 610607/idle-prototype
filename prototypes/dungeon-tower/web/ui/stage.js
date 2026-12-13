  // ---------- 战场：当前层的道具、部下和来袭者 ----------
  const cv = $("cv"), ctx = cv.getContext("2d");
  const fxc = $("fxc"), fctx = fxc.getContext("2d");
  let hitList = [], FH = 124, CW = 600, ZK = 1;
  const vpos = {}, ipos = {};
  const pops = [], beams = [], bursts = [], crystals = [], chests = [], flashes = [], lunges = {}, hurts = {}, banners = [], popGate = {}, ghosts = [], chains = {};
  const mobDeadAt = {}, riseAt = {};
  const RAR_COL = ["#8f857b", "#5ca8eb", "#c47ef0", "#f4a626"];
  const TIER_COL = ["#b0885a", "#d69454", "#9ec4f0", "#ffd559"];
  const SC = 2, BSC = 1;
  const corridor = new Image();
  corridor.src = "__BATTLE__";
  const TINT_OF = { village: null, border: null, trade: "rgba(255,200,120,0.10)", outpost: "rgba(80,110,170,0.16)", citadel: null };
  const WH = 40;
  // 道道：后排道具、中排小怪、前排冒险者（离地面顶的距离）
  const LANE = { back: 26, mid: 56, front: 84 };
  const ITEM_X = [0.085, 0.185, 0.285, 0.385];
  const MOB_X = [0.53, 0.625, 0.72, 0.815];
  const BOSS_X = 0.915;
  const FIGHT_X = [0.465, 0.405, 0.345, 0.285, 0.225];
  const MAX_VIS = 5;
  const sfx = [], mpos = {}, tags = [];

  const bgCache = {};
  // Tile wide screens instead of stretching the corridor across the desktop.
  function sceneBg(W) {
    if (bgCache.width === W && bgCache.ok === corridor.complete) return bgCache.c;
    const off = document.createElement("canvas");
    off.width = Math.ceil(W); off.height = FH;
    const o = off.getContext("2d");
    o.imageSmoothingEnabled = false;
    o.fillStyle = "#17132b"; o.fillRect(0,0,W,FH);
    if (corridor.naturalWidth) {
      const cols = Math.max(1,Math.round(W/384));
      for(let i=0;i<cols;i++){
        const x=Math.round(i*W/cols);
        o.drawImage(corridor,x,0,Math.round((i+1)*W/cols)-x,FH);
      }
    }
    Object.assign(bgCache,{width:W,ok:corridor.complete,c:off});
    return off;
  }

  function drawBar(x, y, w, h, ratio, col) {
    ctx.fillStyle = "#09070c"; ctx.fillRect(x - 1, y - 1, w + 2, h + 2);
    ctx.fillStyle = col; ctx.fillRect(x, y, Math.max(0, Math.min(1, ratio)) * w, h);
  }
  const hurtK = (key, now) => { const t0 = hurts[key]; return t0 ? Math.max(0, 1 - (now - t0) / 180) : 0; };
  // Static sprites lean back during the last tick and hold the impact briefly.
  // Only the drawing moves. Hitboxes, formation and engine ticks stay fixed.
  function stance(unit,engaged,attack,hurt,reach) {
    if (RM || speed >= 10) return 0;
    if (speed >= 3) return -Math.round(attack*reach*.5);
    if (attack > 0) return -Math.round(reach * Math.min(1,attack*1.32)**2);
    if (hurt > 0) return Math.round(5*hurt*hurt);
    const until=(Math.ceil(unit.atkT*10)/10-acc)/TS;
    return engaged && until>0 && until<.2 ? Math.round(4*(1-until/.2)) : 0;
  }
  function withFlash(k, fn) {
    if (k > 0.45 && !RM) { ctx.save(); ctx.filter = "brightness(2.6)"; fn(); ctx.restore(); } else fn();
  }
  const shadow = (x, y, rx) => { ctx.fillStyle = "#0000004d"; ctx.beginPath(); ctx.ellipse(x, y - 1, rx, rx * 0.3, 0, 0, Math.PI * 2); ctx.fill(); };
  // 复活中：淡蓝剪影（35%）+ 脚下读秒环
  const silCache = {};
  function drawSil(key, fr, x, y, sc) {
    const f = LIBM[key]; if (!f || !LIBI.complete) return;
    const i = ((fr % f.length) + f.length) % f.length, ck = key + ":" + i;
    let c = silCache[ck];
    if (!c) {
      const [sx, sy, w, h] = f[i]; c = document.createElement("canvas"); c.width = w; c.height = h;
      const o = c.getContext("2d"); o.drawImage(LIBI, sx, sy, w, h, 0, 0, w, h); o.globalCompositeOperation = "source-in"; o.fillStyle = "#c9d6ff"; o.fillRect(0, 0, w, h);
      silCache[ck] = c;
    }
    ctx.imageSmoothingEnabled = false; ctx.globalAlpha = 0.35;
    ctx.drawImage(c, Math.round(x - c.width * sc / 2), Math.round(y - c.height * sc), c.width * sc, c.height * sc);
    ctx.globalAlpha = 1;
  }
  const reviveMax = {};
  function reviveRing(uid, x, y, left) {
    const mx = reviveMax[uid] = Math.max(reviveMax[uid] || 0, left), k = mx > 0 ? 1 - left / mx : 1;
    ctx.lineWidth = 3; ctx.strokeStyle = "#0b0a12b0"; ctx.beginPath(); ctx.ellipse(x, y - 2, 15, 6, 0, 0, Math.PI * 2); ctx.stroke();
    ctx.strokeStyle = "#9fc4ff"; ctx.beginPath(); ctx.ellipse(x, y - 2, 15, 6, 0, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * k); ctx.stroke();
    // 读秒只写在下面的槽位格子上：战场上这里正是击退飘字出来的地方，写了会叠在一起（#645）
  }
  function spawnFx(key, x, y, opt) {
    if (RM || sfx.length >= 24) return;
    sfx.push({ key, x, y, vid:opt?.vid, t: performance.now() + ((opt && opt.delay) || 0), fps: (opt && opt.fps) || 16, sc: (opt && opt.sc) || SC, flip: opt && opt.flip, fi: opt?.fi ?? activeFi });
  }
  const ELEM_FX = { blade: "fx.blade", fire: "fx.fire", poison: "fx.poison", dark: "fx.dark" };
  const guyKey = kind => LIBM["adv." + kind] ? "adv." + kind : "adv.novice";

  function idleLift(unit, now) {
    if (RM || unit.revive > 0) return 0;
    const flying = ["bat","wisp","moth","shade","lich"].includes(unit.id);
    const wave = Math.sin(now/(flying ? 170 : 320) + unit.uid*2);
    return flying ? Math.round(5+wave*3) : wave>.45 ? 1 : 0;
  }
  function drawFloor(fi, W, now) {
    const st = S(), fl = st.floors[fi];
    if (!fl) return;
    const vsHere = st.visitors.filter(v => !v.done && v.fi === fi && v.progress >= 0);
    const engaged = vsHere.some(v => v.state === "fight");
    const y0 = fi * FH, EDGE = 4;
    const last = fi === st.floors.length - 1, clear = G.floorClear(fl);
    const want = drag && drag.on ? drag.kind : null;
    const pulse = 0.55 + 0.4 * Math.sin(now / 170);
    const yBack = y0 + WH + LANE.back, yMid = y0 + WH + LANE.mid, yFront = y0 + WH + LANE.front;
    const X = u => Math.round(W * u);
    hitList.push({ kind: "floor", fi, x: 0, y: y0, w: W, h: FH });

    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(sceneBg(W), 0, y0);
    const tint = TINT_OF[st.region];
    if (tint) { ctx.fillStyle = tint; ctx.fillRect(0, y0, W, FH); }
    // 越深越暗
    if (fi) { ctx.fillStyle = `rgba(8,5,12,${Math.min(0.3, fi * 0.1).toFixed(2)})`; ctx.fillRect(0, y0, W, FH - EDGE); }
    ctx.fillStyle = "#0b080e"; ctx.fillRect(0, y0 + FH - EDGE, W, EDGE);

    if (!RM) {
      ctx.fillStyle="#ffbd7277";
      for (let j=0; j<10; j++){
        const phase=(now/1700+j*.73)%1;
        ctx.fillRect(Math.round(W*((j*.37+.04)%1)+4*Math.sin(j+phase*4)),y0+Math.round(53-phase*46),1,2);
      }
    }
    const ff = flashes.find(f => f.fi === fi && now - f.t < 420);
    if (ff && !RM) { ctx.fillStyle = `rgba(${ff.rgb},${(0.22 * (1 - (now - ff.t) / 420)).toFixed(2)})`; ctx.fillRect(0, y0, W, FH - EDGE); }

    // 后排：道具摆件，固定①–④的位置
    fl.items.forEach((uid, si) => {
      const sx = X(ITEM_X[si] ?? 0.3), sy = yBack, it = uid && G.findItem(uid);
      const selHere = slotSel && slotSel.kind === "item" && slotSel.fi === fi && slotSel.si === si;
      ipos[fi + ":" + si] = [sx, sy - 16];
      hitList.push({ kind: "item", fi, si, x: sx - 22, y: sy - 46, w: 44, h: 52 });
      if (it) {
        const key = itemKey(it), lp = lunges["i" + uid], lk = lp ? Math.max(0, 1 - (now - lp) / 300) : 0;
        shadow(sx, sy, 14);
        if (lk > 0 && !RM) { ctx.fillStyle = `rgba(255,224,138,${(0.35 * lk).toFixed(2)})`; ctx.beginPath(); ctx.ellipse(sx, sy - 10, 18, 14, 0, 0, Math.PI * 2); ctx.fill(); }
        const lift = key.endsWith(".leg") ? idleLift(it, now) : 0;
        drawLib(ctx, key, 0, sx, sy - lift - Math.round(lk * 5), W < 420 ? .67 : .88);
        const cd = G.itemCd(it);
        if (it.cdT > 0 && cd > 0) drawBar(sx - 14, sy + 3, 28, 3, 1 - it.cdT / cd, "#ffd36a");
      }
      if (!it || selHere || want === "item") {
        ctx.strokeStyle = selHere ? "#ffe08a" : want === "item" ? `rgba(255,212,102,${pulse.toFixed(2)})` : "#c8b89a99";
        ctx.lineWidth = selHere || want === "item" ? 2 : 1.2;
        if (!it) ctx.setLineDash([3, 3]);
        ctx.beginPath(); ctx.ellipse(sx, sy - 1, 15, 5, 0, 0, Math.PI * 2); ctx.stroke(); ctx.setLineDash([]);
        if (!it) { ctx.font = "900 14px sans-serif"; ctx.fillStyle = want === "item" ? "#ffe59c" : "#d8c8ac"; ctx.textAlign = "center"; ctx.fillText("+", sx, sy - 7); ctx.textAlign = "left"; }
      }
    });

    // 中排：小怪站成一道防线（行走帧原地踏步，朝左迎敌）
    fl.mobs.forEach((uid, si) => {
      const sx = X(MOB_X[si] ?? 0.65), sy = yMid + (si % 2 ? 4 : -2), m = uid && G.findMob(uid);
      const selHere = slotSel && slotSel.kind === "mob" && slotSel.fi === fi && slotSel.si === si;
      hitList.push({ kind: "mob", fi, si, x: sx - 20, y: sy - 48, w: 40, h: 54 });
      if (!m || selHere || want === "mob") {
        ctx.strokeStyle = selHere ? "#ffe08a" : want === "mob" ? `rgba(255,212,102,${pulse.toFixed(2)})` : "#c0b0d099";
        ctx.lineWidth = selHere || want === "mob" ? 2 : 1.2;
        if (!m) ctx.setLineDash([3, 3]);
        ctx.beginPath(); ctx.ellipse(sx, sy - 1, 15, 5, 0, 0, Math.PI * 2); ctx.stroke(); ctx.setLineDash([]);
        if (!m) { ctx.font = "900 14px sans-serif"; ctx.fillStyle = want === "mob" ? "#ffe59c" : "#d4c6e6"; ctx.textAlign = "center"; ctx.fillText("+", sx, sy - 7); ctx.textAlign = "left"; return; }
      }
      const mx = G.mobMax(m), dead = m.revive > 0;
      if (dead && !mobDeadAt[uid]) { mobDeadAt[uid] = now; spawnFx("fx.smoke", sx, sy - 18, { fps: 12 }); }
      if (!dead && mobDeadAt[uid]) { delete mobDeadAt[uid]; if (!RM) riseAt[uid] = now; }
      const fk = dead && !RM ? Math.min(1, (now - mobDeadAt[uid]) / 320) : dead ? 1 : 0;
      const rk = riseAt[uid] ? Math.max(0, 1 - (now - riseAt[uid]) / 420) : 0;
      const lp = lunges["m" + uid], lk = lp ? Math.max(0, 1 - (now - lp) / 190) : 0;
      const hk = hurtK("m" + uid, now);
      const look = allyLook("mob", m), key = mobKey(m), scale = W < 420 ? .72 : .92, h = look ? 44 : libH(key, scale);
      mpos[uid] = [sx, sy - h / 2];
      const fr = dead || RM ? 0 : Math.floor(now / (lk > 0 ? 90 : 210) + si * 1.3);
      if (!dead) { ctx.strokeStyle = "#6aa8ffb0"; ctx.lineWidth = 1.2; ctx.beginPath(); ctx.ellipse(sx, sy - 1, 15, 5, 0, 0, Math.PI * 2); ctx.stroke(); }
      if (dead) { if (!drawAlly(look, m, now, sx, sy, 0, 0, engaged)) drawSil(key, 0, sx, sy, scale); reviveRing(uid, sx, sy, m.revive); return; }
      delete reviveMax[uid];
      shadow(sx, sy, 14);
      if (!drawAlly(look, m, now, sx, sy, lk, hk, engaged)) withFlash(hk, () => drawLib(ctx, key, fr, sx + stance(m,engaged,lk,hk,10), sy + Math.round(rk * 8) - idleLift(m, now), scale, false, 1 - rk * 0.7));
      if (m.hp < mx.hp) drawBar(sx - 11, Math.max(y0 + 2, sy - h - 4), 22, 3, m.hp / mx.hp, "#62c97a");
    });

    // 中排右端：首领台（大一号，脚下一圈光）
    {
      const sx = X(BOSS_X), sy = yFront - 4, b = fl.boss && G.findBoss(fl.boss);
      const selHere = slotSel && slotSel.kind === "boss" && slotSel.fi === fi;
      hitList.push({ kind: "boss", fi, si: 0, x: sx - 26, y: sy - 70, w: 52, h: 76 });
      const col = b ? G.BOSSES[b.id].color : "#6b5534";
      const g = ctx.createRadialGradient(sx, sy - 2, 2, sx, sy - 2, 26);
      g.addColorStop(0, col + "70"); g.addColorStop(1, col + "00");
      ctx.fillStyle = g; ctx.beginPath(); ctx.ellipse(sx, sy - 2, 26, 8, 0, 0, Math.PI * 2); ctx.fill();
      if (selHere || want === "boss" || !b) {
        ctx.strokeStyle = selHere ? "#ffe08a" : want === "boss" ? `rgba(255,212,102,${pulse.toFixed(2)})` : "#c8a06099";
        ctx.lineWidth = selHere || want === "boss" ? 2 : 1.2; if (!b) ctx.setLineDash([3, 3]);
        ctx.beginPath(); ctx.ellipse(sx, sy - 2, 20, 6, 0, 0, Math.PI * 2); ctx.stroke(); ctx.setLineDash([]);
      }
      if (!b) drawLib(ctx, "icon.boss", 0, sx, sy - 6, 0.75, false, 0.55);
      else {
        const dead = b.revive > 0, lp = lunges["b" + b.uid], lk = lp ? Math.max(0, 1 - (now - lp) / 220) : 0, hk = hurtK("b" + b.uid, now);
        const rk = riseAt[b.uid] ? Math.max(0, 1 - (now - riseAt[b.uid]) / 420) : 0;
        const look = allyLook("boss", b), key = bossKey(b), bsc = BSC, h = look ? 44 : libH(key, bsc);
        mpos[b.uid] = [sx, sy - h / 2];
        if (b.exposed && !dead) { ctx.fillStyle = "#d9554833"; ctx.fillRect(sx - 26, sy - h - 4, 52, h + 6); }
        const fr = dead || RM ? 0 : Math.floor(now / (lk > 0 ? 90 : 240));
        if (dead) { if (!drawAlly(look, b, now, sx, sy, 0, 0, b.exposed)) drawSil(key, 0, sx, sy, bsc); reviveRing(b.uid, sx, sy, b.revive); }
        else {
          delete reviveMax[b.uid];
          shadow(sx, sy, 18);
          if (!drawAlly(look, b, now, sx, sy, lk, hk, b.exposed)) withFlash(hk, () => drawLib(ctx, key, fr, sx + stance(b,b.exposed,lk,hk,12), sy + Math.round(rk * 10) - idleLift(b, now), bsc, false, 1 - rk * 0.7));
          const bm = G.bossMax(b), by = Math.max(y0 + 3, Math.min(sy - h - 8, y0 + FH - 30));
          drawBar(sx - 16, by, 32, 3, b.hp / bm.hp, "#e86352");
          drawBar(sx - 16, by + 5, 32, 2, 1 - Math.max(0, Math.min(1, b.cd / bm.cd)), "#a382f0");
        }
      }
    }

    // 前排：冒险者排成单列，走到小怪前停下；最多画 5 个（侧视战斗帧，翻成朝右）
    const fighting = vsHere.filter(v => v.state !== "walk"), walking = vsHere.filter(v => v.state === "walk").sort((a, b) => b.progress - a.progress);
    // 手机条窄，2 倍图只放得下 3 个冒险者，其余记在左边 +N
    const mv = W < 420 ? 3 : MAX_VIS, FX = W < 420 ? [0.47, 0.35, 0.23] : FIGHT_X;
    const shown = fighting.slice(0, mv).concat(walking.slice(0, Math.max(0, mv - fighting.length)));
    const hidden = vsHere.length - shown.length;
    let fq = 0;
    const fightEnd = FIGHT_X[0];
    for (const v of shown) {
      let tx;
      if (v.state === "walk") tx = X(0.04 + (fightEnd - 0.04) * Math.max(0, Math.min(1, v.progress)));
      else tx = X(FX[Math.min(fq++, FX.length - 1)]);
      const ty = yFront, pv = vpos[v.id];
      const sx = pv && pv[2] === fi ? pv[0] + (tx - pv[0]) * 0.25 : tx;
      const look = dolls.appearance(v, st.seed);
      vpos[v.id] = [sx, ty, fi, look];
      if (look) hitList.push({kind:"visitor", fi, v, look, x:sx-17, y:ty-47, w:36, h:48});
      shadow(sx, ty - 2, 13);
      ctx.strokeStyle = v.isRaid ? "#ff5b49" : v.elite ? "#ffd35a" : "#ff6a5a90"; ctx.lineWidth = v.isRaid || v.elite ? 2 : 1.2;
      ctx.beginPath(); ctx.ellipse(sx, ty - 3, 12, 4, 0, 0, Math.PI * 2); ctx.stroke();
      const lp = lunges["v" + v.id], lk = lp ? Math.max(0, 1 - (now - lp) / 240) : 0, hk = hurtK("v" + v.id, now);
      if (!dolls.actor(ctx, look, v, now, sx, ty, lk, hk, speed * TS, RM, acc)) {
        withFlash(hk, () => drawLib(ctx, guyKey(v.kind), 0, sx + Math.round(lk * 6) - Math.round(hk * 3), ty, 1, false));
      }
      const bw = 22, bx = Math.round(sx - bw / 2), by = Math.max(y0 + 2, ty - 66);
      ctx.fillStyle = "#09070ce8"; ctx.fillRect(bx - 1, by - 1, bw + 2, 7);
      ctx.fillStyle = "#e85042"; ctx.fillRect(bx, by, bw * Math.max(0, v.hp / v.hpMax), 2);
      ctx.fillStyle = "#a382f0"; ctx.fillRect(bx, by + 3, bw * Math.max(0, v.sp / v.spMax), 2);
      if (v.treasure) drawLib(ctx, "chest.2", 0, bx + bw + 7, by + 8, 0.35);
      if (v.rar) { const nm = advName(v); ctx.font = "bold 9px sans-serif"; ctx.textAlign = "center"; ctx.textBaseline = "bottom"; ctx.lineWidth = 3; ctx.strokeStyle = "#09070c"; const ny = by - (v.traits && v.traits.length ? 12 : 2); ctx.strokeText(nm, sx, ny); ctx.fillStyle = RAR_COL[v.rar]; ctx.fillText(nm, sx, ny); ctx.textAlign = "left"; ctx.textBaseline = "alphabetic"; }
      if (v.armorPct > 0) { const a = Math.round(v.armorPct * 10); ctx.fillStyle = "#09070ce8"; ctx.fillRect(bx - 9, by - 2, 8, 9); ctx.fillStyle = a >= 5 ? "#e8e4dc" : a >= 3 ? "#b8b2a6" : "#8a8478"; ctx.beginPath(); ctx.moveTo(bx - 8, by - 1); ctx.lineTo(bx - 2, by - 1); ctx.lineTo(bx - 2, by + 3); ctx.lineTo(bx - 5, by + 6); ctx.lineTo(bx - 8, by + 3); ctx.closePath(); ctx.fill(); }
      if (v.traits && v.traits.length) { ctx.font = "bold 8px sans-serif"; ctx.textAlign = "left"; ctx.textBaseline = "top"; let tx2 = bx; for (const tr of v.traits) { const c = LOC.trait_short[tr]; if (!c) continue; ctx.fillStyle = "#09070ce8"; ctx.fillRect(tx2 - 1, by - 11, 10, 10); ctx.fillStyle = "#ffd98a"; ctx.fillText(c, tx2, by - 10); tx2 += 11; } ctx.textBaseline = "alphabetic"; }
      const dots = [];
      if (v.st.burn > 0) dots.push("#ff8338");
      if (v.st.poison > 0) dots.push("#7fd44a");
      if (v.st.oil) dots.push("#c8a070");
      if (v.st.laden) dots.push("#ebb946");
      dots.forEach((col, di) => { ctx.fillStyle = col; ctx.fillRect(bx + di * 5, by - 4, 4, 2); });
    }
    if (hidden > 0) {
      const tx = X(0.035), ty = yFront - 22;
      ctx.font = "800 11px sans-serif"; ctx.textAlign = "center"; ctx.lineWidth = 3; ctx.strokeStyle = "#09070c";
      ctx.strokeText("+" + hidden, tx + 8, ty); ctx.fillStyle = "#bcd8ff"; ctx.fillText("+" + hidden, tx + 8, ty); ctx.textAlign = "left";
    }

    // 左上角：层名和状态
    {
      const [cls, why] = floorWhy(fl);
      const lbB = fl.boss && G.findBoss(fl.boss), lbl = `${t("floor", { n: fl.depth })} · ${lbB ? nameOf("boss", lbB) : t("lm_none")}`;
      // 前面画冒险者名字时可能把对齐改成了居中，这里先复位，不然层主名和状态字叠在一起（#645）
      ctx.textAlign = "left"; ctx.textBaseline = "alphabetic";
      ctx.font = PHONE() ? "800 11px sans-serif" : "800 12px sans-serif";
      const w1 = ctx.measureText(lbl).width, w2 = ctx.measureText(why).width, bx = 24, by = y0 + 4;
      ctx.fillStyle = "#0b080ed0"; ctx.fillRect(bx, by - 2, w1 + w2 + 18, 17);
      ctx.fillStyle = "#ffe5a3"; ctx.fillText(lbl, bx + 6, by + 11);
      ctx.fillStyle = cls === "ok" ? "#7de89a" : cls === "half" ? "#ffd07a" : "#ff8a7a"; ctx.fillText(why, bx + 12 + w1, by + 11);
    }
  }

  function drawFxLayer(now, W) {
    for (let i = ghosts.length - 1; i >= 0; i--) {
      const g = ghosts[i], k = (now - g.t) / g.dur;
      if (k >= 1) { ghosts.splice(i, 1); continue; }
      if (g.mode === "fall") {
        const x = g.x - Math.round(9*(1-(1-Math.min(k*3,1))**3));
        if (!dolls.depart(ctx, g, k, x, now)) drawLib(ctx, guyKey(g.kind), 0, x, g.y, 1, false, 1 - k * k);
      } else {
        const x = g.x - k * W * 0.25;
        if (!dolls.depart(ctx, g, k, x, now)) drawLib(ctx, guyKey(g.kind), 0, x, g.y, 1, true, 1 - k * k);
        ctx.font = "900 13px sans-serif"; ctx.textAlign = "center"; ctx.fillStyle = "#ffe08a"; ctx.fillText("!", x, g.y - 48); ctx.textAlign = "left";
      }
    }
    for (let i = beams.length - 1; i >= 0; i--) {
      const b = beams[i], k = (now - b.t) / 260;
      if (k >= 1) { beams.splice(i, 1); continue; }
      ctx.save(); ctx.globalAlpha = 1 - k; ctx.strokeStyle = b.col; ctx.lineWidth = 2;
      ctx.beginPath(); ctx.moveTo(b.x0, b.y0); ctx.lineTo(b.x1, b.y1); ctx.stroke(); ctx.restore();
    }
    for (let i = sfx.length - 1; i >= 0; i--) {
      const e = sfx[i], k = (now - e.t) * e.fps / 6000;
      if (k >= 1 || e.fi !== activeFi || RM) { sfx.splice(i,1); continue; }
      if (k < 0) continue;
      if (e.key === "fx.spikes") {
        springSpikes(ctx, vpos[e.vid]?.[0] ?? e.x, e.y, k);
      } else drawCue(ctx, e.key, e.x, e.y, k, e.sc / SC, e.flip);
    }
    ctx.textAlign = "center";
    for (let i = tags.length - 1; i >= 0; i--) {
      const g = tags[i], k = (now - g.t) / 650, vp = vpos[g.vid];
      if (k < 0) continue;
      if (k >= 1 || !vp) { tags.splice(i, 1); continue; }
      const sc = !RM && k < 0.15 ? 1.25 - k * 1.6 : 1;
      ctx.globalAlpha = k > 0.7 ? (1 - k) / 0.3 : 1;
      const x = vp[0], y = Math.max(activeFi * FH + 12, vp[1] - 78);

      ctx.font = `800 ${Math.round(10 * sc)}px sans-serif`;
      const w = ctx.measureText(g.txt).width + 8;
      ctx.fillStyle = "#0b0a12e0"; ctx.fillRect(Math.round(x - w / 2), y - 10, w, 14);
      ctx.fillStyle = g.col; ctx.fillRect(Math.round(x - w / 2), y + 3, w, 1);
      ctx.fillText(g.txt, x, y + 1);
    }
    ctx.globalAlpha = 1;
    for (let i = pops.length - 1; i >= 0; i--) {
      const p = pops[i], k = (now - p.t) / (p.big ? 980 : 680);
      if (k < 0) continue;
      if (k >= 1) { pops.splice(i, 1); continue; }
      const sc = p.big && !RM && k < 0.12 ? 1.35 - k * 2.9 : 1;
      ctx.globalAlpha = 1 - k * k;
      ctx.font = `${p.big ? 900 : 800} ${Math.round((p.big ? 12 : 10.5) * sc)}px sans-serif`;
      ctx.lineWidth = 3; ctx.strokeStyle = "#09070c";
      ctx.strokeText(p.txt, p.x, p.y - k * 16); ctx.fillStyle = p.col; ctx.fillText(p.txt, p.x, p.y - k * 16);
    }
    for (let i = bursts.length - 1; i >= 0; i--) {
      const b = bursts[i], k = (now - b.t) / 1080;
      if (k >= 1 || (b.fast && k >= .5)) { bursts.splice(i, 1); continue; }
      ctx.globalAlpha = k > 0.65 ? 1 - (k - 0.65) / 0.35 : 1;
      if (b.fast) {
        ctx.font = "900 12px sans-serif"; ctx.lineWidth=3; ctx.strokeStyle="#10091a";
        const y=b.fi*FH+16;
        ctx.strokeText(b.txt,W-42,y); ctx.fillStyle="#ffdf88"; ctx.fillText(b.txt,W-42,y);
        continue;
      }
      drawLib(ctx, "icon.gold", 0, b.x - 4 - ctx.measureText("+" + b.txt).width / 2 - 8, b.y - k * 18 + 6, 0.4);
      ctx.font = "900 14px sans-serif"; ctx.lineWidth = 3.5; ctx.strokeStyle = "#09070c";
      ctx.strokeText(b.txt, b.x, b.y - k * 18); ctx.fillStyle = "#ffe08a"; ctx.fillText(b.txt, b.x, b.y - k * 18);
      ctx.font = "800 10px sans-serif";
      ctx.strokeText(b.sub, b.x, b.y + 12 - k * 18); ctx.fillStyle = "#e8dcc8"; ctx.fillText(b.sub, b.x, b.y + 12 - k * 18);
    }
    for (let i = banners.length - 1; i >= 0; i--) {
      const b = banners[i], k = (now - b.t) / 1000;
      if (k >= 1) { banners.splice(i, 1); continue; }
      ctx.globalAlpha = Math.min(1, 2.5 * (1 - k));
      const y = b.fi * FH + WH + 14;
      ctx.font = "900 13px sans-serif"; ctx.lineWidth = 3; ctx.strokeStyle = "#09070c";
      ctx.strokeText(b.txt, W * 0.62, y); ctx.fillStyle = b.col; ctx.fillText(b.txt, W * 0.62, y);
    }
    ctx.globalAlpha = 1; ctx.textAlign = "left";
  }

  function renderTower(now) {
    const st = S(), tw = $("tower");
    if (activeFi >= st.floors.length) activeFi = st.floors.length - 1;
    FH = 128; ZK = PHONE() ? 1 : 1.5;  // 桌面整条放大 1.5 倍：小人 2 倍变 3 倍，还是整数像素
    const W = Math.max(240, (tw.clientWidth || 600) / ZK), H = FH;
    CW = W;
    const dpr = Math.min(2, devicePixelRatio || 1), k = dpr * ZK;
    if (cv.width !== Math.round(W * k) || cv.height !== Math.round(H * k)) { cv.width = Math.round(W * k); cv.height = Math.round(H * k); }
    // 只画选中的一层：坐标还按“第 fi 层在 fi×FH”算，整体往上平移
    ctx.setTransform(k, 0, 0, k, 0, -activeFi * FH * k);
    ctx.clearRect(0, activeFi * FH, W, H);
    hitList = [];
    drawFloor(activeFi, W, now);
    drawFxLayer(now, W);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    while (flashes.length && now - flashes[0].t > 500) flashes.shift();

    // 飞向顶栏的魔力结晶和卡包
    const fw = Math.round(innerWidth * dpr), fh = Math.round(innerHeight * dpr);
    if (fxc.width !== fw || fxc.height !== fh) { fxc.width = fw; fxc.height = fh; }
    const fxOn = crystals.length > 0 || chests.length > 0;
    if (fxc.classList.contains("off") === fxOn) fxc.classList.toggle("off", !fxOn);
    if (fxOn) { fctx.setTransform(dpr, 0, 0, dpr, 0, 0); fctx.clearRect(0, 0, innerWidth, innerHeight); }
    for (let i = crystals.length - 1; i >= 0; i--) {
      const c = crystals[i], k = (now - c.t0) / c.dur;
      if (k < 0) continue;
      if (k >= 1) { crystals.splice(i, 1); bump($("magic-pill"), "pulse"); continue; }
      const e = k * k;
      const x = (1 - e) * (1 - e) * c.x0 + 2 * (1 - e) * e * c.cx + e * e * c.tx;
      const y = (1 - e) * (1 - e) * c.y0 + 2 * (1 - e) * e * c.cy + e * e * c.ty;
      drawLib(fctx, "icon.gold", 0, x, y + 6, 0.38);
    }
    for (let i = chests.length - 1; i >= 0; i--) {
      const c = chests[i], k = (now - c.t0) / c.dur;
      if (k < 0) continue;
      if (k >= 1) { chests.splice(i, 1); bump($("pack-chip"), "pulse"); continue; }
      const e = 1 - Math.pow(1 - k, 2);
      const x = (1 - e) * (1 - e) * c.x0 + 2 * (1 - e) * e * c.cx + e * e * c.tx;
      const y = (1 - e) * (1 - e) * c.y0 + 2 * (1 - e) * e * c.cy + e * e * c.ty;
      drawLib(fctx, "chest." + Math.min(3, c.tier || 0), 0, x, y + 9, 0.75);
    }
  }

  // ---------- 点地图：点层选层，点格子换装（手机弹底部半屏） ----------
  function hitAt(e, visitors = false) {
    const r = cv.getBoundingClientRect(), x = (e.clientX - r.left) / ZK, y = (e.clientY - r.top) / ZK + activeFi * FH;
    // Preserve equipment and placement targets where the two rows overlap.
    let person;
    for (let i = hitList.length - 1; i >= 0; i--) {
      const h = hitList[i];
      if (x < h.x || x > h.x+h.w || y < h.y || y > h.y+h.h) continue;
      if (h.kind === "visitor") { if (visitors && !person) person = h; continue; }
      return h.kind === "floor" && person ? person : h;
    }
    return person || null;
  }
  const occOf = h => { const fl = S().floors[h.fi]; return h.kind === "item" ? fl.items[h.si] : h.kind === "mob" ? fl.mobs[h.si] : fl.boss; };
  cv.addEventListener("click", e => {
    const h = hitAt(e,true);
    if (!h) return;
    if (h.kind === "visitor") { watchVisitor(h.v,h.look); return; }
    if (h.kind === "floor") return;
    const occ = occOf(h);
    if (pick && (pick.auto != null || pick.kind !== h.kind)) pick = null;
    if (pick && pick.kind === h.kind && pick.uid !== occ) { place(pick.kind, pick.uid, h.fi, h.si); pick = null; return; }
    slotSel = { kind: h.kind, fi: h.fi, si: h.si }; dkKind = h.kind; dkDetail = false;
    setFloor(h.fi);
    if (tab !== "here") { tab = "here"; saveUi(); }
    dirty = true;
  });
  cv.addEventListener("contextmenu", e => {
    e.preventDefault();
    if (sel) { setSel(null); return; }
    const h = hitAt(e);
    if (h && h.kind !== "floor") { const occ = occOf(h); if (occ) { G.uninstall(h.kind, occ); save(); dirty = true; } }
  });
  window.__hits = () => { const r = cv.getBoundingClientRect(); return hitList.filter(h => h.kind !== "floor" && h.kind !== "visitor").map(h => ({ kind: h.kind, fi: h.fi, si: h.si, cx: r.left + (h.x + h.w / 2) * ZK, cy: r.top + (h.y - activeFi * FH + h.h / 2) * ZK })); };
