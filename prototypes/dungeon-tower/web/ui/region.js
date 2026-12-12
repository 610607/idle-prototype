  // Page 4: 地区与刷图效率
  const huntName = key => t(key.replace(":", "."));
  function pageRegion() {
    const st = S(), rid = st.region, R = G.region(), hn = G.heatOf(rid), hm = G.heatMaxOf(rid), cap = G.heatCapOf(rid), auto = st.autoHeat !== false;
    const m = G.metrics(), top = Math.max(B.raid_gate, cap === Infinity ? hm + 3 : cap);
    const next = DATA.regions.find(r => r.unlock === rid), need = G.raidNeed(rid), got = G.stopsIn(rid), rcd = st.raidCd[rid] || 0;
    const left = `<div class="box-card"><div class="lsec-h">${t("eff_h")}</div>
      <div class="eff-grid">
        <div class="eff-card"><b>${nf(m.magicPerMin * TS)}</b><span>${t("eff_magic", { n: t("magic") })}</span></div>
        <div class="eff-card"><b>${r2(m.packsPerMin * TS)}</b><span>${t("eff_packs", { n: "" }).trim()}</span></div>
        <div class="eff-card"><b style="color:${m.stopRate >= 90 ? "#8ef0a4" : "#ff9a86"}">${m.stopRate}%</b><span>${t("stop_label")} · ${t("eff_clear", { s: m.avgClearS ? rt(m.avgClearS) : "—" })}</span></div>
      </div>
      <div class="small">${t("eff_cd", { cd: rt(m.packCd) })} · ${m.packIn > 0 ? t("cap_next", { s: secs(m.packIn) }) : t("cap_wait")}</div></div>
      <div class="box-card"><div class="lsec-h">${t("heat_h", { n: hn })}<span class="dim">${cap === Infinity ? t("heat_nocap", { m: hm }) : t("heat_cap", { m: hm, c: cap })}</span></div>
      <div class="ladder">${Array.from({ length: top + 1 }, (_, i) => `<i class="${i === hn ? "cur" : i <= hm ? "got" : ""} ${i === B.raid_gate && !st.cleared.includes(rid) ? "gate" : ""}">${i}</i>`).join("")}</div>
      <div class="row-btns"><button data-heat="-1" ${hn <= 0 || st.raid ? "disabled" : ""}>${t("heat_down")}</button><button data-heat="1" ${hn >= hm || st.raid ? "disabled" : ""}>${t("heat_up")}</button><button class="${auto ? "gold" : ""}" data-autoheat="1">${t(auto ? "auto_on" : "auto_off")}</button></div>
      ${hn >= hm && hm < cap ? `<div class="need no" style="margin-top:6px">${t(auto ? "heat_up_why_auto" : "heat_up_why", { n: hm + 1, k: B.heat_auto_run })}</div>` : ""}</div>
      <div class="box-card"><div class="lsec-h">${t("raid_t", { region: regionName(rid) })}<span class="dim">${st.cleared.includes(rid) ? t("raid_done") : next ? t("raid_need", { next: regionName(next.id) }) : ""}</span></div>
      <div class="need ${hm >= B.raid_gate ? "ok" : "no"}">${hm >= B.raid_gate ? "✓" : "✗"} ${t("need_heat", { n: B.raid_gate, m: hm })}</div>
      <div class="need ${got >= need ? "ok" : "no"}">${got >= need ? "✓" : "✗"} ${t("need_stops", { n: Math.min(got, need), m: need })}</div>
      <div class="row-btns" style="margin-top:7px"><button class="gold" data-raid="1" ${G.raidReady() ? "" : "disabled"}>${st.raid ? t("raid_live") : rcd > 0 ? t("raid_cd", { s: secs(rcd) }) : t("raid_go")}</button></div></div>`;

    const hunt = G.huntInfo(rid);
    const trail = [];
    if (hunt.key) {
      trail.push(t("hunt.finds", { n: hunt.count }));
      const [hk, hid] = hunt.key.split(":");
      if (hk === "mob") trail.push(t("hunt.copies", { n: Math.min(3, st.mobs.filter(x => x.id === hid && rarOf("mob", x) === 0).length) }));
      if (hunt.misses) trail.push(t("hunt.tracks", { n: hunt.misses }));
    }
    const right = `<div class="box-card">${targetShelf(rid, hunt, t, artStyle)}
      <div class="hunt-trail">${trail.join(" · ")}</div></div>
      <div class="box-card"><div class="lsec-h">${t("region_t")}<span class="dim"><button class="sm" data-regdetail="1">${t("region_detail")}</button></span></div>` +
      DATA.regions.map(r => {
        const open = st.open.includes(r.id), cur = r.id === rid;
        const hi = G.huntInfo(r.id), f1 = hi.options.find(k => k.startsWith("item:")), f2 = hi.options.find(k => k.startsWith("mob:"));
        const loot = hi.key ? t("hunt.tracking", { name: huntName(hi.key) }) : [f1, f2].filter(Boolean).map(huntName).join("、");
        return `<div class="rgrow ${cur ? "cur" : ""} ${open ? "" : "locked"}"><b>${regionName(r.id)}</b><span class="small">${open ? t("heat_short", { n: G.heatOf(r.id), m: G.heatMaxOf(r.id) }) + (st.cleared.includes(r.id) ? " · " + t("cleared") : "") : t("region_locked", { prev: regionName(r.unlock) })}<br>${loot}</span>${cur ? `<span class="chip">${t("region_cur")}</span>` : open ? `<button class="sm gold" data-go="${r.id}" ${st.raid ? "disabled" : ""}>${t("region_go")}</button>` : ""}</div>`;
      }).join("") + `</div>
      <div class="box-card"><div class="lsec-h">${t("goals_t")}<span class="dim">${t("goal_bonus", { n: Math.round(G.goalBonus(rid) * 100) })}</span></div>` +
      [...new Set(R.kinds)].map(k => {
        const n = (st.goals[rid] || {})[k] || 0, tier = G.goalTier(rid, k), nx = B.goal_tiers[tier];
        return `<div class="small">${t("goal_row", { region: regionName(rid), kind: t("kind." + k), n, next: nx ?? "—" })}<div class="bar2"><span style="width:${nx ? Math.min(100, n / nx * 100) : 100}%"></span></div></div>`;
      }).join("") + `</div>`;
    return `<div class="reg-split"><div>${left}</div><div>${right}</div></div>`;
  }
