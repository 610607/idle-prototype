// Deep Lord: Multi-floor active-incremental dungeon core engine (pure JS, zero DOM).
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

  function createGame(DATA, savedState) {
    const B = DATA.balance;
    const byId = list => Object.fromEntries(list.map(x => [x.id, x]));
    const CARDS = byId(DATA.cards);
    const TERRAINS = byId(DATA.terrains);
    const BOSSES = byId(DATA.bosses);
    const REACTIONS = byId(DATA.reactions);
    const TALENTS = byId(DATA.lord_tree);

    let uidSeq = 1;
    let vidSeq = 1;

    function lvScale(lv) {
      const arr = B.lv_scale;
      if (lv <= 1) return arr[0];
      if (lv <= arr.length) return arr[lv - 1];
      return arr[arr.length - 1] * Math.pow(1.28, lv - arr.length);
    }

    function freshMeta() {
      return {
        infamy: 0,
        runs: 1,
        talents: {},
        seenReactions: [],
        bestMagic: 0,
        bestTier: 1,
        autoCastOn: true
      };
    }

    let meta = savedState?.meta ? Object.assign(freshMeta(), savedState.meta) : freshMeta();
    let rng = mulberry32((savedState?.seed || 20261210) >>> 0);
    let S = null;
    let fxQueue = [];

    function tLv(id) { return meta.talents[id] || 0; }
    function permCapPerFloor() { return 1 + (tLv("dual_slot") > 0 ? 1 : 0); }
    function handSize() { return B.hand_base_size + (tLv("hand_size") > 0 ? 1 : 0); }
    function energyMax() { return B.base_energy_max + (S ? S.lordEnergyLv : 0); }
    function activeCharges() { return B.active_charges + (tLv("frenzy_hand") > 0 ? 1 : 0); }
    function handBurstMult() { return 1 + 0.28 * tLv("frenzy_hand"); }
    function crossFloorBase() { return B.cross_floor_mult + B.cross_floor_step * tLv("cross_mult"); }

    function makeCard(id, lv) {
      return { uid: uidSeq++, id, lv: lv || 1, bonus: 0, earned: 0, triggers: 0 };
    }

    function makeFloor(depth, terrainId, bossId, bossLv) {
      return {
        depth,
        terrain: terrainId,
        terrainLv: 1,
        boss: bossId ? { id: bossId, lv: bossLv || 1 } : null,
        permSlots: [],
        activeBuf: []
      };
    }

    function startNewRun(startTerrain) {
      const seed = (Date.now() ^ (meta.runs * 2654435761)) >>> 0;
      rng = mulberry32(seed);
      uidSeq = 1;
      vidSeq = 1;
      const openTerrains = DATA.terrains.filter(t => t.open || tLv("unlock_terrains") > 0).map(t => t.id);
      const t0 = openTerrains.includes(startTerrain) ? startTerrain : "crypt";
      const startSlot = tLv("start_slot") > 0 ? 1 : 0;
      const startLvBonus = tLv("starter_lv");

      const deck = DATA.starter_deck.map((cid, idx) => makeCard(cid, 1 + (idx < startLvBonus * 2 ? 1 : 0)));
      const floor0 = makeFloor(1, t0, null, 0);
      if (startSlot > 0) floor0.permSlots.push(null);

      S = {
        version: DATA.version,
        seed,
        time: 0,
        magic: B.start_magic * (tLv("start_slot") > 0 ? 2 : 1),
        totalMagic: 0,
        tier: 1,
        raidClears: 0,
        completedMidgame: false,
        floors: [floor0],
        deck,
        drawPile: [],
        hand: [],
        discardPile: [],
        energy: B.base_energy_max,
        spawnTimer: 0.6,
        autoCastTimer: 4.0,
        visitors: [],
        raid: null,
        lastRaidReport: null,
        offer: null,
        bossOffer: null,
        packBuys: 0,
        removes: 0,
        lordSlotsBought: 0,
        lordAuraLv: 0,
        lordEnergyLv: 0,
        recentIncome: [],
        totalKills: 0,
        totalFlees: 0,
        totalWalks: 0
      };
      // Build initial draw pile from all unsocketed cards
      rebuildDrawAndFillHand();
      fxQueue = [];
      return S;
    }

    function socketedUids() {
      const set = new Set();
      for (const fl of S.floors) for (const c of fl.permSlots) if (c) set.add(c.uid);
      return set;
    }

    function findCard(uid) { return S.deck.find(c => c.uid === uid) || null; }

    function shuffle(arr) {
      for (let i = arr.length - 1; i > 0; i--) {
        const j = Math.floor(rng() * (i + 1));
        [arr[i], arr[j]] = [arr[j], arr[i]];
      }
      return arr;
    }

    function rebuildDrawAndFillHand() {
      const sock = socketedUids();
      const inHand = new Set(S.hand.filter(u => !sock.has(u) && findCard(u)));
      S.hand = [...inHand];
      const inDisc = new Set(S.discardPile.filter(u => !sock.has(u) && !inHand.has(u) && findCard(u)));
      S.discardPile = [...inDisc];
      const inDraw = new Set(S.drawPile.filter(u => !sock.has(u) && !inHand.has(u) && !inDisc.has(u) && findCard(u)));
      S.drawPile = [...inDraw];
      // Add any free card missing from all piles
      for (const c of S.deck) {
        if (!sock.has(c.uid) && !inHand.has(c.uid) && !inDisc.has(c.uid) && !inDraw.has(c.uid)) {
          S.drawPile.push(c.uid);
        }
      }
      shuffle(S.drawPile);
      drawToFull();
    }

    function drawOne() {
      const sock = socketedUids();
      S.drawPile = S.drawPile.filter(u => !sock.has(u) && findCard(u));
      if (!S.drawPile.length) {
        S.discardPile = S.discardPile.filter(u => !sock.has(u) && !S.hand.includes(u) && findCard(u));
        if (!S.discardPile.length) return false;
        S.drawPile = shuffle(S.discardPile.slice());
        S.discardPile = [];
      }
      const next = S.drawPile.pop();
      if (next !== undefined) S.hand.push(next);
      return true;
    }

    function drawToFull() {
      const cap = handSize();
      let guard = 12;
      while (S.hand.length < cap && guard-- > 0) {
        if (!drawOne()) break;
      }
    }

    // --- Costs ---
    function packCost() { return Math.round(B.pack_base_cost * Math.pow(B.pack_cost_mult, S.packBuys)); }
    function removeCost() {
      const raw = B.remove_base_cost * Math.pow(1.4, S.removes);
      return Math.round(tLv("cheap_clean") > 0 ? raw * 0.5 : raw);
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
    function totalPermSlots() { return S.floors.reduce((n, fl) => n + fl.permSlots.length, 0); }
    function maxPermSlots() { return S.floors.length * permCapPerFloor(); }
    function lordSlotCost() {
      if (totalPermSlots() >= maxPermSlots()) return null;
      return Math.round(B.lord_slot_base_cost * Math.pow(B.lord_slot_cost_mult, S.lordSlotsBought));
    }
    function lordAuraCost() {
      if (S.lordAuraLv >= B.lord_aura_max_lv) return null;
      return Math.round(B.lord_aura_base_cost * Math.pow(B.lord_aura_cost_mult, S.lordAuraLv));
    }
    function lordEnergyCost() {
      if (S.lordEnergyLv >= B.lord_energy_max_lv) return null;
      return Math.round(B.lord_energy_base_cost * Math.pow(B.lord_energy_cost_mult, S.lordEnergyLv));
    }
    function talentCost(id) {
      const def = TALENTS[id];
      const cur = tLv(id);
      if (!def || cur >= def.max) return null;
      return Math.round(def.cost * Math.pow(def.cost_mult || 1, cur));
    }
    function calcInfamy() {
      if (S.totalMagic < 100 && S.raidClears === 0) return 0;
      return Math.floor(Math.pow(Math.max(1, S.totalMagic) / B.infamy_div, B.infamy_exp) * (1 + B.infamy_clear_bonus * S.raidClears));
    }

    function currentMap() { return DATA.maps[Math.min(S.tier - 1, DATA.maps.length - 1)]; }

    function pushFx(ev) {
      fxQueue.push(Object.assign({ at: S.time }, ev));
      if (fxQueue.length > 160) fxQueue.shift();
    }
    function drainFx() { const out = fxQueue; fxQueue = []; return out; }

    function markReactionSeen(id) {
      if (!meta.seenReactions.includes(id)) meta.seenReactions.push(id);
    }

    // --- Visitor Creation & Floor Combat Resolution ---
    function makeVisitor(kind, h, f, traits, isRaid, bounty) {
      const brave = traits.includes("brave");
      return {
        id: vidSeq++,
        kind,
        isRaid: !!isRaid,
        traits: traits.slice(),
        bounty,
        hMax: h,
        fMax: brave ? Math.ceil(f * 1.5) : f,
        h: 0,
        f: 0,
        st: { hurt: false, laden: false, oil: false, burn: 0, poison: 0, dark: false, hurtPrevFloor: false },
        base: 0,
        mult: 0,
        floorsTriggered: 0,
        floorIdx: 0,
        progress: 0,
        floorFired: false,
        done: false,
        end: null,
        pierceThisFloor: []
      };
    }

    function applyHarm(v, amount, elem, fl, srcCard, dry) {
      if (amount <= 0) return 0;
      let val = amount;
      const boss = fl.boss ? BOSSES[fl.boss.id] : null;
      if (elem === "fire" && v.st.oil) { val *= 2; v.st.oil = false; }
      if (boss && boss.id === "manticore" && (elem === "blade" || elem === "poison")) {
        val *= (1 + 0.2 * fl.boss.lv);
      }
      const pierced = v.pierceThisFloor;
      if (elem === "fire" && v.traits.includes("res_fire") && !pierced.includes("res_fire")) val = Math.max(1, Math.floor(val * 0.5));
      if (elem === "blade" && v.traits.includes("res_blade") && !pierced.includes("res_blade")) val = Math.max(1, Math.floor(val * 0.5));
      if (elem === "poison" && v.traits.includes("res_poison") && !pierced.includes("res_poison")) {
        const ratio = (boss && boss.id === "manticore") ? 0.75 : 0.5;
        val = Math.max(1, Math.floor(val * ratio));
      }
      val = Math.max(1, Math.round(val));
      v.h = Math.min(v.hMax, v.h + val);
      v.st.hurt = true;
      if (srcCard && !dry) srcCard.triggers++;
      return val;
    }

    function applyFear(v, amount, fl, srcCard, dry) {
      if (amount <= 0) return 0;
      let val = amount;
      const boss = fl.boss ? BOSSES[fl.boss.id] : null;
      if (boss && boss.id === "shade") {
        val += fl.boss.lv;
        if (v.traits.includes("brave") && !v.pierceThisFloor.includes("brave")) {
          // Shade halves the brave penalty by boosting fear effectiveness
          val *= 1.25;
        }
      }
      val = Math.max(1, Math.round(val));
      v.f = Math.min(v.fMax, v.f + val);
      if (srcCard && !dry) srcCard.triggers++;
      return val;
    }

    function fireReaction(v, rid, fl, multScale, dry, extra) {
      const r = REACTIONS[rid];
      if (!r) return;
      if (!dry) markReactionSeen(rid);
      const boss = fl.boss ? BOSSES[fl.boss.id] : null;
      const baseAdd = (r.base || 0) * (extra?.baseScale || 1);
      const multAdd = (r.mult || 0) * multScale;
      v.base += baseAdd;
      v.mult += multAdd;
      if (r.harm) applyHarm(v, r.harm, r.tags[0], fl, null, dry);
      if (r.fear) applyFear(v, r.fear, fl, null, dry);
      if (r.burn) v.st.burn += r.burn;
      if (boss && boss.id === "shade" && (r.fear || rid === "scare" || rid === "dread_gold" || rid === "terror_break")) {
        v.mult += boss.fear_mult + boss.fear_mult_lv * (fl.boss.lv - 1);
      }
      if (boss && boss.id === "salamander" && (rid === "ignite" || rid === "plague_blast")) {
        v.mult += boss.fire_mult + boss.fire_mult_lv * (fl.boss.lv - 1);
      }
      if (!dry) {
        pushFx({
          type: "reaction",
          floorIdx: fl.depth - 1,
          vid: v.id,
          rid,
          color: r.color,
          base: Math.round(baseAdd),
          mult: +(multAdd.toFixed(1)),
          progress: v.progress
        });
      }
      // Track Ember permanent scaling when Ignite or Plague Blast triggers
      if (!dry && (rid === "ignite" || rid === "plague_blast")) {
        for (const c of fl.permSlots) {
          if (c && c.id === "ember") c.bonus += c.lv >= 3 ? 0.18 : 0.1;
        }
      }
    }

    function applyCardEffect(v, cardInst, fl, isHandCast, dry) {
      const def = CARDS[cardInst.id];
      if (!def) return;
      const sc = lvScale(cardInst.lv) * (isHandCast ? handBurstMult() : 1.0);
      const boss = fl.boss ? BOSSES[fl.boss.id] : null;
      const tDef = TERRAINS[fl.terrain];
      let reacted = false;

      if (def.pierce) {
        for (const p of def.pierce) if (!v.pierceThisFloor.includes(p)) v.pierceThisFloor.push(p);
      }
      if (cardInst.id === "spikes") {
        let h = def.harm * sc;
        if (cardInst.lv >= 3 && v.st.laden) h += 2 * sc;
        applyHarm(v, h, "blade", fl, cardInst, dry);
        v.base += Math.round(def.base * sc);
        fireReaction(v, "cut", fl, 1, dry);
        if (v.st.laden) fireReaction(v, "fumble", fl, 1, dry);
        if (boss && boss.id === "manticore") v.st.poison += boss.poison_add + (fl.boss.lv - 1);
        reacted = true;
      } else if (cardInst.id === "torch") {
        applyFear(v, def.fear * sc, fl, cardInst, dry);
        v.st.dark = true;
        if (v.st.hurt) { v.mult += def.mult * sc; fireReaction(v, "scare", fl, 1, dry); }
        if (v.st.laden) fireReaction(v, "dread_gold", fl, 1, dry);
        if (cardInst.lv >= 3 && isHandCast && !dry) S.energy = Math.min(energyMax(), S.energy + 1);
        reacted = true;
      } else if (cardInst.id === "chest") {
        const b = def.base * sc * (cardInst.lv >= 3 && v.st.laden ? 1.8 : 1);
        v.base += Math.round(b);
        v.st.laden = true;
        fireReaction(v, "lure", fl, 1, dry);
        reacted = true;
      } else if (cardInst.id === "skeleton") {
        const dmg = v.st.hurt ? def.harm * sc : Math.max(1, def.harm * sc * 0.5);
        applyHarm(v, dmg, "blade", fl, cardInst, dry);
        v.base += Math.round(def.base * sc);
        if (v.st.laden) fireReaction(v, "fumble", fl, 1, dry);
        if (boss && boss.id === "manticore") v.st.poison += boss.poison_add + (fl.boss.lv - 1);
        reacted = true;
      } else if (cardInst.id === "bat") {
        const mult = v.st.hurtPrevFloor || v.st.hurt ? def.mult * sc : 0.2;
        applyFear(v, def.fear * sc, fl, cardInst, dry);
        v.mult += mult;
        v.st.dark = true;
        if (v.st.hurtPrevFloor) fireReaction(v, "terror_break", fl, 1, dry);
        else if (v.st.hurt) fireReaction(v, "scare", fl, 1, dry);
        reacted = true;
      } else if (cardInst.id === "altar") {
        v.base += Math.round(def.base * sc + cardInst.bonus);
        v.st.laden = true;
        if (!dry) cardInst.triggers++;
        reacted = true;
      } else if (cardInst.id === "barrel") {
        v.st.oil = true;
        if (cardInst.lv >= 3) v.st.laden = true;
        v.base += Math.round(def.base * sc);
        fireReaction(v, "oil", fl, 1, dry);
        reacted = true;
      } else if (cardInst.id === "brazier") {
        const burnAdd = Math.round(def.burn * sc) + (tDef.tag === "fire" ? 1 : 0);
        if (v.st.oil) fireReaction(v, "ignite", fl, sc * 0.6, dry);
        v.st.burn += burnAdd;
        applyHarm(v, Math.max(1, Math.round(burnAdd * 0.8)), "fire", fl, cardInst, dry);
        v.base += Math.round((def.base + (cardInst.lv >= 3 ? 3 : 0)) * sc);
        if (v.st.poison > 0) triggerPlagueBlast(v, fl, sc, dry);
        reacted = true;
      } else if (cardInst.id === "wisp") {
        const b = Math.max(1, v.st.burn);
        applyFear(v, b * def.fear_per_burn * sc, fl, cardInst, dry);
        v.mult += def.mult * sc;
        if (cardInst.lv >= 3) v.st.burn += 1;
        reacted = true;
      } else if (cardInst.id === "detonate") {
        const b = v.st.burn;
        if (b > 0) {
          applyHarm(v, b * def.harm_per_burn * sc, "fire", fl, cardInst, dry);
          v.mult += b * def.mult_per_burn * (0.7 + 0.3 * sc);
          v.st.burn = (boss && boss.id === "salamander") ? Math.ceil(b * 0.5) : (cardInst.lv >= 3 ? 1 : 0);
          fireReaction(v, "ignite", fl, 1, dry);
        } else {
          applyHarm(v, Math.round(2 * sc), "fire", fl, cardInst, dry);
          v.st.burn += 1;
        }
        if (v.st.poison > 0) triggerPlagueBlast(v, fl, sc, dry);
        reacted = true;
      } else if (cardInst.id === "ember") {
        v.base += Math.round(def.base * sc);
        v.mult += cardInst.bonus;
        v.st.burn += 1;
        applyHarm(v, Math.max(1, Math.round(1.5 * sc)), "fire", fl, cardInst, dry);
        if (v.st.oil) fireReaction(v, "ignite", fl, 1, dry);
        if (v.st.poison > 0) triggerPlagueBlast(v, fl, sc, dry);
        reacted = true;
      } else if (cardInst.id === "firebrand") {
        const dmg = def.harm * sc * (cardInst.lv >= 3 && v.isRaid ? 2 : 1);
        applyHarm(v, dmg, "fire", fl, cardInst, dry);
        v.st.burn += 1;
        if (v.st.oil) fireReaction(v, "ignite", fl, 1, dry);
        if (v.st.poison > 0) triggerPlagueBlast(v, fl, sc, dry);
        reacted = true;
      } else if (cardInst.id === "shroom") {
        const p = Math.round(def.poison * sc);
        v.st.poison += p;
        v.base += Math.round(def.base * sc);
        fireReaction(v, "venom", fl, 1, dry);
        applyHarm(v, Math.max(1, Math.round(p * 0.8)), "poison", fl, cardInst, dry);
        reacted = true;
      } else if (cardInst.id === "web") {
        v.st.laden = true;
        v.base += Math.round(def.base * sc);
        if (cardInst.lv >= 3) v.mult += 0.3;
        applyTerrainEffect(v, fl, dry);
        reacted = true;
      } else if (cardInst.id === "slime") {
        const cap = Math.round(def.poison_cap * (cardInst.lv >= 3 ? 2 : 1) * (0.7 + 0.3 * sc));
        const add = Math.min(cap, Math.max(1, v.st.poison));
        v.st.poison += add;
        v.base += Math.round((def.base + (cardInst.lv >= 3 ? 4 : 0)) * sc);
        applyHarm(v, Math.max(1, Math.round(add * 0.7)), "poison", fl, cardInst, dry);
        reacted = true;
      } else if (cardInst.id === "coffin") {
        const bonus = v.f >= v.fMax * 0.5 ? def.fear * sc : def.fear * sc * 0.5;
        applyFear(v, bonus, fl, cardInst, dry);
        if (v.f >= v.fMax) v.mult += (cardInst.lv >= 3 ? 0.8 : 0.4);
        reacted = true;
      } else if (cardInst.id === "wraith") {
        applyFear(v, def.fear * sc + cardInst.bonus, fl, cardInst, dry);
        v.base += Math.round(cardInst.bonus * 2);
        v.st.dark = true;
        if (v.st.hurt) fireReaction(v, "scare", fl, 1, dry);
        reacted = true;
      } else if (cardInst.id === "break_will") {
        if (v.traits.includes("brave")) {
          // Temporarily reduce effective fear cap on this floor
          v.fMax = Math.max(1, Math.round(v.fMax / 1.5));
          v.traits = v.traits.filter(x => x !== "brave");
        }
        applyFear(v, def.fear * sc, fl, cardInst, dry);
        fireReaction(v, "terror_break", fl, 1, dry);
        if (cardInst.lv >= 3 && v.isRaid) v.mult += 0.8;
        reacted = true;
      }
      return reacted;
    }

    function triggerPlagueBlast(v, fl, sc, dry) {
      const p = v.st.poison;
      if (p <= 0) return;
      v.st.poison = 0;
      applyHarm(v, p * 2 * (0.7 + 0.3 * sc), "poison", fl, null, dry);
      v.mult += p * 0.4;
      fireReaction(v, "plague_blast", fl, 1, dry);
    }

    function applyTerrainEffect(v, fl, dry) {
      const t = TERRAINS[fl.terrain];
      if (!t) return;
      const lv = fl.terrainLv;
      v.base += t.base * lv;
      if (t.id === "crypt") {
        v.st.dark = true;
        applyFear(v, t.fear * lv, fl, null, dry);
        if (v.st.hurtPrevFloor) fireReaction(v, "terror_break", fl, 1, dry);
      } else if (t.id === "hall") {
        v.st.laden = true;
        v.base += Math.round(v.bounty * (t.bounty_pct * lv) / 100);
        fireReaction(v, "lure", fl, 1, dry);
      } else if (t.id === "lava") {
        const b = t.burn * lv;
        if (v.st.burn > 0) fireReaction(v, "spread_fire", fl, 1, dry);
        v.st.burn += b;
        applyHarm(v, b, "fire", fl, null, dry);
        if (v.st.poison > 0) triggerPlagueBlast(v, fl, 1, dry);
      } else if (t.id === "swamp") {
        v.st.poison += t.poison * lv;
        applyHarm(v, Math.max(1, Math.round(v.st.poison * 0.6 * (1 + 0.25 * (lv - 1)))), "poison", fl, null, dry);
        fireReaction(v, "venom", fl, 1, dry);
      }
    }

    function settleVisitor(v, fl, dry) {
      if (v.done) return 0;
      const dead = v.h >= v.hMax;
      const fled = v.f >= v.fMax;
      let finishMult = 1.0;
      let end = "escaped";
      if (dead && fled) {
        finishMult = B.finish_dual_mult;
        end = "dual";
        fireReaction(v, "despair", fl, 1, dry);
        if (!dry) S.energy = Math.min(energyMax(), S.energy + 1);
      } else if (dead) {
        finishMult = B.finish_dead_mult;
        end = "dead";
      } else if (fled) {
        finishMult = B.finish_fled_mult;
        end = "fled";
      }
      const crossMult = Math.pow(crossFloorBase(), Math.max(0, v.floorsTriggered - 1));
      const gained = Math.max(1, Math.round((v.bounty + v.base) * (1 + v.mult) * crossMult * finishMult));
      v.done = true;
      v.end = end;
      if (!dry) {
        S.magic += gained;
        S.totalMagic += gained;
        S.totalWalks++;
        if (end === "dead" || end === "dual") {
          S.totalKills++;
          // Scale any Altar in this floor or in deck
          for (const c of fl.permSlots) if (c && c.id === "altar") c.bonus += c.lv >= 3 ? 2 : 1;
        }
        if (end === "fled" || end === "dual") {
          S.totalFlees++;
          for (const c of fl.permSlots) if (c && c.id === "wraith") c.bonus += 0.5;
          for (const c of fl.permSlots) if (c && c.id === "wraith" && c.lv >= 3) S.energy = Math.min(energyMax(), S.energy + 1);
        }
        if (end !== "escaped") {
          S.energy = Math.min(energyMax(), S.energy + 1);
        }
        S.recentIncome.push({ t: S.time, m: gained });
        if (S.totalMagic > meta.bestMagic) meta.bestMagic = Math.round(S.totalMagic);
        pushFx({
          type: "settle",
          floorIdx: fl.depth - 1,
          vid: v.id,
          end,
          gained,
          mult: +((1 + v.mult) * crossMult * finishMult).toFixed(1),
          progress: v.progress,
          isRaid: v.isRaid
        });
      }
      return gained;
    }

    function evaluateFloorForVisitor(v, fi, dry) {
      const fl = S.floors[fi];
      if (!fl || v.done) return;
      v.pierceThisFloor = [];
      const wasHurtBefore = v.st.hurt;

      // Cross-floor carry-over: Burning spreads on deeper floors
      if (fi > 0 && v.st.burn > 0) {
        v.st.burn += 1;
        applyHarm(v, v.st.burn, "fire", fl, null, dry);
        fireReaction(v, "spread_fire", fl, 1, dry);
      }

      // 1. Terrain
      applyTerrainEffect(v, fl, dry);

      // 2. Permanent slots (wary skips 1st perm slot once per floor)
      let skippedWary = false;
      const boss = fl.boss ? BOSSES[fl.boss.id] : null;
      let firstPermTriggered = null;
      for (const c of fl.permSlots) {
        if (!c || v.done) continue;
        if (v.traits.includes("wary") && !skippedWary && !v.pierceThisFloor.includes("wary")) {
          skippedWary = true;
          continue;
        }
        applyCardEffect(v, c, fl, false, dry);
        if (!firstPermTriggered) firstPermTriggered = c;
      }
      // Doppel repeats 1st perm slot
      if (boss && boss.id === "doppel" && firstPermTriggered && !v.done) {
        applyCardEffect(v, firstPermTriggered, fl, false, dry);
        if (v.st.laden) v.base = Math.round(v.base * (boss.base_mult + boss.base_mult_lv * (fl.boss.lv - 1)));
      }

      // 3. Queued active hand plays on this floor
      for (let i = fl.activeBuf.length - 1; i >= 0; i--) {
        const ap = fl.activeBuf[i];
        const card = findCard(ap.uid) || ap.snap;
        if (card && !v.done) {
          applyCardEffect(v, card, fl, true, dry);
          if (!dry) {
            ap.left--;
            if (ap.left <= 0) fl.activeBuf.splice(i, 1);
          }
        }
      }

      // 4. Bottom floor = Lord's Sanctuary aura
      if (!fl.boss) {
        const aura = 2 + S.lordAuraLv * 2;
        applyHarm(v, aura, "dark", fl, null, dry);
        applyFear(v, aura, fl, null, dry);
      }

      // 5. End-of-floor Poison tick & Priest Purify
      if (v.st.poison > 0 && !v.done) {
        applyHarm(v, v.st.poison, "poison", fl, null, dry);
        if (fl.terrain !== "swamp") v.st.poison = Math.max(0, v.st.poison - 1);
      }
      if (v.traits.includes("purify") && !v.pierceThisFloor.includes("purify")) {
        if (v.st.burn > 0) v.st.burn--;
        else if (v.st.poison > 0) v.st.poison--;
        else if (v.st.laden) v.st.laden = false;
      }

      v.floorsTriggered++;
      if (v.st.hurt || wasHurtBefore) v.st.hurtPrevFloor = true;

      if (v.h >= v.hMax || v.f >= v.fMax) {
        settleVisitor(v, fl, dry);
      }
    }

    // --- Actions ---
    function castCard(handIdx, floorIdx) {
      if (S.energy < 1) return { ok: false, err: "cast_no_energy" };
      const uid = S.hand[handIdx];
      const card = findCard(uid);
      const fl = S.floors[floorIdx];
      if (!card || !fl) return { ok: false };

      S.energy -= 1;
      S.hand.splice(handIdx, 1);
      S.discardPile.push(uid);
      drawToFull();

      let charges = activeCharges();
      // Immediate clicker gratification: hit up to 1 live visitor already on this floor right now!
      const liveHere = S.visitors.filter(v => !v.done && v.floorIdx === floorIdx);
      if (liveHere.length > 0) {
        const target = liveHere[0];
        applyCardEffect(target, card, fl, true, false);
        if (target.h >= target.hMax || target.f >= target.fMax) {
          settleVisitor(target, fl, false);
        }
        charges = Math.max(1, charges - 1);
      }
      const existing = fl.activeBuf.find(ap => ap.id === card.id);
      if (existing) {
        existing.left = Math.min(6, existing.left + charges);
        existing.snap = { id: card.id, lv: card.lv, bonus: card.bonus };
      } else {
        if (fl.activeBuf.length >= 4) fl.activeBuf.shift();
        fl.activeBuf.push({ uid: card.uid, id: card.id, left: charges, snap: { id: card.id, lv: card.lv, bonus: card.bonus } });
      }
      pushFx({ type: "cast", floorIdx, cardId: card.id, lv: card.lv });
      return { ok: true };
    }

    function socketCard(cardUid, floorIdx, slotIdx) {
      if (S.raid) return { ok: false, err: "raid_locked_slot" };
      const fl = S.floors[floorIdx];
      const card = findCard(cardUid);
      if (!fl || !card) return { ok: false };
      let idx = slotIdx;
      if (idx === undefined || idx === null) idx = fl.permSlots.findIndex(x => x === null);
      if (idx < 0 || idx >= fl.permSlots.length) return { ok: false };
      // If card is already socketed elsewhere, remove from old slot
      for (const f of S.floors) {
        for (let i = 0; i < f.permSlots.length; i++) {
          if (f.permSlots[i]?.uid === cardUid) f.permSlots[i] = null;
        }
      }
      fl.permSlots[idx] = card;
      // Remove from active cycling piles (thins the deck!)
      S.hand = S.hand.filter(u => u !== cardUid);
      S.drawPile = S.drawPile.filter(u => u !== cardUid);
      S.discardPile = S.discardPile.filter(u => u !== cardUid);
      drawToFull();
      return { ok: true, card, depth: fl.depth };
    }

    function unsocketCard(floorIdx, slotIdx) {
      if (S.raid) return { ok: false, err: "raid_locked_slot" };
      const fl = S.floors[floorIdx];
      if (!fl || !fl.permSlots[slotIdx]) return { ok: false };
      const card = fl.permSlots[slotIdx];
      fl.permSlots[slotIdx] = null;
      S.discardPile.push(card.uid);
      drawToFull();
      return { ok: true, card };
    }

    function openPack() {
      const cost = packCost();
      if (S.magic < cost || S.offer) return { ok: false };
      S.magic -= cost;
      S.packBuys++;
      // Pool from unlocked packs
      const poolIds = [];
      for (const p of DATA.packs) {
        if (S.tier >= p.unlock_tier) poolIds.push(...p.cards);
      }
      const picks = [];
      const shuffled = shuffle(poolIds.slice());
      for (const cid of shuffled) {
        if (picks.length >= 3) break;
        const owned = S.deck.find(c => c.id === cid);
        const jump = tLv("cheap_clean") > 0 && rng() < 0.2 ? 2 : 1;
        picks.push({
          id: cid,
          ownedUid: owned ? owned.uid : null,
          nextLv: owned ? owned.lv + jump : 1,
          jump
        });
      }
      S.offer = picks;
      return { ok: true, offer: picks };
    }

    function pickPack(idx, replaceUid) {
      if (!S.offer) return { ok: false };
      if (idx === -1) { S.offer = null; return { ok: true, skipped: true }; }
      const p = S.offer[idx];
      if (!p) return { ok: false };
      if (p.ownedUid) {
        // Duplicate auto-upgrades existing card — zero deck bloat!
        const c = findCard(p.ownedUid);
        if (c) c.lv += p.jump;
        S.offer = null;
        return { ok: true, upgraded: true, card: c };
      }
      if (S.deck.length >= B.deck_soft_cap) {
        if (!replaceUid) return { ok: false, needReplace: true };
        removeCardInternal(replaceUid);
      }
      const nc = makeCard(p.id, 1);
      S.deck.push(nc);
      S.discardPile.push(nc.uid);
      drawToFull();
      S.offer = null;
      return { ok: true, added: true, card: nc };
    }

    function removeCardInternal(uid) {
      for (const fl of S.floors) {
        for (let i = 0; i < fl.permSlots.length; i++) if (fl.permSlots[i]?.uid === uid) fl.permSlots[i] = null;
      }
      S.deck = S.deck.filter(c => c.uid !== uid);
      S.hand = S.hand.filter(u => u !== uid);
      S.drawPile = S.drawPile.filter(u => u !== uid);
      S.discardPile = S.discardPile.filter(u => u !== uid);
      drawToFull();
    }

    function removeCard(uid) {
      if (S.deck.length <= 4) return { ok: false };
      const cost = removeCost();
      if (S.magic < cost) return { ok: false };
      const c = findCard(uid);
      if (!c) return { ok: false };
      S.magic -= cost;
      S.removes++;
      removeCardInternal(uid);
      return { ok: true, card: c };
    }

    function upgradeTerrain(fi) {
      const cost = terrainCost(fi);
      if (cost === null || S.magic < cost) return { ok: false };
      S.magic -= cost;
      S.floors[fi].terrainLv++;
      return { ok: true };
    }

    function upgradeBoss(fi) {
      const cost = bossCost(fi);
      if (cost === null || S.magic < cost) return { ok: false };
      S.magic -= cost;
      S.floors[fi].boss.lv++;
      return { ok: true };
    }

    function buyLordSlot() {
      const cost = lordSlotCost();
      if (cost === null || S.magic < cost) return { ok: false };
      // Add slot to the shallowest floor that still has room below permCapPerFloor()
      const cap = permCapPerFloor();
      const target = S.floors.find(fl => fl.permSlots.length < cap);
      if (!target) return { ok: false };
      S.magic -= cost;
      S.lordSlotsBought++;
      target.permSlots.push(null);
      return { ok: true, depth: target.depth };
    }

    function buyLordAura() {
      const cost = lordAuraCost();
      if (cost === null || S.magic < cost) return { ok: false };
      S.magic -= cost;
      S.lordAuraLv++;
      return { ok: true };
    }

    function buyLordEnergy() {
      const cost = lordEnergyCost();
      if (cost === null || S.magic < cost) return { ok: false };
      S.magic -= cost;
      S.lordEnergyLv++;
      S.energy = Math.min(energyMax(), S.energy + 1);
      return { ok: true };
    }

    // --- Raid Estimation & Live Boss Battle ---
    function estimateRaid() {
      const map = currentMap();
      const results = [];
      // Pick up to 2 best unsocketed cards in deck to represent player active hand bursts during the 30s raid
      const sock = socketedUids();
      const freeCards = S.deck.filter(c => !sock.has(c.uid)).sort((a, b) => b.lv - a.lv);
      const sampleBursts = freeCards.slice(0, Math.min(1, freeCards.length));

      let stopped = 0;
      for (const spec of map.raid) {
        const v = makeVisitor(spec.kind, spec.h, spec.f, spec.traits, true, map.bounty);
        for (let fi = 0; fi < S.floors.length && !v.done; fi++) {
          evaluateFloorForVisitor(v, fi, true);
          // Simulate player casting 1 hand burst card on the deepest floor or boss floor
          if (!v.done && sampleBursts.length > 0 && fi === S.floors.length - 1) {
            for (const bc of sampleBursts) {
              if (!v.done) applyCardEffect(v, bc, S.floors[fi], true, true);
            }
            if (v.h >= v.hMax || v.f >= v.fMax) settleVisitor(v, S.floors[fi], true);
          }
        }
        const ok = v.done && v.end !== "escaped";
        if (ok) stopped++;
        results.push({
          kind: spec.kind,
          traits: spec.traits,
          h: v.h, hMax: v.hMax,
          f: v.f, fMax: v.fMax,
          ok,
          remH: Math.max(0, v.hMax - v.h),
          remF: Math.max(0, v.fMax - v.f)
        });
      }
      return { tier: map.tier, mapId: map.id, stopped, total: map.raid.length, ok: stopped === map.raid.length, members: results };
    }

    function startRaid() {
      if (S.raid || S.bossOffer) return { ok: false };
      const map = currentMap();
      // Clear current normal visitors gently so stage focuses on the Raid Squad
      S.visitors = [];
      S.energy = energyMax();
      S.lastRaidReport = null;
      S.raid = {
        tier: map.tier,
        queue: map.raid.map(spec => ({ ...spec })),
        total: map.raid.length,
        stopped: 0,
        escaped: [],
        spawnTimer: 0.2
      };
      return { ok: true };
    }

    function finishRaid(won) {
      const r = S.raid;
      S.raid = null;
      const map = currentMap();
      if (won) {
        const bounty = map.bounty * B.raid_bounty_mult;
        S.magic += bounty;
        S.totalMagic += bounty;
        S.raidClears++;
        if (S.tier < DATA.maps.length) {
          S.tier++;
          if (S.tier > meta.bestTier) meta.bestTier = S.tier;
          const newDepth = S.floors.length + 1;
          const bossChoices = shuffle(DATA.bosses.map(b => b.id)).slice(0, tLv("boss_pact") > 0 ? 4 : 3);
          const terrainChoices = DATA.terrains.filter(t => t.open || tLv("unlock_terrains") > 0).map(t => t.id);
          S.bossOffer = { prevDepth: S.floors.length, newDepth, bosses: bossChoices, terrains: terrainChoices, selectedTerrain: terrainChoices[0] };
          pushFx({ type: "raid_win", tier: r.tier, bounty, nextMap: currentMap().id, depth: newDepth });
        } else {
          S.completedMidgame = true;
          pushFx({ type: "raid_done", tier: r.tier, bounty });
        }
      } else {
        const firstEsc = r.escaped[0];
        S.lastRaidReport = {
          tier: r.tier,
          escaped: r.escaped,
          kind: firstEsc?.kind || "knight",
          remH: firstEsc ? Math.max(0, firstEsc.hMax - firstEsc.h) : 1,
          remF: firstEsc ? Math.max(0, firstEsc.fMax - firstEsc.f) : 1
        };
        pushFx({ type: "raid_fail", report: S.lastRaidReport });
      }
      S.spawnTimer = 1.0;
    }

    function pickBoss(bossId, terrainId) {
      if (!S.bossOffer) return { ok: false };
      if (!BOSSES[bossId]) return { ok: false };
      const openTerrains = DATA.terrains.filter(t => t.open || tLv("unlock_terrains") > 0).map(t => t.id);
      const tId = openTerrains.includes(terrainId) ? terrainId : openTerrains[0];
      const prevFloor = S.floors[S.floors.length - 1];
      prevFloor.boss = { id: bossId, lv: tLv("boss_pact") > 0 ? 2 : 1 };
      const newFloor = makeFloor(S.floors.length + 1, tId, null, 0);
      S.floors.push(newFloor);
      S.bossOffer = null;
      return { ok: true };
    }

    function buyTalent(id) {
      const def = TALENTS[id];
      if (!def) return { ok: false };
      if (def.req && tLv(def.req) <= 0) return { ok: false };
      const cost = talentCost(id);
      if (cost === null || meta.infamy < cost) return { ok: false };
      meta.infamy -= cost;
      meta.talents[id] = tLv(id) + 1;
      return { ok: true };
    }

    function rebirth(startTerrain) {
      const gained = calcInfamy();
      meta.infamy += gained;
      meta.runs++;
      startNewRun(startTerrain);
      return { ok: true, gained, runs: meta.runs };
    }

    function toggleAutoCast() {
      meta.autoCastOn = !meta.autoCastOn;
      return meta.autoCastOn;
    }

    // --- Tick ---
    function step(dt) {
      if (!S || S.offer || S.bossOffer) return;
      S.time += dt;

      // Trim rolling 10s income window
      while (S.recentIncome.length && S.time - S.recentIncome[0].t > 10) S.recentIncome.shift();

      // Energy regen
      const regenRate = (1 / B.energy_regen_s) * (S.raid ? B.raid_energy_mult : 1.0);
      S.energy = Math.min(energyMax(), S.energy + dt * regenRate);

      // Optional late-game Auto-Caster talent
      if (tLv("auto_cast") > 0 && meta.autoCastOn && S.hand.length > 0 && S.energy >= 1) {
        S.autoCastTimer -= dt;
        if (S.autoCastTimer <= 0) {
          S.autoCastTimer = 6.0;
          const targetFloor = S.visitors.find(v => !v.done)?.floorIdx ?? (S.floors.length - 1);
          castCard(0, targetFloor);
        }
      }

      // Spawn normal visitors or raid members
      const map = currentMap();
      if (S.raid) {
        if (S.raid.queue.length > 0) {
          S.raid.spawnTimer -= dt;
          if (S.raid.spawnTimer <= 0) {
            S.raid.spawnTimer = 1.6;
            const spec = S.raid.queue.shift();
            S.visitors.push(makeVisitor(spec.kind, spec.h, spec.f, spec.traits, true, map.bounty));
          }
        }
      } else {
        S.spawnTimer -= dt;
        if (S.spawnTimer <= 0) {
          S.spawnTimer = map.spawn_s;
          const kind = map.normal_kinds[Math.floor(rng() * map.normal_kinds.length)];
          S.visitors.push(makeVisitor(kind, map.normal_h, map.normal_f, [], false, map.bounty));
        }
      }

      // Advance visitors floor by floor
      const walkSpeed = 1 / 1.75; // ~1.75s per floor
      for (const v of S.visitors) {
        if (v.done) continue;
        v.progress += dt * walkSpeed;
        if (!v.floorFired && v.progress >= 0.42) {
          v.floorFired = true;
          evaluateFloorForVisitor(v, v.floorIdx, false);
        }
        if (!v.done && v.progress >= 1.0) {
          if (v.floorIdx + 1 < S.floors.length) {
            v.floorIdx++;
            v.progress = 0;
            v.floorFired = false;
          } else {
            // Walked out of Lord's Sanctuary alive
            settleVisitor(v, S.floors[v.floorIdx], false);
          }
        }
      }

      // Collect finished raid visitors & prune done visitors
      if (S.raid) {
        for (const v of S.visitors) {
          if (v.isRaid && v.done && !v._counted) {
            v._counted = true;
            if (v.end === "escaped") S.raid.escaped.push({ kind: v.kind, h: v.h, hMax: v.hMax, f: v.f, fMax: v.fMax });
            else S.raid.stopped++;
          }
        }
        const liveRaid = S.visitors.some(v => v.isRaid && !v.done);
        if (S.raid.queue.length === 0 && !liveRaid) {
          finishRaid(S.raid.escaped.length === 0);
        }
      }
      S.visitors = S.visitors.filter(v => !v.done);
    }

    function magicPerSec() {
      if (!S.recentIncome.length) return 0;
      const sum = S.recentIncome.reduce((a, x) => a + x.m, 0);
      const span = Math.max(2.5, Math.min(10, S.time));
      return sum / span;
    }

    function exportSave() { return JSON.stringify({ meta, S, uidSeq, vidSeq }); }
    function loadSave(raw) {
      try {
        const d = JSON.parse(raw);
        if (!d?.S || d.S.version !== DATA.version) return false;
        meta = Object.assign(freshMeta(), d.meta || {});
        S = d.S;
        uidSeq = d.uidSeq || 100;
        vidSeq = d.vidSeq || 100;
        rng = mulberry32((S.seed || 12345) >>> 0);
        return true;
      } catch (e) { return false; }
    }

    // Boot
    if (savedState?.S && savedState.S.version === DATA.version) {
      S = savedState.S;
      uidSeq = savedState.uidSeq || 100;
      vidSeq = savedState.vidSeq || 100;
    } else {
      startNewRun("crypt");
    }

    return {
      DATA, CARDS, TERRAINS, BOSSES, REACTIONS, TALENTS,
      get state() { return S; },
      get meta() { return meta; },
      lvScale, tLv, permCapPerFloor, handSize, energyMax, activeCharges, handBurstMult, crossFloorBase,
      packCost, removeCost, terrainCost, bossCost, totalPermSlots, maxPermSlots, lordSlotCost, lordAuraCost, lordEnergyCost, talentCost, calcInfamy,
      currentMap, findCard, socketedUids, magicPerSec, estimateRaid,
      step, drainFx, castCard, socketCard, unsocketCard, openPack, pickPack, removeCard,
      upgradeTerrain, upgradeBoss, buyLordSlot, buyLordAura, buyLordEnergy,
      startRaid, pickBoss, buyTalent, rebirth, toggleAutoCast,
      exportSave, loadSave, startNewRun
    };
  }

  return { createGame };
});
