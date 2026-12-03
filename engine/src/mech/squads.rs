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

/// `Command::SetSquad`. A squad at home takes the lineup at once. One out on a trip keeps the
/// lineup it left with (the trip was worked out with it) and holds the new one as 回来后生效
/// (`Squad::pending`), taken up when it is back (`take_pending`); setting the lineup it has now
/// drops what was held. Nobody is taken out of another squad that is out.
pub fn set_squad(state: &mut GameState, squad: u32, members: &[u32]) -> ActResult {
    let b = balance();
    if members.len() > b.squad_size {
        return Err(t!("err.squad_full", n = b.squad_size));
    }
    for (i, m) in members.iter().enumerate() {
        if members[..i].contains(m) {
            return Err(t!("err.squad_duplicate"));
        }
        if state.op(*m).is_none() {
            return Err(t!("err.no_op"));
        }
    }
    let Some(sq) = state.cycle.squad(squad) else {
        return Err(t!("err.no_squad"));
    };
    let out = sq.trip.is_some();
    for m in members {
        if let Some(other) = crate::mech::routes::out_with(state, *m).filter(|o| *o != squad) {
            let name = state.op_mention(*m).render();
            let with = state.cycle.squad(other).unwrap().said();
            return Err(t!("err.squad_member_away", name = name, squad = with));
        }
    }
    if out {
        // The same people (in whatever order) is no change: the lineup places them by class.
        let same = |a: &[u32], b: &[u32]| {
            let (mut a, mut b) = (a.to_vec(), b.to_vec());
            a.sort_unstable();
            b.sort_unstable();
            a == b
        };
        let now: Vec<u32> = state.cycle.members(squad).collect();
        let held = (!same(members, &now)).then(|| members.to_vec());
        // Whoever is held here leaves what other squads hold for when they are back.
        let ids: Vec<u32> = state.cycle.squads().map(|s| s.id).collect();
        for id in ids.into_iter().filter(|id| *id != squad) {
            let mine: Vec<u32> = state.cycle.members(id).collect();
            let s = state.squad_mut(id).unwrap();
            if let Some(p) = s.pending.as_mut() {
                p.retain(|m| !members.contains(m));
                if same(p, &mine) {
                    s.pending = None;
                }
            }
        }
        state.squad_mut(squad).unwrap().pending = held;
        return Ok(());
    }
    crate::mech::routes::lineup(state, squad, members);
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}

/// 空队补人: a squad with nobody in it (at home, nothing held for it) takes whoever is on the
/// bench, in roster order, up to a full squad. Run when a cycle starts, so a second squad does
/// not open empty while someone stands idle.
pub fn fill_empty(state: &mut GameState) {
    let size = balance().squad_size;
    let ids: Vec<u32> = state.cycle.squads().map(|s| s.id).collect();
    for id in ids {
        if !empty_at_home(state, id) {
            continue;
        }
        let idle: Vec<u32> = state
            .cycle
            .idle_operatives()
            .take(size)
            .map(|o| o.id.0)
            .collect();
        for m in idle {
            state.cycle.enlist(id, m);
        }
    }
}

/// The first squad with nobody in it, at home with no lineup held for it: where a new hire goes.
pub fn first_empty(state: &GameState) -> Option<u32> {
    state
        .cycle
        .squads()
        .map(|s| s.id)
        .find(|id| empty_at_home(state, *id))
}

fn empty_at_home(state: &GameState, squad: u32) -> bool {
    state.cycle.squad_size(squad) == 0
        && state
            .cycle
            .squad(squad)
            .is_some_and(|s| s.trip.is_none() && s.pending.is_none())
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
    let members = crate::mech::routes::next_members(state, squad);
    if members.is_empty() {
        return Err(t!("err.squad_empty"));
    }
    let route = crate::mech::routes::fill_for(state, squad, &members, anchors, repeat)?;
    crate::mech::routes::validate(state, &members, &route)?;
    crate::mech::routes::exclusive(state, squad, &route, repeat)?;
    let cy = &state.cycle;
    if !repeat && !route.iter().any(|&i| crate::mech::routes::fights_on(cy, i)) {
        let last = route.last().copied().unwrap_or_default();
        return Err(t!("err.sortie_no_fight", tile = board::said(last)));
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
        let name = s.said();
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

/// Whether `assault` would take an order for this squad: a route for its next trip and someone to
/// go on it (the views offer the hard fight only then).
pub fn assault_ready(state: &GameState, squad: u32) -> bool {
    state
        .cycle
        .squad(squad)
        .is_some_and(|s| !s.next_route().is_empty())
        && !crate::mech::routes::next_members(state, squad).is_empty()
}

/// Order a hard fight: the next trip fights through the wall the squad keeps stopping at. Who
/// goes is the lineup that will leave next (`routes::next_members`, as in `order`): a squad out
/// with an empty lineup held for when it is back has nobody to send.
pub fn assault(state: &mut GameState, squad: u32) -> ActResult {
    state.cycle.squad(squad).ok_or_else(|| t!("err.no_squad"))?;
    if !assault_ready(state, squad) {
        return Err(t!("err.assault_no_route"));
    }
    let s = state.squad_mut(squad).unwrap();
    s.force = true;
    // Idle squads go now; one already out fights on its next trip.
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}
