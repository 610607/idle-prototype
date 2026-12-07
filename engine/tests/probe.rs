//! 探针甲 (docs/design-v2-refactor.md, C5): one definition that declares both "can fight" and
//! "can be placed", laid over the shipped content for this test only. An entity of it goes
//! wherever either interface lets it: a squad's lineup, a tile's building slot, and back; it
//! changes places with an operative and with a building. Nothing in the rules names it.
//!
//! This file is its own test program, so the overlay touches no other test.

use idle_engine::client::api::Engine;
use idle_engine::data::{self, content, hooks};
use idle_engine::kernel::entity::{EntityId, Place};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle;
use idle_engine::mech::battle::report::{BattleInput, BattleKind};
use idle_engine::mech::economy;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Built;
use idle_engine::mech::state::Terrain;

const T0: i64 = 1_760_000_000;
const PROBE: &str = "probe";

/// A started game with two owned city tiles, and the first squad's first member turned into
/// the probe. Returns the tiles, the squad, the probe and a squad mate.
fn setup() -> (Engine, [Cell; 2], u32, u32, u32) {
    // Laid once per program; later calls find it there already.
    let _ = data::overlay(include_str!("overlay/probe.json"));
    let mut e = Engine::new(3, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let cy = &mut e.state.cycle;
    let city: Vec<Cell> = cy
        .tiles()
        .filter(|(_, t)| t.terrain == Terrain::City)
        .map(|(i, _)| i)
        .take(2)
        .collect();
    for i in &city {
        cy.annex(*i);
        cy.tile_mut(*i).warden = 100;
    }
    let squad = cy.squad_ids()[0];
    let members: Vec<u32> = cy.members(squad).collect();
    assert!(members.len() >= 2, "the starting squad has two members");
    cy.entities.get_mut(EntityId(members[0])).unwrap().def = PROBE.into();
    (e, [city[0], city[1]], squad, members[0], members[1])
}

fn in_use(e: &Engine, tile: Cell) -> Place {
    Place {
        container: e.state.cycle.tile(tile).site,
        slot: Some(0),
    }
}

#[test]
fn the_probe_declares_both_interfaces() {
    let _ = setup();
    let d = content().def(PROBE).expect("the overlay's definition");
    assert!(d.fighter.is_some() && d.placeable.is_some() && d.converter.is_some());
    // An ordinary building only has the placing side.
    let housing = content().def(hooks::HOUSING).unwrap();
    assert!(housing.fighter.is_none() && housing.placeable.is_some());
}

#[test]
fn the_probe_fights_in_a_squad() {
    let (e, _, squad, probe, _) = setup();
    let cy = &e.state.cycle;
    assert_eq!(cy.squad_of(cy.operative(probe).unwrap()), Some(squad));
    let unit = idle_engine::mech::unit::fielded(cy, cy.operative(probe).unwrap());
    let enemy = content().enemies.keys().next().unwrap().clone();
    let report = battle::simulate(&BattleInput {
        kind: BattleKind::Route,
        allies: vec![unit],
        waves: vec![vec![idle_engine::mech::unit::enemy_spec(&enemy, 0, 10_000)]],
        ally_tags: vec![],
        enemy_tags: vec![],
        scene: vec![],
        setting: Default::default(),
        record: false,
    });
    assert!(report.rounds > 0, "a fight took place");
}

#[test]
fn the_probe_produces_in_a_building_slot() {
    let (mut e, [a, _], squad, probe, _) = setup();
    let before = economy::calc(&e.state).income.clone();
    let to = in_use(&e, a);
    let cy = &mut e.state.cycle;
    assert!(cy.place(EntityId(probe), to), "it fits a building slot");
    assert_eq!(cy.building(a), Built::Facility(PROBE));
    assert_eq!(cy.squad_of(cy.operative(probe).unwrap()), None);
    assert!(!cy.members(squad).any(|m| m == probe));
    cy.tile_mut(a).staff = 2;
    let after = economy::calc(&e.state).income.clone();
    assert!(after[0] > before[0], "the slot it stands in yields");

    // And back to the field.
    e.state.cycle.enlist(squad, probe);
    assert_eq!(e.state.cycle.building(a), Built::Empty);
    assert!(e.state.cycle.members(squad).any(|m| m == probe));
    assert_eq!(economy::calc(&e.state).income, before);
}

#[test]
fn the_probe_changes_places_with_people_and_with_buildings() {
    let (mut e, [a, b], squad, probe, mate) = setup();
    let cy = &mut e.state.cycle;
    let at =
        |cy: &idle_engine::mech::state::Cycle, id: u32| cy.entities.get(EntityId(id)).unwrap().at;

    // With an operative: the two lineup places are exchanged.
    let (p0, m0) = (at(cy, probe), at(cy, mate));
    assert!(cy.swap(EntityId(probe), EntityId(mate)));
    assert_eq!((at(cy, probe), at(cy, mate)), (m0, p0));

    // With a building: the probe on one tile, a clinic on the other.
    let to = Place {
        container: cy.tile(a).site,
        slot: Some(0),
    };
    assert!(cy.place(EntityId(probe), to));
    cy.build(b, "clinic");
    let clinic = cy.entities.in_slot(cy.tile(b).site, 0).unwrap();
    assert!(cy.swap(EntityId(probe), clinic));
    assert_eq!(cy.building(a), Built::Facility("clinic"));
    assert_eq!(cy.building(b), Built::Facility(PROBE));

    // An ordinary operative and an ordinary building still do not: neither fits the other's
    // place, and nothing moves.
    let (m1, c1) = (at(cy, mate), cy.entities.get(clinic).unwrap().at);
    assert!(!cy.swap(EntityId(mate), clinic));
    assert_eq!(at(cy, mate), m1);
    assert_eq!(cy.entities.get(clinic).unwrap().at, c1);
    // Back in the lineup, the probe cannot change places with the clinic: the probe would fit
    // the building slot, but a clinic does not fit a lineup.
    cy.enlist(squad, probe);
    assert!(!cy.swap(EntityId(probe), clinic));
}
