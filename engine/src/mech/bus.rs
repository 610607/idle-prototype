//! 这个游戏地图上的事件分发（docs/design-v2-decouple.md“R4 记录”“R8 记录”）。
//!
//! 订阅表、按顺序分发、这一轮的事件计数是规则层的（`rules::bus`）；这里是这个游戏在地图上听
//! 事件的几样东西：
//!
//! - 时钟（`Clock`）交给“每隔多久”的句式（`mech/timed.rs` 执行，哪一刻轮到谁按
//!   `rules::timed`）。
//! - 队员的经历交给经历计数（`counters.json` 和标签定义的 `received_counter`）。出征路上的经历
//!   先用 [`tally`] 记在这一趟上，回城时再记到人身上。
//! - 有条件式数它（`{"count": …}`，读内容时记在 `Content::counted`）的事件，这一轮的次数记在
//!   `Cycle::done`（`rules::bus::count`）。
//!
//! 战斗里的事件在 `battle/listen.rs`（战斗的子模块）。

use crate::data::content;
use crate::data::counters;
use crate::data::event::{Event, EventKind};
use crate::data::sentence::{Sentence, When};
use crate::kernel::entity::DefId;
use crate::mech::state::{Cycle, GameState};
use crate::rules;
use std::collections::BTreeMap;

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
            .filter(|(_, secs, _)| rules::timed::due(*secs, ev.n - state.cycle.paused_secs))
            .map(|(_, _, s)| s)
            .collect();
        for s in due {
            crate::mech::timed::apply(&mut state.cycle, s);
        }
        return;
    }
    // Some condition counts it (`{"count": …}`): one more this cycle.
    rules::bus::count(
        &mut state.cycle.done,
        content().counted[ev.kind.idx()],
        ev.kind,
    );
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
    rules::timed::placed(&cy.entities, &c.timed).flat_map(move |id| {
        c.defs[id].effects.iter().filter_map(move |s| match s.when {
            When::Every { secs } if secs > 0 => Some((id, secs, s)),
            _ => None,
        })
    })
}

#[cfg(test)]
mod tests {
    use crate::data::event::EventKind;
    use crate::data::sentence::When;
    use crate::rules::bus::Subs;

    #[test]
    fn subs_keep_table_order_per_event() {
        let w = [
            When::TagLanded,
            When::Always,
            When::Ordered,
            When::TagLanded,
            When::Every { secs: 5 },
        ];
        let s = Subs::build(w.iter().map(|w| w.hears()));
        assert_eq!(s.of(EventKind::TagLanded), &[0, 3]);
        assert_eq!(s.standing(), &[1]);
        assert_eq!(s.of(EventKind::Clock), &[4]);
        assert!(s.of(EventKind::Enter).is_empty());
        assert!(Subs::<EventKind>::default().of(EventKind::Enter).is_empty());
    }
}
