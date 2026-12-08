//! 探针乙 (docs/design-v2-refactor.md, D7): an effect that happens every so often. A building
//! laid over the shipped content for this test only carries the sentence "every ten minutes,
//! two entities of the `twin` category change places". Nothing in the rules names it: the clock
//! finds the sentence on the definition, and whether two things may change places is the same
//! `fits` every other move goes through.
//!
//! This file is its own test program, so the overlay touches no other test.

use idle_engine::client::api::Engine;
use idle_engine::data::event::{Event, EventKind};
use idle_engine::data::{self, content};
use idle_engine::kernel::entity::{EntityId, Place};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Built;
use idle_engine::mech::state::GameState;
use idle_engine::mech::state::{Terrain, Trip};
use idle_engine::mech::{bus, timed};

/// The clock reaching `t`: the event the clock sends at every instant (`mech::bus::emit`).
fn clock(state: &mut GameState, t: i64) {
    bus::emit(state, Event::new(EventKind::Clock).n(t));
}

const T0: i64 = 1_760_000_000;
const EVERY: i64 = 600;
const TWIN_OP: &str = "twin_op";
const TWIN_FAC: &str = "twin_fac";
const TWIN_FAC_B: &str = "twin_fac_b";
const METRONOME: &str = "metronome";

struct Board {
    e: Engine,
    /// Three owned city tiles with nothing built.
    tiles: [Cell; 3],
    squad: u32,
    /// The first squad's first two members.
    ops: [u32; 2],
}

/// A started game with three owned, well-kept city tiles.
fn setup() -> Board {
    // Laid once per program; later calls find it there already.
    let _ = data::overlay(include_str!("overlay/probe_b.json"));
    let mut e = Engine::new(3, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let cy = &mut e.state.cycle;
    let city: Vec<Cell> = cy
        .tiles()
        .filter(|(i, t)| t.terrain == Terrain::City && cy.building(*i) == Built::Empty)
        .map(|(i, _)| i)
        .take(3)
        .collect();
    assert_eq!(city.len(), 3, "the map has three empty city tiles");
    for i in &city {
        cy.annex(*i);
        cy.tile_mut(*i).warden = 100;
    }
    let squad = cy.squad_ids()[0];
    let members: Vec<u32> = cy.members(squad).collect();
    assert!(members.len() >= 2, "the starting squad has two members");
    Board {
        e,
        tiles: [city[0], city[1], city[2]],
        squad,
        ops: [members[0], members[1]],
    }
}

fn at(e: &Engine, id: u32) -> Option<Place> {
    e.state.cycle.entities.get(EntityId(id)).unwrap().at
}

fn twin(e: &mut Engine, op: u32) {
    e.state.cycle.entities.get_mut(EntityId(op)).unwrap().def = TWIN_OP.into();
}

/// The first whole multiple of the interval after the start.
fn first_beat() -> i64 {
    (T0 / EVERY + 1) * EVERY
}

#[test]
fn the_overlay_declares_a_timed_effect() {
    let _ = setup();
    assert_eq!(content().timed, vec![METRONOME.to_string()]);
    assert!(content().def(TWIN_OP).unwrap().has_tag("twin"));
    assert!(content().def(TWIN_FAC).unwrap().has_tag("twin"));
    assert!(!content().def(METRONOME).unwrap().has_tag("twin"));
}

#[test]
fn nothing_happens_without_the_carrier() {
    let mut b = setup();
    twin(&mut b.e, b.ops[0]);
    twin(&mut b.e, b.ops[1]);
    let before = (at(&b.e, b.ops[0]), at(&b.e, b.ops[1]));
    assert_eq!(timed::next_after(&b.e.state.cycle, T0), None);
    b.e.advance(first_beat() + 1);
    assert_eq!((at(&b.e, b.ops[0]), at(&b.e, b.ops[1])), before);
}

#[test]
fn two_operatives_change_places_on_the_beat() {
    let mut b = setup();
    twin(&mut b.e, b.ops[0]);
    twin(&mut b.e, b.ops[1]);
    b.e.state.cycle.build(b.tiles[0], METRONOME);
    let (p0, p1) = (at(&b.e, b.ops[0]), at(&b.e, b.ops[1]));
    assert_eq!(
        timed::next_after(&b.e.state.cycle, T0),
        Some(first_beat()),
        "the clock is told when the next beat is"
    );
    // Not before the beat.
    b.e.advance(first_beat() - 1);
    assert_eq!((at(&b.e, b.ops[0]), at(&b.e, b.ops[1])), (p0, p1));
    // On it.
    b.e.advance(first_beat());
    assert!(b.e.state.cycle.squad(b.squad).unwrap().trip.is_none());
    assert_eq!((at(&b.e, b.ops[0]), at(&b.e, b.ops[1])), (p1, p0));
    // And back on the next one.
    b.e.advance(first_beat() + EVERY);
    assert_eq!((at(&b.e, b.ops[0]), at(&b.e, b.ops[1])), (p0, p1));
}

#[test]
fn two_buildings_change_places_on_the_beat() {
    let mut b = setup();
    let cy = &mut b.e.state.cycle;
    cy.build(b.tiles[0], METRONOME);
    cy.build(b.tiles[1], TWIN_FAC);
    cy.build(b.tiles[2], TWIN_FAC_B);
    b.e.advance(first_beat());
    let cy = &b.e.state.cycle;
    assert_eq!(cy.building(b.tiles[0]), Built::Facility(METRONOME));
    assert_eq!(cy.building(b.tiles[1]), Built::Facility(TWIN_FAC_B));
    assert_eq!(cy.building(b.tiles[2]), Built::Facility(TWIN_FAC));
}

#[test]
fn an_operative_and_a_building_do_not() {
    let mut b = setup();
    twin(&mut b.e, b.ops[0]);
    let cy = &mut b.e.state.cycle;
    cy.build(b.tiles[0], METRONOME);
    cy.build(b.tiles[1], TWIN_FAC);
    let op = at(&b.e, b.ops[0]);
    b.e.advance(first_beat());
    // Both carry the category, but neither fits the other's place.
    assert_eq!(at(&b.e, b.ops[0]), op);
    assert_eq!(
        b.e.state.cycle.building(b.tiles[1]),
        Built::Facility(TWIN_FAC)
    );
}

#[test]
fn a_tile_in_alert_keeps_its_building() {
    let mut b = setup();
    let cy = &mut b.e.state.cycle;
    cy.build(b.tiles[0], METRONOME);
    cy.build(b.tiles[1], TWIN_FAC);
    cy.build(b.tiles[2], TWIN_FAC_B);
    cy.tile_mut(b.tiles[2]).warden = 0;
    assert!(cy.is_alert(b.tiles[2]));
    clock(&mut b.e.state, first_beat());
    let cy = &mut b.e.state.cycle;
    assert_eq!(cy.building(b.tiles[1]), Built::Facility(TWIN_FAC));
    assert_eq!(cy.building(b.tiles[2]), Built::Facility(TWIN_FAC_B));
    // Once the alert is over the same beat exchanges them.
    cy.tile_mut(b.tiles[2]).warden = 100;
    clock(&mut b.e.state, first_beat());
    let cy = &b.e.state.cycle;
    assert_eq!(cy.building(b.tiles[1]), Built::Facility(TWIN_FAC_B));
    assert_eq!(cy.building(b.tiles[2]), Built::Facility(TWIN_FAC));
}

#[test]
fn a_squad_out_fighting_keeps_its_lineup() {
    let mut b = setup();
    twin(&mut b.e, b.ops[0]);
    twin(&mut b.e, b.ops[1]);
    b.e.state.cycle.build(b.tiles[0], METRONOME);
    let (p0, p1) = (at(&b.e, b.ops[0]), at(&b.e, b.ops[1]));
    let trip: Trip = serde_json::from_value(serde_json::json!({
        "start": T0, "end": T0 + 7200, "results": [], "walked": [],
        "outcome": "victory", "loot": {}
    }))
    .unwrap();
    b.e.state.cycle.squad_mut(b.squad).unwrap().trip = Some(trip);
    clock(&mut b.e.state, first_beat());
    assert_eq!((at(&b.e, b.ops[0]), at(&b.e, b.ops[1])), (p0, p1));
    // Home again, the same beat exchanges them.
    b.e.state.cycle.squad_mut(b.squad).unwrap().trip = None;
    clock(&mut b.e.state, first_beat());
    assert_eq!((at(&b.e, b.ops[0]), at(&b.e, b.ops[1])), (p1, p0));
}

#[test]
fn a_long_absence_equals_second_by_second() {
    let start = || {
        let mut b = setup();
        twin(&mut b.e, b.ops[0]);
        twin(&mut b.e, b.ops[1]);
        b.e.state.cycle.build(b.tiles[0], METRONOME);
        b
    };
    // Fifteen beats: an odd number, so the two end up exchanged.
    let target = first_beat() + 14 * EVERY + 7;
    let mut once = start();
    let (p0, p1) = (at(&once.e, once.ops[0]), at(&once.e, once.ops[1]));
    once.e.advance(target);
    let mut steps = start();
    for t in T0 + 1..=target {
        steps.e.advance(t);
    }
    assert_eq!(once.e.save(), steps.e.save());
    if once.e.state.cycle.squad(once.squad).unwrap().trip.is_none() {
        assert_eq!(
            (at(&once.e, once.ops[0]), at(&once.e, once.ops[1])),
            (p1, p0)
        );
    }
}

#[test]
fn a_fixed_maps_timed_sentence_keeps_its_phase_through_a_pause() {
    let _ = data::overlay(include_str!("overlay/probe_b.json"));
    let start = first_beat() - 1;
    let mut initial = Engine::new_map(3, start, "test", "world").unwrap();
    let map = content()
        .map(initial.state.cycle.map.as_deref().unwrap())
        .unwrap();
    let tiles: Vec<_> = initial
        .state
        .cycle
        .tiles()
        .filter(|(_, t)| t.terrain == Terrain::City)
        .map(|(i, _)| i)
        .take(3)
        .collect();
    for (&tile, id) in tiles.iter().zip([METRONOME, TWIN_FAC, TWIN_FAC_B]) {
        initial.state.cycle.annex(tile);
        initial.state.cycle.tile_mut(tile).warden = 100;
        initial.state.cycle.build(tile, id);
    }
    let capped_at = start + map.offline_cap_secs;
    let resumed_at = capped_at + map.pace.hour_secs();
    let save = initial.save();
    let mut unpaused = Engine::load(&save).unwrap();
    unpaused.advance(capped_at);
    assert_eq!(
        unpaused.state.cycle.building(tiles[1]),
        Built::Facility(TWIN_FAC)
    );
    unpaused.advance(capped_at + 1);
    assert_eq!(
        unpaused.state.cycle.building(tiles[1]),
        Built::Facility(TWIN_FAC_B)
    );
    let mut paused = Engine::load(&save).unwrap();
    paused.advance(resumed_at);
    assert_eq!(
        paused.state.cycle.building(tiles[1]),
        Built::Facility(TWIN_FAC)
    );
    let mut resumed = Engine::load(&paused.save()).unwrap();
    let resumed_at = resumed_at + map.offline_cap_secs + 17;
    resumed.advance(resumed_at);
    assert_eq!(
        resumed.state.cycle.building(tiles[1]),
        Built::Facility(TWIN_FAC)
    );
    let mut resumed = Engine::load(&resumed.save()).unwrap();
    resumed.advance(resumed_at + 1);
    assert_eq!(
        resumed.state.cycle.building(tiles[1]),
        Built::Facility(TWIN_FAC_B)
    );
}
