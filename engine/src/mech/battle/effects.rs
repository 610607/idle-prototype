//! 句式的执行（docs/design-v2-refactor.md“战斗内部改成读句式”）。
//!
//! 调度在 `battle.rs`：谁先动、按指令挑技能和对象、波次和回合。这里是战斗的规则：条件怎么判、
//! 命中和伤害的算法（含常驻的伤害修正）、标签的挂和消耗、标签引起的转化和反应、回合开始的再生
//! 和侵蚀。事情发生时在这里发事件、建执行的场合，句式的每一步交给 `verbs.rs` 的动词执行（R6）。
//! 都是同一个 `Battle`，这个文件是 `battle.rs` 的子模块。

use super::listen::{Ear, Ev};
use super::touching;
use super::verbs::{Cx, Mode};
use super::Num;
use super::*;
use crate::data::condition::{Leaf, Qty, Whom};

impl<'a, 'd> Battle<'a, 'd> {
    // ---- start-of-round erosion -------------------------------------------

    pub(super) fn dots(&mut self) {
        for i in 0..self.units.len() {
            if !self.units[i].alive || self.units[i].support {
                continue;
            }
            let round = Ev::of(Event::new(EventKind::RoundStart).on(i));
            // Every regen the unit carries heals as one.
            let regen: i32 = self
                .gather(Ear::On, &round, |o| match o {
                    Then::Heal {
                        bp,
                        of: Of::MaxHp,
                        scale: None,
                        per: Per::Once,
                        to: Rel::Own,
                    } => Some(*bp),
                    _ => None,
                })
                .map(|(_, bp)| bp)
                .sum();
            if regen > 0 {
                let amount = (self.units[i].n[Num::MaxHp] as i64 * regen as i64 / 10_000) as i32;
                // 几条再生合成一步：万分比相加，治一次。
                let step = Then::Heal {
                    bp: regen,
                    of: Of::MaxHp,
                    scale: None,
                    per: Per::Once,
                    to: Rel::Own,
                };
                let healed =
                    super::audit::merged(self, Mode::Rule, &step, |b| b.heal(i, i, amount));
                if healed > 0 && self.rec() {
                    let text = t!("battle.log.regen", name = self.units[i].said(), hp = healed);
                    self.push(
                        LogKind::Facility,
                        None,
                        0,
                        None,
                        Some(i),
                        Some("regen"),
                        healed,
                        text,
                        None,
                        vec![],
                    );
                }
            }
            for tag in Tag::states() {
                // Tags that hurt at the start of a round (`dot_bp`), in file order; `dot_decay`
                // stacks wear off each tick, so they pressure long fights without snowballing
                // forever on a target that cannot cleanse.
                let def = tag.def();
                let stacks = self.units[i].tags[tag.idx()];
                if def.num.dot_bp <= 0 || stacks <= 0 || !self.units[i].alive {
                    continue;
                }
                let dot = tag.dot_bp();
                let base = ((self.units[i].n[Num::MaxHp] as i64 * dot * stacks as i64) / 10_000)
                    .max(2) as i32;
                let cut: i32 = self
                    .standing(i)
                    .filter_map(|(_, _, o)| match o {
                        Then::Modify(Modifier::DotCut { tag: t, bp }) if *t == tag => Some(*bp),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(0);
                let dmg = (base as i64 * (10_000 - cut as i64) / 10_000).max(1) as i32;
                let taken = self.take_damage(i, dmg, None);
                self.units[i].tags[tag.idx()] = (stacks - def.dot_decay).max(0);
                let formula = if self.rec() {
                    let mut f = t!(
                        &format!("battle.formula.{}", tag.id()),
                        max = self.units[i].n[Num::MaxHp],
                        pct = pct(dot),
                        stacks = stacks,
                        n = base
                    );
                    if cut > 0 {
                        f.push_str(&t!(
                            &format!("battle.formula.{}_cut", tag.id()),
                            pct = pct(cut as i64),
                            n = dmg
                        ));
                    }
                    Some(f)
                } else {
                    None
                };
                let text = t!(
                    &format!("battle.log.{}", tag.id()),
                    name = self.units[i].said(),
                    stacks = stacks,
                    hp = taken
                );
                let id = self.push(
                    LogKind::Dot,
                    None,
                    0,
                    None,
                    Some(i),
                    Some(tag.id()),
                    taken,
                    text,
                    formula,
                    vec![tag],
                );
                let side = self.units[i].side.other();
                self.transmute(
                    side,
                    Event::new(EventKind::TagTick).on(i),
                    &[(tag, stacks)],
                    id,
                    1,
                );
                self.check_death(i, id, 1);
            }
        }
    }

    /// 回合开始时单位自己的规则（敌人的族、核心的独有规则）：再生以外的、听回合开始的句式，
    /// 按身上的先后对自己做（清标签、结护盾、挂标签），每个单位一行日志。
    pub(super) fn round_rules(&mut self) {
        let regen = |o: &Then| {
            matches!(
                o,
                Then::Heal {
                    of: Of::MaxHp,
                    scale: None,
                    per: Per::Once,
                    to: Rel::Own,
                    ..
                }
            )
        };
        for i in 0..self.units.len() {
            if !self.units[i].alive || self.units[i].support {
                continue;
            }
            let round = Ev::of(Event::new(EventKind::RoundStart).on(i));
            let rules: Vec<(&'a Source, &'a Sentence)> = self
                .heard(Ear::On, &round)
                .filter(|(_, _, s)| !s.then.iter().all(regen))
                .map(|(_, src, s)| (src, s))
                .collect();
            for (src, s) in rules {
                let mut cx = Cx::new(Mode::Rule, i, i).from(src);
                self.perform(&mut cx, &s.then);
                self.rule_line(&mut cx, "battle.log.rule_round", None);
            }
        }
    }

    /// 一个单位自己的规则做完了：写一行日志（做了什么），返回这一行的编号。
    pub(super) fn rule_line(&mut self, cx: &mut Cx, key: &str, cause: Option<u32>) -> Option<u32> {
        if cx.bits.is_empty() || !self.rec() {
            return None;
        }
        let u = cx.main;
        let src = cx.src();
        let parts = std::mem::take(&mut cx.bits).join(&t!("battle.sep.comma"));
        let text = t!(
            key,
            name = self.units[u].said(),
            src = src.name(),
            parts = parts
        );
        let tags = cx.applied.clone();
        Some(self.push(
            LogKind::Facility,
            cause,
            cx.depth,
            Some(u),
            Some(u),
            Some(&src.label()),
            0,
            text,
            None,
            tags,
        ))
    }

    /// One condition of a sentence or an order, for the unit `own` that carries it.
    pub(super) fn holds(&self, own: usize, ev: &Ev, c: &Check) -> bool {
        // 写族说的是族下任何一个（`Tag::held_in`）。
        let has = |u: Option<usize>, tag: Tag| {
            u.is_some_and(|u| tag.held_in().any(|t| self.units[u].tags[t.idx()] > 0))
        };
        match c {
            Check::Rule(c) => self.cond_ok(own, c),
            Check::Defending => self.input.setting.defending,
            Check::TargetHasTag { tag } => has(ev.on, *tag),
            Check::SelfHasTag { tag } => has(Some(own), *tag),
            Check::EventTag { tag } => ev.names(*tag),
            Check::Pair { a, b } => {
                ev.tag.is_some_and(|t| t.under(*a) || t.under(*b))
                    && has(ev.on, *a)
                    && has(ev.on, *b)
            }
            Check::AnyTagReached { n } => self.reached(ev, *n).is_some(),
            // The category tags of the event's unit's definition.
            Check::Kind { cat } => ev.on.is_some_and(|u| self.units[u].cats.contains(cat)),
            Check::General(c) => c.holds(&mut |l| self.measure(own, ev, l)),
        }
    }

    /// A quantity read in a battle (`data::condition`, R5), for the unit `own` that carries the
    /// condition: `None` when there is nobody to read it on.
    fn measure(&self, own: usize, ev: &Ev, leaf: Leaf) -> Option<i32> {
        let r = match leaf {
            Leaf::Event(e) => {
                let tag = e.tag.is_none_or(|t| ev.names(t));
                let reached = e.reached.is_none_or(|n| self.reached(ev, n).is_some());
                let family = e
                    .family
                    .is_none_or(|f| ev.tag.is_some_and(|t| t.family() == f));
                let on = e.on.is_none_or(|w| match w {
                    crate::data::condition::EventOn::Own => ev.on == Some(own),
                    crate::data::condition::EventOn::Host => {
                        ev.on.is_some() && ev.on == self.units[own].host
                    }
                });
                return Some((tag && reached && family && on) as i32);
            }
            // Events are counted on the map, not in a battle.
            Leaf::Count(_) => return None,
            Leaf::Read(r) => r,
        };
        let me = &self.units[own];
        let units = |w: Option<Whom>| -> Vec<usize> {
            match w {
                Some(Whom::Own) => vec![own],
                Some(Whom::Target) => ev.on.into_iter().collect(),
                Some(Whom::Allies) => self.living(me.side).collect(),
                Some(Whom::Foes) => self.living(me.side.other()).collect(),
                Some(Whom::SameColumn) => self
                    .living(me.side)
                    .filter(|&u| u != own && self.units[u].column == me.column)
                    .collect(),
                Some(Whom::Adjacent) => self
                    .living(me.side)
                    .filter(|&u| {
                        let x = &self.units[u];
                        touching((me.row, me.column), (x.row, x.column))
                    })
                    .collect(),
                _ => vec![],
            }
        };
        let per = |f: &dyn Fn(&Unit) -> i32| {
            r.cmp
                .pick(units(r.of).into_iter().map(|u| f(&self.units[u])))
        };
        match r.q {
            Qty::Stacks => per(&|u| match r.tag {
                Some(t) => t.held_in().map(|x| u.tags[x.idx()]).sum(),
                None => Tag::stacking().map(|t| u.tags[t.idx()]).max().unwrap_or(0),
            }),
            Qty::Cards => per(&|u| Tag::cards().filter(|t| u.tags[t.idx()] > 0).count() as i32),
            Qty::Def => per(&|u| u.n[Num::Def]),
            Qty::Row => per(&|u| (u.row == Row::Back) as i32),
            Qty::Column => per(&|u| u.column as i32),
            Qty::HpPct => per(&|u| {
                if u.n[Num::MaxHp] <= 0 {
                    0
                } else {
                    (u.n[Num::Hp] as i64 * 100 / u.n[Num::MaxHp] as i64) as i32
                }
            }),
            Qty::Foes => Some(self.living(me.side.other()).count() as i32),
            Qty::Wave => Some(self.wave as i32),
            Qty::Round => Some(self.round as i32),
            Qty::Defending => Some(self.input.setting.defending as i32),
            // Whether its definition carries the category tag `id`.
            Qty::Cat => {
                let cat = r.id.as_deref().unwrap_or_default();
                per(&|u| u.cats.iter().any(|c| c == cat) as i32)
            }
            // Read on the map (`mech::measure`), never in a battle.
            _ => None,
        }
    }

    pub(super) fn all_hold(&self, own: usize, ev: &Ev, s: &Sentence) -> bool {
        s.conds.iter().all(|c| self.holds(own, ev, c))
    }

    /// The first tag this action pushed to `n` stacks on the target.
    pub(super) fn reached(&self, ev: &Ev, n: i32) -> Option<Tag> {
        let (t, before) = (ev.on?, ev.before?);
        Tag::stacking().find(|tg| before[tg.idx()] < n && self.units[t].tags[tg.idx()] >= n)
    }

    // ---- tags --------------------------------------------------------------

    /// A rule switch held by anyone standing on `side`: the first holder's source.
    pub(super) fn side_switch(&self, side: Side, sw: Switch) -> Option<Source> {
        self.present(side)
            .find_map(|u| self.units[u].switch(sw).cloned())
    }

    /// Rule change: `side` did `e` (on an enemy, with `tags`); matching transmutes add their tag
    /// to the same target. Each distinct rule fires once per event. Returns the tags that landed.
    pub(super) fn transmute(
        &mut self,
        side: Side,
        e: Event<usize>,
        tags: &[(Tag, i32)],
        cause: u32,
        depth: u8,
    ) -> Vec<Tag> {
        let mut out = Vec::new();
        let target = e.on.expect("rule changes act on someone");
        if !self.units[target].alive || self.units[target].side == side {
            return out;
        }
        let ev = Ev::of(e).with_tags(tags);
        let mut rules: Vec<(&'a Source, Tag, &'a Then)> = Vec::new();
        for (_, src, s) in self.heard(Ear::Side(side), &ev) {
            for o in &s.then {
                let (Then::Convert { .. }, Some(Check::EventTag { tag: from })) =
                    (o, s.conds.first())
                else {
                    continue;
                };
                if !rules.iter().any(|r| r.0 == src && r.1 == *from) {
                    rules.push((src, *from, o));
                }
            }
        }
        for (src, from, o) in rules {
            if !tags.iter().any(|(t, n)| *t == from && *n > 0) {
                continue;
            }
            let mut cx = Cx::new(Mode::Transmute, target, target)
                .from(src)
                .at(Some(cause), depth)
                .event(e.kind, Some(from), 0);
            self.perform(&mut cx, std::slice::from_ref(o));
            out.extend(cx.applied);
        }
        out
    }

    /// The reaction table (content/reactions.json): tags `side` just put on enemy `target` react
    /// with what it already carries, the first row that fits each new tag. A row that goes off
    /// leaves its reaction card on the target (反应牌, the tag with the row's id) until the round
    /// ends — a round longer when `side` holds 余波 (`Switch::Afterglow`) — and every row research
    /// opened for `side` that reads the card goes off in turn (第二段反应). Returns (stacks
    /// consumed, tags added).
    pub(super) fn tag_reactions(
        &mut self,
        side: Side,
        actor: usize,
        target: usize,
        applied: &[Tag],
        cause: u32,
        depth: u8,
    ) -> (Vec<(Tag, i32)>, Vec<Tag>) {
        let mut consumed = Vec::new();
        let mut added = Vec::new();
        // Either side sets reactions off on the other: the table needs no switch any more, so the
        // foes' tags meeting on the squad react too (docs/design-v2-one-vocabulary.md “5 重理
        // 反应表” has both ways measured).
        if applied.is_empty() || self.units[target].side == side {
            return (consumed, added);
        }
        // 战报诊断: what the allies put on foes (the stacking state tags, not reaction cards).
        if side == Side::Ally {
            for t in dedup_tags(applied) {
                if t.is_card() {
                    continue;
                }
                match self.put_on_foes.iter_mut().find(|x| x.0 == t) {
                    Some(x) => x.1 += 1,
                    None => self.put_on_foes.push((t, 1, false)),
                }
            }
        }
        for new in dedup_tags(applied) {
            if !self.units[target].alive {
                break;
            }
            let ev = Ev::of(
                Event::new(EventKind::TagLanded)
                    .on(target)
                    .by(actor)
                    .tag(new),
            );
            // The table in file order; the first row that fits this tag is the one that happens.
            let Some(&(row, r, rule)) = self.reaction_rows(side, &ev).first() else {
                continue;
            };
            let mut cx = Cx::new(Mode::Row, actor, target).at(Some(cause), depth);
            self.perform(&mut cx, &rule.then);
            let n = cx.n;
            let id = self.fired(row, r, &mut cx, None, cause, depth);
            consumed.extend(cx.consumed.iter().copied());
            added.extend(cx.applied.iter().copied());
            self.settle_row(&cx, id, depth);
            // 反应牌, and what reads it.
            let Some(card) = Tag::card_of(&r.id) else {
                continue;
            };
            if !self.units[target].alive {
                continue;
            }
            let stay = self.side_switch(side, Switch::Afterglow).is_some() as u8;
            self.units[target].tags[card.idx()] = 1;
            self.units[target].card_until[card.idx()] = (self.round + stay) as i32;
            let ev = Ev::of(
                Event::new(EventKind::TagLanded)
                    .on(target)
                    .by(actor)
                    .tag(card),
            );
            let second = self.reaction_rows(side, &ev);
            for (row, r, rule) in second {
                if !self.units[target].alive {
                    break;
                }
                let mut cx = Cx::new(Mode::Row, actor, target)
                    .at(Some(id), depth + 1)
                    .event(EventKind::TagLanded, Some(card), n);
                self.perform(&mut cx, &rule.then);
                let id2 = self.fired(row, r, &mut cx, Some(card), id, depth + 1);
                consumed.extend(cx.consumed.iter().copied());
                added.extend(cx.applied.iter().copied());
                self.settle_row(&cx, id2, depth + 1);
            }
        }
        (consumed, added)
    }

    /// A row of the table went off (`cx` is what it did): count it against its costs and for the
    /// report, and write the log line. `card` is the reaction card a second-stage row read.
    fn fired(
        &mut self,
        row: RowId,
        r: &ReactionDef,
        cx: &mut Cx,
        card: Option<Tag>,
        cause: u32,
        depth: u8,
    ) -> u32 {
        let (actor, target) = (cx.actor, cx.main);
        self.row_uses.note(actor, row, false);
        self.row_uses.note(target, row, true);
        match self.tag_reactions.iter_mut().find(|(id, _)| *id == r.id) {
            Some(x) => x.1 += 1,
            None => self.tag_reactions.push((r.id.clone(), 1)),
        }
        // 战报诊断: a row the foes set off on an ally; the halves a row of the allies read.
        if self.units[target].side == Side::Ally {
            match self.foe_rows.iter_mut().find(|(id, _)| *id == r.id) {
                Some(x) => x.1 += 1,
                None => self.foe_rows.push((r.id.clone(), 1)),
            }
        } else if let Some((a, b)) = r.pair() {
            for x in self.put_on_foes.iter_mut().filter(|x| x.0 == a || x.0 == b) {
                x.2 = true;
            }
        }
        let parts = std::mem::take(&mut cx.bits).join(&t!("battle.sep.comma"));
        let (text, tags) = match (card, r.pair()) {
            (None, Some((a, b))) if parts.is_empty() => (
                t!(
                    "battle.log.tag_reaction_bare",
                    reaction = r.said(),
                    name = self.units[target].said(),
                    a = a.said(),
                    b = b.said()
                ),
                vec![a, b],
            ),
            (None, Some((a, b))) => (
                t!(
                    "battle.log.tag_reaction",
                    reaction = r.said(),
                    name = self.units[target].said(),
                    a = a.said(),
                    b = b.said(),
                    parts = parts
                ),
                vec![a, b],
            ),
            _ => (
                t!(
                    "battle.log.tag_reaction_card",
                    reaction = r.said(),
                    name = self.units[target].said(),
                    card = card.map(Tag::said).unwrap_or_default(),
                    parts = parts
                ),
                card.into_iter().collect(),
            ),
        };
        self.push(
            LogKind::Tag,
            Some(cause),
            depth,
            Some(actor),
            Some(target),
            Some(&r.id),
            cx.n,
            text,
            None,
            tags,
        )
    }

    /// Who a row struck may have fallen: the target, then everyone else it hurt.
    fn settle_row(&mut self, cx: &Cx, id: u32, depth: u8) {
        self.check_death(cx.main, id, depth + 1);
        for &u in &cx.struck {
            if u != cx.main {
                self.check_death(u, id, depth + 1);
            }
        }
    }

    /// Add stacks of a tag. Returns how many stacks actually landed.
    pub(super) fn add_tag(
        &mut self,
        u: usize,
        tag: Tag,
        stacks: i32,
        cause: Option<u32>,
        depth: u8,
        log: bool,
    ) -> i32 {
        if stacks <= 0 || !self.units[u].alive {
            return 0;
        }
        // A tag that shadows a gauge is never put on by hand.
        if tag.def().backed_by.is_some() {
            return 0;
        }
        self.units[u].tags_received[tag.idx()] += stacks;
        // Tag as resource: absorbers store the stacks for their next attack instead.
        if let Some(src) = self.units[u].switch(Switch::Absorb { tag }).cloned() {
            let before = self.units[u].charge[tag.idx()];
            let after = (before + stacks).min(tag.max());
            self.units[u].charge[tag.idx()] = after;
            if log && self.rec() && after > before {
                let name = src.name();
                let text = t!(
                    "battle.log.absorb_store",
                    name = self.units[u].said(),
                    src = name,
                    n = after - before,
                    tag = tag.said(),
                    total = after
                );
                self.push(
                    LogKind::Tag,
                    cause,
                    depth,
                    Some(u),
                    None,
                    Some(&src.label()),
                    after - before,
                    text,
                    None,
                    vec![tag],
                );
            }
            return 0;
        }
        let before = self.units[u].tags[tag.idx()];
        let after = (before + stacks).min(tag.max());
        self.units[u].tags[tag.idx()] = after;
        let landed = after - before;
        self.applied[tag.idx()] += landed;
        // What does not fit: the unit's own first sentence that hears it (`TagOverflow`) says
        // what becomes of it (溢出 hands every foe such a sentence, `transfer`).
        let excess = before + stacks - tag.max();
        if excess > 0 && depth <= self.rules.chain_depth && !self.no_spill {
            let ev = Ev::of(
                Event::new(EventKind::TagOverflow)
                    .on(u)
                    .tag(tag)
                    .n(excess as i64),
            );
            let first = self.heard(Ear::On, &ev).next();
            if let Some((_, src, s)) = first {
                let mut cx = Cx::new(Mode::Overflow, u, u)
                    .from(src)
                    .at(cause, depth)
                    .event(EventKind::TagOverflow, Some(tag), excess)
                    .quiet(!log);
                self.perform(&mut cx, &s.then);
            }
        }
        if landed > 0 {
            let ev = Ev::of(Event::new(EventKind::Tagged).on(u).tag(tag));
            // The first of its sentences that hears it and gains points.
            let gain = self.heard(Ear::On, &ev).find(|(_, _, s)| {
                s.then
                    .iter()
                    .any(|o| matches!(o, Then::Add { q: Qty::Pp, .. }))
            });
            if let Some((_, src, s)) = gain {
                let mut cx = Cx::new(Mode::Tagged, u, u)
                    .from(src)
                    .at(cause, depth)
                    .event(EventKind::Tagged, Some(tag), 0)
                    .quiet(!log);
                self.perform(&mut cx, &s.then);
            }
        }
        landed
    }

    pub(super) fn note_consumed(
        &mut self,
        by: usize,
        consumed: &[(Tag, i32)],
        cause: u32,
        depth: u8,
    ) {
        for (tag, n) in consumed {
            if *n <= 0 {
                continue;
            }
            self.consumed[tag.idx()] += n;
            self.units[by].tags_consumed += n;
            // What the occasion makes of a consumed stack (grounding under a defence).
            let ev = Ev::of(
                Event::new(EventKind::TagConsumed)
                    .by(by)
                    .tag(*tag)
                    .n(*n as i64),
            );
            let site: Vec<(&'a Source, &'a Sentence)> =
                self.heard_scene(Side::Ally, by, &ev).collect();
            for (src, s) in site {
                let mut cx = Cx::new(Mode::Consumed, by, by)
                    .from(src)
                    .at(Some(cause), depth)
                    .event(EventKind::TagConsumed, Some(*tag), *n);
                self.perform(&mut cx, &s.then);
            }
        }
        let total: i32 = consumed.iter().map(|(_, n)| *n).sum();
        if total > 0 && self.units[by].alive {
            // Every heal on consumption the unit carries heals as one.
            let heals = |o: &Then| match o {
                Then::Heal {
                    bp,
                    of: Of::MaxHp,
                    scale: None,
                    per: Per::ConsumedStack,
                    to: Rel::Own,
                } => Some(*bp),
                _ => None,
            };
            let ev = Ev::of(Event::new(EventKind::TagConsumed).by(by)).with_tags(consumed);
            let heal_bp: i32 = self.gather(Ear::By, &ev, heals).map(|(_, bp)| bp).sum();
            if heal_bp > 0 {
                let amount = (self.units[by].n[Num::MaxHp] as i64 * heal_bp as i64 * total as i64
                    / 10_000) as i32;
                // 消耗时的几条治疗合成一步：万分比相加，按消耗的层数治一次。
                let step = Then::Heal {
                    bp: heal_bp,
                    of: Of::MaxHp,
                    scale: None,
                    per: Per::ConsumedStack,
                    to: Rel::Own,
                };
                let healed =
                    super::audit::merged(self, Mode::Consumed, &step, |b| b.heal(by, by, amount));
                if healed > 0 {
                    let src = self
                        .gather(Ear::By, &ev, heals)
                        .next()
                        .map(|(src, _)| src.clone())
                        .unwrap_or_default();
                    let text = t!(
                        "battle.log.consume_heal",
                        name = self.units[by].said(),
                        src = src.name(),
                        n = total,
                        hp = healed
                    );
                    self.push(
                        LogKind::Tag,
                        Some(cause),
                        depth,
                        Some(by),
                        None,
                        Some(&src.label()),
                        healed,
                        text,
                        None,
                        vec![],
                    );
                }
            }
        }
    }

    // ---- damage, healing ---------------------------------------------------

    pub(super) fn take_damage(&mut self, d: usize, dmg: i32, attacker: Option<usize>) -> i32 {
        let mut rem = dmg;
        let mut broke = 0;
        if self.units[d].n[Num::Shield] > 0 {
            let absorbed = self.units[d].n[Num::Shield].min(rem);
            self.units[d].n[Num::Shield] -= absorbed;
            rem -= absorbed;
            if self.units[d].side == Side::Enemy {
                self.absorbed += absorbed;
            }
            if self.units[d].n[Num::Shield] == 0 {
                if let Some(t) = shield_tag() {
                    self.units[d].tags[t.idx()] = 0;
                }
                broke = absorbed;
            }
        }
        self.units[d].n[Num::Hp] -= rem;
        self.units[d].taken += rem;
        if self.units[d].side == Side::Enemy {
            self.foe_hurt += rem.max(0);
        }
        if let Some(a) = attacker {
            self.units[a].dealt += dmg;
        }
        if broke > 0 {
            let mut e = Event::new(EventKind::ShieldBroken)
                .on(d)
                .about(Qty::Shield, broke as i64);
            if let Some(a) = attacker {
                e = e.by(a);
            }
            let ev = Ev::of(e);
            // The first of its sentences that hears it and strikes back at the attacker.
            let burst = self.heard(Ear::On, &ev).find(|(_, _, s)| {
                s.then.iter().any(|o| {
                    matches!(
                        o,
                        Then::Hurt {
                            of: Of::Event,
                            to: Rel::Attacker,
                            ..
                        }
                    )
                })
            });
            if let (Some(_), Some((_, src, s))) = (attacker, burst) {
                let mut cx = Cx::new(Mode::ShieldBroken, d, d)
                    .from(src)
                    .by(attacker)
                    .event(EventKind::ShieldBroken, None, broke);
                self.perform(&mut cx, &s.then);
            }
            // 自己的规则（核心盾破时挂满震荡）：对自己做；挂上的标签算是打破护盾的人挂的，
            // 照反应表和他那一方已有的标签碰。
            let rules: Vec<(&'a Source, &'a Sentence)> = self
                .heard(Ear::On, &ev)
                .filter(|(_, _, s)| {
                    !s.then.iter().any(|o| {
                        matches!(
                            o,
                            Then::Hurt {
                                to: Rel::Attacker,
                                ..
                            }
                        )
                    })
                })
                .map(|(_, src, s)| (src, s))
                .collect();
            for (src, s) in rules {
                let mut cx = Cx::new(Mode::Rule, d, d)
                    .from(src)
                    .by(attacker)
                    .at(None, 1)
                    .event(EventKind::ShieldBroken, None, broke);
                self.perform(&mut cx, &s.then);
                let applied = cx.applied.clone();
                let id = self.rule_line(&mut cx, "battle.log.rule_broken", None);
                if let Some(a) = attacker.filter(|a| self.units[*a].side != self.units[d].side) {
                    let side = self.units[a].side;
                    let (consumed, _) =
                        self.tag_reactions(side, a, d, &applied, id.unwrap_or(0), 2);
                    if !consumed.is_empty() {
                        self.note_consumed(a, &consumed, id.unwrap_or(0), 2);
                    }
                }
            }
        }
        rem
    }

    pub(super) fn heal(&mut self, by: usize, to: usize, amount: i32) -> i32 {
        if !self.units[to].alive || amount <= 0 {
            return 0;
        }
        let before = self.units[to].n[Num::Hp];
        self.units[to].n[Num::Hp] = (before + amount).min(self.units[to].n[Num::MaxHp]);
        let healed = self.units[to].n[Num::Hp] - before;
        self.units[by].healed += healed;
        healed
    }

    pub(super) fn give_shield(&mut self, by: usize, to: usize, amount: i32) -> i32 {
        if !self.units[to].alive || amount <= 0 {
            return 0;
        }
        self.units[to].n[Num::Shield] += amount;
        if let Some(t) = shield_tag() {
            self.units[to].tags[t.idx()] = 1;
        }
        self.units[by].healed += amount;
        amount
    }

    pub(super) fn check_death(&mut self, u: usize, cause: u32, depth: u8) -> bool {
        if self.units[u].alive && self.units[u].n[Num::Hp] <= 0 {
            self.units[u].n[Num::Hp] = 0;
            self.units[u].alive = false;
            let text = t!("battle.log.death", name = self.units[u].said());
            self.push(
                LogKind::Death,
                Some(cause),
                depth,
                None,
                Some(u),
                None,
                0,
                text,
                None,
                vec![],
            );
            return true;
        }
        false
    }

    pub(super) fn hit(
        &mut self,
        a: usize,
        d: usize,
        power: i32,
        scale: Option<Stat>,
        consume: Option<&TagBonus>,
        bonus: Option<&TagBonus>,
    ) -> HitResult {
        let rec = self.rec();
        let mut notes: Vec<String> = Vec::new();
        let stat = scale
            .map(|s| self.units[a].stats[s.idx()])
            .unwrap_or(self.rules.plain_stat);
        let stat_bp = self.rules.stat_bp(stat);
        let mut f: i64 = power as i64 * stat_bp / 10_000;
        if rec {
            notes.push(t!("battle.note.power", pct = pct(power as i64)));
            if let Some(s) = scale {
                notes.push(format!("{} {} ×{}", s.name(), stat, pct(stat_bp)));
            }
        }
        let mul = |f: &mut i64, bp: i64| *f = *f * (10_000 + bp) / 10_000;

        // The attacker's own tags (`dealt_bp` per stack), in file order.
        for tag in Tag::states() {
            let (bp, n) = (tag.dealt_bp(), self.units[a].tags[tag.idx()] as i64);
            if bp == 0 || n <= 0 {
                continue;
            }
            mul(&mut f, bp * n);
            if rec {
                notes.push(t!(
                    &format!("battle.note.self_{}", tag.id()),
                    n = n,
                    pct = pct(bp * n)
                ));
            }
        }
        // The attacker's standing damage rules, in the order it carries them.
        // Standing rules are no event: only who is being hit matters to their conditions.
        let vs = Ev {
            on: Some(d),
            ..Ev::none()
        };
        for (src, s, o) in self.standing(a) {
            let Then::Modify(Modifier::Damage { stage, bp, per }) = o else {
                continue;
            };
            if !self.all_hold(a, &vs, s) {
                continue;
            }
            match (stage, per) {
                (Stage::OwnTag, Per::OwnStack(tag)) if *bp > 0 => {
                    let n = self.units[a].tags[tag.idx()] as i64;
                    if n > 0 {
                        mul(&mut f, *bp as i64 * n);
                        if rec {
                            notes.push(t!(
                                "battle.note.feed_on",
                                src = src.name(),
                                tag = tag.said(),
                                n = n,
                                pct = pct(*bp as i64 * n)
                            ));
                        }
                    }
                }
                (Stage::LowHp, Per::Once) => {
                    mul(&mut f, *bp as i64);
                    if rec {
                        notes.push(t!(
                            "battle.note.low_hp",
                            src = src.name(),
                            pct = pct(*bp as i64)
                        ));
                    }
                }
                (Stage::VsTag, Per::Once) => {
                    mul(&mut f, *bp as i64);
                    if rec {
                        let tag = s.conds.iter().find_map(|c| match c {
                            Check::TargetHasTag { tag } => Some(tag.said()),
                            _ => None,
                        });
                        notes.push(t!(
                            "battle.note.vs_tag",
                            src = src.name(),
                            tag = tag.unwrap_or_default(),
                            pct = pct(*bp as i64)
                        ));
                    }
                }
                _ => {}
            }
        }
        if let Some(b) = bonus {
            let n = self.units[d].tags[b.tag.idx()] as i64;
            if n > 0 {
                mul(&mut f, b.per_stack as i64 * n);
                if rec {
                    notes.push(t!(
                        "battle.note.target_tag",
                        tag = b.tag.said(),
                        n = n,
                        pct = pct(b.per_stack as i64 * n)
                    ));
                }
            }
        }
        let mut consumed = Vec::new();
        if let Some(cb) = consume {
            let have = self.units[d].tags[cb.tag.idx()];
            let n = cb.max.map(|m| have.min(m)).unwrap_or(have);
            if n > 0 {
                mul(&mut f, cb.per_stack as i64 * n as i64);
                self.units[d].tags[cb.tag.idx()] -= n;
                consumed.push((cb.tag, n));
                if rec {
                    notes.push(t!(
                        "battle.note.consume",
                        tag = cb.tag.said(),
                        n = n,
                        pct = pct(cb.per_stack as i64 * n as i64)
                    ));
                }
            }
        }
        let atk = self.units[a].n[Num::Atk] as i64;
        let raw = atk * f / 10_000;
        let def = self.units[d].n[Num::Def] as i64;
        let (base, k) = (self.rules.def_base, self.rules.def_k);
        let mitigated = raw * base / (base + def * k);
        // The target's tags (`taken_bp`): the per-stack ones add up first, in file order; then
        // each once-per-hit one multiplies on and loses its `lose_on_hit` stacks, which count
        // as consumed.
        let mut mult: i64 = 10_000;
        let mut taken_notes = Vec::new();
        for tag in Tag::states() {
            let (def, n) = (tag.def(), self.units[d].tags[tag.idx()] as i64);
            if def.taken_mode != TakenMode::Add || def.num.taken_bp == 0 {
                continue;
            }
            mult += tag.taken_bp() * n;
            if rec && n > 0 {
                taken_notes.push(t!(
                    &format!("battle.note.{}", tag.id()),
                    n = n,
                    pct = pct(tag.taken_bp() * n)
                ));
            }
        }
        for tag in Tag::states() {
            let def = tag.def();
            if def.taken_mode != TakenMode::Mul || self.units[d].tags[tag.idx()] <= 0 {
                continue;
            }
            mult = mult * (10_000 + tag.taken_bp()) / 10_000;
            let lost = def.lose_on_hit.min(self.units[d].tags[tag.idx()]);
            if lost > 0 {
                self.units[d].tags[tag.idx()] -= lost;
                consumed.push((tag, lost));
            }
            if rec {
                taken_notes.push(t!(
                    &format!("battle.note.{}", tag.id()),
                    pct = pct(tag.taken_bp())
                ));
            }
        }
        let mut dmg = (mitigated * mult / 10_000).max(1) as i32;
        // Rule change: consumed stacks also tear off a slice of max HP, ignoring defence.
        let hit = Ev::of(Event::new(EventKind::TagConsumed).on(d).by(a)).with_tags(&consumed);
        // Every burst on consumption the attacker carries adds to this one hit.
        let burst_bp: i64 = self
            .gather(Ear::By, &hit, |o| match o {
                Then::Hurt {
                    bp,
                    of: Of::MaxHp,
                    per: Per::ConsumedStack,
                    to: Rel::Main,
                } => Some(*bp),
                _ => None,
            })
            .map(|(_, bp)| bp as i64)
            .sum();
        let burst_n: i64 = consumed
            .iter()
            .filter(|(t, _)| t.def().lose_on_hit == 0)
            .map(|(_, n)| *n as i64)
            .sum();
        if burst_bp > 0 && burst_n > 0 {
            let extra = (self.units[d].n[Num::MaxHp] as i64 * burst_bp * burst_n / 10_000) as i32;
            dmg += extra;
            if rec {
                taken_notes.push(t!("battle.note.burst", n = burst_n, dmg = extra));
            }
        }
        let formula = if rec {
            let mut s = t!(
                "battle.formula.attack",
                atk = atk,
                notes = notes.join(" × "),
                raw = raw
            );
            s.push_str(&t!("battle.formula.defense", def = def, n = mitigated));
            if !taken_notes.is_empty() {
                s.push_str(&t!(
                    "battle.formula.taken",
                    notes = taken_notes.join(&t!("battle.sep.comma")),
                    n = dmg
                ));
            } else if dmg as i64 != mitigated {
                s.push_str(&t!("battle.formula.floor", n = dmg));
            }
            Some(s)
        } else {
            None
        };
        let dealt = dmg;
        self.take_damage(d, dmg, Some(a));
        HitResult {
            dealt,
            consumed,
            formula,
            killed: self.units[d].n[Num::Hp] <= 0,
        }
    }

    // ---- active actions ----------------------------------------------------

    pub(super) fn act(&mut self, a: usize, skill_id: &str, t: usize, rule: Option<usize>) {
        let c = self.book;
        let sk = &c.skills[skill_id];
        let sen = &c.skills[skill_id].rule;
        self.units[a].ap.spend(sen.cost.ap);
        for r in self.reacted.iter_mut() {
            *r = 0;
        }
        let rule_note = rule.map(|r| t!("battle.rule", n = r + 1));
        let id = self.push(
            LogKind::Action,
            None,
            0,
            Some(a),
            Some(t),
            Some(skill_id),
            0,
            String::new(),
            None,
            vec![],
        );

        if sen.who == (Who::Ordered { ally: true }) {
            let mut cx = Cx::new(Mode::Support, a, t).at(Some(id), 1);
            self.perform(&mut cx, &sen.then);
            let (parts, tags) = (cx.bits, cx.tags);
            if self.rec() {
                let text = t!(
                    "battle.log.support",
                    name = self.units[a].said(),
                    target = if t == a {
                        t!("battle.self")
                    } else {
                        self.units[t].said()
                    },
                    skill = sk.said(),
                    parts = parts.join(&t!("battle.sep.comma"))
                );
                self.fill(id, text, None, tags, 0, rule_note);
            }
            return;
        }

        // Offensive: allies of the target may step in front.
        let mut target = t;
        if let Some(g) = self.react(
            Event::new(EventKind::AllyTargeted).on(t).by(a),
            self.units[t].side,
            id,
            1,
        ) {
            target = g;
        }
        let before = self.units[target].tags.clone();
        let mut cx = Cx::new(Mode::Attack, a, target).at(Some(id), 1);
        self.perform(&mut cx, &sen.then);
        let mut applied = cx.applied;
        let mut consumed = cx.consumed;
        let dealt = cx.dealt;
        let formula = cx.formula;
        let extra_text = cx.extra;

        // On-hit traits and stored charges (tags as resources) land on the target.
        if self.units[target].alive && dealt > 0 {
            let hit = Ev::of(Event::new(EventKind::OwnHit).on(target).by(a));
            let on_hit: Vec<&'a Sentence> = self.heard(Ear::By, &hit).map(|(_, _, s)| s).collect();
            let mut cx = Cx::new(Mode::OnHit, a, target).at(Some(id), 1);
            for s in on_hit {
                self.perform(&mut cx, &s.then);
            }
            applied.extend(cx.applied);
            for tag in Tag::states() {
                let n = self.units[a].charge[tag.idx()];
                if n > 0 {
                    self.units[a].charge[tag.idx()] = 0;
                    let landed = self.add_tag(target, tag, n, Some(id), 1, false);
                    if landed > 0 {
                        applied.push(tag);
                        let src = self.units[a]
                            .switch(Switch::Absorb { tag })
                            .cloned()
                            .unwrap_or_default();
                        let text = t!(
                            "battle.log.absorb_release",
                            name = self.units[a].said(),
                            src = src.name(),
                            n = landed,
                            tag = tag.said(),
                            target = self.units[target].said()
                        );
                        self.push(
                            LogKind::Tag,
                            Some(id),
                            1,
                            Some(a),
                            Some(target),
                            Some(&src.label()),
                            landed,
                            text,
                            None,
                            vec![tag],
                        );
                    }
                }
            }
        }

        if self.rec() {
            let mut text = t!(
                "battle.log.attack",
                name = self.units[a].said(),
                target = self.units[target].said(),
                skill = sk.said(),
                dmg = dealt
            );
            if target != t {
                text.push_str(&t!(
                    "battle.attack.guarded",
                    name = self.units[target].said()
                ));
            }
            let mut tags = applied.clone();
            for (tg, n) in &consumed {
                if *n > 0 {
                    text.push_str(&t!("battle.attack.consumed", n = n, tag = tg.said()));
                    tags.push(*tg);
                }
            }
            if !applied.is_empty() {
                let names: Vec<String> = dedup_tags(&applied)
                    .iter()
                    .map(|t| format!("[{}]", t.said()))
                    .collect();
                text.push_str(&t!("battle.attack.applied", tags = names.join("")));
            }
            if !extra_text.is_empty() {
                text.push_str(&t!(
                    "battle.attack.extra",
                    list = extra_text.join(&t!("battle.sep.comma"))
                ));
            }
            self.fill(id, text, formula, dedup_tags(&tags), dealt, rule_note);
        }
        self.settle(a, target, &mut applied, &mut consumed, id, 1);
        self.check_death(target, id, 1);

        // Generic rule: any tag reaching the threshold grants one extra action per round.
        if self.units[a].alive && !self.units[a].resonance_used {
            let ev = Ev::of(Event::new(EventKind::TagLanded).on(target).by(a)).with_before(&before);
            let res = self
                .heard(Ear::By, &ev)
                .find_map(|(_, src, s)| match s.conds.first() {
                    Some(Check::AnyTagReached { n }) if s.then.contains(&Then::ExtraAction {}) => {
                        Some((src, s, *n))
                    }
                    _ => None,
                });
            if let Some((src, s, th)) = res {
                if let Some(tg) = self.reached(&ev, th) {
                    let mut cx = Cx::new(Mode::Resonance, a, target)
                        .from(src)
                        .at(Some(id), 1)
                        .event(EventKind::TagLanded, Some(tg), th);
                    self.perform(&mut cx, &s.then);
                }
            }
        }

        self.after_hit(a, target, &applied, &consumed, id, 1);
    }

    /// After an action of `by` on `t`: what the stacks it consumed and put on do, in causal
    /// order — `by` heals on what it consumed, the rule changes of its side turn consumed and
    /// landed stacks into others, the tags react with what `t` carries (`reactions.json`), and
    /// what those reactions consumed counts and turns too. `applied` and `consumed` grow by
    /// everything that followed. Nothing past the heal happens between units of one side.
    pub(super) fn settle(
        &mut self,
        by: usize,
        t: usize,
        applied: &mut Vec<Tag>,
        consumed: &mut Vec<(Tag, i32)>,
        cause: u32,
        depth: u8,
    ) {
        self.note_consumed(by, consumed, cause, depth);
        if self.units[t].side == self.units[by].side {
            return;
        }
        let side = self.units[by].side;
        let mut more = self.transmute(
            side,
            Event::new(EventKind::TagConsumed).on(t),
            consumed,
            cause,
            depth,
        );
        let landed: Vec<(Tag, i32)> = dedup_tags(applied).iter().map(|x| (*x, 1)).collect();
        more.extend(self.transmute(
            side,
            Event::new(EventKind::TagLanded).on(t),
            &landed,
            cause,
            depth,
        ));
        applied.extend(more);
        let (rc, ra) = self.tag_reactions(side, by, t, applied, cause, depth);
        if !rc.is_empty() {
            self.note_consumed(by, &rc, cause, depth);
            let more = self.transmute(
                side,
                Event::new(EventKind::TagConsumed).on(t),
                &rc,
                cause,
                depth,
            );
            applied.extend(more);
            consumed.extend(rc);
        }
        applied.extend(ra);
    }

    /// Fire the reactions an offensive hit can cause, in causal order.
    pub(super) fn after_hit(
        &mut self,
        a: usize,
        target: usize,
        applied: &[Tag],
        consumed: &[(Tag, i32)],
        cause: u32,
        depth: u8,
    ) {
        if depth > self.rules.chain_depth {
            return;
        }
        let side = self.units[a].side;
        for tag in dedup_tags(applied) {
            if self.units[target].alive {
                self.react(
                    Event::new(EventKind::TagLanded).on(target).by(a).tag(tag),
                    side,
                    cause,
                    depth,
                );
            }
        }
        if self.units[target].alive {
            self.react(
                Event::new(EventKind::AllyHit).on(target).by(a),
                side,
                cause,
                depth,
            );
        }
        if consumed.iter().any(|(_, n)| *n > 0) && self.units[target].alive {
            self.react(
                Event::new(EventKind::TagConsumed).on(target).by(a),
                side,
                cause,
                depth,
            );
        }
        let low = self.rules.low_hp_pct;
        if self.units[target].alive && self.units[target].hp_pct_lt(low) {
            self.react(
                Event::new(EventKind::AllyLowHp).on(target).by(a),
                self.units[target].side,
                cause,
                depth,
            );
        }
    }

    // ---- reactions ---------------------------------------------------------

    /// 进场时的技能（`when: enter`）：每一波接敌后，按默认次序，带着这种技能、条件成立、付得起的
    /// 人做一次，`who: foes` 对敌方每一个站着的人（每一个都重判条件），`who: own` 对自己。
    pub(super) fn muster_skills(&mut self) {
        let c = self.book;
        let mut order: Vec<usize> = (0..self.units.len()).filter(|&u| self.active(u)).collect();
        order.sort_by(|&x, &y| self.default_cmp(x, y));
        for u in order {
            let skills: Vec<usize> = self.units[u]
                .reacts
                .of(EventKind::Enter)
                .iter()
                .map(|&i| i as usize)
                .collect();
            for i in skills {
                let sid = self.units[u].skills[i].clone();
                let sen = &c.skills[&sid].rule;
                let targets: Vec<usize> = match sen.who {
                    Who::Foes => self.living(self.units[u].side.other()).collect(),
                    Who::Own => vec![u],
                    _ => continue,
                };
                let mut paid = false;
                for t in targets {
                    let e = Event::new(EventKind::Enter).on(t).by(u);
                    if !self.units[u].alive || !self.units[t].alive {
                        continue;
                    }
                    if !self.all_hold(u, &Ev::of(e), sen) {
                        continue;
                    }
                    if !paid {
                        if !self.units[u].pp.can(sen.cost.pp) {
                            break;
                        }
                        self.units[u].pp.spend(sen.cost.pp);
                        self.units[u].reactions += 1;
                        paid = true;
                    }
                    self.run_reaction(u, &sid, e, 0, 1);
                }
            }
        }
    }

    /// A battle event that PP reactions can answer: the first responder on `side`
    /// (`listen::Battle::responder`) pays and acts. Returns who stepped in front, for a guard.
    pub(super) fn react(
        &mut self,
        e: Event<usize>,
        side: Side,
        cause: u32,
        depth: u8,
    ) -> Option<usize> {
        if depth > self.rules.chain_depth {
            return None;
        }
        let (u, i) = self.responder(side, &Ev::of(e))?;
        let c = self.book;
        let sid = self.units[u].skills[i].clone();
        self.units[u].pp.spend(c.skills[&sid].rule.cost.pp);
        self.units[u].reactions += 1;
        self.reacted[u] += 1;
        self.run_reaction(u, &sid, e, cause, depth)
    }

    pub(super) fn run_reaction(
        &mut self,
        u: usize,
        sid: &str,
        what: Event<usize>,
        cause: u32,
        depth: u8,
    ) -> Option<usize> {
        let c = self.book;
        let sk = &c.skills[sid];
        let sen = &c.skills[sid].rule;
        let id = self.push(
            LogKind::Reaction,
            Some(cause),
            depth,
            Some(u),
            what.on,
            Some(sid),
            0,
            String::new(),
            None,
            vec![],
        );
        let t = what
            .on
            .expect("a reaction answers something that happened to someone");
        let mut cx = Cx::new(Mode::React, u, t).by(what.by).at(Some(id), depth);
        self.perform(&mut cx, &sen.then);
        let guard = cx.guard;
        let parts = cx.bits;
        let mut applied = cx.applied;
        let mut consumed = cx.consumed;
        let dealt = cx.dealt;
        let formula = cx.formula;
        if self.rec() {
            let why = t!(match what.kind {
                EventKind::AllyTargeted => "battle.trigger.ally_targeted",
                EventKind::AllyHit => "battle.trigger.ally_hit",
                EventKind::TagLanded => "battle.trigger.tag_applied",
                EventKind::AllyLowHp => "battle.trigger.ally_low_hp",
                EventKind::Enter => "battle.trigger.enter",
                _ => "battle.trigger.tag_consumed",
            });
            let mut text = t!(
                "battle.log.react",
                name = self.units[u].said(),
                why = why,
                skill = sk.said(),
                parts = parts.join(&t!("battle.sep.comma"))
            );
            for (tg, n) in &consumed {
                if *n > 0 {
                    text.push_str(&t!("battle.attack.consumed", n = n, tag = tg.said()));
                }
            }
            let mut tags: Vec<Tag> = applied.clone();
            tags.extend(consumed.iter().map(|(t, _)| *t));
            if let Some(tt) = what.tag {
                tags.push(tt);
            }
            self.fill(id, text, formula, dedup_tags(&tags), dealt, None);
        }
        self.settle(u, t, &mut applied, &mut consumed, id, depth + 1);
        if dealt > 0 {
            self.check_death(t, id, depth + 1);
            self.after_hit(u, t, &applied, &consumed, id, depth + 1);
        }
        guard
    }
}

pub(super) fn dedup_tags(v: &[Tag]) -> Vec<Tag> {
    let mut out: Vec<Tag> = Vec::new();
    for t in v {
        if !out.contains(t) {
            out.push(*t);
        }
    }
    out
}
