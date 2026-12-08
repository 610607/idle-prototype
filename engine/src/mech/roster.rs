//! 人员：退役、驻守、锁定、战术（docs/design-v2-decouple.md
//! 第 8 步，从 `actions` 拆出）。

use crate::kernel::geom::Cell;
use crate::mech::attrs::skills_of;
use crate::mech::operative;
use crate::mech::state::{EventKind, GameState};
use crate::mech::wiring::ActResult;
use crate::{t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Garrison { op, tile } => garrison(state, *op, *tile),
        Command::Retire { op } => retire(state, *op),
        Command::SetGambits { op, gambits } => set_gambits(state, *op, gambits.clone()),
        Command::Lock { op, locked } => lock(state, *op, *locked),
        _ => return None,
    })
}

/// Retire: they leave the roster.
pub fn retire(state: &mut GameState, op_id: u32) -> ActResult {
    let pos = state
        .cycle
        .roster
        .iter()
        .position(|o| *o == op_id)
        .ok_or_else(|| t!("err.no_op"))?;
    let op = state.op(op_id).expect("roster entity").persona();
    if op.special.is_some() {
        return Err(t!("err.special_no_retire"));
    }
    if op.locked {
        return Err(t!("err.locked"));
    }
    let name = state
        .op(op_id)
        .expect("roster entity")
        .persona()
        .name
        .clone();
    unassign(state, op_id);
    // What they carried goes back to the stash (off a squad and a garrison, nothing strands).
    let _ = state.cycle.unequip(op_id);
    let id = state.cycle.roster.remove(pos);
    state.cycle.entities.remove(id).expect("roster entity");
    let note = txt!("event.retired.left", name = name);
    state.event(EventKind::Info, note, None, None, None);
    Ok(())
}

pub fn unassign(state: &mut GameState, op_id: u32) {
    state.cycle.bench(op_id);
}

pub fn garrison(state: &mut GameState, op_id: u32, tile: Option<Cell>) -> ActResult {
    if state.op(op_id).is_none() {
        return Err(t!("err.no_op"));
    }
    if let Some(t) = tile {
        state.cycle.tile_opt(t).ok_or_else(|| t!("err.no_tile"))?;
        if !state.cycle.is_owned(t) {
            return Err(t!("err.garrison_owned_only"));
        }
        // One operative per tile: the previous one goes idle.
        for id in state.cycle.roster_ids() {
            if state.cycle.garrison_on(t) == Some(id) && id != op_id {
                state.cycle.bench(id);
            }
        }
    }
    unassign(state, op_id);
    if let Some(t) = tile {
        state.cycle.post_garrison(op_id, t);
    }
    Ok(())
}

pub fn lock(state: &mut GameState, op_id: u32, locked: bool) -> ActResult {
    let op = state.op_mut(op_id).ok_or_else(|| t!("err.no_op"))?;
    op.persona_mut().locked = locked;
    Ok(())
}

pub fn set_gambits(
    state: &mut GameState,
    op_id: u32,
    gambits: Vec<crate::data::Gambit>,
) -> ActResult {
    let op = state.op(op_id).ok_or_else(|| t!("err.no_op"))?;
    let slots = operative::tactic_slots(op);
    if gambits.len() > slots {
        return Err(t!("err.gambit_slots", n = slots));
    }
    let skills = skills_of(&operative::probe(op, state.cycle.equipment(op)));
    for g in &gambits {
        if let crate::data::Act::Skill { skill } = &g.act {
            if !skills.contains(skill) {
                return Err(t!("err.unknown_skill"));
            }
        }
    }
    state.op_mut(op_id).unwrap().persona_mut().orders = crate::data::sentence::orders_of(&gambits);
    Ok(())
}
