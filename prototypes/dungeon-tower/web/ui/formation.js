  // ---------- 地城页：槽区（钉住）+ 仓库格子（只这里滚）+ 对比栏 ----------
  let pick = null, dkKind = "hunt", onlyBetter = null, lastBetter = false, dkDetail = false;
  const slotOcc = (k, fi, si) => { const fl = S().floors[fi]; return !fl ? null : k === "boss" ? fl.boss : (k === "item" ? fl.items : fl.mobs)[si]; };
  const UP = 1.02;
  function curOf() { return slotSel ? findAny(slotSel.kind, slotOcc(slotSel.kind, slotSel.fi, slotSel.si)) : null; }
  function firstEmpty(kind, fi) {
    const fl = S().floors[fi]; if (!fl) return null;
    if (kind === "boss") return fl.boss ? null : { fi, si: 0 };
    const si = (kind === "item" ? fl.items : fl.mobs).indexOf(null);
    return si < 0 ? null : { fi, si };
  }
  // 进地城页或换层时：找第一个有更强替换的槽，选好槽和那件，右栏直接出对比
  function autoPick(fi) {
    const st = S(), fl = st.floors[fi];
    for (const k of ["item", "mob", "boss"]) {
      const slots = k === "boss" ? [fl.boss] : k === "item" ? fl.items : fl.mobs;
      const pool = st[kindOf[k]].filter(o => !G.placeOf(k, o.uid));
      if (!pool.length) continue;
      const best = pool.reduce((a, o) => power(k, o) > power(k, a) ? o : a, pool[0]), bp = power(k, best);
      for (let si = 0; si < slots.length; si++) {
        const cur = slots[si] && findAny(k, slots[si]);
        if (!cur || bp > power(k, cur) * UP) { slotSel = { kind: k, fi, si }; dkKind = k; pick = { kind: k, uid: best.uid, auto: fi }; return true; }
      }
    }
    return false;
  }
  function hereHtml() {
    const st = S(), fi = Math.min(activeFi, st.floors.length - 1), fl = st.floors[fi];
    if (slotSel && (slotSel.fi !== fi || slotSel.fi >= st.floors.length)) slotSel = null;
    if (pick && (pick.kind !== dkKind || !findAny(pick.kind, pick.uid) || G.placeOf(pick.kind, pick.uid)?.fi === fi)) pick = null;
    if (pick && pick.auto != null && pick.auto !== fi) pick = null;  // 自动选的那件只管它那一层
    if (dkAuto) { dkAuto = false; if (!slotSel && !pick && !autoPick(fi)) dkKind = "hunt"; }
    const [cls, why] = floorWhy(fl), vs = st.visitors.filter(v => !v.done && v.fi === fi && v.progress >= 0).length;
    const lb = fl.boss && G.findBoss(fl.boss);
    const title = t("floor", { n: fl.depth });
    const isSel = (k, si) => slotSel && slotSel.kind === k && slotSel.si === si;
    const slotCell = (k, si, uid) => {
      const o = uid && findAny(k, uid), key = `${k}:${fi}:${si}`;
      if (!o) return `<button class="cell empty${isSel(k, si) ? " sel" : ""}" data-slot="${key}"><span class="c-ph">${t("tab_" + k)}</span></button>`;
      return cellHtml(k, o, { slot: key, sel: isSel(k, si), tag: o.revive > 0 ? reviveTime(o.revive) : "", sock: true });
    };
    // 本层有部队人数没站满（升星后多出来的人等空位）
    const troopShort = fl => B.mob_roster && fl.mobs.some(u => { const m = u && G.findMob(u); return m && !m.body && fl.mobs.filter(x => { const b = x && G.findMob(x); return b && G.ownMob(b) === m; }).length < G.troopSize(m); });
    const lockCell = k => {
      const c = k === "item" ? G.itemSlotCost(fl) : G.mobSlotCost(fl);
      if (c == null) return `<span class="cell void"></span>`;
      // 有空格、或者仓库里没有闲着的，就先不让开格（试玩里有人开了格没东西放）
      const arr = k === "item" ? fl.items : fl.mobs, spare = S()[kindOf[k]].some(o => !G.placeOf(k, o.uid)) || (k === "mob" && troopShort(fl));
      const why = arr.some(u => !u) ? "slot_fill_first" : !spare ? "slot_no_spare" : null;
      if (why) return `<span class="cell locked off"><span class="c-ph">${t(why)}</span></span>`;
      return `<button class="cell locked" data-buy="${k}:${fi}"><span class="c-ph">${t("slot_buy")}<br>${nf(c)}</span></button>`;
    };
    const row = (k, arr) => Array.from({ length: 4 }, (_, si) => si < arr.length ? slotCell(k, si, arr[si]) : si === arr.length ? lockCell(k) : `<span class="cell void"></span>`).join("");
    // 仓库：跟着选中的槽过滤，按强度排；比槽里强的标 ↑，弱的压暗
    const k = dkKind, cur = slotSel && slotSel.kind === k ? curOf() : null, cp = cur ? power(k, cur) : 0;
    const showTargets = k === "hunt";
    const counts = {}, list = [];
    for (const kind of ["mob", "item", "boss"]) {
      counts[kind] = 0;
      for (const o of st[kindOf[kind]]) {
        const pl = G.placeOf(kind, o.uid);
        if (pl?.fi === fi) continue;
        counts[kind]++;
        if (kind === k) list.push({ o, p: power(k, o), pl, on: !!pl });
      }
    }
    list.sort((a, b) => a.on - b.on || b.p - a.p);
    const better = lastBetter = cur ? (onlyBetter ?? false) : false;  // 默认全列，更强的标 ↑
    const matches = better ? list.filter(x => !x.on && x.p > cp * UP) : list;
    const grid = showTargets ? targetShelf(st.region, G.huntInfo(st.region), t, artStyle) : matches.length ? matches.map(({ o, p, pl }) => {
      let mark = o.isNew ? "new" : "", dim = false;
      if (slotSel && slotSel.kind === k) { if (pl) dim = !cur || p <= cp * UP; else if (!cur || p > cp * UP) mark = "up"; else { mark = "down"; dim = true; } }
      return cellHtml(k, o, { mark, dim, tag: pl ? t("floor", { n: st.floors[pl.fi].depth }) : "", sel: pick && pick.uid === o.uid });
    }).join("") : `<div class="dk-none">${t("dk_none")}${st.packs.length ? `<button class="sm gold" data-td="pack">${t("cap_open", { n: st.packs.length })}</button>` : ""}${better ? `<button class="sm" data-better="1">${t("dk_all")}</button>` : ""}</div>`;
    const filt = reserveTabs(k, counts, cur && list.length, better);
    const bar = barHtml(fi);
    const pwOf = (kk, u) => { const o = u && findAny(kk, u); return o ? power(kk, o) : 0; };
    const flPow = fl.items.reduce((a, u) => a + pwOf("item", u), 0) + fl.mobs.reduce((a, u) => a + pwOf("mob", u), 0) + pwOf("boss", fl.boss);
    const lm = throne(fi, lb, !!isSel("boss", 0));
    const idle = !pick && !slotSel;
    const ready = pick && !slotSel ? pick.kind : "";
    const subject = pick ? findAny(pick.kind,pick.uid) : slotSel ? curOf() : lb;
    const subjectKind = pick?.kind || slotSel?.kind || "boss";
    const closet = subjectKind==="item" ? "" : dressButton(subjectKind,subjectKind==="mob" ? G.ownMob(subject) : subject);
    return `<div class="dk${idle ? " idle" : ""}" data-ready="${ready}" data-floor="${fi}">
      <div class="dk-title"><b>${title}</b><span class="${cls}">${why}</span><span class="power">${sprite("icon.attack", 18)}${nf(flPow)}</span>${closet}${vs ? `<span class="dim">${t("fl_vis", { n: vs })}</span>` : ""}<button class="sm fillk" data-td="deploy" ${deployN ? "" : "disabled"}>${deployN ? t("dk_fill", { n: deployN }) : t("dk_fill1")}</button></div>
      <div class="dk-slots lmv"><div class="dk-col"><b class="dk-ch">${t("lm_row_mob")}</b>${row("mob", fl.mobs)}</div>${lm}<div class="dk-col"><b class="dk-ch">${t("lm_row_item")}</b>${row("item", fl.items)}</div></div>
      <div class="dk-filter">${filt}</div>
      <div class="dk-grid${showTargets ? " shelf" : ""}" id="${showTargets ? "hunt-grid" : "dk-grid"}" data-list="${k}">${grid}</div>
      <div class="dk-bar">${bar.main}</div>
      ${PHONE() && dkDetail && bar.card ? `<div class="dk-sheet"><div class="row-btns" style="justify-content:flex-end;margin-bottom:6px"><button class="sm" data-do="detail">✕</button></div>${bar.card}</div>` : ""}
    </div>`;
  }
  const sgn = (v, f) => (v > 0 ? "+" : v < 0 ? "−" : "±") + f(Math.abs(v));
  function diffLine(k, a, b) {
    const part = (lab, v, f, inv) => `<span class="${(inv ? -v : v) > 0 ? "up" : (inv ? -v : v) < 0 ? "dn" : ""}">${t(lab, { v: sgn(v, f) })}</span>`;
    const pct = (x, y) => Math.round((x / Math.max(1e-9, y) - 1) * 100);
    if (k === "mob") { const A = G.mobMax(a), Bm = G.mobMax(b); return part("d_hp", Bm.hp - A.hp, nf) + part("d_atk", Bm.atk - A.atk, nf) + part("d_aspd", rt(Bm.aspd - A.aspd), x => x, true); }
    if (k === "boss") return part("d_lv", b.lv - a.lv, x => x) + part("d_pow", pct(power(k, b), power(k, a)), x => x + "%");
    return part("d_pow", pct(power(k, b), power(k, a)), x => x + "%") + part("d_affix", b.affixes.length - a.affixes.length, x => x);
  }
  function statLine(k, o) { return k === "item" ? itemText(o) : k === "mob" ? mobText(o).stat : bossText(o).stat; }
  function pairLine(k, o, fi) {
    if (k === "boss") return `<div class="bar-l">${bossText(o).skill}</div>`;
    const a = (o.affixes || []).find(x => x.id === "pair");
    if (!a) return `<div class="bar-l">${t("cmp_affix", { n: (o.affixes || []).length })}</div>`;
    const on = G.pairOn(fi, a);
    return `<div class="bar-l ${on ? "pair-on" : "pair-off"}">${t("cmp_pair", { text: affixText(a), state: t(on ? "pair_on" : "pair_off") })}</div>`;
  }
  const nmLv = (k, o) => `<b class="rar${rarOf(k, o)}">${nameOf(k, o)}</b> ${k === "boss" ? t("lv", { n: o.lv }) : ilvl(o)}`;
  function readCard(kind, o) {
    const placed = G.placeOf(kind, o.uid), st = S();
    let h = `<div class="insp-box"><div class="ih">${icon(portraitOf(kind, o))}<div><b class="rar${rarOf(kind, o)}">${nameOf(kind, o)}</b> <span class="rr">${kind === "boss" ? t("lv", { n: o.lv }) : LOC.rar[rarOf(kind, o)] + " · " + ilvl(o)}</span></div></div>`;
    if (kind === "item") h += `<div class="tx">${itemText(o)}</div>` + gearAffixHtml(o, placed, st, true);
    else if (kind === "mob") { const tx = mobText(o); h += `<div class="tx">${tx.stat}</div><div class="af">◇ ${tx.skill}</div>` + gearAffixHtml(o, placed, st, true); }
    else { const tx = bossText(o); h += `<div class="tx">${tx.stat}</div><div class="af sp">◇ ${tx.skill}</div>${tx.pas ? `<div class="af">◇ ${tx.pas}</div>` : ""}`; }
    return h + `<div class="acts">${kind === "item" ? "" : dressButton(kind,kind==="mob" ? G.ownMob(o) : o)}${kind === "boss" ? `<button class="sm gold" data-btree="${o.uid}">${t("btal_open", { n: G.bossTalPoints(o) })}</button>` : ""}${kind === "boss" ? "" : `<button class="sm" data-do="forge" data-u="${kind}:${o.uid}">${t("wk_open_store")}</button>`}</div></div>`;
  }
  // 选中后显示对比与操作，空闲时显示本层成长。
  function barHtml(fi) {
    const sk = slotSel, occ = curOf(), pk = pick && findAny(pick.kind, pick.uid);
    const cand = pk && (!sk || pick.kind === sk.kind) ? pk : null, k = sk ? sk.kind : pick ? pick.kind : null;
    if (!sk && !pk) return { main: milestones(S().floors[fi]) };
    const btn = (act, lab, cls, dis) => `<button class="${cls || ""}" data-do="${act}" ${dis ? "disabled" : ""}>${lab}</button>`;
    let lines = "", main = "";
    if (cand && occ) lines = `<div class="bar-l">${nmLv(k, occ)} → ${nmLv(k, cand)}</div><div class="bar-l">${diffLine(k, occ, cand)}</div>` + pairLine(k, cand, fi);
    // 桌面右栏下面的卡已经写了这一件的属性，这里不再写一遍（#645）；手机没有卡，照写
    else if (cand) lines = PHONE() ? `<div class="bar-l">${nmLv(k, cand)}</div><div class="bar-l">${statLine(k, cand)}</div>` + pairLine(k, cand, fi) : "";
    else if (occ) lines = PHONE() ? `<div class="bar-l">${nmLv(k, occ)}</div><div class="bar-l">${statLine(k, occ)}</div>` + pairLine(k, occ, fi) : "";
    else lines = `<div class="bar-tip">${t("dk_empty")}</div>`;
    { const from = cand && G.placeOf(k, cand.uid); if (from && from.fi !== fi) lines += `<div class="bar-l warn">${t("dk_move_warn", { n: S().floors[from.fi].depth })}</div>`; }
    if (sk && cand) main = btn("put", t(G.placeOf(k, cand.uid) ? "dk_move" : "dk_put"), "gold main");
    else if (sk && occ && k === "boss") main = `<button class="gold main" data-btree="${occ.uid}">${t("btal_open", { n: G.bossTalPoints(occ) })}</button>`;
    else if (sk && occ) main = btn("off", t("dk_off"), "main");
    else if (sk) main = btn("fill1", t("dk_fill1"), "gold main", !S()[kindOf[k]].some(o => !G.placeOf(k, o.uid)));
    else main = firstEmpty(k, fi) ? btn("put", t(G.placeOf(k, cand.uid) ? "dk_move" : "dk_put"), "gold main") : btn("put", t("dk_pick_slot"), "main", true);
    const show = cand || occ;
    const nS = show && k !== "boss" ? G.socketsOf(show) : 0;
    const sub = show && PHONE() ? btn("detail", nS ? t("dk_sock", { n: G.usedSockets(show), m: nS }) : t("dk_detail"), "sub" + (nS && G.usedSockets(show) < nS && glyphs().length ? " gold" : "")) : "";
    const card = show ? readCard(k, show) + (cand && occ && !PHONE() ? `<div class="cur-h">${t("cmp_cur")}</div>` + readCard(k, occ) : "") : "";
    const mini = !PHONE() && cand && occ ? `<div class="pair-mini"><div class="pm cur">${icon(artOf(k, occ))}<div><b class="rar${rarOf(k, occ)}">${nameOf(k, occ)}</b><small data-l="${t("cmp_cur")}">${k === "boss" ? t("lv", { n: occ.lv }) : ilvl(occ)}</small></div></div><div class="pm">${icon(artOf(k, cand))}<div><b class="rar${rarOf(k, cand)}">${nameOf(k, cand)}</b><small>${k === "boss" ? t("lv", { n: cand.lv }) : ilvl(cand)}</small></div></div></div>` : "";
    const back = wkBack ? `<button class="sub" data-wkback="1">${t("wk_back")}</button>` : "";
    return { main: `${mini}<div class="bar-txt">${lines}</div>${PHONE() ? "" : `<div class="dk-card">${card}</div>`}<div class="bar-acts">${main}${sub}${back}</div>`, card };
  }
