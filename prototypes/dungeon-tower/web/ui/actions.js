  // ---------- 选中与交互 ----------
  function setSel(s) {
    sel = s; dirty = true;
    if (s) G.markSeen(s.uid);
  }
  $("hint").addEventListener("click", e => { if (e.target.closest("[data-cancel]")) setSel(null); });
  function place(kind, uid, fi, si) {
    const from = G.placeOf(kind, uid);
    if (from && from.fi === fi && from.si === si) return;
    const r = G.install(kind, uid, fi, si);
    if (!r.ok) { toast(t("slot_full")); return; }
    if (r.swapped && from) toast(t("positions_swapped", { a: nameOf(kind, findAny(kind, uid)), b: nameOf(kind, findAny(kind, r.swapped)) }));
    else if (r.swapped) toast(t("swapped2", { a: nameOf(kind, findAny(kind, uid)), b: nameOf(kind, findAny(kind, r.swapped)) }));
    else toast(t("put_done", { name: nameOf(kind, findAny(kind, uid)) }));
    G.markSeen(uid); save(); dirty = true;
  }
  function doTodo(k) {
    if (k === "deploy") { const r = G.deployAll(); pick = null; slotSel = null; dkAuto = true; toast(r.ok ? t("deployed", { n: r.n }) : t("nothing_fill")); save(); dirty = true; }
    else if (k === "raid") { const b = document.createElement("button"); b.dataset.raid = "1"; act(b); }
    else if (k === "pack") { if (S().packs.length) openPack(S().packs.length > 1); }
    else if (k === "rune") { tab = "rune"; dirty = true; saveUi(); }
    else if (k.startsWith("region:")) { const id = k.slice(7); if (G.setRegion(id).ok) { toast(t("region_now", { name: regionName(id) })); save(); dirty = true; } }
    renderHUD();
  }
  function act(b) {
    const d = b.dataset;
    let r = { ok: true };
    if (d.dress) { const [kind,uid] = d.dress.split(":"); openWardrobe(kind, +uid); return; }
    if (d.tnode) { runeSel = d.tnode; dirty = true; return; }
    if (d.btree) { openBossTree(+d.btree); return; }
    if (d.rune) {
      r = G.buyRune(d.rune);
      if (r.ok) {
        toast(t("rune_bought", { name: runeName(r.id), lv: r.lv }));
        if (r.stat === "dig_b2" || r.stat === "dig_b3" || r.stat === "slot_cap") { const dp = G.deployAll(); if (dp.n) toast(t("dug_filled", { n: dp.n })); }
      }
    } else if (d.cube != null) {
      // 结果留在台上：先记下这一次会用掉的几件（引擎按同样的顺序取前 N 件）
      const [ck, cr] = d.cube.split(":"), eaten = G.cubeMergeable(+cr, ck).slice(0, G.cubeNeed(ck)).map(o => nameOf(ck, o));
      r = G.cubeMerge(+cr, ck);
      if (r.ok) { const o = findAny(ck, r.uid); toast(t("cube_merged", { name: nameOf(ck, o), r: LOC.rar[r.rar] })); cubeLast = { kind: ck, uid: r.uid, eaten }; peek = null; }
      else toast(t("cube_need", { n: G.cubeNeed(ck), r: LOC.rar[+cr] }));
    } else if (d.cubeall) {
      // 全部合成：只合当前这一档，合到不够数为止
      const [ck, cr] = d.cubeall.split(":"), made = [], need = G.cubeNeed(ck);
      let eaten = 0;
      while (G.cubeMergeable(+cr, ck).length >= need && made.length < 200) { const m = G.cubeMerge(+cr, ck); if (!m.ok) break; made.push(m); eaten += need; }
      r = { ok: made.length > 0 };
      if (r.ok) { const m = made[made.length - 1]; cubeLast = { kind: ck, uid: m.uid, eaten: [t("cb_ate_n", { n: eaten, r: LOC.rar[+cr] })] }; peek = null; toast(t("merged_list", { list: made.slice(0, 4).map(x => LOC.rar[x.rar] + " " + nameOf(x.kind, findAny(x.kind, x.uid) || { id: x.id, rar: x.rar })).join("、") + (made.length > 4 ? t("and_more", { n: made.length }) : "") })); }
    } else if (d.short) { b.classList.remove("shake"); void b.offsetWidth; b.classList.add("shake"); const du = $("wk-dust"); if (du) { du.classList.add("dust-red"); setTimeout(() => du.classList.remove("dust-red"), 300); } return; }
    else if (d.wtab) { wkTab = d.wtab; peek = null; armKey = null; if (wkTab === "store") wkAuto = true; lastTab = null; saveUi(); dirty = true; return; }
    else if (d.ck) { cubeKind = d.ck; cubeRar = null; peek = null; dirty = true; return; }
    else if (d.cr != null) { cubeRar = +d.cr; peek = null; dirty = true; return; }
    else if (d.sk) { scrapKind = d.sk; peek = null; armKey = null; dirty = true; return; }
    else if (d.sr != null) { scrapRar = +d.sr; peek = null; armKey = null; dirty = true; return; }
    else if (d.fpop) { wkFpop = !wkFpop; dirty = true; return; }
    else if (d.wf) { if (d.wf === "unl") wkUnl = !wkUnl; else if (d.wf === "idle") wkIdle = !wkIdle; else wkOpen = !wkOpen; wkRank = new Map(); dirty = true; return; }
    else if (d.wsort) { wkSort = d.wsort; wkRank = new Map(); dirty = true; return; }
    else if (d.goslot) {
      // 仓库卡“去 Bn”：跳到层主页选中它的槽，层主页给“回仓库”
      const [k, fi, si] = d.goslot.split(":"); slotSel = { kind: k, fi: +fi, si: +si }; setFloor(+fi); tab = "here"; dkKind = k; pick = null; dkDetail = PHONE(); dkAuto = false; wkBack = true; lastTab = null; saveUi(); dirty = true; return;
    }
    else if (d.wkback) { wkBack = false; tab = "bag"; wkTab = "store"; lastTab = null; saveUi(); dirty = true; return; }
    else if (d.peekx) { peek = null; dirty = true; return; }
    else if (d.ascrap != null) { const x = +d.ascrap; r = x < 0 ? G.setAutoScrap(false) : G.setAutoScrap(true, x); }
    else if (d.equip) {
      const [k, u, fi, si] = d.equip.split(":"), o = findAny(k, +u);
      if (!o || G.placeOf(k, +u)) return;
      place(k, +u, +fi, +si); tab = "here"; setFloor(+fi); dkKind = k; dkAuto = false; dkDetail = false; pick = null; onlyBetter = null;
      slotSel = { kind: k, fi: +fi, si: +si }; lastTab = null; saveUi(); dirty = true; return;
    }
    else if (d.unl) wkUnl = !wkUnl;
    else if (d.merge) r = G.merge(+d.merge);
    else if (d.mmerge) r = G.mergeMob(+d.mmerge);
    else if (d.feed) r = G.feedBoss(+d.feed);
    else if (d.lock) r = G.lockItem(+d.lock);
    else if ((d.scrap || d.scrapm) && needSure(d.scrap ? "item" : "mob", +(d.scrap || d.scrapm)) && !armed("s:" + (d.scrap || d.scrapm))) { arm("s:" + (d.scrap || d.scrapm)); return; }
    else if (d.scrap) { r = G.scrap(+d.scrap); if (r.ok) { toast(t("scrap_got", { d: r.dust, m: nf(r.magic) })); setSel(null); } }
    else if (d.scrapm) { r = G.scrapMob(+d.scrapm); if (r.ok) { toast(t("scrap_got", { d: r.dust, m: nf(r.magic) })); setSel(null); } }
    else if (d.lvb) r = G.levelBoss(+d.lvb);
    else if (d.recruit) { r = G.recruit(+d.recruit); if (r.ok && r.kind !== "soul") teamSel = { kind: r.kind, uid: r.uid, id: (r.kind === "boss" ? G.findBoss(r.uid) : G.findMob(r.uid)).id }; }
    else if (d.release) r = G.release(+d.release);
    else if (d.awk) { const b0 = G.findBoss(+d.awk), a0 = b0 && artOf("boss", b0), s0 = b0 && bossText(b0).skill; r = G.awaken(+d.awk); if (r.ok) awakenPop(b0, a0, s0); }
    else if (d.gscrap) { r = G.scrapGlyph(+d.gscrap); if (r.ok) { toast(t("gl_scrapped", { n: r.dust })); sel = null; } }
    else if (d.ilvl) { r = G.raiseIlvl(+d.ilvl); if (r.ok) toast(t("ilvl_done", { n: G.ilvlTarget() })); }
    else if (d.form != null) { const [u, id] = d.form.split(":"); r = G.setForm(isNaN(+u) ? u : +u, id || null); revealForm = r.ok && !RM && tab === "team"; }
    else if (d.team) { const [k, id] = d.team.split(":"); teamSel = { kind: k, id }; teamJump = true; dirty = true; return; }
    else if (d.jailtog) { jailOpen = !jailOpen; dirty = true; return; }
    else if (d.reroll || d.reforge) {
      // 结果写回原行：原行闪金，升档再飘一个“T3 → T4”；按钮不挪
      const [u, a] = (d.reroll || d.reforge).split(":"), it = G.findGear(+u), t0 = it.affixes[+a].t || 1, old = affixText(it.affixes[+a]);
      r = d.reroll ? G.reroll(+u, +a) : G.reforge(+u, +a);
      if (r.ok) (S().coach || (S().coach = {})).rerolled = 1;
      if (r.ok) { const t1 = it.affixes[+a].t || 1; flash = { uid: +u, ai: +a, until: performance.now() + 1800, old, up: t1 > t0 ? `${tierLab(t0)} → ${tierLab(t1)}` : "" }; }
    }
    else if (d.gpick) { gpick = d.gpick === "1" && !gpick; dirty = true; return; }
    else if (d.lsock) { const [gu, lu] = d.lsock.split(":").map(Number), gl = findGlyph(lu); r = G.socketGlyph(gu, lu); if (r.ok) { toast(t("qs_done", { name: t("affix_name." + gl.id) })); if (r.word) wordPop(r.word); } }
    else if (d.pull) { const [u, a] = d.pull.split(":").map(Number); r = G.unsocketGlyph(u, a); if (r.ok) { toast(t("gl_pulled", { name: t("affix_name." + r.glyph.id) })); affSel = null; } }
    else if (d.gmerge) { r = G.mergeGlyph(+d.gmerge); if (r.ok) toast(t("gl_merged", { name: t("affix_name." + findGlyph(+d.gmerge).id), t: findGlyph(+d.gmerge).t })); }
    else if (d.off) { const [k, u] = d.off.split(":"); r = G.uninstall(k, +u); }
    else if (d.setsk) { const [i, id] = d.setsk.split(":"); r = G.setSkill(+i, id); }
    else if (d.mergeall) { r = G.mergeAll(); toast(r.ok ? t("merged_list", { list: r.made.slice(0, 4).map(m => LOC.rar[m.rar] + " " + nameOf(m.kind, { id: m.id, rar: m.rar })).join("、") + (r.made.length > 4 ? t("and_more", { n: r.made.length }) : "") }) : t("nothing_merge")); }
    else if (d.scrapall != null) {
      const key = "sa:" + scrapKind + ":" + d.scrapall;
      if (+d.scrapall >= 2 && !armed(key)) { arm(key); return; }
      armKey = null; peek = null; r = G.scrapAll(+d.scrapall, scrapKind === "all" ? undefined : scrapKind); toast(r.ok ? t("scrap_got", { d: r.dust, m: nf(r.magic) }) : t("nothing_scrap")); }
    else if (d.filter) filter = d.filter;
    else if (d.bk) { bagKind = d.bk; filter = "all"; gpick = false; if (sel && (sel.kind === "glyph") !== (bagKind === "glyph")) sel = null; }
    else if (d.gjump) { const [k, fi, si] = d.gjump.split(":"); wkBack = true; slotSel = { kind: k, fi: +fi, si: +si }; setFloor(+fi); setSel(null); tab = "here"; dkKind = k; pick = null; dkDetail = true; lastTab = null; saveUi(); dirty = true; return; }
    else if (d.slot) { const [k, fi, si] = d.slot.split(":"); slotSel = { kind: k, fi: +fi, si: +si }; setFloor(+fi); setSel(null); tab = "here"; dkKind = k; dirty = true; return; }
    else if (d.feat) { G.setAutoFeat(d.feat, !G.autoOn(d.feat)); lastTab = null; }
    else if (d.toggle) { if (d.toggle === "open") G.setAutoOpen(!S().autoOpenOn); else G.setAutoScrap(!S().autoScrapOn); lastTab = null; }
    else if (d.scraprar != null) { G.setAutoScrap(S().autoScrapOn, +d.scraprar); lastTab = null; }
    else if (d.rmtog) { rmUser = !rmUser; RM = RM_SYS || rmUser; document.documentElement.classList.toggle("still",RM); saveUi(); lastTab = null; dirty = true; return; }
    else if (d.td) { doTodo(d.td); return; }
    else if (d.dk) { dkKind = d.dk; onlyBetter = null; if (slotSel && slotSel.kind !== dkKind) slotSel = null; pick = null; dkDetail = false; }
    else if (d.better) onlyBetter = !lastBetter;
    else if (d.buy) { const [k, fi] = d.buy.split(":"); r = G.buySlot(+fi, k); if (!r.ok) toast(t("need_magic")); }
    else if (d.do) {
      const k = slotSel ? slotSel.kind : pick && pick.kind;
      if (d.do === "detail") { dkDetail = !dkDetail; dirty = true; return; }
      if (d.do === "forge") { const [kk, u] = d.u.split(":"); tab = "bag"; wkTab = "store"; peek = null; bagKind = "all"; affSel = null; filter = "all"; setSel({ kind: kk, uid: +u }); lastTab = null; saveUi(); return; }
      if (d.do === "off") { const u = slotOcc(slotSel.kind, slotSel.fi, slotSel.si); if (u) { r = G.uninstall(slotSel.kind, u); toast(t("drop_off")); } }
      if (d.do === "fill1") {
        const best = S()[kindOf[k]].filter(o => !G.placeOf(k, o.uid)).sort((a, b) => power(k, b) - power(k, a))[0];
        if (best) place(k, best.uid, slotSel.fi, slotSel.si);
      }
      if (d.do === "put" && pick) {
        const to = slotSel && slotSel.kind === pick.kind ? slotSel : firstEmpty(pick.kind, activeFi);
        if (to) { place(pick.kind, pick.uid, to.fi, to.si); pick = null; }
      }
      dkDetail = false;
    }
    else if (d.exp) { const raw = G.exportSave(), box = $("save-box"); if (box) box.value = raw; try { navigator.clipboard.writeText(raw).then(() => toast(t("save_copied")), () => {}); } catch (e) {} return; }
    else if (d.imp) { const box = $("save-box"); if (box && box.value.trim() && window.__import(box.value.trim())) { toast(t("save_loaded")); lastTab = null; } else toast(t("save_bad")); return; }
    else if (d.reorder) { if (slotSel && slotSel.kind === "item") place("item", +d.reorder, slotSel.fi, slotSel.si); return; }
    else if (d.info) { const [k, u] = d.info.split(":"); tab = "bag"; wkTab = "store"; peek = null; bagKind = k; wkUnl = false; lastTab = null; saveUi(); setSel({ kind: k, uid: +u }); return; }
    else if (d.put) { const [k, u] = d.put.split(":"); if (slotSel) place(k, +u, slotSel.fi, slotSel.si); return; }
    else if (d.heat) { r = G.setHeat(G.heatOf(S().region) + +d.heat); if (r.ok) toast(t("heat_set", { n: G.heatOf(S().region) })); }
    else if (d.autoheat) { r = G.setAutoHeat(S().autoHeat === false); toast(t(S().autoHeat === false ? "auto_off_t" : "auto_on_t")); if (tab === "set") lastTab = null; }
    else if (d.raid) { r = G.startRaid(); if (r.ok) { raidSpeed = speed; setSpeed(1); setFloor(0); flashes.push({ fi: 0, t: performance.now(), rgb: "255,90,70" }); toast(t("raid_start", { n: 1 })); } }
    else if (d.go) { r = G.setRegion(d.go); if (r.ok) toast(t("region_now", { name: regionName(d.go) })); }
    else if (d.regdetail) { openRegions(); return; }
    else if (d.desel) setSel(null);
    else if (d.reset) { if (b.dataset.armed) window.__reset(); else { b.dataset.armed = "1"; b.textContent = t("reset_confirm"); } return; }
    else return;
    save(); dirty = true;
  }
  // 稀有以上、插着符文的件，单件分解要点两次
  function needSure(k, u) { const o = findAny(k, u); return !!o && (rarOf(k, o) >= 2 || G.usedSockets(o) > 0); }
  function onPanelClick(e) {
    const ls = tab === "here" && e.target.closest("[data-lsock]");
    if (ls) { act(ls); return; }
    const cell = tab === "here" && formationCell(e.target);
    if (cell) {
      if (cell.dataset.slot) {
        const [k, fi, si] = cell.dataset.slot.split(":"), same = slotSel && slotSel.kind === k && slotSel.fi === +fi && slotSel.si === +si;
        if (pick && pick.auto != null) pick = null;  // 自动选的那张不跟着点格位放下去，免得误换
        if (pick && pick.kind === k && !same && slotOcc(k, +fi, +si) !== pick.uid) { place(k, pick.uid, +fi, +si); pick = null; slotSel = { kind: k, fi: +fi, si: +si }; onlyBetter = null; dkDetail = false; dirty = true; return; }
        slotSel = same ? null : { kind: k, fi: +fi, si: +si }; onlyBetter = null;
        if (!same) { dkKind = k; if (pick && pick.kind !== k) pick = null; }
        dkDetail = false; dirty = true; return;
      }
      if (cell.dataset.uid) {
        const u = +cell.dataset.uid, k = cell.dataset.k;
        pick = pick && pick.uid === u ? null : { kind: k, uid: u };
        G.markSeen(u); dkDetail = false; dirty = true; return;
      }
    }
    const sk = tab === "bag" && e.target.closest(".cell[data-sock]");
    if (sk) {
      const [gu, lu] = sk.dataset.sock.split(":").map(Number), o = G.findGear(gu), r = G.socketGlyph(gu, lu);
      if (r.ok) { gpick = false; affSel = o.affixes.findIndex(a => a.gid === lu); flash = { uid: gu, ai: affSel, until: performance.now() + 900, up: "" }; save(); if (r.word) wordPop(r.word); }
      else toast(t("drop_no"));
      dirty = true; return;
    }
    const wc = tab === "bag" && e.target.closest(".cell[data-uid]");
    if (wc && wkTab !== "store") { if (wc.dataset.k !== "glyph") { const u = +wc.dataset.uid; peek = peek && peek.uid === u ? null : { kind: wc.dataset.k, uid: u }; dirty = true; } return; }
    if (wc) { gpick = false; const u = +wc.dataset.uid; affSel = null; setSel(sel && sel.uid === u ? null : { kind: wc.dataset.k, uid: u }); return; }
    const row = tab === "bag" && e.target.closest(".wr[data-aff]");
    if (row) { affSel = row.dataset.aff === "e" ? "e" : +row.dataset.aff; gpick = false; dirty = true; return; }
    const hb = e.target.closest("[data-huntset]");
    if (hb) { const [rid, k] = hb.dataset.huntset.split("|"); G.setHunt(rid, k); save(); dirty = true; return; }
    const b = e.target.closest("button"); if (b) act(b);
  }
  $("page-body").addEventListener("click", onPanelClick);
  $("page-body").addEventListener("change", e => {
    const kind = e.target.dataset.wearer;
    if (kind) {
      e.target.blur();
      const unit = findAny(kind, +e.target.value);
      if (unit) { teamSel = {kind,id:unit.id,uid:unit.uid}; dirty = true; }
      return;
    }
    if (!e.target.matches("select[data-hunt]")) return;
    G.setHunt(e.target.dataset.hunt, e.target.value);
    e.target.blur(); save(); dirty = true;
  });
  $("page-nav").addEventListener("click", e => {
    const b = e.target.closest(".tab"); if (!b) return;
    if (TAB_FEAT[b.dataset.w] && !G.featOpen(TAB_FEAT[b.dataset.w])) { toast(featNeedText(TAB_FEAT[b.dataset.w])); return; }
    tab = b.dataset.w; filter = "all"; lastTab = null; peek = null; wkBack = false; wkFpop = false; $("set-btn").classList.remove("on");
    if (tab === "bag") enterBag();
    if (tab === "here") dkAuto = true;
    if (tab !== "bag") setSel(null);
    if (tab !== "here") { pick = null; dkDetail = false; }
    dirty = true; saveUi();
  });
  addEventListener("keydown", e => {
    if (wardrobe.open) return;
    if (e.code === "Space" && !e.target.closest("button,select")) { e.preventDefault(); paused = !paused; renderHUD(); }
    if (e.key === "ArrowUp" && !e.target.closest("select")) setFloor(activeFi - 1);
    if (e.key === "ArrowDown" && !e.target.closest("select")) setFloor(activeFi + 1);
    if (e.key === "Escape") { setSel(null); closeSheet(); $("offer").classList.remove("on"); $("modal").classList.remove("on"); }
  });

  // 觉醒：前后两张像并排，加新技能
  function awakenPop(b, a0, s0) {
    const a1 = artOf("boss", b), s1 = bossText(b).skill, px = PHONE() ? 96 : 128;
    const pic = k => `<div class="art-icon" style="display:inline-block;${artStyle(k, px, 4)}"></div>`;
    $("mbox").innerHTML = `<div class="mhead"><h2>${t("awaken_t", { name: nameOf("boss", b), n: b.aw })}</h2></div><div class="aw-pop">${pic(a0)}<span class="aw-arrow">→</span>${pic(a1)}</div><div class="small dim" style="margin-top:8px;text-decoration:line-through">${s0}</div><div style="font-size:13.5px;margin:4px 0 12px;line-height:1.6">${s1}</div><button class="gold" data-close="1">${t("ok")}</button>`;
    $("modal").classList.add("on");
  }
  let wordPopT = 0;
  function wordPop(id) {
    const now = performance.now(); if (now - wordPopT < 800) return; wordPopT = now;
    const el = document.createElement("div"); el.className = "word-pop";
    el.innerHTML = `${t("word_made", { name: t("special." + id) })}<small>${t("special_desc." + id)}</small>`;
    document.body.appendChild(el);
    if (el.animate && !RM) el.animate([{ transform: "translate(-50%,-50%) scale(.7)", opacity: 0 }, { transform: "translate(-50%,-50%) scale(1.05)", opacity: 1, offset: .25 }, { transform: "translate(-50%,-50%) scale(1)", opacity: 1, offset: .8 }, { opacity: 0 }], { duration: 1600, easing: "ease-out", fill: "forwards" });
    setTimeout(() => el.remove(), 1650);
  }
  // ---------- 天赋长按连升 ----------
  let runeHold = null;
  $("page-body").addEventListener("pointerdown", e => {
    const b = tab === "rune" && e.target.closest("[data-rune]"); if (!b || b.disabled) return;
    const id = b.dataset.rune, n0 = G.nodeLv(id);
    runeHold = { id, n: 0, t: setTimeout(function tick() {
      if (!runeHold) return;
      const r = G.buyRune(id);
      if (!r.ok) { stopHold(); return; }
      runeHold.n++; swallowUntil = performance.now() + 600; save(); renderPage(); renderHUD();
      runeHold.t = setTimeout(tick, 100);
    }, 400) };
  });
  function stopHold() { if (!runeHold) return; clearTimeout(runeHold.t); if (runeHold.n) { const id = runeHold.id; toast(t("rune_bought", { name: runeName(id), lv: G.nodeLv(id) })); dirty = true; } runeHold = null; }
  addEventListener("pointerup", stopHold); addEventListener("pointercancel", stopHold);
