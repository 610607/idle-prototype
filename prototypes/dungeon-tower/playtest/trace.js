// 参考轨迹（#653）：固定种子 + 机器人操作（policy.js），每隔一段记一份局面摘要。
// tower 写回 Rust 以后，Rust 版跑同样的种子和操作，出同样格式的一份，逐项比。
// node playtest/trace.js [分钟=120] [种子=7] [每隔几分钟记一次=10] > trace.json
// 时间都是局内秒（tower.json 的 time_scale 换算成真实时间）。
const fs = require("fs"), path = require("path");
const DATA = JSON.parse(fs.readFileSync(path.join(__dirname, "../content/tower.json"), "utf8"));
const { createGame } = require("../web/engine.js");
const MIN = +(process.argv[2] || 120), SEED = +(process.argv[3] || 7), EVERY = +(process.argv[4] || 10);
const g = createGame(DATA, null, { seed: SEED });
const act = require("./policy.js")(g, DATA);

const sorted = o => Object.fromEntries(Object.entries(o || {}).sort(([a], [b]) => a < b ? -1 : a > b ? 1 : 0));
function snap() {
  const s = g.state;
  return {
    t: Math.round(s.time),
    magic: Math.round(s.magic), total: Math.round(s.totalMagic), dust: Math.round(s.dust || 0),
    region: s.region, open: s.open.slice(), cleared: s.cleared.slice(),
    heat: Object.fromEntries(s.open.map(r => [r, g.heatOf(r)])),
    floors: s.floors.length, items: s.items.length, mobs: s.mobs.length, bosses: s.bosses.length,
    glyphs: (s.glyphs || []).length, skills: s.skills.length,
    runes: Object.values(s.runes || {}).reduce((a, b) => a + b, 0),
    visitors: s.visitors.length, parties: s.parties.length,
    stopped: s.partiesStopped, lost: s.partiesLost, kills: s.kills, flees: s.flees, escapes: s.escapes,
    packs: s.packsGot, feats: Object.keys(s.feats || {}).filter(k => s.feats[k]).sort(),
    ev: sorted(s.evN)
  };
}

const out = { seed: SEED, minutes: MIN, every: EVERY, version: DATA.version, rows: [] };
const STEP = 0.1, perMin = 60 / STEP, decide = 15 / STEP;
for (let t = 0; t < MIN * perMin; t++) {
  g.step(STEP); g.drainFx();
  if (t % decide === 0) act();
  if ((t + 1) % (EVERY * perMin) === 0) out.rows.push(snap());
}
process.stdout.write(JSON.stringify(out, null, 1) + "\n");
