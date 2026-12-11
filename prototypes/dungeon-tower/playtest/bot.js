// 通过玩家可用的符文树、开箱、魔盒、部署、讨伐入口跑挂机主干曲线。
// node playtest/bot.js [分钟=10] [种子=7] [idle]
const fs = require("fs"), path = require("path");
const DATA = JSON.parse(fs.readFileSync(path.join(__dirname, "../content/tower.json"), "utf8"));
const { createGame } = require("../web/engine.js");
const MIN = +(process.argv[2] || 10), SEED = +(process.argv[3] || 7), IDLE = process.argv[4] === "idle";
const g = createGame(DATA, null, { seed: SEED });
const S = () => g.state;

const RUNE_PRIO = [
  "greed_magic", "legion_atk", "drop_rate", "slot_cap", "dig_b2",
  "legion_hp", "legion_trap", "pack_luck", "skill_slot", "auto_open",
  "greed_bounty", "auto_scrap", "greed_alch", "legion_xp", "pack_stash",
  "dig_b3", "greed_offline"
];

let regionT = 0;
const retryT = {};
function act() {
  const st = S();
  while (st.packs.length) g.openPack();
  // 优先点最便宜的可用符文（带轻微分支偏好）
  for (let guard = 0; guard < 20; guard++) {
    const avail = RUNE_PRIO
      .filter(id => g.canBuyRune(id))
      .map(id => ({ id, cost: g.runeCost(id), lv: g.runeLv(id) }))
      .sort((a, b) => a.cost - b.cost);
    if (!avail.length) break;
    g.buyRune(avail[0].id);
  }
  g.mergeAll();
  for (let r = 0; r < 3; r++) while (g.cubeMerge(r).ok) {}
  g.deployAll();
  // 符文：同名同档三合一，再按档位从高到低插进上阵装备的空孔
  for (const gl of (st.glyphs || []).slice()) if (g.findGlyph(gl.uid)) while (g.mergeGlyph(gl.uid).ok) {}
  for (const f of st.floors) for (const [kind, arr] of [["item", f.items], ["mob", f.mobs]]) for (const uid of arr) {
    const gear = uid && g.findGear(uid); if (!gear) continue;
    for (const gl of (st.glyphs || []).slice().sort((a, b) => b.t - a.t)) {
      if (g.usedSockets(gear) >= g.socketsOf(gear)) break;
      g.socketGlyph(gear.uid, gl.uid);
    }
  }
  // 同名道具换上底数更高的（装备等级/稀有度）
  st.floors.forEach((f, fi) => f.items.forEach((uid, si) => {
    const cur = uid && g.findItem(uid); if (!cur) return;
    const better = st.items.filter(x => x.id === cur.id && !g.placeOf("item", x.uid) && g.itemSc(x) > g.itemSc(cur) * 1.05).sort((a, b) => g.itemSc(b) - g.itemSc(a))[0];
    if (better) g.install("item", better.uid, fi, si);
  }));
  st.floors.forEach((f, fi) => f.mobs.forEach((uid, si) => {
    const cur = uid && g.findMob(uid); if (!cur) return;
    const better = st.mobs.filter(x => !g.placeOf("mob", x.uid) && g.mobMax(x).atk > g.mobMax(cur).atk * 1.05).sort((a, b) => g.mobMax(b).atk - g.mobMax(a).atk)[0];
    if (better) g.install("mob", better.uid, fi, si);
  }));
  for (const [i, id] of st.slots.entries()) {
    const available = st.skills.find(s => !st.slots.includes(s));
    if (!id && available) g.setSkill(i, available);
  }
  for (const b of st.bosses.slice()) {
    if (g.placeOf("boss", b.uid)) {
      while (g.feedBoss(b.uid).ok) {}
      while (g.levelBoss(b.uid).ok) {}
    }
  }
  // 换区：新区拦不住（近一分钟拦下不到一半）就退回上一区刷，过 5 分钟再试
  if (!st.raid) {
    const order = DATA.regions.map(r => r.id).filter(id => st.open.includes(id));
    const i = order.indexOf(st.region), rate = g.metrics().stopRate;
    if (st.time - regionT > 180 && rate < 50 && i > 0) { retryT[st.region] = st.time + 300; g.setRegion(order[i - 1]); regionT = st.time; }
    else if (st.time - regionT > 60 && rate >= 85 && i < order.length - 1 && st.time >= (retryT[order[i + 1]] || 0)) { g.setRegion(order[i + 1]); regionT = st.time; }
  }
  if (g.raidReady() && !st.cleared.includes(st.region)) g.startRaid();
}

const rows = [];
const decisionInterval = (IDLE ? 300 : 15) * 10;
let prevMagic = 0;
for (let t = 0; t < MIN * 60 * 10; t++) {
  g.step(0.1); g.drainFx();
  if (t % decisionInterval === 0) act();
  if (t % 600 === 599) {
    const s = S(), m = g.metrics();
    const runeSum = Object.values(s.runes || {}).reduce((a, b) => a + b, 0);
    rows.push({
      min: Math.round(s.time / 60),
      mpm: Math.round(s.totalMagic - prevMagic),
      magic: Math.round(s.magic),
      total: Math.round(s.totalMagic),
      runes: runeSum,
      fl: s.floors.length,
      reg: s.region,
      ppm: m.packsPerMin,
      packs: s.packsGot,
      stopPct: m.stopRate,
      heat: g.heatOf(s.region) + "/" + g.heatMaxOf(s.region),
      mobLv: Math.round(s.mobs.reduce((a, x) => a + x.lv, 0) / Math.max(1, s.mobs.length))
    });
    prevMagic = s.totalMagic;
  }
}
console.table(rows);
if (process.env.SAVE_OUT) fs.writeFileSync(process.env.SAVE_OUT, g.exportSave());
