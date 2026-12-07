//! 装在别人身上的队员（docs/design-v2-tag-flow-impl.md 第 4b 步）：叠加层里一个既能出战又能
//! 装配的职业 `rider`（队员式的定义：职业 + 装备同一个 id）。引擎里没有为它写的代码：装上去
//! 是 `Cycle::ride` 看宿主的装备槽声明和它的“可装配”块，出战时宿主带着它（`UnitSpec::fitted`）。
//!
//! This file is its own test program, so the overlay touches no other test.

use idle_engine::client::api::Engine;
use idle_engine::data::{self, scene};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Post;
use idle_engine::mech::routes;
use idle_engine::mech::unit;

const SCENE: &str = r#"{"seed": 0, "elapsed_hours": 1, "own": ["H7", "G7", "I7"], "crew": [
  {"class": "vanguard", "rarity": 1, "squad": 0},
  {"class": "marksman", "rarity": 1, "squad": 0},
  {"class": "rider", "rarity": 1}
]}"#;

struct Game {
    e: Engine,
    host: u32,
    rider: u32,
    squad: u32,
}

fn game() -> Game {
    let _ = data::overlay(include_str!("overlay/rider.json"));
    let def = scene::parse(SCENE).unwrap();
    let state = idle_engine::mech::scene::build(&def, 1_760_000_000, "test").unwrap();
    let e = Engine::from_state(state);
    let cy = &e.state.cycle;
    let of = |class: &str| cy.operatives().find(|o| o.class() == class).unwrap().id.0;
    let squad = cy.squad_at(0).id;
    Game {
        host: of("vanguard"),
        rider: of("rider"),
        squad,
        e,
    }
}

fn post(g: &Game, id: u32) -> Post {
    let cy = &g.e.state.cycle;
    cy.post(cy.operative(id).unwrap())
}

fn fit(g: &mut Game) {
    g.e.command(&Command::Fit {
        host: g.host,
        op: g.rider,
    })
    .unwrap();
}

/// A fight on the first tile next to our ground with enemies on it.
fn tile(g: &Game) -> Cell {
    let cy = &g.e.state.cycle;
    cy.tiles()
        .find(|(i, t)| {
            !cy.is_owned(*i)
                && !t.waves.is_empty()
                && idle_engine::data::board::neighbors(*i).any(|n| cy.is_owned(n))
        })
        .map(|(i, _)| i)
        .expect("a fight next door")
}

#[test]
fn it_takes_the_field_alone_like_anyone() {
    let mut g = game();
    let members: Vec<u32> = g.e.state.cycle.members(g.squad).collect();
    let mut with = members.clone();
    with.push(g.rider);
    g.e.command(&Command::SetSquad {
        squad: g.squad,
        members: with,
    })
    .unwrap();
    assert_eq!(post(&g, g.rider), Post::Squad { squad: g.squad });
    let cy = &g.e.state.cycle;
    let u = unit::fielded(cy, cy.operative(g.rider).unwrap());
    let input = routes::route_battle(&g.e.state, &[u], tile(&g), false);
    assert!(battle::simulate(&input).rounds > 0);
}

#[test]
fn fitted_it_rides_with_its_host_and_takes_no_place() {
    let mut g = game();
    fit(&mut g);
    assert_eq!(post(&g, g.rider), Post::Fitted { host: g.host });
    assert!(
        !g.e.state.cycle.members(g.squad).any(|m| m == g.rider),
        "no place of its own"
    );
    let cy = &g.e.state.cycle;
    let host = unit::fielded(cy, cy.operative(g.host).unwrap());
    assert_eq!(host.fitted.len(), 1, "the host brings it");
    assert_eq!(host.fitted[0].entity.map(|e| e.0), Some(g.rider));
    let members: Vec<_> = cy
        .member_ops(g.squad)
        .map(|o| unit::fielded(cy, o))
        .collect();
    let r = battle::simulate(&routes::route_battle(&g.e.state, &members, tile(&g), false));
    let unit = r
        .units
        .iter()
        .find(|u| u.entity.map(|e| e.0) == Some(g.rider))
        .unwrap();
    assert_eq!(unit.host.as_deref(), Some(host.key.as_str()));
    // Taken off: back on the bench.
    g.e.command(&Command::Equip {
        op: g.host,
        item: None,
    })
    .unwrap();
    assert_eq!(post(&g, g.rider), Post::Idle);
}

#[test]
fn it_goes_out_on_the_trip_and_keeps_its_own_wounds() {
    let mut g = game();
    fit(&mut g);
    g.e.state.op_mut(g.rider).unwrap().fighter_mut().damage = 5;
    let t = tile(&g);
    // The preview is the trip it then walks.
    let preview = idle_engine::mech::preview::sortie(&g.e.state, g.squad, &[t], false)
        .trip
        .expect("the order would be taken");
    g.e.command(&Command::Sortie {
        squad: g.squad,
        anchors: vec![t],
        repeat: false,
    })
    .unwrap();
    let trip =
        g.e.state
            .cycle
            .squad(g.squad)
            .unwrap()
            .trip
            .clone()
            .unwrap();
    assert!(trip.hp.contains_key(&g.rider), "it travels with the squad");
    assert_eq!(
        serde_json::to_value(&preview.results).unwrap(),
        serde_json::to_value(&trip.results).unwrap(),
        "the preview fights what the trip fights"
    );
    assert_eq!(preview.hp, trip.hp);
    // Out with the squad: nothing moves now. Taking it off is held for when the squad is back
    // (`routes::refit`, #164); asking for what is there now calls that off again.
    g.e.command(&Command::Equip {
        op: g.host,
        item: None,
    })
    .unwrap();
    assert_eq!(post(&g, g.rider), Post::Fitted { host: g.host });
    assert_eq!(g.e.state.cycle.squad(g.squad).unwrap().refits.len(), 1);
    g.e.command(&Command::Fit {
        host: g.host,
        op: g.rider,
    })
    .unwrap();
    assert!(g.e.state.cycle.squad(g.squad).unwrap().refits.is_empty());
    let want = trip.hp[&g.rider].clone();
    g.e.advance(trip.end + 1);
    let f = g.e.state.op(g.rider).unwrap().fighter().clone();
    assert_eq!(f.damage, want.damage, "its own wounds, written back to it");
    assert_eq!(
        post(&g, g.rider),
        Post::Fitted { host: g.host },
        "still in the slot"
    );
}

#[test]
fn downed_it_stays_in_the_slot_and_stops() {
    let mut g = game();
    fit(&mut g);
    g.e.state.op_mut(g.rider).unwrap().fighter_mut().down = true;
    assert_eq!(post(&g, g.rider), Post::Fitted { host: g.host });
    let cy = &g.e.state.cycle;
    let host = unit::fielded(cy, cy.operative(g.host).unwrap());
    assert!(host.fitted.is_empty(), "down: it does not fight");
}

#[test]
fn nobody_rides_on_itself_or_on_what_rides_on_it() {
    let mut g = game();
    fit(&mut g);
    assert!(g.e.state.cycle.ride(g.rider, g.rider).is_err());
    // The host is not something that can be fitted.
    assert!(g.e.state.cycle.ride(g.rider, g.host).is_err());
}

/// What the host's slot and the rider's post say, and what the host is given (#163).
fn fitted_state(g: &Game) -> (Post, Vec<u32>, String, i32) {
    let cy = &g.e.state.cycle;
    let host = cy.operative(g.host).unwrap();
    (
        post(g, g.rider),
        cy.riders(host),
        format!(
            "{:?}",
            cy.received(idle_engine::kernel::entity::EntityId(g.host))
        ),
        g.e.state.op(g.rider).unwrap().fighter().damage,
    )
}

#[test]
fn fitting_the_same_rider_again_leaves_it_in_the_slot() {
    let mut g = game();
    fit(&mut g);
    g.e.state.op_mut(g.rider).unwrap().fighter_mut().damage = 3;
    let want = fitted_state(&g);
    assert_eq!(want.0, Post::Fitted { host: g.host });
    assert_eq!(want.1, vec![g.rider]);
    // Again, through the player's command: it says yes, so the rider is in the slot.
    fit(&mut g);
    assert_eq!(fitted_state(&g), want, "fitting it again changes nothing");
    // And after a save and a load.
    g.e = Engine::load(&g.e.save()).unwrap();
    assert_eq!(fitted_state(&g), want, "nor after a load");
}

#[test]
fn fitting_another_rider_replaces_the_first_once() {
    let _ = data::overlay(include_str!("overlay/rider.json"));
    let def = scene::parse(
        r#"{"seed": 0, "elapsed_hours": 1, "own": ["H7", "G7", "I7"], "crew": [
  {"class": "vanguard", "rarity": 1, "squad": 0},
  {"class": "rider", "rarity": 1},
  {"class": "rider", "rarity": 1}
]}"#,
    )
    .unwrap();
    let mut e =
        Engine::from_state(idle_engine::mech::scene::build(&def, 1_760_000_000, "test").unwrap());
    let cy = &e.state.cycle;
    let host = cy
        .operatives()
        .find(|o| o.class() == "vanguard")
        .unwrap()
        .id
        .0;
    let riders: Vec<u32> = cy
        .operatives()
        .filter(|o| o.class() == "rider")
        .map(|o| o.id.0)
        .collect();
    let (a, b) = (riders[0], riders[1]);
    let post_of = |e: &Engine, id: u32| {
        let cy = &e.state.cycle;
        cy.post(cy.operative(id).unwrap())
    };
    e.command(&Command::Fit { host, op: a }).unwrap();
    e.command(&Command::Fit { host, op: b }).unwrap();
    assert_eq!(post_of(&e, b), Post::Fitted { host });
    assert_eq!(
        post_of(&e, a),
        Post::Idle,
        "the first comes off, to the bench"
    );
    let cy = &e.state.cycle;
    assert_eq!(cy.riders(cy.operative(host).unwrap()), vec![b]);
    // The same one again: still just it.
    e.command(&Command::Fit { host, op: b }).unwrap();
    let e = Engine::load(&e.save()).unwrap();
    assert_eq!(post_of(&e, b), Post::Fitted { host });
    assert_eq!(post_of(&e, a), Post::Idle);
    let cy = &e.state.cycle;
    assert_eq!(cy.riders(cy.operative(host).unwrap()), vec![b]);
}

#[test]
fn a_refused_fit_moves_nothing() {
    let mut g = game();
    fit(&mut g);
    let before = g.e.save();
    // The host is not something that can be fitted.
    assert!(g
        .e
        .command(&Command::Fit {
            host: g.rider,
            op: g.host
        })
        .is_err());
    assert_eq!(g.e.save(), before);
}
