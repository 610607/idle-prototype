//! 句式的执行（docs/design-v2-refactor.md“战斗内部改成读句式”）。
//!
//! 调度在 `battle.rs`：谁先动、按指令挑技能和对象、波次和回合。这里是每条句式真正生效的地方：
//! 条件怎么判、主动技能和被动技能的各种结果、命中时的伤害修正、标签引起的转化和反应、回合开始
//! 的再生和侵蚀、规则开关。两边是同一个 `Battle`，这个文件是 `battle.rs` 的子模块。

use super::listen::{Ear, Ev};
use super::*;
use crate::data::condition::{Leaf, Qty, Whom};

impl<'a> Battle<'a> {
    // ---- start-of-round erosion -------------------------------------------

    pub(super) fn dots(&mut self) {
        for i in 0..self.units.len() {
            if !self.units[i].alive || self.units[i].support {
                continue;
            }
            let round = Ev::of(Event::new(EventKind::RoundStart).on(i));
            let regen: i32 = self
                .heard(Ear::On, &round)
                .flat_map(|(_, _, s)| &s.then)
                .filter_map(|o| match o {
                    Then::HealShare {
                        bp,
                        per: Per::Once,
                        to: Rel::Own,
                    } => Some(*bp),
                    _ => None,
                })
                .sum();
            if regen > 0 {
                let amount = (self.units[i].max_hp as i64 * regen as i64 / 10_000) as i32;
                let healed = self.heal(i, i, amount);
                if healed > 0 && self.rec() {
                    let text = t!("battle.log.regen", name = self.units[i].name, hp = healed);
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
            for tag in Tag::all() {
                // Tags that hurt at the start of a round (`dot_bp`), in file order; `dot_decay`
                // stacks wear off each tick, so they pressure long fights without snowballing
                // forever on a target that cannot cleanse.
                let def = tag.def();
                let stacks = self.units[i].tags[tag.idx()];
                if def.num.dot_bp <= 0 || stacks <= 0 || !self.units[i].alive {
                    continue;
                }
                let dot = tag.dot_bp();
                let base =
                    ((self.units[i].max_hp as i64 * dot * stacks as i64) / 10_000).max(2) as i32;
                let cut: i32 = self
                    .standing(i)
                    .filter_map(|(_, _, o)| match o {
                        Then::DotCut { tag: t, bp } if *t == tag => Some(*bp),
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
                        max = self.units[i].max_hp,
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
                    name = self.units[i].name,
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

    /// One condition of a sentence or an order, for the unit `own` that carries it.
    pub(super) fn holds(&self, own: usize, ev: &Ev, c: &Check) -> bool {
        let has = |u: Option<usize>, tag: Tag| u.is_some_and(|u| self.units[u].tags[tag.idx()] > 0);
        match c {
            Check::Rule(c) => self.cond_ok(own, c),
            Check::Defending => self.input.defense,
            Check::TargetHasTag { tag } => has(ev.on, *tag),
            Check::SelfHasTag { tag } => has(Some(own), *tag),
            Check::EventTag { tag } => ev.names(*tag),
            Check::Pair { a, b } => {
                (ev.tag == Some(*a) || ev.tag == Some(*b)) && has(ev.on, *a) && has(ev.on, *b)
            }
            Check::AnyTagReached { n } => self.reached(ev, *n).is_some(),
            // A category belongs to an entity on the map; a unit in a battle has none.
            Check::Kind { .. } => false,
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
                return Some((tag && reached) as i32);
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
                _ => vec![],
            }
        };
        let per = |f: &dyn Fn(&Unit) -> i32| {
            r.cmp
                .pick(units(r.of).into_iter().map(|u| f(&self.units[u])))
        };
        match r.q {
            Qty::Stacks => per(&|u| match r.tag {
                Some(t) => u.tags[t.idx()],
                None => Tag::stacking().map(|t| u.tags[t.idx()]).max().unwrap_or(0),
            }),
            Qty::HpPct => per(&|u| {
                if u.max_hp <= 0 {
                    0
                } else {
                    (u.hp as i64 * 100 / u.max_hp as i64) as i32
                }
            }),
            Qty::Foes => Some(self.living(me.side.other()).count() as i32),
            Qty::Wave => Some(self.wave as i32),
            Qty::Round => Some(self.round as i32),
            Qty::Defending => Some(self.input.defense as i32),
            // A category belongs to an entity on the map; a unit in a battle has none.
            Qty::Cat => Some(0),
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
        let mut rules: Vec<(Source, Tag, Tag, i32)> = Vec::new();
        for (_, src, s) in self.heard(Ear::Side(side), &ev) {
            for o in &s.then {
                let (Then::Transmute { to, stacks }, Some(Check::EventTag { tag: from })) =
                    (o, s.conds.first())
                else {
                    continue;
                };
                if !rules.iter().any(|r| r.0 == *src && r.1 == *from) {
                    rules.push((src.clone(), *from, *to, *stacks));
                }
            }
        }
        for (src, from, to, stacks) in rules {
            if !tags.iter().any(|(t, n)| *t == from && *n > 0) {
                continue;
            }
            let landed = self.add_tag(target, to, stacks, Some(cause), depth, false);
            if landed > 0 {
                out.push(to);
                if self.rec() {
                    let verb = t!(match e.kind {
                        EventKind::TagConsumed => "battle.transmute.consumed",
                        EventKind::TagLanded => "battle.transmute.applied",
                        _ => "battle.transmute.tick",
                    });
                    let text = t!(
                        "battle.log.transmute",
                        src = src.name(),
                        name = self.units[target].name,
                        from = from.name(),
                        verb = verb,
                        n = landed,
                        to = to.name()
                    );
                    self.push(
                        LogKind::Tag,
                        Some(cause),
                        depth,
                        None,
                        Some(target),
                        Some(&src.label()),
                        landed,
                        text,
                        None,
                        vec![from, to],
                    );
                }
            }
        }
        out
    }

    /// Rule change: tags `side` just put on enemy `target` react with what it already carries
    /// (content/reactions.json, first match per new tag). Returns (stacks consumed, tags added).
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
        if applied.is_empty()
            || self.units[target].side == side
            || self.side_switch(side, Switch::TagReactions).is_none()
        {
            return (consumed, added);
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
            let Some(r) = self.reaction_row(&ev) else {
                continue;
            };
            let s = &r.rule;
            let (ra, rb) = r.pair();
            let mut n = 0;
            let mut parts = Vec::new();
            for e in &s.then {
                match e {
                    Then::Consume { tags } => {
                        for t in tags {
                            let k = self.units[target].tags[t.idx()];
                            if k > 0 {
                                self.units[target].tags[t.idx()] = 0;
                                consumed.push((*t, k));
                                n += k;
                            }
                        }
                    }
                    Then::Burst {
                        bp: bp_per_stack,
                        of: Of::MaxHp,
                        per: Per::ConsumedStack,
                        to: Rel::Main,
                    } => {
                        let dmg =
                            (self.units[target].max_hp as i64 * *bp_per_stack as i64 * n as i64
                                / 10_000)
                                .max(1) as i32;
                        let hp = self.take_damage(target, dmg, Some(actor));
                        parts.push(t!("battle.tag_reaction.burst", hp = hp));
                    }
                    Then::AddTag {
                        tag,
                        stacks,
                        to: Rel::Main,
                    } => {
                        let k = self.add_tag(target, *tag, *stacks, Some(cause), depth, false);
                        if k > 0 {
                            added.push(*tag);
                            parts.push(t!("battle.tag_reaction.apply", n = k, tag = tag.name()));
                        }
                    }
                    Then::AddTag {
                        tag,
                        stacks,
                        to: Rel::OtherFoes,
                    } => {
                        let others: Vec<usize> = self
                            .living(self.units[target].side)
                            .filter(|o| *o != target)
                            .collect();
                        let mut m = 0;
                        for o in others {
                            m += self.add_tag(o, *tag, *stacks, Some(cause), depth, false);
                        }
                        if m > 0 {
                            parts.push(t!("battle.tag_reaction.spread", tag = tag.name(), n = m));
                        }
                    }
                    Then::ExtraAction => {
                        if self.units[actor].alive && !self.units[actor].resonance_used {
                            self.units[actor].resonance_used = true;
                            self.units[actor].ap += 1;
                            parts.push(t!(
                                "battle.tag_reaction.extra_action",
                                name = self.units[actor].name
                            ));
                        }
                    }
                    _ => {}
                }
            }
            match self.tag_reactions.iter_mut().find(|(id, _)| *id == r.id) {
                Some(x) => x.1 += 1,
                None => self.tag_reactions.push((r.id.clone(), 1)),
            }
            let text = t!(
                "battle.log.tag_reaction",
                reaction = r.name,
                name = self.units[target].name,
                a = ra.name(),
                b = rb.name(),
                parts = parts.join(&t!("battle.sep.comma"))
            );
            let id = self.push(
                LogKind::Tag,
                Some(cause),
                depth,
                Some(actor),
                Some(target),
                Some(&r.id),
                n,
                text,
                None,
                vec![ra, rb],
            );
            self.check_death(target, id, depth + 1);
        }
        (consumed, added)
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
        if let Some(src) = self.units[u].switch(Switch::Absorb(tag)).cloned() {
            let before = self.units[u].charge[tag.idx()];
            let after = (before + stacks).min(tag.max());
            self.units[u].charge[tag.idx()] = after;
            if log && self.rec() && after > before {
                let name = src.name();
                let text = t!(
                    "battle.log.absorb_store",
                    name = self.units[u].name,
                    src = name,
                    n = after - before,
                    tag = tag.name(),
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
        // Rule change: what does not fit spills onto the enemy carrying the fewest stacks.
        let excess = before + stacks - tag.max();
        if excess > 0 && depth <= chain_depth() {
            let side = self.units[u].side;
            if let Some(src) = self.side_switch(side.other(), Switch::Overflow) {
                let to = self
                    .living(side)
                    .filter(|o| *o != u && self.units[*o].tags[tag.idx()] < tag.max())
                    .min_by(|x, y| {
                        self.units[*x].tags[tag.idx()]
                            .cmp(&self.units[*y].tags[tag.idx()])
                            .then_with(|| self.default_cmp(*x, *y))
                    });
                if let Some(o) = to {
                    let n = self.add_tag(o, tag, excess, cause, depth + 1, false);
                    if n > 0 && log && self.rec() {
                        let text = t!(
                            "battle.log.overflow",
                            src = src.name(),
                            name = self.units[u].name,
                            n = n,
                            tag = tag.name(),
                            target = self.units[o].name
                        );
                        self.push(
                            LogKind::Tag,
                            cause,
                            depth + 1,
                            None,
                            Some(o),
                            Some(&src.label()),
                            n,
                            text,
                            None,
                            vec![tag],
                        );
                    }
                }
            }
        }
        if landed > 0 {
            let ev = Ev::of(Event::new(EventKind::Tagged).on(u).tag(tag));
            let gain = self.heard(Ear::On, &ev).find_map(|(_, src, s)| {
                s.then.iter().find_map(|o| match o {
                    Then::GainPp { pp } => Some((src.clone(), *pp)),
                    _ => None,
                })
            });
            if let Some((src, pp)) = gain {
                self.units[u].pp += pp;
                if log && self.rec() {
                    let text = t!(
                        "battle.log.marked_pp",
                        name = self.units[u].name,
                        src = src.name(),
                        n = pp
                    );
                    self.push(
                        LogKind::Tag,
                        cause,
                        depth,
                        Some(u),
                        None,
                        Some(&src.label()),
                        1,
                        text,
                        None,
                        vec![tag],
                    );
                }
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
            let Some(g) = self.input.grounding.clone().filter(|g| g.per_stack > 0) else {
                continue;
            };
            if *tag == g.tag {
                let gain = g.per_stack * n;
                self.warden_gain += gain;
                let text = t!("battle.log.grounding", n = n, tag = tag.name(), gain = gain);
                self.push(
                    LogKind::Facility,
                    Some(cause),
                    depth,
                    None,
                    None,
                    Some(&g.source),
                    gain,
                    text,
                    None,
                    vec![*tag],
                );
            }
        }
        let total: i32 = consumed.iter().map(|(_, n)| *n).sum();
        if total > 0 && self.units[by].alive {
            let heals = |o: &Then| match o {
                Then::HealShare {
                    bp,
                    per: Per::ConsumedStack,
                    to: Rel::Own,
                } => Some(*bp),
                _ => None,
            };
            let ev = Ev::of(Event::new(EventKind::TagConsumed).by(by)).with_tags(consumed);
            let heal_bp: i32 = self
                .heard(Ear::By, &ev)
                .flat_map(|(_, _, s)| &s.then)
                .filter_map(heals)
                .sum();
            if heal_bp > 0 {
                let amount =
                    (self.units[by].max_hp as i64 * heal_bp as i64 * total as i64 / 10_000) as i32;
                let healed = self.heal(by, by, amount);
                if healed > 0 {
                    let src = self
                        .heard(Ear::By, &ev)
                        .find(|(_, _, s)| s.then.iter().any(|o| heals(o).is_some()))
                        .map(|(_, src, _)| src.clone())
                        .unwrap_or_default();
                    let text = t!(
                        "battle.log.consume_heal",
                        name = self.units[by].name,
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
        if self.units[d].shield > 0 {
            let absorbed = self.units[d].shield.min(rem);
            self.units[d].shield -= absorbed;
            rem -= absorbed;
            if self.units[d].shield == 0 {
                if let Some(t) = shield_tag() {
                    self.units[d].tags[t.idx()] = 0;
                }
                broke = absorbed;
            }
        }
        self.units[d].hp -= rem;
        self.units[d].taken += rem;
        if let Some(a) = attacker {
            self.units[a].dealt += dmg;
        }
        if broke > 0 {
            let mut e = Event::new(EventKind::ShieldBroken).on(d);
            if let Some(a) = attacker {
                e = e.by(a);
            }
            let ev = Ev::of(e);
            let burst = self.heard(Ear::On, &ev).find_map(|(_, src, s)| {
                s.then.iter().find_map(|o| match o {
                    Then::Burst {
                        bp,
                        of: Of::BrokenShield,
                        to: Rel::Attacker,
                        ..
                    } => Some((src.clone(), *bp)),
                    _ => None,
                })
            });
            if let (Some(a), Some((src, bp))) = (attacker, burst) {
                let back = (broke as i64 * bp as i64 / 10_000).max(1) as i32;
                if self.units[a].alive {
                    self.units[a].hp -= back;
                    self.units[a].taken += back;
                    self.units[d].dealt += back;
                    let text = t!(
                        "battle.log.shield_burst",
                        name = self.units[d].name,
                        src = src.name(),
                        n = back,
                        target = self.units[a].name
                    );
                    let id = self.push(
                        LogKind::Tag,
                        None,
                        1,
                        Some(d),
                        Some(a),
                        Some(&src.label()),
                        back,
                        text,
                        None,
                        shield_tag().into_iter().collect(),
                    );
                    self.check_death(a, id, 2);
                }
            }
        }
        rem
    }

    pub(super) fn heal(&mut self, by: usize, to: usize, amount: i32) -> i32 {
        if !self.units[to].alive || amount <= 0 {
            return 0;
        }
        let before = self.units[to].hp;
        self.units[to].hp = (before + amount).min(self.units[to].max_hp);
        let healed = self.units[to].hp - before;
        self.units[by].healed += healed;
        healed
    }

    pub(super) fn give_shield(&mut self, by: usize, to: usize, amount: i32) -> i32 {
        if !self.units[to].alive || amount <= 0 {
            return 0;
        }
        self.units[to].shield += amount;
        if let Some(t) = shield_tag() {
            self.units[to].tags[t.idx()] = 1;
        }
        self.units[by].healed += amount;
        amount
    }

    pub(super) fn check_death(&mut self, u: usize, cause: u32, depth: u8) -> bool {
        if self.units[u].alive && self.units[u].hp <= 0 {
            self.units[u].hp = 0;
            self.units[u].alive = false;
            let text = t!("battle.log.death", name = self.units[u].name);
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
        let stat = scale.map(|s| self.units[a].stats[s.idx()]).unwrap_or(50);
        let stat_bp = stat_bp(stat);
        let mut f: i64 = power as i64 * stat_bp / 10_000;
        if rec {
            notes.push(t!("battle.note.power", pct = pct(power as i64)));
            if let Some(s) = scale {
                notes.push(format!("{} {} ×{}", s.name(), stat, pct(stat_bp)));
            }
        }
        let mul = |f: &mut i64, bp: i64| *f = *f * (10_000 + bp) / 10_000;

        // The attacker's own tags (`dealt_bp` per stack), in file order.
        for tag in Tag::all() {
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
            let Then::DamageMod { stage, bp, per } = o else {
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
                                tag = tag.name(),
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
                            Check::TargetHasTag { tag } => Some(tag.name()),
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
                        tag = b.tag.name(),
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
                        tag = cb.tag.name(),
                        n = n,
                        pct = pct(cb.per_stack as i64 * n as i64)
                    ));
                }
            }
        }
        let atk = self.units[a].atk as i64;
        let raw = atk * f / 10_000;
        let def = self.units[d].def as i64;
        let (base, k) = (balance().battle_def_base, balance().battle_def_k);
        let mitigated = raw * base / (base + def * k);
        // The target's tags (`taken_bp`): the per-stack ones add up first, in file order; then
        // each once-per-hit one multiplies on and loses its `lose_on_hit` stacks, which count
        // as consumed.
        let mut mult: i64 = 10_000;
        let mut taken_notes = Vec::new();
        for tag in Tag::all() {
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
        for tag in Tag::all() {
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
        let burst_bp: i64 = self
            .heard(Ear::By, &hit)
            .flat_map(|(_, _, s)| &s.then)
            .filter_map(|o| match o {
                Then::Burst {
                    bp,
                    of: Of::MaxHp,
                    per: Per::ConsumedStack,
                    to: Rel::Main,
                } => Some(*bp as i64),
                _ => None,
            })
            .sum();
        let burst_n: i64 = consumed
            .iter()
            .filter(|(t, _)| t.def().lose_on_hit == 0)
            .map(|(_, n)| *n as i64)
            .sum();
        if burst_bp > 0 && burst_n > 0 {
            let extra = (self.units[d].max_hp as i64 * burst_bp * burst_n / 10_000) as i32;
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
            killed: self.units[d].hp <= 0,
        }
    }

    // ---- active actions ----------------------------------------------------

    pub(super) fn act(&mut self, a: usize, skill_id: &str, t: usize, rule: Option<usize>) {
        let c = content();
        let sk = &c.skills[skill_id];
        let sen = &c.skills[skill_id].rule;
        self.units[a].ap -= sen.cost.ap;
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
            let mut parts = Vec::new();
            let mut tags = Vec::new();
            for e in &sen.then {
                match e {
                    Then::Heal { ratio, scale } => {
                        let st = scale.map(|s| self.units[a].stats[s.idx()]).unwrap_or(50);
                        let amt = (self.units[a].atk as i64 * *ratio as i64 / 10_000 * stat_bp(st)
                            / 10_000) as i32;
                        let h = self.heal(a, t, amt);
                        parts.push(t!("battle.support.heal", hp = h));
                    }
                    Then::Shield { ratio } => {
                        let amt = (self.units[t].max_hp as i64 * *ratio as i64 / 10_000) as i32;
                        let s = self.give_shield(a, t, amt);
                        parts.push(t!("battle.support.shield", n = s));
                        tags.extend(shield_tag());
                    }
                    Then::AddTag { tag, stacks, to } => {
                        let who = if *to == Rel::Own { a } else { t };
                        let n = self.add_tag(who, *tag, *stacks, Some(id), 1, true);
                        if n > 0 {
                            parts.push(t!("battle.support.apply", n = n, tag = tag.name()));
                            tags.push(*tag);
                        }
                    }
                    _ => {}
                }
            }
            if self.rec() {
                let text = t!(
                    "battle.log.support",
                    name = self.units[a].name,
                    target = if t == a {
                        t!("battle.self")
                    } else {
                        self.units[t].name.clone()
                    },
                    skill = sk.name,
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
        let mut applied: Vec<Tag> = Vec::new();
        let mut consumed: Vec<(Tag, i32)> = Vec::new();
        let mut dealt = 0;
        let mut formula = None;
        let mut extra_text = Vec::new();

        for e in &sen.then {
            match e {
                Then::SelfDamage { bp } => {
                    let cost = (self.units[a].max_hp as i64 * *bp as i64 / 10_000).max(1) as i32;
                    self.units[a].hp = (self.units[a].hp - cost).max(1);
                    extra_text.push(t!("battle.extra.self_damage", n = cost));
                }
                Then::Damage {
                    power,
                    scale,
                    consume,
                    bonus,
                } => {
                    if !self.units[target].alive {
                        continue;
                    }
                    let r = self.hit(a, target, *power, *scale, consume.as_ref(), bonus.as_ref());
                    dealt += r.dealt;
                    consumed.extend(r.consumed);
                    formula = r.formula;
                }
                Then::AddTag { tag, stacks, to } => match to {
                    Rel::Main => {
                        if self.add_tag(target, *tag, *stacks, Some(id), 1, true) > 0 {
                            applied.push(*tag);
                        }
                    }
                    Rel::Own => {
                        self.add_tag(a, *tag, *stacks, Some(id), 1, true);
                    }
                    Rel::AllFoes => {
                        let opp: Vec<usize> = self.living(self.units[a].side.other()).collect();
                        for o in opp {
                            if self.add_tag(o, *tag, *stacks, Some(id), 1, true) > 0 && o == target
                            {
                                applied.push(*tag);
                            }
                        }
                        extra_text.push(t!(
                            "battle.extra.all_enemies",
                            n = stacks,
                            tag = tag.name()
                        ));
                    }
                    Rel::Attacker | Rel::OtherFoes | Rel::AllAllies => {}
                },
                Then::Spread { tag } => {
                    if self.units[target].tags[tag.idx()] > 0 {
                        let others: Vec<usize> = self
                            .living(self.units[target].side)
                            .filter(|o| *o != target)
                            .collect();
                        let mut n = 0;
                        for o in others {
                            n += self.add_tag(o, *tag, 1, Some(id), 1, true);
                        }
                        if n > 0 {
                            extra_text.push(t!("battle.extra.spread", tag = tag.name(), n = n));
                        }
                    }
                }
                Then::Amplify { stacks } => {
                    if self.units[target].alive {
                        for tag in Tag::stacking() {
                            if self.units[target].tags[tag.idx()] > 0 {
                                if self.add_tag(target, tag, *stacks, Some(id), 1, true) > 0 {
                                    applied.push(tag);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // On-hit traits and stored charges (tags as resources) land on the target.
        if self.units[target].alive && dealt > 0 {
            let hit = Ev::of(Event::new(EventKind::OwnHit).on(target).by(a));
            let on_hit: Vec<(Tag, i32)> = self
                .heard(Ear::By, &hit)
                .flat_map(|(_, _, s)| &s.then)
                .filter_map(|o| match o {
                    Then::AddTag {
                        tag,
                        stacks,
                        to: Rel::Main,
                    } => Some((*tag, *stacks)),
                    _ => None,
                })
                .collect();
            for (tag, stacks) in on_hit {
                if self.add_tag(target, tag, stacks, Some(id), 1, true) > 0 {
                    applied.push(tag);
                }
            }
            for tag in Tag::all() {
                let n = self.units[a].charge[tag.idx()];
                if n > 0 {
                    self.units[a].charge[tag.idx()] = 0;
                    let landed = self.add_tag(target, tag, n, Some(id), 1, false);
                    if landed > 0 {
                        applied.push(tag);
                        let src = self.units[a]
                            .switch(Switch::Absorb(tag))
                            .cloned()
                            .unwrap_or_default();
                        let text = t!(
                            "battle.log.absorb_release",
                            name = self.units[a].name,
                            src = src.name(),
                            n = landed,
                            tag = tag.name(),
                            target = self.units[target].name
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
                name = self.units[a].name,
                target = self.units[target].name,
                skill = sk.name,
                dmg = dealt
            );
            if target != t {
                text.push_str(&t!("battle.attack.guarded", name = self.units[target].name));
            }
            let mut tags = applied.clone();
            for (tg, n) in &consumed {
                if *n > 0 {
                    text.push_str(&t!("battle.attack.consumed", n = n, tag = tg.name()));
                    tags.push(*tg);
                }
            }
            if !applied.is_empty() {
                let names: Vec<String> = dedup_tags(&applied)
                    .iter()
                    .map(|t| format!("[{}]", t.name()))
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
                    Some(Check::AnyTagReached { n }) if s.then.contains(&Then::ExtraAction) => {
                        Some((src.clone(), *n))
                    }
                    _ => None,
                });
            if let Some((src, th)) = res {
                if let Some(tg) = self.reached(&ev, th) {
                    self.units[a].resonance_used = true;
                    self.units[a].ap += 1;
                    let text = t!(
                        "battle.log.resonance",
                        name = self.units[a].name,
                        src = src.name(),
                        target = self.units[target].name,
                        tag = tg.name(),
                        n = th
                    );
                    self.push(
                        LogKind::Extra,
                        Some(id),
                        1,
                        Some(a),
                        Some(target),
                        Some(&src.label()),
                        1,
                        text,
                        None,
                        vec![tg],
                    );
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
        if depth > chain_depth() {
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
        let low = balance().battle_low_hp_pct;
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

    /// A battle event that PP reactions can answer: the first responder on `side`
    /// (`listen::Battle::responder`) pays and acts. Returns who stepped in front, for a guard.
    pub(super) fn react(
        &mut self,
        e: Event<usize>,
        side: Side,
        cause: u32,
        depth: u8,
    ) -> Option<usize> {
        if depth > chain_depth() {
            return None;
        }
        let (u, i) = self.responder(side, &Ev::of(e))?;
        let c = content();
        let sid = self.units[u].skills[i].clone();
        self.units[u].pp -= c.skills[&sid].rule.cost.pp;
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
        let c = content();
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
        let mut guard = None;
        let mut parts = Vec::new();
        let mut applied = Vec::new();
        let mut consumed = Vec::new();
        let mut dealt = 0;
        let mut formula = None;
        let t = what
            .on
            .expect("a reaction answers something that happened to someone");
        for e in &sen.then {
            match e {
                Then::Guard => {
                    guard = Some(u);
                    parts.push(t!("battle.react.guard", name = self.units[t].name));
                }
                Then::AddTag { tag, stacks, to } => {
                    let who = match to {
                        Rel::Own => Some(u),
                        Rel::Attacker => what.by,
                        Rel::Main => Some(t),
                        Rel::AllFoes | Rel::OtherFoes | Rel::AllAllies => None,
                    };
                    if let Some(w) = who {
                        let n = self.add_tag(w, *tag, *stacks, Some(id), depth + 1, true);
                        if n > 0 {
                            parts.push(t!(
                                "battle.react.apply",
                                name = if w == u {
                                    t!("battle.self")
                                } else {
                                    self.units[w].name.clone()
                                },
                                n = n,
                                tag = tag.name()
                            ));
                            if self.units[w].side != self.units[u].side {
                                applied.push(*tag);
                            }
                        }
                    }
                }
                Then::Damage {
                    power,
                    scale,
                    consume,
                    bonus,
                } => {
                    if self.units[t].alive && self.units[t].side != self.units[u].side {
                        let r = self.hit(u, t, *power, *scale, consume.as_ref(), bonus.as_ref());
                        dealt += r.dealt;
                        consumed.extend(r.consumed);
                        formula = r.formula;
                        parts.insert(
                            0,
                            t!(
                                "battle.react.damage",
                                name = self.units[t].name,
                                dmg = r.dealt
                            ),
                        );
                        let _ = r.killed;
                    }
                }
                Then::Heal { ratio, scale } => {
                    let st = scale.map(|s| self.units[u].stats[s.idx()]).unwrap_or(50);
                    let amt = (self.units[u].atk as i64 * *ratio as i64 / 10_000 * stat_bp(st)
                        / 10_000) as i32;
                    let h = self.heal(u, t, amt);
                    parts.push(t!("battle.react.heal", name = self.units[t].name, hp = h));
                }
                Then::Shield { ratio } => {
                    let amt = (self.units[t].max_hp as i64 * *ratio as i64 / 10_000) as i32;
                    let s = self.give_shield(u, t, amt);
                    parts.push(t!("battle.react.shield", name = self.units[t].name, n = s));
                }
                _ => {}
            }
        }
        if self.rec() {
            let why = t!(match what.kind {
                EventKind::AllyTargeted => "battle.trigger.ally_targeted",
                EventKind::AllyHit => "battle.trigger.ally_hit",
                EventKind::TagLanded => "battle.trigger.tag_applied",
                EventKind::AllyLowHp => "battle.trigger.ally_low_hp",
                _ => "battle.trigger.tag_consumed",
            });
            let mut text = t!(
                "battle.log.react",
                name = self.units[u].name,
                why = why,
                skill = sk.name,
                parts = parts.join(&t!("battle.sep.comma"))
            );
            for (tg, n) in &consumed {
                if *n > 0 {
                    text.push_str(&t!("battle.attack.consumed", n = n, tag = tg.name()));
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
