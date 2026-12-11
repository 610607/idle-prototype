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

test("starting guards earn experience; reserve guards and empty floors add no power", () => {
  const game = createGame(content, null, { seed: 7 });
  const [guard, reserve] = game.state.mobs;
  game.uninstall("mob", reserve.uid);
  simulate(game, 100);
  assert.ok(guard.lv > 1);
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
    assert.equal(game.digCost(), null);
    assert.equal(game.dig().ok, false);
    assert.equal(content.regions.length, 2);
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
