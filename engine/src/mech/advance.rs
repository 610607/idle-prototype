//! 推进 (`Command::Advance`): the player points a squad at a target tile and it pushes there on
//! its own. Each trip walks the cleared ground (owned, or won over and claimable) to the first
//! tile on the way that is not cleared yet, fights it the way any route does (`mech::routes`:
//! the same planning, battles and return time) and comes back; the next trip goes out at once,
//! until the target is cleared.
//!
//! Before every trip it looks ahead with the route preview: when the fight would not be won, or
//! someone in the squad is down or below the 用药线 (`MedLine::below_pct`), it does not set out
//! and stops with the reason kept (`Advance::stop`, unrendered text), the squad standing by.
//! Once the target is cleared the order ends with an event.

use crate::data::balance;
use crate::data::board;
use crate::data::sentence::Switch;
use crate::l10n::Text;
use crate::mech::routes;
use crate::mech::state::{
    Advance, AdvanceStop, Cycle, EventKind, GameState, SpecialKind, StopKind,
};
use crate::{t, txt};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::mech::wiring::ActResult;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Advance { squad, tile } => advance(state, *squad, *tile),
        Command::StopAdvance { squad } => stop_advance(state, *squad),
        _ => return None,
    })
}

/// Nothing left to fight there: owned, won over (claimable), a sealed core, or a barrier the
/// squad walks across (routes walk through all of these without a fight).
pub fn cleared(cy: &Cycle, i: u16) -> bool {
    let (t, owned) = cy.plot(i);
    owned
        || (t.claimable_kind() && t.warden >= balance().warden_max)
        || !t.passable()
        || (t.special == Some(SpecialKind::Core) && t.special_done)
}

/// Whether a route of this squad may step on the tile at all (`routes::validate`'s rules).
fn enterable(cy: &Cycle, cross: bool, fog: bool, i: u16) -> bool {
    let t = cy.tile(i);
    (t.passable() || cross) && (t.revealed || fog)
}

fn reach(state: &GameState, squad: u32) -> (bool, bool) {
    let members: Vec<u32> = state.cycle.members(squad).collect();
    (
        routes::squad_effect(state, &members, |e| *e == Switch::CrossBarrier),
        routes::squad_effect(state, &members, |e| *e == Switch::FogWalk),
    )
}

/// The way from the territory to `target`: the tiles outside the territory in walking order, the
/// first one next to it, the last one `target`. Fewest fights first, then fewest steps; ties go
/// to the lower tile index, so the same board always gives the same way. `None`: no way.
pub fn path(state: &GameState, squad: u32, target: u16) -> Option<Vec<u16>> {
    let cy = &state.cycle;
    let n = cy.tile_count();
    if target as usize >= n || cy.is_owned(target) {
        return None;
    }
    let (cross, fog) = reach(state, squad);
    // Tiles other squads' routes hold are walked around (`routes::exclusive`).
    let taken = routes::taken(cy, squad);
    let enterable =
        |cy: &Cycle, cross, fog, i: u16| enterable(cy, cross, fog, i) && !taken.contains(&i);
    if !enterable(cy, cross, fog, target) {
        return None;
    }
    let mut best: Vec<Option<(u32, u32)>> = vec![None; n];
    let mut prev: Vec<Option<u16>> = vec![None; n];
    let mut heap = BinaryHeap::new();
    for i in 0..n as u16 {
        if !cy.is_owned(i) {
            continue;
        }
        for v in board::neighbors(i) {
            if cy.is_owned(v) || !enterable(cy, cross, fog, v) {
                continue;
            }
            let cost = ((!cleared(cy, v)) as u32, 1);
            if best[v as usize].is_none_or(|b| cost < b) {
                best[v as usize] = Some(cost);
                prev[v as usize] = None;
                heap.push(Reverse((cost, v)));
            }
        }
    }
    while let Some(Reverse((cost, u))) = heap.pop() {
        if best[u as usize] != Some(cost) {
            continue;
        }
        if u == target {
            break;
        }
        for v in board::neighbors(u) {
            if cy.is_owned(v) || !enterable(cy, cross, fog, v) {
                continue;
            }
            let c = (cost.0 + (!cleared(cy, v)) as u32, cost.1 + 1);
            if best[v as usize].is_none_or(|b| c < b) {
                best[v as usize] = Some(c);
                prev[v as usize] = Some(u);
                heap.push(Reverse((c, v)));
            }
        }
    }
    best[target as usize]?;
    let mut out = vec![target];
    let mut at = target;
    while let Some(p) = prev[at as usize] {
        out.push(p);
        at = p;
    }
    out.reverse();
    Some(out)
}

/// This trip's route on `path`: up to and including the first tile not cleared yet.
pub fn trip_route(cy: &Cycle, path: &[u16]) -> Vec<u16> {
    match path.iter().position(|&i| !cleared(cy, i)) {
        Some(k) => path[..=k].to_vec(),
        None => path.to_vec(),
    }
}

/// The next tile the advance fights: the first one on the way not cleared yet.
pub fn next_fight(cy: &Cycle, path: &[u16]) -> Option<u16> {
    path.iter().copied().find(|&i| !cleared(cy, i))
}

/// Checks an order to advance on `target` and returns the way there. Err is the refusal.
pub fn order(state: &GameState, squad: u32, target: u16) -> Result<Vec<u16>, String> {
    let cy = &state.cycle;
    let s = cy.squad(squad).ok_or_else(|| t!("err.no_squad"))?;
    if cy.members(s.id).next().is_none() {
        return Err(t!("err.squad_empty"));
    }
    if target as usize >= cy.tile_count() {
        return Err(t!("err.no_tile"));
    }
    let label = board::label(target);
    let tile = cy.tile(target);
    let (cross, fog) = reach(state, squad);
    if !tile.passable() && !cross {
        return Err(t!("err.route_barrier", tile = label));
    }
    if !tile.revealed && !fog {
        return Err(t!("err.route_fog", tile = label));
    }
    if cleared(cy, target) {
        return Err(t!("err.advance_cleared", tile = label));
    }
    let way = path(state, squad, target).ok_or_else(|| t!("err.advance_no_path", tile = label))?;
    let max = balance().route_max_len;
    if way.len() > max {
        return Err(t!("err.route_too_long", n = max));
    }
    Ok(way)
}

fn stop(kind: StopKind, tile: Option<u16>, why: Text) -> AdvanceStop {
    AdvanceStop { kind, tile, why }
}

/// Would the squad set out on `route` now? Err is why not: someone down or below the 用药线, a
/// route too long, or the preview of the trip turning back in front of a fight.
pub fn check(state: &GameState, squad: u32, route: &[u16]) -> Result<(), AdvanceStop> {
    let line = state.org.med_line.below_pct;
    for id in state.cycle.members(squad) {
        let Some(h) = crate::mech::medic::health(state, id) else {
            continue;
        };
        if h.down || (h.hp as i64) * 100 < line as i64 * h.max as i64 {
            let name = state.op(id).map(|o| o.persona().name.clone());
            return Err(stop(
                StopKind::Hurt,
                None,
                txt!(
                    "advance.why.hurt",
                    name = name.unwrap_or_else(|| Text::new("")),
                    pct = line
                ),
            ));
        }
    }
    let max = balance().route_max_len;
    if route.len() > max {
        return Err(stop(
            StopKind::TooFar,
            None,
            txt!("advance.why.too_far", n = max),
        ));
    }
    // The preview: plan the trip on a copy (planning draws loot and keeps reports).
    let mut copy = state.clone();
    copy.reports.clear();
    copy.tide_log = Some(Vec::new());
    copy.trace = None;
    if let Some(s) = copy.squad_mut(squad) {
        s.route = route.to_vec();
        s.trip = None;
    }
    let t = copy.time;
    let Some(trip) = routes::plan_trip(&mut copy, squad, t) else {
        // Nobody standing (the health check above already says who).
        return Err(stop(StopKind::Hurt, None, txt!("advance.why.all_down")));
    };
    let lost = trip
        .results
        .iter()
        .find(|r| r.outcome != crate::mech::report::Outcome::Victory)
        .map(|r| r.tile);
    if let Some(at) = trip.stopped_at.or(lost) {
        let label = board::label(at);
        return Err(if trip.stop_hp {
            stop(
                StopKind::LowHp,
                Some(at),
                txt!("advance.why.low_hp", tile = label),
            )
        } else {
            stop(
                StopKind::Lose,
                Some(at),
                txt!("advance.why.lose", tile = label),
            )
        });
    }
    Ok(())
}

/// Before a trip of an advancing squad (`routes::try_start`): end the order when the target is
/// cleared, stop it when the next trip would not go well, else set this trip's route. Returns
/// whether a trip should be planned now.
pub fn prepare(state: &mut GameState, squad: u32) -> bool {
    let Some(adv) = state.cycle.squad(squad).and_then(|s| s.advance.clone()) else {
        return true;
    };
    if adv.stop.is_some() || state.cycle.members(squad).next().is_none() {
        return false;
    }
    let target = adv.target;
    let name = state.cycle.squad(squad).map(|s| s.name.clone()).unwrap();
    if cleared(&state.cycle, target) {
        let s = state.squad_mut(squad).unwrap();
        s.advance = None;
        s.route.clear();
        s.once = false;
        state.event(
            EventKind::Trip,
            txt!(
                "event.advance.done",
                squad = name,
                tile = board::label(target)
            ),
            Some(target),
            None,
            None,
        );
        return false;
    }
    let checked = match path(state, squad, target) {
        None => Err(stop(
            StopKind::NoPath,
            None,
            txt!("advance.why.no_path", tile = board::label(target)),
        )),
        Some(way) => {
            let route = trip_route(&state.cycle, &way);
            check(state, squad, &route).map(|_| route)
        }
    };
    match checked {
        Ok(route) => {
            let s = state.squad_mut(squad).unwrap();
            s.route = route;
            s.once = true;
            true
        }
        Err(st) => {
            let why = st.why.clone();
            let at = st.tile.unwrap_or(target);
            let s = state.squad_mut(squad).unwrap();
            s.route.clear();
            s.once = false;
            s.advance = Some(Advance {
                target,
                stop: Some(st),
            });
            state.event(
                EventKind::Trip,
                txt!("event.advance.stopped", squad = name, why = why),
                Some(at),
                None,
                None,
            );
            false
        }
    }
}

/// `Command::Advance`: push toward `target`. A squad out on a trip finishes it first (its route
/// is dropped when it is back); one at home sets out at once, or stops with the reason.
pub fn advance(state: &mut GameState, squad: u32, target: u16) -> ActResult {
    order(state, squad, target)?;
    let s = state.squad_mut(squad).unwrap();
    s.advance = Some(Advance { target, stop: None });
    s.force = false;
    if s.trip.is_some() {
        s.once = true;
    } else {
        s.route.clear();
        s.once = false;
    }
    let now = state.time;
    routes::try_start(state, squad, now);
    Ok(())
}

/// `Command::StopAdvance`: drop the order. A trip under way still comes back; then the squad
/// stands by.
pub fn stop_advance(state: &mut GameState, squad: u32) -> ActResult {
    let s = state.squad_mut(squad).ok_or_else(|| t!("err.no_squad"))?;
    if s.advance.is_none() {
        let name = s.name.render();
        return Err(t!("err.advance_none", squad = name));
    }
    s.advance = None;
    if s.trip.is_none() {
        s.route.clear();
        s.once = false;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mech::sim::{advance as run_to, new_map_game};

    fn tutorial() -> GameState {
        new_map_game(
            0,
            1_700_000_000,
            "test",
            &crate::data::start::start().tutorial_map,
        )
        .unwrap()
    }

    /// The tutorial with the road north (H8, the gate H7) already scouted.
    fn scouted() -> GameState {
        let mut s = tutorial();
        for l in ["H8", "H7"] {
            s.cycle.tile_mut(tile(l)).revealed = true;
        }
        s
    }

    fn tile(l: &str) -> u16 {
        crate::data::unlocks::parse_label(l).unwrap()
    }

    #[test]
    fn the_way_goes_through_cleared_ground_to_the_target() {
        let s = scouted();
        let sq = s.cycle.squad_at(0).id;
        let gate = tile("H7");
        let way = path(&s, sq, gate).expect("a way to the gate");
        assert_eq!(*way.last().unwrap(), gate);
        assert!(board::neighbors(way[0]).any(|n| s.cycle.is_owned(n)));
        for w in way.windows(2) {
            assert!(board::adjacent(w[0], w[1]));
        }
        let route = trip_route(&s.cycle, &way);
        assert_eq!(route.last(), next_fight(&s.cycle, &way).as_ref());
        assert!(route.len() <= way.len());
    }

    #[test]
    fn an_advance_clears_the_target_then_stands_by() {
        let mut s = tutorial();
        let sq = s.cycle.squad_at(0).id;
        let target = tile("I10");
        advance(&mut s, sq, target).unwrap();
        assert!(s.cycle.squad_at(0).trip.is_some(), "sets out at once");
        let mut t = s.time;
        for _ in 0..200 {
            t += 1;
            run_to(&mut s, t);
            if s.cycle.squad_at(0).advance.is_none() {
                break;
            }
        }
        assert!(s.cycle.squad_at(0).advance.is_none(), "the order ended");
        assert!(cleared(&s.cycle, target));
        assert!(s.cycle.squad_at(0).route.is_empty());
        assert!(s.events.iter().any(|e| e.text.key == "event.advance.done"));
    }

    #[test]
    fn an_advance_stops_in_front_of_a_fight_it_would_lose() {
        let mut s = scouted();
        let sq = s.cycle.squad_at(0).id;
        let gate = tile("H7");
        // Clear the way so the gate is the next fight; the lone vanguard loses it.
        let way = path(&s, sq, gate).unwrap();
        for &w in &way[..way.len() - 1] {
            s.cycle.tile_mut(w).warden = balance().warden_max;
        }
        advance(&mut s, sq, gate).unwrap();
        let sqd = s.cycle.squad_at(0);
        assert!(sqd.trip.is_none(), "does not set out");
        let st = sqd.advance.as_ref().unwrap().stop.as_ref().unwrap();
        assert_eq!(st.kind, StopKind::Lose);
        assert_eq!(st.tile, Some(gate));
        assert!(order(&s, sq, gate).is_ok());
        stop_advance(&mut s, sq).unwrap();
        assert!(s.cycle.squad_at(0).advance.is_none());
        assert!(stop_advance(&mut s, sq).is_err());
    }

    #[test]
    fn orders_out_of_reach_are_refused() {
        let s = tutorial();
        let sq = s.cycle.squad_at(0).id;
        let owned = (0..s.cycle.tile_count() as u16)
            .find(|&i| s.cycle.is_owned(i))
            .unwrap();
        assert!(order(&s, sq, owned).is_err());
        let fogged = (0..s.cycle.tile_count() as u16)
            .find(|&i| !s.cycle.tile(i).revealed && s.cycle.tile(i).passable());
        if let Some(f) = fogged {
            assert!(order(&s, sq, f).is_err());
        }
    }
}
