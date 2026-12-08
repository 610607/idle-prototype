//! 预演（docs/design-v2-decouple.md“分组”第 8 组）：在局面的副本上把规则试一遍，不动真的局面。
//!
//! 占一格以后守不守得住、每个守军候选各守一次来潮，
//! 都在这里算出数和判断；客户端只取结果，翻成视图和文字。只在当前局面上打一场来潮（不先执行
//! 别的操作）的那一种是 [`field::surge`]，规章也要用，所以留在战场组。

use crate::kernel::geom::Cell;
use crate::mech::battle::report::BattleReport;
use crate::mech::defense::ClaimForecast;
use crate::mech::field;
use crate::mech::state::GameState;

// ---------------------------------------------------------------------------
// 占格以后
// ---------------------------------------------------------------------------

/// What the surges on a claimable tile would do once it is claimed. The claim line shows it, so
/// the cost of a claim is seen before leaving, not after (docs/design-v2-outline.md 原则 5).
pub fn claim(state: &GameState, tile: Cell) -> ClaimForecast {
    use crate::mech::query::Post;
    let mut s = state.scratch();
    s.trace = None;
    if crate::mech::territory::claim(&mut s, tile).is_err() {
        return ClaimForecast::Holds;
    }
    let holds = |op: Option<Option<u32>>| {
        field::surge(&s, tile, op, false)
            .map(|(r, _)| r.won())
            .unwrap_or(true)
    };
    if holds(None) {
        return ClaimForecast::Holds;
    }
    let cy = &s.cycle;
    let idle = cy.idle_operatives();
    let squad = cy
        .operatives()
        .filter(|o| matches!(cy.post(o), Post::Squad { .. }));
    let guard = idle
        .chain(squad)
        .map(|o| o.id.0)
        .find(|id| holds(Some(Some(*id))));
    guard
        .map(ClaimForecast::Guard)
        .unwrap_or(ClaimForecast::Falls)
}

// ---------------------------------------------------------------------------
// 守军候选
// ---------------------------------------------------------------------------

/// One candidate for a tile's garrison with the next surge fought out in advance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarrisonForecast {
    /// Who stands there: an operative, or `None` for nobody (the militia alone).
    pub op: Option<u32>,
    pub held: bool,
    pub lost_wave: Option<u8>,
    pub total_waves: u8,
    pub rounds: u32,
    pub hp_left_pct: i32,
    pub warden_gain: i32,
}

/// Every candidate for `tile`'s garrison (nobody first, then the operatives in roster order; the
/// ones the tile would not be attacked with left out), holding first, then the later the lost
/// wave, then the more health left.
pub fn garrison(state: &GameState, tile: Cell) -> Vec<GarrisonForecast> {
    let cy = &state.cycle;
    let mut out = Vec::new();
    let summarize = |op: Option<u32>, r: &BattleReport| {
        let (hp, max) = r
            .units
            .iter()
            .filter(|u| u.side == crate::mech::battle::report::Side::Ally)
            .fold((0, 0), |a, u| (a.0 + u.hp.max(0), a.1 + u.max_hp));
        GarrisonForecast {
            op,
            held: r.won(),
            lost_wave: r.lost_wave,
            total_waves: r.total_waves,
            rounds: r.rounds,
            hp_left_pct: if max > 0 { hp * 100 / max } else { 0 },
            warden_gain: r.warden_gain,
        }
    };
    if let Some((r, _)) = field::surge(state, tile, Some(None), false) {
        out.push(summarize(None, &r));
    }
    for o in cy.operatives() {
        let Some((r, _)) = field::surge(state, tile, Some(Some(o.id.0)), false) else {
            continue;
        };
        out.push(summarize(Some(o.id.0), &r));
    }
    // Holding first, then fewer rounds; the current choice stays visible anyway.
    out.sort_by_key(|g| {
        (
            !g.held,
            std::cmp::Reverse(g.lost_wave.unwrap_or(99)),
            std::cmp::Reverse(g.hp_left_pct),
        )
    });
    out
}
