//! 战斗里的事件分发（docs/design-v2-decouple.md“R4 记录”“R8 记录”）：事件总线在战斗里的那一半。
//!
//! 订阅表和“按听众的顺序、每个按表里的先后、条件成立的才交出来”是规则层的（`rules::bus`：
//! `Subs`、`heard`）；`Battle` 实现规则层的接口 `Hall`（听众是单位，带着身上的句式和订阅表）。
//! 留在这里的是这个游戏的：谁算“这一方在场的”、反应技能谁出手、反应表、场合的句式。它是
//! `battle.rs` 的子模块，因为这几样要用单位的血量、站位、反应点。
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
//! - 反应表（[`Battle::reaction_rows`]）：`reactions.json` 的行序。一个状态标签落下，第一行
//!   成立的发生；一张反应牌落下，读它的行（研究加的）都发生。研究加的行只对打开了它的一方
//!   （`switch open_row`）开着；写了代价的行按代价限次（同一个出手的人每回合几次、对同一个
//!   目标每场几次）。
//! - 场合的句式（[`Battle::heard_scene`]，守城时设施和政策给的）：`BattleInput::scene` 的
//!   顺序（范围内的设施按格子顺序，脚下的，再是政策）。`who: side` 是我方的，`foes` 是敌方的。
//!
//! 常驻的句式（`always`：规则开关、伤害修正、跳动减伤）不是事件，按 [`Battle::standing`] 读。

use super::*;
use crate::data::event::{Event, EventKind};
use crate::data::{ReactionDef, RowId};
use crate::rules::bus::{self, Hall};
use crate::rules::react::{self, Count, Keyed, Scene};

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

    /// 这次事件说的是不是这个标签（写族的话是族下任何一个）。
    pub(super) fn names(&self, tag: Tag) -> bool {
        self.tag.is_some_and(|t| t.under(tag))
            || self.tags.iter().any(|(t, n)| t.under(tag) && *n > 0)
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

/// 一场战斗里的听众是单位（按入场先后），每个带着身上的句式和它们的订阅表（规则层的分发
/// `rules::bus::heard` 按它们走）。
impl<'a> Hall<'a, EventKind> for Battle<'a, '_> {
    type Rule = (Source, Sentence);

    #[inline]
    fn size(&self) -> usize {
        self.units.len()
    }

    #[inline]
    fn subs(&self, u: usize) -> &Subs<EventKind> {
        &self.units[u].subs
    }

    #[inline]
    fn rules(&self, u: usize) -> &'a [(Source, Sentence)] {
        self.units[u].rules
    }
}

impl<'a, 'd> Battle<'a, 'd> {
    /// 分发一个事件给单位身上带的句式：谁听（`ear`）、按什么顺序、条件成立的才交出来
    /// (单位, 来源, 句式)。顺序和条件由规则层的 `rules::bus::heard` 走；一方全体听时，只有
    /// 这一方还站着的听。
    pub(super) fn heard<'s>(
        &'s self,
        ear: Ear,
        ev: &'s Ev<'s>,
    ) -> impl Iterator<Item = (usize, &'a Source, &'a Sentence)> + use<'s, 'a, 'd> {
        let kind = ev.kind.expect("an event to dispatch");
        let (side, only) = match ear {
            Ear::On => (None, Some(ev.on.unwrap_or(self.units.len()))),
            Ear::By => (None, Some(ev.by.unwrap_or(self.units.len()))),
            Ear::Side(side) => (Some(side), None),
        };
        bus::heard(
            self,
            kind,
            only,
            move |u| {
                let unit = &self.units[u];
                side.is_some_and(|side| unit.side == side && unit.alive)
            },
            move |u, (_, s)| self.all_hold(u, ev, s),
        )
        .map(|(u, (src, s))| (u, src, s))
    }

    /// 场合的句式（`BattleInput::scene`）里属于 `side` 这一方、听这个事件、条件成立的，按
    /// 场合里的顺序。条件里的“自己”是 `own`（入场的人、消耗标签的人）。
    pub(super) fn heard_scene<'s>(
        &'s self,
        side: Side,
        own: usize,
        ev: &'s Ev<'s>,
    ) -> impl Iterator<Item = (&'a Source, &'a Sentence)> + use<'s, 'a, 'd> {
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
        let limit = 1;
        let t = ev.on.expect("a reaction needs someone it happened to");
        for u in order {
            let unit = &self.units[u];
            if self.reacted[u] >= limit || !unit.pp.left() || !unit.alive {
                continue;
            }
            let low_hp = kind == EventKind::AllyLowHp;
            if Some(u) == ev.by && !low_hp {
                continue;
            }
            for &i in unit.reacts.of(kind) {
                let sen = &self.book.skill(&unit.skills[i as usize]).rule;
                if !unit.pp.can(sen.cost.pp) {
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
                            && self.units[t].hp_pct_lt(self.rules.low_hp_pct)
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

    /// 反应表（`reactions.json`）里“同一目标身上”的行：这一个标签落下时，按表里的先后，对
    /// `side` 开着、条件成立、代价还付得起的行和它们的句式。读法是规则层的 `rules::react`
    /// （和城市里的场合同一种），这个场合是 [`OnTarget`]：出手的人和这个目标碰面。
    pub(super) fn reaction_rows(
        &self,
        side: Side,
        ev: &Ev,
    ) -> Vec<(RowId, &'a ReactionDef, &'a Sentence)> {
        let own = ev.by.expect("a reaction is caused by someone");
        let scene = OnTarget { b: self, side, ev };
        react::read_keyed(&scene, self.book.table, own, Count::Every)
            .into_iter()
            .map(|h| h.row)
            .collect()
    }
}

/// “同一目标身上”这个场合：这一边是出手的人，那一边是标签落下的那个目标。行开着：默认不开的
/// 行要这一方打开了它（`switch open_row`），写了代价的还没用完（出手的人这一回合、这个目标这
/// 一波）；成立：句式的条件成立（条件里的“自己”是出手的人）。
pub(super) struct OnTarget<'s, 'a, 'd, 'e> {
    b: &'s Battle<'a, 'd>,
    side: Side,
    ev: &'s Ev<'e>,
}

impl<'a> Scene for OnTarget<'_, 'a, '_, '_> {
    type Who = usize;
    type Row = (RowId, &'a ReactionDef, &'a Sentence);
    type With = ();

    fn rows(&self) -> impl Iterator<Item = Self::Row> {
        let kind = self.ev.kind;
        self.b
            .book
            .battle_rows()
            .filter(move |(_, _, s)| s.when.event() == kind)
    }

    fn open(&self, (row, r, s): Self::Row, own: usize) -> bool {
        let b = self.b;
        let target = self.ev.on.expect("a reaction happens to someone");
        // 按标签查表时行没有按事件筛过，这里补上（逐行读时 `rows` 已经筛了）。
        s.when.event() == self.ev.kind
            && (!r.dormant || b.side_switch(self.side, Switch::OpenRow { row }).is_some())
            && b.row_uses
                .under(s.cost.per_round.map(u32::from), own, row, false)
            && b.row_uses
                .under(s.cost.per_target.map(u32::from), target, row, true)
    }

    fn others(&self, _: usize) -> impl Iterator<Item = usize> {
        self.ev.on.into_iter()
    }

    fn meets(&self, (_, _, s): Self::Row, own: usize, _: usize) -> Option<()> {
        self.b.all_hold(own, self.ev, s).then_some(())
    }
}

/// 按标签查表（#404）：拿这次事件说的标签去碰，对象身上有层数的标签是那一边的键。
impl Keyed for OnTarget<'_, '_, '_, '_> {
    fn row(&self, n: u32) -> Self::Row {
        let book = &self.b.book;
        let i = book.target_rows[n as usize];
        let r = &book.reactions[i as usize];
        (
            RowId::at(i),
            r,
            r.in_battle().expect("a battle row has a sentence"),
        )
    }

    fn triggers(&self, _: usize, out: &mut Vec<u32>) {
        out.clear();
        out.extend(self.ev.tag.map(|t| t.idx() as u32));
        out.extend(
            self.ev
                .tags
                .iter()
                .filter(|(_, n)| *n > 0)
                .map(|(t, _)| t.idx() as u32),
        );
        out.sort_unstable();
        out.dedup();
    }

    fn partners(&self, _: usize, other: usize, out: &mut Vec<u32>) {
        out.clear();
        let tags = &self.b.units[other].tags;
        out.extend((0..tags.as_slice().len() as u32).filter(|&i| tags[i as usize] > 0));
    }
}
