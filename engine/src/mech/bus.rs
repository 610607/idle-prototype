//! 事件总线（docs/design-v2-decouple.md“第二阶段”R4，“R4 记录”）：规则层分发事件的地方。
//!
//! 游戏层在事情发生的地方发事件（`data::event::Event`）；这里找出订阅它的东西，按固定的顺序
//! 交出去：
//!
//! - **地图上的事件**走 [`emit`]：时钟（`Clock`）交给“每隔多久”的句式（`mech/timed.rs` 执行），
//!   队员的经历交给经历计数（`counters.json` 和标签定义的 `received_counter`）。出征路上的经历
//!   先用 [`tally`] 记在这一趟上，回城时再记到人身上。有条件式数它（`{"count": …}`，读内容时
//!   记在 `Content::counted`）的事件，这一轮的次数记在 `Cycle::done`（R5）。
//! - **战斗里的事件**在 `mech/listen.rs`（战斗的子模块，单位和条件都在 `Battle` 里）：谁在听、
//!   按什么顺序、条件成立的才交出去。订阅表是这里的 [`Subs`]。
//!
//! 订阅表在读内容（经历计数）或单位入场（战斗）时按事件种类建好一次，分发时不再按时机筛整张
//! 句式表；表里的先后就是句式在定义里的先后，不用哈希表。

use crate::data::content;
use crate::data::counters;
use crate::data::event::{Event, EventKind};
use crate::data::sentence::{Sentence, When};
use crate::kernel::entity::DefId;
use crate::mech::state::{Cycle, GameState};
use std::collections::BTreeMap;

/// 一张句式表的订阅表：每种事件由表里哪几条句式听（下标，按表里的先后），外加常驻（`always`）
/// 的那几条。时机是主动技能（`ordered`）或空着（`None`）的不进表。
#[derive(Clone, Debug, Default)]
pub struct Subs {
    /// 第 `k` 种事件的订阅者是 `idx[off[k]..off[k + 1]]`；最后一格是常驻的。
    off: [u16; STANDING + 2],
    idx: Vec<u16>,
}

/// 常驻那一格在 `off` 里的位置。
const STANDING: usize = EventKind::N;

impl Subs {
    /// 按一张句式表的时机建表（第 `i` 项是表里第 `i` 条的时机）。
    pub fn build(whens: impl IntoIterator<Item = Option<When>>) -> Subs {
        let slots: Vec<(usize, u16)> = whens
            .into_iter()
            .enumerate()
            .filter_map(|(i, w)| {
                let slot = match w? {
                    When::Always => STANDING,
                    w => w.event()?.idx(),
                };
                Some((slot, i as u16))
            })
            .collect();
        // Counting sort: stable, so each slot keeps table order.
        let mut off = [0u16; STANDING + 2];
        for (slot, _) in &slots {
            off[slot + 1] += 1;
        }
        for k in 1..off.len() {
            off[k] += off[k - 1];
        }
        let mut next = off;
        let mut idx = vec![0u16; slots.len()];
        for (slot, i) in slots {
            idx[next[slot] as usize] = i;
            next[slot] += 1;
        }
        Subs { off, idx }
    }

    /// 听这种事件的句式（下标），按表里的先后。
    pub fn of(&self, k: EventKind) -> &[u16] {
        self.slot(k.idx())
    }

    /// 常驻的句式（下标），按表里的先后。
    pub fn standing(&self) -> &[u16] {
        self.slot(STANDING)
    }

    fn slot(&self, k: usize) -> &[u16] {
        &self.idx[self.off[k] as usize..self.off[k + 1] as usize]
    }
}

/// 地图上发一个事件（`on` 是队员编号）。战斗里的事件不走这里。
pub fn emit(state: &mut GameState, ev: Event<u32>) {
    debug_assert!(
        !ev.kind.in_battle(),
        "{:?} is dispatched inside a battle",
        ev.kind
    );
    if ev.kind == EventKind::Clock {
        if content().timed.is_empty() {
            return;
        }
        // Who listens is fixed at the start of the instant, before any of them acts.
        let due: Vec<&'static Sentence> = on_clock(&state.cycle)
            .filter(|(_, secs, _)| ev.n.rem_euclid(*secs) == 0)
            .map(|(_, _, s)| s)
            .collect();
        for s in due {
            crate::mech::timed::apply(&mut state.cycle, s);
        }
        return;
    }
    // Some condition counts it (`{"count": …}`): one more this cycle.
    if content().counted[ev.kind.idx()] {
        *state.cycle.done.entry(ev.kind).or_insert(0) += 1;
    }
    let Some(op) = ev.on else {
        return;
    };
    let by = ev.n as i32;
    for counter in counters::counters(&ev) {
        crate::mech::operative::bump_counter(state, op, counter, by);
    }
}

/// 出征路上的经历先记在这一趟上（回城时再记到人身上）：这件事听到的每个计数都记一笔，数是 0
/// 也记。
pub fn tally(into: &mut BTreeMap<String, i32>, ev: &Event<u32>) {
    for counter in counters::counters(ev) {
        *into.entry(counter.to_string()).or_insert(0) += ev.n as i32;
    }
}

/// 听时钟的句式（“每隔多久”）：局面里放着至少一个实体的定义，按定义 id 的顺序，同一个定义
/// 不管放了几个只算一次；每条带着它的间隔（秒）。
pub fn on_clock(cy: &Cycle) -> impl Iterator<Item = (&'static DefId, i64, &'static Sentence)> + '_ {
    let c = content();
    c.timed
        .iter()
        .filter(move |id| cy.entities.iter().any(|e| e.def == **id && e.at.is_some()))
        .flat_map(move |id| {
            c.defs[id].effects.iter().filter_map(move |s| match s.when {
                When::Every { secs } if secs > 0 => Some((id, secs, s)),
                _ => None,
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subs_keep_table_order_per_event() {
        let w = [
            Some(When::TagLanded),
            Some(When::Always),
            Some(When::Ordered),
            None,
            Some(When::TagLanded),
            Some(When::Every { secs: 5 }),
        ];
        let s = Subs::build(w);
        assert_eq!(s.of(EventKind::TagLanded), &[0, 4]);
        assert_eq!(s.standing(), &[1]);
        assert_eq!(s.of(EventKind::Clock), &[5]);
        assert!(s.of(EventKind::Enter).is_empty());
        assert!(Subs::default().of(EventKind::Enter).is_empty());
    }
}
