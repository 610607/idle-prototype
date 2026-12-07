//! **旧玩法**（#392，2026-12-07）：守的是旧的大地图挂机和旧教学关，最小环（据点 + 小镇 + 地下城）跑通后再删；
//! 新功能别再往这里接。
//!
//! 特别队员（`content/world.json` 的 `specials`）：条件满足时出现在候选人最前面，每人一局只来一次。时钟每一刻
//! 看一遍（`registry::BEATS` 的 [`ARRIVE`]）。

use crate::data::content;
use crate::l10n;
use crate::mech::operative::{self, Origin};
use crate::mech::state::{Candidate, EventKind, GameState};
use crate::mech::wiring::{Beat, Frame};
use crate::txt;

/// 时钟：条件满足的特别队员来到候选人里（每一刻都看一遍）。
pub const ARRIVE: Beat = Beat::each_instant("specials", arrive);

/// How far the special `id`'s condition is (have, need).
pub fn progress(state: &GameState, id: &str) -> (i32, i32) {
    let c = content();
    let Some(s) = c.special(id) else {
        return (0, 0);
    };
    crate::mech::measure::progress(state, &s.when).unwrap_or((0, s.when.need()))
}

fn arrive(state: &mut GameState, _: &Frame, _: i64) {
    let c = content();
    for s in &c.specials {
        let (have, need) = progress(state, &s.id);
        if have < need {
            continue;
        }
        let recruited = state
            .org
            .specials
            .iter()
            .any(|o| o.persona.special.as_deref() == Some(&s.id));
        let waiting = state
            .cycle
            .candidate_ops()
            .any(|(_, x)| x.persona().special.as_deref() == Some(&s.id));
        let present = state
            .cycle
            .operatives()
            .any(|o| o.persona().special.as_deref() == Some(&s.id));
        if recruited || waiting || present {
            continue;
        }
        if !state.org.met_specials.contains(&s.id) {
            state.org.met_specials.push(s.id.clone());
        }
        let id = state.alloc_id();
        let origin = Origin {
            label: txt!(
                "origin.special",
                side = l10n::Text::new(&format!("special.{}.side", s.id))
            ),
            district: None,
            profession: None,
            flavor_trait: None,
            policy_trait: None,
            rarity_bonus_bp: 0,
            min_rarity: 0,
            lock_trait: None,
        };
        let op = operative::generate(&mut state.rng, id, &s.class, &origin);
        let cid = state.alloc_id();
        let entity = op.id;
        state.cycle.admit(op);
        // Specials jump the queue.
        state.cycle.candidates.insert(
            0,
            Candidate {
                id: cid,
                entity,
                source: origin.label.clone(),
                arrived: state.time,
                free: false,
                joins: false,
                familiar: false,
            },
        );
        state.event(
            EventKind::Special,
            txt!(
                "event.special_arrived",
                name = l10n::name("special", &s.id),
                rule = l10n::Text::new(&format!("special.{}.rule", s.id))
            ),
            None,
            None,
            None,
        );
    }
}
