//! 最小环第 1 步（12-07）：世界地图上只有据点、小镇、地下城三个地点，每个都能反复进出，
//! 打赢了也不会变成能占的地。

use idle_engine::client::api::Engine;
use idle_engine::mech::intent::Command;
use idle_engine::mech::{missions, scene};

const T0: i64 = 1_760_000_000;

fn world() -> Engine {
    Engine::from_state(scene::build_named("world_start", T0, "test").unwrap())
}

fn squad(e: &Engine) -> u32 {
    e.state.cycle.squads().next().unwrap().id
}

#[test]
fn the_world_holds_three_places_that_open_again_and_again() {
    let mut e = world();
    let places = missions::sweepable(&e.state);
    assert_eq!(places.len(), 3, "stronghold, town and dungeon");
    for &(tile, _) in &places {
        assert!(e.state.cycle.tile(tile).revisit);
    }
    let sq = squad(&e);
    // 每个地点进去、离开，再进一次都行。
    for &(tile, _) in &places {
        for _ in 0..2 {
            e.command(&Command::Sweep {
                squad: sq,
                tile,
                potions: 0,
                kit: vec![],
            })
            .unwrap();
            e.command(&Command::MissionLeave).unwrap();
            let t = e.state.time;
            e.advance(t + 1);
            assert!(e.state.cycle.errand.is_none(), "left {tile}");
        }
        assert_eq!(missions::sweepable(&e.state).len(), 3);
    }
}

#[test]
fn winning_in_the_dungeon_does_not_make_it_claimable() {
    let mut e = world();
    let (tile, groups) = missions::sweepable(&e.state)
        .into_iter()
        .max_by_key(|x| x.1)
        .unwrap();
    assert!(groups > 0, "the dungeon has foes");
    let sq = squad(&e);
    e.command(&Command::Sweep {
        squad: sq,
        tile,
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    e.command(&Command::MissionFight).unwrap();
    let t = e.state.time;
    e.advance(t + 1);
    assert!(!e.state.cycle.is_claimable(tile));
    assert!(!e.state.cycle.is_owned(tile));
    assert!(missions::sweepable(&e.state).iter().any(|x| x.0 == tile));
}

fn dungeon(e: &Engine) -> u16 {
    missions::sweepable(&e.state)
        .into_iter()
        .max_by_key(|x| x.1)
        .unwrap()
        .0
}

fn enter(e: &mut Engine, tile: u16) {
    let sq = squad(e);
    e.command(&Command::Sweep {
        squad: sq,
        tile,
        potions: 0,
        kit: vec![],
    })
    .unwrap();
}

#[test]
fn the_dungeon_keeps_what_was_cleared_and_refills_on_the_wall_clock() {
    let mut e = world();
    let tile = dungeon(&e);
    let map = idle_engine::data::content()
        .skirmish(e.state.cycle.tile(tile).skirmish.as_deref().unwrap())
        .unwrap();
    assert!(map.respawn_secs > 0);
    enter(&mut e, tile);
    // 打掉第一组（直接改局面：这里只看冻结和补怪）。
    let sk = e
        .state
        .cycle
        .errand
        .as_mut()
        .unwrap()
        .skirmish
        .as_mut()
        .unwrap();
    sk.alive[0] = false;
    sk.alive[1] = false;
    sk.loot.add(&map.groups[0].loot);
    let before = e.state.cycle.resources.clone();
    e.command(&Command::MissionLeave).unwrap();
    let t = e.state.time;
    e.advance(t + 1);
    assert!(e.state.cycle.errand.is_none());
    let frozen = e.state.cycle.tile(tile).frozen.clone().unwrap();
    assert_eq!(&frozen.alive[..2], &[false, false]);
    // 战利品带回家。
    for (r, n) in map.groups[0].loot.nonzero() {
        assert!(n > 0);
        assert!(
            e.state.cycle.resources[r] >= before[r] + n,
            "loot came home"
        );
    }
    // 马上回去：打掉的还没回来。
    enter(&mut e, tile);
    let alive = e
        .state
        .cycle
        .errand
        .as_ref()
        .unwrap()
        .skirmish
        .as_ref()
        .unwrap()
        .alive
        .clone();
    assert_eq!(&alive[..2], &[false, false]);
    e.command(&Command::MissionLeave).unwrap();
    let t = e.state.time;
    e.advance(t + 1);
    // 过一个补怪间隔：回来一组；再过很久：最多回满。
    let t = e.state.time;
    e.advance(t + map.respawn_secs);
    enter(&mut e, tile);
    let alive = e
        .state
        .cycle
        .errand
        .as_ref()
        .unwrap()
        .skirmish
        .as_ref()
        .unwrap()
        .alive
        .clone();
    assert_eq!(alive.iter().filter(|a| !**a).count(), 1);
    e.command(&Command::MissionLeave).unwrap();
    let t = e.state.time;
    e.advance(t + 1 + 100 * map.respawn_secs);
    enter(&mut e, tile);
    let alive = e
        .state
        .cycle
        .errand
        .as_ref()
        .unwrap()
        .skirmish
        .as_ref()
        .unwrap()
        .alive
        .clone();
    assert!(alive.iter().all(|a| *a));
}
