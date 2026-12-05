//! 能出战又能装配的定义（寄生队员）的共通契约（issue #169）：不只灯蛾一种。遍历满足两个接口块
//! （“可出战”和“可装配”）的全部定义，按各自的声明挑一个能装它的宿主职业，验证独立出战、装入、
//! 卸下后实体身份和位置都对。叠加层再放一种合法的寄生单位（`overlay/rider.json`，技能和给出的东西
//! 都和灯蛾不同），保证至少有两种同时在场。
//!
//! This file is its own test program, so the overlay touches no other test.

use idle_engine::client::api::Engine;
use idle_engine::data::{self, content, scene};
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Post;
use idle_engine::mech::unit;

/// Every definition that can both fight and be fitted, by its interface blocks.
fn parasites() -> Vec<String> {
    let _ = data::overlay(include_str!("overlay/rider.json"));
    content()
        .defs
        .values()
        .filter(|d| d.fighter.is_some() && d.fitting.is_some())
        .map(|d| d.id.clone())
        .collect()
}

/// A crew class whose gear slot takes `id`, by what the two definitions declare.
fn host_for(id: &str) -> Option<String> {
    let c = content();
    let item = c.def(id)?;
    c.classes
        .keys()
        .filter_map(|k| c.def(k))
        .find(|d| d.fighter.is_some() && d.fitting.is_none() && d.takes_gear(item))
        .map(|d| d.id.clone())
}

struct Case {
    e: Engine,
    def: String,
    host: u32,
    op: u32,
    squad: u32,
}

fn case(def: &str) -> Case {
    let host =
        host_for(def).unwrap_or_else(|| panic!("{def}: no crew class takes it in its gear slot"));
    let json = format!(
        r#"{{"seed": 0, "elapsed_hours": 1, "own": ["H7", "G7", "I7"], "crew": [
  {{"class": "{host}", "rarity": 1, "squad": 0}},
  {{"class": "{def}", "rarity": 1}}
]}}"#
    );
    let state =
        idle_engine::mech::scene::build(&scene::parse(&json).unwrap(), 1_760_000_000, "test")
            .unwrap_or_else(|e| panic!("{def} with host {host}: {e}"));
    let e = Engine::from_state(state);
    let cy = &e.state.cycle;
    let of = |d: &str| cy.operatives().find(|o| o.def == d).unwrap().id.0;
    Case {
        host: of(&host),
        op: of(def),
        squad: cy.squad_at(0).id,
        def: def.to_string(),
        e,
    }
}

fn post(c: &Case) -> Post {
    let cy = &c.e.state.cycle;
    cy.post(cy.operative(c.op).unwrap())
}

#[test]
fn there_are_at_least_two_kinds() {
    let all = parasites();
    assert!(all.len() >= 2, "the overlay adds a second kind: {all:?}");
}

#[test]
fn each_takes_the_field_alone() {
    for def in parasites() {
        let mut c = case(&def);
        let mut members: Vec<u32> = c.e.state.cycle.members(c.squad).collect();
        members.push(c.op);
        c.e.command(&Command::SetSquad {
            squad: c.squad,
            members,
        })
        .unwrap_or_else(|e| panic!("{def}: into the lineup: {e}"));
        assert_eq!(
            post(&c),
            Post::Squad { squad: c.squad },
            "{def}: in the lineup"
        );
        let cy = &c.e.state.cycle;
        let u = unit::fielded(cy, cy.operative(c.op).unwrap());
        assert_eq!(u.entity.map(|e| e.0), Some(c.op), "{def}: fields as itself");
    }
}

#[test]
fn each_goes_into_its_hosts_slot_and_comes_off_as_itself() {
    for def in parasites() {
        let mut c = case(&def);
        let name = c.def.clone();
        c.e.command(&Command::Fit {
            host: c.host,
            op: c.op,
        })
        .unwrap_or_else(|e| panic!("{name}: fit: {e}"));
        assert_eq!(post(&c), Post::Fitted { host: c.host }, "{name}: fitted");
        let cy = &c.e.state.cycle;
        assert_eq!(
            cy.riders(cy.operative(c.host).unwrap()),
            vec![c.op],
            "{name}: in the host's slot"
        );
        let h = unit::fielded(cy, cy.operative(c.host).unwrap());
        assert_eq!(
            h.fitted
                .iter()
                .map(|u| u.entity.map(|e| e.0))
                .collect::<Vec<_>>(),
            vec![Some(c.op)],
            "{name}: the host brings it"
        );
        assert!(
            !cy.members(c.squad).any(|m| m == c.op),
            "{name}: no lineup place of its own"
        );
        c.e.command(&Command::Equip {
            op: c.host,
            item: None,
        })
        .unwrap_or_else(|e| panic!("{name}: taken off: {e}"));
        assert_eq!(post(&c), Post::Idle, "{name}: back on the bench");
        let cy = &c.e.state.cycle;
        let o = cy.operative(c.op).expect("still on the roster");
        assert_eq!(o.def, name, "{name}: the same entity");
        assert!(cy.riders(cy.operative(c.host).unwrap()).is_empty());
    }
}
