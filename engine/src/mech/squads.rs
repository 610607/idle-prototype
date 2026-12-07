//! 小队：编队、出击（跑一趟或循环）、召回、强攻（docs/design-v2-decouple.md 第 8 步；出击—返回见
//! docs/design-v2-routes.md 八）。路线怎么补、怎么查、怎么出发在 `routes`。

use crate::data::{balance, board};
use crate::kernel::geom::Cell;
use crate::mech::query::{formation, moved};
use crate::mech::state::{GameState, Leg, Spot};
use crate::mech::wiring::ActResult;
use crate::t;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    // 在小地图里清剿的小队（`missions::sweep`）回来之前不出击、不换人、不挪位置。
    let busy = |sq: u32| {
        state
            .cycle
            .errand
            .as_ref()
            .is_some_and(|e| e.squad == Some(sq))
    };
    match cmd {
        Command::Sortie { squad, .. }
        | Command::SetSquad { squad, .. }
        | Command::Arrange { squad, .. }
        | Command::Assault { squad }
            if busy(*squad) =>
        {
            return Some(Err(t!("err.sweep_squad_inside")));
        }
        // 出击从总部出发：在世界地图上走开的小队（`mech::travel`）先走回来。
        Command::Sortie { squad, .. } | Command::Assault { squad }
            if !crate::mech::travel::at_home(state, *squad) =>
        {
            return Some(Err(t!("err.sortie_away")));
        }
        _ => {}
    }
    Some(match cmd {
        Command::Sortie {
            squad,
            anchors,
            repeat,
        } => sortie(state, *squad, anchors, *repeat),
        Command::Recall { squad } => recall(state, *squad),
        Command::SetSquad { squad, members } => set_squad(state, *squad, members),
        Command::Arrange { squad, op, slot } => arrange(state, *squad, *op, *slot),
        Command::Assault { squad } => assault(state, *squad),
        Command::Fit { host, op } => fit(state, *host, *op),
        Command::Equip { op, item } => equip(state, *op, item.as_deref()),
        _ => return None,
    })
}

/// `Command::SetSquad`: who is in the squad. Whoever stays keeps the slot they stand in (or are
/// held to stand in); newcomers take default slots, in `members` order (`query::formation`).
/// A squad at home takes the lineup at once. One out on a trip keeps the lineup it left with (the
/// trip was worked out with it) and holds the new one as 回来后生效 (`Squad::pending`), taken up
/// when it is back (`routes::take_pending`); setting the lineup it has now drops what was held.
/// Nobody is taken out of another squad that is out.
pub fn set_squad(state: &mut GameState, squad: u32, members: &[u32]) -> ActResult {
    let b = balance();
    if members.len() > b.squad_size {
        return Err(t!("err.squad_full", n = b.squad_size));
    }
    for (i, m) in members.iter().enumerate() {
        if members[..i].contains(m) {
            return Err(t!("err.squad_duplicate"));
        }
        if state.cycle.fighter(*m).is_none() {
            return Err(t!("err.no_op"));
        }
    }
    // Whoever comes in has to be able to march (someone on the roster always can).
    for m in members {
        let e = state.cycle.fighter(*m).unwrap();
        if !state.cycle.marches(e) {
            let name = crate::mech::unit::name(e).render();
            return Err(t!("err.cannot_march", name = name));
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
    let base = crate::mech::routes::next_spots(state, squad);
    let mut spots = formation(&base, members, |m| state.cycle.default_row(m));
    if out {
        // The people it is out with again is 撤销: nothing is held, places included.
        let now = state.cycle.spots(squad);
        let mut a: Vec<u32> = members.to_vec();
        let mut b: Vec<u32> = now.iter().map(|s| s.op).collect();
        a.sort_unstable();
        b.sort_unstable();
        if a == b {
            spots = now;
        }
        // Whoever is held here leaves what other squads hold for when they are back.
        let ids: Vec<u32> = state.cycle.squads().map(|s| s.id).collect();
        for id in ids.into_iter().filter(|id| *id != squad) {
            let mine = state.cycle.spots(id);
            let s = state.squad_mut(id).unwrap();
            if let Some(p) = s.pending.as_mut() {
                p.retain(|x| !members.contains(&x.op));
                if *p == mine {
                    s.pending = None;
                }
            }
        }
        hold(state, squad, spots);
        return Ok(());
    }
    crate::mech::routes::lineup(state, squad, &spots);
    let now = state.time;
    crate::mech::routes::try_start(state, squad, now);
    Ok(())
}

/// A squad out on a trip holds `spots` for when it is back; the lineup it has now is nothing to
/// hold.
fn hold(state: &mut GameState, squad: u32, spots: Vec<Spot>) {
    let held = (spots != state.cycle.spots(squad)).then_some(spots);
    state.squad_mut(squad).unwrap().pending = held;
}

/// `Command::Arrange`: stand `op` in lineup slot `slot` (`query::LINEUP`) of the squad. A member
/// changes places with whoever stood there. Something of ours that can fight and is not in the
/// squad (someone on the bench, a building on its tile) comes in: whoever stood in that slot
/// stands down (`Cycle::stand_down`), and an empty slot takes it only while the squad has room. A
/// squad out on a trip holds the change for when it is back, like `set_squad`.
pub fn arrange(state: &mut GameState, squad: u32, op: u32, slot: u16) -> ActResult {
    let Some(sq) = state.cycle.squad(squad) else {
        return Err(t!("err.no_squad"));
    };
    let out = sq.trip.is_some();
    let base = crate::mech::routes::next_spots(state, squad);
    let spots = if base.iter().any(|s| s.op == op) {
        moved(&base, op, slot).ok_or_else(|| t!("err.arrange_no_slot"))?
    } else {
        joining(state, squad, &base, op, slot)?
    };
    if out {
        hold(state, squad, spots);
    } else {
        state.cycle.set_formation(squad, &spots);
    }
    Ok(())
}

/// The lineup `base` with `op`, from outside the squad, standing in `slot` in place of whoever
/// stood there.
fn joining(
    state: &GameState,
    squad: u32,
    base: &[Spot],
    op: u32,
    slot: u16,
) -> Result<Vec<Spot>, String> {
    if slot as usize >= crate::mech::query::LINEUP.tiles() {
        return Err(t!("err.arrange_no_slot"));
    }
    can_join(state, squad, op)?;
    let size = balance().squad_size;
    if !base.iter().any(|s| s.slot == slot) && base.len() >= size {
        return Err(t!("err.squad_full", n = size));
    }
    let mut spots: Vec<Spot> = base.iter().copied().filter(|s| s.slot != slot).collect();
    spots.push(Spot { op, slot });
    spots.sort_by_key(|s| s.slot);
    Ok(spots)
}

/// Whether `op` may come into the squad from outside: something of ours that can fight, not out
/// with another squad, that a lineup takes (it marches: `cat::MOBILE`, its own or given it from
/// below).
fn can_join(state: &GameState, squad: u32, op: u32) -> ActResult {
    let Some(e) = state.cycle.fighter(op) else {
        return Err(t!("err.no_op"));
    };
    if let Some(other) = crate::mech::routes::out_with(state, op).filter(|o| *o != squad) {
        let name = crate::mech::unit::name(e).render();
        let with = state.cycle.squad(other).unwrap().said();
        return Err(t!("err.squad_member_away", name = name, squad = with));
    }
    if !state.cycle.marches(e) {
        let name = crate::mech::unit::name(e).render();
        return Err(t!("err.cannot_march", name = name));
    }
    Ok(())
}

/// `Command::Fit`: roster member `op` (something that can be fitted) goes into `host`'s gear
/// slot, out of its squad, garrison or bench (`Cycle::ride`); whatever was there comes off. Nobody
/// out on a trip is moved, on either side: then it is held for when they are back
/// (`routes::refit`).
pub fn fit(state: &mut GameState, host: u32, op: u32) -> ActResult {
    if state.cycle.fighter(host).is_none() || state.op(op).is_none() {
        return Err(t!("err.no_op"));
    }
    crate::mech::routes::refit(state, crate::mech::state::HeldRefit::Fit { host, op })
}

/// `Command::Equip`: put an item from the stash on `host` (anything of ours with a gear slot: an
/// operative, a building), or take off what it carries (`item: None`); held for when it is back
/// while that would move someone out on a trip (`routes::refit`).
pub fn equip(state: &mut GameState, host: u32, item: Option<&str>) -> ActResult {
    if state.cycle.fighter(host).is_none() {
        return Err(t!("err.no_op"));
    }
    if let Some(it) = item {
        state.cycle.stashed(it).ok_or_else(|| t!("err.no_item"))?;
    }
    crate::mech::routes::refit(
        state,
        crate::mech::state::HeldRefit::Equip {
            host,
            item: item.map(str::to_string),
        },
    )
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
pub fn order(state: &mut GameState, squad: u32, anchors: &[Cell], repeat: bool) -> ActResult {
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
pub fn sortie(state: &mut GameState, squad: u32, anchors: &[Cell], repeat: bool) -> ActResult {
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
