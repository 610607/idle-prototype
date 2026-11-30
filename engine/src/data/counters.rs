//! 经历计数表（`content/counters.json`）：哪种事发生在一个队员身上时，记到他的哪个经历计数。
//!
//! 机制层在事情发生的地方只报“发生了哪种事、多少”（[`Event`]），记到哪个计数由这张表和标签
//! 定义上的 `received_counter` 决定；计数的名字只出现在内容数据里（这张表、`tags.json`、
//! `exp_traits.json`），存档里的计数键名就是这些名字。

use super::{content, Tag};
use serde::{Deserialize, Serialize};

/// 发生在一个队员身上、能被经历计数记下的事。每种事带一个数（几层、几格、一次记 1）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// 一场战斗里被挂上了这个标签（数：层数）。标签定义的 `received_counter` 也记它。
    TagReceived(Tag),
    /// 一场战斗里消耗了对方的标签（数：层数）。
    TagsConsumed,
    /// 一场战斗打完时还站着，但血在残血线以下（数：1）。
    SurvivedLowHp,
    /// 出征打赢了一场（数：1）。
    RouteFightWon,
    /// 驻守的格子守住了一次来潮（数：1）。
    SurgeHeld,
    /// 出征回城，这一趟揭开了迷雾（数：格数）。
    TilesRevealed,
    /// 驻守在裂隙格上过了一小时（数：1）。
    RiftGarrisonHour,
}

/// 表里的一行：这种事发生时记到哪个计数。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CounterRule {
    pub on: Event,
    pub counter: String,
}

impl Event {
    /// 这种事记到的计数，按先标签定义、后表里的行序。
    pub fn counters(self) -> impl Iterator<Item = &'static str> {
        let tag = match self {
            Event::TagReceived(t) => t.def().received_counter.as_deref(),
            _ => None,
        };
        tag.into_iter().chain(
            content()
                .counters
                .iter()
                .filter(move |r| r.on == self)
                .map(|r| r.counter.as_str()),
        )
    }
}

/// 经历特质等的计数没有任何事会记到它：特质永远长不出来。
pub fn check(c: &super::Content) -> Vec<String> {
    let made = |name: &str| {
        c.counters.iter().any(|r| r.counter == name)
            || c.tags
                .iter()
                .any(|t| t.received_counter.as_deref() == Some(name))
    };
    c.exp_traits
        .iter()
        .filter(|x| !made(&x.counter))
        .map(|x| {
            format!(
                "exp_traits {}: nothing counts {} (counters.json, tags.json received_counter)",
                x.trait_id, x.counter
            )
        })
        .collect()
}
