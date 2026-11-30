//! 装备的得到（docs/design-v2-decouple.md 第 3 步）：出征掉落、编排赠送等各处拿到一件装备都走
//! 这里。已经有的（在库里、在谁身上或封存了）拆成零件。

use crate::data::balance;
use crate::l10n;
use crate::mech::state::{EventKind, GameState};
use crate::txt;

pub fn receive_item(state: &mut GameState, id: &str) {
    let b = balance();
    let owned = state.cycle.has_item(id) || state.org.sealed.iter().any(|x| x == id);
    let name = l10n::name("equip", id);
    if owned {
        // Duplicates turn into materials on arrival.
        state.gain(&crate::data::Resources {
            parts: b.salvage_parts,
            ..Default::default()
        });
        state.event(
            EventKind::Drop,
            txt!("event.drop.salvaged", item = name, parts = b.salvage_parts),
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
