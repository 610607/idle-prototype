//! 战斗里的事件分发（docs/design-v2-decouple.md“R4 记录”）：事件总线（`mech/bus.rs`）在战斗里
//! 的那一半。是 `battle.rs` 的子模块，因为单位、站位和条件都在 `Battle` 里。
//!
//! 战斗的调度和句式的执行（`battle.rs`、`effects.rs`）在事情发生的地方发事件：
//! `Ev::of(Event::new(EventKind::…).on(…).by(…))`，再说交给谁听（[`Ear`]）。这里决定谁在听、
//! 按什么顺序、条件成立没有；交出来的句式由发事件的地方交给 `verbs.rs` 执行（R6）。
//!
//! 顺序（都不用哈希表）：
//!
//! - 一个单位身上的句式（[`Ear::On`]、[`Ear::By`]）：按它身上的先后（特质、装备、学说、设施规则，
//!   `UnitSpec::effects` 的顺序）。
//! - 一方的规则改变（[`Ear::Side`]）：这一方在场的单位（站着的，含只支援的）按入场先后，每个
//!   单位里按身上的先后。
//! - 反应技能（[`Battle::responder`]）：这一方在场的单位按站位（前排先、槽位、入场先后），每个
//!   单位里按技能的先后；第一个条件成立、付得起的出手，别人不再回应。
//! - 反应表（[`Battle::reaction_row`]）：`reactions.json` 的行序，第一行成立的发生。
//! - 场合的句式（[`Battle::heard_scene`]，守城时设施和政策给的）：`BattleInput::scene` 的
//!   顺序（范围内的设施按格子顺序，脚下的，再是政策）。`who: side` 是我方的，`foes` 是敌方的。
//!
//! 常驻的句式（`always`：规则开关、伤害修正、跳动减伤）不是事件，按 [`Battle::standing`] 读。

use super::*;
use crate::data::event::{Event, EventKind};
use crate::data::ReactionDef;

/// 战斗里的一个事件，连同条件要看的东西。没有事件时（检查指令的条件）`kind` 是 None。
#[derive(Clone, Copy)]
pub(super) struct Ev<'e> {
    pub(super) kind: Option<EventKind>,
    /// 发生在谁身上；句式条件里的“对象”。
    pub(super) on: Option<usize>,
    /// 谁引起的。
    pub(super) by: Option<usize>,
    /// 和哪个标签有关（落下的、被消耗的、跳动的那个）。
    pub(super) tag: Option<Tag>,
    /// 一下子一起落下或被消耗的几种标签（规则改变按它转化）。
    pub(super) tags: &'e [(Tag, i32)],
    /// 对象在这次行动之前的标签，“推到几层”用。
    pub(super) before: Option<&'e Stacks>,
}

impl Ev<'static> {
    /// 没有事件：检查指令的条件。
    pub(super) fn none() -> Self {
        Ev {
            kind: None,
            on: None,
            by: None,
            tag: None,
            tags: &[],
            before: None,
        }
    }

    pub(super) fn of(e: Event<usize>) -> Self {
        Ev {
            kind: Some(e.kind),
            on: e.on,
            by: e.by,
            tag: e.tag,
            ..Ev::none()
        }
    }
}

impl<'e> Ev<'e> {
    pub(super) fn with_tags<'b>(self, tags: &'b [(Tag, i32)]) -> Ev<'b>
    where
        'e: 'b,
    {
        Ev { tags, ..self }
    }

    pub(super) fn with_before<'b>(self, before: &'b Stacks) -> Ev<'b>
    where
        'e: 'b,
    {
        Ev {
            before: Some(before),
            ..self
        }
    }

    /// 这次事件说的是不是这个标签。
    pub(super) fn names(&self, tag: Tag) -> bool {
        self.tag == Some(tag) || self.tags.iter().any(|(t, n)| *t == tag && *n > 0)
    }
}

/// 谁听一个战斗事件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ear {
    /// 事情发生在谁身上，谁身上带的句式。
    On,
    /// 谁引起的，谁身上带的句式。
    By,
    /// 这一方在场的全体带的规则改变（标签转化）。
    Side(Side),
}

/// 听到一个事件的句式，按 [`Ear`] 的顺序，条件成立的才交出来：(单位, 来源, 句式)。
pub(super) struct Heard<'s, 'a> {
    b: &'s Battle<'a>,
    ev: &'s Ev<'s>,
    kind: EventKind,
    /// None：只有 `u` 这一个单位听。
    side: Option<Side>,
    u: usize,
    k: usize,
}

impl<'s, 'a> Iterator for Heard<'s, 'a> {
    type Item = (usize, &'a Source, &'a Sentence);

    fn next(&mut self) -> Option<Self::Item> {
        let units = &self.b.units;
        while self.u < units.len() {
            let unit = &units[self.u];
            let rules: &'a [(Source, Sentence)] = unit.rules;
            let hears = match self.side {
                None => true,
                Some(side) => unit.side == side && unit.alive,
            };
            if hears {
                let subs = unit.subs.of(self.kind);
                while self.k < subs.len() {
                    let (src, s) = &rules[subs[self.k] as usize];
                    self.k += 1;
                    if self.b.all_hold(self.u, self.ev, s) {
                        return Some((self.u, src, s));
                    }
                }
            }
            if self.side.is_none() {
                break;
            }
            self.u += 1;
            self.k = 0;
        }
        self.u = units.len();
        None
    }
}

impl<'a> Battle<'a> {
    /// 分发一个事件给单位身上带的句式：谁听（`ear`）、按什么顺序、条件成立的才交出来。
    pub(super) fn heard<'s>(&'s self, ear: Ear, ev: &'s Ev<'s>) -> Heard<'s, 'a> {
        let kind = ev.kind.expect("an event to dispatch");
        let (side, u) = match ear {
            Ear::On => (None, ev.on),
            Ear::By => (None, ev.by),
            Ear::Side(side) => (Some(side), Some(0)),
        };
        Heard {
            b: self,
            ev,
            kind,
            side,
            u: u.unwrap_or(self.units.len()),
            k: 0,
        }
    }

    /// 场合的句式（`BattleInput::scene`）里属于 `side` 这一方、听这个事件、条件成立的，按
    /// 场合里的顺序。条件里的“自己”是 `own`（入场的人、消耗标签的人）。
    pub(super) fn heard_scene<'s>(
        &'s self,
        side: Side,
        own: usize,
        ev: &'s Ev<'s>,
    ) -> impl Iterator<Item = (&'a Source, &'a Sentence)> + 's {
        let kind = ev.kind.expect("an event to dispatch");
        let input: &'a BattleInput = self.input;
        self.scene
            .of(kind)
            .iter()
            .map(move |&i| {
                let (src, s) = &input.scene[i as usize];
                (src, s)
            })
            .filter(move |(_, s)| {
                let mine = match s.who {
                    Who::Side => side == Side::Ally,
                    Who::Foes => side == Side::Enemy,
                    _ => false,
                };
                mine && self.all_hold(own, ev, s)
            })
    }

    /// 一个单位常驻的句式的结果（规则开关、伤害修正、跳动减伤），按身上的先后，不看条件。
    pub(super) fn standing(&self, u: usize) -> impl Iterator<Item = (&Source, &Sentence, &Then)> {
        let unit = &self.units[u];
        unit.subs.standing().iter().flat_map(move |&i| {
            let (src, s) = &unit.rules[i as usize];
            s.then.iter().map(move |o| (src, s, o))
        })
    }

    /// 反应技能：`side` 这一方谁回应这个事件、用第几个技能。只有一个人出手。
    pub(super) fn responder(&self, side: Side, ev: &Ev) -> Option<(usize, usize)> {
        let kind = ev.kind.expect("an event to react to");
        let mut order: Vec<usize> = self.present(side).collect();
        order.sort_by(|&x, &y| self.default_cmp(x, y));
        let limit = if self.side_switch(side, Switch::ChainReactions).is_some() {
            2
        } else {
            1
        };
        let c = content();
        let t = ev.on.expect("a reaction needs someone it happened to");
        for u in order {
            let unit = &self.units[u];
            if self.reacted[u] >= limit || unit.pp <= 0 || !unit.alive {
                continue;
            }
            let low_hp = kind == EventKind::AllyLowHp;
            if Some(u) == ev.by && !low_hp {
                continue;
            }
            for &i in unit.reacts.of(kind) {
                let sen = &c.skills[&unit.skills[i as usize]].rule;
                if unit.pp < sen.cost.pp {
                    continue;
                }
                // A fixture cannot step in front of a blow: it is not on the field to be hit.
                if unit.support && sen.then.contains(&Then::Guard {}) {
                    continue;
                }
                // What the moment itself asks of the one it happened to, then the skill's own
                // conditions.
                let fits = match kind {
                    EventKind::AllyTargeted => {
                        t != u && self.units[t].alive && self.units[t].side == side
                    }
                    EventKind::AllyLowHp => {
                        self.units[t].alive
                            && self.units[t].side == side
                            && self.units[t].hp_pct_lt(balance().battle_low_hp_pct)
                    }
                    _ => self.units[t].alive,
                };
                if fits && self.all_hold(u, ev, sen) {
                    return Some((u, i as usize));
                }
            }
        }
        None
    }

    /// 反应表（`reactions.json`）：这一个标签落下时，表里第一行条件成立的那一行。
    pub(super) fn reaction_row(&self, ev: &Ev) -> Option<&'static ReactionDef> {
        let own = ev.by.expect("a reaction is caused by someone");
        content()
            .reactions
            .iter()
            .filter(|r| r.rule.when.event() == ev.kind)
            .find(|r| self.all_hold(own, ev, &r.rule))
    }
}
