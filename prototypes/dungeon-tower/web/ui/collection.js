  // ---------- 编队：一种一个头像；点一个看获得方法、进度、样子和每一转的能力 ----------
  let teamSel = null;
  function pageTeam() {
    const st = S();
    const bossIds = [...new Set(st.bosses.map(b => b.id))];
    const owned = id => st.mobs.some(m => m.id === id);
    const mobIds = Object.keys(G.MOBS).filter(id => !G.MOBS[id].from || owned(id));
    if (!teamSel) teamSel = bossIds.length ? { kind: "boss", id: bossIds[0] } : { kind: "mob", id: mobIds[0] };
    const head = (kind, id, art, name, on, dim, dot) => `<button class="team-head${on ? " on" : ""}${dim ? " off" : ""}" aria-pressed="${on}" data-team="${kind}:${id}">${dot ? `<span class="bd"></span>` : ""}${sprite(art, 48)}<span class="team-name">${name}</span></button>`;
    const mobArt = id => portraitOf("mob", representative("mob", id) || {id});
    const canNext = id => { const fs = G.MOBS[id].forms || []; const cur = G.formIdOf({ id }); return fs.some(f => G.formOpen({ id }, f)) && !cur; };
    let h = `<section class="team-list"><div class="team-h">${t("tab_boss")}</div><div class="team-row">${bossIds.map(id => { const b = representative("boss", id); return head("boss", id, portraitOf("boss", b), t("boss." + id), teamSel.kind === "boss" && teamSel.id === id, false, G.awCost(b) != null && (st.souls || 0) >= G.awCost(b)); }).join("")}</div>`;
    h += `<div class="team-h">${t("tab_mob")}</div><div class="team-row">${mobIds.map(id => head("mob", id, mobArt(id), G.formOf({ id }) ? t("form." + id + "_" + G.formOf({ id }).id) : t("mob." + id), teamSel.kind === "mob" && teamSel.id === id, !owned(id), canNext(id))).join("")}</div>`;
    h += "</section>";
    h += teamSel.kind === "boss" ? teamBoss(teamSel.id) : teamMob(teamSel.id);
    // 牢房平时收成一行（头像 + 几个人），点开才列卡片，列表和详情不再被挤到屏外（#645）
    const jail = `<section class="team-jail">${jailHtml()}</section>`;
    return `<div class="team">${jail + h}</div>`;
  }
  // 牢房：降服的人，花魔石收编（商人、贵族只换赎金），或放掉换赎金
  let jailOpen = false;
  function jailHtml() {
    const st = S(), cap = G.jailCap(), list = st.jail || [];
    if (!G.captureOpen()) return `<div class="team-h">${t("jail_h", { n: 0, m: 0 })}</div><div class="small dim jail-note">${t("jail_locked")}</div>`;
    const cards = list.map(e => {
      const k = G.KINDS[e.kind], c = G.recruitCost(e), hero = e.leader && G.heroOf(e.kind), dup = hero && st.bosses.some(b => b.id === hero.id);
      const name = advName(e), title = (name ? name + " · " : "") + t("kind." + e.kind);
      const note = hero ? t(dup ? "jail_leader_dup" : "jail_leader") : c == null ? t("jail_ransom_only") : kindAbility(k, 0, e.rar);
      const rb = c == null ? "" : `<button class="sm gold" data-recruit="${e.id}" ${st.magic >= c ? "" : "disabled"}>${t("jail_recruit", { c: nf(c) })}</button>`;
      return `<div class="jail-c"><div class="art-icon" style="${artStyle(dolls.badge(dolls.member(e, e.kind, "captive", st.seed)) || (LIBM["mob." + e.kind] ? "mob." + e.kind : guyKey(e.kind)), 52, 2)}"></div><div class="jail-t"><b style="color:${RAR_COL[e.rar || 0]}">${title}</b> <span class="small">${LOC.rar[e.rar || 0]}</span><div class="small">${note}</div><div class="jail-b">${rb}<button class="sm" data-release="${e.id}">${t("jail_release", { g: nf(G.ransomOf(e)) })}</button></div></div></div>`;
    });
    const faces = list.map(e => `<span class="art-icon" style="${artStyle(dolls.badge(dolls.member(e, e.kind, "captive", st.seed)) || (LIBM["mob." + e.kind] ? "mob." + e.kind : guyKey(e.kind)), 28, 2)}"></span>`).join("");
    const bar = `<button class="jail-bar${list.length ? " has" : ""}" data-jailtog="1" aria-expanded="${jailOpen}"><b>${t("jail_h", { n: list.length, m: cap })}</b><span class="jail-faces">${faces || `<span class="small dim">${t("jail_none_in")}</span>`}</span><span class="small">${t(jailOpen ? "jail_fold" : "jail_open")}</span></button>`;
    if (!jailOpen) return bar;
    for (let i = list.length; i < cap; i++) cards.push(`<div class="jail-c empty"><div class="small dim">${t("jail_empty")}</div></div>`);
    return `${bar}<div class="jail">${cards.join("")}</div>${G.runeLv("jail") < G.statMax("jail") ? `<div class="small dim jail-note">${t("jail_tip")}</div>` : ""}`;
  }
  const whereFrom = (kind, id) => DATA.regions.filter(R => R.pool.some(([k, x]) => k === kind && x === id) || (kind === "boss" && (R.raid_boss || []).includes(id))).map(R => regionName(R.id));
  function representative(kind, id) {
    const selected = teamSel?.kind === kind && teamSel.uid && findAny(kind, teamSel.uid);
    if (selected && selected.id === id) return selected;
    const score = unit => kind === "boss" ? unit.lv : unit.rar || 0;
    return S()[kindOf[kind]].filter(o => o.id === id).sort((a,b) => score(b)-score(a))[0];
  }
  function unitCloset(kind, unit) {
    const button = dressButton(kind, unit);
    if (!button) return "";
    const copies = S()[kindOf[kind]].filter(x => x.id === unit.id);
    if (copies.length < 2) return button;
    const options = copies.map((o,i) => {
      const place = G.placeOf(kind,o.uid);
      const name = advName(o) || t("dress_unit",{n:i+1});
      const floor = place ? " · " + t("floor",{n:S().floors[place.fi].depth}) : "";
      return `<option value="${o.uid}" ${unit===o?"selected":""}>${name}${floor}</option>`;
    });
    return `<select class="wearer" data-wearer="${kind}" aria-label="${t("tab_"+kind)}">${options.join("")}</select>${button}`;
  }
  function teamMob(id) {
    const d = G.MOBS[id], fs = d.forms || [], cur = G.formIdOf({ id }), o = { id };
    if (d.from) {
      const k = G.KINDS[d.from], best = representative("mob",id);
      if (!best) return "";
      const left = `<div><div class="team-h">${t("team_how")}</div><div class="small">${t("team_where_jail")}</div></div>`;
      const mid = `<div class="team-pic"><div class="big"><div class="art-icon" style="${artStyle(artOf("mob", best, true), PHONE() ? 96 : 144, 3)}"></div></div><b>${advName(best) || t("mob." + id)}</b><span class="small">${t("mob." + id)}</span>${unitCloset("mob",best)}</div>`;
      const inn = (k.innate || []).map((x, i) => x.length ? `<div class="ability-row" style="color:#9ad0ff">${LOC.rar[i + 1]}：<small>${actText(x, 0, k.elem)}</small></div>` : "");
      const right = `<div class="team-ab"><div class="team-h">${t("team_ab")}</div><div class="ability-row">◆ <b>${t("form_base")}</b><br><small>${kindAbility(k)}</small></div>${inn.join("")}</div>`;
      return `<div class="team-det">${left}${mid}${right}</div>`;
    }
    const nextF = fs.find(f => !G.formOpen(o, f));
    const left = `<div><div class="team-h">${t("team_how")}</div><div class="small">${t("team_where", { r: whereFrom("mob", id).join("、") || "—" })}</div>
      ${fs.map(f => { const n = Math.min(G.recOf(o, f.need), f.need.n); return `<div class="small" style="margin-top:6px">${t("form." + id + "_" + f.id)}：${t("rec." + f.need.key.replace(":", "_"))} ${n}/${f.need.n}</div><div class="prog"><span style="width:${n / f.need.n * 100}%"></span></div>`; }).join("")}
      <div class="small" style="color:var(--dim)">${t("team_rec_tip")}</div></div>`;
    const unit = representative("mob",id);
    const curArt = unit ? artOf("mob",unit,true) : mobKey({id});
    const nxArt = nextF && LIBM[`mob.${id}.${nextF.id}`] ? `mob.${id}.${nextF.id}` : null;
    const mid = `<div class="team-pic"><div class="big"><div class="art-icon" style="${artStyle(curArt, PHONE() ? 96 : 144, 3)}"></div></div><b>${cur ? t("form." + id + "_" + cur) : t("mob." + id)}</b>${unitCloset("mob",unit)}${nxArt ? `<div class="small">${t("team_next")}</div><div class="art-icon next" style="${artStyle(nxArt, 48)}"></div>` : ""}</div>`;
    const rows = [{ id: null }].concat(fs).map(f => {
      const open = !f.id || G.formOpen(o, f), on = (cur || null) === (f.id || null);
      const nm = f.id ? t("form." + id + "_" + f.id) : t("form_base");
      const say = f.id ? (f.say || d.say || []) : (d.say || []);
      const btn = on ? `<b style="color:#ffcf7a">${t("form_on")}</b>` : open ? `<button class="sm gold" data-form="${id}:${f.id || ""}">${t("form_use")}</button>` : "";
      return `<div class="ability-row" style="color:${open ? "#e8dcc4" : "#a89ab4"}">${on ? "◆" : "◇"} <b>${nm}</b> ${btn}<br><small>${sayText(say)}</small></div>`;
    });
    const inn = (d.innate || []).map((x, i) => `<div class="ability-row" style="color:#9ad0ff">${LOC.rar[i + 1]}：<small>${sayText(x)}</small></div>`);
    const right = `<div class="team-ab"><div class="team-h">${t("team_ab")}</div><div class="small">${t("mob_plain", { r: LOC.rar[1], d: "" }).replace(/：$/, "")}</div>${rows.join("")}${inn.join("")}</div>`;
    return `<div class="team-det">${left}${mid}${right}</div>`;
  }
  function teamBoss(id) {
    const st = S(), b = representative("boss", id); if (!b) return "";
    const d = G.BOSSES[id], ac = G.awCost(b), nx = (d.aw || [])[b.aw || 0];
    const left = `<div><div class="team-h">${t("team_how")}</div><div class="small">${t("team_where_boss", { r: whereFrom("boss", id).join("、") || "—" })}</div>
      <div class="small" style="margin-top:6px">${t("lv", { n: b.lv })} · ${t("boss_xp", { n: b.xp || 0, need: G.bossXpNeed(b) })}</div><div class="prog"><span style="width:${Math.min(100, (b.xp || 0) / G.bossXpNeed(b) * 100)}%"></span></div>
      <div class="small">${t("souls_pool", { n: st.souls || 0 })}</div>
      ${ac != null ? `<button class="gold" data-awk="${b.uid}" ${(st.souls || 0) >= ac ? "" : "disabled"}>${t("awaken_btn", { c: ac, n: st.souls || 0 })}</button>` : nx && G.featOpen("awaken") ? `<button disabled>${t("awaken_at", { n: nx.lv })}</button>` : ""}
      <div class="small" style="color:var(--dim)">${t("soul_tip")}</div></div>`;
    const mid = `<div class="team-pic"><div class="big"><div class="art-icon" style="${artStyle(artOf("boss", b, true), PHONE() ? 96 : 144, 3)}"></div></div><b>${t("boss." + id)}</b><span class="small">${t("aw_n", { n: G.awTier(b) })}</span>${unitCloset("boss",b)}</div>`;
    const rows = [`<div class="ability-row">◆ <b>${t("team_base")}</b><br><small>${sayText(d.say || [], G.bossMax(b).pow)}</small></div>`].concat((d.aw || []).map((a, ai) => { const on = ai < G.awTier(b); return `<div class="ability-row" style="color:${on ? "#ffcf7a" : "#a89ab4"}">${on ? "★" : "☆"} <b>${t("aw_lv", { n: a.lv })}</b><br><small>${sayText(a.say, G.bossMax(b).pow)}</small></div>`; }));
    const right = `<div class="team-ab"><div class="team-h">${t("team_ab")}</div>${rows.join("")}<button class="sm" data-btree="${b.uid}">${t("team_tree")}</button></div>`;
    return `<div class="team-det">${left}${mid}${right}</div>`;
  }
