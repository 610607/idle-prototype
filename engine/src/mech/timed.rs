//! Effects that happen every so often on the map (`When::Every`): the clock's part of sentences.
//!
//! A definition may carry a sentence "every N seconds, …". It runs while at least one entity of
//! that definition has a place in the cycle, at the instants the game clock reaches a whole
//! multiple of N — the same grid the settlement uses, so nothing has to be saved and a long
//! absence replays exactly the instants that second-by-second play would have had. The clock
//! (`sim.rs`) asks [`next_after`] when the nearest such instant is and calls [`run`] at it.
//!
//! What such a sentence can do on the map so far: change the places of two entities (`swap`).

use crate::data::content;
use crate::data::defs::EntityDef;
use crate::data::sentence::{Check, Outcome, Sentence, When, Who};
use crate::kernel::entity::{DefId, EntityId, TILE_BASE};
use crate::mech::query::role;
use crate::mech::state::{Cycle, GameState};

/// The timed sentences in force: those of every definition with an entity placed somewhere, in
/// definition order, once per definition however many entities of it there are.
fn in_force(cy: &Cycle) -> Vec<(&'static DefId, i64, &'static Sentence)> {
    let c = content();
    let mut out = Vec::new();
    for id in &c.timed {
        if !cy.entities.iter().any(|e| e.def == *id && e.at.is_some()) {
            continue;
        }
        for s in &c.defs[id].effects {
            if let When::Every { secs } = s.when {
                if secs > 0 {
                    out.push((id, secs, s));
                }
            }
        }
    }
    out
}

/// The first instant after `t` at which a timed effect happens.
pub fn next_after(cy: &Cycle, t: i64) -> Option<i64> {
    if content().timed.is_empty() {
        return None;
    }
    in_force(cy)
        .iter()
        .map(|(_, secs, _)| (t.div_euclid(*secs) + 1) * secs)
        .min()
}

/// Everything timed that happens exactly at `t`.
pub fn run(state: &mut GameState, t: i64) {
    if content().timed.is_empty() {
        return;
    }
    for (_, secs, s) in in_force(&state.cycle) {
        if t.rem_euclid(secs) == 0 {
            apply(&mut state.cycle, s);
        }
    }
}

fn apply(cy: &mut Cycle, s: &Sentence) {
    if s.who != Who::Any {
        return;
    }
    for o in &s.then {
        if *o == Outcome::Swap {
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
    for (k, a) in who.iter().enumerate() {
        for b in &who[k + 1..] {
            if cy.swap(*a, *b) {
                return;
            }
        }
    }
}

/// The conditions a timed sentence can put on an entity: its definition's category tags.
fn meets(d: &EntityDef, s: &Sentence) -> bool {
    s.conds.iter().all(|c| match c {
        Check::Kind { cat } => d.has_tag(cat),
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
        role::SITE | role::GUARD => cy.is_alert((owner.0 - TILE_BASE) as u16),
        _ => false,
    }
}
