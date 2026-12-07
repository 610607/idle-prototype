//! 世界地图上走（#447，`mech::travel`）：点一格按最短路一格一格走，每格 `world_step_secs`；
//! 天险走不进；走到地点上才能进它的小地图；不在总部的小队不出击。

use idle_engine::client::api::Engine;
use idle_engine::data::balance;
use idle_engine::mech::intent::Command;

const T0: i64 = 1_760_000_000;

fn world() -> (Engine, u32) {
    let e = Engine::new_map(1, T0, "test", "world").unwrap();
    let squad = e
        .state
        .cycle
        .squads()
        .find(|s| e.state.cycle.squad_fighters(s.id).next().is_some())
        .unwrap()
        .id;
    (e, squad)
}

/// 世界地图上写了小地图 `map` 的那一格。
fn place(e: &Engine, map: &str) -> idle_engine::kernel::geom::Cell {
    let cy = &e.state.cycle;
    (0..cy.tile_count() as idle_engine::kernel::geom::Cell)
        .find(|&i| cy.tile(i).skirmish.as_deref() == Some(map))
        .unwrap()
}

#[test]
fn a_squad_walks_tile_by_tile_and_can_go_in_only_where_it_stands() {
    let (mut e, squad) = world();
    let nest = place(&e, "nest");
    let sweep = Command::Sweep {
        squad,
        tile: nest,
        potions: 0,
        kit: vec![],
    };
    // 还在总部：进不去。
    assert!(e.command(&sweep).is_err());
    e.command(&Command::Travel { squad, tile: nest }).unwrap();
    let w = e.state.cycle.squad(squad).unwrap().walk.clone().unwrap();
    let steps = (w.path.len() - 1) as i64;
    assert_eq!(*w.path.last().unwrap(), nest);
    // 路上不出击、进不去。
    assert!(e
        .command(&Command::Sortie {
            squad,
            anchors: vec![nest],
            repeat: false
        })
        .is_err());
    let step = balance().world_step_secs;
    e.advance(T0 + step * steps - 1);
    assert!(e.command(&sweep).is_err());
    e.advance(T0 + step * steps);
    assert_eq!(idle_engine::mech::travel::here(&e.state, squad), nest);
    assert!(!idle_engine::mech::travel::walking(&e.state, squad));
    // 走过的路亮开了。
    assert!(w.path.iter().all(|&t| e.state.cycle.tile(t).revealed()));
    e.command(&sweep).unwrap();
}

#[test]
fn barriers_cannot_be_walked_into() {
    let (mut e, squad) = world();
    let cy = &e.state.cycle;
    let wall = (0..cy.tile_count() as idle_engine::kernel::geom::Cell)
        .find(|&i| cy.tile(i).terrain == idle_engine::mech::state::Terrain::Barrier)
        .unwrap();
    assert!(e.command(&Command::Travel { squad, tile: wall }).is_err());
}
