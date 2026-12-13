  // ---------- 文本工具 ----------
  const regionName = id => t("region." + id);
  function opNum(op, sc) {
    const R = G.region();
    if (op.hit === "gold" || op.hit === "oil") return Math.round(op.n * sc * R.bounty / 5);
    if (op.hit === "poison") return Math.round(op.n * sc);
    return Math.round(op.n * sc * G.pw());
  }
  function fxText(list, sc, it) {
    const parts = [];
    for (const op of list || []) {
      if (op.if) {
        const th = fxText(op.then, sc, it), el = fxText(op.else, sc, it);
        parts.push(t("fx.if", { cond: t("cond." + op.if) }) + th + (el ? "；" + t("fx.else") + el : ""));
        continue;
      }
      if (op.hit) {
        if (op.pct) parts.push(t(op.hit === "dark" ? "fx.pct_sp" : "fx.pct_hp", { tag: t("tag." + op.hit), n: Math.round(op.pct * 100) }));
        else parts.push(t("fx.hit", { tag: t("tag." + op.hit), n: opNum(op, sc) }));
      }
      if (op.base_x) parts.push(t("fx.base_x", { n: op.base_x }));
      if (op.mult) parts.push(t("fx.mult", { n: r2(op.mult * Math.sqrt(sc)) }));
      if (op.bonus) parts.push(t("fx.bonus_" + op.bonus, { n: r2(it ? it.bonus || 0 : 0) }));
      if (op.mult_per_burn) parts.push(t("fx.mult_per_burn", { n: r2(op.mult_per_burn * Math.sqrt(sc)) }));
      if (op.fear_per_burn) parts.push(t("fx.fear_per_burn", { n: r2(op.fear_per_burn * sc * G.pw()) }));
      if (op.double_poison) parts.push(t("fx.double_poison", { n: Math.round(op.double_poison * sc) }));
      if (op.items_again) parts.push(t("fx.items_again"));
      if (op.tag) parts.push(t("fx.tag", { n: Math.round((op.n || 1) * sc), tag: t("cond." + op.tag) }));
      if (op.emit) parts.push(t("fx.emit_" + op.emit));
      if (op.raise) parts.push(op.raise >= 9 ? t("fx.raise_all") : t("fx.raise", { n: op.raise }));
      if (op.heal) parts.push(t(op.heal === "sp" ? "fx.heal_sp" : "fx.heal_hp", { n: Math.round((op.n || 0.1) * 100) }));
    }
    return parts.join("，");
  }
  // 句子：什么时候、对谁、条件、做什么（tower.json 的 say）
  function sayText(says, sc) {
    return (says || []).map(sy => {
      const at = t("say.at_" + sy.at + (sy.self && LOC.say["at_" + sy.at + "_self"] ? "_self" : ""), { n: sy.nth || "" });
      const who = sy.who && LOC.say["who_" + sy.who] ? t("say.who_" + sy.who) : "";
      const cond = sy.if ? t("say.if", { cond: t("cond." + sy.if) }) : sy.tag ? t("say.if_tag", { tag: t("cond." + sy.tag) }) : "";
      return at + cond + who + fxText(sy.do, (sc || 1) * G.sayW(sy), null);
    }).join("。");
  }
  // 技能句子（冒险者和收编的部下通用）：给了 atk 写成数，没给写倍数
  function actText(acts, atk, elem) {
    return (acts || []).map(a => {
      const who = t("act.who_" + a.who);
      return t("act.at_" + a.at, { s: rt(a.s || 0) }) + a.do.map(op => {
        if (op.hit) { const e = op.hit === "own" ? elem : op.hit; return atk ? t("act.hit", { who, n: nf(Math.round(atk * (op.x || 1))), elem: t("tag." + e) }) : t("act.hit_x", { who, x: op.x || 1, elem: t("tag." + e) }); }
        if (op.heal) return t(op.heal === "sp" ? "act.heal_sp" : "act.heal_hp", { who, p: Math.round((op.n || 0.1) * 100) });
        if (op.haste) return t("act.haste", { who, p: Math.round(op.haste * 100), s: rt(op.s || 6) });
        if (op.self_burn) return t("act.self_burn", { n: op.self_burn });
        return "";
      }).filter(Boolean).join("，");
    }).join("。");
  }
  function kindAbility(k, atk, rar) {
    const inn = rar ? (k.innate || []).slice(0, rar).flat() : [];
    return [k.taunt && t("act.taunt"), k.aim === "top" && t("act.aim_top"), actText((k.act || []).concat(inn), atk, k.elem || "blade")].filter(Boolean).join("。") || t("act.none");
  }
  const advName = o => {
    if (!companyPreview && o?.nm != null && LOC.adv_names) return LOC.adv_names[o.nm % LOC.adv_names.length];
    const id = o?.visitorId ?? o?.vid ?? (o?.party ? o.id : 0);
    if (dolls.company && id > 0) {
      const index = (id-1) % dolls.company.length, round = Math.floor((id-1)/dolls.company.length);
      return dolls.company[index].name + (round ? " · "+(round+1) : "");
    }
    return o && o.nm != null && LOC.adv_names ? LOC.adv_names[o.nm % LOC.adv_names.length] : "";
  };
  function itemText(it) {
    const d = G.ITEMS[it.id];
    if (!d.fx) return sayText(d.say, G.itemSc(it));
    const w = G.whenOf(it);
    let s = (w ? t("say.at_" + w.at) + t("say.who_all") : t("fx.when_every", { s: rt(G.itemCd(it)) })) + fxText(d.fx, G.itemSc(it), it);
    if (d.grow) s += "。" + t("fx.grow_" + d.grow.on, { n: d.grow.v });
    return s;
  }
  function affixText(a) {
    const A = G.AFFIX[a.id];
    if (A.slot === "special") return t("special." + a.id) + "：" + t("special_desc." + a.id);
    if (a.id === "pair") return t("affix.pair", { name: t(a.k + "." + a.ref), v: +a.v.toFixed(2) });
    const R = G.region();
    let v = A.id === "every" ? +a.v.toFixed(1) : a.v;
    if (A.slot === "do") v = A.op.hit === "gold" || A.op.hit === "oil" ? Math.round(a.v * R.bounty / 5) : Math.round(a.v * G.pw());
    return t("affix." + a.id, { v, p: Math.round(a.v * 100) });
  }
  function mobText(m) {
    const d = G.MOBS[m.id], mx = G.mobMax(m);
    if (d.from) { const o = G.ownMob(m), k = G.KINDS[d.from], r = rarOf("mob", o); return { stat: t("mob_stat", { hp: nf(mx.hp), atk: nf(mx.atk), aspd: rt(mx.aspd) }), skill: (advName(o) ? advName(o) + " · " : "") + t("tag." + d.elem) + " · " + kindAbility(k, mx.atk, 0), innate: r ? t("innate", { r: LOC.rar[r], d: actText((k.innate || []).slice(0, r).flat(), mx.atk, d.elem) }) : "" }; }
    const o = G.ownMob(m), f = G.formOf(o);
    const nm = f ? t("form." + m.id + "_" + f.id) + " · " : "";
    const inn = G.mobInnate(m), base = G.mobSays(m).slice(0, G.mobSays(m).length - inn.length);
    return { stat: t("mob_stat", { hp: nf(mx.hp), atk: nf(mx.atk), aspd: rt(mx.aspd) }), skill: nm + t("tag." + d.elem) + " · " + (base.length ? sayText(base) : t("mob_plain", { r: LOC.rar[1], d: sayText(d.say || []) })), innate: inn.length ? t("innate", { r: LOC.rar[rarOf("mob", o)], d: sayText(inn) }) : "" };
  }
  function bossText(b) {
    const d = G.BOSSES[b.id], mx = G.bossMax(b), s = G.pw();
    const aw = G.awOf(b), sk = (aw && aw.say) || d.say;
    const pas = LOC.boss_passive[b.id] ? t("boss_passive." + b.id, { m: r2(0.3 * mx.pow) }) : "";
    const s2 = d.skill2.say ? sayText(d.skill2.say, mx.pow) : t("boss_skill2." + d.skill2.id);
    const act = d.act ? "。" + actText(d.act, mx.atk, d.elem) : "";
    return { stat: t("boss_stat", { hp: nf(mx.hp), atk: nf(mx.atk), cd: rt(mx.cd) }), skill: (advName(b) ? advName(b) + " · " : "") + (aw ? t("aw_lv", { n: aw.lv }) + " · " : "") + sayText(sk, mx.pow) + act, pas, s2 };
  }
  function skillText(id) { const d = G.SKILLS[id]; return fxText(d.fx, 1, null) + " · " + t("t_s", { s: rt(d.cd) }); }
  const kindOf = { item: "items", mob: "mobs", boss: "bosses" };
  const findAny = (kind, uid) => kind === "item" ? G.findItem(uid) : kind === "mob" ? G.findMob(uid) : G.findBoss(uid);
  const itemKey = it => it.rar >= 3 && LIBM["item." + it.id + ".leg"] ? "item." + it.id + ".leg" : "item." + it.id;
  function allyLook(kind, o) {
    if (kind === "mob") return costumeLook(kind, G.ownMob(o));
    if (kind === "boss") return costumeLook(kind, o);
    return null;
  }
  const artOf = (kind, o, body = false) => dolls.badge(allyLook(kind, o), body) ||
    (kind === "mob" ? mobKey(o) : kind === "boss" ? bossKey(o) : kind === "item" ? itemKey(o) : kind + "." + o.id);
  function portraitOf(kind, o) {
    const key = artOf(kind, o);
    if (key?.startsWith("party-")) return key;
    const face = (kind === "boss" ? "boss." + o.id : key) + ".portrait";
    return LIBM[face] ? face : key;
  }
  function drawAlly(look, o, now, x, y, attack, hurt, engaged) {
    return dolls.actor(ctx, look, o, now, x, y, attack, hurt, speed * TS, RM, acc, engaged);
  }
  const tierLab = n => t("tier_lab", { n: n || 1 });
  const nameOf = (kind, o) => {
    if (kind === "item" && o.rar >= 3 && LOC.item_leg && LOC.item_leg[o.id]) return LOC.item_leg[o.id];
    if (kind === "mob") { const f = G.formIdOf(o); if (f) return t("form." + o.id + "_" + f); }
    return t((kind === "item" ? "item." : kind === "mob" ? "mob." : "boss.") + o.id);
  };
  const elemOf = (kind, o) => kind === "item" ? G.ITEMS[o.id].tag : kind === "mob" ? G.MOBS[o.id].elem : G.BOSSES[o.id].elem;
  const rarOf = (kind, o) => kind === "item" ? o.rar : kind === "mob" ? (o.rar ?? Math.min(3, (o.star || 1) - 1)) : 3;

  let watched = null;
  function toast(msg, badge) {
    watched = null;
    const el = $("toast");
    el.classList.toggle("portrait", !!badge);
    el.textContent = msg;
    if (badge) {
      const pic = document.createElement("span");
      pic.className = "art-icon";
      pic.style.cssText = dolls.style(badge,48);
      el.prepend(pic);
    }
    el.classList.add("on");
    clearTimeout(toastTimer);
    // 字多就多停一会，试玩里长提示没读完就没了（#645）
    toastTimer = setTimeout(() => { watched = null; el.classList.remove("on"); }, Math.min(5000, 2200 + Math.max(0, String(msg).length - 10) * 120));
  }
  function watchVisitor(v, look) {
    toast("", dolls.badge(look));
    const label = document.createElement("span");
    $("toast").append(label);
    watched = { v, label, next:0 };
    updateWatch(performance.now());
  }
  function updateWatch(now) {
    if (!watched || watched.next > now) return;
    const { v, label } = watched;
    if (v.done || v.fi !== activeFi || !S().visitors.includes(v)) {
      watched = null;
      $("toast").classList.remove("on");
      return;
    }
    watched.next = now + 150;
    const name = [advName(v),t("kind." + v.kind)].filter(Boolean).join(" · ");
    label.textContent = name + "\n" + t("hp") + " " + nf(v.hp) + " / " + nf(v.hpMax)
      + "　" + t("sp") + " " + nf(v.sp) + " / " + nf(v.spMax);
  }
  const lastBump = new WeakMap();
  function bump(el, kind) {
    if (!el || RM || !el.animate) return;
    const now = performance.now(); if (now - (lastBump.get(el) || 0) < 160) return; lastBump.set(el, now);
    const kf = kind === "fire" ? [{ borderColor: "#6c5aa6" }, { borderColor: "#ffe08a" }, { borderColor: "#6c5aa6" }] :
      [{ transform: "scale(1)" }, { transform: "scale(1.06)", filter: "brightness(1.25)" }, { transform: "scale(1)" }];
    el.animate(kf, { duration: 220, easing: "ease-out" });
  }
  function floorWhy(fl) {
    const b = fl.boss && G.findBoss(fl.boss);
    if (!fl.mobs.some(Boolean) && !fl.boss) return ["bad", t("why_bare")];
    if (G.floorClear(fl)) return ["bad", b && b.revive > 0 ? t("why_boss_rev", { s: reviveTime(b.revive) }) : t("open_floor")];
    // 层主在复活就不算守住，部下都活着也一样（Opus 试玩：标题写“守住”，层主其实倒了）
    if (b && b.revive > 0) return ["bad", t("why_boss_rev2", { s: reviveTime(b.revive) })];
    if (fl.mobs.includes(null) && S().mobs.some(m => !G.placeOf("mob", m.uid))) return ["bad", t("why_empty")];
    const dead = fl.mobs.filter(u => { const m = u && G.findMob(u); return m && m.revive > 0; }).length;
    if (dead) return ["half", t("why_mob_rev", { n: dead })];
    return ["ok", t("blocked")];
  }
