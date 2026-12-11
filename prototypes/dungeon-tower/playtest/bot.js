// 第二版机器人：贪心玩法，按分钟打出收入、层数、地区、卡包。
// node playtest/bot.js [分钟=30] [种子=7] [idle]   idle = 每 5 分钟才操作一次
const fs = require("fs"), path = require("path");
const DATA = JSON.parse(fs.readFileSync(path.join(__dirname, "../content/tower.json"), "utf8"));
const { createGame } = require("../web/engine.js");
const MIN = +(process.argv[2] || 30), SEED = +(process.argv[3] || 7), IDLE = process.argv[4] === "idle";
const g = createGame(DATA, null, { seed: SEED });
const S = () => g.state;
const itemPower = it => g.itemSc(it) * (1 + it.affixes.length * 0.4);
let lostMark = 0, heatT = 0;
function act() {
  while (S().packs.length) g.openPack();
  // 悬赏等级：一分钟没人逃走就往上调，有人逃走就降一级
  // 地区：开了新地区且能打就换（看最近有没有被逃）
  const last = S().open[S().open.length - 1];
  if (last !== S().region && !S().raid && S().time - heatT > 60) g.setRegion(last);
  if (S().partiesLost > lostMark) { lostMark = S().partiesLost; heatT = S().time; }
  // 讨伐：能叫就叫，但最近一分钟有人逃走就先等
  if (g.raidReady() && S().time - heatT > 60) g.startRaid();
  // 摆放：首领、小怪、道具，最好的放深层
  for (let fi = S().floors.length - 1; fi >= 0; fi--) {
    const fl = S().floors[fi];
    if (!fl.boss) { const b = S().bosses.filter(b => !g.placeOf("boss", b.uid)).sort((a, c) => c.lv - a.lv)[0]; if (b) g.install("boss", b.uid, fi); }
    for (let si = 0; si < fl.mobs.length; si++) if (!fl.mobs[si]) { const m = S().mobs.filter(m => !g.placeOf("mob", m.uid)).sort((a, c) => g.mobMax(c).hp * g.mobMax(c).atk - g.mobMax(a).hp * g.mobMax(a).atk)[0]; if (m) g.install("mob", m.uid, fi, si); }
    for (let si = 0; si < fl.items.length; si++) {
      const cur = fl.items[si] && g.findItem(fl.items[si]);
      const best = S().items.filter(i => !g.placeOf("item", i.uid)).sort((a, c) => itemPower(c) - itemPower(a))[0];
      if (best && (!cur || itemPower(best) > itemPower(cur) * 1.2)) g.install("item", best.uid, fi, si);
    }
  }
  g.mergeAll();
  for (const b of S().bosses.slice()) if (g.placeOf("boss", b.uid)) { while (g.feedBoss(b.uid).ok); }
  for (const b of S().bosses) while (g.levelBoss(b.uid).ok);
  if (S().mobs.length > 14) for (const m of S().mobs.filter(m => !g.placeOf("mob", m.uid)).sort((a, c) => a.star - c.star || a.lv - c.lv).slice(0, S().mobs.length - 14)) g.scrapMob(m.uid);
  const spare = S().items.filter(i => !g.placeOf("item", i.uid));
  if (spare.length > 8) for (const it of spare.sort((a, c) => itemPower(a) - itemPower(c)).slice(0, spare.length - 8)) g.scrap(it.uid);
  for (let i = 0; i < S().slots.length; i++) if (!S().slots[i]) { const s = S().skills.find(x => !S().slots.includes(x)); if (s) g.setSkill(i, s); }
  // 花钱：挖层 > 技能槽 > 买位 > 升小怪 > 强化 > 复活
  for (let guard = 0; guard < 200; guard++) {
    const opts = [];
    const dc = g.digCost(); if (dc != null) opts.push([dc * 0.6, () => g.dig()]);
    const sc = g.skillSlotCost(); if (sc != null && S().skills.length > S().slots.length) opts.push([sc * 0.7, () => g.buySkillSlot()]);
    S().floors.forEach((f, fi) => { const a = g.itemSlotCost(f); if (a != null) opts.push([a, () => g.buySlot(fi, "item")]); const b = g.mobSlotCost(f); if (b != null && S().mobs.length > S().floors.reduce((n, f) => n + f.mobs.length, 0) - 1) opts.push([b, () => g.buySlot(fi, "mob")]); });
    for (const f of S().floors) for (const u of f.mobs) if (u) { const m = g.findMob(u); opts.push([g.mobLvCost(m), () => g.levelMob(u)]); }
    for (const f of S().floors) for (const u of f.items) if (u) { const it = g.findItem(u), c = g.enhCost(it); if (c) opts.push([c * 1.3, () => g.enhance(u)]); }
    const rc = g.reviveCost(); if (rc) opts.push([rc * 1.5, () => g.buyRevive()]);
    opts.sort((a, b) => a[0] - b[0]);
    const o = opts.find(o => o[0] <= S().magic * 1.0);
    if (!o || !o[1]().ok) break;
  }
}
const rows = [];
let lastAct = -1e9, prevMagic = 0;
for (let t = 0; t < MIN * 60 * 10; t++) {
  g.step(0.1); g.drainFx();
  if (!IDLE || S().time - lastAct >= 300) { if (t % 10 === 0) { act(); lastAct = S().time; } }
  if (t % 600 === 599) {
    const s = S();
    rows.push({ min: Math.round(s.time / 60), mps: Math.round((s.totalMagic - prevMagic) / 60), total: s.totalMagic, floors: s.floors.length, region: s.region, open: s.open.length, packs: s.packsGot, stop: s.partiesStopped, lost: s.partiesLost, esc: s.escapes, heat: g.heatOf(s.region) + "/" + g.heatMaxOf(s.region), mobLv: Math.round(s.mobs.reduce((a, m) => a + m.lv, 0) / Math.max(1, s.mobs.length)), dust: Math.round(s.dust) });
    prevMagic = s.totalMagic;
  }
}
if (process.env.BRIEF) { const at = []; rows.forEach(r => { if (!at[r.open - 1]) at[r.open - 1] = r.min; }); console.log("开区（分钟）", at.join(" "), "末分钟收入", rows[rows.length - 1].mps, "小怪均级", rows[rows.length - 1].mobLv, "悬赏", rows[rows.length - 1].heat); } else console.table(rows);
if (process.env.SAVE_OUT) fs.writeFileSync(process.env.SAVE_OUT, g.exportSave());
