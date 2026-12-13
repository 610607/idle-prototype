// tower 第二版引擎：挂机刷。每层 = 道具 + 小怪 + 首领，层里自动战斗；来客按队来，
// 卡包按地区冷却掉落；城主技能自动放；离线只给魔力。node 和浏览器都能用。规则见 docs/dungeon-tower-v2.md §7。
(function (root, factory) {
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.TowerEngine = factory();
})(typeof self !== "undefined" ? self : this, function () {
  // 随机：和 Rust 引擎 kernel::rng 同一个算法（SplitMix64），同一种子出同一串数，写回 Rust 时两边能对照（#653）。
  // rng() 取高 53 位当 [0,1) 的小数；rng.below(n) 照 Rng::below 取 0..n 的整数。
  const GOLD = 0x9e3779b97f4a7c15n, M64 = (1n << 64n) - 1n;
  function splitmix64(seed) {
    let st = (BigInt(seed >>> 0) ^ GOLD) & M64;
    const next = () => {
      st = (st + GOLD) & M64;
      let z = st;
      z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & M64;
      z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & M64;
      return z ^ (z >> 31n);
    };
    const r = () => Number(next() >> 11n) / 9007199254740992;
    r.next = next;
    r.below = n => Number(((next() >> 32n) * BigInt(n)) >> 32n);
    return r;
  }

  function createGame(DATA, saved, opts) {
    const B = DATA.balance;
    const byId = l => Object.fromEntries(l.map(x => [x.id, x]));
    const ITEMS = byId(DATA.items), MOBS = byId(DATA.mobs), BOSSES = byId(DATA.bosses);
    const KINDS = byId(DATA.kinds), REGIONS = byId(DATA.regions), SKILLS = byId(DATA.skills);
    const RUNES = byId(DATA.runes || []);
    // 统一角色卡：冒险者职业收编后当部下，读的是同一行（生命、士气、攻击、攻速、护甲、伤害属性、特质、技能句子）
    // 商人、贵族（ransom_x）不收编，只换赎金
    const recruitable = k => k && !k.ransom_x;
    for (const k of DATA.kinds) if (recruitable(k) && !MOBS[k.id]) MOBS[k.id] = { id: k.id, from: k.id, elem: k.elem || "blade", hp: k.hp * (B.side_x || 1), sp: k.sp * (B.side_x || 1), atk: k.atk * (B.side_x || 1), aspd: k.aspd, armor: k.armor || 0, traits: (k.traits || []).filter(t => t.startsWith("res_")), skill: { id: k.id }, revive: 1, say: [], innate: [] };
    const heroOf = kind => DATA.bosses.find(b => b.from === kind) || null;
    const REF_HP = DATA.kinds.reduce((a, k) => a + k.hp, 0) / DATA.kinds.length, REF_SP = DATA.kinds.reduce((a, k) => a + k.sp, 0) / DATA.kinds.length;
    const AFFIX = byId(DATA.affixes.concat(DATA.specials.map(s => Object.assign({ slot: "special" }, s)))), REACTIONS = byId(DATA.reactions);
    const RX_BY_ON = {};
    for (const r of DATA.reactions) (RX_BY_ON[r.on] = RX_BY_ON[r.on] || []).push(r);

    let S = null, rng = splitmix64(1), fxQ = []; const ST = (k, n) => { const o = (S.stat ??= {}); o[k] = (o[k] || 0) + (n == null ? 1 : n); };
    const pushFx = ev => { fxQ.push(Object.assign({ at: S.time }, ev)); if (fxQ.length > 400) fxQ.shift(); };
    const drainFx = () => { const o = fxQ; fxQ = []; return o; };
    const pick = a => a[rng.below(a.length)];
    const wpick = list => { const tot = list.reduce((s, x) => s + x[2], 0); let r = rng() * tot; for (const x of list) { r -= x[2]; if (r <= 0) return x; } return list[list.length - 1]; };
    const region = () => REGIONS[S.region];
    const r2 = x => Math.round(x * 100) / 100;

    // ---------- 城主符文树 ----------
    // 节点（S.runes 按节点 id 记级数）和加成（stat）分开：同一种加成可以拆成好几个节点散在树上，
    // 效果按加成把各节点的级数加起来。节点不写 stat 时，加成就是它自己的 id。
    const statOf = id => (RUNES[id] && RUNES[id].stat) || id;
    const STAT_NODES = {};
    for (const r of DATA.runes) (STAT_NODES[statOf(r.id)] ||= []).push(r);
    const nodeLv = id => (S && S.runes && S.runes[id]) || 0;
    const runeLv = stat => STAT_NODES[stat] ? STAT_NODES[stat].reduce((a, r) => a + nodeLv(r.id), 0) : nodeLv(stat);
    const statSum = stat => (STAT_NODES[stat] || []).reduce((a, r) => a + nodeLv(r.id) * (r.step || 0), 0);
    const statMax = stat => (STAT_NODES[stat] || []).reduce((a, r) => a + r.max, 0);
    // 加成一律按级相加（照 TBH：不乘，有上限，整棵树都能点满）
    const runeK = stat => 1 + statSum(stat);
    // 按加成名点：取这种加成里第一个能点的节点（测试和快捷入口用）
    const nodeOf = id => RUNES[id] ? id : ((STAT_NODES[id] || []).find(r => nodeLv(r.id) < r.max && runeReqOk(r.id)) || (STAT_NODES[id] || []).find(r => nodeLv(r.id) < r.max) || {}).id;
    function runeCost(id) {
      id = nodeOf(id);
      const r = RUNES[id];
      if (!r) return null;
      const lv = nodeLv(id);
      if (lv >= r.max) return null;
      const c = r.costs ? r.costs[lv] : Math.round(r.base * Math.pow(r.mult, lv));
      return c == null ? null : Math.round(c * (B.rune_cost_k ?? 1));
    }
    function runeReqOk(id) {
      const r = RUNES[id];
      if (!r || !r.req) return true;
      for (const [k, need] of Object.entries(r.req)) if (nodeLv(k) < need) return false;
      return true;
    }
    const runeOpen = id => !RUNES[id] || !RUNES[id].open || S.open.includes(RUNES[id].open);
    const canBuyRune = id => { id = nodeOf(id); const c = runeCost(id); return c != null && runeReqOk(id) && runeOpen(id) && S.magic >= c; };
    const magicMult = () => runeK("greed_magic");
    const bountyBonus = () => runeK("greed_bounty") - 1;
    const alchMult = () => runeK("greed_alch");
    const offlineRate = () => B.offline_rate + statSum("greed_offline");
    const offlineCapS = () => B.offline_cap_s + runeLv("pack_stash") * (B.offline_stash_s ?? 1800);
    const packCap = () => B.pack_cap + statSum("pack_stash");
    const packLuckMult = () => 1 + statSum("pack_luck");
    const atkMult = () => runeK("legion_atk");
    const hpMult = () => runeK("legion_hp");
    const xpMult = () => runeK("legion_xp");
    const pw = () => r2(runeK("legion_trap"));
    // 解锁类节点：点过就有（新反应、新句法、自动化）
    const unlocked = stat => runeLv(stat) > 0;
    // 卡包像 TBH 宝箱一样按冷却掉：在本区刷满 packCdOf 秒后，下一队全拦下就掉一个，计时重来
    const packCdOf = rid => Math.round(REGIONS[rid || S.region].pack_cd / (1 + statSum("drop_rate")));
    const packIn = rid => Math.max(0, Math.ceil((S.packT && S.packT[rid || S.region]) ?? 0));
    function packDropChance(rid) {
      const R = REGIONS[rid || S.region];
      const base = (R && R.pack_p != null ? R.pack_p : B.pack_base_p) + heatOf(rid || S.region) * (B.pack_heat_p || 0);
      return Math.min(0.88, base * (1 + statSum("drop_rate")));
    }

    // ---------- 开局 ----------
    function newItem(id, rar, affixes) {
      const innate = (ITEMS[id].innate || []).map(x => ({ id: x, v: 0, innate: true }));
      return { uid: S.uidSeq++, id, rar: rar || 0, enh: 0, affixes: (affixes || []).concat(innate), trig: 0, earned: 0, bonus: 0, lock: false };
    }
    // 小怪和道具同一套装备规则：稀有度（star = rar + 1，给界面用）、装备等级、词缀槽、配合句
    function newMob(id, rar, affixes) { rar = rar || 0; return { uid: S.uidSeq++, id, lv: 1, xp: 0, rar, star: rar + 1, ilvl: 1, affixes: affixes || [], hp: 0, revive: 0, atkT: 0, hits: 0, earned: 0 }; }
    function newBoss(id) { return { uid: S.uidSeq++, id, lv: 1, souls: 0, hp: 0, revive: 0, atkT: 0, cd: 2, earned: 0 }; }
    // 层主：开局和每挖开一层送一个 1 级首领放上去（每层都有一张脸）
    function giveLord(fi, id) {
      if (!id || !BOSSES[id] || !S.floors[fi] || S.floors[fi].boss) return;
      const b = newBoss(id); b.hp = bossMax(b).hp; S.bosses.push(b); S.floors[fi].boss = b.uid;
    }
    function newFloor(depth, ni, nm) { return { depth, items: Array(ni).fill(null), mobs: Array(nm).fill(null), boss: null, itemBuys: 0, mobBuys: 0, remains: 0 }; }
    function startNew(seed) {
      seed = (seed ?? Date.now()) >>> 0;
      rng = splitmix64(seed);
      S = {
        version: DATA.version, seed, time: 0, uidSeq: 1, vidSeq: 1, pidSeq: 1,
        magic: B.start_magic, totalMagic: 0, dust: 0,
        region: DATA.start.region, open: [DATA.start.region], visited: [DATA.start.region], cleared: [],
        floors: [newFloor(1, B.first_item_slots, B.first_mob_slots)], items: [], mobs: [], bosses: [],
        skills: DATA.start.skills.slice(), slots: [DATA.start.skills[0]], skillCd: [3],
        runes: {}, autoOpenOn: true, autoScrapOn: true, noPackStops: 0,
        recentParties: [], autoFeed: [], packsPerMinAvg: 0,
        visitors: [], parties: [], spawnT: 0.6, packCd: {}, raidCd: {}, packs: [], raid: null,
        goals: {}, reviveLv: 0, digs: 0, recent: [], mpsAvg: 0, lastSeen: Date.now(),
        kills: 0, flees: 0, escapes: 0, partiesStopped: 0, partiesLost: 0, packsGot: 0, log: []
      };
      for (const [id, rar, af] of DATA.start.items) S.items.push(newItem(id, rar, af));
      S.glyphs = [];
      if (S.items[0] && B.start_sockets) S.items[0].sockets = B.start_sockets;
      for (const gid of DATA.start.glyphs || []) S.glyphs.push(newGlyph(AFFIX[gid], 1));
      S.floors[0].items = S.items.slice(0, B.first_item_slots).map(i => i.uid);
      for (const id of DATA.start.mobs) { const m = newMob(id); m.ilvl = B.start_mob_ilvl || 1; m.hp = mobMax(m).hp; S.mobs.push(m); }
      S.floors[0].mobs = S.mobs.slice(0, B.first_mob_slots).map(m => m.uid);
      giveLord(0, DATA.start.boss);
      for (const r of DATA.regions) S.packCd[r.id] = r.pack_cd;
      fxQ = [];
    }

    // ---------- 查找 ----------
    const findItem = uid => S.items.find(x => x.uid === uid) || null;
    const findMob = uid => S.mobs.find(x => x.uid === uid) || (S.bodies || []).find(x => x.uid === uid) || null;
    // 部队：每种小怪一支，星级越高人越多。多出来的人（body）跟着本体站在同一层的空格里，属性、形态、词缀、战绩都算本体的
    const ownMob = m => (m && m.body && S.mobs.find(x => x.uid === m.body)) || m;
    const troopSize = m => 1 + Math.min(2, mobRar(m));
    function syncBodies() {
      if (!B.mob_roster) return;
      S.bodies ??= [];
      const want = {};
      S.floors.forEach((fl, fi) => fl.mobs.forEach(u => { const m = u && S.mobs.find(x => x.uid === u); if (m) want[m.uid] = { fi, n: troopSize(m) - 1 }; }));
      // 去掉本体不在这层、或多出来的
      S.floors.forEach((fl, fi) => fl.mobs.forEach((u, si) => {
        const b = u && S.bodies.find(x => x.uid === u); if (!b) return;
        const w = want[b.body];
        if (!w || w.fi !== fi || w.n <= 0) { fl.mobs[si] = null; return; }
        w.n--;
      }));
      // 空格补人
      for (const [ou, w] of Object.entries(want)) {
        const fl = S.floors[w.fi], o = S.mobs.find(x => x.uid === +ou);
        while (w.n > 0) {
          const si = fl.mobs.indexOf(null); if (si < 0) break;
          const b = { uid: S.uidSeq++, id: o.id, body: o.uid, lv: 1, xp: 0, rar: o.rar, star: o.star, ilvl: o.ilvl, affixes: [], hp: 0, revive: 0, atkT: 0, hits: 0, earned: 0 };
          b.hp = mobMax(b).hp; S.bodies.push(b); fl.mobs[si] = b.uid; w.n--;
          pushFx({ type: "install", kind: "mob", fi: w.fi, si, uid: b.uid });
        }
      }
      const placed = new Set(S.floors.flatMap(f => f.mobs));
      S.bodies = S.bodies.filter(b => placed.has(b.uid));
    }
    const findGear = uid => findItem(uid) || findMob(uid);
    const gearKind = g => S.mobs.includes(g) || (g && g.body) ? "mob" : "item";
    const uniq = g => gearKind(g) === "item" && !!ITEMS[g.id].unique;
    const mobRar = m => m.rar ?? Math.min(3, (m.star || 1) - 1);
    const findBoss = uid => S.bosses.find(x => x.uid === uid) || null;
    function placeOf(kind, uid) {
      for (let fi = 0; fi < S.floors.length; fi++) {
        const f = S.floors[fi];
        if (kind === "item") { const si = f.items.indexOf(uid); if (si >= 0) return { fi, si }; }
        if (kind === "mob") { const si = f.mobs.indexOf(uid); if (si >= 0) return { fi, si }; }
        if (kind === "boss" && f.boss === uid) return { fi, si: 0 };
      }
      return null;
    }

    // ---------- 数值 ----------
    // 装备等级：掉落地区序号 × ilvl_per_region + 当时悬赏级 + 1，每级底数 ×ilvl_mult；本区稀有约等于后一两区的普通
    const ilvlMul = it => Math.pow(B.ilvl_mult || 1, (it.ilvl || 1) - 1);
    const itemSc = it => B.item_rarity_mult[it.rar] * (1 + B.item_enh_step * it.enh) * ilvlMul(it);
    const ilvlAt = (rid, raid) => regionIdx(rid || S.region) * (B.ilvl_per_region || 5) + Math.floor(heatOf(rid || S.region) * (B.ilvl_heat ?? 1)) + (raid ? (B.ilvl_raid || 2) : 0) + Math.round(statSum("legion_xp")) + 1;
    function mobMax(m) {
      const fa = m.floorAspdX; m = ownMob(m);
      const d = MOBS[m.id], k = Math.pow(B.mob_lv_step, m.lv - 1) * B.item_rarity_mult[mobRar(m)] * ilvlMul(m);
      const lich = fa || 1;
      return { hp: Math.round(d.hp * k * hpMult()), atk: Math.max(1, Math.round(d.atk * k * atkMult())), aspd: r2(d.aspd * lich) };
    }
    // 首领天赋：每升一级给点数，点在自己的天赋树上（主动、体魄、统御三支），可以免费洗点
    // 树 = 共用两支（主动、体魄）+ 每个首领自己的“专属”一支（bosses[].own，节点定义在 boss_own）
    const BT = Object.fromEntries((DATA.boss_tree || []).map(n => [n.id, n]));
    const OWN_POS = [[1, 0], [2, 0], [2, -1]];
    function bossTree(b) {
      const own = ((b && BOSSES[b.id].own) || []).map((id, i) => Object.assign({ id, branch: "own", pos: OWN_POS[i] }, DATA.boss_own[id], i ? { req: { [BOSSES[b.id].own[i - 1]]: 1 } } : {}));
      return [...(DATA.boss_tree || []), ...own];
    }
    const btNode = (b, id) => BT[id] || (b && bossTree(b).find(n => n.id === id)) || null;
    const btLv = (b, id) => (b && b.tal && b.tal[id]) || 0;
    const btK = (b, id) => { const n = btLv(b, id); return n ? n * ((btNode(b, id) || {}).step || 0) : 0; };
    const bossTalSpent = b => Object.values(b.tal || {}).reduce((a, n) => a + n, 0);
    const bossTalPoints = b => Math.max(0, (b.lv - 1) * (B.boss_tal_per_lv || 1) + (S.bossPtBonus || 0) - bossTalSpent(b));
    const bossTalReqOk = (b, id) => Object.entries((btNode(b, id) || {}).req || {}).every(([k, n]) => btLv(b, k) >= n);
    const canBossTal = (b, id) => { const n = btNode(b, id); return !!(b && n && bossTalPoints(b) > 0 && btLv(b, id) < n.max && bossTalReqOk(b, id)); };
    function buyBossTal(uid, id) {
      const b = findBoss(uid); if (!canBossTal(b, id)) return { ok: false };
      const oldHp = bossMax(b).hp;
      b.tal = b.tal || {}; b.tal[id] = btLv(b, id) + 1;
      if (b.revive <= 0) b.hp = Math.min(bossMax(b).hp, b.hp + bossMax(b).hp - oldHp);
      pushFx({ type: "levelup", kind: "boss", uid });
      return { ok: true };
    }
    function resetBossTal(uid) { const b = findBoss(uid); if (!b) return { ok: false }; b.tal = {}; if (b.revive <= 0) b.hp = Math.min(b.hp, bossMax(b).hp); return { ok: true }; }
    function bossMax(b) {
      const d = BOSSES[b.id], k = Math.pow(B.boss_lv_step, b.lv - 1);
      const aw = awOf(b), awx = (aw && aw.pow_x) || 1;
      return { hp: Math.round(d.hp * k * hpMult() * (1 + btK(b, "hp"))), atk: Math.round(d.atk * k * atkMult()), aspd: d.aspd, pow: (1 + B.boss_skill_step * (b.lv - 1)) * (1 + btK(b, "pow")) * awx, cd: d.skill.cd * Math.pow(0.95, b.lv - 1) * Math.max(0.3, 1 - btK(b, "cd")) };
    }
    const reviveMul = () => Math.pow(B.revive_lord_step, runeLv("legion_hp"));
    const mobXpNeed = m => m.lv >= B.mob_lv_max ? Infinity : B.mob_xp_base + B.mob_xp_step * (m.lv - 1);
    const garrison = () => S.floors.flatMap(f => f.mobs).filter(Boolean);
    // 设计者 12-11：小怪和道具都不靠经验升级，强弱只看稀有度、装备等级和词缀
    function awardMobXp(uid, amount) {
      if (!B.mob_xp_on) return;
      const m = findMob(uid);
      if (!m || !amount || m.lv >= B.mob_lv_max) return;
      const gain = Math.max(1, Math.round(amount * xpMult()));
      const oldLv = m.lv, oldHp = mobMax(m).hp;
      m.xp += gain;
      while (m.xp >= mobXpNeed(m)) {
        m.xp -= mobXpNeed(m);
        m.lv++;
      }
      if (m.lv === B.mob_lv_max) m.xp = 0;
      if (m.lv !== oldLv) {
        if (m.revive <= 0) m.hp = Math.min(mobMax(m).hp, m.hp + mobMax(m).hp - oldHp);
        pushFx({ type: "levelup", kind: "mob", uid, lv: m.lv });
      }
    }
    const bossSoulsNeed = b => b.lv >= B.boss_lv_max ? Infinity : b.lv;
    const boss2 = b => b && btLv(b, "skill2") > 0 ? BOSSES[b.id].skill2 : null;
    // 小怪技能随星级变强
    function mobSkill(m) {
      const sk = MOBS[m.id].skill, st = mobRar(m);
      return Object.assign({}, sk, { x: sk.x ? sk.x + 0.5 * st : sk.x, every: sk.every ? Math.max(2, sk.every - Math.floor(st / 2)) : sk.every, poison: sk.poison ? sk.poison + st : sk.poison, burn: 1 + Math.floor(st / 2) });
    }

    // ---------- 来客 ----------
    // 悬赏等级：来客更强、赏金更高。整队连拦够多就开下一级，玩家自己选刷哪级
    const heatOf = rid => (S.heat && S.heat[rid]) || 0;
    const heatMaxOf = rid => (S.heatMax && S.heatMax[rid]) || 0;
    // 每区悬赏最多 heat_cap 级，最后一区不封顶；开到过的最高级记在 heatMax，手动只能在 0 到它之间调
    // 难度过了 heat_soft 级换一套倍数（#646：中段台阶）——血量涨得更陡、赏金涨得更缓，队伍人数不再加
    const heatPow = (base, hi, h) => { const soft = B.heat_soft ?? Infinity; return Math.pow(base, Math.min(h, soft)) * Math.pow(hi ?? base, Math.max(0, h - soft)); };
    const heatCapOf = rid => DATA.regions[DATA.regions.length - 1].id === rid ? Infinity : B.heat_cap;
    function setHeat(n, auto) {
      S.heat = S.heat || {}; S.heatMax = S.heatMax || {};
      const rid = S.region, top = auto ? heatCapOf(rid) : heatMaxOf(rid), v = Math.max(0, Math.min(top, n));
      if (v === heatOf(rid)) return { ok: false };
      S.heat[rid] = v; S.heatRun = 0; pushFx({ type: "heat", region: rid, n: v, auto: !!auto });
      if (v > heatMaxOf(rid)) { const was = heatMaxOf(rid); S.heatMax[rid] = v; pushFx({ type: "heat_open", region: rid, n: v }); heatRewards(rid, was, v); }
      return { ok: true };
    }
    // 悬赏阶梯：每区每到 heat_rewards 里写的级数给一样东西（宝箱、首领天赋点、城主技能）；最后一区过了上限每 2 级轮流给宝箱、天赋点
    function ladderAt(rid, lv) {
      const tab = B.heat_rewards || {}, last = DATA.regions[DATA.regions.length - 1].id === rid;
      let k = tab[lv];
      if (!k && last && lv > B.heat_cap) k = B.heat_endless ? B.heat_endless[(lv - B.heat_cap - 1) % B.heat_endless.length] : lv % 2 === 0 ? ((lv / 2) % 2 ? "chest" : "boss_pt") : null;
      // 其余地区：阶梯表写到的级数以后，每 heat_step_every 级轮流给 heat_endless 里的一样（#646：中段要有台阶）
      const top = Math.max(0, ...Object.keys(tab).map(Number)), every = B.heat_step_every || 2;
      if (!k && !last && lv > top && lv <= B.heat_cap && B.heat_endless && (lv - top) % every === 0) k = B.heat_endless[((lv - top) / every - 1) % B.heat_endless.length];
      return k || null;
    }
    function heatRewards(rid, from, to) {
      for (let lv = from + 1; lv <= to; lv++) {
        const k = ladderAt(rid, lv);
        if (!k) continue;
        S.ladder ??= {}; const key = rid + ":" + lv; if (S.ladder[key]) continue; S.ladder[key] = k;
        let got = { kind: k };
        if (k === "chest") { S.packs.push({ region: rid, tier: 3 }); S.packsGot++; }
        else if (k === "boss_pt") S.bossPtBonus = (S.bossPtBonus || 0) + 1;
        else if (k === "soul") S.souls = (S.souls || 0) + (B.ladder_souls || 2);
        else if (k === "skill") { const left = DATA.skills.map(x => x.id).filter(id => !S.skills.includes(id)); if (left.length) { const id = left[rng.below(left.length)]; S.skills.push(id); got.id = id; } else { S.packs.push({ region: rid, tier: 3 }); S.packsGot++; got.kind = "chest"; } }
        pushFx({ type: "ladder", region: rid, n: lv, got });
      }
    }
    const nextLadder = rid => { for (let lv = heatMaxOf(rid) + 1, end = Math.min(heatCapOf(rid), heatMaxOf(rid) + 40); lv <= end; lv++) { const k = ladderAt(rid, lv); if (k) return { lv, kind: k }; } return null; };
    function setAutoHeat(on) { S.autoHeat = !!on; S.heatRun = 0; return { ok: true }; }
    function makeVisitor(kindId, x, isRaid, party, opt) {
      opt = opt || {};
      const k = KINDS[kindId], R = region(), h = isRaid ? B.raid_heat : heatOf(R.id);
      const bb = bountyBonus();
      // 每人属性上下浮动；少数是精英（更硬、赏金更多）；有的多带一个随机特质
      const elite = !isRaid && rng() < Math.min(0.45, B.elite_p * (1 + bb));
      // 精英带名字和品质（精良或稀有），品质给属性倍数和固有词条，和部下同一张表；讨伐队第一位是队长，传说
      const rar = opt.leader ? 3 : elite ? wpick((B.elite_rar_w || [0, 1]).map((w, i) => [i, 0, w]))[0] : 0;
      const jit = () => 1 + (rng() * 2 - 1) * B.visitor_jitter;
      const s = R.scale * (x || 1) * heatPow(B.heat_hp, B.heat_hp_hi, h) * (elite ? B.item_rarity_mult[rar] : 1);
      // 新手村的冒险者不带特质（开局只有普通战斗）
      const traits = R.no_traits ? [] : (k.traits || []).slice();
      if (!isRaid && !R.no_traits && rng() < B.extra_trait_p) { const pool = B.extra_traits.filter(t => !traits.includes(t)); if (pool.length) traits.push(pick(pool)); }
      const hp = Math.round(k.hp * s * jit()), spRaw = Math.round(k.sp * s * jit());
      const sp = traits.includes("brave") ? Math.round(spRaw * (B.brave_sp || 1.5)) : spRaw;
      return {
        id: S.vidSeq++, kind: kindId, party, isRaid: !!isRaid, region: R.id,
        elite, rar, leader: !!opt.leader, nm: rar ? rng.below(10000) : null,
        treasure: !!opt.treasure, hpMax: hp, hp, spMax: sp, sp, atk: Math.max(1, Math.round(k.atk * s / (elite ? B.item_rarity_mult[rar] : 1) * jit())), aspd: k.aspd, armor: 0, armorPct: (B.armor_pct || [])[k.armor || 0] || 0,
        traits, actT: {}, bounty: Math.round(R.bounty * (k.bounty_x || 1) * (isRaid ? 3 : 1) * heatPow(B.heat_gold, B.heat_gold_hi, h) * (1 + bb * 0.5) * (elite ? B.elite_gold : 1) * jit()),
        st: { hurt: false, laden: !!k.laden || !!opt.treasure, oil: false, dark: false, burn: 0, poison: 0, hurtPrev: false },
        base: 0, mult: 0, trig: 0, rx: {}, rxN: 0, rxTot: 0, credit: [], resN: 0, multGot: {},
        fi: 0, progress: 0, entered: false, state: "walk", fightT: 0, atkT: k.aspd * 0.5, tickT: B.tick_s, done: false, end: null, gained: 0
      };
    }
    function spawnParty(isRaid) {
      const R = region();
      const members = isRaid ? R.raid.map(m => [m.kind, m.x, m.leader]) :
        Array.from({ length: R.party[0] + rng.below(R.party[1] - R.party[0] + 1) + Math.floor(Math.min(heatOf(R.id), B.heat_soft ?? Infinity) / (B.party_heat_step || 1e9)) }, () => [pick(R.kinds), 1]);
      // 携宝队：整队背着宝物，全拦下必掉银箱以上
      const treasure = !isRaid && rng() < Math.min(0.3, B.treasure_p * (1 + bountyBonus()));
      const p = { id: S.pidSeq++, region: R.id, isRaid: !!isRaid, treasure, defenders: garrison(), vids: [], done: false, spawnAt: S.time };
      members.forEach(([k, x, leader], i) => {
        const v = makeVisitor(k, x, isRaid, p.id, { treasure, leader }); ST("spawn"); ST("spawnhp", v.hpMax); ST("spawnsp", v.spMax);
        v.progress = -i * 0.22;
        p.vids.push(v.id); S.visitors.push(v);
      });
      S.parties.push(p);
      pushFx({ type: "party", id: p.id, raid: !!isRaid, n: p.vids.length, treasure });
      return p;
    }

    // ---------- 打出、反应 ----------
    // 标签表（tower.json tags）：怎么读一个标签。flag 有无、stack 层数、band 生命/精神过线、role 冒险者自带的身份。
    // 表里没有的当特质读（警觉、勇敢……也是标签）。
    const TAGS = byId(DATA.tags || []);
    function has(v, need) {
      if (Array.isArray(need)) return need.every(n => has(v, n));
      if (need && typeof need === "object") return need.not ? !has(v, need.not) : true;
      const T = TAGS[need];
      if (!T) return v.traits.includes(need);
      const key = T.key || need;
      switch (T.hold) {
        case "stack": return (v.st[key] || 0) > 0;
        case "band": return v[T.of] <= v[T.of + "Max"] * T.below;
        case "role": return !!v[key];
        default: return !!v.st[key];
      }
    }
    const resisted = (v, tr) => v.traits.includes(tr);
    const powOf = ctx => (ctx.unit || pw()) * (ctx.pk ?? 1) * (ctx.src && ctx.src.kind === "item" ? B.item_dmg_k : 1);
    const stackMax = id => (TAGS[id] && TAGS[id].max) || 10;
    function addStack(v, id, n, p) {
      const over = (v.st[id] || 0) + n - stackMax(id);
      v.st[id] = Math.min(stackMax(id), (v.st[id] || 0) + n); v.dp ??= {}; v.dp[id] = Math.max(v.dp[id] || 0, p || pw());
      // 天赋“烈焰惊魂”：燃烧满了还在加，多出来的层数变成惊吓
      if (id === "burn" && over > 0 && unlocked("rx_overburn") && !v.done) { ST("dmg:rx:sp", scare(v, over * (p || pw()) * (B.overburn_k ?? 2))); ST("rx:overburn"); }
    }
    function harm(v, n, elem, ctx) {
      if (n <= 0 || v.done) return 0;
      let val = n;
      if (elem && resisted(v, "res_" + elem)) val *= 0.5;
      if (elem === "blade" && v.armorPct) val *= 1 - v.armorPct;
      val = Math.max(1, Math.round(val));
      v.hp = Math.max(0, v.hp - val); v.st.hurt = true;
      return val;
    }
    function scare(v, n) {
      if (n <= 0 || v.done) return 0;
      const val = Math.max(1, Math.round(n));
      v.sp = Math.max(0, v.sp - val);
      return val;
    }
    const POISON_CAP = 10;
    // 金、油按赏金换算（赏金已随地区涨），不再乘地区倍数
    const MONEY = { gold: 1, oil: 1 };
    const addPoison = (v, n, p) => addStack(v, "poison", n, p);
    // 施加一种状态：层数的加层（毒封顶），有无的置上。施加也是一件事
    function addTag(ctx, id, n) {
      const v = ctx.v, T = TAGS[id] || {}, key = T.key || id;
      if (!v || v.done || n <= 0) return;
      if (T.hold === "stack") addStack(v, key, n, powOf(ctx));
      else v.st[key] = true;
      creditTo(v, ctx.src);
      emit("apply", { fi: ctx.fi, v, tag: id });
    }
    // 复活本层一只倒下的部下（招魂一类）
    function raiseMob(fi, n) {
      const fl = S.floors[fi]; if (!fl) return 0;
      let k = 0;
      for (const u of fl.mobs) {
        const m = u && findMob(u);
        if (!m || m.revive <= 0 || k >= n) continue;
        m.revive = 0; m.hp = mobMax(m).hp; k++;
        pushFx({ type: "revive", fi, uid: m.uid });
        emit("rise", { fi, mob: m });
      }
      ST("raiseCall"); ST("raised", k); return k;
    }
    // 金、油、底数跟着悬赏涨：悬赏就是收入档位
    const gold = n => Math.round(n * region().bounty / 5 * heatPow(B.heat_gold, B.heat_gold_hi, heatOf(S.region)));
    function creditTo(v, src) { if (src && src.uid) { const tag = src.kind + ":" + src.uid; if (!v.credit.includes(tag)) v.credit.push(tag); } }
    // ctx: { v, fi, sc, src:{kind, uid, si}, gilded, armor }
    const once = (v, ctx, k) => { const key = ctx.src.kind + ":" + ctx.src.uid + ":" + k + (ctx.rep || ""); if (v.multGot[key]) return false; v.multGot[key] = 1; return true; };
    function hit(ctx, elem, n) {
      const v = ctx.v;
      if (v.done) return;
      const raw = n; n = n * ctx.sc;
      // 道具管“每人值多少”，小怪和首领管“拦不拦得住”：道具的直接伤害打折
      // 而且不跟地区涨（换区后靠小怪），金、油、毒层照旧
      if (ctx.src.kind === "item" && (elem === "blade" || elem === "fire" || elem === "dark")) n *= B.item_dmg_k;
      let dealt = 0, full = false;
      if (elem === "blade") dealt = harm(v, n, "blade", ctx);
      else if (elem === "dark") { dealt = scare(v, n); v.st.dark = true; }
      else if (elem === "fire") { dealt = harm(v, n, "fire", ctx); addStack(v, "burn", 1, powOf(ctx)); }
      else if (elem === "poison") {
        // 毒是层数（最多 10 层）：小怪、首领的毒先按伤害打一下再挂一层，道具和技能按数挂层
        if (ctx.src.kind === "mob" || ctx.src.kind === "boss") { dealt = harm(v, n, "poison", ctx); addPoison(v, 1, powOf(ctx)); }
        else { dealt = Math.max(1, Math.round(raw / (ctx.unit || pw()) * (ctx.wt ?? 1))); addPoison(v, dealt, powOf(ctx)); }
        if (v.st.poison >= stackMax("poison")) full = true;
      }
      else if (elem === "gold") {
        // 财、油照倍率的办法：每件东西对每人每层只加一次底数，重复出手只挂状态（收入跟强度走，不跟“活多久”走）
        dealt = once(v, ctx, "gold") ? Math.round(v.bounty * raw * (ctx.gsc ?? 1) * B.gold_k) : 0; v.base += dealt; v.st.laden = true;
        if (ctx.item) v.purse = { uid: ctx.item.uid, fi: ctx.fi, si: ctx.src.si, value: dealt };
      }
      else if (elem === "oil") { dealt = 0; v.st.oil = true; }
      ST("dmg:" + ctx.src.kind + ":" + elem, dealt); ST("n:" + ctx.src.kind + ":" + elem);
      creditTo(v, ctx.src);
      pushFx({ type: "hit", fi: ctx.fi, vid: v.id, elem, n: dealt, src: ctx.src.kind, uid: ctx.src.uid, si: ctx.src.si });
      react(ctx, elem);
      if (ctx.gilded && elem === "gold") react(ctx, "blade");
      if (full) react(ctx, "poison_full");
    }
    // ---------- 事件 ----------
    // 一件事 = 事件名 + 角色（fi 哪层、v 哪个冒险者、mob 哪只部下、by 谁干的、elem 什么伤害、ctx 出手的来源）。
    // 先进先出排队；一件事引出的事深一层，超过连锁上限就不再引出（docs/tags.md：一行只走一步，连锁封顶）。
    const chainCap = () => (B.chain_cap ?? 3) + runeLv("chain");
    let evQ = [], evDepth = 0, draining = false;
    function emit(ev, e) {
      e.ev = ev; e.d = evDepth + 1;
      if (e.d > chainCap()) { S.chainCut = (S.chainCut || 0) + 1; return; }
      S.evN ??= {}; S.evN[ev] = (S.evN[ev] || 0) + 1;
      evQ.push(e);
      if (draining) return;
      draining = true;
      try { while (evQ.length) { const x = evQ.shift(); evDepth = x.d; dispatch(x); } }
      finally { draining = false; evDepth = 0; evQ = []; }
    }
    // 谁接这件事：反应行（标签碰标签）、本层小怪、道具、首领、在场冒险者的句子
    function dispatch(e) {
      const fl = S.floors[e.fi];
      const key = e.ev === "hit" ? e.elem : e.ev;
      if (e.v && e.ctx) {
        // 同一种反应对同一个人在一层里起几次：本来一次，道具“余震”、天赋“余波”各多一次
        const v = e.v, cap = 1 + (fl && floorHas(fl, "aftershock") ? 1 : 0) + runeLv("rx_echo");
        for (const r of RX_BY_ON[key] || []) {
          if (v.done || (r.gate && !unlocked(r.gate)) || (v.rx[r.id] || 0) >= cap || !has(v, r.need)) continue;
          v.rx[r.id] = (v.rx[r.id] || 0) + 1;
          fireRx(e.ctx, r);
        }
      }
      if (!fl) return;
      record(e, fl);
      for (const uid of fl.mobs) {
        const m = uid && findMob(uid); if (!m || (m.revive > 0 && e.mob !== m)) continue;
        for (const sy of mobSays(m)) if (sayFits(sy, e, m)) runSay(sy, e, { kind: "mob", o: m });
      }
      fl.items.forEach((uid, si) => {
        const it = uid && findItem(uid); if (!it) return;
        for (const sy of ITEMS[it.id].say || []) if (sayFits(sy, e, it)) runSay(sy, e, { kind: "item", o: it, si });
        // 时机符文：道具本来定时出手的那句，改成这件事发生时对本层所有人出手
        const w = whenOf(it);
        if (w && w.at === e.ev && ITEMS[it.id].fx) {
          for (const v of S.visitors.filter(x => !x.done && x.fi === e.fi && x.entered)) runItem(v, e.fi, it, si, true, sayW({ at: e.ev }) / (B.say_w.pulse || 1));
          ST("when:" + e.ev); pushFx({ type: "item_when", fi: e.fi, si, uid: it.uid, at: e.ev });
        }
      });
      const b = fl.boss && findBoss(fl.boss);
      if (b) for (const sy of bossSays(b)) if (sayFits(sy, e, b)) runSay(sy, e, { kind: "boss", o: b });
      for (const v of S.visitors) if (!v.done && v.fi === e.fi && v.entered) for (const sy of KINDS[v.kind].say || []) if (sayFits(sy, e, v)) runSay(sy, e, { kind: "visitor", o: v });
    }
    function sayFits(sy, e, o) {
      if (sy.at !== e.ev) return false;
      if (sy.elem && sy.elem !== e.elem) return false;
      const me = e.mob === o || e.v === o || e.boss === o || e.item === o;
      if (sy.self && !me) return false;
      if (sy.other && me) return false;
      if (sy.nth && (!o.hits || o.hits % sy.nth)) return false;
      if (sy.tag && sy.tag !== e.tag) return false;
      return true;
    }
    // 战绩：本层的小怪、道具、首领各记一笔。自己是这件事的主角记 ev，在场记 f:ev；反应记 rx:id
    // 部下的战绩和转职记在种类上（合成、换件都不丢）；道具、层主记在自己身上
    const isMobObj = o => !!(o && MOBS[o.id] && !ITEMS[o.id] && !BOSSES[o.id]);
    const recHolder = o => isMobObj(o) ? ((S.mrec ??= {})[o.id] ??= {}) : (o.rec ??= {});
    const recAdd = (o, k, n) => { if (o) { const r = recHolder(o); r[k] = (r[k] || 0) + (n ?? 1); } };
    function record(e, fl) {
      const tick = (o, k) => recAdd(o, k);
      const key = e.ev === "hit" ? null : e.ev;
      if (!key) return;
      const seen = new Set();
      for (const uid of fl.mobs) { const m = uid && findMob(uid); if (!m) continue; const o = ownMob(m); if (e.mob === m) tick(o, key); else if (!seen.has(o.id)) tick(o, "f:" + key); seen.add(o.id); }
      for (const uid of fl.items) tick(uid && findItem(uid), "f:" + key);
      const b = fl.boss && findBoss(fl.boss); if (b) tick(b, (e.boss === b ? "" : "f:") + key);
      // 首领经验：全塔每倒下或逃跑一个冒险者，在场的首领各 +1，替补 +1/3（换人不用从头练）
      if (key === "down" || key === "flee") {
        const on = new Set(S.floors.map(f => f.boss).filter(Boolean));
        for (const x of S.bosses) {
          if (x.lv >= B.boss_lv_max) continue;
          x.xp = (x.xp || 0) + (on.has(x.uid) ? 1 : B.boss_xp_bench);
          if (x.xp >= bossXpNeed(x)) { x.xp = 0; x.lv++; pushFx({ type: "levelup", kind: "boss", uid: x.uid }); }
        }
      }
    }
    const bossXpNeed = b => (B.boss_xp_lv || 25) * b.lv;
    function recordRx(fl, id) {
      if (!fl) return;
      const hs = new Set([...fl.mobs.map(u => u && ownMob(findMob(u))), ...fl.items.map(u => u && findItem(u)), fl.boss && findBoss(fl.boss)].filter(Boolean).map(recHolder));
      for (const r of hs) r["rx:" + id] = (r["rx:" + id] || 0) + 1;
    }
    const recOf = (o, need) => (o ? recHolder(ownMob(o)) : {})[need.key] || 0;
    // 形态：战绩到数就永久解锁，随时切换（不取舍）
    const formOpen = (m, f) => { if (!f.need) return true; const fs = MOBS[ownMob(m).id].forms || [], i = fs.indexOf(f); return (i <= 0 || formOpen(m, fs[i - 1])) && recOf(m, f.need) >= f.need.n; };
    function setForm(uid, id) {
      const m = findMob(uid) || (typeof uid === "string" && MOBS[uid] ? { id: uid } : null); if (!m) return { ok: false };
      S.mform ??= {};
      if (!id) { S.mform[m.id] = null; return { ok: true }; }
      const f = (MOBS[m.id].forms || []).find(x => x.id === id);
      if (!f || !formOpen(m, f)) return { ok: false };
      S.mform[m.id] = id; pushFx({ type: "form", uid, id });
      return { ok: true };
    }
    const whenOf = it => { const a = it.affixes.find(x => AFFIX[x.id] && AFFIX[x.id].at); return a ? AFFIX[a.id] : null; };
    // 小怪说哪几句：当前形态的句子（形态没写 say 就用本来的）
    const formIdOf = m => m && S.mform && S.mform[m.id];
    const formOf = m => m && formIdOf(m) && (MOBS[m.id].forms || []).find(f => f.id === formIdOf(m)) || null;
    // 小怪说哪几句：本相或形态那一句 + 稀有度对应的固有词条（精良、稀有、传说各不一样）
    const mobInnate = m => { m = ownMob(m); const r = mobRar(m); return B.innate_stack ? (MOBS[m.id].innate || []).slice(0, r).flat() : (r > 0 && (MOBS[m.id].innate || [])[r - 1]) || []; };
    // 普通稀有度的部下不带句子，只有攻击；精良起才有本职那一句（开局只有普通战斗）
    const mobSays = m => { m = ownMob(m); if (B.n_mob_say === false && mobRar(m) === 0 && !formOf(m)) return []; return ((formOf(m) && formOf(m).say) || MOBS[m.id].say || []).concat(mobInnate(m)); };
    // 首领说哪几句：技能（觉醒到哪一档就用那一档的）+ 天赋解锁的第二技能
    const awTier = b => B.aw_souls ? Math.min(b.aw || 0, (BOSSES[b.id].aw || []).filter(a => b.lv >= a.lv).length) : (BOSSES[b.id].aw || []).filter(a => b.lv >= a.lv).length;
    const awOf = b => (BOSSES[b.id].aw || [])[awTier(b) - 1] || null;
    const awCost = b => { if (!featOpen("awaken")) return null; const i = b.aw || 0, a = (BOSSES[b.id].aw || [])[i]; return a && b.lv >= a.lv ? B.aw_souls[i] : null; };
    function awaken(uid) { const b = findBoss(uid), c = b && awCost(b); if (c == null || (S.souls || 0) < c) return { ok: false }; S.souls -= c; b.aw = (b.aw || 0) + 1; if (b.revive <= 0) b.hp = bossMax(b).hp; pushFx({ type: "awaken", uid, n: b.aw }); return { ok: true }; }
    function bossSays(b) {
      const d = BOSSES[b.id], a = awOf(b);
      const sk = (a && a.say) || d.say || [];
      const s2 = btLv(b, "skill2") > 0 ? (d.skill2.say || []) : [];
      return sk.concat(s2);
    }
    // 句子：对谁（who）、条件（if 读标签）、做什么（do，和道具的 fx 同一套写法）
    // 句子按事件多常见定档：常见的打折，少见的放大（balance.say_w，“自己”的事件另有一档）
    const sayW = sy => { const w = B.say_w || {}; return (sy.self && w[sy.at + "_self"]) || w[sy.at] || 1; };
    function runSay(sy, e, who) {
      const fi = e.fi;
      const here = S.visitors.filter(v => !v.done && v.fi === fi && v.entered);
      let tg = sy.who === "all" ? here : sy.who === "fight" ? fighters(fi) : sy.who === "by" ? (e.by && !e.by.done ? [e.by] : [])
        : sy.who === "party" ? here.filter(v => who.o && v.party === who.o.party) : sy.who === "self" ? [who.o] : (e.v && !e.v.done ? [e.v] : []);
      if (sy.if) tg = tg.filter(v => has(v, sy.if));
      if (!tg.length) { ST('say0:' + who.kind + ':' + sy.at); return; }
      ST('say:' + who.kind + ':' + sy.at); ST('sayT:' + who.kind + ':' + sy.at, tg.length);
      let sc = 1, unit = pw(), pk = 1, w = sayW(sy);
      if (who.kind === "mob") {
        const lord = S.floors[fi].boss && findBoss(S.floors[fi].boss);
        unit = mobMax(who.o).atk * (1 + btK(lord, "mob_atk"));
        if (sy.at === "rise") w *= 1 + btK(lord, "rise_x");
        const o = ownMob(who.o), fs = MOBS[o.id].forms || [], k = formIdOf(o) ? fs.findIndex(f => f.id === formIdOf(o)) + 1 : 0; w *= 1 + (B.form_step || 0) * k;
      } else if (who.kind === "item") { pk = itemSc(who.o); }
      else if (who.kind === "boss") { const bm = bossMax(who.o); unit = bm.atk * B.boss_skill_k; pk = bm.pow; }
      else if (who.kind === "visitor") w = 1;
      sc = pk * w;
      const gsc = w * (who.kind === "item" ? Math.sqrt(pk / ilvlMul(who.o)) : 1);
      const src = { kind: who.kind, uid: who.o && who.o.uid, si: who.si };
      for (const v of tg) {
        if (v.done) continue;
        runFx({ v, fi, sc, unit, pk, gsc, wt: w, e, src, item: who.kind === "item" ? who.o : null, say: true }, sy.do);
        if (v.traits) checkEnd(v, fi);  // “对自己”的句子目标是说话的首领或小怪，不按冒险者结算
      }
      if (sy.fx) pushFx(Object.assign({ fi, uid: src.uid }, sy.fx));
    }
    // 打出一下伤害（或上一种状态）就是一件事：反应行按 elem 接
    function react(ctx, on) {
      emit(on === "enter" ? "enter" : "hit", { fi: ctx.fi, v: ctx.v, elem: on, ctx });
    }
    function fireRx(ctx, r) {
      const v = ctx.v, s0 = powOf(ctx), dp = v.dp || {};
      const s = r.on === "enter" ? (dp.burn || s0) : s0;
      let mult = r.mult || 0;
      if (r.consume === "oil") v.st.oil = false;
      if (r.harm_per) { const p = v.st.poison; v.st.poison = 0; ST("dmg:rx:hp", harm(v, p * r.harm_per * Math.max(s, dp.poison || 0), "poison")); mult += p * (r.mult_per || 0); }
      if (r.harm) ST("dmg:rx:hp", harm(v, r.harm * s, null));
      if (r.harm_burn) ST("dmg:rx:hp", harm(v, (v.st.burn + (r.burn || 0)) * s, "fire"));
      if (r.burn) addStack(v, "burn", r.burn, s);
      if (r.all) for (const o of S.visitors) if (o !== v && !o.done && o.fi === ctx.fi && o.entered) { addStack(o, "burn", r.all, s); ST("dmg:rx:hp", harm(o, r.harm * s * 0.5, "fire")); }
      if (r.burn_all) for (const o of S.visitors) if (o !== v && !o.done && o.fi === ctx.fi && o.entered) addStack(o, "burn", r.burn_all, s);
      if (r.fear) ST("dmg:rx:sp", scare(v, r.fear * s));
      const fl = S.floors[ctx.fi], boss = fl && liveBoss(fl);
      // 首领加成写在数据里（bosses[].rx_bonus）：on 某种伤害的反应，或 fear 带惊吓的反应
      if (boss) for (const x of BOSSES[boss.id].rx_bonus || []) if ((x.on && x.on === r.on) || (x.fear && r.fear)) mult += x.mult * (1 + (B.rx_bonus_aw || 0) * awTier(boss));
      v.base += Math.round(v.bounty * (r.base || 0) * B.gold_k); v.mult += mult; v.rxN++; v.rxTot = (v.rxTot || 0) + 1;
      recordRx(fl, r.id); ST("rx:" + r.id);
      if (fl) for (const uid of fl.items) { const it = uid && findItem(uid), d = it && ITEMS[it.id]; if (d && d.grow && d.grow.on === r.id) it.bonus = r2((it.bonus || 0) + d.grow.v); }
      creditTo(v, ctx.src);
      // 道具装进钱袋的魔力，可以由下一件刃机关当场打落，即使来客随后逃走。
      const purse = v.purse;
      let spill = 0;
      if (r.id === "fumble" && ctx.item && purse && purse.uid !== ctx.item.uid) {
        spill = Math.min(v.base, purse.value);
        v.purse = null;
        v.base -= spill;
        S.magic += spill; S.totalMagic += spill;
        S.recent.push({ t: S.time, m: spill });
        const source = findItem(purse.uid);
        const assisted = source ? Math.floor(spill / 2) : 0;
        if (source) source.earned += assisted;
        ctx.item.earned += spill - assisted;
      }
      pushFx({ type: "react", fi: ctx.fi, vid: v.id, rid: r.id, mult: r2(mult), spill,
        fromFi: spill ? purse.fi : null, fromSlot: spill ? purse.si : null });
      // 共鸣：本层起反应时，带共鸣的道具对他再出手一次（每层最多 3 次）
      if (fl) fl.items.forEach((uid, si) => {
        const it = uid && findItem(uid);
        if (!it || !hasSp(it, "resonance") || v.resN >= 3 || v.done) return;
        v.resN++;
        runItem(v, ctx.fi, it, si, true);
      });
      checkEnd(v, ctx.fi);
    }
    function floorHas(fl, special) { return fl.items.some(uid => { const it = uid && findItem(uid); return it && hasSp(it, special); }); }

    function runFx(ctx, list) {
      for (const op of list || []) {
        const v = ctx.v;
        if (v.done) return;
        if (op.if) { runFx(ctx, has(v, op.if) ? op.then : op.else); continue; }
        if (op.hit) {
          // 城主技能按地区的基准血量打，不跟悬赏涨，免得替小怪把人打死
          if (op.pct) { const ref = (op.hit === "dark" ? REF_SP : REF_HP) * pw(); hit(ctx, op.hit, ref * op.pct / ctx.sc); }
          else hit(ctx, op.hit, op.n * (MONEY[op.hit] ? 1 : ctx.unit || 1));
          continue;
        }
        if (op.base_x && once(v, ctx, "bx")) { v.base = Math.round(v.base * op.base_x); creditTo(v, ctx.src); }
        if (op.base) v.base += gold(op.base * ctx.sc);
        // 倍率每件道具每层只给一次（重复出手只加伤害），品质按开方算
        if (op.mult) {
          const key = ctx.src.kind + ":" + ctx.src.uid + (ctx.rep || "");
          if (!v.multGot[key]) { v.multGot[key] = 1; v.mult += op.mult * (ctx.gsc ?? 1); creditTo(v, ctx.src); }
        }
        if (op.bonus && ctx.item) {
          const b = ctx.item.bonus || 0;
          if (op.bonus === "base") v.base += gold(b);
          else if (op.bonus === "mult") v.mult += b;
          else if (op.bonus === "fear") scare(v, b * pw());
        }
        // 读标签不积分：目标身上每层燃烧给一点倍率，每件每人每层一次
        if (op.mult_per_burn && v.st.burn && once(v, ctx, "mpb")) { v.mult += op.mult_per_burn * v.st.burn * (ctx.gsc ?? 1); creditTo(v, ctx.src); }
        if (op.fear_per_burn) { scare(v, v.st.burn * op.fear_per_burn * ctx.sc * pw()); react(ctx, "dark"); }
        if (op.double_poison) addPoison(v, Math.min(op.double_poison, v.st.poison), powOf(ctx));
        if (op.tag) addTag(ctx, op.tag, Math.max(1, Math.round((op.n || 1) * (ctx.wt ?? 1))));
        if (op.emit && ctx.e) emit(op.emit, Object.assign({}, ctx.e, { ev: undefined }));
        if (op.heal) { const k = op.heal === "sp" ? "sp" : "hp"; v[k] = Math.min(v[k + "Max"], v[k] + Math.round(v[k + "Max"] * (op.n || 0.1))); emit("heal", { fi: ctx.fi, v }); }
        if (op.raise) raiseMob(ctx.fi, op.raise);
        if (op.items_again) itemsFx(v, ctx.fi, true, "+", op.items_again);
      }
    }
    // 条件符文：满足一条乘一次；点了天赋“且”，同时满足两条以上再乘一次
    function condSc(v, fi, affixes) {
      let sc = 1, n = 0;
      for (const a of affixes) { const A = AFFIX[a.id]; if ((A.slot === "if" && has(v, A.cond)) || (A.slot === "pair" && pairOn(fi, a))) { sc *= a.v; n++; } }
      if (n >= 2 && unlocked("syn_and")) { sc *= B.syn_and_x ?? 1.5; ST("syn:and"); }
      return sc;
    }
    // 道具出手：底版句 + 词缀句
    function runItem(v, fi, it, si, again, wx, rep) {
      const d = ITEMS[it.id];
      let sc = itemSc(it);
      sc *= condSc(v, fi, it.affixes);
      const base = itemSc(it), cond = sc / base; sc *= (wx || 1);
      const ctx = { v, fi, sc, unit: pw(), pk: base, gsc: Math.sqrt(base / ilvlMul(it)) * cond * (wx || 1), wt: wx || 1, rep, item: it, src: { kind: "item", uid: it.uid, si }, gilded: hasSp(it, "gilded") };
      it.trig++;
      (v.seen = v.seen || []).push(it.uid);
      runFx(ctx, d.fx);
      for (const a of it.affixes) { const A = AFFIX[a.id]; if (A.slot === "do" && !v.done) hit(ctx, A.op.hit, a.v * (MONEY[A.op.hit] ? 1 : pw())); }
      const sp = it.affixes.find(a => a.id === "splash");
      if (sp && !again) for (const o of S.visitors) if (o !== v && !o.done && o.fi === fi && o.entered) runFx(Object.assign({}, ctx, { v: o, sc: sc * sp.v }), d.fx);
      checkEnd(v, fi);
    }
    // 道具触发冷却：出手一次后要等一会儿才能再打下一个人（局内秒）
    const itemCd = it => (ITEMS[it.id].cd ?? B.item_cd_s ?? 0);
    const itemReady = it => !(it.cdT > 0);
    function itemsFx(v, fi, again, rep, wx) {
      const fl = S.floors[fi];
      let skipped = false;
      fl.items.forEach((uid, si) => {
        const it = uid && findItem(uid);
        if (!it || v.done) return;
        if (!again && !skipped && resisted(v, "wary") && !hasSp(it, "decoy")) { skipped = true; pushFx({ type: "skip", fi, si, vid: v.id }); return; }
        runItem(v, fi, it, si, again, wx || 1, rep);
      });
    }
    // 道具是定时的群体效果：冷却好了、本层有人，就对本层所有人出手一次
    // 另外带“每隔”词缀的道具多一个计时器
    function itemTimers(fi, dt) {
      const fl = S.floors[fi];
      const here = S.visitors.filter(v => !v.done && v.fi === fi && v.entered);
      fl.items.forEach((uid, si) => {
        const it = uid && findItem(uid);
        if (!it) return;
        if (it.cdT > 0) it.cdT = Math.max(0, it.cdT - dt);
        if (!ITEMS[it.id].fx && (ITEMS[it.id].say || []).some(x => x.at === "pulse") && !(it.cdT > 0) && here.length) { it.cdT = itemCd(it); emit("pulse", { fi, item: it }); return; }
        if (!ITEMS[it.id].fx || whenOf(it)) return;
        if (!(it.cdT > 0) && here.length) {
          it.cdT = itemCd(it);
          for (const v of here) if (!v.done) { if (resisted(v, "wary") && !hasSp(it, "decoy") && !v.waryUsed) { v.waryUsed = true; pushFx({ type: "skip", fi, si, vid: v.id }); continue; } runItem(v, fi, it, si, false); }
        }
      });
      fl.items.forEach((uid, si) => {
        const it = uid && findItem(uid);
        const a = it && it.affixes.find(x => x.id === "every");
        if (!a) return;
        it.everyT = (it.everyT ?? a.v) - dt;
        if (it.everyT > 0) return;
        it.everyT = a.v;
        for (const v of S.visitors) if (!v.done && v.fi === fi && v.entered) runItem(v, fi, it, si, true);
      });
    }

    // Snapshots at crossings include the last hit even when a whole fight fits in one frame.
    function raidSnapshot(v, fi, phase) {
      if (v.isRaid) pushFx({type:"raid_snapshot", party:v.party, vid:v.id, fi, phase,
        hp:v.hp, sp:v.sp, hpMax:v.hpMax, spMax:v.spMax});
    }
    function enterFloor(v, fi) {
      raidSnapshot(v, fi, "enter");
      const fl = S.floors[fi];
      v.rx = {}; v.resN = 0; v.multGot = {}; v.entered = true; v.t0 ??= S.time;
      emit("enter", { fi, v, ctx: { v, fi, sc: 1, src: { kind: "enter", uid: 0 } } });
      if (fl.remains > 0) { fl.remains--; harm(v, v.hpMax * 0.1, null); pushFx({ type: "remains", fi, vid: v.id }); }
      if (!v.done) runActs(v, "v", fi, "enter");
      checkEnd(v, fi);
    }

    function settle(v, fi) {
      if (v.done) return;
      const dead = v.hp <= 0, fled = v.sp <= 0;
      let end = "escaped", fin = 0;
      // 崩解：一条见底时另一条也只剩四分之一以下
      if ((dead && v.sp * 4 <= v.spMax) || (fled && v.hp * 4 <= v.hpMax)) { end = "dual"; fin = B.finish_dual_mult; }
      else if (dead) { end = "dead"; fin = B.finish_dead_mult; }
      else if (fled) { end = "fled"; fin = B.finish_fled_mult; }
      // 倒在这层时，这层还没碰到他的道具各结一次：道具管“每人值多少”，杀得快不吃亏
      if (end !== "escaped" && S.floors[fi]) {
        v.settling = true;
        S.floors[fi].items.forEach((uid, si) => { const it = uid && findItem(uid); if (it && !(v.seen || []).includes(uid)) runItem(v, fi, it, si, true); });
        v.settling = false;
      }
      if (end === "dual") for (const r of RX_BY_ON.finish || []) { v.base += Math.round(v.bounty * (r.base || 0) * B.gold_k); v.mult += r.mult || 0; pushFx({ type: "react", fi, vid: v.id, rid: r.id, mult: r.mult || 0 }); }
      // 降服：生命和士气一起打空的人留下当俘虏（开商道后），赏金照给
      if (end === "dual" && capture(v)) end = "captured";
      v.done = true; v.end = end; if (!v.traits) ST("BUG:settle_nonvisitor"); else { ST("end:" + end); ST("endfi:" + end + ":" + fi); ST("life", S.time - (v.t0 || S.time)); }
      let gained = 0;
      if (end !== "escaped") {
        // 跨层倍率：按这人一路起过几次反应算（封顶），不按活过几层，杀得快不吃亏
        const cross = 1 + B.cross_rx_step * Math.min(B.cross_rx_cap, v.rxTot || 0);
        const full = Math.max(1, Math.round((v.bounty + v.base) * (1 + v.mult) * cross * fin * (1 + goalBonus(v.region)) * magicMult()));
        // 先到手一部分，整队拦下再补齐（讨伐队直接全给）
        ST("inc:bounty", v.bounty); ST("inc:base", v.base); ST("inc:multsum", v.mult); ST("inc:cross", cross); ST("inc:fin", fin); ST("inc:n"); ST("inc:full", full);
        gained = v.isRaid ? full : Math.max(1, Math.round(full * B.party_hold_k));
        v.held = full - gained;
        S.magic += gained; S.totalMagic += gained;
        S.recent.push({ t: S.time, m: gained });
        { const sp = new Set(); for (const c of v.credit) { const [k, u] = c.split(":"); if (k === "mob") { const o = ownMob(findMob(+u)); if (o && !sp.has(o.id)) { sp.add(o.id); recAdd(o, "part"); } } } }
        const share = v.credit.length ? gained / v.credit.length : 0;
        for (const c of v.credit) {
          const [k, u] = c.split(":"), uid = +u;
          const o = k === "item" ? findItem(uid) : k === "mob" ? findMob(uid) : k === "boss" ? findBoss(uid) : null;
          if (o) o.earned = Math.round((o.earned || 0) + share);
        }
        const g = (S.goals[v.region] = S.goals[v.region] || {});
        const before = goalTier(v.region, v.kind);
        g[v.kind] = (g[v.kind] || 0) + 1;
        if (goalTier(v.region, v.kind) > before) pushFx({ type: "goal", region: v.region, kind: v.kind, tier: before + 1 });
        if (fled) S.flees++; else S.kills++;
        const fl = S.floors[fi];
        if (fl) {
          if (dead && floorHas(fl, "remains")) fl.remains = Math.min(3, fl.remains + 1);
          for (const uid of fl.items) {
            const it = uid && findItem(uid), d = it && ITEMS[it.id];
            if (d && d.grow && ((d.grow.on === "dead" && dead) || (d.grow.on === "fled" && fled))) it.bonus = r2((it.bonus || 0) + d.grow.v);
          }
        }
      } else S.escapes++;
      v.gained = gained;
      raidSnapshot(v, fi, end === "escaped" ? "pass" : "stop");
      pushFx({ type: "settle", fi, vid: v.id, kind: v.kind, end, gained, raid: v.isRaid, mult: r2((1 + v.mult) * fin) });
      if (end !== "escaped") {
        emit(dead ? "down" : "flee", { fi, v, who: v });
        for (const o of theirsHere(fi)) runActs(o, "v", fi, "ally_down");
      }
    }
    // ---------- 牢房：降服的人关在这里，花魔石收编或放掉换赎金 ----------
    // 功能开关（#646）：tower.json 的 feats 写每样功能什么时候露出来。开过就记在存档里，不再收回
    const FEATS = DATA.feats || {};
    function featCond(c) {
      if (!c) return true;
      if (c.time != null && S.time < c.time) return false;
      if (c.packs != null && (S.packsGot || 0) < c.packs) return false;
      if (c.gold != null && (S.totalMagic || 0) < c.gold) return false;
      if (c.region && !S.open.includes(c.region)) return false;
      if (c.heat && heatMaxOf(c.heat[0]) < c.heat[1]) return false;
      if (c.rune && !(nodeLv(c.rune) > 0)) return false;
      return true;
    }
    const featOpen = id => !FEATS[id] || !!(S.feats && S.feats[id]);
    function checkFeats(quiet) {
      S.feats ??= {};
      for (const id in FEATS) if (!S.feats[id] && featCond(FEATS[id])) { S.feats[id] = 1; if (!quiet) pushFx({ type: "feat", id }); }
    }
    const captureOpen = () => !!B.capture_unlock && S.open.includes(B.capture_unlock);
    const leaderOpen = () => !!B.leader_unlock && S.open.includes(B.leader_unlock);
    const jailCap = () => captureOpen() ? (B.jail_cap || 1) + runeLv("jail") : 0;
    function capture(v) {
      if (!captureOpen() || (v.leader && !leaderOpen())) return false;
      S.jail ??= [];
      if (S.jail.length >= jailCap()) { ST("jail_full"); pushFx({ type: "jail_full", vid: v.id, kind: v.kind }); return false; }
      const hero = v.leader && heroOf(v.kind);
      // 保留来袭时的身份。牢房、部下和层主各自使用新的 uid。
      const e = { id: S.uidSeq++, visitorId: v.id, kind: v.kind, rar: v.rar || 0, nm: v.nm, ilvl: ilvlAt(v.region, v.isRaid), bounty: v.bounty, region: v.region, leader: !!hero, lv: hero ? (B.leader_lv || [])[regionIdx(v.region)] || 1 : 0 };
      S.jail.push(e); ST("capture");
      pushFx({ type: "capture", vid: v.id, kind: v.kind, rar: e.rar, nm: e.nm, leader: e.leader });
      return true;
    }
    const findJail = id => (S.jail || []).find(e => e.id === id) || null;
    const canRecruitKind = kind => recruitable(KINDS[kind]);
    const recruitCost = e => e && canRecruitKind(e.kind) ? Math.round(e.bounty * (B.recruit_x || [10])[e.rar || 0]) : null;
    const ransomOf = e => e ? Math.round(e.bounty * (B.ransom_k || 1) * magicMult()) : 0;
    function recruit(id) {
      const e = findJail(id), c = recruitCost(e);
      if (c == null || S.magic < c) return { ok: false };
      S.magic -= c; S.jail = S.jail.filter(x => x !== e); ST("recruit");
      if (e.leader) {
        const h = heroOf(e.kind), dup = S.bosses.find(b => b.id === h.id);
        if (dup) { S.souls = (S.souls || 0) + (B.boss_feed_souls || 2); pushFx({ type: "recruit", kind: "soul", id: h.id, uid: dup.uid }); return { ok: true, kind: "soul", uid: dup.uid }; }
        const b = newBoss(h.id); b.lv = e.lv || 1; b.nm = e.nm; b.visitorId = e.visitorId ?? e.id; b.hp = bossMax(b).hp; b.isNew = true; S.bosses.push(b);
        pushFx({ type: "recruit", kind: "boss", id: h.id, uid: b.uid });
        return { ok: true, kind: "boss", uid: b.uid };
      }
      const m = newMob(e.kind, e.rar, []); m.ilvl = e.ilvl || 1; m.nm = e.nm; m.visitorId = e.visitorId ?? e.id; m.hp = mobMax(m).hp; m.isNew = true; S.mobs.push(m);
      pushFx({ type: "recruit", kind: "mob", id: e.kind, uid: m.uid });
      return { ok: true, kind: "mob", uid: m.uid };
    }
    function release(id) {
      const e = findJail(id); if (!e) return { ok: false };
      const g = ransomOf(e);
      S.jail = S.jail.filter(x => x !== e); S.magic += g; S.totalMagic += g; S.recent.push({ t: S.time, m: g }); ST("ransom");
      pushFx({ type: "ransom", kind: e.kind, n: g });
      return { ok: true, magic: g };
    }
    function checkEnd(v, fi) {
      if (v.done || v.settling || (v.hp > 0 && v.sp > 0)) return;
      // 回头路：在这层被吓跑、生命还在的人掉头，把上一层再走一遍（每人一次）
      if (v.sp <= 0 && v.hp > 0 && fi > 0 && !v.backed && S.floors[fi] && floorHas(S.floors[fi], "backtrack")) {
        raidSnapshot(v, fi, "stop");
        v.backed = true; v.sp = Math.round(v.spMax * 0.3); v.fi = fi - 1; v.progress = 0; v.entered = false; v.state = "walk"; v.fightT = 0;
        pushFx({ type: "backtrack", fi, vid: v.id });
        return;
      }
      settle(v, fi);
    }
    function goalTier(rid, kind) { const n = (S.goals[rid] || {})[kind] || 0; return B.goal_tiers.filter(x => n >= x).length; }
    function goalBonus(rid) { const g = S.goals[rid] || {}; let t = 0; for (const k in g) t += B.goal_tiers.filter(x => g[k] >= x).length; return t * B.goal_bonus; }

    // ---------- 战斗 ----------
    function liveMobs(fl) { return fl.mobs.map(u => u && findMob(u)).filter(m => m && m.revive <= 0); }
    function liveBoss(fl) { const b = fl.boss && findBoss(fl.boss); return b && b.revive <= 0 ? b : null; }
    function floorClear(fl) { return !liveMobs(fl).length && !liveBoss(fl); }
    function fighters(fi) { return S.visitors.filter(v => !v.done && v.fi === fi && v.state === "fight"); }
    // 嘲讽：对方优先打他（冒险者、收编的部下一样）
    const tauntOn = o => !!(o && KINDS[o.kind || (MOBS[o.id] && MOBS[o.id].from)] || {}).taunt;
    function frontVisitor(fi) {
      const fs = fighters(fi);
      if (!fs.length) return null;
      return fs.find(tauntOn) || fs[0];
    }
    // ---------- 技能句子（两边通用）----------
    // 一句 = 时机 at（every 每隔 s 秒 / enter 登场 / strike 攻击时 / ally_down 同伴倒下）+ 对谁 who + 做什么 do。
    // 对谁只用相对说法：self 自身、ally 本层同伴、foe 对方全体、front 对方最前、last 对方最后、top 对方生命最高、lord 对方首领。
    // 同一句放在冒险者身上打部下，收编后打冒险者。side：v 冒险者，o 我方（部下、层主）
    const kindRow = o => o.kind ? KINDS[o.kind] : (MOBS[o.id] && MOBS[o.id].from ? KINDS[MOBS[o.id].from] : null);
    const unitRar = (o, side) => side === "v" ? (o.rar || 0) : BOSSES[o.id] ? 0 : mobRar(ownMob(o));
    function actsOf(o, side) {
      if (side === "o" && BOSSES[o.id]) return BOSSES[o.id].act || [];
      const k = kindRow(o); if (!k) return [];
      const r = unitRar(o, side);
      return (k.act || []).concat((k.innate || []).slice(0, r).flat());
    }
    const unitElem = (o, side) => side === "v" ? (KINDS[o.kind].elem || "blade") : BOSSES[o.id] ? BOSSES[o.id].elem : MOBS[ownMob(o).id].elem;
    function unitAtk(o, side, fi) {
      if (side === "v") return o.atk;
      if (BOSSES[o.id]) return bossMax(o).atk;
      return mobMax(o).atk * (1 + btK(S.floors[fi] && S.floors[fi].boss && findBoss(S.floors[fi].boss), "mob_atk"));
    }
    const oursLive = fi => { const fl = S.floors[fi]; return fl ? [...liveMobs(fl), liveBoss(fl)].filter(Boolean) : []; };
    const theirsHere = fi => S.visitors.filter(v => !v.done && v.fi === fi && v.entered);
    function actWho(who, o, side, fi) {
      const foes = side === "v" ? oursLive(fi) : theirsHere(fi);
      if (who === "self") return [o];
      if (who === "ally") return side === "v" ? theirsHere(fi) : oursLive(fi);
      if (who === "foe") return foes;
      if (!foes.length) return [];
      if (who === "last") return [foes[foes.length - 1]];
      if (who === "top") return [foes.slice().sort((a, b) => b.hp - a.hp)[0]];
      if (who === "lord") { const l = side === "v" ? liveBoss(S.floors[fi]) : foes.find(v => v.leader); return [l || foes[0]]; }
      return [side === "v" ? (foes.find(tauntOn) || foes[0]) : (frontVisitor(fi) || foes[0])];
    }
    const maxHpOf = (o, side) => side === "v" ? o.hpMax : BOSSES[o.id] ? bossMax(o).hp : mobMax(o).hp;
    function runActs(o, side, fi, at, only) {
      for (const a of only ? [only] : actsOf(o, side)) {
        if (a.at !== at) continue;
        const atk = unitAtk(o, side, fi);
        let any = false;
        for (const tg of actWho(a.who, o, side, fi)) {
          if (!tg || (side === "v" && o.done)) continue;
          for (const op of a.do) {
            if (op.hit) {
              const elem = op.hit === "own" ? unitElem(o, side) : op.hit, n = atk * (op.x || 1);
              if (tg === o) continue;
              if (side === "v") hurtOurs(tg, n, elem, !!BOSSES[tg.id], fi, o);
              else if (!tg.done) { hit({ v: tg, fi, sc: 1, armor: true, unit: atk, src: { kind: BOSSES[o.id] ? "boss" : "mob", uid: o.uid } }, elem, n); checkEnd(tg, fi); }
              any = true;
            } else if (op.heal) {
              const tside = tg.kind ? "v" : "o";
              if (op.heal === "sp") { if (tside === "v" && !tg.done) { tg.sp = Math.min(tg.spMax, tg.sp + Math.round(tg.spMax * (op.n || 0.1))); any = true; } continue; }  // 我方士气先不生效
              const amt = Math.round(op.atk ? atk * op.atk : maxHpOf(tg, tside) * (op.n || 0.1));
              if (tside === "v") { if (tg.done) continue; tg.hp = Math.min(tg.hpMax, tg.hp + amt); emit("heal", { fi, v: tg }); }
              else if (tg.revive <= 0) tg.hp = Math.min(maxHpOf(tg, tside), tg.hp + amt);
              any = true;
            } else if (op.haste) { tg.hasteT = op.s || 6; tg.hasteX = 1 + op.haste; any = true; }
            else if (op.self_burn && side === "v") addStack(o, "burn", op.self_burn, pw());
          }
        }
        if (any) { ST("act:" + side + ":" + at); if (a.id && side === "v") pushFx({ type: "vskill", fi, vid: o.id, id: a.id }); }
      }
    }
    // 每隔几秒的句子：本层有对手才计时
    function tickActs(o, side, fi, dt) {
      if (o.hasteT > 0) o.hasteT -= dt;
      const list = actsOf(o, side);
      for (let i = 0; i < list.length; i++) {
        const a = list[i]; if (a.at !== "every") continue;
        o.actT ??= {};
        o.actT[i] = (o.actT[i] ?? a.s * 0.5) - dt;
        if (o.actT[i] <= 0) { o.actT[i] += a.s; runActs(o, side, fi, "every", a); }
      }
    }
    const aspdOf = (o, base) => o.hasteT > 0 ? base / (o.hasteX || 1) : base;
    // 我方挨打：护甲减物理伤害，抗性减半（写在部下、层主那一行）；倒下后计复活
    function hurtOurs(tgt, n, elem, isBoss, fi, by) {
      if (!tgt || tgt.revive > 0) return;
      const d = isBoss ? BOSSES[tgt.id] : MOBS[ownMob(tgt).id];
      if (elem === "blade") n *= 1 - ((B.armor_pct || [])[d.armor || 0] || 0);
      if ((d.traits || []).includes("res_" + elem)) n *= 0.5;
      tgt.hp -= Math.max(1, Math.round(n));
      if (tgt.hp > 0) return;
      tgt.hp = 0;
      const lordK = S.floors[fi] && S.floors[fi].boss && findBoss(S.floors[fi].boss);
      tgt.revive = isBoss ? B.boss_revive_s * reviveMul() * Math.max(0.2, 1 - btK(tgt, "revive"))
        : B.mob_revive_s * reviveMul() * ((formOf(ownMob(tgt)) && formOf(ownMob(tgt)).revive) || MOBS[tgt.id].revive || 1) * Math.max(0.2, 1 - btK(lordK, "mob_revive"));
      tgt.reviveMax = tgt.revive;
      ST(isBoss ? "bossdown" : "mobdown"); pushFx({ type: isBoss ? "boss_down" : "mob_down", fi, uid: tgt.uid });
      if (!isBoss) emit("mdown", { fi, mob: tgt, by });
      for (const o of oursLive(fi)) runActs(o, "o", fi, "ally_down");
    }
    function mobAttack(m, fi, echo) {
      const d = MOBS[m.id], mx = mobMax(m);
      const aim = (kindRow(ownMob(m)) || {}).aim;
      const v = aim === "top" ? fighters(fi).sort((a, b) => b.hp - a.hp)[0] : frontVisitor(fi);
      if (!v) return;
      m.hits++;
      const n = mx.atk * (1 + btK(S.floors[fi].boss && findBoss(S.floors[fi].boss), "mob_atk"));
      const src = { kind: "mob", uid: m.uid };
      let sc = 1;
      const own = ownMob(m);
      sc *= condSc(v, fi, own.affixes || []);
      const ctx = { v, fi, sc, armor: true, src, unit: n };
      hit(ctx, d.elem, n);
      if (v.hp <= 0 && !v.killBy) { v.killBy = m.uid; recAdd(own, "kill"); }
      for (const a of own.affixes || []) { const A = AFFIX[a.id]; if (A.slot === "do" && !v.done) hit({ v, fi, sc, src, unit: n * B.mob_glyph_k, gsc: sc }, A.op.hit, a.v * (MONEY[A.op.hit] ? 1 : n * B.mob_glyph_k)); }
      const sp = (own.affixes || []).find(a => a.id === "splash");
      if (sp) for (const o of fighters(fi)) if (o !== v && !o.done) hit({ v: o, fi, sc: sc * sp.v, armor: true, src, unit: n }, d.elem, n);
      const nth = (mobSays(m).find(x => x.at === "strike" && x.nth && m.hits % x.nth === 0));
      pushFx({ type: "mob_atk", fi, uid: m.uid, vid: v.id, skill: nth ? d.skill.id : null });
      emit("strike", { fi, v, mob: m });
      runActs(m, "o", fi, "strike");
      // 天赋“呼应”：插了符文的部下每打几下，本层另一个部下跟着出手一次（跟着出手的不再引出呼应）
      if (unlocked("syn_ally") && !echo && (own.affixes || []).some(isSocket) && m.hits % (B.syn_ally_nth ?? 3) === 0 && !v.done) {
        const fl = S.floors[fi], mates = fl.mobs.map(u => u && findMob(u)).filter(o => o && o !== m && o.revive <= 0);
        if (mates.length) { const o = pick(mates); ST("syn:ally"); pushFx({ type: "ally_echo", fi, uid: m.uid, to: o.uid }); mobAttack(o, fi, true); }
      }
      checkEnd(v, fi);
    }
    function bossAttack(b, fi) {
      const d = BOSSES[b.id], v = frontVisitor(fi);
      if (!v) return;
      hit({ v, fi, sc: 1, armor: true, unit: bossMax(b).atk, src: { kind: "boss", uid: b.uid } }, d.elem, bossMax(b).atk);
      pushFx({ type: "boss_atk", fi, uid: b.uid, vid: v.id });
      emit("strike", { fi, v, boss: b });
      checkEnd(v, fi);
    }
    // 首领技能：冷却好了、本层有人，放一次（“施放”这件事，句子在 bosses[].say，觉醒后换 aw[].say）
    function bossSkill(b, fl, fi) {
      const here = S.visitors.filter(v => !v.done && v.fi === fi && v.entered);
      if (!here.length) return false;
      emit("cast", { fi, boss: b });
      pushFx({ type: "boss_skill", fi, uid: b.uid, id: BOSSES[b.id].skill.id });
      return true;
    }
    // 冒险者普攻：嘲讽的部下先挨打；“优先攻击对方生命最高的”（赏金猎人）挑最肉的
    function visitorAttack(v, fl, fi) {
      const ms = liveMobs(fl), bs = liveBoss(fl);
      const tgt = KINDS[v.kind].aim === "top" ? [...ms, bs].filter(Boolean).sort((a, b) => b.hp - a.hp)[0] : (ms.find(tauntOn) || ms[0] || bs);
      if (!tgt) return;
      const isBoss = tgt === bs, n = v.atk;
      pushFx({ type: "v_atk", fi, vid: v.id, uid: tgt.uid, boss: isBoss, n });
      hurtOurs(tgt, n, KINDS[v.kind].elem || "blade", isBoss, fi, v);
      runActs(v, "v", fi, "strike");
    }
    function moveOn(v) {
      emit("leave", { fi: v.fi, v });
      if (v.st.poison > 0) v.st.poison = Math.floor(v.st.poison / 2);
      if (v.st.burn > 0 && S.floors[v.fi] && floorHas(S.floors[v.fi], "selfburn")) v.st.burn = Math.min(8, v.st.burn * 2);
      if (resisted(v, "purify")) { v.st.burn = Math.floor(v.st.burn / 2); v.st.poison = Math.floor(v.st.poison / 2); }
      if (v.rxN > 0) v.trig++;
      v.st.hurtPrev = v.st.hurt;
      v.rxN = 0;
      if (v.fi + 1 >= S.floors.length) { settle(v, v.fi); pushFx({ type: "escape", vid: v.id }); return; }
      raidSnapshot(v, v.fi, "pass");
      v.fi++; v.progress = 0; v.entered = false; v.state = "walk"; v.fightT = 0;
      pushFx({ type: "down", vid: v.id, fi: v.fi });
    }

    function tickFloor(fi, dt) {
      const fl = S.floors[fi];
      const fb2 = boss2(liveBoss(fl)), rv = (fb2 && fb2.revive_x) || 1;
      const lord = fl.boss && findBoss(fl.boss);
      for (const uid of fl.mobs) { const m = uid && findMob(uid); if (m) m.floorAspdX = (fb2 && fb2.aspd_x) || 1; if (m && m.revive > 0) { m.revive -= dt * rv; if (m.revive <= 0) { m.revive = 0; m.hp = mobMax(m).hp; pushFx({ type: "revive", fi, uid }); emit("rise", { fi, mob: m }); runActs(m, "o", fi, "enter"); } } }
      // 回血：活着的小怪、首领每秒回最大生命的一定比例，打成持久战
      const mReg = (B.mob_regen || 0) + btK(lord, "mob_regen");
      for (const uid of fl.mobs) { const m = uid && findMob(uid); if (m && m.revive <= 0) { const mx = mobMax(m).hp; if (m.hp < mx) m.hp = Math.min(mx, m.hp + mx * mReg * dt); } }
      if (lord && lord.revive <= 0) { const mx = bossMax(lord).hp; if (lord.hp < mx) lord.hp = Math.min(mx, lord.hp + mx * ((B.boss_regen || 0) + btK(lord, "regen")) * dt); }
      const b = lord;
      if (b && b.revive > 0) { b.revive -= dt; if (b.revive <= 0) { b.revive = 0; b.hp = bossMax(b).hp; pushFx({ type: "revive", fi, uid: b.uid, boss: true }); } }
      const vs = S.visitors.filter(v => !v.done && v.fi === fi);
      if (!vs.length) { if (b) b.exposed = false; return; }
      itemTimers(fi, dt);
      // 首领一直放技能
      if (b && b.revive <= 0) {
        b.cd -= dt;
        if (b.cd <= 0) b.cd = bossSkill(b, fl, fi) ? bossMax(b).cd : 1;
      }
      const exposed = b && b.revive <= 0 && !liveMobs(fl).length && fighters(fi).length > 0;
      if (exposed) {
        if (!b.exposed) {
          b.exposed = true;
          const d = BOSSES[b.id];
          if (d.enter_sp) for (const v of fighters(fi)) { scare(v, v.spMax * d.enter_sp * bossMax(b).pow); checkEnd(v, fi); }
          pushFx({ type: "boss_enter", fi, uid: b.uid });
          emit("boss", { fi, boss: b });
        }
        b.atkT -= dt;
        if (b.atkT <= 0) { b.atkT = aspdOf(b, bossMax(b).aspd); bossAttack(b, fi); }
      } else if (b) b.exposed = false;
      if (b && b.revive <= 0) tickActs(b, "o", fi, dt);
      for (const m of liveMobs(fl)) {
        tickActs(m, "o", fi, dt);
        m.atkT -= dt;
        if (m.atkT <= 0) { m.atkT = aspdOf(m, mobMax(m).aspd); mobAttack(m, fi); }
      }
      for (const v of vs) {
        if (v.done) continue;
        if (v.state === "walk") {
          v.progress += dt / B.walk_s;
          if (!v.entered && v.progress >= 0.35) enterFloor(v, fi);
          if (!v.done && v.progress >= 1) { v.progress = 1; v.state = "fight"; }
          continue;
        }
        v.fightT += dt;
        tickActs(v, "v", fi, dt);
        if (v.done) continue;
        v.tickT -= dt;
        if (v.tickT <= 0) {
          v.tickT += B.tick_s;
          const dp = v.dp || {};
          const dot = v.st.poison + v.st.burn;
          if (dot > 0) { const dd = Math.max(1, Math.round((v.st.poison * (dp.poison || pw()) * (resisted(v, "res_poison") ? 0.5 : 1) + v.st.burn * (dp.burn || pw()) * (resisted(v, "res_fire") ? 0.5 : 1)) * B.dot_k)); ST("dmg:dot:" + (v.st.poison ? "poison" : "burn"), Math.min(v.hp, dd)); v.hp = Math.max(0, v.hp - dd); v.st.hurt = true; }
          checkEnd(v, fi);
          if (v.done) continue;
        }
        if (floorClear(fl)) { moveOn(v); continue; }
        v.atkT -= dt;
        if (v.atkT <= 0) { v.atkT = aspdOf(v, v.aspd); visitorAttack(v, fl, fi); }
      }
    }

    function castSkills(dt) {
      for (let i = 0; i < S.slots.length; i++) {
        const id = S.slots[i];
        if (!id) continue;
        S.skillCd[i] = (S.skillCd[i] ?? 0) - dt;
        if (S.skillCd[i] > 0) continue;
        let best = -1, bn = 0;
        S.floors.forEach((f, fi) => { const n = S.visitors.filter(v => !v.done && v.fi === fi && v.entered).length; if (n > bn) { bn = n; best = fi; } });
        if (best < 0) { S.skillCd[i] = 0; continue; }
        const d = SKILLS[id];
        for (const v of S.visitors.filter(v => !v.done && v.fi === best && v.entered)) { runFx({ v, fi: best, sc: 1, unit: pw(), src: { kind: "skill", uid: 0 } }, d.fx); checkEnd(v, best); }
        S.skillCd[i] = d.cd;
        pushFx({ type: "cast", fi: best, id, slot: i });
        // 镜像：带镜像道具的别的层也放一次
        S.floors.forEach((f, fi) => {
          if (fi === best || !floorHas(f, "mirror")) return;
          const here = S.visitors.filter(v => !v.done && v.fi === fi && v.entered);
          if (!here.length) return;
          for (const v of here) { runFx({ v, fi, sc: 1, unit: pw(), src: { kind: "skill", uid: 0 } }, d.fx); checkEnd(v, fi); }
          pushFx({ type: "cast", fi, id, slot: i, mirror: true });
        });
      }
    }

    // 宝箱等级：木 铜 银 金。本队有人崩解或倒在 B2 以下，银金更容易；连拦多队及符文再加；保底
    function rollTier(vs) {
      const w = B.pack_tier_w.slice();
      const good = (vs || []).filter(v => v.end === "dual" || v.end === "captured" || (v.end !== "escaped" && v.fi >= 1)).length;
      let k = Math.min(B.pack_tier_boost_cap, Math.pow(B.pack_tier_boost, good)) * packLuckMult();
      if ((S.streak || 0) >= B.pack_streak_n) k *= B.pack_streak_boost;
      w[2] *= k; w[3] *= k;
      let tier = 0, r = rng() * w.reduce((a, b) => a + b, 0);
      for (let i = 0; i < w.length; i++) { r -= w[i]; if (r <= 0) { tier = i; break; } }
      if ((S.woodRun || 0) >= B.pack_pity_wood && tier === 0) tier = 1;
      if ((S.noGold || 0) >= B.pack_pity_gold) tier = 3;
      S.woodRun = tier === 0 ? (S.woodRun || 0) + 1 : 0;
      S.noGold = tier === 3 ? 0 : (S.noGold || 0) + 1;
      return tier;
    }
    function setAutoOpen(on) { S.autoOpenOn = !!on; return { ok: true }; }
    // 自动分解：开关 + 档位（分解到哪个稀有度为止，不超过符文给的上限）
    const autoScrapCap = () => runeLv("auto_scrap") - 1;
    function setAutoScrap(on, maxRar) {
      S.autoScrapOn = !!on;
      if (maxRar != null) S.autoScrapRar = Math.max(0, Math.min(3, maxRar | 0));
      return { ok: true, max: autoScrapMax() };
    }
    function autoScrapMax() {
      if (!S.autoScrapOn || autoScrapCap() < 0) return -1;
      return Math.min(autoScrapCap(), S.autoScrapRar ?? autoScrapCap());
    }
    function shouldAutoOpen(pk) {
      if (pk.raid || !S.autoOpenOn) return false;
      const lv = runeLv("auto_open");
      return lv >= 1 && (pk.tier || 0) <= 1;  // 银、金宝箱留给玩家自己翻
    }
    function finishParties() {
      S.recentParties = S.recentParties || [];
      for (const p of S.parties) {
        const vs = p.vids.map(id => S.visitors.find(v => v.id === id)).filter(Boolean);
        if (vs.some(v => !v.done)) continue;
        p.done = true;
        const esc = vs.filter(v => v.end === "escaped");
        const clearS = Math.max(0.5, S.time - (p.spawnAt || S.time));
        let gotPack = 0;
        for (const uid of p.defenders) awardMobXp(uid, esc.length ? B.mob_xp_defense : B.mob_xp_stop);
        if (esc.length) {
          S.partiesLost++;
          if (!p.isRaid) { S.streak = 0; S.heatRun = 0; if (S.autoHeat !== false && p.region === S.region) setHeat(heatOf(S.region) - 1, true); }
          pushFx({ type: "party_lost", id: p.id, raid: p.isRaid, n: esc.length, lost: vs.reduce((a, v) => a + (v.held || 0), 0) });
        }
        else {
          S.partiesStopped++;
          const held = vs.reduce((a, v) => a + (v.held || 0), 0);
          if (held > 0) { S.magic += held; S.totalMagic += held; S.recent.push({ t: S.time, m: held }); for (const v of vs) v.gained = (v.gained || 0) + (v.held || 0); }
          pushFx({ type: "party_stop", id: p.id, raid: p.isRaid, gained: vs.reduce((a, v) => a + v.gained, 0), held });
          if (p.isRaid) raidWon(p.region);
          else {
            S.streak = (S.streak || 0) + 1;
            S.stopsIn = S.stopsIn || {}; S.stopsIn[p.region] = stopsIn(p.region) + 1;
            // 自动悬赏：连拦几队升一级（手动时只在已开到的最高级以下才不升）
            if (p.region === S.region && (S.autoHeat !== false || heatOf(S.region) === heatMaxOf(S.region))) {
              S.heatRun = (S.heatRun || 0) + 1;
              if (S.heatRun >= B.heat_auto_run) {
                if (S.autoHeat !== false) setHeat(heatOf(S.region) + 1, true);
                else if (heatMaxOf(S.region) < heatCapOf(S.region)) { S.heatMax = S.heatMax || {}; const was = heatMaxOf(S.region); S.heatMax[S.region] = was + 1; S.heatRun = 0; pushFx({ type: "heat_open", region: S.region, n: S.heatMax[S.region] }); heatRewards(S.region, was, was + 1); }
              }
            }
            // 拦截驱动掉箱：每全拦一队即判定，清得越快刷箱越快，附连空保底
            let dropTier = null;
            // 携宝队不多掉包，只把下一个卡包抬到银以上
            if (p.treasure) { S.packUp = true; pushFx({ type: "pack_up", region: p.region }); }
            S.packT ??= {};
            if ((S.packT[p.region] ?? 0) <= 0) {
              dropTier = rollTier(vs);
              if (S.packUp) { dropTier = Math.max(2, dropTier); S.packUp = false; }
              S.packT[p.region] = packCdOf(p.region);
            }
            if (dropTier != null) {
              const pk = makeHuntPack(p.region, dropTier);
              const cap = packCap();
              if (shouldAutoOpen(pk)) {
                S.packsGot++; gotPack = 1;
                const res = openSinglePack(pk, true);
                pushFx({ type: "pack_auto", region: p.region, tier: dropTier, treasure: p.treasure, got: res.got, scrapped: res.scrapped });
              } else if (S.packs.length < cap + (p.treasure ? 4 : 0)) {
                S.packs.push(pk); S.packsGot++; gotPack = 1;
                pushFx({ type: "pack_drop", region: p.region, tier: dropTier, treasure: p.treasure });
              } else {
                S.packsLost = (S.packsLost || 0) + 1;
                pushFx({ type: "pack_lost", region: p.region, tier: dropTier, treasure: p.treasure });
              }
            }
          }
        }
        if (!p.isRaid) S.recentParties.push({ t: S.time, ok: !esc.length, packs: gotPack, clearS });
        if (p.isRaid) { S.raid = null; if (esc.length) S.raidCd[p.region] = B.raid_retry_s; }
      }
      S.parties = S.parties.filter(p => !p.done);
      S.visitors = S.visitors.filter(v => !v.done || S.parties.some(p => p.id === v.party));
    }
    function raidWon(rid) {
      if (!S.cleared.includes(rid)) {
        S.cleared.push(rid); S.souls = (S.souls || 0) + (B.raid_souls || 0);
        const next = DATA.regions.find(r => r.unlock === rid);
        if (next && !S.open.includes(next.id)) { S.open.push(next.id); pushFx({ type: "region_open", id: next.id }); }
      }
      if (S.packs.length < packCap() + 4) { S.packs.push({ region: rid, raid: true, tier: 2 }); S.packsGot++; }
      else { S.packsLost = (S.packsLost || 0) + 1; pushFx({ type: "pack_lost", region: rid, tier: 2, raid: true }); }
      S.raidCd[rid] = B.raid_cd_s;
      pushFx({ type: "raid_win", region: rid });
    }

    // ---------- 时钟与刷图效率 ----------
    function magicPerSec() { return S.recent.reduce((a, x) => a + x.m, 0) / Math.max(5, Math.min(30, S.time)); }
    function metrics() {
      const rp = S.recentParties || [];
      const win = Math.max(10, Math.min(60, S.time));
      const total = rp.length;
      const stopped = rp.filter(x => x.ok);
      const packs = rp.reduce((a, x) => a + x.packs, 0);
      const avgClearS = stopped.length ? r2(stopped.reduce((a, x) => a + x.clearS, 0) / stopped.length) : 0;
      return {
        magicPerMin: Math.round(magicPerSec() * 60),
        packsPerMin: r2(packs * 60 / win),
        stopsPerMin: r2(stopped.length * 60 / win),
        stopRate: total ? Math.round(stopped.length / total * 100) : 100,
        avgClearS,
        packIn: packIn(S.region),
        packCd: packCdOf(S.region),
        packCap: packCap()
      };
    }
    function step(dt) {
      if (!S) return;
      S.time += dt;
      while (S.recent.length && S.time - S.recent[0].t > 30) S.recent.shift();
      S.recentParties = S.recentParties || [];
      while (S.recentParties.length && S.time - S.recentParties[0].t > 60) S.recentParties.shift();
      const mps = magicPerSec();
      S.mpsAvg = S.time < 60 ? mps : S.mpsAvg * (1 - dt / 120) + mps * (dt / 120);
      const ppm = metrics().packsPerMin;
      S.packsPerMinAvg = S.time < 60 ? ppm : (S.packsPerMinAvg || ppm) * (1 - dt / 120) + ppm * (dt / 120);
      S.packT ??= {};
      if (S.packT[S.region] == null) S.packT[S.region] = B.pack_first_s ?? 20;
      if (S.packT[S.region] > 0) S.packT[S.region] -= dt;
      for (const r in S.raidCd) if (S.raidCd[r] > 0) S.raidCd[r] -= dt;
      S.spawnT -= dt;
      const crowded = S.visitors.filter(v => !v.done && v.fi === 0).length >= 6;
      if (S.spawnT <= 0 && !S.raid && S.parties.length < B.max_parties && !crowded) {
        const p = spawnParty(false), cap = region().flow_cap || 180;
        S.spawnT = Math.max(B.party_gap_s, p.vids.length * 60 / cap);
      }
      syncBodies();
      for (let fi = S.floors.length - 1; fi >= 0; fi--) tickFloor(fi, dt);
      castSkills(dt);
      finishParties();
      S.featT = (S.featT ?? 0) - dt;
      if (S.featT <= 0) { S.featT = 1; checkFeats(); }
      S.autoT = (S.autoT ?? 0) - dt;
      if (S.autoT <= 0) { S.autoT = B.auto_every_s ?? 15; autoRun(); }
    }
    // ---------- 天赋解锁的自动化（设置页能关） ----------
    const AUTO_FEATS = ["auto_merge", "auto_socket", "auto_deploy", "auto_raid", "auto_region"];
    const autoOn = id => unlocked(id) && !(S.autoOff && S.autoOff[id]);
    function setAutoFeat(id, on) { if (!AUTO_FEATS.includes(id)) return { ok: false }; (S.autoOff ||= {})[id] = !on; return { ok: true }; }
    function autoRun() {
      if (autoOn("auto_merge")) {
        const r = mergeAll(); let g = 0;
        for (const gl of (S.glyphs || []).slice()) if (findGlyph(gl.uid) && !gl.lock) while (mergeGlyph(gl.uid).ok) g++;
        if (r.n + g) pushFx({ type: "auto", id: "auto_merge", n: r.n + g });
      }
      if (autoOn("auto_deploy")) { const r = deployAll(); if (r.n) pushFx({ type: "auto", id: "auto_deploy", n: r.n }); }
      if (autoOn("auto_socket")) {
        let n = 0;
        for (const f of S.floors) for (const uid of [...f.items, ...f.mobs]) {
          const g = uid && findGear(uid); if (!g) continue;
          for (const gl of (S.glyphs || []).slice().sort((a, b) => b.t - a.t)) {
            if (usedSockets(g) >= socketsOf(g)) break;
            if (socketGlyph(g.uid, gl.uid).ok) n++;
          }
        }
        if (n) pushFx({ type: "auto", id: "auto_socket", n });
      }
      if (autoOn("auto_raid") && raidReady() && !S.cleared.includes(S.region)) { startRaid(); pushFx({ type: "auto", id: "auto_raid", n: 1 }); }
      // 自动换区：近一分钟拦下不到一半就退回上一区，过一会儿再试；拦得住就往下一区走
      if (autoOn("auto_region") && !S.raid) {
        const A = S.autoReg ||= { t: S.time, retry: {} };
        const order = DATA.regions.map(r => r.id).filter(id => S.open.includes(id));
        const i = order.indexOf(S.region), rate = metrics().stopRate;
        let to = null;
        if (S.time - A.t > (B.auto_region_back_s ?? 180) && rate < 50 && i > 0) { A.retry[S.region] = S.time + (B.auto_region_retry_s ?? 300); to = order[i - 1]; }
        else if (S.time - A.t > (B.auto_region_fwd_s ?? 60) && rate >= 85 && i < order.length - 1 && S.time >= (A.retry[order[i + 1]] || 0)) to = order[i + 1];
        if (to && setRegion(to).ok) { A.t = S.time; pushFx({ type: "auto", id: "auto_region", n: 1, region: to }); }
      }
    }

    // ---------- 玩家操作 ----------
    function setRegion(id) {
      if (!S.open.includes(id) || S.raid || id === S.region) return { ok: false };
      S.visited ??= [S.region];
      if (!S.visited.includes(id)) S.visited.push(id);
      S.region = id;
      if (S.autoReg) S.autoReg.t = S.time;
      for (const v of S.visitors) if (!v.done) { v.done = true; v.end = "left"; }
      S.parties = []; S.visitors = []; S.spawnT = 1.5;
      pushFx({ type: "region", id });
      return { ok: true };
    }
    // 叫讨伐队要本区悬赏开到过 raid_gate 级
    // 还要在本区拦下够多队（每区一个数，越往后越多）
    const raidNeed = rid => REGIONS[rid].raid_stops || 0;
    const stopsIn = rid => (S.stopsIn && S.stopsIn[rid]) || 0;
    function raidReady() { return !S.raid && (S.raidCd[S.region] || 0) <= 0 && heatMaxOf(S.region) >= B.raid_gate && stopsIn(S.region) >= raidNeed(S.region); }
    function startRaid() {
      if (!raidReady()) return { ok: false };
      const p = spawnParty(true);
      S.raid = { party: p.id, region: S.region };
      return { ok: true };
    }

    // 词缀档位 T1~T7：越往后的地区出越高档，稀有以上、讨伐掉的再高一档
    const tierMax = () => B.tier_max || 7;
    function tierFor(rid, rar, raid) {
      let t = regionIdx(rid || S.region) + 1;
      if (rar >= 2 && rng() < 0.5) t++;
      if (raid) t++;
      return Math.min(tierMax(), t);
    }
    const tierK = t => 1 + ((t || 1) - 1) * (B.tier_step || 0.25);
    function rollV(A, rar, tier) {
      const [lo, hi] = A.range;
      const t = Math.min(1, rng() * 0.7 + rar * 0.1);
      const v = lo + (hi - lo) * t, k = tierK(tier);
      if (A.slot === "do") return Math.max(1, Math.round(v * k));
      if (A.slot === "if" || A.slot === "pair") return r2(1 + (v - 1) * k);
      if (A.slot === "when") return r2(Math.max(2, v / Math.sqrt(k)));
      return r2(v * Math.sqrt(k));
    }
    const rollAffix = (A, rar, tier) => ({ id: A.id, v: rollV(A, rar, tier), t: tier });
    // 符文镶嵌（设计者 12-11 选方案甲）：词条是独立的符文，插进装备的孔里生效，拔出来不损坏。
    // 孔数看稀有度；一件道具上的符文凑齐某个组合就成为符文之语（原来的特殊词缀）。
    const isSocket = a => !a.innate && AFFIX[a.id].slot !== "special";
    const socketTable = g => gearKind(g) === "mob" ? (B.mob_sockets || [0, 1, 1, 2]) : (B.item_sockets || [0, 1, 2, 3]);
    const socketsOf = it => (it.sockets ?? (uniq(it) ? 1 : socketTable(it)[gearKind(it) === "mob" ? mobRar(it) : it.rar])) + runeLv(gearKind(it) === "mob" ? "sock_mob" : "sock_item");
    const usedSockets = it => it.affixes.filter(isSocket).length;
    const glyphAllowed = (g, A) => !A.only || A.only === gearKind(g);
    const findGlyph = uid => (S.glyphs || []).find(x => x.uid === uid) || null;
    function newGlyph(A, tier, extra) { return Object.assign({ uid: S.uidSeq++, id: A.id, v: rollV(A, 0, tier), t: tier }, extra || {}); }
    // 符文之语：一件道具上的符文含有组合里的全部种类（不看顺序）
    function wordOf(it) {
      if (gearKind(it) !== "item") return null;
      const ids = it.affixes.filter(isSocket).map(a => a.id);
      const w = (DATA.words || []).find(w => w.need.every(id => ids.includes(id)));
      return w ? w.id : null;
    }
    function refreshWord(it) { const w = wordOf(it); if (w !== it.word) { it.word = w; if (w) pushFx({ type: "word", uid: it.uid, id: w }); } }
    const hasSp = (it, id) => it.word === id || it.affixes.some(a => a.id === id);
    function socketGlyph(gearUid, glyphUid) {
      const g = findGear(gearUid), gl = findGlyph(glyphUid);
      if (!g || !gl || usedSockets(g) >= socketsOf(g) || !glyphAllowed(g, AFFIX[gl.id]) || g.affixes.some(a => a.id === gl.id)) return { ok: false };
      S.glyphs = S.glyphs.filter(x => x !== gl);
      const a = Object.assign({}, gl); delete a.uid; a.gid = gl.uid;
      g.affixes.splice(usedSockets(g), 0, a);
      refreshWord(g);
      pushFx({ type: "socket", kind: gearKind(g), uid: gearUid, glyph: gl.id });
      return { ok: true, word: g.word || null };
    }
    function returnGlyph(a) { const gl = Object.assign({}, a); gl.uid = a.gid || S.uidSeq++; delete gl.gid; (S.glyphs ||= []).push(gl); return gl; }
    function unsocketGlyph(gearUid, ai) {
      const g = findGear(gearUid), a = g && g.affixes[ai];
      if (!a || !isSocket(a)) return { ok: false };
      g.affixes.splice(ai, 1);
      const gl = returnGlyph(a);
      refreshWord(g);
      pushFx({ type: "unsocket", kind: gearKind(g), uid: gearUid, glyph: gl.id });
      return { ok: true, glyph: gl };
    }
    // 装备被合成吃掉或分解时，孔里的符文退回符文栏
    function freeGlyphs(g) { for (const a of g.affixes.filter(isSocket)) returnGlyph(a); g.affixes = g.affixes.filter(a => !isSocket(a)); }
    // 三块同名同档 → 高一档
    const glyphMergeable = uid => { const gl = findGlyph(uid); return gl && gl.t < tierMax() ? S.glyphs.filter(x => x !== gl && x.id === gl.id && x.t === gl.t && !x.lock).slice(0, 2) : []; };
    function mergeGlyph(uid) {
      const gl = findGlyph(uid), others = glyphMergeable(uid);
      if (!gl || others.length < 2) return { ok: false };
      S.glyphs = S.glyphs.filter(x => !others.includes(x));
      gl.t++; gl.v = rollV(AFFIX[gl.id], 0, gl.t);
      pushFx({ type: "levelup", kind: "glyph", uid });
      return { ok: true };
    }
    function scrapGlyph(uid) { const gl = findGlyph(uid); if (!gl || gl.lock) return { ok: false }; S.glyphs = S.glyphs.filter(x => x !== gl); const d = Math.round((B.glyph_dust || 5) * gl.t * (1 + regionIdx(S.region))); S.dust += d; return { ok: true, dust: d }; }
    // 符文按装备等级解锁种类：等级越高能出的种类越多
    const glyphLv = A => A.lv || 1;
    // 有的符文要先点天赋才会掉（新句法）
    const glyphGateOk = A => !A.gate || unlocked(A.gate);
    function rollGlyph(rid, raid) {
      if (!featOpen("glyph")) return null;
      const lv = ilvlAt(rid, raid), w = (REGIONS[rid || S.region].affix_w) || {};
      const pool = DATA.affixes.filter(A => glyphLv(A) <= lv && glyphGateOk(A)).map(A => [A, 0, w[A.id] ?? 1]);
      if (!pool.length) return null;
      const A = wpick(pool)[0], tier = tierFor(rid, 1, raid);
      const gl = A.slot === "pair" ? Object.assign(newGlyph(A, tier), pairRef(rid)) : newGlyph(A, tier);
      (S.glyphs ||= []).push(gl);
      return gl;
    }
    // 配合句：点名本区掉落池里的一只小怪或一件道具，同层就加倍
    // 配合符文：点名本区掉落池里的一只小怪或一件道具，同层就加倍
    function pairRef(rid) {
      const R = REGIONS[rid || S.region];
      const opts = (R.pool || []).filter(e => (e[0] === "mob" || e[0] === "item") && e[1] && !(e[0] === "item" && ITEMS[e[1]] && ITEMS[e[1]].unique));
      const e = opts.length ? pick(opts) : ["mob", pick(DATA.mobs).id];
      return { k: e[0], ref: e[1] };
    }
    function pairOn(fi, a) {
      const fl = S.floors[fi];
      return a.k === "mob" ? fl.mobs.some(uid => { const m = uid && findMob(uid); return m && m.id === a.ref && m.revive <= 0; })
        : fl.items.some(uid => { const x = uid && findItem(uid); return x && x.id === a.ref; });
    }
    function rollRar(raid, kind) {
      const w = kind === "mob" ? (raid ? B.mob_rarity_w_raid : B.mob_rarity_w) || (raid ? B.rarity_w_raid : B.rarity_w) : raid ? B.rarity_w_raid : B.rarity_w;
      let r = rng() * w.reduce((a, b) => a + b, 0);
      for (let i = 0; i < w.length; i++) { r -= w[i]; if (r <= 0) return i; }
      return 0;
    }
    // 词缀按地区偏好抽：刷哪个区就偏哪类词缀
    // 三类槽：做法（附带）、条件（对谁加倍）、手法（时机/溅射）；第 n 个槽按表轮着来
    const SOCK = { do: "do", if: "if", when: "mod", who: "mod" };
    const sockKind = n => (B.socket_kinds || ["do", "if", "mod"])[n % (B.socket_kinds || ["do", "if", "mod"]).length];
    function pickAffix(exclude, rid, kind, owner) {
      const w = (REGIONS[rid || S.region].affix_w) || {};
      const pool = DATA.affixes.filter(A => A.slot !== "pair" && glyphGateOk(A) && !exclude.includes(A.id) && (!kind || SOCK[A.slot] === kind) && (!A.only || A.only === (owner || "item"))).map(A => [A, 0, w[A.id] ?? 1]);
      return pool.length ? wpick(pool)[0] : null;
    }
    function rollItem(id, raid, rid) {
      const rar = ITEMS[id].unique ? 3 : rollRar(raid);
      const it = newItem(id, rar, []);
      it.ilvl = ilvlAt(rid, raid);
      return it;
    }
    function rollMob(id, raid, rid) {
      const rar = rollRar(raid, "mob");
      const m = newMob(id, rar, []);
      m.ilvl = ilvlAt(rid, raid);
      S.mobs.push(m);
      m.hp = mobMax(m).hp;
      return m;
    }
    // A pack keeps its place of origin and trail even if the player moves on before opening it.
    function makeHuntPack(rid, tier) {
      return { region: rid, raid: false, tier, hunt: S.huntTargets?.[rid] || "" };
    }
    function huntInfo(rid) {
      const options = (REGIONS[rid]?.pool || []).filter(([kind]) => kind === "item" || kind === "mob").map(([kind, id]) => kind + ":" + id);
      const key = S.huntTargets?.[rid] || "";
      return { options, key, count: S.finds?.[rid]?.[key] || 0, misses: S.huntMisses?.[rid]?.[key] || 0 };
    }
    function setHunt(rid, key) {
      if (!S.open.includes(rid) || (key !== "" && !huntInfo(rid).options.includes(key))) return { ok: false };
      S.huntTargets ??= {};
      S.huntTargets[rid] = key;
      return { ok: true };
    }
    function pushFeed(entry) {
      S.autoFeed = S.autoFeed || [];
      S.autoFeed.unshift(Object.assign({ t: S.time }, entry));
      if (S.autoFeed.length > 10) S.autoFeed.length = 10;
    }
    function openSinglePack(pk, isAuto) {
      const R = REGIONS[pk.region], got = [], tier = pk.tier || 0; ST("pack:tier" + tier); if (isAuto) ST("pack:auto");
      const picks = B.pack_tier_picks[tier];
      const target = !pk.raid && pk.hunt && R.pool.find(([kind, id]) => kind + ":" + id === pk.hunt);
      S.finds ??= {};
      const finds = S.finds[pk.region] ??= {};
      let found = false;
      const misses = S.huntMisses?.[pk.region]?.[pk.hunt] || 0;
      const scrapMax = autoScrapMax();
      const scrapped = { n: 0, dust: 0, magic: 0 };
      // 符文：每件有一定几率换成一块符文，讨伐包另给一块；种类按装备等级解锁
      const glyphHere = () => { const gl = rollGlyph(pk.region, pk.raid); if (gl) got.push({ kind: "glyph", uid: gl.uid, id: gl.id, t: gl.t }); };
      if (pk.raid) glyphHere();
      for (let i = 0; i < picks; i++) {
        if (!pk.raid && !(target && i === picks - 1) && rng() < (B.glyph_p ?? 0.3)) { glyphHere(); continue; }
        let e = wpick(R.pool);
        if (target && !found && i === picks - 1 && (misses >= 2 || rng() < 0.35)) e = target;
        if (pk.raid && i === 0) e = ["boss", pick(R.raid_boss), 1];
        if (pk.raid && i === 1 && R.unique && rng() < B.unique_chance) e = ["item", R.unique, 1];
        const [kind, id] = e; ST("pick:" + kind);
        if (kind === "item") {
          const it = rollItem(id, pk.raid || tier >= 2, pk.region); ST("drop:item:" + it.rar);
          const isHuntHit = !!(target && "item:" + id === pk.hunt);
          if (scrapMax >= 0 && it.rar <= scrapMax && !ITEMS[id].unique && !isHuntHit) {
            const d = scrapValue(it), mg = scrapMagic(it);
            S.dust += d; S.magic += mg; S.totalMagic += mg;
            scrapped.n++; scrapped.dust += d; scrapped.magic += mg; ST("autoscrap");
            got.push({ kind: "scrapped", id, rar: it.rar, dust: d, magic: mg });
          } else {
            it.isNew = !S.items.some(x => x.id === id && x.rar >= it.rar);
            S.items.push(it);
            got.push({ kind, uid: it.uid, id, rar: it.rar });
          }
        } else if (kind === "mob" && B.mob_roster && S.mobs.some(x => x.id === id)) {
          // 名册：每种小怪只有一支部队，再掉到的并进去（升星、装备等级取高）
          const m = rollMob(id, pk.raid || tier >= 2, pk.region), own = S.mobs.find(x => x.id === id && x !== m);
          absorbMob(own, m);
          got.push({ kind, uid: own.uid, id, rar: own.rar, absorbed: true, copies: own.copies });
        } else if (kind === "mob") {
          const m = rollMob(id, pk.raid || tier >= 2, pk.region); ST("drop:mob:" + m.rar);
          const isHuntHit = !!(target && "mob:" + id === pk.hunt);
          if (scrapMax >= 0 && m.rar <= scrapMax && !isHuntHit) {
            const r = scrapMob(m.uid);
            scrapped.n++; scrapped.dust += r.dust; scrapped.magic += r.magic;
            got.push({ kind: "scrapped", mob: true, id, rar: m.rar, dust: r.dust, magic: r.magic });
          } else {
            m.isNew = !S.mobs.some(x => x !== m && x.id === id && mobRar(x) >= mobRar(m));
            got.push({ kind, uid: m.uid, id, rar: m.rar, dup: S.mobs.filter(x => x.id === id && x.rar === m.rar).length });
          }
        } else if (kind === "boss" && B.boss_roster && S.bosses.some(b => b.id === id)) {
          // 名册：首领每种一个，再来的同名变成魂
          const b = S.bosses.find(x => x.id === id); S.souls = (S.souls || 0) + B.boss_feed_souls; got.push({ kind: "soul", uid: b.uid, id, n: B.boss_feed_souls });
        } else if (kind === "boss") {
          const dup = S.bosses.some(b => b.id === id);
          const b = newBoss(id); b.hp = bossMax(b).hp; b.isNew = true; S.bosses.push(b); got.push({ kind, uid: b.uid, id, dup });
        } else if (kind === "soul") {
          if (S.bosses.length) { const b = pick(S.bosses); S.souls = (S.souls || 0) + 1; got.push({ kind, uid: b.uid, id: b.id, n: 1 }); }
          else { S.dust += 5; got.push({ kind: "dust", n: 5 }); }
        } else if (kind === "skill") {
          if (!S.skills.includes(id)) { S.skills.push(id); got.push({ kind, id }); }
          else { S.dust += 4; got.push({ kind: "dust", n: 4 }); }
        }
        if (kind === "mob" || kind === "item") {
          const key = kind + ":" + id;
          finds[key] = (finds[key] || 0) + 1;
          if (target && key === pk.hunt) {
            found = true;
            got[got.length - 1].hunt = { region: pk.region, count: finds[key] };
          }
        }
      }
      if (target) {
        S.huntMisses ??= {};
        const trails = S.huntMisses[pk.region] ??= {};
        trails[pk.hunt] = found ? 0 : misses + 1;
      }
      const dust = B.pack_tier_dust[tier] * (1 + regionIdx(pk.region));
      if (dust) { S.dust += dust; got.push({ kind: "dust", n: dust }); }
      if (isAuto) {
        const highlights = got.filter(g => g.hunt || g.kind === "boss" || g.kind === "skill" || (g.kind === "item" && g.rar >= 2));
        pushFeed({ region: pk.region, tier, highlights, scrapped, kept: got.filter(g => g.kind === "item" || g.kind === "mob").length });
      }
      return { ok: true, got, raid: pk.raid, region: pk.region, tier, scrapped };
    }
    function openPack() {
      const pk = S.packs.shift();
      if (!pk) return { ok: false };
      const res = openSinglePack(pk, false);
      pushFx({ type: "pack_open", region: pk.region, got: res.got, tier: res.tier });
      return res;
    }

    function install(kind, uid, fi, si) {
      const fl = S.floors[fi];
      if (!fl) return { ok: false };
      if (kind === "boss") {
        const from = placeOf("boss", uid), occ = fl.boss;
        if (from) S.floors[from.fi].boss = occ || null;
        fl.boss = uid;
        pushFx({ type: "install", kind, fi, si: 0, uid });
        return { ok: true, swapped: occ };
      }
      const arr = kind === "item" ? "items" : "mobs";
      if (si == null || si < 0) si = fl[arr].indexOf(null);
      if (si < 0 || si >= fl[arr].length) return { ok: false, err: "slot_full" };
      const from = placeOf(kind, uid), occ = fl[arr][si];
      if (from) S.floors[from.fi][arr][from.si] = occ || null;
      fl[arr][si] = uid;
      pushFx({ type: "install", kind, fi, si, uid });
      return { ok: true, swapped: occ };
    }
    // 补位只动空格，保留玩家选定的出手顺序。待办和执行读同一份安排。
    function vacantSlots(kind) {
      const slots = [];
      S.floors.forEach((fl, fi) => {
        const row = kind === "boss" ? [fl.boss] : kind === "item" ? fl.items : fl.mobs;
        row.forEach((uid, si) => { if (uid == null) slots.push({ fi, si }); });
      });
      return slots;
    }
    // 统一强度：一键上阵、界面的“比现役强”都用它。底数 × 词缀（每条按档位 +40%×档位系数）
    function power(kind, o) {
      if (!o) return 0;
      const af = 1 + (o.affixes || []).filter(a => !a.innate).reduce((n, a) => n + 0.4 * tierK(a.t), 0);
      if (kind === "item") return itemSc(o) * af * (ITEMS[o.id].unique ? 1.5 : 1);
      if (kind === "mob") { const m = mobMax(o); return Math.sqrt(m.hp * m.atk) * af; }
      const b = bossMax(o); return Math.sqrt(b.hp * b.atk) * b.pow;
    }
    function markSeen(uid) { const g = findGear(uid) || findBoss(uid); if (g) delete g.isNew; return { ok: !!g }; }
    function markAllSeen(kind) { for (const g of kind === "mob" ? S.mobs : kind === "boss" ? S.bosses : kind === "item" ? S.items : [...S.items, ...S.mobs, ...S.bosses]) delete g.isNew; return { ok: true }; }
    function fillPlan(kind) {
      const slots = vacantSlots(kind);
      if (!slots.length) return [];
      const pool = kind === "boss" ? S.bosses : kind === "item" ? S.items : S.mobs;
      return pool.filter(o => !placeOf(kind, o.uid)).sort((a, b) => power(kind, b) - power(kind, a))
        .slice(0, slots.length).map((o, i) => ({ ...slots[i], kind, uid: o.uid }));
    }
    function applyFill(plan) {
      for (const { kind, uid, fi, si } of plan) install(kind, uid, fi, si);
      return { ok: plan.length > 0, n: plan.length, floors: [...new Set(plan.map(row => row.fi))] };
    }
    function autoFill(kind) { return applyFill(fillPlan(kind)); }
    // 换强：闲置里最强的比场上最弱的强，就顶上去（道具、部下；层主不动，免得换掉在练的）
    // fill：一键上阵先补空位的那份计划，算“换强”时当它已经放上去（按钮上的件数要和真做的一样）
    function upgradePlan(kind, fill) {
      const arr = kind === "item" ? "items" : "mobs", pool = kind === "item" ? S.items : S.mobs;
      const used = new Set((fill || []).map(r => r.uid));
      const placed = [], idle = pool.filter(o => !placeOf(kind, o.uid) && !used.has(o.uid)).sort((a, b) => power(kind, b) - power(kind, a));
      S.floors.forEach((fl, fi) => fl[arr].forEach((u, si) => { const o = u != null && pool.find(x => x.uid === u); if (o) placed.push({ fi, si, p: power(kind, o) }); }));
      for (const r of fill || []) { const o = pool.find(x => x.uid === r.uid); if (o) placed.push({ fi: r.fi, si: r.si, p: power(kind, o) }); }
      placed.sort((a, b) => a.p - b.p);
      const plan = [];
      for (let i = 0; i < Math.min(idle.length, placed.length); i++) {
        if (power(kind, idle[i]) <= placed[i].p * 1.02) break;
        plan.push({ kind, uid: idle[i].uid, fi: placed[i].fi, si: placed[i].si });
      }
      return plan;
    }
    function deployAll() {
      const a = applyFill(["item", "mob", "boss"].flatMap(fillPlan)), b = applyFill(["item", "mob"].flatMap(k => upgradePlan(k)));
      return { ok: a.ok || b.ok, n: a.n + b.n, filled: a.n, swapped: b.n, floors: [...new Set([...a.floors, ...b.floors])] };
    }
    function deployCount() {
      return ["item", "mob", "boss"].reduce((n, kind) => { const f = fillPlan(kind); return n + f.length + (kind === "boss" ? 0 : upgradePlan(kind, f).length); }, 0);
    }
    function uninstall(kind, uid) {
      const p = placeOf(kind, uid);
      if (!p) return { ok: false };
      const fl = S.floors[p.fi];
      if (kind === "boss") fl.boss = null; else fl[kind === "item" ? "items" : "mobs"][p.si] = null;
      pushFx({ type: "uninstall", kind, fi: p.fi, si: p.si, uid });
      return { ok: true };
    }
    const regionIdx = rid => Math.max(0, DATA.regions.findIndex(r => r.id === rid));
    function levelBoss(uid) { const b = findBoss(uid); if (B.aw_souls || !b || b.souls < bossSoulsNeed(b)) return { ok: false }; b.souls -= bossSoulsNeed(b); b.lv++; if (b.revive <= 0) b.hp = bossMax(b).hp; pushFx({ type: "levelup", kind: "boss", uid }); return { ok: true }; }
    const scrapValue = it => Math.round(B.dust_rarity[it.rar] * (1 + Math.min(it.enh, B.item_enh_magic_max)) * (1 + regionIdx(S.region)) * alchMult());
    const scrapMagic = it => Math.round(((B.alch_magic_base && B.alch_magic_base[it.rar]) || 10) * (1 + regionIdx(S.region) * 0.6) * alchMult());
    function scrap(uid) {
      const it = findItem(uid);
      if (!it || it.lock || placeOf("item", uid)) return { ok: false };
      const d = scrapValue(it), mg = scrapMagic(it);
      freeGlyphs(it);
      S.items = S.items.filter(x => x !== it); S.dust += d; S.magic += mg; S.totalMagic += mg;
      return { ok: true, dust: d, magic: mg };
    }
    const scrapMobValue = m => Math.round(2 * m.lv * (mobRar(m) + 1) * alchMult());
    const scrapMobMagic = m => Math.round(12 * m.lv * (mobRar(m) + 1) * alchMult());
    function scrapMob(uid) {
      const m = findMob(uid);
      if (!m || m.lock || placeOf("mob", uid)) return { ok: false };
      const d = scrapMobValue(m), mg = scrapMobMagic(m);
      freeGlyphs(m);
      S.mobs = S.mobs.filter(x => x !== m); S.dust += d; S.magic += mg; S.totalMagic += mg;
      return { ok: true, dust: d, magic: mg };
    }
    // 合成：同底版同品质三件 → 高一档（保留第一件的强化和词缀，加一条新词缀）
    function mergeable(uid) { const it = findItem(uid); return B.merge_same !== false && it && it.rar < 3 && !ITEMS[it.id].unique ? S.items.filter(x => x.id === it.id && x.rar === it.rar && x !== it && !x.lock).sort((a, b) => (placeOf("item", a.uid) ? 1 : 0) - (placeOf("item", b.uid) ? 1 : 0) || a.enh - b.enh).slice(0, 2) : []; }
    function merge(uid) {
      const it = findItem(uid), others = mergeable(uid);
      if (!it || others.length < 2) return { ok: false };
      takeSlot("item", it, others);
      for (const o of others) freeGlyphs(o);
      S.items = S.items.filter(x => !others.includes(x));
      it.rar++; delete it.sockets; ST("merge:item:" + it.rar);
      it.enh = Math.max(it.enh, ...others.map(o => o.enh));
      it.ilvl = Math.max(it.ilvl || 1, ...others.map(o => o.ilvl || 1));
      pushFx({ type: "levelup", kind: "item", uid });
      return { ok: true };
    }
    // 合成：任意 N 件同稀有度（道具 5、部下 3）→ 高一档的随机一件；种类从本区宝箱里出，追踪的那种权重 ×2，等级取投入里最高
    const cubeNeed = kind => kind === "mob" ? (B.cube_merge_mob || 3) : (B.cube_merge_n || 5);
    function cubeMergeable(rar, kind) {
      if (rar < 0 || rar >= 3) return [];
      if (kind === "mob") return S.mobs.filter(x => mobRar(x) === rar && !x.lock && !placeOf("mob", x.uid) && !x.body).sort((a, b) => (a.ilvl || 1) - (b.ilvl || 1) || a.lv - b.lv);
      return S.items.filter(x => x.rar === rar && !x.lock && !ITEMS[x.id].unique && !placeOf("item", x.uid))
        .sort((a, b) => (a.ilvl || 1) - (b.ilvl || 1) || a.enh - b.enh);
    }
    function cubeOdds(rar, kind) {
      kind = kind || "item";
      const R = REGIONS[S.region], hunt = S.huntTargets?.[S.region] || "";
      const list = R.pool.filter(([k, id]) => k === kind && !(kind === "item" && ITEMS[id].unique)).map(([k, id, w]) => [id, w * (hunt === k + ":" + id ? 2 : 1)]);
      const by = {}; for (const [id, w] of list) by[id] = (by[id] || 0) + w;
      const tot = Object.values(by).reduce((a, w) => a + w, 0) || 1;
      const eat = cubeMergeable(rar, kind).slice(0, cubeNeed(kind));
      return { need: cubeNeed(kind), have: cubeMergeable(rar, kind).length, rar: rar + 1, ilvl: eat.length ? Math.max(...eat.map(o => o.ilvl || 1)) : 0, odds: Object.entries(by).map(([id, w]) => ({ id, p: w / tot })).sort((a, b) => b.p - a.p) };
    }
    function cubeMerge(rar, kind) {
      kind = kind || "item";
      const need = cubeNeed(kind), list = cubeMergeable(rar, kind);
      if (!featOpen("merge") || list.length < need) return { ok: false };
      const odds = cubeOdds(rar, kind).odds; if (!odds.length) return { ok: false };
      const eat = list.slice(0, need), ilvl = Math.max(...eat.map(o => o.ilvl || 1));
      const id = wpick(odds.map(o => [o.id, 0, o.p]))[0];
      for (const o of eat) freeGlyphs(o);
      let out;
      if (kind === "mob") {
        S.mobs = S.mobs.filter(x => !eat.includes(x));
        out = newMob(id, rar + 1, []); out.ilvl = ilvl; out.lv = Math.max(...eat.map(o => o.lv || 1)); S.mobs.push(out); out.hp = mobMax(out).hp;
      } else {
        S.items = S.items.filter(x => !eat.includes(x));
        out = newItem(id, rar + 1, []); out.ilvl = ilvl; S.items.push(out);
      }
      out.isNew = true; ST("cube:" + kind + ":" + (rar + 1));
      pushFx({ type: "levelup", kind, uid: out.uid });
      return { ok: true, kind, uid: out.uid, id, rar: rar + 1 };
    }
    // 合成吃掉场上的那只时，合成结果接它的位置
    function takeSlot(kind, main, others) {
      for (const o of others) {
        const p = placeOf(kind, o.uid); if (!p) continue;
        const arr = S.floors[p.fi][kind === "item" ? "items" : "mobs"];
        arr[p.si] = placeOf(kind, main.uid) ? null : main.uid;
      }
    }
    // 小怪：三只同名同星合成，升一星（等级取最高）
    function mobMergeable(uid) { const m = findMob(uid); return B.merge_same !== false && m && mobRar(m) < 3 ? S.mobs.filter(x => x.id === m.id && mobRar(x) === mobRar(m) && x !== m && !x.lock).sort((a, b) => (placeOf("mob", a.uid) ? 1 : 0) - (placeOf("mob", b.uid) ? 1 : 0) || a.lv - b.lv).slice(0, 2) : []; }
    function mergeMob(uid) {
      const m = findMob(uid), others = mobMergeable(uid);
      if (!m || others.length < 2) return { ok: false };
      takeSlot("mob", m, others);
      for (const o of others) freeGlyphs(o);
      S.mobs = S.mobs.filter(x => !others.includes(x));
      const veteran = [m, ...others].sort((a, b) => b.lv - a.lv || b.xp - a.xp)[0];
      m.rar = mobRar(m) + 1; ST("merge:mob:" + m.rar); m.star = m.rar + 1; m.lv = veteran.lv; m.xp = veteran.xp;
      m.ilvl = Math.max(m.ilvl || 1, ...others.map(o => o.ilvl || 1));
      // 养成：三只的战绩加在一起，已解锁的形态不丢
      for (const o of others) for (const [k, n] of Object.entries(o.rec || {})) { m.rec ??= {}; m.rec[k] = (m.rec[k] || 0) + n; }
      m.affixes = m.affixes || []; delete m.sockets;
      if (m.revive <= 0) m.hp = mobMax(m).hp;
      pushFx({ type: "levelup", kind: "mob", uid, star: m.star });
      return { ok: true };
    }
    // 名册：再掉到的同种小怪按 3^稀有度 算份数，满 3/9/27 份升一星（稀有度）
    const rosterNeed = r => Math.pow(3, r + 1);
    function absorbMob(own, m) {
      own.copies = (own.copies || 1) + Math.pow(3, mobRar(m));
      own.ilvl = Math.max(own.ilvl || 1, m.ilvl || 1);
      S.mobs = S.mobs.filter(x => x !== m);
      let up = false;
      while (mobRar(own) < 3 && own.copies >= rosterNeed(mobRar(own))) { own.rar = mobRar(own) + 1; own.star = own.rar + 1; up = true; }
      if (own.revive <= 0) own.hp = mobMax(own).hp;
      if (up) pushFx({ type: "levelup", kind: "mob", uid: own.uid, star: own.star });
    }
    // 首领：同名的另一张喂给它，变成首领魂
    const feedValue = b => B.boss_feed_souls + b.lv - 1;
    function bossFood(uid) { const b = findBoss(uid); return b ? S.bosses.filter(x => x.id === b.id && x !== b && !placeOf("boss", x.uid)) : []; }
    function feedBoss(uid) {
      const b = findBoss(uid), food = bossFood(uid).sort((x, y) => x.lv - y.lv)[0];
      if (!b || !food) return { ok: false };
      S.bosses = S.bosses.filter(x => x !== food);
      b.souls += feedValue(food);
      pushFx({ type: "levelup", kind: "boss", uid, souls: feedValue(food) });
      return { ok: true };
    }
    function lockItem(uid) { const it = findGear(uid); if (!it) return { ok: false }; it.lock = !it.lock; return { ok: true }; }
    // 一键：能合的都合，能升的首领都升
    function mergeAll() {
      let n = 0; const made = [];
      for (let guard = 0; guard < 200; guard++) {
        let did = false;
        for (const kind of ["item", "mob"]) for (let r = 0; r < 3; r++) if (cubeMergeable(r, kind).length >= cubeNeed(kind)) { const m = cubeMerge(r, kind); if (m.ok) { n++; did = true; made.push(m); } }
        if (!did) break;
      }
      return { ok: n > 0, n, filled: 0, made };
    }
    // kind：省略=道具和小怪都分解，"item"/"mob" 只分一种；锁定、上阵、独特的不动
    function scrapAll(maxRar, kind) {
      let dust = 0, magic = 0, n = 0;
      if (kind !== "mob") for (const it of S.items.slice()) {
        if (!it.lock && it.rar <= maxRar && !ITEMS[it.id].unique && !placeOf("item", it.uid)) {
          const r = scrap(it.uid);
          if (r.ok) { n++; dust += r.dust || 0; magic += r.magic || 0; }
        }
      }
      if (kind !== "item") for (const m of S.mobs.slice()) {
        if (!m.lock && mobRar(m) <= maxRar && !placeOf("mob", m.uid)) {
          const r = scrapMob(m.uid);
          if (r.ok) { n++; dust += r.dust || 0; magic += r.magic || 0; }
        }
      }
      return { ok: n > 0, n, dust, magic };
    }
    const rerollCost = it => Math.ceil(B.reroll_dust * (1 + (gearKind(it) === "mob" ? mobRar(it) : it.rar)) * Math.pow(B.reroll_ilvl_k || 1, (it.ilvl || 1) - 1));
    const reforgeCost = it => Math.ceil(rerollCost(it) * (B.reforge_x || 5));
    function reroll(uid, ai) {
      const it = findGear(uid), a = it && it.affixes[ai], A = a && AFFIX[a.id];
      if (!A || !A.range || S.dust < rerollCost(it)) return { ok: false };
      const rar = gearKind(it) === "mob" ? mobRar(it) : it.rar;
      S.dust -= rerollCost(it); a.t = Math.max(a.t || 1, tierFor(S.region, rar)); a.v = rollV(A, rar, a.t);
      pushFx({ type: "levelup", kind: gearKind(it), uid });
      return { ok: true };
    }
    // 魔尘把老兵、旧道具的装备等级提到本区当前水平（战绩、形态不丢）
    const ilvlTarget = () => ilvlAt(S.region);
    const ilvlUpCost = o => { if (!B.ilvl_dust) return 0;  const d = ilvlTarget() - (o.ilvl || 1), k = B.ilvl_dust * (1 + (gearKind(o) === "mob" ? mobRar(o) : o.rar)); return d > 0 ? Math.ceil(d * k) : B.ilvl_over ? Math.ceil(k * Math.pow(B.ilvl_over, 1 - d)) : 0; };
    function raiseIlvl(uid) {
      const o = findItem(uid) || findMob(uid); if (!o) return { ok: false };
      const c = ilvlUpCost(o); if (!c || S.dust < c) return { ok: false, need: c };
      S.dust -= c; const was = gearKind(o) === "mob" ? mobMax(o).hp : 0; o.ilvl = Math.max(ilvlTarget(), (o.ilvl || 1) + 1);
      if (gearKind(o) === "mob" && o.revive <= 0) o.hp = Math.min(mobMax(o).hp, o.hp + mobMax(o).hp - was);
      pushFx({ type: "levelup", kind: gearKind(o), uid });
      return { ok: true };
    }
    function reforge(uid, ai) {
      const it = findGear(uid), a = it && it.affixes[ai], A = a && AFFIX[a.id], owner = it && gearKind(it);
      if (!A || A.slot === "special" || A.slot === "pair" || S.dust < reforgeCost(it)) return { ok: false };
      const all = DATA.affixes.filter(x => x.slot !== "pair" && (!x.only || x.only === owner) && !it.affixes.some(y => y.id === x.id)), same = all.filter(x => SOCK[x.slot] === SOCK[A.slot]);
      const opts = same.length ? same : all;
      if (!opts.length) return { ok: false };
      S.dust -= reforgeCost(it);
      const rar = owner === "mob" ? mobRar(it) : it.rar;
      const N = pick(opts), tier = Math.max(a.t || 1, tierFor(S.region, rar)); it.affixes[ai] = rollAffix(N, rar, tier);
      pushFx({ type: "levelup", kind: owner, uid });
      return { ok: true };
    }

    // ---------- 城主符文树购买与扩建 ----------
    function buyRune(id) {
      id = nodeOf(id);
      if (!id || !canBuyRune(id)) return { ok: false };
      const cost = runeCost(id), stat = statOf(id);
      const oldHpMult = hpMult();
      S.magic -= cost;
      S.runes = S.runes || {};
      S.runes[id] = nodeLv(id) + 1;
      if (stat === "slot_cap") {
        for (const fl of S.floors) {
          if (fl.items.length < B.item_slot_cap) fl.items.push(null);
          if (fl.mobs.length < B.mob_slot_cap) fl.mobs.push(null);
        }
        pushFx({ type: "slot", fi: 0, kind: "both" });
      } else if (stat === "dig_b2" || stat === "dig_b3") {
        const target = stat === "dig_b2" ? 2 : 3;
        const ni = Math.min(B.item_slot_cap, B.first_item_slots + runeLv("slot_cap"));
        const nm = Math.min(B.mob_slot_cap, B.first_mob_slots + runeLv("slot_cap"));
        while (S.floors.length < target) {
          S.floors.push(newFloor(S.floors.length + 1, ni, nm));
          S.digs = S.floors.length - 1;
          giveLord(S.floors.length - 1, (DATA.start.dig_bosses || [])[S.floors.length - 2]);
          pushFx({ type: "dig", fi: S.floors.length - 1 });
        }
      } else if (stat === "skill_slot") {
        const target = Math.min(B.skill_slot_costs.length, 1 + runeLv("skill_slot"));
        while (S.slots.length < target) { S.slots.push(null); S.skillCd.push(1); }
      } else if (stat === "legion_hp") {
        const ratio = hpMult() / oldHpMult;
        for (const m of S.mobs) if (m.revive <= 0) m.hp = Math.min(mobMax(m).hp, Math.round(m.hp * ratio));
        for (const b of S.bosses) if (b.revive <= 0) b.hp = Math.min(bossMax(b).hp, Math.round(b.hp * ratio));
      }
      pushFx({ type: "rune", id, stat, lv: S.runes[id] });
      return { ok: true, id, stat, lv: S.runes[id] };
    }
    const itemSlotCost = fl => fl.items.length >= B.item_slot_cap ? null : Math.round(B.item_slot_cost * Math.pow(B.item_slot_mult, fl.itemBuys + fl.depth - 1));
    const mobSlotCost = fl => fl.mobs.length >= B.mob_slot_cap ? null : Math.round(B.mob_slot_cost * Math.pow(B.mob_slot_mult, fl.mobBuys + fl.depth - 1));
    function buySlot(fi, kind) {
      const fl = S.floors[fi]; if (!fl) return { ok: false };
      const c = kind === "item" ? itemSlotCost(fl) : mobSlotCost(fl);
      if (c == null || S.magic < c) return { ok: false };
      S.magic -= c;
      if (kind === "item") { fl.items.push(null); fl.itemBuys++; } else { fl.mobs.push(null); fl.mobBuys++; }
      pushFx({ type: "slot", fi, kind });
      return { ok: true };
    }
    const nextDigRune = () => S.floors.length === 1 ? "dig_b2" : S.floors.length === 2 ? "dig_b3" : null;
    const digCost = () => { const id = nextDigRune(); return id && runeReqOk(id) && runeOpen(id) ? runeCost(id) : null; };
    function dig() { const id = nextDigRune(); return id ? buyRune(id) : { ok: false }; }
    const skillSlotCost = () => runeCost("skill_slot");
    function buySkillSlot() { return buyRune("skill_slot"); }
    function setSkill(i, id) {
      if (i < 0 || i >= S.slots.length || (id && !S.skills.includes(id))) return { ok: false };
      const j = id ? S.slots.indexOf(id) : -1;
      if (j >= 0) { S.slots[j] = S.slots[i]; S.skillCd[j] = S.slots[j] ? SKILLS[S.slots[j]].cd * 0.5 : 0; }
      S.slots[i] = id; S.skillCd[i] = id ? SKILLS[id].cd * 0.5 : 0;
      return { ok: true };
    }
    function regionInfo(id) {
      const R = REGIONS[id];
      const kinds = [...new Set(R.kinds)].map(k => KINDS[k]);
      return { id, scale: R.scale, bounty: R.bounty, packCd: R.pack_cd, packP: R.pack_p ?? B.pack_base_p, party: R.party, unlock: R.unlock, kinds: kinds.map(k => k.id), traits: [...new Set(kinds.flatMap(k => k.traits || []))], skills: [...new Set(kinds.flatMap(k => (k.act || []).map(a => a.id).filter(Boolean)))], open: S.open.includes(id), cleared: S.cleared.includes(id), raid: R.raid, raidBoss: R.raid_boss, pool: R.pool };
    }

    // ---------- 存档、离线 ----------
    function exportSave() { S.lastSeen = Date.now(); return JSON.stringify({ S }); }
    function loadSave(raw, now) {
      try {
        const d = typeof raw === "string" ? JSON.parse(raw) : raw;
        if (!d || !d.S || d.S.version !== DATA.version) return false;
        S = d.S;
        S.runes = S.runes || {};
        S.recentParties = S.recentParties || [];
        S.autoFeed = S.autoFeed || [];
        for (const m of S.mobs) { if (!B.mob_xp_on) { m.lv = 1; m.xp = 0; } m.rar = mobRar(m); m.star = m.rar + 1; m.ilvl = m.ilvl || 1; m.affixes = m.affixes || []; }
        if (S.autoOpenOn === undefined) S.autoOpenOn = true;
        if (S.autoScrapOn === undefined) S.autoScrapOn = true;
        if (!S.feats) checkFeats(true);  // 旧存档：已经满足的功能直接开，不弹提示
        rng = splitmix64((S.seed + Math.floor(S.time * 1000)) >>> 0);
        fxQ = [];
        now = now ?? Date.now();
        const away = Math.min(offlineCapS(), Math.max(0, (now - (S.lastSeen || now)) / 1000)) * (B.time_scale || 1);  // 换成局内秒
        S.offline = null;
        if (away > 60) {
          const rate = offlineRate();
          const gain = Math.round(S.mpsAvg * away * rate);
          S.magic += gain; S.totalMagic += gain;
          const finished = S.partiesStopped + S.partiesLost;
          const xpRate = (S.partiesStopped * B.mob_xp_stop + S.partiesLost * B.mob_xp_defense) / Math.max(1, S.time);
          const mobXp = finished && B.mob_xp_on ? Math.floor(xpRate * away * rate) : 0;
          for (const uid of garrison()) awardMobXp(uid, mobXp);
          const cap = packCap();
          const ppm = S.packsPerMinAvg || (stopsIn(S.region) > 0 ? 0.5 : 0);
          let offlinePacks = Math.min(Math.max(0, cap - S.packs.length), Math.floor(ppm * (away / 60) * rate));
          if (offlinePacks === 0 && away >= 300 && stopsIn(S.region) > 0 && S.packs.length < cap) offlinePacks = 1;
          for (let i = 0; i < offlinePacks; i++) {
            S.packs.push(makeHuntPack(S.region, rollTier([])));
            S.packsGot++;
          }
          S.offline = { secs: Math.round(away / (B.time_scale || 1)), gain, mobXp, packs: offlinePacks, huntRegion: offlinePacks > 0 && S.huntTargets?.[S.region] ? S.region : null };
        }
        S.lastSeen = now;
        return true;
      } catch (e) { return false; }
    }

    if (!(saved && loadSave(saved, opts && opts.now))) startNew(opts && opts.seed);
    // 旧存档打退过的地区后面新加了地区时，补开
    for (const r of DATA.regions) if (r.unlock && S.cleared.includes(r.unlock) && !S.open.includes(r.id)) S.open.push(r.id);

    return {
      DATA, ITEMS, MOBS, BOSSES, KINDS, REGIONS, SKILLS, AFFIX, REACTIONS, RUNES,
      get state() { return S; },
      region, findItem, findMob, findGear, gearKind, findBoss, placeOf, itemSc, mobMax, mobXpNeed, bossMax, itemCd, BT, bossTree, btNode, btLv, bossTalPoints, bossTalReqOk, canBossTal, buyBossTal, resetBossTal, bossSoulsNeed, goalTier, goalBonus, regionInfo,
      huntInfo, setHunt, liveMobs, liveBoss, floorClear, mergeable, scrapValue, scrapMagic, cubeMergeable, cubeMerge,
      mobMergeable, mergeMob, bossFood, feedBoss, feedValue, lockItem, mergeAll, scrapAll, cubeOdds, cubeNeed, reforgeCost, formIdOf, mobSkill, boss2,
      AUTO_FEATS, autoOn, setAutoFeat, runeLv, nodeLv, statOf, statSum, statMax, unlocked, runeCost, runeReqOk, canBuyRune, buyRune, packCap, packDropChance, packCdOf, packIn, offlineRate, offlineCapS, metrics, setAutoOpen, setAutoScrap,
      rerollCost, socketGlyph, unsocketGlyph, mergeGlyph, glyphMergeable, findGlyph, wordOf, scrapMobValue, scrapMobMagic, power, markSeen, markAllSeen, autoScrapMax, autoScrapCap, socketsOf, sockKind, SOCK, usedSockets, pairOn, tierMax, itemSlotCost, mobSlotCost, digCost, skillSlotCost, reviveMul,
      step, drainFx, magicPerSec, setRegion, startRaid, raidReady, openPack, install, uninstall,
      raidNeed, stopsIn, deployAll, deployCount, pw, setHeat, setAutoHeat, heatOf, heatMaxOf, heatCapOf, autoFill, levelBoss, scrap, scrapMob, merge, reroll, reforge, buySlot, dig, buySkillSlot, setSkill,
      FEATS, featOpen, jailCap, captureOpen, leaderOpen, recruitCost, ransomOf, recruit, release, findJail, actsOf, heroOf, runeOpen,
      exportSave, loadSave, startNew, has, TAGS, chainCap, setForm, formOpen, formOf, recOf, awOf, mobSays, bossSays, whenOf, rosterNeed, ownMob, troopSize, bossXpNeed, mobInnate, sayW, raiseIlvl, ilvlUpCost, ilvlTarget, nextLadder, awaken, awCost, awTier, scrapGlyph
    };
  }
  return { createGame };
});
