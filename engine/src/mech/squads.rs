//! 小队：编队、出击（跑一趟或循环）、召回、强攻（docs/design-v2-decouple.md 第 8 步；出击—返回见
//! docs/design-v2-routes.md 八）。路线怎么补、怎么查、怎么出发在 `routes`。

use crate::data::{balance, board};
use crate::mech::state::{GameState, Leg};
use crate::mech::wiring::ActResult;
use crate::t;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Sortie {
            squad,
            anchors,
            repeat,
        } => sortie(state, *squad, anchors, *repeat),
        Command::Recall { squad } => recall(state, *squad),
        Command::SetSquad { squad, members } => set_squad(state, *squad, members),
        Command::Assault { squad } => assault(state, *squad),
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
        let s = state.squad_mut(squad).unwrap();
        s.route.clear();
        s.anchors.clear();
    }
    let once = state.cycle.squad(squad).and_then(|s| s.once.clone());
    if once.is_some_and(|l| crate::mech::routes::validate(state, members, &l.route).is_err()) {
        state.squad_mut(squad).unwrap().once = None;
    }
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}

/// 出击 (`Command::Sortie`): check the route through `anchors` and give it to the squad, without
/// setting out (`sortie` does; the preview plans the trip itself). `repeat`: the standing route
/// (循环出击), taken up when the trip under way is back; an empty one clears it. Else a one-off
/// (出击 1 趟) that goes next, the standing route staying for the trips after it.
pub fn order(state: &mut GameState, squad: u32, anchors: &[u16], repeat: bool) -> ActResult {
    if state.cycle.squad(squad).is_none() {
        return Err(t!("err.no_squad"));
    }
    if anchors.is_empty() {
        if !repeat {
            return Err(t!("err.route_empty"));
        }
        let s = state.squad_mut(squad).unwrap();
        s.route.clear();
        s.anchors.clear();
        s.parked.clear();
        return Ok(());
    }
    let members: Vec<u32> = state.cycle.members(squad).collect();
    if members.is_empty() {
        return Err(t!("err.squad_empty"));
    }
    let route = crate::mech::routes::fill(state, squad, anchors, repeat)?;
    crate::mech::routes::validate(state, &members, &route)?;
    crate::mech::routes::exclusive(state, squad, &route, repeat)?;
    let cy = &state.cycle;
    if !repeat && !route.iter().any(|&i| crate::mech::routes::fights_on(cy, i)) {
        let last = route.last().copied().unwrap_or_default();
        return Err(t!("err.sortie_no_fight", tile = board::label(last)));
    }
    let leg = Leg {
        anchors: anchors.to_vec(),
        route,
    };
    let s = state.squad_mut(squad).unwrap();
    if repeat {
        s.route = leg.route;
        s.anchors = leg.anchors;
        s.parked.clear();
        s.deploy = true;
    } else {
        s.once = Some(leg);
    }
    Ok(())
}

/// `Command::Sortie`: `order`, then a squad at home sets out at once (or waits, `routes::waiting`).
pub fn sortie(state: &mut GameState, squad: u32, anchors: &[u16], repeat: bool) -> ActResult {
    order(state, squad, anchors, repeat)?;
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}

/// `Command::Recall`: the trip under way still comes back; then the squad stays home (its
/// standing route, a one-off waiting to go and a route put away are all dropped).
pub fn recall(state: &mut GameState, squad: u32) -> ActResult {
    let s = state.squad_mut(squad).ok_or_else(|| t!("err.no_squad"))?;
    if s.route.is_empty() && s.once.is_none() && s.parked.is_empty() {
        let name = s.name.render();
        return Err(t!("err.recall_none", squad = name));
    }
    s.route.clear();
    s.anchors.clear();
    s.parked.clear();
    s.once = None;
    s.force = false;
    s.wait = None;
    Ok(())
}

/// Order a hard fight: the next trip fights through the wall the squad keeps stopping at.
pub fn assault(state: &mut GameState, squad: u32) -> ActResult {
    let s = state.cycle.squad(squad).ok_or_else(|| t!("err.no_squad"))?;
    if state.cycle.squad_size(squad) == 0 || s.next_route().is_empty() {
        return Err(t!("err.assault_no_route"));
    }
    let s = state.squad_mut(squad).unwrap();
    s.force = true;
    // Idle squads go now; one already out fights on its next trip.
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}
