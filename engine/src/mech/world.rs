//! Territory queries: border tiles, surge sources, attention, who defends what.

use crate::data::board;
use crate::data::content;
use crate::data::sentence::Switch;
use crate::mech::operative;
use crate::mech::pressure;
use crate::mech::state::{Cycle, GameState, SpecialKind, Terrain};

/// A tile is a surge source if it is unowned, passable, and not the core.
pub fn is_hostile(c: &Cycle, i: u16) -> bool {
    let (t, owned) = c.plot(i);
    !owned && t.passable() && t.special != Some(SpecialKind::Core)
}

/// Border = owned tiles next to a hostile tile, plus every owned rift.
pub fn is_border(c: &Cycle, i: u16) -> bool {
    let (t, owned) = c.plot(i);
    if !owned {
        return false;
    }
    if t.terrain == Terrain::Rift {
        return true;
    }
    board::neighbors(i).any(|n| is_hostile(c, n))
}

pub fn border_tiles(c: &Cycle) -> Vec<u16> {
    (0..board::tiles() as u16)
        .filter(|i| is_border(c, *i))
        .collect()
}

/// How many border tiles there would be with `claimed` owned as well: the same count as
/// `border_tiles` on a copy of the board with that one tile taken, without copying the board.
pub fn border_count_with(c: &Cycle, claimed: u16) -> usize {
    (0..board::tiles() as u16)
        .filter(|&i| {
            let (t, owned) = c.plot(i);
            if !owned && i != claimed {
                return false;
            }
            t.terrain == Terrain::Rift
                || board::neighbors(i).any(|n| n != claimed && is_hostile(c, n))
        })
        .count()
}

/// Where a surge on `i` comes from: an owned rift surges from itself; otherwise the
/// strongest (outermost) hostile neighbour.
pub fn surge_source(c: &Cycle, i: u16) -> Option<u16> {
    let (t, owned) = c.plot(i);
    if t.terrain == Terrain::Rift && owned {
        return Some(i);
    }
    board::neighbors(i)
        .filter(|n| is_hostile(c, *n))
        .max_by(|a, b| {
            let (da, db) = (pressure::depth(c, *a), pressure::depth(c, *b));
            da.cmp(&db).then(b.cmp(a))
        })
}

pub fn garrison_on(c: &Cycle, tile: u16) -> Option<u32> {
    c.garrison_on(tile)
}

/// The operative defending `tile`: its own garrison, or a shared-garrison operative elsewhere in the district.
pub fn defender_for(state: &GameState, tile: u16) -> Option<u32> {
    let c = &state.cycle;
    if let Some(id) = garrison_on(c, tile) {
        return Some(id);
    }
    let d = c.district_of(tile)?;
    c.garrisons()
        .find(|&(o, g)| {
            c.district_of(g) == Some(d)
                && operative::has_map_effect(o, c.equipment(o), |e| *e == Switch::SharedGarrison)
        })
        .map(|(o, _)| o.id.0)
}

pub fn district_owned(c: &Cycle, d: u16) -> usize {
    c.district_tiles(d).filter(|t| c.is_owned(*t)).count()
}

/// Reveal fog around a tile. Returns how many tiles were newly revealed.
pub fn reveal(c: &mut Cycle, center: u16, radius: i32) -> i32 {
    let (cx, cy) = board::xy(center);
    let mut n = 0;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx.abs() + dy.abs() > radius {
                continue;
            }
            if let Some(i) = board::idx(cx + dx, cy + dy) {
                if !c.tile(i).revealed() {
                    c.tile_mut(i).set_revealed(true);
                    n += 1;
                }
            }
        }
    }
    n
}

/// Tiles next to territory are always visible, so surge sources can always be seen.
pub fn reveal_frontier(c: &mut Cycle) {
    let owned: Vec<u16> = (0..board::tiles() as u16)
        .filter(|i| c.is_owned(*i))
        .collect();
    for i in owned {
        for n in board::neighbors(i).collect::<Vec<_>>() {
            c.tile_mut(n).set_revealed(true);
        }
    }
    // Watchtowers see further.
    let towers: Vec<(u16, i32)> = (0..board::tiles() as u16)
        .filter_map(|i| {
            if !c.is_owned(i) || c.is_alert(i) {
                return None;
            }
            let f = content().facility(c.facility_on(i)?)?;
            (f.reveal > 0).then_some((i, f.reveal))
        })
        .collect();
    for (i, r) in towers {
        reveal(c, i, r);
    }
}

pub fn fog_penalty(c: &Cycle) -> i32 {
    content()
        .modifier(&c.modifier)
        .map(|m| m.fog_penalty)
        .unwrap_or(0)
}

/// How many border tiles there would be after claiming `tile` (for the safe-claim rule and previews).
pub fn border_after_claim(state: &GameState, tile: u16) -> (usize, usize) {
    let before = border_tiles(&state.cycle).len();
    let after = border_count_with(&state.cycle, tile);
    (before, after)
}

pub fn claimable_tiles(state: &GameState) -> Vec<u16> {
    (0..board::tiles() as u16)
        .filter(|i| state.cycle.is_claimable(*i))
        .collect()
}

pub fn alert_tiles(state: &GameState) -> Vec<u16> {
    (0..board::tiles() as u16)
        .filter(|i| state.cycle.is_alert(*i))
        .collect()
}

pub fn is_landmark(state: &GameState, tile: u16) -> bool {
    state.cycle.tile(tile).special == Some(SpecialKind::Landmark)
}
