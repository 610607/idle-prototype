//! 小队：编队、设路线、派遣一次、强攻（docs/design-v2-decouple.md 第 8 步，从 `actions` 拆出）。
//! 路线怎么查、怎么出发在 `routes`。

use crate::data::balance;
use crate::mech::state::GameState;
use crate::mech::wiring::ActResult;
use crate::t;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::SetRoute { squad, route } => set_route(state, *squad, route),
        Command::SetSquad { squad, members } => set_squad(state, *squad, members),
        Command::Assault { squad } => assault(state, *squad),
        Command::Dispatch { squad, tile } => dispatch(state, *squad, *tile),
        _ => return None,
    })
}

pub fn set_squad(state: &mut GameState, squad: u32, members: &[u32]) -> ActResult {
    let b = balance();
    if members.len() > b.squad_size {
        return Err(t!("err.squad_full", n = b.squad_size));
    }
    for m in members {
        if state.op(*m).is_none() {
            return Err(t!("err.no_op"));
        }
    }
    if !state.cycle.squads().any(|s| s.id == squad) {
        return Err(t!("err.no_squad"));
    }
    let old: Vec<u32> = state.cycle.members(squad).collect();
    for m in old {
        state.cycle.bench(m);
    }
    for m in members {
        state.cycle.enlist(squad, *m);
    }
    let s = state.squad_mut(squad).unwrap();
    // A changed squad abandons the trip in progress (nothing is lost; it just restarts).
    s.trip = None;
    let route = s.route.clone();
    if crate::mech::routes::validate(state, members, &route).is_err() {
        state.squad_mut(squad).unwrap().route.clear();
    }
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}

pub fn set_route(state: &mut GameState, squad: u32, route: &[u16]) -> ActResult {
    if state.cycle.squad(squad).is_none() {
        return Err(t!("err.no_squad"));
    }
    let members: Vec<u32> = state.cycle.members(squad).collect();
    crate::mech::routes::validate(state, &members, route)?;
    crate::mech::routes::exclusive(state, squad, route)?;
    let s = state.squad_mut(squad).unwrap();
    s.route = route.to_vec();
    s.parked.clear();
    s.deploy = true;
    s.trip = None;
    s.once = false;
    s.advance = None;
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}

/// Manual dispatch: fight `tile` once. Validated and planned exactly like a one-tile route (the
/// squad turns back in front of a fight it would not win); when the trip comes back the route is
/// cleared and the squad stands by.
pub fn dispatch(state: &mut GameState, squad: u32, tile: u16) -> ActResult {
    let s = state.cycle.squad(squad).ok_or_else(|| t!("err.no_squad"))?;
    if s.trip.is_some() {
        return Err(t!("err.squad_out", squad = s.name.clone()));
    }
    let members: Vec<u32> = state.cycle.members(squad).collect();
    if members.is_empty() {
        return Err(t!("err.squad_empty"));
    }
    crate::mech::routes::validate(state, &members, &[tile])?;
    crate::mech::routes::exclusive(state, squad, &[tile])?;
    // A tile next door, not one to claim instead, somebody standing.
    crate::mech::routes::dispatch_ready(state, squad, tile)?;
    let s = state.squad_mut(squad).unwrap();
    s.route = vec![tile];
    s.once = true;
    s.advance = None;
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}

/// Order a hard fight: the next trip fights through the wall the squad keeps stopping at.
pub fn assault(state: &mut GameState, squad: u32) -> ActResult {
    let s = state.cycle.squad(squad).ok_or_else(|| t!("err.no_squad"))?;
    if state.cycle.squad_size(squad) == 0 || s.route.is_empty() {
        return Err(t!("err.assault_no_route"));
    }
    let s = state.squad_mut(squad).unwrap();
    s.force = true;
    // Idle squads go now; one already out fights on its next trip.
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}
