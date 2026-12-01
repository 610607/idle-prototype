//! 装备的得到（docs/design-v2-decouple.md 第 3 步）：出征掉落、编排赠送等各处拿到一件装备都走
//! 这里。已经有的（在库里、在谁身上或封存了）拆成零件。第 8 步起穿戴和封存也在这里。

use crate::data::{balance, OrgPerks};
use crate::l10n;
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
        Command::Equip { op, item } => equip(state, *op, item.as_deref()),
        Command::Seal { item, on } => seal(state, item, *on),
        _ => return None,
    })
}

pub fn receive_item(state: &mut GameState, id: &str) {
    let b = balance();
    let owned = state.cycle.has_item(id) || state.org.sealed.iter().any(|x| x == id);
    let name = l10n::name("equip", id);
    if owned {
        // Duplicates turn into materials on arrival.
        state.gain(&b.salvage);
        state.event(
            EventKind::Drop,
            b.salvage.args(txt!("event.drop.salvaged", item = name)),
            None,
            None,
            None,
        );
    } else {
        state.cycle.stash(id);
        state.event(
            EventKind::Drop,
            txt!("event.drop.item", item = name),
            None,
            None,
            None,
        );
    }
}

pub fn equip(state: &mut GameState, op_id: u32, item: Option<&str>) -> ActResult {
    if state.op(op_id).is_none() {
        return Err(t!("err.no_op"));
    }
    // Several of one item can be in the stash: the first in stash order is the one put on.
    let new = match item {
        Some(it) => Some(state.cycle.stashed(it).ok_or_else(|| t!("err.no_item"))?),
        None => None,
    };
    state.cycle.equip(op_id, new);
    Ok(())
}

/// How many items can be sealed at once: the base slots plus the organisation perks reached.
/// The seal command and the HQ view both read it.
pub fn sealed_slots(state: &GameState) -> usize {
    let b = balance();
    b.sealed_slots + OrgPerks::count(&b.org_perks.sealed, state.org.level())
}

pub fn seal(state: &mut GameState, item: &str, on: bool) -> ActResult {
    // Sealing marks an item this cycle has (in the inventory or equipped) to come back at the
    // start of every later cycle; it stays usable now. Unsealing only drops the mark, so the
    // item never exists twice (docs/game-issues.md 18).
    let slots = sealed_slots(state);
    let sealed = state.org.sealed.iter().position(|x| x == item);
    if on {
        if sealed.is_some() {
            return Err(t!("err.already_sealed"));
        }
        if state.org.sealed.len() >= slots {
            return Err(t!("err.seal_slots", n = slots));
        }
        let have = state.cycle.has_item(item);
        if !have {
            return Err(t!("err.no_item"));
        }
        state.org.sealed.push(item.to_string());
    } else {
        let pos = sealed.ok_or_else(|| t!("err.not_sealed"))?;
        state.org.sealed.remove(pos);
    }
    Ok(())
}
