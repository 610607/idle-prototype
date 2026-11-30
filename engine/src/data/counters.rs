//! 经历计数表（`content/counters.json`）：哪种事发生在一个队员身上时，记到他的哪个经历计数。
//!
//! 机制层在事情发生的地方只发事件（`data::event::Event`，经历类的那几种），记到哪个计数由这张表和标签
//! 定义上的 `received_counter` 决定；计数的名字只出现在内容数据里（这张表、`tags.json`、
//! `exp_traits.json`），存档里的计数键名就是这些名字。

use super::event::{Event, EventKind};
use super::{content, Tag};
use serde::{Deserialize, Serialize};

/// 表里的一行：这种事（队员的经历，`data::event` 的经历类事件）发生时记到哪个计数。`tag` 只对
/// “被挂上标签”有意义：写了就只记这个标签。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CounterRule {
    pub on: EventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<Tag>,
    pub counter: String,
}

impl CounterRule {
    fn hears<U>(&self, ev: &Event<U>) -> bool {
        self.on == ev.kind && self.tag.is_none_or(|t| ev.tag == Some(t))
    }
}

/// 订阅表：每种事件由表里哪几行听，按行序。读内容时建一次。
pub fn index(rules: &[CounterRule]) -> Vec<Vec<u16>> {
    let mut by = vec![Vec::new(); EventKind::N];
    for (i, r) in rules.iter().enumerate() {
        by[r.on.idx()].push(i as u16);
    }
    by
}

/// 这件事记到的计数，按先标签定义（`received_counter`，只听“被挂上标签”）、后表里的行序。
pub fn counters<U>(ev: &Event<U>) -> impl Iterator<Item = &'static str> + '_ {
    let c = content();
    let tag = match (ev.kind, ev.tag) {
        (EventKind::TagReceived, Some(t)) => t.def().received_counter.as_deref(),
        _ => None,
    };
    tag.into_iter().chain(
        c.counter_subs[ev.kind.idx()]
            .iter()
            .map(move |&i| &c.counters[i as usize])
            .filter(move |r| r.hears(ev))
            .map(|r| r.counter.as_str()),
    )
}

/// 经历特质等的计数没有任何事会记到它：特质永远长不出来。
pub fn check(c: &super::Content) -> Vec<String> {
    let made = |name: &str| {
        c.counters.iter().any(|r| r.counter == name)
            || c.tags
                .iter()
                .any(|t| t.received_counter.as_deref() == Some(name))
    };
    let mut errs: Vec<String> = c
        .exp_traits
        .iter()
        .filter(|x| !made(&x.counter))
        .map(|x| {
            format!(
                "exp_traits {}: nothing counts {} (counters.json, tags.json received_counter)",
                x.trait_id, x.counter
            )
        })
        .collect();
    for r in &c.counters {
        // 战斗里的事件只在战斗里分发，时钟没有“谁”：经历计数听不到它们。
        if !r.on.experience() {
            errs.push(format!(
                "counters.json {}: {:?} is not something that happens to an operative",
                r.counter, r.on
            ));
        }
        if r.tag.is_some() && r.on != EventKind::TagReceived {
            errs.push(format!(
                "counters.json {}: only tag_received names a tag",
                r.counter
            ));
        }
    }
    errs
}
