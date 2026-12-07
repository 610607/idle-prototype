//! 装备的得到（docs/design-v2-decouple.md 第 3 步）：出征掉落、编排赠送等各处拿到一件装备都走
//! 这里。已经有的（在库里、在谁身上或封存了）拆成零件。第 8 步起穿戴和封存也在这里。

use crate::data::{balance, OrgPerks};
use crate::kernel::geom::Cell;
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
        Command::Seal { item, on } => seal(state, item, *on),
        Command::Craft { item } => craft(state, item),
        Command::Dismantle { item } => dismantle(state, item),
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

/// Put an item from the stash on `host` (anything of ours with a gear slot: an operative, a
/// building) now, or take off what it carries (`item: None`). The player's `Command::Equip` goes
/// through `squads::equip`, which holds it while the host is out on a trip.
pub fn equip(state: &mut GameState, host: u32, item: Option<&str>) -> ActResult {
    if state.cycle.fighter(host).is_none() {
        return Err(t!("err.no_op"));
    }
    // Several of one item can be in the stash: the first in stash order is the one put on.
    let new = match item {
        Some(it) => Some(state.cycle.stashed(it).ok_or_else(|| t!("err.no_item"))?),
        None => None,
    };
    let r = state.cycle.equip(host, new);
    refused(state, host, r, "err.equip_incompatible")
}

/// A refused change to what `host` carries (`Cycle::equip`, `Cycle::ride`) as the player reads it:
/// `refused` when it does not fit, or why the host could not do without what it would lose.
pub fn refused(
    state: &GameState,
    host: u32,
    r: Result<(), crate::mech::query::Refit>,
    refused: &str,
) -> ActResult {
    use crate::mech::query::Refit;
    match r {
        Ok(()) => Ok(()),
        Err(Refit::Refused) => Err(t!(refused)),
        Err(Refit::Strands) => {
            let name = state
                .cycle
                .fighter(host)
                .map(crate::mech::unit::name)
                .map(|n| n.render())
                .unwrap_or_default();
            Err(t!("err.unequip_strands", name = name))
        }
    }
}

/// 能造这件装备的建筑（自己的、没告急的地上的，按格子顺序第一座）的配方：造它要花多少。
pub fn recipe(state: &GameState, item: &str) -> Option<&'static crate::data::CraftDef> {
    crafters(state).find_map(|f| f.crafts.iter().find(|x| x.item == item))
}

/// 自己的、没告急的地上能造装备的建筑（有 `crafts` 的），按格子顺序。
pub fn crafters(state: &GameState) -> impl Iterator<Item = &'static crate::data::FacilityDef> + '_ {
    let cy = &state.cycle;
    cy.tiles().filter_map(move |(i, _)| {
        let i = i as Cell;
        if !cy.is_owned(i) || cy.is_alert(i) {
            return None;
        }
        cy.facility_on(i)
            .and_then(|id| crate::data::content().facility(id))
            .filter(|f| !f.crafts.is_empty())
    })
}

/// 造一件装备：付配方的价钱，放进仓库（重复的也照样放）。
pub fn craft(state: &mut GameState, item: &str) -> ActResult {
    let r = recipe(state, item).ok_or_else(|| t!("err.no_recipe"))?;
    crate::mech::cost::spend(state, &r.cost)?;
    state.cycle.stash(item);
    state.event(
        EventKind::Drop,
        txt!("event.crafted", item = l10n::name("equip", item)),
        None,
        None,
        None,
    );
    Ok(())
}

/// 拆掉仓库里的一件装备，换成零件（和重复掉落自动分解得的一样多，`balance.json` 的 `salvage`）。
pub fn dismantle(state: &mut GameState, item: &str) -> ActResult {
    if crafters(state).next().is_none() {
        return Err(t!("err.no_crafter"));
    }
    if !state.cycle.unstash(item) {
        return Err(t!("err.no_item"));
    }
    let b = balance();
    state.gain(&b.salvage);
    state.event(
        EventKind::Drop,
        b.salvage
            .args(txt!("event.dismantled", item = l10n::name("equip", item))),
        None,
        None,
        None,
    );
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
