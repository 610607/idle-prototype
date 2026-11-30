//! 地图上的量（docs/design-v2-decouple.md“R5 记录”）：条件式（`data::condition`）在局面上怎么读。
//!
//! 量的名字是数据层的登记表 `data::condition::Qty`；这个游戏的每一个地图上的量在这里写一小段
//! “怎么读”（[`read`]，没有兜底分支）。解锁、部门、固定地图的编排和结局、见习任务、特别队员都
//! 经 [`holds`] 和 [`progress`] 读它们，不再各自数。“某种事件发生过几次”（`count`）由事件总线
//! 记在 `Cycle::done`（`mech/bus.rs`）。

use crate::data::condition::{Condition, Leaf, Qty, Reading, Whom};
use crate::data::unlocks::HOUSING;
use crate::data::Res;
use crate::mech::query::Built;
use crate::mech::state::{GameState, Phase, Terrain};

/// 读一个地图上的量（`None`：读一群人而一个人也没有；战斗里的量读不到）。
pub fn read(state: &GameState, r: &Reading) -> Option<i32> {
    let cy = &state.cycle;
    let st = &cy.stats;
    let id = r.id.as_deref().unwrap_or_default();
    let n = |k: usize| Some(k as i32);
    let flag = |b: bool| Some(b as i32);
    match r.q {
        Qty::Res => Some(cy.resources[Res::named(id)?].clamp(0, i32::MAX as i64) as i32),
        Qty::Counter => r.cmp.pick(
            cy.operatives()
                .map(|o| o.persona().counters.get(id).copied().unwrap_or(0)),
        ),
        Qty::HpPct => match r.of {
            Some(Whom::Roster) => r.cmp.pick(cy.operatives().filter_map(|o| {
                let h = crate::mech::medic::health(state, o.id.0)?;
                Some(if h.down || h.max <= 0 {
                    0
                } else {
                    (h.hp as i64 * 100 / h.max as i64) as i32
                })
            })),
            _ => None,
        },
        Qty::Stacks
        | Qty::Foes
        | Qty::Wave
        | Qty::Round
        | Qty::Defending
        | Qty::Cat
        | Qty::Hp
        | Qty::Pp
        | Qty::Shield
        | Qty::Warden => None,
        Qty::TilesOwned => n(cy
            .tiles()
            .filter(|(i, t)| cy.is_owned(*i) && t.terrain != Terrain::Hq)
            .count()),
        Qty::Owned => {
            let t = r.tile?;
            flag(cy.tile_opt(t).is_some() && cy.is_owned(t))
        }
        Qty::Won => {
            let t = r.tile?;
            flag(cy.unlocks.as_ref().is_some_and(|u| u.won.contains(&t)))
        }
        // A route turned back in front of it, or an advance stopped before fighting it.
        Qty::StoppedAt => {
            let t = r.tile?;
            flag(cy.squads().any(|s| {
                s.last.as_ref().is_some_and(|l| l.stopped_at == Some(t))
                    || s.advance
                        .as_ref()
                        .and_then(|a| a.stop.as_ref())
                        .is_some_and(|st| st.tile == Some(t))
            }))
        }
        Qty::Built => n(cy
            .tiles()
            .filter(|(i, _)| {
                cy.is_owned(*i)
                    && match (cy.building(*i), &r.id) {
                        (Built::Housing, Some(f)) => f == HOUSING,
                        (Built::Facility(x), Some(f)) => x == f,
                        (Built::Facility(_), None) => true,
                        _ => false,
                    }
            })
            .count()),
        Qty::OwnedFormer => n(cy
            .tiles()
            .filter(|(i, t)| cy.is_owned(*i) && t.former.as_deref() == Some(id))
            .count()),
        Qty::Department => flag(state.org.departments.contains(id)),
        Qty::RouteWins => Some(st.route_wins),
        Qty::SurgesHeld => Some(st.surges_held),
        Qty::ResearchDraws => Some(cy.research_count as i32),
        Qty::Reactions => Some(cy.reactions.values().sum::<u32>() as i32),
        Qty::ReactionKinds => n(cy.reactions.len()),
        Qty::TilesClaimed => Some(st.tiles_claimed),
        Qty::Hired => Some(st.hired),
        Qty::CountersWon => Some(st.counters_won),
        Qty::Customized => Some(st.customized),
        Qty::MaxRing => Some(st.max_ring),
        Qty::MaxTrust => Some(
            cy.districts()
                .filter(|d| crate::mech::world::district_owned(cy, d.id) > 0)
                .map(|d| d.trust)
                .max()
                .unwrap_or(0),
        ),
        Qty::Garrisons => n(cy.garrisons().count()),
        Qty::Policies => n(cy.districts().filter(|d| d.policy.is_some()).count()),
        Qty::Codex => n(state.org.codex.len()),
        Qty::Archived => n(state.org.archive.len()),
        Qty::Cycles => Some(state.org.cycles as i32),
        Qty::Active => flag(cy.phase == Phase::Active),
        Qty::RoutesOut => n(cy
            .squads()
            .filter(|s| s.route.iter().any(|t| !cy.is_owned(*t)))
            .count()),
        Qty::Formal => n(formal(state).count()),
        Qty::Specialty => Some(
            formal(state)
                .flat_map(|d| crate::mech::specialty::of(cy, d))
                .filter(|l| l.category == id)
                .map(|l| l.tier as i32)
                .max()
                .unwrap_or(0),
        ),
        Qty::FormalTrust => Some(
            formal(state)
                .map(|d| cy.district(d).trust)
                .max()
                .unwrap_or(0),
        ),
        Qty::Levels => Some(cy.building_grades()),
    }
}

/// The formal districts we hold ground in.
fn formal(state: &GameState) -> impl Iterator<Item = u16> + '_ {
    let cy = &state.cycle;
    cy.districts()
        .filter(move |d| d.formal && crate::mech::world::district_owned(cy, d.id) > 0)
        .map(|d| d.id)
}

fn value(state: &GameState, leaf: Leaf) -> Option<i32> {
    match leaf {
        Leaf::Read(r) => read(state, r),
        Leaf::Count(c) => Some(state.cycle.done.get(&c.event).copied().unwrap_or(0) as i32),
        // Nothing is at hand on the map.
        Leaf::Event(_) => None,
    }
}

/// 条件成立没有。
pub fn holds(state: &GameState, c: &Condition) -> bool {
    c.holds(&mut |l| value(state, l))
}

/// 进度 (有, 要)，“有”不超过“要”；`never` 是 None（`Condition::progress`）。
pub fn progress(state: &GameState, c: &Condition) -> Option<(i32, i32)> {
    c.progress(&mut |l| value(state, l))
}
