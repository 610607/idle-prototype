//! 这一局的节奏（`data::maps::Pace`）：机制层凡是要问“走一格几秒”“多久结算一次”“多久来一次潮”
//! 的，都问这里，不直接读 `balance.json`。随机地图用 `balance.json` 里的数，固定地图用
//! `maps.json` 里它自己的那组。

use crate::data::maps::Pace;
use crate::data::{balance, content};
use crate::mech::state::Cycle;

/// 这一局的节奏。
pub fn of(cy: &Cycle) -> Pace {
    match cy.map.as_deref().and_then(|m| content().map(m)) {
        Some(m) => m.pace,
        None => {
            let b = balance();
            let mut p = b.pace();
            if !b.pace_ring_bp.is_empty() {
                let r = (crate::mech::pressure::deepest_owned(cy).max(0) as usize)
                    .min(b.pace_ring_bp.len() - 1);
                let bp = b.pace_ring_bp[r];
                p.travel_owned = p.travel_owned * bp / 10_000;
                p.travel_unowned = p.travel_unowned * bp / 10_000;
                p.battle_round_secs = (p.battle_round_secs * bp / 10_000).max(1);
            }
            p
        }
    }
}

impl Cycle {
    /// This cycle's pace (see [`of`]).
    pub fn pace(&self) -> Pace {
        of(self)
    }
}
