//! 小队：编队、站位、配装（docs/design-v2-decouple.md 第 8 步）。

use crate::data::balance;
use crate::mech::query::{formation, moved};
use crate::mech::state::{GameState, Spot};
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
        Command::SetSquad { squad, .. } | Command::Arrange { squad, .. } if busy(*squad) => {
            return Some(Err(t!("err.sweep_squad_inside")));
        }
        _ => {}
    }
    Some(match cmd {
        Command::SetSquad { squad, members } => set_squad(state, *squad, members),
        Command::Arrange { squad, op, slot } => arrange(state, *squad, *op, *slot),
        Command::Fit { host, op } => fit(state, *host, *op),
        Command::Equip { op, item } => equip(state, *op, item.as_deref()),
        _ => return None,
    })
}

/// `Command::SetSquad`: who is in the squad. Whoever stays keeps the slot they stand in;
/// newcomers take default slots, in `members` order (`query::formation`); whoever is left out
/// goes to the bench.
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
    if state.cycle.squad(squad).is_none() {
        return Err(t!("err.no_squad"));
    }
    let base = state.cycle.spots(squad);
    let spots = formation(&base, members, |m| state.cycle.default_row(m));
    state.cycle.set_formation(squad, &spots);
    Ok(())
}

/// `Command::Arrange`: stand `op` in lineup slot `slot` (`query::LINEUP`) of the squad. A member
/// changes places with whoever stood there. Something of ours that can fight and is not in the
/// squad (someone on the bench, a building on its tile) comes in: whoever stood in that slot
/// stands down (`Cycle::stand_down`), and an empty slot takes it only while the squad has room.
pub fn arrange(state: &mut GameState, squad: u32, op: u32, slot: u16) -> ActResult {
    if state.cycle.squad(squad).is_none() {
        return Err(t!("err.no_squad"));
    }
    let base = state.cycle.spots(squad);
    let spots = if base.iter().any(|s| s.op == op) {
        moved(&base, op, slot).ok_or_else(|| t!("err.arrange_no_slot"))?
    } else {
        joining(state, squad, &base, op, slot)?
    };
    state.cycle.set_formation(squad, &spots);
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

/// Whether `op` may come into the squad from outside: something of ours that can fight, that a
/// lineup takes (it marches: `cat::MOBILE`, its own or given it from
/// below).
fn can_join(state: &GameState, squad: u32, op: u32) -> ActResult {
    let Some(e) = state.cycle.fighter(op) else {
        return Err(t!("err.no_op"));
    };
    let _ = squad;
    if !state.cycle.marches(e) {
        let name = crate::mech::unit::name(e).render();
        return Err(t!("err.cannot_march", name = name));
    }
    Ok(())
}

/// `Command::Fit`: roster member `op` (something that can be fitted) goes into `host`'s gear
/// slot, out of its squad, garrison or bench (`Cycle::ride`); whatever was there comes off.
pub fn fit(state: &mut GameState, host: u32, op: u32) -> ActResult {
    if state.cycle.fighter(host).is_none() || state.op(op).is_none() {
        return Err(t!("err.no_op"));
    }
    if state
        .cycle
        .fighter(host)
        .and_then(|h| state.cycle.worn(h))
        .is_some_and(|w| w.0 == op)
    {
        return Ok(());
    }
    let r = state.cycle.ride(host, op);
    crate::mech::stash::refused(state, host, r, "err.fit_refused")
}

/// `Command::Equip`: put an item from the stash on `host` (anything of ours with a gear slot: an
/// operative, a building), or take off what it carries (`item: None`).
pub fn equip(state: &mut GameState, host: u32, item: Option<&str>) -> ActResult {
    let Some(h) = state.cycle.fighter(host) else {
        return Err(t!("err.no_op"));
    };
    if let Some(it) = item {
        state.cycle.stashed(it).ok_or_else(|| t!("err.no_item"))?;
    }
    let cy = &state.cycle;
    let worn = cy.worn(h);
    let same = match item {
        None => worn.is_none(),
        Some(it) => worn.is_some_and(|w| cy.operative(w.0).is_none() && cy.def_of(w) == it),
    };
    if same {
        return Ok(());
    }
    crate::mech::stash::equip(state, host, item)
}

/// 空队补人: a squad with nobody in it takes whoever is on the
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

/// The first squad with nobody in it: where a new hire goes.
pub fn first_empty(state: &GameState) -> Option<u32> {
    state
        .cycle
        .squads()
        .map(|s| s.id)
        .find(|id| empty_at_home(state, *id))
}

fn empty_at_home(state: &GameState, squad: u32) -> bool {
    state.cycle.squad_size(squad) == 0 && state.cycle.squad(squad).is_some()
}
