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
  (game.state.feats ??= {}).glyph = 1;  // 符文按功能开关要几十个宝箱后才掉（#646），这里直接开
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

test("功能按开关表露出：开局只有本层，宝箱、天赋、讨伐依次出现，开过不收回", () => {
  const game = createGame(content, null, { seed: 7 });
  for (const id of Object.keys(content.feats)) assert.equal(game.featOpen(id), false, id);
  const seen = [];
  simulate(game, 600, e => { if (e.type === "feat") seen.push(e.id); });
  assert.ok(seen.includes("tab_bag") && seen.includes("tab_rune"), seen.join());
  assert.equal(game.featOpen("merge"), false);
  assert.equal(game.cubeMerge(0, "item").ok, false);
  const back = createGame(content, game.exportSave());
  for (const id of seen) assert.ok(back.featOpen(id), id);
});

test("城主天赋树：要先点前置；同一种加成分在几个节点；加格、开层、自动开箱", () => {
  const game = createGame(content, null, { seed: 42 });
  const st = game.state;
  st.magic = 1e9;
  assert.equal(game.buyRune("dig_b3").ok, false);
  const slots = st.floors[0].items.length;
  assert.ok(game.buyRune("slot_cap").ok);
  assert.equal(st.floors[0].items.length, slots + 1);
  assert.ok(game.buyRune("dig_b2").ok);
  assert.equal(st.floors.length, 2);
  assert.equal(game.buyRune("auto_open").ok, false);
  for (const id of ["drop_rate", "pack_luck", "pack_stash", "drop_rate_2", "auto_open"]) assert.ok(game.buyRune(id).ok, id);
  assert.equal(game.runeLv("drop_rate"), 2);
  assert.equal(game.nodeLv("drop_rate_1"), 1);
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

// 12-12 收编（#630）：生命和士气一起打空的冒险者降服，开商道后关进牢房；收编成部下用同一张角色卡
function breakOne(game, pickV) {
  for (let i = 0; i < 600; i++) {
    game.step(0.1); game.drainFx();
    const v = game.state.visitors.find(x => !x.done && x.state === "fight" && pickV(x));
    if (v) { v.hp = 0; v.sp = 0; simulate(game, 2); return v; }
  }
  return null;
}
test("降服：商道开放前只给赏金，开放后进牢房；收编成部下、放掉换赎金", () => {
  const game = createGame(content, null, { seed: 5 });
  const st = game.state;
  const v0 = breakOne(game, () => true);
  assert.equal(v0.end, "dual");
  assert.equal(game.jailCap(), 0);
  st.open.push("trade");
  assert.equal(game.jailCap(), 1);
  const v1 = breakOne(game, () => true);
  assert.equal(v1.end, "captured");
  assert.equal(st.jail.length, 1);
  const v2 = breakOne(game, () => true);
  assert.equal(v2.end, "dual", "满了只给赏金");
  const e = st.jail[0];
  st.magic = 1e9;
  const r = game.recruit(e.id);
  assert.ok(r.ok);
  const m = game.findMob(r.uid);
  assert.equal(m.id, e.kind);
  assert.equal(e.visitorId, v1.id);
  assert.equal(m.visitorId, v1.id);
  const restored = createGame(content, game.exportSave());
  assert.equal(restored.findMob(m.uid).visitorId, v1.id);
  assert.equal(game.MOBS[m.id].from, e.kind);
  assert.equal(st.jail.length, 0);
  // 商人不收编，只换赎金
  st.jail.push({ id: 9999, kind: "merchant", rar: 0, bounty: 100, region: "trade" });
  assert.equal(game.recruitCost(st.jail[0]), null);
  assert.equal(game.recruit(9999).ok, false);
  const before = st.magic;
  assert.ok(game.release(9999).ok);
  assert.ok(st.magic > before);
});
test("技能句子两边通用：牧师在冒险者队里奶冒险者，收编后奶部下", () => {
  const game = createGame(content, null, { seed: 3 });
  const st = game.state;
  st.open.push("trade");
  st.jail = [{ id: 1, kind: "priest", rar: 0, bounty: 10, region: "trade", ilvl: 1 }];
  st.magic = 1e9;
  const m = game.findMob(game.recruit(1).uid);
  game.install("mob", m.uid, 0, 0);
  const mate = game.findMob(st.floors[0].mobs.find(u => u && u !== m.uid));
  let healed = false;
  for (let i = 0; i < 3000 && !healed; i++) {
    if (mate.revive <= 0) mate.hp = Math.max(1, Math.round(game.mobMax(mate).hp * 0.3));
    const was = mate.hp;
    game.step(0.1); game.drainFx();
    if (mate.revive <= 0 && mate.hp > was + 1 && st.visitors.some(v => !v.done && v.fi === 0)) healed = true;
  }
  assert.ok(healed);
  assert.ok((st.stat["act:o:every"] || 0) > 0);
});
test("勇者队长：开前哨后降服的队长收编成层主，已有同名就变觉醒石", () => {
  const game = createGame(content, null, { seed: 4 });
  const st = game.state;
  st.open.push("trade", "outpost");
  st.magic = 1e9;
  st.jail = [{ id: 1, kind: "knight", rar: 3, bounty: 10, region: "outpost", leader: true, lv: 6 }, { id: 2, kind: "knight", rar: 3, bounty: 10, region: "outpost", leader: true, lv: 6 }];
  const r = game.recruit(1);
  assert.equal(r.kind, "boss");
  const b = game.findBoss(r.uid);
  assert.equal(b.id, "hero_knight");
  assert.equal(b.visitorId, 1, "旧牢房记录沿用牢房编号");
  assert.equal(b.lv, 6);
  const souls = st.souls || 0;
  assert.equal(game.recruit(2).kind, "soul");
  assert.ok(st.souls > souls);
});

test("火狐和月蛾可以追踪、开箱、上阵、化形并打出对应属性", () => {
  const game = createGame(content, null, { seed: 7 }), st = game.state;
  st.open.push("border", "trade");
  for (const [slot, id, region] of [[0, "fox", "border"], [1, "moth", "trade"]]) {
    const hunt = "mob:" + id;
    assert.ok(game.setHunt(region, hunt).ok);
    for (let i = 0; i < 40 && !st.mobs.some(m => m.id === id); i++) {
      st.packs.push({ region, hunt, tier: 1, raid: false });
      game.openPack();
    }
    const mob = st.mobs.find(m => m.id === id);
    assert.ok(mob);
    assert.ok(game.install("mob", mob.uid, 0, slot).ok);
    st.mrec ??= {};
    st.mrec[id] = { strike: 80, part: 1200 };
    assert.ok(game.setForm(mob.uid, game.MOBS[id].forms[1].id).ok);
  }
  const elements = new Set();
  simulate(game, 24, event => {
    if (event.type === "hit" && event.src === "mob") elements.add(event.elem);
  });
  assert.ok(elements.has("fire") && elements.has("dark"));
});
