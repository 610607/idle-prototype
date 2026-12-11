// 通过玩家可用的开包、部署、扩建、讨伐入口跑两区流程。
// node playtest/bot.js [分钟=10] [种子=7] [idle]   idle = 每 5 分钟才操作一次
const fs = require("fs"), path = require("path");
const DATA = JSON.parse(fs.readFileSync(path.join(__dirname, "../content/tower.json"), "utf8"));
const { createGame } = require("../web/engine.js");
const MIN = +(process.argv[2] || 10), SEED = +(process.argv[3] || 7), IDLE = process.argv[4] === "idle";
const g = createGame(DATA, null, { seed: SEED });
const S = () => g.state;
function act() {
  const st = S();
  while (st.packs.length) g.openPack();
  const dc = g.digCost();
  if (dc !== null && st.magic >= dc) g.dig();
  g.deployAll();
  for (const [fi, floor] of st.floors.entries()) {
    for (const kind of ["item", "mob"]) {
      const pool = kind === "item" ? st.items : st.mobs;
      const cost = kind === "item" ? g.itemSlotCost(floor) : g.mobSlotCost(floor);
      if (cost !== null && cost <= st.magic && pool.some(o => !g.placeOf(kind, o.uid))) {
        g.buySlot(fi, kind);
        g.deployAll();
      }
    }
  }
  if (st.skills.length > st.slots.length && g.skillSlotCost() !== null) g.buySkillSlot();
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
  const last = st.open[st.open.length - 1];
  if (last !== st.region && !st.raid) g.setRegion(last);
  if (g.raidReady() && !st.cleared.includes(st.region)) g.startRaid();
}
const rows = [];
const decisionInterval = (IDLE ? 300 : 15) * 10;
let prevMagic = 0;
for (let t = 0; t < MIN * 60 * 10; t++) {
  g.step(0.1); g.drainFx();
  if (t % decisionInterval === 0) act();
  if (t % 600 === 599) {
    const s = S();
    rows.push({ min: Math.round(s.time / 60), mps: Math.round((s.totalMagic - prevMagic) / 60), total: s.totalMagic, floors: s.floors.length, region: s.region, open: s.open.length, packs: s.packsGot, stop: s.partiesStopped, lost: s.partiesLost, esc: s.escapes, heat: g.heatOf(s.region) + "/" + g.heatMaxOf(s.region), mobLv: Math.round(s.mobs.reduce((a, m) => a + m.lv, 0) / Math.max(1, s.mobs.length)), dust: Math.round(s.dust) });
    prevMagic = s.totalMagic;
  }
}
if (process.env.BRIEF) { const at = []; rows.forEach(r => { if (!at[r.open - 1]) at[r.open - 1] = r.min; }); console.log("开区（分钟）", at.join(" "), "末分钟收入", rows[rows.length - 1].mps, "小怪均级", rows[rows.length - 1].mobLv, "悬赏", rows[rows.length - 1].heat); } else console.table(rows);
if (process.env.SAVE_OUT) fs.writeFileSync(process.env.SAVE_OUT, g.exportSave());
