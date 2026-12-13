  // 两种尺寸共用原始数值。只在绘制时限定百分比。
  function meter(value, max) {
    const fill = max > 0 ? Math.min(100, Math.max(0, 100 * value / max)) : 0;
    return `<span class="xp-line" aria-hidden="true"><i style="width:${fill.toFixed(2)}%"></i></span>`;
  }
  function sprite(key, size) {
    return `<span class="art-icon" aria-hidden="true" style="${artStyle(key, size, 3)}"></span>`;
  }
  // The miniature and its slot share click, drag and drop handling.
  function formationCell(target) {
    const stand = target.closest("[data-stand]");
    return stand ? $("page-body").querySelector(`[data-slot="${stand.dataset.stand}"]`) : target.closest(".cell");
  }
  function entourage(kind, fi, slots) {
    const actors = [];
    slots.forEach((uid, si) => {
      const unit = uid && findAny(kind, uid);
      if (!unit) return;
      const key = artOf(kind, unit, true);
      const active = slotSel?.fi === fi && slotSel.kind === kind && slotSel.si === si;
      actors.push(`<button class="stand${unit.revive > 0 ? " fallen" : ""}" data-stand="${kind}:${fi}:${si}"
        aria-label="${nameOf(kind,unit)}" aria-pressed="${active}">${sprite(key,48)}</button>`);
    });
    return actors.length ? `<div class="flank ${kind}">${actors.join("")}</div>` : "";
  }
  function throne(fi, b, selected) {
    const fl = S().floors[fi];
    return `<div class="hall-stage">${royalSeat(fi,b,selected)}${entourage("mob",fi,fl.mobs)}${entourage("item",fi,fl.items)}</div>`;
  }
  function royalSeat(fi, b, selected) {
    const attrs = `data-slot="boss:${fi}:0" aria-pressed="${selected}"`;
    const cls = "cell lm" + (selected ? " sel" : "");
    if (!b) {
      const spare = S().bosses.some(o => !G.placeOf("boss", o.uid));
      return `<button class="${cls} none" ${attrs}><span class="lm-q">?</span>
        <span class="lm-nm">${t("lm_none")}</span><span class="lm-lv">${t(spare ? "lm_pick" : "lm_how")}</span></button>`;
    }
    const points = G.bossTalPoints(b), xp = b.xp || 0, need = G.bossXpNeed(b);
    return `<button class="${cls} r3${b.revive > 0 ? " dead" : ""}" ${attrs} data-drag="1">
      <span class="lm-pic">${sprite(artOf("boss", b, true), PHONE() ? 96 : 144)}</span>
      ${b.revive > 0 ? `<span class="lm-rev">${reviveTime(b.revive)}</span>` : ""}
      <span class="lm-nm">${nameOf("boss", b)}</span>
      <span class="lm-lv">${t("lv", { n: b.lv })} · ${t("boss_xp", { n: xp, need })}</span>
      ${meter(xp, need)}${points ? `<span class="lm-pt">${t("lm_pt", { n: points })}</span>` : ""}
    </button>`;
  }

  // 每条只显示一个阶段的进度。觉醒看等级，王座下方看当前级的经验。
  function milestones(fl) {
    const st = S(), b = fl.boss && G.findBoss(fl.boss), rows = [];
    function add(key, text, value, max) {
      const progress = max ? `<strong>${nf(value)} / ${nf(max)}</strong>${meter(value, max)}` : "";
      rows.push(`<div class="milestone">${sprite(key, 32)}<span>${text}</span>${progress}</div>`);
    }
    if (b) {
      const key = portraitOf("boss", b), points = G.bossTalPoints(b);
      if (b.revive > 0) add(key, t("dk_sum_boss_dead", { s: reviveTime(b.revive) }));
      else if (points) add(key, t("lm_pt", { n: points }));
      const tier = (G.BOSSES[b.id].aw || []).find(a => b.lv < a.lv);
      if (tier && G.featOpen("awaken")) add(key, t("goal_aw", { name: nameOf("boss", b) }), b.lv, tier.lv);
    }
    const seen = new Set();
    for (const uid of fl.mobs) {
      const m = uid && G.findMob(uid), o = m && G.ownMob(m);
      if (!o || seen.has(o.id)) continue;
      seen.add(o.id);
      const f = (G.MOBS[o.id].forms || []).find(x => !G.formOpen(o, x));
      if (!f) continue;
      const what = t("rec." + f.need.key.replace(":", "_"));
      add(portraitOf("mob", o), t("goal_form", { form: t("form." + o.id + "_" + f.id), what }),
        Math.min(G.recOf(o, f.need), f.need.n), f.need.n);
    }
    const ladder = G.nextLadder(st.region);
    if (ladder) add("chest.3", t("goal_ladder", { what: t("ladder." + ladder.kind) }), G.heatMaxOf(st.region), ladder.lv);
    const cost = G.digCost();
    if (cost != null) add("icon.t.dig_b2", t("goal_depth", { n: st.floors.length + 1 }), Math.min(cost, st.magic), cost);
    return `<section class="milestones"><h3>${t("goal_h")}</h3>${rows.join("") || t("dk_sum_none")}</section>`;
  }
  function reserveTabs(active, counts, filter, better) {
    const tabs = ["hunt", "mob", "item", "boss"].map(k => {
      const badge = k === "hunt" ? sprite("icon.t.drop_rate", 18) : `<small>${counts[k]}</small>`;
      return `<button class="sm" aria-pressed="${active === k}" data-dk="${k}">${t("tab_" + k)}${badge}</button>`;
    });
    return `<div class="reserve-tabs">${tabs.join("")}</div>` +
      (filter ? `<button class="tog ${better ? "on" : ""}" data-better="1">${t("dk_better")}</button>` : "");
  }
