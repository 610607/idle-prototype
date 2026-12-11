// Run with node --test prototypes/dungeon-tower/playtest/ten-minute.test.js.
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

test("guards gain no experience (gear only); reserve guards and empty floors add no power", () => {
  const game = createGame(content, null, { seed: 7 });
  const [guard, reserve] = game.state.mobs;
  game.uninstall("mob", reserve.uid);
  simulate(game, 100);
  assert.equal(guard.lv, 1);
  assert.equal(reserve.lv, 1);
  assert.equal(reserve.xp, 0);
  assert.equal(game.state.magic, content.balance.start_magic + game.state.totalMagic);
  const power = game.pw();
  game.install("mob", reserve.uid, 0, 1);
  assert.equal(game.pw(), power);
});

test("preview and filling vacancies preserve chosen trap order and earned drops", () => {
  function run(preview) {
    const game = createGame(content, null, { seed: 17 });
    const [spikes, chest] = game.state.items;
    game.install("item", chest.uid, 0, 0);
    game.setHunt(game.state.region, "mob:bat");
    for (let i = 0; i < 24; i++) {
      simulate(game, 10);
      if (preview) game.deployCount();
      while (game.state.packs.length) game.openPack();
    }
    assert.ok(game.dig().ok);
    const count = game.deployCount();
    assert.equal(game.deployAll().n, count);
    assert.deepEqual(game.state.floors[0].items, [chest.uid, spikes.uid]);
    assert.equal(game.digCost(), 18000);
    assert.equal(content.regions.length, 5);
    return [game.state.items, game.state.mobs, game.state.magic];
  }
  assert.deepEqual(run(true), run(false));
});

test("the trap after the chest pays out at the moment of the reaction", () => {
  function collect(swap) {
    const game = createGame(content, null, { seed: 7 });
    if (swap) game.install("item", game.state.items[1].uid, 0, 0);
    let spilled = 0;
    simulate(game, 120, event => {
      if (event.spill > 0) {
        assert.equal(event.rid, "fumble");
        assert.equal(event.fromFi, 0);
        spilled += event.spill;
      }
    });
    return spilled;
  }
  assert.ok(collect(true) > collect(false));
});

test("earned packs retain their regional target after switching targets and loading a save", () => {
  const game = createGame(content, null, { seed: 17 });
  assert.equal(game.setHunt("village", "item:barrel").ok, false);
  assert.ok(game.setHunt("village", "mob:bat").ok);
  simulate(game, 300);
  const tagged = game.state.packs.filter(p => p.hunt === "mob:bat");
  assert.ok(tagged.length >= 3);
  assert.ok(game.setHunt("village", "item:chest").ok);
  const restored = createGame(content, game.exportSave());
  assert.equal(restored.huntInfo("village").key, "item:chest");
  const draws = Array.from({ length: 3 }, () => restored.openPack());
  const catches = draws.flatMap(pack => pack.got).filter(drop => drop.hunt);
  assert.ok(catches.length > 0);
  assert.ok(catches.every(drop => drop.id === "bat" && drop.hunt.region === "village"));
});

test("rune tree scales trap power, expands floors/slots, and unlocks auto-open + auto-scrap", () => {
  const game = createGame(content, null, { seed: 42 });
  game.state.magic = 50000;
  assert.equal(game.buyRune("dig_b3").ok, false); // requires dig_b2
  assert.ok(game.buyRune("slot_cap").ok);
  assert.equal(game.state.floors[0].items.length, 3);
  assert.ok(game.buyRune("dig_b2").ok);
  assert.equal(game.state.floors.length, 2);
  assert.equal(game.state.floors[1].items.length, 3);
  assert.ok(game.buyRune("dig_b3").ok);
  assert.equal(game.state.floors.length, 3);

  const basePw = game.pw();
  assert.ok(game.buyRune("legion_atk").ok);
  assert.ok(game.buyRune("legion_trap").ok);
  assert.ok(game.pw() > basePw);

  // Unlock loot automation: drop_rate -> pack_luck -> auto_open -> auto_scrap
  assert.ok(game.buyRune("drop_rate").ok);
  assert.ok(game.buyRune("pack_luck").ok);
  assert.ok(game.buyRune("auto_open").ok);
  assert.ok(game.buyRune("auto_scrap").ok);
  let autoEvents = 0;
  simulate(game, 360, ev => { if (ev.type === "pack_auto") autoEvents++; });
  assert.ok(autoEvents > 0);
  assert.ok(game.state.autoFeed.length > 0);
  assert.ok(game.state.dust > 0);
});

test("cube 5-to-1 merges mixed-base items and offline settlement grants stacked packs", () => {
  const game = createGame(content, null, { seed: 99 });
  simulate(game, 240);
  while (game.state.packs.length) game.openPack();
  while (game.cubeMergeable(0).length < 5) {
    game.state.packs.push({ region: "village", raid: false, tier: 0 });
    game.openPack();
  }
  const before = game.cubeMergeable(0).length;
  const r = game.cubeMerge(0);
  assert.ok(r.ok);
  assert.equal(r.item.rar, 1);
  assert.equal(game.cubeMergeable(0).length, before - 5);

  const raw = game.exportSave();
  const future = Date.now() + 3600 * 1000;
  const resumed = createGame(content, raw, { now: future });
  assert.ok(resumed.state.offline);
  assert.ok(resumed.state.offline.gain > 0);
  assert.ok(resumed.state.offline.packs >= 1);
});
