// 事件覆盖表：每件事有哪些东西接（句子 at）、哪些东西让它发生得更多（标 makes）。
// 流派从产出和接收挤在一起的地方长出来（方案页 https://claude.ai/artifact/Wn68dA4kq4C8N2hPsg2VjJ ）；
// 每件事至少 3 件接收、来自两类以上，不够就列出来。node playtest/coverage.js [--strict]
const fs = require("fs"), path = require("path");
const D = JSON.parse(fs.readFileSync(path.join(__dirname, "../content/tower.json"), "utf8"));
const EVENTS = ["enter", "hit", "apply", "heal", "leave", "down", "flee", "mdown", "rise", "boss", "strike", "cast"];
const INNER = ["hit", "strike", "cast"];  // 自己出手、打中：句子读得到，但不算一件“世面上的事”
const HITS = Object.keys(D.hits || {});
const lis = {}, mk = {};
for (const e of EVENTS) { lis[e] = []; mk[e] = []; }
const add = (tab, e, cat, id) => { if (tab[e]) tab[e].push(cat + ":" + id); };
const scan = (cat, list) => {
  for (const x of list || []) {
    const says = [...(x.say || []), ...(x.forms || []).flatMap(f => f.say || []), ...(x.aw || []).flatMap(a => a.say || []), ...((x.skill2 && x.skill2.say) || [])];
    for (const at of new Set(says.map(s => s.at))) add(lis, at, cat, x.id);
    if (x.at) add(lis, x.at, cat, x.id);
    for (const e of x.makes || []) add(mk, e, cat, x.id);
  }
};
scan("mob", D.mobs); scan("item", D.items); scan("boss", D.bosses); scan("kind", D.kinds); scan("glyph", D.affixes); scan("rule", D.rules);
for (const r of D.reactions || []) add(lis, HITS.includes(r.on) ? "hit" : r.on === "finish" ? "down" : r.on, "rx", r.id);
let bad = 0;
const rows = EVENTS.map(e => {
  const cats = new Set(lis[e].map(x => x.split(":")[0]));
  const ok = INNER.includes(e) || (lis[e].length >= 3 && cats.size >= 2);
  if (!ok) bad++;
  return { event: e, listen: lis[e].length, kinds: [...cats].join(","), makes: mk[e].length, ok: ok ? "" : "缺" };
});
console.table(rows);
if (process.argv.includes("--strict") && bad) process.exit(1);
