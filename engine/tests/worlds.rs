//! 世界（#257，家与远征骨架第 1 步）：另一张大地图换进来推进，和单独推进逐字节相同。

use idle_engine::mech::sim;
use idle_engine::mech::state::GameState;
use idle_engine::mech::worlds::{self, World};

const START: i64 = 1_000_000;

fn game(seed: u64) -> GameState {
    let mut s = sim::new_game(seed, START, "test");
    idle_engine::mech::sim::start_map(&mut s, "world").unwrap();
    s.cycle.unlocks = None;
    s
}

fn as_world(s: GameState) -> World {
    World::from_game(s)
}

/// 一张图推进以后的样子：图内的局面、随机流、事件记录、推进到的时刻。
fn map_json(s: &GameState) -> String {
    serde_json::to_string(&(&s.time, &s.rng, &s.cycle, &s.events)).unwrap()
}

fn world_json(w: &World) -> String {
    serde_json::to_string(&(&w.time, &w.rng, &w.cycle, &w.events)).unwrap()
}

/// 编号计数器两张图共用（`GameState::next_id`），这样人和东西以后在两张图之间走也不会撞号；
/// 所以另一张图拿到的事件、战报编号和单独推进时不同。比较时把这两样编号抹掉。
fn without_ids(json: &str) -> serde_json::Value {
    let mut v: serde_json::Value = serde_json::from_str(json).unwrap();
    for e in v[3].as_array_mut().unwrap() {
        let e = e.as_object_mut().unwrap();
        e.remove("id");
        e.remove("report");
    }
    v
}

#[test]
fn swapping_twice_changes_nothing() {
    let mut home = game(1);
    let before = serde_json::to_string(&home).unwrap();
    let mut w = as_world(game(2));
    let away_before = world_json(&w);
    worlds::swap(&mut home, &mut w);
    worlds::swap(&mut home, &mut w);
    assert_eq!(serde_json::to_string(&home).unwrap(), before);
    assert_eq!(world_json(&w), away_before);
}

#[test]
fn no_away_world_is_saved_as_before() {
    let s = game(3);
    let json = serde_json::to_string(&s).unwrap();
    assert!(!json.contains("\"away\""));
}

/// 家和另一张图同时推进 = 各自单独推进（中间没有出发和带回），分几段推和一口气推也一样。
#[test]
fn two_maps_advance_as_if_alone() {
    // 世界地图上没人管的图过一阵会停表（`paused_secs`），一口气推和分段推停得不一样；推的时长留在停表之前。
    let hours = 6;
    let target = START + hours * 3600;

    let mut home_alone = game(11);
    sim::advance(&mut home_alone, target);
    let mut away_alone = game(12);
    sim::advance(&mut away_alone, target);

    for chunks in [1i64, 7, 48] {
        let mut both = game(11);
        both.away = Some(Box::new(as_world(game(12))));
        for k in 1..=chunks {
            sim::advance(&mut both, START + (target - START) * k / chunks);
        }
        assert_eq!(map_json(&both), map_json(&home_alone), "家，分 {chunks} 段");
        let away = both.away.as_ref().unwrap();
        assert_eq!(
            without_ids(&world_json(away)),
            without_ids(&map_json(&away_alone)),
            "另一张图，分 {chunks} 段"
        );
    }
}

/// 带着另一张图存档、读档，再推进，和不存读档一样。
#[test]
fn away_world_survives_save_and_load() {
    let mut a = game(21);
    a.away = Some(Box::new(as_world(game(22))));
    sim::advance(&mut a, START + 3 * 3600);
    let json = serde_json::to_string(&a).unwrap();
    let mut b: GameState = serde_json::from_str(&json).unwrap();
    sim::advance(&mut a, START + 9 * 3600);
    sim::advance(&mut b, START + 9 * 3600);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
}
