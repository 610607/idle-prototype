  // ---------- 引擎事件消费 ----------
  let lastJailToast = -1e9, lastEscToast = -1e9, lastLostToast = -1e9, lastChainToast = -1e9, chainSeen = -1, lastHeatTip = -1e9;
  function ingestFx() {
    const now = performance.now();
    let mpR = null, pkR = null, cvR = null;
    const mpGet = () => mpR || (mpR = $("magic-pill").getBoundingClientRect());
    const pkGet = () => pkR || (pkR = $("pack-chip").getBoundingClientRect());
    const cvGet = () => cvR || (cvR = cv.getBoundingClientRect());
    // 动效分档：×3 去掉 0 档（挨打闪白、出手前冲），×10 只留 2 档以上；不是选中层的也只留 1 档以上
    const tier0 = fi => !RM && speed < 3 && (fi == null || fi === activeFi || speed === 1);
    const pop = (fi, pos, txt, col, big, key, at) => {
      if (!pos) return;
      if (speed >= 10 || (!big && speed > 3)) return;
      if (key != null) { if (now - (popGate[key] || 0) < (big ? 460 : 280)) return; popGate[key] = now; }
      const baseY = Math.max(fi * FH + 16, pos[1] - 58);
      const stack = pops.filter(p => Math.abs(p.x - pos[0]) < 68 && Math.abs(p.y - baseY) < 34 && now - p.t < 620).length;
      if (stack >= 3 && at == null) return;
      if (pops.filter(p => p.fi === fi && now - p.t < 700).length >= 3) return;
      if (pops.length > 18) pops.shift();
      pops.push({ fi, x: pos[0] + (Math.random() - 0.5) * 6, y: baseY - Math.min(stack, 2) * 14, txt, col, big, t: at ?? now });
    };
    const st0 = S(), cc = st0.chainCut || 0;
    if (cc > chainSeen) { if (chainSeen >= 0 && now - lastChainToast > 60000) { lastChainToast = now; toast(t("chain_full")); } chainSeen = cc; } else if (chainSeen < 0) chainSeen = cc;
    if (now - lastHeatTip > 90000 && st0.autoHeat === false && G.heatOf(st0.region) < G.heatCapOf(st0.region)) {
      const m = G.metrics();
      if (m.avgClearS > 0 && m.avgClearS < (B.fast_clear_s || 3) && m.stopsPerMin >= 3) { lastHeatTip = now; toast(t("heat_low_tip")); bump($("heat-chip"), "pulse"); }
    }
    for (const fx of G.drainFx()) {
      if (fx.type === "raid_snapshot") { recordCrossing(fx); continue; }
      if (fx.type === "feat") { toast(t("feat." + fx.id)); for (const w in TAB_FEAT) if (TAB_FEAT[w] === fx.id) newTabs.add(w); dirty = true; continue; }
      if (fx.type === "hit") {
        if (!RM && fx.fi === activeFi && speed < 10 && fx.src === "item") {
          const p = vpos[fx.vid];
          if (p && p[2] === fx.fi && G.findItem(fx.uid)?.id === "spikes")
            spawnFx("fx.spikes",p[0],p[1]-1,{vid:fx.vid,fps:20});
        }
        if (!tier0(fx.fi)) continue;
        if (fx.src === "item") {
          lunges["i" + fx.uid] = now;
          const ip = ipos[fx.fi + ":" + fx.si], vp = vpos[fx.vid];
          if (ip && vp && vp[2] === fx.fi && beams.length < 16) beams.push({ fi: fx.fi, x0: ip[0], y0: ip[1], x1: vp[0], y1: vp[1] - 20, col: (G.DATA.hits[fx.elem]?.color) || "#ffe08a", t: now });
        }
        if (fx.src === "mob") lunges["m" + fx.uid] = now;
        if (fx.src === "boss") lunges["b" + fx.uid] = now;
        hurts["v" + fx.vid] = now;
        const vp = vpos[fx.vid];
        if (vp && vp[2] === fx.fi && fx.fi === activeFi) {
          const cue = fx.elem === "blade" && fx.src === "mob" ? "fx.claw" : ELEM_FX[fx.elem] || "fx.impact";
          spawnFx(cue,vp[0],vp[1]-22,{flip:true});
        }
      } else if (fx.type === "mob_atk" || fx.type === "boss_atk") {
        if (!RM && speed < 10) lunges[(fx.type === "mob_atk" ? "m" : "b") + fx.uid] = now;
        // The hit event already paints the strike. Keep the lunge at 3x.
      } else if (fx.type === "v_atk") {
        if (!RM && speed < 10) lunges["v" + fx.vid] = now;
        if (tier0(fx.fi)) { hurts[(fx.boss ? "b" : "m") + fx.uid] = now; const mp = mpos[fx.uid]; if (mp && fx.fi === activeFi) spawnFx("fx.impact", mp[0] - 4, mp[1], { fps: 20 }); }
      } else if (fx.type === "boss_down") {
        // 层主倒下：提示条写哪层、多久复活，那层闪红
        const b = G.findBoss(fx.uid), fl = S().floors[fx.fi];
        if (b && fl) { toast(t("boss_fell", { n: fl.depth, name: nameOf("boss", b), s: reviveTime(b.revive) })); flashes.push({ fi: fx.fi, t: now, rgb: "255,90,70" }); }
      } else if (fx.type === "revive") {
        if (!RM) riseAt[fx.uid] = now;
        const mp = mpos[fx.uid]; if (mp && fx.fi === activeFi) spawnFx("fx.heal", mp[0], mp[1] + 12, { fps: 18 });
      } else if (fx.type === "react") {
        // 连锁逐环亮：每环间隔 420ms×0.85^i，最短 110ms
        const r = G.REACTIONS[fx.rid], p = vpos[fx.vid];
        const lbl = fx.spill ? "+" + nf(fx.spill) : fx.mult ? "+" + fx.mult : "";
        let at = now;
        if (!RM && speed < 10) {
          const c = chains[fx.vid] && now < chains[fx.vid].next + 600 ? chains[fx.vid] : (chains[fx.vid] = { i: 0, next: now });
          at = Math.max(now, c.next); c.next = at + Math.max(110, 420 * Math.pow(0.85, c.i)); c.i++;
        }
        // 反应名：头顶闪一下的小标（不飘、不写括号）；数字照常往上飘，和别的字错开一行
        if (p && fx.fi === activeFi && tags.length < 8 && !tags.some(g => g.vid === fx.vid && g.txt === t("reaction." + fx.rid) && Math.abs(g.t - at) < 300)) tags.push({ vid: fx.vid, txt: t("reaction." + fx.rid), col: (r && r.color) || "#ffe08a", t: at });
        if (lbl) pop(fx.fi, p, lbl, (r && r.color) || "#ffe08a", false, null, at);
        if (p && fx.fi === activeFi) spawnFx("fx.ring", p[0], p[1] - 22, { delay: at - now, fps: 18 });
      } else if (fx.type === "settle") {
        const pos = vpos[fx.vid];
        if (pos && !RM && (fx.end === "dead" || fx.end === "dual" || fx.end === "captured" || fx.end === "fled") && ghosts.length < 12 && speed < 10) {
          const v = { kind: fx.kind };
          ghosts.push({ kind: v.kind, look: pos[3], x: pos[0], y: pos[1], t: now, dur: fx.end === "fled" ? 700 : 900, mode: fx.end === "fled" ? "run" : "fall" });
          if (fx.end !== "fled" && fx.fi === activeFi) { spawnFx("fx.skull", pos[0], pos[1] - 30, { fps: 12 }); spawnFx("fx.spark", pos[0], pos[1] - 20, { fps: 14, delay: 120 }); }
        }
        if (fx.end !== "escaped") {
          const batch = speed >= 10 && bursts.find(b => b.fi === fx.fi && b.fast && now - b.t < 550);
          if (batch) { batch.n += fx.gained; batch.txt = "+" + nf(batch.n); }
          else if (pos && !bursts.some(b => Math.abs(b.x - pos[0]) < 44 && Math.abs(b.y - pos[1]) < 60 && now - b.t < 460)) {
            bursts.push({ fi: fx.fi, n:fx.gained, fast:speed>=10, x:pos[0], y: Math.max(fx.fi * FH + 30, pos[1] - 48), txt: "+" + nf(fx.gained), sub: t("end_" + fx.end) + " ×" + fx.mult, t: now });
          }
          if (!RM && crystals.length < 10) {
            const br = cvGet(), mp = mpGet();
            const on = pos && fx.fi === activeFi, x0 = br.left + (on ? pos[0] * ZK : br.width * 0.5), y0 = br.top + (on ? (pos[1] - 20 - activeFi * FH) * ZK : br.height * 0.5);
            for (let k = 0; k < Math.min(4, 1 + Math.floor(Math.log10(fx.gained + 1))); k++) {
              crystals.push({ x0, y0, tx: mp.left + 16, ty: mp.top + 14, cx: (x0 + mp.left) / 2 + (Math.random() - 0.5) * 80, cy: Math.min(y0, mp.top) - 20, t0: now + k * 40, dur: 480 });
            }
          }
        }
        delete vpos[fx.vid]; delete lunges["v" + fx.vid]; delete hurts["v" + fx.vid]; delete chains[fx.vid];
      } else if (fx.type === "cast") {
        flashes.push({ fi: fx.fi, t: now, rgb: "175,150,255" });
        if (fx.fi === activeFi) { let k = 0; for (const id in vpos) { const vp = vpos[id]; if (vp[2] === fx.fi && k < 5) spawnFx("fx.bolt", vp[0], vp[1] - 26, { delay: 60 * k++, fps: 18 }); } }
        if (!banners.some(b => b.fi === fx.fi && now - b.t < 900)) banners.push({ fi: fx.fi, txt: t("skill." + fx.id), col: "#dfd2ff", t: now });
        bump($("skillbar").children[fx.slot], "fire");
      } else if (fx.type === "boss_skill") {
        if (!RM) lunges["b" + fx.uid] = now;
        if (fx.fi === activeFi) { let k = 0; for (const id in vpos) { const vp = vpos[id]; if (vp[2] === fx.fi && k < 5) spawnFx("fx.boom", vp[0], vp[1] - 22, { delay: 70 * k++, fps: 16 }); } }
        if (!banners.some(b => b.fi === fx.fi && now - b.t < 900)) banners.push({ fi: fx.fi, txt: t("boss_skill." + fx.id).split("：")[0], col: "#ffb08a", t: now });
      } else if (fx.type === "boss_enter") {
        flashes.push({ fi: fx.fi, t: now, rgb: "210,75,60" });
        { const fl = S().floors[fx.fi], mp = fl && fl.boss && mpos[fl.boss]; if (mp && fx.fi === activeFi) spawnFx("fx.dark", mp[0], mp[1], { sc: 2, fps: 18 }); }
        banners.push({ fi: fx.fi, txt: t("exposed"), col: "#ff8a78", t: now });
      } else if (fx.type === "vskill") {
        pop(fx.fi, vpos[fx.vid], t("vskill." + fx.id), "#9fd0ff", true);
      } else if (fx.type === "pack_drop" || fx.type === "pack_auto") {
        if (!RM && chests.length < 6) {
          const br = cvGet(), pk = pkGet();
          const x0 = br.left + br.width * 0.55, y0 = br.top + br.height * 0.5;
          chests.push({ x0, y0, tx: pk.left + pk.width / 2, ty: pk.top + pk.height / 2, cx: (x0 + pk.left) / 2, cy: Math.min(y0, pk.top) - 26, tier: fx.tier || 0, t0: now, dur: 580 });
        }
        if (fx.type === "pack_drop" && fx.tier >= 2) toast(t("toast_pack_t", { tier: LOC.tier[fx.tier] }));
        dirty = true;
      } else if (fx.type === "word") {
        wordPop(fx.id);
      } else if (fx.type === "capture") {
        const inmate = S().jail?.find(e => e.visitorId === fx.vid);
        const face = inmate && dolls.badge(dolls.member(inmate,fx.kind,"captive",S().seed));
        toast(t("cap_t", { name: advName(fx) || t("kind." + fx.kind) }),face); bump($("page-nav").querySelector('[data-w="team"]'), "pulse"); dirty = true;
      } else if (fx.type === "jail_full") {
        if (now - lastJailToast > 30000) { lastJailToast = now; toast(t("cap_full_t")); }
      } else if (fx.type === "recruit") {
        const o = fx.kind === "boss" ? G.findBoss(fx.uid) : fx.kind === "mob" ? G.findMob(fx.uid) : null;
        toast(fx.kind === "soul" ? t("recruit_soul_t") : t(fx.kind === "boss" ? "recruit_boss_t" : "recruit_mob_t", { name: advName(o) || nameOf(fx.kind, o) }), o && dolls.badge(allyLook(fx.kind,o))); dirty = true;
      } else if (fx.type === "ransom") {
        toast(t("ransom_t", { g: nf(fx.n) })); dirty = true;
      } else if (fx.type === "pack_up") {
        toast(t("pack_up", { tier: LOC.tier[2] }));
      } else if (fx.type === "pack_lost") {
        if (now - lastLostToast > 15000) { lastLostToast = now; toast(t("pack_full_tip")); }
      } else if (fx.type === "ladder") {
        toast(t("ladder_got", { n: fx.n, what: fx.got.kind === "skill" && fx.got.id ? t("skill." + fx.got.id) : t("ladder." + fx.got.kind) }));
      } else if (fx.type === "heat_open") {
        bump($("heat-chip"), "pulse");
        if (fx.n === B.raid_gate || fx.n % 5 === 0) toast(t("heat_open", { n: fx.n }));
      } else if (fx.type === "party" && fx.treasure) {
        toast(t("toast_treasure"));
      } else if (fx.type === "party_lost") {
        if (fx.raid) raidResult(false);
        else if (now - lastEscToast > 22000) { lastEscToast = now; toast(t("toast_escaped", { n: fx.n })); }
      } else if (fx.type === "raid_win") {
        // 3 档：只有打退讨伐队才震屏
        if (!RM && $("tower").animate) $("tower").animate([{ transform: "translate(0,0)" }, { transform: "translate(-4px,2px)" }, { transform: "translate(4px,-2px)" }, { transform: "translate(-2px,1px)" }, { transform: "translate(0,0)" }], { duration: 320 });
        raidResult(true, fx.region); dirty = true;
      } else if (fx.type === "region_open") {
        setTimeout(() => toast(t("toast_region", { name: regionName(fx.id) })), 1400);
      } else if (fx.type === "goal") {
        toast(t("toast_goal", { kind: t("kind." + fx.kind), tier: fx.tier, n: Math.round(B.goal_bonus * 100) }));
      } else if (fx.type === "install" || fx.type === "uninstall" || fx.type === "levelup" || fx.type === "slot" || fx.type === "dig" || fx.type === "rune") {
        if (fx.fi != null) flashes.push({ fi: fx.fi, t: now, rgb: "255,224,138" });
        if (fx.fi === activeFi && fx.uid) { const mp = mpos[fx.uid] || (fx.si != null && ipos[fx.fi + ":" + fx.si]); if (mp) spawnFx("fx.stars", mp[0], mp[1], { fps: 20 }); }
        if (fx.uid) glowUids.add(fx.uid);
        dirty = true;
      }
    }
  }
