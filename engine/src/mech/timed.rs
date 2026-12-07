//! Effects that happen every so often on the map (`When::Every`): the clock's part of sentences.
//!
//! A definition may carry a sentence "every N seconds, …". It runs while at least one entity of
//! that definition has a place in the cycle, at the instants the game clock reaches a whole
//! multiple of N on the cycle clock, which excludes offline pauses. Nothing has to be saved
//! per sentence, and an uncapped absence replays the same instants as online play. The clock
//! (`sim.rs`) asks [`next_after`] when the nearest such instant is and sends the clock event
//! (`data::event::EventKind::Clock`) at every instant; the event bus (`mech/bus.rs`) finds the
//! sentences due and hands each to [`apply`]. The grid arithmetic and "which definitions are on
//! the map" are the rules layer's (`rules::sched`); what such a sentence does is this game's.
//!
//! What such a sentence can do on the map so far: change the places of two entities (`swap`).

use crate::data::condition::{Leaf, Qty};
use crate::data::content;
use crate::data::defs::EntityDef;
use crate::data::sentence::{Check, Outcome, Sentence, Who};
use crate::kernel::entity::EntityId;
use crate::kernel::geom::Cell;
use crate::mech::query::{role, TILE_BASE};
use crate::mech::state::Cycle;

/// 时钟：每隔多久的句式（`registry::BEATS`）。每一刻都发时钟事件，到点的句式由事件总线挑出来。
pub const EVERY: crate::mech::wiring::Beat = crate::mech::wiring::Beat {
    name: "every",
    next: |s, _, t| next_after(&s.cycle, t),
    due: |s, _, t| next_after(&s.cycle, t - 1) == Some(t),
    pause: None,
    step: clock,
};

/// The clock event at instant `t`.
fn clock(state: &mut crate::mech::state::GameState, _: &crate::mech::wiring::Frame, t: i64) {
    crate::mech::bus::emit(
        state,
        crate::data::event::Event::new(crate::data::event::EventKind::Clock).n(t),
    );
}

/// The first instant after `t` at which a timed effect happens.
pub fn next_after(cy: &Cycle, t: i64) -> Option<i64> {
    if content().timed.is_empty() {
        return None;
    }
    let periods = crate::mech::bus::on_clock(cy).map(|(_, secs, _)| secs);
    crate::rules::sched::next_after(periods, t - cy.paused_secs).map(|at| at + cy.paused_secs)
}

/// Carry out one timed sentence that the clock event reached (`mech::bus::emit`).
pub fn apply(cy: &mut Cycle, s: &Sentence) {
    if s.who != Who::Any {
        return;
    }
    for o in &s.then {
        if matches!(o, Outcome::Swap {}) {
            swap_first_pair(cy, s);
        }
    }
}

/// Exchange the places of the first two entities (in id order) that meet the sentence's
/// conditions, are free to move and fit each other's place. One exchange per firing.
fn swap_first_pair(cy: &mut Cycle, s: &Sentence) {
    let c = content();
    let who: Vec<EntityId> = cy
        .entities
        .iter()
        .filter(|e| e.at.is_some())
        .filter(|e| c.def(&e.def).is_some_and(|d| meets(d, s)))
        .map(|e| e.id)
        .filter(|id| !busy(cy, *id))
        .collect();
    crate::rules::place::swap_first_pair(&who, |a, b| cy.swap(a, b));
}

/// The conditions a timed sentence can put on an entity: its definition's category tags (the
/// `cat` quantity, written out or inside a condition); nothing else can be read on an entity.
fn meets(d: &EntityDef, s: &Sentence) -> bool {
    s.conds.iter().all(|c| match c {
        Check::Kind { cat } => d.has_tag(cat),
        Check::General(c) => c.holds(&mut |l| match l {
            Leaf::Read(r) if r.q == Qty::Cat => {
                Some(d.has_tag(r.id.as_deref().unwrap_or_default()) as i32)
            }
            _ => None,
        }),
        _ => false,
    })
}

/// Not to be moved right now: out on a trip with its squad, or on a tile that is in alert.
fn busy(cy: &Cycle, id: EntityId) -> bool {
    let Some(c) = cy
        .entities
        .get(id)
        .and_then(|e| e.at)
        .and_then(|at| cy.entities.container(at.container))
    else {
        return false;
    };
    let Some(owner) = c.owner else {
        return false;
    };
    match c.role {
        role::LINEUP => cy
            .entities
            .get(owner)
            .and_then(|e| e.state.squad.as_deref())
            .is_some_and(|sq| sq.trip.is_some()),
        role::SITE | role::GUARD => cy.is_alert((owner.0 - TILE_BASE) as Cell),
        _ => false,
    }
}
