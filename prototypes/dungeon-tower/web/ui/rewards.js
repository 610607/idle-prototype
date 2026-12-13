  // ---------- 零暂停极速开箱 ----------
  function gotCard(g) {
    if (g.kind === "item") { const it = G.findItem(g.uid); return { art: G.ITEMS[g.id].art, k: t("tab_item"), n: it ? nameOf("item",it) : t("item." + g.id), rar: g.rar, d: it ? itemText(it) : "", badge: `<span class="pb" style="background:#18131c"><span class="rar${g.rar}">${LOC.rar[g.rar]}</span></span>` }; }
    if (g.kind === "mob") { const m = G.findMob(g.uid); return { art: G.MOBS[g.id].art, k: t("tab_mob"), n: m ? nameOf("mob",m) : t("mob." + g.id), rar: g.rar || 0, d: m ? mobText(m).skill : "", badge: (() => { const tot = S().mobs.filter(x => x.id === g.id).length; return g.dup >= 3 ? `<span class="pb up">${t("dup_merge", { n: g.dup })}</span>` : `<span class="pb">${tot > 1 ? t("dup_n", { n: tot }) : t("new")}</span>`; })() }; }
    if (g.kind === "boss") { const b = G.findBoss(g.uid); return { art: G.BOSSES[g.id].art, k: t("tab_boss"), n: t("boss." + g.id), rar: 3, d: b ? bossText(b).skill : "", badge: `<span class="pb ${g.dup ? "up" : ""}">${g.dup ? t("dup_feed") : t("new")}</span>` }; }
    if (g.kind === "glyph") { const gl = findGlyph(g.uid); return { glyph: gl, k: t("tab_glyph"), n: t("affix_name." + g.id) + " " + tierLab(g.t), rar: Math.min(3, Math.floor(((g.t || 1) - 1) / 2)), d: gl ? affixText(gl) : "", badge: "" }; }
    if (g.kind === "soul") return { art: G.BOSSES[g.id].art, k: t("tab_boss"), n: t("boss." + g.id), rar: 2, d: "", badge: `<span class="pb up">${t("got_soul", { n: g.n })}</span>` };
    if (g.kind === "skill") return { art: G.SKILLS[g.id].art, k: t("skill_t"), n: t("skill." + g.id), rar: 2, d: skillText(g.id), badge: `<span class="pb">${t("got_skill")}</span>` };
    return { art: "upgrade", k: "", n: t("got_dust", { n: g.n }), rar: 0, d: "", badge: "" };
  }
  function openPack(all) {
    let r = G.openPack();
    if (!r.ok) return;
    let totalScrapped = Object.assign({ n: 0, dust: 0, magic: 0 }, r.scrapped || {});
    if (all) {
      let n = 1;
      for (;;) {
        const r2 = G.openPack(); if (!r2.ok) break;
        r.got = r.got.concat(r2.got); r.raid = r.raid || r2.raid; n++;
        if (r2.scrapped) { totalScrapped.n += r2.scrapped.n; totalScrapped.dust += r2.scrapped.dust; totalScrapped.magic += r2.scrapped.magic; }
      }
      r.n = n;
    }
    save();
    for (const g of r.got) if (g.kind === "skill") { const i = S().slots.indexOf(null); if (i >= 0 && !S().slots.includes(g.id)) G.setSkill(i, g.id); }
    const keep = r.got.filter(g => g.kind !== "scrapped");
    const gear = g => (g.kind === "item" || g.kind === "mob" || g.kind === "boss") && g.uid ? findAny(g.kind, g.uid) : null;
    for (const g of keep) { const o = gear(g); g.up = o && !G.placeOf(g.kind, o.uid) ? upTarget(g.kind, o) : null; }
    const score = g => (g.hunt ? 1000 : 0) + (g.kind === "boss" ? 500 : g.kind === "skill" ? 400 : g.kind === "glyph" ? 300 + (g.t || 1) : 0) + (g.up ? 200 : 0) + (g.kind === "item" || g.kind === "mob" ? (g.rar || 0) * 20 : 0);
    const pw = g => { const o = gear(g); return o ? power(g.kind, o) : 0; };
    keep.sort((a, b) => score(b) - score(a) || pw(b) - pw(a));
    const cap = PHONE() ? 15 : 14, shown = keep.slice(0, cap), folded = keep.length - shown.length;
    const sumParts = [];
    if (folded > 0) sumParts.push(t("pack_summary", { n: folded }));
    if (totalScrapped.n > 0) sumParts.push(t("auto_scrapped", { n: totalScrapped.n, d: totalScrapped.dust, m: nf(totalScrapped.magic) }));
    const cellOf = (g, i) => {
      const o = gear(g), delay = `style="animation-delay:${Math.min(180, i * 24)}ms"`;
      if (o) return cellHtml(g.kind, o, { mark: g.up ? "up" : "new", nodrag: true }).replace("<button ", `<button data-gi="${i}" ${delay} `);
      const c = gotCard(g);
      if (c.glyph) return glyphCell(c.glyph, {}).replace('<button ', `<button data-gi="${i}" ${delay} `).replace(/ data-uid="\d+"/, "");
      return `<button class="cell r${c.rar}" data-gi="${i}" ${delay}><div class="art-icon c-art" style="${artStyle(c.art, 48)}"></div><span class="c-nm">${c.n}</span></button>`;
    };
    const el = $("offer");
    // 有比身上强的，先选上第一张，直接出“去换上”（不做一键全换，设计者 12-11）
    let picked = shown.findIndex(g => g.up && gear(g)), debut = !RM;
    const highlight = shown.some(g => g.hunt || g.rar === 3 || g.kind === "boss");
    const chestTier = r.n ? 3 : Math.min(3, r.tier || 0), openT0 = performance.now();
    // 宝箱落下，开盖后飞出金币。
    const playChest = () => {
      const c = el.querySelector(".pk-anim"); if (!c) return;
      const k = c.getContext("2d"), el2 = performance.now() - openT0;
      k.setTransform(2, 0, 0, 2, 0, 0); k.clearRect(0, 0, 64, 48);
      const a = RM ? 1 : Math.min(1, el2/650);
      const bounce = Math.round(Math.abs(Math.sin(a*Math.PI*3))*(1-a)*10);
      const chest = LIBM["chest."+chestTier][0];
      const [cx,cy] = chest, gap = a < .35 ? 0 : Math.round(Math.min(1,(a-.35)*5)*7);
      k.imageSmoothingEnabled = false;
      const y = 10-bounce;
      if (gap) { k.fillStyle="#ffe687"; k.fillRect(17,y+14-gap,30,gap+3); }
      k.drawImage(LIBI,cx,cy,48,20,14,y-gap,36,15);
      k.drawImage(LIBI,cx,cy+20,48,28,14,y+15,36,21);
      if (gap && !RM) {
        const t = (a-.35)/.65;
        if (highlight) {
          drawCue(k,"fx.ring",32,21,t);
          drawCue(k,"fx.stars",20,22,t,.8);
          drawCue(k,"fx.stars",44,22,t,.8,true);
        }
        drawCue(k,"fx.spark",32,20,t);
        drawLib(k,"icon.gold",0,32,24-Math.round(12*Math.sin((a-.35)*4)),.27);
      }
      if (a<1 && el.querySelector(".pk-anim") === c) requestAnimationFrame(playChest);
    };
    const render = () => {
      const g = shown[picked], o = g && gear(g);
      let info = `<div class="offer-pick small">${t("pack_pick_tip")}</div>`;
      if (g) {
        const c = gotCard(g), occ = o && g.up ? findAny(g.kind, slotOcc(g.kind, g.up.fi, g.up.si)) : null;
        info = `<div class="offer-pick"><b class="rar${c.rar}">${c.n}</b>${c.hunt || g.hunt ? " · " + t("hunt.found", { region: regionName(g.hunt.region) }) : ""}<br>${o ? (occ ? `<span class="bar-l">${nameOf(g.kind,occ)} → ${diffLine(g.kind, occ, o)}</span>` : g.up ? t("pack_empty_slot", { n: S().floors[g.up.fi].depth }) : statLine(g.kind, o)) : c.d}</div>`;
      }
      const goUp = o && g.up;
      el.innerHTML = `<div class="offer-panel${debut ? " debut" : ""}">
        <div class="offer-head"><canvas class="pk-anim" width="128" height="96"></canvas><div class="offer-title">${r.n ? t("pack_t_all", { n: r.n }) : LOC.tier[r.tier || 0] + " · " + t(r.raid ? "pack_t_raid" : "pack_t", { region: regionName(r.region) })}</div><span class="live-tag">${t(paused ? "pack_paused" : "pack_live_note")}</span></div>
        ${sumParts.length ? `<div class="offer-sum">${sumParts.join(" · ")}</div>` : ""}
        <div class="offer-cells">${shown.map(cellOf).join("")}</div>
        ${info}
        <div class="row-btns">${goUp ? `<button class="gold" id="equip-drop">${t("pack_go", {n:S().floors[goUp.fi].depth})}</button>` : ""}<button class="${goUp ? "" : "gold"}" id="take-all">${t("take_all")}</button>${S().packs.length ? `<button id="next-pack">${t("open_next", { n: S().packs.length })}</button>` : ""}</div></div>`;
      for (const c of el.querySelectorAll("[data-gi]")) if (+c.dataset.gi === picked) c.classList.add("sel");
      debut = false;
      $("take-all").onclick = close;
      if (goUp) {
        const {fi,si} = goUp, before = slotOcc(g.kind,fi,si);
        $("equip-drop").onclick = () => {
          if (!gear(g) || G.placeOf(g.kind,o.uid) || slotOcc(g.kind,fi,si) !== before) {
            g.up = null; render(); return;
          }
          place(g.kind,o.uid,fi,si);
          close();
          tab = "here"; setFloor(fi); dkKind = g.kind;
          dkAuto = false; dkDetail = false; pick = null; onlyBetter = null;
          slotSel = {kind:g.kind,fi,si}; lastTab = null; saveUi();
        };
      }
      const np = $("next-pack"); if (np) np.onclick = () => { close(); openPack(S().packs.length > 1); };
      playChest();
    };
    const close = () => { el.classList.remove("on"); dirty = true; renderHUD(); };
    el.onclick = e => { const c = e.target.closest("[data-gi]"); if (!c) return; picked = +c.dataset.gi === picked ? -1 : +c.dataset.gi; render(); };
    render();
    el.classList.add("on");
    dirty = true;
  }
  // 开到的件该不该上：和同类现役里最弱的一件比，或者同类还有空槽
  function upTarget(kind, o) {
    const st = S(), p = power(kind, o);
    let best = null, minP = Infinity;
    const order = st.floors.map((_, i) => i).sort((a, b) => (b === activeFi) - (a === activeFi));
    for (const fi of order) {
      const fl = st.floors[fi], row = kind === "boss" ? [fl.boss] : kind === "item" ? fl.items : fl.mobs;
      for (let si = 0; si < row.length; si++) {
        if (row[si] == null) return { fi, si };
        const q = power(kind, findAny(kind, row[si]));
        if (q < minP) { minP = q; best = { fi, si }; }
      }
    }
    return best && p > minP * UP ? best : null;
  }
