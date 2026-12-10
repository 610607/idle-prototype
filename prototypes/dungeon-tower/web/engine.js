// tower 第二版引擎：机关装在层上自动结算，法术是一副小牌组，打进层上的法阵。
// 纯 JS，不碰 DOM；网页和机器人（node）共用。规则见 docs/dungeon-tower-v2.md。
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.TowerEngine = factory();
})(typeof self !== "undefined" ? self : this, function () {
  function mulberry32(seed) {
    let a = seed >>> 0;
    return function () {
      a |= 0; a = (a + 0x6d2b79f5) | 0;
      let t = Math.imul(a ^ (a >>> 15), 1 | a);
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  function createGame(DATA, savedState, opts) {
    const B = DATA.balance;
    const byId = list => Object.fromEntries(list.map(x => [x.id, x]));
    const TRAPS = byId(DATA.traps);
    const SPELLS = byId(DATA.spells);
    const TERRAINS = byId(DATA.terrains);
    const BOSSES = byId(DATA.bosses);
    const REACTIONS = byId(DATA.reactions);
    const TALENTS = byId(DATA.lord_tree);
    const RX_BY_ON = {};
    for (const r of DATA.reactions) (RX_BY_ON[r.on] = RX_BY_ON[r.on] || []).push(r);

    let uidSeq = 1, vidSeq = 1;
    let meta = freshMeta();
    let S = null;
    let rng = mulberry32(1);
    let fxQueue = [];

    function freshMeta() {
      return { infamy: 0, runs: 1, talents: {}, seenReactions: [], bestMagic: 0, bestTier: 1, autoCastOn: true };
    }
    const tLv = id => meta.talents[id] || 0;
    function lvScale(lv) {
      const a = B.lv_scale;
      if (lv <= a.length) return a[Math.max(1, lv) - 1];
      return a[a.length - 1] * Math.pow(1.28, lv - a.length);
    }
    const multScale = sc => 1 + 0.5 * (sc - 1);
    const slotCap = () => B.slot_cap + (tLv("slot_cap") > 0 ? 1 : 0);
    const handSize = () => B.hand_size + (tLv("hand_size") > 0 ? 1 : 0) + (S ? S.lordHand : 0);
    const manaMax = () => B.mana_max + (S ? S.lordMana : 0);
    const crossBase = () => B.cross_floor_mult + B.cross_floor_step * tLv("cross_mult");
    const chargesOf = def => def.charges + (tLv("spell_charges") > 0 ? B.spell_charges_talent : 0);
    const currentMap = () => DATA.maps[Math.min(S.tier, DATA.maps.length) - 1];

    function pushFx(ev) { fxQueue.push(Object.assign({ at: S.time }, ev)); if (fxQueue.length > 200) fxQueue.shift(); }
    function drainFx() { const o = fxQueue; fxQueue = []; return o; }

    // --- 开局 ---
    function makeTrap(id, lv) { return { uid: uidSeq++, id, lv: lv || 1, bonus: 0, earned: 0, trig: 0 }; }
    function makeSpell(id, lv) { return { uid: uidSeq++, id, lv: lv || 1, earned: 0, casts: 0 }; }
    function makeFloor(depth, terrain, slots) {
      return { depth, terrain, terrainLv: 1, boss: null, slots: Array(slots).fill(null), spell: null, slotsBought: 0 };
    }
    function shuffle(a) {
      for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(rng() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; }
      return a;
    }

    function startNewRun(startTerrain, seed) {
      seed = (seed ?? (Date.now() ^ (meta.runs * 2654435761))) >>> 0;
      rng = mulberry32(seed);
      uidSeq = 1; vidSeq = 1;
      const open = openTerrains();
      const t0 = open.includes(startTerrain) ? startTerrain : open[0];
      const st = DATA.start;
      const f0 = makeFloor(1, t0, B.first_floor_slots + (tLv("start_slot") > 0 ? 1 : 0));
      const lv0 = 1 + tLv("starter_lv");
      const traps = [];
      st.slots.forEach((id, i) => { if (id) { const c = makeTrap(id, lv0); traps.push(c); f0.slots[i] = c.uid; } });
      for (const id of st.storage) traps.push(makeTrap(id, lv0));
      S = {
        version: DATA.version, seed, time: 0,
        magic: B.start_magic, totalMagic: 0, tier: 1, raidClears: 0, done: false,
        floors: [f0], traps, spells: st.spells.map(id => makeSpell(id)),
        draw: [], hand: [], disc: [],
        mana: 3, manaTimer: B.mana_regen_s, spawnTimer: 0.8, autoTimer: B.auto_cast_s,
        queue: [], visitors: [], raid: null, lastRaid: null, offer: null, bossOffer: null,
        trapPacks: 0, spellPacks: 0, removes: 0, slotsBought: 0,
        lordAura: 0, lordMana: 0, lordHand: 0, lordLure: 0,
        recent: [], kills: 0, flees: 0, walks: 0, casts: 0
      };
      S.draw = shuffle(S.spells.map(c => c.uid));
      drawToFull();
      fillQueue();
      fxQueue = [];
      return S;
    }
    function openTerrains() { return DATA.terrains.filter(t => t.open || tLv("unlock_terrains") > 0).map(t => t.id); }

    // --- 牌堆 ---
    const findTrap = uid => S.traps.find(c => c.uid === uid) || null;
    const findSpell = uid => S.spells.find(c => c.uid === uid) || null;
    function trapPlace(uid) {
      for (let fi = 0; fi < S.floors.length; fi++) {
        const si = S.floors[fi].slots.indexOf(uid);
        if (si >= 0) return { fi, si };
      }
      return null;
    }
    function drawOne() {
      if (!S.draw.length) {
        if (!S.disc.length) return false;
        S.draw = shuffle(S.disc.splice(0));
        pushFx({ type: "reshuffle", n: S.draw.length });
      }
      const uid = S.draw.shift();
      S.hand.push(uid);
      pushFx({ type: "draw", uid });
      return true;
    }
    function drawToFull() { while (S.hand.length < handSize() && drawOne()); }

    // --- 来客 ---
    function fillQueue() {
      const map = currentMap();
      while (S.queue.length < B.preview_n) S.queue.push(map.normal_kinds[Math.floor(rng() * map.normal_kinds.length)]);
    }
    function makeVisitor(kind, h, f, traits, isRaid, bounty) {
      return {
        id: vidSeq++, kind, isRaid: !!isRaid, traits: traits.slice(), bounty,
        hMax: h, fMax: traits.includes("brave") ? Math.ceil(f * 1.5) : f, h: 0, f: 0,
        st: { hurt: false, laden: false, oil: false, dark: false, burn: 0, poison: 0, hurtPrev: false },
        base: 0, mult: 0, reacted: 0, fi: 0, progress: 0, fired: false, done: false, end: null,
        pierce: [], rx: {}, log: [], gained: 0
      };
    }

    // --- 打出、反应、结算 ---
    function has(v, need) {
      switch (need) {
        case "hurt": return v.st.hurt;
        case "laden": return v.st.laden;
        case "oil": return v.st.oil;
        case "burn": return v.st.burn > 0;
        case "poison": return v.st.poison > 0;
        case "hurt_prev": return v.st.hurtPrev;
        case "fear_half": return v.f * 2 >= v.fMax;
        case "raid": return v.isRaid;
        case "dual": return v.h >= v.hMax && v.f >= v.fMax;
      }
      return false;
    }
    function resisted(v, trait) { return v.traits.includes(trait) && !v.pierce.includes(trait); }
    function harm(v, n, elem) {
      if (n <= 0) return 0;
      let val = n;
      if (elem && resisted(v, "res_" + elem)) val = Math.floor(val * 0.5);
      val = Math.max(1, Math.round(val));
      v.h = Math.min(v.hMax, v.h + val);
      v.st.hurt = true;
      return val;
    }
    function fear(v, n) {
      if (n <= 0) return 0;
      let val = n;
      if (v.traits.includes("brave") && v.pierce.includes("brave")) val *= 1.5;
      val = Math.max(1, Math.round(val));
      v.f = Math.min(v.fMax, v.f + val);
      return val;
    }

    // ctx: { v, fl, fi, src: {kind:'trap'|'spell'|'terrain'|'lord', uid}, sc, dry }
    function hit(ctx, elem, n) {
      const { v, fl } = ctx;
      n = Math.round(n * ctx.sc);
      if (n <= 0) return;
      if (elem === "blade") {
        harm(v, n, "blade");
        const boss = fl.boss && BOSSES[fl.boss.id];
        if (boss && boss.mod === "blade_poison") v.st.poison += boss.n + boss.n_lv * (fl.boss.lv - 1);
      } else if (elem === "dark") { fear(v, n); v.st.dark = true; }
      else if (elem === "fire") { harm(v, n, "fire"); v.st.burn += 1; }
      else if (elem === "poison") { v.st.poison += n; }
      else if (elem === "gold") { v.base += n; v.st.laden = true; }
      else if (elem === "oil") { v.base += n; v.st.oil = true; }
      credit(ctx);
      if (!ctx.dry) pushFx({ type: "hit", fi: ctx.fi, vid: v.id, elem, n, src: ctx.src.kind, si: ctx.src.si });
      react(ctx, elem);
    }
    function react(ctx, on) {
      const { v, fl } = ctx;
      for (const r of RX_BY_ON[on] || []) {
        if (v.done || v.rx[r.id] || !has(v, r.need)) continue;
        v.rx[r.id] = 1;
        fireRx(ctx, r);
      }
    }
    function fireRx(ctx, r) {
      const { v, fl } = ctx;
      let base = r.base || 0, mult = r.mult || 0;
      if (r.consume === "oil") v.st.oil = false;
      if (r.harm_per) {
        const p = v.st.poison; v.st.poison = 0;
        harm(v, p * r.harm_per, "poison"); mult += p * r.mult_per;
      }
      if (r.harm) harm(v, r.harm, null);
      if (r.harm_burn) harm(v, v.st.burn + (r.burn || 0), "fire");
      if (r.burn) v.st.burn += r.burn;
      if (r.fear) fear(v, r.fear);
      const boss = fl.boss && BOSSES[fl.boss.id];
      if (boss) {
        const m = (boss.m || 0) + (boss.m_lv || 0) * (fl.boss.lv - 1);
        if (boss.mod === "fear_react" && r.fear) mult += m;
        if (boss.mod === "fire_react" && (r.on === "fire" || r.on === "enter")) mult += m;
      }
      v.base += base; v.mult += mult; v.reacted++;
      if (r.mana && !ctx.dry) S.mana = Math.min(manaMax(), S.mana + r.mana);
      if (!ctx.dry) {
        if (!meta.seenReactions.includes(r.id)) meta.seenReactions.push(r.id);
        v.log.push(r.id);
        pushFx({ type: "react", fi: ctx.fi, vid: v.id, rid: r.id, base, mult: +mult.toFixed(2) });
        if (r.id === "ignite" || r.id === "plague_blast") grow(ctx.fl, "ignite");
      }
    }
    function credit(ctx) {
      if (ctx.dry || !ctx.card) return;
      ctx.card.trig = (ctx.card.trig || 0) + 1;
      ctx.v.creditUids = ctx.v.creditUids || [];
      if (!ctx.v.creditUids.includes(ctx.card.uid)) ctx.v.creditUids.push(ctx.card.uid);
    }
    function grow(fl, on) {
      for (const uid of fl.slots) {
        const c = uid && findTrap(uid);
        const def = c && TRAPS[c.id];
        if (def && def.grow && def.grow.on === on) {
          c.bonus = +(c.bonus + def.grow.v * (c.lv >= 3 ? 2 : 1)).toFixed(2);
        }
      }
    }

    function runFx(ctx, list) {
      for (const op of list) {
        if (ctx.v.done) return;
        const { v } = ctx;
        if (op.if) { runFx(ctx, has(v, op.if) ? (op.then || []) : (op.else || [])); continue; }
        if (op.hit) {
          if (op.pct) {
            const m = currentMap(), cap = op.hit === "dark" ? m.normal_f : m.normal_h;
            const n = Math.ceil(cap * op.pct * multScale(ctx.sc));
            hit(Object.assign({}, ctx, { sc: 1 }), op.hit, n);
          } else hit(ctx, op.hit, op.n);
          continue;
        }
        if (op.base_x) { v.base = Math.round(v.base * (op.base_x + 0.25 * (ctx.sc - 1))); credit(ctx); }
        if (op.base) { v.base += Math.round(op.base * ctx.sc); credit(ctx); }
        if (op.mult) { v.mult += op.mult * multScale(ctx.sc); credit(ctx); }
        if (op.pierce) for (const p of op.pierce) if (!v.pierce.includes(p)) v.pierce.push(p);
        if (op.bonus && ctx.card) {
          const b = ctx.card.bonus || 0;
          if (op.bonus === "base") v.base += Math.round(b);
          else if (op.bonus === "mult") v.mult += b;
          else if (op.bonus === "fear") fear(v, b);
        }
        if (op.fear_per_burn) { fear(v, v.st.burn * op.fear_per_burn * ctx.sc); credit(ctx); react(ctx, "dark"); }
        if (op.double_poison) { const add = Math.min(Math.round(op.double_poison * ctx.sc), v.st.poison); v.st.poison += add; credit(ctx); }
        if (op.detonate === "burn" && v.st.burn > 0) {
          const b = v.st.burn; v.st.burn = 0;
          harm(v, b * op.harm_per * ctx.sc, "fire"); v.mult += b * op.mult_per; credit(ctx);
          if (!ctx.dry) pushFx({ type: "react", fi: ctx.fi, vid: v.id, rid: "ignite", base: 0, mult: +(b * op.mult_per).toFixed(2) });
        }
        if (op.terrain_again) terrainFx(ctx.v, ctx.fl, ctx.fi, ctx.dry);
        if (op.traps_again) trapsFx(ctx.v, ctx.fl, ctx.fi, ctx.dry, true);
      }
    }

    function terrainFx(v, fl, fi, dry) {
      const t = TERRAINS[fl.terrain];
      const ctx = { v, fl, fi, sc: fl.terrainLv, dry, src: { kind: "terrain" } };
      if (t.base) v.base += t.base * fl.terrainLv;
      hit(ctx, t.tag, t.n);
    }
    function trapsFx(v, fl, fi, dry, again) {
      let skipped = false, first = null;
      fl.slots.forEach((uid, si) => {
        const c = uid && findTrap(uid);
        if (!c || v.done) return;
        if (!again && !skipped && resisted(v, "wary")) { skipped = true; if (!dry) pushFx({ type: "skip", fi, si, vid: v.id }); return; }
        const ctx = { v, fl, fi, card: c, sc: lvScale(c.lv), dry, src: { kind: "trap", si } };
        runFx(ctx, TRAPS[c.id].fx);
        if (!first) first = { c, si };
      });
      const boss = fl.boss && BOSSES[fl.boss.id];
      if (!again && boss && boss.mod === "first_twice" && first && !v.done) {
        const ctx = { v, fl, fi, card: first.c, sc: lvScale(first.c.lv), dry, src: { kind: "trap", si: first.si } };
        runFx(ctx, TRAPS[first.c.id].fx);
        v.mult += boss.m + boss.m_lv * (fl.boss.lv - 1);
      }
    }
    function spellFx(v, fl, fi, dry, spellSlot) {
      const sp = spellSlot || fl.spell;
      if (!sp || sp.left <= 0 || v.done) return false;
      const def = SPELLS[sp.id];
      const card = findSpell(sp.uid);
      const ctx = { v, fl, fi, card, sc: lvScale(sp.lv), dry, src: { kind: "spell" } };
      runFx(ctx, def.fx);
      if (!dry) pushFx({ type: "spell_hit", fi, vid: v.id, id: sp.id });
      sp.left--;
      if (!dry && sp.left <= 0 && fl.spell === sp) { fl.spell = null; pushFx({ type: "spell_out", fi }); }
      return true;
    }

    function evalFloor(v, fi, dry, spellOverride) {
      const fl = S.floors[fi];
      if (!fl || v.done) return;
      v.pierce = []; v.rx = {};
      const hurtBefore = v.st.hurt;
      if (fi > 0) react({ v, fl, fi, sc: 1, dry, src: { kind: "enter" } }, "enter");
      const sp = (spellOverride && spellOverride[fi]) || fl.spell;
      if (sp && sp.left > 0) for (const op of SPELLS[sp.id].fx) if (op.pierce) for (const p of op.pierce) if (!v.pierce.includes(p)) v.pierce.push(p);
      terrainFx(v, fl, fi, dry);
      trapsFx(v, fl, fi, dry, false);
      spellFx(v, fl, fi, dry, spellOverride && spellOverride[fi]);
      if (!fl.boss && !v.done) {
        const a = B.lord_aura_base + B.lord_aura_step * S.lordAura;
        harm(v, a, null); fear(v, a);
      }
      if (v.st.poison > 0 && !v.done) {
        harm(v, v.st.poison, "poison");
        if (!TERRAINS[fl.terrain].keep_poison) v.st.poison = Math.max(0, v.st.poison - 1);
      }
      if (resisted(v, "purify")) {
        if (v.st.burn > 0) v.st.burn--; else if (v.st.poison > 0) v.st.poison--; else v.st.laden = false;
      }
      v.floors = (v.floors || 0) + 1;
      if (v.reacted > 0 || v.st.hurt) v.trig = (v.trig || 0) + 1;
      if (v.st.hurt || hurtBefore) v.st.hurtPrev = true;
      if (v.h >= v.hMax || v.f >= v.fMax) settle(v, fl, fi, dry);
    }

    function settle(v, fl, fi, dry) {
      if (v.done) return 0;
      const dead = v.h >= v.hMax, fled = v.f >= v.fMax;
      let fin = 1, end = "escaped";
      if (dead && fled) {
        end = "dual"; fin = B.finish_dual_mult;
        if (!v.rx.despair) { v.rx.despair = 1; fireRx({ v, fl, fi, sc: 1, dry, src: { kind: "finish" } }, REACTIONS.despair); }
      } else if (dead) { end = "dead"; fin = B.finish_dead_mult; }
      else if (fled) { end = "fled"; fin = B.finish_fled_mult; }
      const cross = Math.pow(crossBase(), Math.max(0, (v.trig || 1) - 1));
      const gained = Math.max(1, Math.round((v.bounty + v.base) * (1 + v.mult) * cross * fin));
      v.done = true; v.end = end; v.gained = gained;
      if (dry) return gained;
      S.magic += gained; S.totalMagic += gained; S.walks++;
      S.recent.push({ t: S.time, m: gained });
      if (S.totalMagic > meta.bestMagic) meta.bestMagic = Math.round(S.totalMagic);
      const share = v.creditUids && v.creditUids.length ? gained / v.creditUids.length : 0;
      for (const uid of v.creditUids || []) { const c = findTrap(uid) || findSpell(uid); if (c) c.earned = Math.round((c.earned || 0) + share); }
      if (end === "dead" || end === "dual") { S.kills++; grow(fl, "dead"); }
      if (end === "fled" || end === "dual") { S.flees++; grow(fl, "fled"); }
      if (end !== "escaped") S.mana = Math.min(manaMax(), S.mana + B.mana_per_end);
      pushFx({ type: "settle", fi, vid: v.id, end, gained, isRaid: v.isRaid, mult: +((1 + v.mult) * cross * fin).toFixed(1) });
      return gained;
    }

    // --- 玩家操作 ---
    function cast(handIdx, fi) {
      const uid = S.hand[handIdx];
      const card = findSpell(uid);
      const fl = S.floors[fi];
      if (!card || !fl) return { ok: false };
      const def = SPELLS[card.id];
      if (S.mana < def.cost) return { ok: false, err: "no_mana" };
      S.mana -= def.cost;
      S.hand.splice(handIdx, 1);
      S.disc.push(uid);
      card.casts++; S.casts++;
      const old = fl.spell;
      fl.spell = { uid, id: card.id, lv: card.lv, left: chargesOf(def), max: chargesOf(def) };
      pushFx({ type: "cast", fi, id: card.id, uid, replaced: old ? old.id : null });
      // 已经在本层、本层已结算过的人当场补打
      for (const v of S.visitors) {
        if (v.done || v.fi !== fi || !v.fired || !fl.spell) continue;
        v.pierce = [];
        spellFx(v, fl, fi, false);
        if (v.h >= v.hMax || v.f >= v.fMax) settle(v, fl, fi, false);
      }
      drawToFull();
      return { ok: true };
    }

    function install(uid, fi, si) {
      if (S.raid) return { ok: false, err: "raid_locked" };
      const c = findTrap(uid), fl = S.floors[fi];
      if (!c || !fl) return { ok: false };
      if (si == null || si < 0) si = fl.slots.indexOf(null);
      if (si < 0 || si >= fl.slots.length) return { ok: false, err: "slot_full" };
      const from = trapPlace(uid);
      const occupant = fl.slots[si];
      if (from) S.floors[from.fi].slots[from.si] = occupant || null;
      fl.slots[si] = uid;
      pushFx({ type: "install", fi, si, uid, swap: occupant || null });
      return { ok: true, swapped: occupant || null };
    }
    function uninstall(uid) {
      if (S.raid) return { ok: false, err: "raid_locked" };
      const p = trapPlace(uid);
      if (!p) return { ok: false };
      S.floors[p.fi].slots[p.si] = null;
      pushFx({ type: "uninstall", fi: p.fi, si: p.si, uid });
      return { ok: true };
    }

    function trapPackCost() { return Math.round(B.trap_pack_cost * Math.pow(B.trap_pack_mult, S.trapPacks)); }
    function spellPackCost() { return Math.round(B.spell_pack_cost * Math.pow(B.spell_pack_mult, S.spellPacks)); }
    function openPack(kind, packId) {
      if (S.offer) return { ok: false };
      const cost = kind === "spell" ? spellPackCost() : trapPackCost();
      if (S.magic < cost) return { ok: false };
      let pool;
      if (kind === "spell") pool = DATA.spells.filter(s => s.tier <= S.tier).map(s => s.id);
      else {
        const p = DATA.trap_packs.find(x => x.id === packId);
        if (!p || S.tier < p.unlock_tier) return { ok: false };
        pool = DATA.traps.filter(t => t.pack === packId).map(t => t.id);
      }
      S.magic -= cost;
      if (kind === "spell") S.spellPacks++; else S.trapPacks++;
      const picks = [];
      for (const id of shuffle(pool.slice())) {
        if (picks.length >= 3) break;
        const owned = (kind === "spell" ? S.spells : S.traps).filter(c => c.id === id).sort((a, b) => b.lv - a.lv)[0];
        const jump = tLv("cheap_clean") > 0 && rng() < 0.2 ? 2 : 1;
        picks.push({ id, ownedUid: owned ? owned.uid : null, nextLv: owned ? owned.lv + jump : 1, jump });
      }
      S.offer = { kind, pack: packId || "spell", picks };
      return { ok: true };
    }
    function pick(idx, replaceUid) {
      const o = S.offer;
      if (!o) return { ok: false };
      if (idx < 0) { S.offer = null; return { ok: true, skipped: true }; }
      const p = o.picks[idx];
      if (!p) return { ok: false };
      if (p.ownedUid) {
        const c = o.kind === "spell" ? findSpell(p.ownedUid) : findTrap(p.ownedUid);
        c.lv += p.jump;
        S.offer = null;
        pushFx({ type: "levelup", kind: o.kind, uid: c.uid, lv: c.lv, place: o.kind === "trap" ? trapPlace(c.uid) : null });
        return { ok: true, upgraded: true, card: c };
      }
      if (o.kind === "spell") {
        if (S.spells.length >= B.spell_deck_cap) {
          if (!replaceUid) return { ok: false, needReplace: true };
          removeSpellInternal(replaceUid);
        }
        const c = makeSpell(p.id);
        S.spells.push(c); S.disc.push(c.uid);
        S.offer = null; drawToFull();
        pushFx({ type: "newcard", kind: "spell", uid: c.uid });
        return { ok: true, added: true, card: c };
      }
      const c = makeTrap(p.id, 1 + tLv("starter_lv") * 0);
      S.traps.push(c);
      S.offer = null;
      pushFx({ type: "newcard", kind: "trap", uid: c.uid });
      return { ok: true, added: true, card: c };
    }
    function removeSpellInternal(uid) {
      S.spells = S.spells.filter(c => c.uid !== uid);
      for (const k of ["draw", "hand", "disc"]) S[k] = S[k].filter(u => u !== uid);
      drawToFull();
    }
    function removeCost() { return Math.round(B.remove_base_cost * Math.pow(B.remove_cost_mult, S.removes) * (tLv("cheap_clean") > 0 ? 0.5 : 1)); }
    function removeSpell(uid) {
      if (S.spells.length <= B.spell_deck_min) return { ok: false, err: "deck_min" };
      const cost = removeCost();
      if (S.magic < cost || !findSpell(uid)) return { ok: false };
      S.magic -= cost; S.removes++;
      removeSpellInternal(uid);
      return { ok: true };
    }

    function slotCost() { return Math.round(B.slot_base_cost * Math.pow(B.slot_cost_mult, S.slotsBought)); }
    function buySlot(fi) {
      const fl = S.floors[fi], cost = slotCost();
      if (!fl || fl.slots.length >= slotCap() || S.magic < cost) return { ok: false };
      S.magic -= cost; S.slotsBought++; fl.slots.push(null);
      pushFx({ type: "slot", fi });
      return { ok: true };
    }
    function terrainCost(fi) {
      const fl = S.floors[fi];
      if (!fl || fl.terrainLv >= B.terrain_max_lv) return null;
      return Math.round(B.terrain_base_cost * Math.pow(B.terrain_depth_mult, fi) * Math.pow(B.terrain_lv_mult, fl.terrainLv - 1));
    }
    function bossCost(fi) {
      const fl = S.floors[fi];
      if (!fl || !fl.boss || fl.boss.lv >= B.boss_max_lv) return null;
      return Math.round(B.boss_base_cost * Math.pow(B.boss_depth_mult, fi) * Math.pow(B.boss_lv_mult, fl.boss.lv - 1));
    }
    function upgradeTerrain(fi) { const c = terrainCost(fi); if (c === null || S.magic < c) return { ok: false }; S.magic -= c; S.floors[fi].terrainLv++; pushFx({ type: "floor_up", fi }); return { ok: true }; }
    function upgradeBoss(fi) { const c = bossCost(fi); if (c === null || S.magic < c) return { ok: false }; S.magic -= c; S.floors[fi].boss.lv++; pushFx({ type: "floor_up", fi }); return { ok: true }; }
    const lordCost = {
      aura: () => S.lordAura >= B.lord_aura_max ? null : Math.round(B.lord_aura_cost * Math.pow(B.lord_aura_mult, S.lordAura)),
      mana: () => S.lordMana >= B.lord_mana_max ? null : Math.round(B.lord_mana_cost * Math.pow(B.lord_mana_mult, S.lordMana)),
      hand: () => S.lordHand >= 1 ? null : B.lord_hand_cost,
      lure: () => S.lordLure >= B.lord_lure_max ? null : Math.round(B.lord_lure_cost * Math.pow(B.lord_lure_mult, S.lordLure))
    };
    const spawnS = () => currentMap().spawn_s * Math.pow(B.lord_lure_step, S.lordLure);
    function trapUpCost(uid) { const c = findTrap(uid); return c ? Math.round(B.trap_up_cost * Math.pow(B.trap_up_mult, c.lv - 1)) : null; }
    function upgradeTrap(uid) {
      const c = findTrap(uid), cost = trapUpCost(uid);
      if (!c || S.magic < cost) return { ok: false };
      S.magic -= cost; c.lv++;
      pushFx({ type: "levelup", kind: "trap", uid, lv: c.lv, place: trapPlace(uid) });
      return { ok: true };
    }
    function buyLord(k) {
      const c = lordCost[k] && lordCost[k]();
      if (c == null || S.magic < c) return { ok: false };
      S.magic -= c;
      if (k === "aura") S.lordAura++;
      if (k === "mana") { S.lordMana++; S.mana = Math.min(manaMax(), S.mana + 1); }
      if (k === "hand") { S.lordHand++; drawToFull(); }
      if (k === "lure") S.lordLure++;
      return { ok: true };
    }

    // --- 讨伐 ---
    function cloneVisitorRun(spec, map) { return makeVisitor(spec.kind, spec.h, spec.f, spec.traits, true, map.bounty); }
    function simulateRaid(withHand) {
      const map = currentMap();
      // 法阵次数按顺序消耗：复制一份
      const spells = S.floors.map(fl => fl.spell ? { ...fl.spell } : null);
      if (withHand) {
        let mana = manaMax();
        const order = S.hand.map(u => findSpell(u)).filter(Boolean);
        for (const c of order) {
          const def = SPELLS[c.id];
          if (def.cost > mana) continue;
          const fi = spells.findIndex(s => !s);
          const target = fi >= 0 ? fi : 0;
          spells[target] = { uid: c.uid, id: c.id, lv: c.lv, left: chargesOf(def), max: chargesOf(def) };
          mana -= def.cost;
        }
      }
      const members = [];
      const savedVid = vidSeq;
      for (const spec of map.raid) {
        const v = cloneVisitorRun(spec, map);
        for (let fi = 0; fi < S.floors.length && !v.done; fi++) evalFloor(v, fi, true, spells);
        if (!v.done) settle(v, S.floors[S.floors.length - 1], S.floors.length - 1, true);
        members.push({ kind: spec.kind, traits: spec.traits, h: v.h, hMax: v.hMax, f: v.f, fMax: v.fMax, ok: v.end !== "escaped" });
      }
      vidSeq = savedVid;
      return { stopped: members.filter(m => m.ok).length, total: members.length, members };
    }
    function estimateRaid() {
      const a = simulateRaid(false), b = simulateRaid(true);
      const map = currentMap();
      return { tier: map.tier, mapId: map.id, base: a, hand: b, ok: a.stopped === a.total };
    }
    function startRaid() {
      if (S.raid || S.bossOffer || S.offer) return { ok: false };
      const map = currentMap();
      S.mana = manaMax();
      S.lastRaid = null;
      S.raid = { tier: map.tier, queue: map.raid.map(x => ({ ...x })), total: map.raid.length, stopped: 0, escaped: [], timer: 0.3, members: [] };
      pushFx({ type: "raid_start", tier: map.tier });
      return { ok: true };
    }
    function finishRaid(won) {
      const r = S.raid; S.raid = null;
      const map = currentMap();
      if (won) {
        const bounty = map.bounty * B.raid_bounty_mult;
        S.magic += bounty; S.totalMagic += bounty; S.raidClears++;
        if (S.tier < DATA.maps.length) {
          S.tier++;
          if (S.tier > meta.bestTier) meta.bestTier = S.tier;
          const bosses = shuffle(DATA.bosses.map(b => b.id)).slice(0, tLv("boss_pact") > 0 ? 4 : 3);
          S.bossOffer = { prev: S.floors.length, depth: S.floors.length + 1, bosses, terrains: openTerrains() };
          pushFx({ type: "raid_win", tier: r.tier, bounty });
        } else { S.done = true; pushFx({ type: "raid_done", tier: r.tier, bounty }); }
        S.queue = []; fillQueue();
      } else {
        S.lastRaid = { tier: r.tier, escaped: r.escaped };
        pushFx({ type: "raid_fail", escaped: r.escaped });
      }
      S.spawnTimer = 1.0;
    }
    function pickBoss(bossId, terrainId) {
      const o = S.bossOffer;
      if (!o || !BOSSES[bossId]) return { ok: false };
      const tId = o.terrains.includes(terrainId) ? terrainId : o.terrains[0];
      S.floors[S.floors.length - 1].boss = { id: bossId, lv: tLv("boss_pact") > 0 ? 2 : 1 };
      S.floors.push(makeFloor(S.floors.length + 1, tId, B.new_floor_slots));
      S.bossOffer = null;
      pushFx({ type: "dig", fi: S.floors.length - 1 });
      return { ok: true };
    }

    // --- 局外 ---
    function talentCost(id) {
      const d = TALENTS[id]; const lv = tLv(id);
      if (!d || lv >= d.max) return null;
      return Math.round(d.cost * Math.pow(d.cost_mult || 1, lv));
    }
    function buyTalent(id) {
      const d = TALENTS[id], c = talentCost(id);
      if (c === null || (d.req && tLv(d.req) <= 0) || meta.infamy < c) return { ok: false };
      meta.infamy -= c; meta.talents[id] = tLv(id) + 1;
      return { ok: true };
    }
    function calcInfamy() {
      return Math.floor(Math.pow(S.totalMagic / B.infamy_div, B.infamy_exp) * (1 + B.infamy_clear_bonus * S.raidClears));
    }
    function rebirth(t) { const g = calcInfamy(); meta.infamy += g; meta.runs++; startNewRun(t); return { ok: true, gained: g }; }
    function toggleAutoCast() { meta.autoCastOn = !meta.autoCastOn; return meta.autoCastOn; }

    // --- 时钟 ---
    function step(dt) {
      if (!S || S.offer || S.bossOffer) return;
      S.time += dt;
      while (S.recent.length && S.time - S.recent[0].t > 10) S.recent.shift();
      S.manaTimer -= dt;
      if (S.manaTimer <= 0) { S.manaTimer += B.mana_regen_s; if (S.mana < manaMax()) { S.mana++; pushFx({ type: "mana" }); } }
      if (tLv("auto_cast") > 0 && meta.autoCastOn) {
        S.autoTimer -= dt;
        if (S.autoTimer <= 0) {
          S.autoTimer = B.auto_cast_s;
          const fi = S.floors.findIndex(f => !f.spell);
          if (fi >= 0) {
            const hi = S.hand.findIndex(u => SPELLS[findSpell(u).id].cost <= S.mana);
            if (hi >= 0) cast(hi, fi);
          }
        }
      }
      const map = currentMap();
      if (S.raid) {
        if (S.raid.queue.length) {
          S.raid.timer -= dt;
          if (S.raid.timer <= 0) {
            S.raid.timer = B.raid_spawn_s;
            const spec = S.raid.queue.shift();
            const v = makeVisitor(spec.kind, spec.h, spec.f, spec.traits, true, map.bounty);
            S.raid.members.push(v.id);
            S.visitors.push(v);
            pushFx({ type: "enter", vid: v.id, kind: v.kind, raid: true });
          }
        }
      } else {
        S.spawnTimer -= dt;
        if (S.spawnTimer <= 0) {
          S.spawnTimer = spawnS();
          fillQueue();
          const kind = S.queue.shift();
          fillQueue();
          const v = makeVisitor(kind, map.normal_h, map.normal_f, [], false, map.bounty);
          S.visitors.push(v);
          pushFx({ type: "enter", vid: v.id, kind });
        }
      }
      const speed = 1 / B.walk_s;
      for (const v of S.visitors) {
        if (v.done) continue;
        v.progress += dt * speed;
        if (!v.fired && v.progress >= 0.42) { v.fired = true; evalFloor(v, v.fi, false); }
        if (!v.done && v.progress >= 1) {
          if (v.fi + 1 < S.floors.length) { v.fi++; v.progress = 0; v.fired = false; }
          else settle(v, S.floors[v.fi], v.fi, false);
        }
      }
      if (S.raid) {
        for (const v of S.visitors) {
          if (v.isRaid && v.done && !v.counted) {
            v.counted = true;
            if (v.end === "escaped") S.raid.escaped.push({ kind: v.kind, h: v.h, hMax: v.hMax, f: v.f, fMax: v.fMax, traits: v.traits });
            else S.raid.stopped++;
          }
        }
        if (!S.raid.queue.length && !S.visitors.some(v => v.isRaid && !v.done)) finishRaid(S.raid.escaped.length === 0);
      }
      S.visitors = S.visitors.filter(v => !v.done);
    }
    function magicPerSec() {
      if (!S.recent.length) return 0;
      return S.recent.reduce((a, x) => a + x.m, 0) / Math.max(2.5, Math.min(10, S.time));
    }

    function exportSave() { return JSON.stringify({ meta, S, uidSeq, vidSeq }); }
    function loadSave(raw) {
      try {
        const d = typeof raw === "string" ? JSON.parse(raw) : raw;
        if (!d || !d.S || d.S.version !== DATA.version) return false;
        meta = Object.assign(freshMeta(), d.meta || {});
        S = d.S; uidSeq = d.uidSeq || 1000; vidSeq = d.vidSeq || 1000;
        rng = mulberry32((S.seed + Math.floor(S.time * 1000)) >>> 0);
        return true;
      } catch (e) { return false; }
    }

    if (savedState && savedState.meta) meta = Object.assign(freshMeta(), savedState.meta);
    if (!(savedState && loadSave(savedState))) startNewRun(null, opts && opts.seed);

    return {
      DATA, TRAPS, SPELLS, TERRAINS, BOSSES, REACTIONS, TALENTS,
      get state() { return S; }, get meta() { return meta; },
      lvScale, slotCap, handSize, manaMax, chargesOf, crossBase, currentMap, findTrap, findSpell, trapPlace,
      trapPackCost, spellPackCost, trapUpCost, upgradeTrap, spawnS, removeCost, slotCost, terrainCost, bossCost, lordCost, talentCost, calcInfamy,
      magicPerSec, estimateRaid, openTerrains,
      step, drainFx, cast, install, uninstall, openPack, pick, removeSpell, buySlot,
      upgradeTerrain, upgradeBoss, buyLord, startRaid, pickBoss, buyTalent, rebirth, toggleAutoCast,
      exportSave, loadSave, startNewRun
    };
  }

  return { createGame };
});
