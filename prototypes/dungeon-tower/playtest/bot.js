// 通过玩家可用的符文树、开箱、魔盒、部署、讨伐入口跑挂机主干曲线。
// node playtest/bot.js [分钟=10] [种子=7] [idle]
const fs = require("fs"), path = require("path");
const DATA = JSON.parse(fs.readFileSync(path.join(__dirname, "../content/tower.json"), "utf8"));
const { createGame } = require("../web/engine.js");
const MIN = +(process.argv[2] || 10), SEED = +(process.argv[3] || 7), IDLE = process.argv[4] === "idle";
const g = createGame(DATA, null, { seed: SEED });
const S = () => g.state;

const act = require("./policy.js")(g, DATA);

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
