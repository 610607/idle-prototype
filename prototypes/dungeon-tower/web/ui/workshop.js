  // ---------- 工坊页：仓库格子 + 详情卡（卡底两组按钮，位置固定） ----------
  let cubeMenu = false;
  function enterBag() {
    const st = S(); wkNew = new Set([...st.items, ...st.mobs, ...st.bosses].filter(o => o.isNew).map(o => o.uid));
    G.markAllSeen(); save(); wkAuto = true;
  }
  let wkUnl = false, affSel = null, scrapMenu = false, flash = null, wkLastSel = 0, wkRank = new Map();
  const gradeOf = (k, o) => k === "boss" ? 3 : rarOf(k, o);
  const stackKey = (k, o) => [k, o.id, dolls.company ? o.visitorId : "", rarOf(k, o), o.ilvl || 0, o.enh || 0, o.lv || 0, o.star || 0, JSON.stringify(o.affixes || [])].join("|");
  function wkList() {
    const st = S(), out = [], stacks = new Map();
    if (bagKind === "glyph") {
      for (const gl of glyphs()) {
        const key = gl.id + "|" + gl.t + "|" + gl.v + "|" + (gl.ref || ""), hit = stacks.get(key);
        if (hit) { hit.n++; if (sel && sel.uid === gl.uid) hit.selIn = true; continue; }
        const e = { k: "glyph", o: gl, n: 1 }; stacks.set(key, e); out.push(e);
      }
      return out.sort((a, b) => (b.o.t || 1) - (a.o.t || 1) || a.o.id.localeCompare(b.o.id) || a.o.uid - b.o.uid);
    }
    const kinds = bagKind === "all" ? ["item", "mob", "boss"] : [bagKind];
    for (const k of kinds) for (const o of st[kindOf[k]]) {
      if (wkUnl && o.lock) continue;
      const pl = G.placeOf(k, o.uid);
      if (!pl && !o.lock && !wkNew.has(o.uid) && k !== "boss") {
        const key = stackKey(k, o), hit = stacks.get(key);
        if (hit) { hit.n++; if (sel && sel.uid === o.uid) hit.selIn = true; continue; }
        const e = { k, o, pl, n: 1 }; stacks.set(key, e); out.push(e); continue;
      }
      out.push({ k, o, pl, n: 1 });
    }
    out.sort((a, b) => (wkNew.has(b.o.uid) ? 1 : 0) - (wkNew.has(a.o.uid) ? 1 : 0) || gradeOf(b.k, b.o) - gradeOf(a.k, a.o) || (b.o.ilvl || b.o.lv || 0) - (a.o.ilvl || a.o.lv || 0) || a.o.id.localeCompare(b.o.id) || a.o.uid - b.o.uid);
    // 选着一件打磨时不重排：已有的格子位置不动，新来的排到后面
    if (!sel) { wkRank = new Map(out.map((e, i) => [e.o.uid, i])); return out; }
    const rk = e => wkRank.get(e.o.uid) ?? 1e9;
    return out.map((e, i) => [e, i]).sort((a, b) => rk(a[0]) - rk(b[0]) || a[1] - b[1]).map(x => x[0]);
  }
  const mobScrapDust = m => G.scrapMobValue(m);
  function scrapPreview(r) {
    const st = S(), k = bagKind === "item" || bagKind === "mob" ? bagKind : null;
    let n = 0, d = 0;
    if (k !== "mob") for (const it of st.items) if (!it.lock && it.rar <= r && !G.ITEMS[it.id].unique && !G.placeOf("item", it.uid)) { n++; d += G.scrapValue(it); }
    if (k !== "item") for (const m of st.mobs) if (!m.lock && rarOf("mob", m) <= r && !G.placeOf("mob", m.uid)) { n++; d += mobScrapDust(m); }
    return { n, d };
  }
  function pageBag() {
    const st = S(), counts = { item: st.items.length, mob: st.mobs.length, boss: st.bosses.length, glyph: glyphs().length };
    counts.all = counts.item + counts.mob + counts.boss;
    if (sel && !(sel.kind === "glyph" ? findGlyph(sel.uid) : findAny(sel.kind, sel.uid))) sel = null;
    let list = wkList();
    if (wkAuto) { wkAuto = false; if (!sel && list.length && !PHONE()) { const e = list[0]; sel = { kind: e.k, uid: e.o.uid }; list = wkList(); } }
    const cells = list.length ? list.map(({ k, o, pl, n, selIn }) => k === "glyph" ? glyphCell(o, { count: n, sel: sel && (sel.uid === o.uid || selIn) }) : cellHtml(k, o, { nodrag: true, count: n, tag: pl ? t("floor", { n: st.floors[pl.fi].depth }) : "", mark: wkNew.has(o.uid) ? "new" : "", sel: sel && (sel.uid === o.uid || selIn) })).join("")
      : `<div class="dk-none">${t("dk_none")}${st.packs.length ? `<button class="sm gold" data-td="pack">${t("cap_open", { n: st.packs.length })}</button>` : ""}</div>`;
    // 合成按功能开关露出（#646）
    const mergeOn = G.featOpen("merge");
    const canMerge = mergeOn && ["item", "mob"].some(k => [0, 1, 2].some(r => G.cubeMergeable(r, k).length >= G.cubeNeed(k)));
    const menu = scrapMenu ? `<div class="wk-menu"><span class="small">${t("wk_scrap_safe")}</span>${[0, 1, 2].map(r => { const p = scrapPreview(r); return `<button data-scrapall="${r}" ${p.n ? "" : "disabled"}>${t(r ? "wk_scrap_upto" : "wk_scrap_r0", { r: LOC.rar[r], n: p.n, d: nf(p.d) })}</button>`; }).join("")}</div>` : "";
    return `<div class="wk">
      <div class="wk-filter"><div class="seg">${["all", "item", "mob", "boss", "glyph"].filter(k => k !== "glyph" || G.featOpen("glyph") || counts.glyph).map(k => `<button class="sm ${bagKind === k ? "on" : ""}" data-bk="${k}">${t(k === "all" ? "f_all" : "tab_" + k)} ${counts[k]}</button>`).join("")}</div><button class="tog ${wkUnl ? "on" : ""}" data-unl="1">${t("wk_unl")}</button></div>
      <div class="wk-ops">${mergeOn ? `<button class="sm green" data-mergeall="1" ${canMerge ? "" : "disabled"}>${t("merge_all")}</button>` : ""}<button class="sm ${scrapMenu ? "on" : ""}" data-scrapmenu="1">${t("wk_scrap")}</button>${mergeOn ? `<button class="sm ${cubeMenu ? "on" : ""}" data-cubemenu="1">${t("wk_cube")}</button>` : ""}${menu}${cubeMenu && mergeOn ? cubeHtml() : ""}<span class="dust" id="wk-dust">${t("dust", { n: nf(st.dust) })}</span></div>
      <div class="wk-grid" id="wk-grid">${cells}</div>
      <div class="wk-detail ${sel ? "" : "none"}">${sel ? (sel.kind === "glyph" ? glyphCard(findGlyph(sel.uid)) : wkCard(sel.kind, findAny(sel.kind, sel.uid))) : `<div class="wk-empty">${t("wk_none")}</div>`}</div>
    </div>`;
  }
  function cubeHtml() {
    const row = (kind, r) => {
      const need = G.cubeNeed(kind), list = G.cubeMergeable(r, kind), eat = list.slice(0, need), ok = list.length >= need, od = G.cubeOdds(r, kind);
      const odds = od.odds.map(x => `${t(kind + "." + x.id)} ${Math.round(x.p * 100)}%`).join("、");
      return `<div class="cube-row"><div class="cube-eat">${eat.map(o => cellHtml(kind, o, { nodrag: true })).join("")}${Array.from({ length: need - eat.length }, () => `<span class="cell empty"></span>`).join("")}</div><button class="${ok ? "gold" : ""}" data-cube="${kind}:${r}" ${ok ? "" : "disabled"}>${t("wk_cube_go", { a: LOC.rar[r], b: LOC.rar[r + 1], n: list.length, m: need })}</button><div class="small">${ok ? t("cube_odds", { lv: od.ilvl, odds }) : odds}</div></div>`;
    };
    return `<div class="wk-menu cube"><span class="small">${t("wk_cube_tip", { n: G.cubeNeed("item"), m: G.cubeNeed("mob") })}</span><b class="small">${t("tab_item")}</b>${[0, 1, 2].map(r => row("item", r)).join("")}<b class="small">${t("tab_mob")}</b>${[0, 1, 2].map(r => row("mob", r)).join("")}</div>`;
  }
  function glyphCard(gl) {
    const A = G.AFFIX[gl.id], m = G.glyphMergeable(gl.uid).length + 1, canM = (gl.t || 1) < G.tierMax();
    const nWords = (DATA.words || []).filter(w => w.need.includes(gl.id)).length;
    const rows = [`<div class="wr fixed">${slotLab(gl)}<i class="tb t${gl.t || 1}">${tierLab(gl.t)}</i><span class="tx2">${affixText(gl)}</span></div>`];
    if (A.only) rows.push(`<div class="wr skill"><span class="tx2">${t("gl_only", { k: t("tab_" + A.only) })}</span></div>`);
    if (nWords) rows.push(`<div class="wr skill"><span class="tx2">${t("gl_words", { n: nWords })}</span></div>`);
    // 能插它的上阵件：点一下跳到层主页选中那一格（镶嵌在层主页做）
    const st = S(), to = [];
    st.floors.forEach((fl, fi) => [["mob", fl.mobs], ["item", fl.items]].forEach(([k, arr]) => arr.forEach((u, si) => {
      const o = u != null && findAny(k, u);
      if (!o || G.usedSockets(o) >= G.socketsOf(o) || (A.only && A.only !== k) || o.affixes.some(a => a.id === gl.id)) return;
      to.push(`<button class="sm ${wordIfAdd(o, gl.id) ? "gold" : ""}" data-gjump="${k}:${fi}:${si}">${t("floor", { n: fl.depth })} ${nameOf(k, o)} ${G.usedSockets(o)}/${G.socketsOf(o)}${wordIfAdd(o, gl.id) ? " ★" : ""}</button>`);
    })));
    if (to.length) rows.push(`<div class="wr skill"><span class="tx2">${t("gl_to_h")}</span></div><div class="qs-to">${to.slice(0, 8).join("")}</div>`);
    else rows.push(`<div class="wr skill"><span class="tx2">${t("gl_to_none")}</span></div>`);
    return `<div class="wk-card">
      <div class="wk-head"><span class="g-rune hd t${gl.t || 1}">${t("affix_name." + gl.id).slice(-1)}</span><div><b>${t("affix_name." + gl.id)}</b><div class="rr">${t("tab_glyph")} · ${tierLab(gl.t)}</div></div><button class="sm x" data-desel="1">✕</button></div>
      <div class="wk-base">${t("gl_how")}</div>
      <div class="wk-rows">${rows.join("")}</div>
      <div class="wk-btns">${canM ? `<button class="wide ${m >= 3 ? "gold" : ""}" data-gmerge="${gl.uid}" ${m >= 3 ? "" : "disabled"}>${t("gl_merge", { n: Math.min(3, m), t: (gl.t || 1) + 1 })}</button>` : `<button class="wide" disabled>${t("gl_top")}</button>`}<button data-gscrap="${gl.uid}">${t("gl_scrap", { n: Math.round((B.glyph_dust || 5) * (gl.t || 1) * (1 + DATA.regions.findIndex(r => r.id === S().region))) })}</button></div>
    </div>`;
  }
  let gpick = false;
  function defAff(o) {
    const socks = (o.affixes || []).map((a, ai) => [a, ai]).filter(([a]) => !a.innate && G.AFFIX[a.id].slot !== "special");
    if (socks.length) return socks[0][1];
    return G.usedSockets(o) < G.socketsOf(o) ? "e" : null;
  }
  function wkCard(kind, o) {
    const st = S(), placed = G.placeOf(kind, o.uid), now = performance.now();
    if (affSel == null || (affSel !== "e" && !(o.affixes || [])[affSel]) || (affSel === "e" && G.usedSockets(o) >= G.socketsOf(o))) affSel = kind === "boss" ? null : defAff(o);
    const tb = a => `<i class="tb t${a.t || 1}">${tierLab(a.t)}</i>`;
    const fl = ai => flash && flash.uid === o.uid && flash.ai === ai && now < flash.until ? (flash.up ? " flash2" : " flash") : "";
    const up = ai => fl(ai) ? (flash.old ? `<span class="was">${t("wk_was", { text: flash.old })}</span>` : "") + (flash.up ? `<span class="tier-up">${flash.up}</span>` : "") : "";
    const rows = [];
    let base = "", extra = "";
    if (kind === "boss") {
      const tx = bossText(o);
      base = tx.stat;
      rows.push(`<div class="wr skill">◇ <span class="tx2">${tx.skill}</span></div>`);
      if (tx.pas) rows.push(`<div class="wr skill">◇ <span class="tx2">${tx.pas}</span></div>`);
      { const on = G.btLv(o, "skill2") > 0; rows.push(`<div class="wr skill" style="color:${on ? "#ffcf7a" : "#7a6a5a"}">◇ <span class="tx2">${tx.s2}${on ? "" : " · " + t("s2_tal")}</span></div>`); }
      rows.push(`<div class="wr skill" style="color:#8a7a68"><span class="tx2">${t("soul_tip")}</span></div>`);
      for (const [ai, a] of (G.BOSSES[o.id].aw || []).entries()) { const on = ai < G.awTier(o); rows.push(`<div class="wr skill" style="color:${on ? "#ffcf7a" : "#7a6a5a"}">${on ? "★" : "☆"} <span class="tx2">${t("aw_lv", { n: a.lv })}${a.human ? " · " + t("human") : ""}：${sayText(a.say, G.bossMax(o).pow)}</span></div>`); }
    } else {
      base = kind === "item" ? itemText(o) : (() => { const tx = mobText(o); rows.push(`<div class="wr skill">◇ <span class="tx2">${tx.skill}</span></div>`); if (tx.innate) rows.push(`<div class="wr skill" style="color:#9ad0ff">◆ <span class="tx2">${tx.innate}</span></div>`); return tx.stat; })();
      if (kind === "mob") {
        // 名册：部队人数、形态（战绩到数解锁，随时换）
        const ow = G.ownMob(o), cur = G.formIdOf(ow) || null;
        if (B.mob_roster) rows.push(`<div class="wr skill"><span class="tx2">${t("troop", { n: G.troopSize(ow), c: ow.copies || 1, need: G.rosterNeed(rarOf("mob", ow)) })}</span></div><div class="wr skill" style="color:#8a7a68"><span class="tx2">${t("troop_tip")}</span></div>`);
        const forms = [{ id: null }].concat(G.MOBS[o.id].forms || []);
        for (const f of forms) {
          const open = !f.id || G.formOpen(ow, f), on = cur === f.id;
          const nm = f.id ? t("form." + o.id + "_" + f.id) + (f.human ? " · " + t("human") : "") : t("form_base");
          const fsl = G.MOBS[o.id].forms || [], fpi = fsl.indexOf(f), prevOk = fpi <= 0 || G.formOpen(ow, fsl[fpi - 1]);
          const prog = f.need ? (prevOk ? "" : t("form_prev") + " · ") + t("form_need", { what: t("rec." + f.need.key.replace(":", "_")), n: Math.min(G.recOf(ow, f.need), f.need.n), need: f.need.n }) : "";
          const btn = on ? `<b style="color:#ffcf7a">${t("form_on")}</b>` : open ? `<button class="sm gold" data-form="${ow.uid}:${f.id || ""}">${t("form_use")}</button>` : "";
          rows.push(`<div class="wr skill" style="color:${open ? "#e8dcc4" : "#7a6a5a"}">${on ? "◆" : "◇"} <span class="tx2">${nm}${prog ? " · " + prog : ""}${f.say ? "<br><small>" + sayText(f.say) + "</small>" : ""}</span>${btn}</div>`);
        }
      }
      const socks = [];
      if (o.word) rows.push(`<div class="wr word"><span class="tx2">${t("gl_word", { name: t("special." + o.word), d: t("special_desc." + o.word) })}</span></div>`);
      o.affixes.forEach((a, ai) => { const sl = G.AFFIX[a.id].slot; if (sl === "special" || a.innate) rows.push(`<div class="wr fixed">${a.innate ? tb(a) : ""}<span class="tx2">${affixText(a)}</span></div>`); else socks.push([a, ai]); });
      const nS = G.socketsOf(o);
      if (gpick && affSel === "e") {
        // 镶嵌：从符文栏里挑；能凑成符文之语的标 ★
        const fit = glyphs().filter(gl => (!G.AFFIX[gl.id].only || G.AFFIX[gl.id].only === kind) && !o.affixes.some(a => a.id === gl.id)).sort((a, b) => (wordIfAdd(o, b.id) ? 1 : 0) - (wordIfAdd(o, a.id) ? 1 : 0) || b.t - a.t);
        rows.length = 0;
        rows.push(`<div class="wk-pick-h">${t("gl_pick_h")}<button class="sm" data-gpick="0">${t("cancel2")}</button></div>`);
        rows.push(fit.length ? `<div class="wk-pick">${fit.map(gl => glyphCell(gl, { star: !!wordIfAdd(o, gl.id) }).replace('data-k="glyph"', `data-k="glyph" data-sock="${o.uid}:${gl.uid}"`)).join("")}</div>` : `<div class="wr skill"><span class="tx2">${t("gl_none")}</span></div>`);
      } else {
        for (let n = 0; n < Math.max(nS, socks.length); n++) {
          if (n < socks.length) {
            const [a, ai] = socks[n], pst = a.id === "pair" ? (() => { const on = placed && G.pairOn(placed.fi, a); return `<span class="pst" style="color:${on ? "#ffd56a" : "#8f8478"}">${t(on ? "pair_on" : "pair_off")}</span>`; })() : "";
            rows.push(`<div class="wr pick ${affSel === ai ? "on" : ""}${fl(ai)}" data-aff="${ai}">${slotLab(a)}${tb(a)}<span class="tx2">${affixText(a)}</span>${pst}${up(ai)}</div>`);
          } else rows.push(`<div class="wr pick empty ${affSel === "e" && n === socks.length ? "on" : ""}" ${n === socks.length ? 'data-aff="e"' : ""}><span class="tx2">${t("sock_empty")}</span></div>`);
        }
        if (!nS && !socks.length) rows.push(`<div class="wr skill"><span class="tx2">${t("gl_no_sock")}</span></div>`);
      }
      if (B.merge_same !== false && kind === "item" && o.rar < 3 && !G.ITEMS[o.id].unique) { const m = G.mergeable(o.uid).length + 1; extra = `<button class="sm ${m >= 3 ? "gold" : ""}" data-merge="${o.uid}" ${m >= 3 ? "" : "disabled"}>${t("wk_merge", { n: Math.min(3, m), r: LOC.rar[o.rar + 1] })}</button>`; }
      if (B.merge_same !== false && kind === "mob" && rarOf("mob", o) < 3 && !B.mob_roster) { const m = G.mobMergeable(o.uid).length + 1; extra = `<button class="sm ${m >= 3 ? "gold" : ""}" data-mmerge="${o.uid}" ${m >= 3 ? "" : "disabled"}>${t("wk_merge", { n: Math.min(3, m), r: LOC.rar[rarOf("mob", o) + 1] })}</button>`; }
    }
    // 卡底：左组跟着选中的词缀行，右组管整件
    const cost = (c, attr, lab, cls) => st.dust >= c ? `<button class="${cls || ""}" ${attr}>${lab}</button>` : `<button class="short ${cls || ""}" data-short="${c - st.dust}">${t("short_dust", { n: nf(c - st.dust) })}</button>`;
    let left = "", right = "";
    if (kind === "boss") {
      const need = G.bossSoulsNeed(o), food = G.bossFood(o.uid);
      const ac = G.awCost(o), nx = (G.BOSSES[o.id].aw || [])[o.aw || 0];
      left = (ac != null ? `<button class="gold" data-awk="${o.uid}" ${(st.souls || 0) >= ac ? "" : "disabled"}>${t("awaken_btn", { c: ac, n: st.souls || 0 })}</button>` : nx ? `<button disabled>${t("awaken_at", { n: nx.lv })}</button>` : "") + `${food.length ? `<button data-feed="${o.uid}">${t("feed", { n: G.feedValue(food[0]) })}</button>` : ""}`;
      left += `<button class="gold" data-btree="${o.uid}">${t("btal_open", { n: G.bossTalPoints(o) })}</button>`;
      right = placed ? `<button data-off="boss:${o.uid}">${t("remove")}</button>` : "";
    } else {
      if (affSel === "e") left = `<button class="wide gold ${gpick ? "on" : ""}" data-gpick="1">${t("gl_sock")}</button>`;
      else if (affSel == null && G.ilvlUpCost(o)) left = cost(G.ilvlUpCost(o), `data-ilvl="${o.uid}"`, t("ilvl_up", { n: G.ilvlTarget(), c: nf(G.ilvlUpCost(o)) }), "gold wide");
      else if (affSel != null) left = cost(G.rerollCost(o), `data-reroll="${o.uid}:${affSel}"`, t("reroll", { c: G.rerollCost(o) }), "gold n3") + cost(G.reforgeCost(o), `data-reforge="${o.uid}:${affSel}"`, t("reforge", { c: G.reforgeCost(o) }), "n3") + `<button class="n3" data-pull="${o.uid}:${affSel}">${t("gl_pull")}</button>`;
      const sv = kind === "item" ? G.scrapValue(o) : mobScrapDust(o);
      const why = placed ? t("why_placed") : o.lock ? t("why_locked") : kind === "item" && G.ITEMS[o.id].unique ? t("unique") : "";
      right = `<button data-lock="${o.uid}">${o.lock ? t("unlock") : t("lock")}</button>` + (why ? `<button disabled>${why}</button>` : `<button data-${kind === "item" ? "scrap" : "scrapm"}="${o.uid}">${t("scrap", { n: nf(sv) })}</button>`);
    }
    const sub = kind === "boss" ? `${t("lv", { n: o.lv })} · ${G.bossSoulsNeed(o) === Infinity ? t("max") : t("boss_xp", { n: o.xp || 0, need: G.bossXpNeed(o) }) + " · " + t("souls_pool", { n: st.souls || 0 })}` : `${LOC.rar[rarOf(kind, o)]} · ${ilvl(o)}${placed ? " · " + t("floor", { n: st.floors[placed.fi].depth }) : ""}`;
    const note = kind === "item" ? `${t("trig", { n: nf(o.trig) })} · ${t("earned", { n: nf(o.earned) })}` : kind === "mob" ? t("earned", { n: nf(o.earned) }) : "";
    return `<div class="wk-card">
      <div class="wk-head">${icon(artOf(kind, o))}<div><b class="rar${gradeOf(kind, o)}">${nameOf(kind, o)}</b><div class="rr">${sub}</div></div><button class="sm x" data-desel="1">✕</button></div>
      <div class="wk-base">${base}</div>
      <div class="wk-rows">${rows.join("")}</div>
      ${note ? `<div class="wk-note">${note}</div>` : ""}
      <div class="wk-extra">${extra}</div>
      <div class="wk-btns">${left}<div class="right">${right}</div></div>
    </div>`;
  }
  // 地城页的只读详情卡用（ro）
  // 层主页直接镶嵌：空孔下面列能插的符文（★ 凑成符文组合排前面），点一下插上；插着的点“拔出”
  function quickSock(o) {
    const k = G.gearKind(o), seen = new Set(), out = [];
    const fit = glyphs().filter(gl => { const A = G.AFFIX[gl.id]; return !(A.only && A.only !== k) && !o.affixes.some(a => a.id === gl.id); })
      .sort((a, b) => (wordIfAdd(o, b.id) ? 1 : 0) - (wordIfAdd(o, a.id) ? 1 : 0) || (b.t || 1) - (a.t || 1));
    for (const gl of fit) {
      const key = gl.id + ":" + (gl.t || 1);
      if (seen.has(key)) continue;
      seen.add(key);
      const n = fit.filter(x => x.id === gl.id && (x.t || 1) === (gl.t || 1)).length;
      out.push(glyphCell(gl, { star: !!wordIfAdd(o, gl.id), count: n }).replace('class="cell gl', 'class="cell gl qs-c').replace('data-k="glyph"', `data-k="glyph" data-lsock="${o.uid}:${gl.uid}"`));
    }
    const star = fit.some(gl => wordIfAdd(o, gl.id));
    return out.length ? `<div class="qs-h">${t(star ? "qs_h_star" : "qs_h")}</div><div class="qs">${out.join("")}</div>` : `<div class="qs-h dim">${t("qs_none")}</div>`;
  }
  function gearAffixHtml(o, placed, st, ro) {
      const tb = a => `<i class="tb t${a.t || 1}">${tierLab(a.t)}</i>`;
      const btns = ai => ro ? "" : ` <button class="sm" data-reroll="${o.uid}:${ai}" ${st.dust < G.rerollCost(o) ? "disabled" : ""}>${t("reroll", { c: G.rerollCost(o) })}</button><button class="sm" data-reforge="${o.uid}:${ai}" ${st.dust < G.reforgeCost(o) ? "disabled" : ""}>${t("reforge", { c: G.reforgeCost(o) })}</button>`;
      const fixed = [], socks = [], pairs = [];
      o.affixes.forEach((a, ai) => { const sl = G.AFFIX[a.id].slot; (a.id === "pair" ? pairs : sl === "special" || a.innate ? fixed : socks).push([a, ai]); });
      const nS = G.socketsOf(o), sockRows = [];
      for (let n = 0; n < Math.max(nS, socks.length); n++) {
        if (n < socks.length) { const [a, ai] = socks[n]; sockRows.push(`<div class="af">${slotLab(a)}${tb(a)} ${affixText(a)}${btns(ai)}${ro ? `<button class="sm pull" data-pull="${o.uid}:${ai}">${t("gl_pull")}</button>` : ""}</div>`); }
        else sockRows.push(`<div class="af empty">${t("sock_empty")}</div>`);
      }
      return (o.word ? `<div class="af sp">${t("gl_word", { name: t("special." + o.word), d: t("special_desc." + o.word) })}</div>` : "") + fixed.map(([a]) => `<div class="af ${G.AFFIX[a.id].slot === "special" ? "sp" : ""}">${a.innate ? tb(a) + " " : ""}${affixText(a)}</div>`).join("") +
        (sockRows.length ? `<div class="sh">${t("sock_head", { n: socks.length, m: nS })}</div>` + sockRows.join("") : "") +
        (ro && socks.length < nS ? quickSock(o) : "") +
        pairs.map(([a]) => `<div class="af pair ${placed && G.pairOn(placed.fi, a) ? "on" : ""}">${tb(a)} ${affixText(a)}</div>`).join("");
  }
