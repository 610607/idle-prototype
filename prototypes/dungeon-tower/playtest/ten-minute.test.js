// tower 的十分钟回归：node --test prototypes/dungeon-tower/playtest/ten-minute.test.js
// 12-12 按现在的玩法重写（层主、宝箱冷却、符文镶嵌、城主天赋树），只测会长期留着的几条规矩。
const test = require("node:test");
const assert = require("node:assert/strict");
const content = require("../content/tower.json");
const { createGame } = require("../web/engine.js");

function simulate(game, seconds, observe = () => {}) {
  for (let tick = 0; tick < seconds * 10; tick++) {
    game.step(0.1);
    for (const event of game.drainFx()) observe(event);
  }
}
function openAll(game) { const got = []; while (game.state.packs.length) got.push(...game.openPack().got); return got; }
// 拿到至少 n 块符文：开局跑一段，再补宝箱
function withGlyphs(seed, n) {
  const game = createGame(content, null, { seed });
  simulate(game, 300);
  openAll(game);
  for (let i = 0; i < 200 && game.state.glyphs.length < n; i++) { game.state.packs.push({ region: "village", raid: false, tier: 2 }); openAll(game); }
  return game;
}

test("开局：一层、层主在 B1，部下不吃经验，仓库里的不加战力", () => {
  const game = createGame(content, null, { seed: 7 });
  const st = game.state;
  assert.equal(st.floors.length, 1);
  assert.equal(game.findBoss(st.floors[0].boss).id, content.start.boss);
  const [guard, reserve] = st.mobs;
  const power = game.pw();
  game.uninstall("mob", reserve.uid);
  simulate(game, 100);
  assert.equal(guard.lv, 1);
  assert.equal(reserve.xp || 0, 0);
  game.install("mob", reserve.uid, 0, 1);
  assert.equal(game.pw(), power);
});

test("十分钟挂机：拦下讨伐队、攒金币、掉宝箱", () => {
  const game = createGame(content, null, { seed: 7 });
  simulate(game, 600);
  const st = game.state;
  assert.ok(st.partiesStopped >= 20, `拦下 ${st.partiesStopped} 队`);
  assert.ok(st.packsGot >= 3, `宝箱 ${st.packsGot}`);
  assert.ok(st.magic > content.balance.start_magic);
  const got = openAll(game);
  assert.ok(got.length > 0);
});

test("开新层送层主，一键上阵的件数和真做的一样，不打乱原来的格子", () => {
  const game = createGame(content, null, { seed: 17 });
  const st = game.state;
  simulate(game, 300);
  openAll(game);
  st.magic = Math.max(st.magic, game.digCost());
  const order = st.floors[0].items.slice();
  assert.ok(game.dig().ok);
  assert.equal(st.floors.length, 2);
  assert.equal(game.findBoss(st.floors[1].boss).id, content.start.dig_bosses[0]);
  const n = game.deployCount();
  assert.equal(game.deployAll().n, n);
  // 原来放着的不挪位置：要么还在原格，要么被更强的顶掉
  order.forEach((u, si) => {
    const now = st.floors[0].items[si];
    if (now !== u) assert.ok(game.power("item", game.findItem(now)) > game.power("item", game.findItem(u)));
  });
  assert.equal(game.deployCount(), 0);
});

test("符文镶嵌：插上、拔出不损坏，装备被吃掉时符文退回", () => {
  const game = withGlyphs(27, 2);
  const st = game.state;
  const item = st.items.find(it => game.socketsOf(it) > game.usedSockets(it));
  assert.ok(item, "要有带空孔的道具");
  const gl = st.glyphs.find(g => !content.affixes.find(a => a.id === g.id)?.only || content.affixes.find(a => a.id === g.id).only === "item");
  const n0 = st.glyphs.length, a0 = item.affixes.length;
  assert.ok(game.socketGlyph(item.uid, gl.uid).ok);
  assert.equal(st.glyphs.length, n0 - 1);
  assert.equal(game.usedSockets(item), item.affixes.filter(a => a.gid != null).length);
  // 同一种不能插两次
  const dup = st.glyphs.find(g => g.id === gl.id);
  if (dup) assert.equal(game.socketGlyph(item.uid, dup.uid).ok, false);
  const ai = item.affixes.findIndex(a => a.gid === gl.uid);
  const r = game.unsocketGlyph(item.uid, ai);
  assert.ok(r.ok);
  assert.equal(r.glyph.id, gl.id);
  assert.equal(r.glyph.t, gl.t);
  assert.equal(st.glyphs.length, n0);
  assert.equal(item.affixes.length, a0);
  // 插回去再分解：符文回到符文栏
  assert.ok(game.socketGlyph(item.uid, gl.uid).ok);
  game.uninstall("item", item.uid);
  item.lock = false;
  assert.ok(game.scrap(item.uid).ok);
  assert.ok(st.glyphs.some(g => g.uid === gl.uid));
});

test("符文组合：凑齐种类就生效，拔掉一块就没了", () => {
  const game = createGame(content, null, { seed: 5 });
  const st = game.state;
  const word = content.words.find(w => w.need.length === 2) || content.words[0];
  const item = st.items[0];
  item.sockets = word.need.length;
  for (const id of word.need) st.glyphs.push({ uid: st.uidSeq++, id, t: 1, v: 1 });
  let made = null;
  for (const id of word.need) { const r = game.socketGlyph(item.uid, st.glyphs.find(g => g.id === id).uid); assert.ok(r.ok, id); made = r.word; }
  assert.equal(made, word.id);
  assert.equal(item.word, word.id);
  game.unsocketGlyph(item.uid, item.affixes.findIndex(a => a.id === word.need[0]));
  assert.notEqual(item.word, word.id);
});

test("城主天赋树：要先点前置；加格、开层、自动开箱", () => {
  const game = createGame(content, null, { seed: 42 });
  const st = game.state;
  st.magic = 1e9;
  assert.equal(game.buyRune("dig_b3").ok, false);
  const slots = st.floors[0].items.length;
  assert.ok(game.buyRune("slot_cap").ok);
  assert.equal(st.floors[0].items.length, slots + 1);
  assert.ok(game.buyRune("dig_b2").ok);
  assert.equal(st.floors.length, 2);
  for (const id of ["drop_rate", "pack_luck", "auto_open"]) assert.ok(game.buyRune(id).ok, id);
  let auto = 0;
  simulate(game, 600, ev => { if (ev.type === "pack_auto") auto++; });
  assert.ok(auto > 0);
});

test("存档读回来一样；离线一小时有收入", () => {
  const game = withGlyphs(99, 1);
  const item = game.state.items.find(it => game.socketsOf(it) > game.usedSockets(it));
  if (item) game.socketGlyph(item.uid, game.state.glyphs[0].uid);
  const raw = game.exportSave();
  const back = createGame(content, raw);
  assert.deepEqual(back.state.items, game.state.items);
  assert.deepEqual(back.state.glyphs, game.state.glyphs);
  const later = createGame(content, raw, { now: Date.now() + 3600 * 1000 });
  assert.ok(later.state.offline && later.state.offline.gain > 0);
});
