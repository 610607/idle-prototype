//! 动词在战斗里的执行（docs/design-v2-decouple.md“R6 记录”）：句式的每一步都从这里过。
//! 是 `battle.rs` 的子模块，因为单位、日志都在 `Battle` 里。
//!
//! 动词登记表（`data::verb::VERBS`）只有名字；执行函数在这张同样下标的表 [`RUN`] 里，读内容时
//! 动词已经是枚举，所以执行是按下标取函数，不查名字（按下标取、和登记表对得上是规则层的
//! `rules::verb`；每个函数做什么是这个游戏的战斗规则，所以这个文件留在游戏层）。常驻的动词（`modify`、`switch`）不执行，
//! 由用到它的规则读（`Battle::standing`、`Unit::switch`）；`leave` 由调度做（指令里的离场），
//! `swap` 在地图上（`mech/timed.rs`）。
//!
//! 同一个动词在不同的场合（[`Mode`]）说法不同：主动技能、反应技能、反应表、入场、命中……
//! 日志的措辞、对象怎么找、能不能致死都随场合，写在各个动词自己的函数里，发事件的地方只管
//! 建场合（[`Cx`]）、交出句式、读回结果。
//!
//! 有几处不是“一条一条做”，而是发事件的地方把几条合成一次（再生、消耗回血、消耗爆裂；伤害
//! 修正和开关是常驻的）：那是游戏的合成规则，读法见 `Battle::gather`。

use super::Num;
use super::*;
use crate::data::condition::Qty;
use crate::data::verb::VERBS;

/// 一步在什么场合下做。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    /// 主动技能，对本方。
    Support,
    /// 主动技能，进攻。
    Attack,
    /// 反应技能。
    React,
    /// 反应表的一行。
    Row,
    /// 入场时（单位自己的句式、场合给一方全体的）：挂上开场的标签，不记日志。
    Enter,
    /// 自己命中时，挂到被打的人身上。
    OnHit,
    /// 自己被挂上标签时。
    Tagged,
    /// 自己的护盾破裂时，反给攻击者。
    ShieldBroken,
    /// 一方的规则改变：事件里的标签转成别的。
    Transmute,
    /// 这次行动把某个标签推到了几层。
    Resonance,
    /// 场合的句式听到标签被消耗（接地）。
    Consumed,
    /// 守城时入场的建筑，每打完一波对一名还站着的守军（主对象）做的（反应表守城行的 `do`）。
    Mend,
    /// 一个单位自己的规则（敌人的族、核心的独有规则）在回合开始、护盾破裂时对自己做的：
    /// 挂标签、清标签、结护盾。
    Rule,
    /// 自己身上的标签加过了上限时（持有者和主对象都是放不下的那个人）。
    Overflow,
}

/// 一次执行的场合，连同执行攒下的结果（发事件的地方读回去拼日志）。
pub(super) struct Cx<'a> {
    pub(super) mode: Mode,
    /// 句式的持有者、出手的人。
    pub(super) actor: usize,
    /// 主对象。
    pub(super) main: usize,
    /// 事件是谁引起的（反应技能的“攻击者”）。
    pub(super) by: Option<usize>,
    /// 句式从哪来（日志的来源）。
    pub(super) src: Option<&'a Source>,
    pub(super) cause: Option<u32>,
    pub(super) depth: u8,
    /// 事件的种类、说到的标签、数（护盾破裂的量、消耗的层数、推到的层数）。
    pub(super) kind: Option<EventKind>,
    pub(super) tag: Option<Tag>,
    pub(super) n: i32,
    // ---- 攒下的 ----
    /// 拼进这一行日志的几段话。
    pub(super) bits: Vec<String>,
    pub(super) extra: Vec<String>,
    pub(super) tags: Vec<Tag>,
    pub(super) applied: Vec<Tag>,
    pub(super) consumed: Vec<(Tag, i32)>,
    pub(super) dealt: i32,
    pub(super) formula: Option<String>,
    pub(super) guard: Option<usize>,
    /// 这一步伤到的人（主对象以外的也在里面），发事件的地方看他们倒没倒。
    pub(super) struck: Vec<usize>,
    /// 记不记日志（入场时挂的标签不记）。
    pub(super) log: bool,
}

impl<'a> Cx<'a> {
    pub(super) fn new(mode: Mode, actor: usize, main: usize) -> Self {
        Cx {
            mode,
            actor,
            main,
            by: None,
            src: None,
            cause: None,
            depth: 0,
            kind: None,
            tag: None,
            n: 0,
            bits: Vec::new(),
            extra: Vec::new(),
            tags: Vec::new(),
            applied: Vec::new(),
            consumed: Vec::new(),
            dealt: 0,
            formula: None,
            guard: None,
            struck: Vec::new(),
            log: true,
        }
    }

    pub(super) fn quiet(self, quiet: bool) -> Self {
        Cx {
            log: !quiet,
            ..self
        }
    }

    pub(super) fn from(self, src: &'a Source) -> Self {
        Cx {
            src: Some(src),
            ..self
        }
    }

    pub(super) fn at(self, cause: Option<u32>, depth: u8) -> Self {
        Cx {
            cause,
            depth,
            ..self
        }
    }

    pub(super) fn by(self, by: Option<usize>) -> Self {
        Cx { by, ..self }
    }

    pub(super) fn event(self, kind: EventKind, tag: Option<Tag>, n: i32) -> Self {
        Cx {
            kind: Some(kind),
            tag,
            n,
            ..self
        }
    }

    pub(super) fn src(&self) -> Source {
        self.src.cloned().unwrap_or_default()
    }
}

/// `add` 挂标签在各个场合能对谁（`to`）。表外的什么也不做（第 2 步把它收成读内容时的检查）。
const STACKS_TO: &[(Mode, &[Rel])] = &[
    (Mode::Support, &[Rel::Own, Rel::Main]),
    (Mode::Attack, &[Rel::Main, Rel::Own, Rel::AllFoes]),
    (Mode::React, &[Rel::Own, Rel::Attacker, Rel::Main]),
    (Mode::Row, &[Rel::Main, Rel::OtherFoes]),
    (Mode::Enter, &[Rel::Own, Rel::Main]),
    (Mode::Rule, &[Rel::Own, Rel::Main]),
    (Mode::OnHit, &[Rel::Main]),
];

/// `add` 别的量：反应点（被挂上标签时，给自己）。
const PP_TO: &[(Mode, &[Rel])] = &[(Mode::Tagged, &[Rel::Own, Rel::Main])];
/// 护盾：主动技能和反应给主对象；自己的规则、入场给自己（持有者就是主对象）。
const SHIELD_TO: &[(Mode, &[Rel])] = &[
    (Mode::Support, &[Rel::Main]),
    (Mode::React, &[Rel::Main]),
    (Mode::Rule, &[Rel::Own, Rel::Main]),
    (Mode::Enter, &[Rel::Own, Rel::Main]),
];
/// 血量：进攻时付血（自己）。
const HP_TO: &[(Mode, &[Rel])] = &[(Mode::Attack, &[Rel::Own])];
/// 防御：反应表削主对象的防。
const DEF_TO: &[(Mode, &[Rel])] = &[(Mode::Row, &[Rel::Main])];
/// 镇守度：一场一个数，不看对象（接地时）。
const WARDEN_TO: &[(Mode, &[Rel])] = &[(Mode::Consumed, &[Rel::Own, Rel::Main])];

/// `hurt`：反应表伤主对象或对方全体；护盾破裂时反伤攻击者。
const HURT_TO: &[(Mode, &[Rel])] = &[
    (Mode::Row, &[Rel::Main, Rel::AllFoes]),
    (Mode::ShieldBroken, &[Rel::Attacker]),
];
/// `heal`：主动技能和反应治自己或主对象；反应表治本方全体；守城修补治主对象（每打完一波，
/// 对每个还站着的守军各做一次，所以内容里写的“本方全体”也是一个一个治的）。
const HEAL_TO: &[(Mode, &[Rel])] = &[
    (Mode::Support, &[Rel::Own, Rel::Main]),
    (Mode::React, &[Rel::Own, Rel::Main]),
    (Mode::Row, &[Rel::AllAllies]),
    (Mode::Mend, &[Rel::Main, Rel::Own, Rel::AllAllies]),
];
/// `emit`：发在自己、攻击者或主对象身上。
const EMIT_TO: &[(Mode, &[Rel])] = &[
    (Mode::Attack, &[Rel::Own, Rel::Attacker, Rel::Main]),
    (Mode::React, &[Rel::Own, Rel::Attacker, Rel::Main]),
    (Mode::Row, &[Rel::Own, Rel::Attacker, Rel::Main]),
];

/// 一步在一个场合里做不做事。场合改变一步意思的地方都在这张表和上面几张 `…_TO` 里：表外的
/// 组合什么也不做（`tests` 里查内容不写这样的步）。
pub(super) fn acts(mode: Mode, o: &Then) -> bool {
    use Mode::*;
    match o {
        Then::Add { q, to, .. } => {
            let table = match q {
                Qty::Stacks => STACKS_TO,
                Qty::Pp => PP_TO,
                Qty::Shield => SHIELD_TO,
                Qty::Hp => HP_TO,
                Qty::Def => DEF_TO,
                Qty::Warden => WARDEN_TO,
                _ => return false,
            };
            mode.reaches(*to, table)
        }
        Then::Set { .. } => matches!(mode, Row | Mend | Rule),
        Then::Convert { .. } => mode == Transmute,
        Then::Hurt { to, .. } => mode.reaches(*to, HURT_TO),
        Then::Heal { to, .. } => mode.reaches(*to, HEAL_TO),
        Then::Emit { to, .. } => mode.reaches(*to, EMIT_TO),
        Then::Transfer { .. } => true,
        Then::Damage { .. } | Then::Spread { .. } | Then::Amplify { .. } => {
            matches!(mode, Attack) || (matches!(o, Then::Damage { .. }) && mode == React)
        }
        Then::Guard {} => mode == React,
        Then::ExtraAction {} => matches!(mode, Row | Resonance),
        Then::Interrupt {} | Then::Echo {} => mode == Row,
        Then::Modify(_) | Then::Switch(_) | Then::Leave { .. } | Then::Swap {} => false,
    }
}

impl Mode {
    /// 这个场合里，一步能不能对 `to` 做（按动词的表）。
    fn reaches(self, to: Rel, table: &[(Mode, &[Rel])]) -> bool {
        table.iter().any(|(m, tos)| *m == self && tos.contains(&to))
    }

    /// 这个场合里挂标签记在哪一行日志下面（起因、层级），自己的日志记不记。
    fn tag_at(self, cx: &Cx) -> (Option<u32>, u8, bool) {
        match self {
            Mode::Support | Mode::Attack | Mode::OnHit => (cx.cause, 1, true),
            Mode::React => (cx.cause, cx.depth + 1, true),
            Mode::Enter => (None, 0, false),
            _ => (cx.cause, cx.depth, false),
        }
    }
}

impl Battle<'_, '_> {
    /// 只对一个人的一步的对象（表里只放了单个对象的 `to`）。
    fn one(&self, cx: &Cx, to: Rel) -> usize {
        self.whom(cx, to)[0]
    }

    /// 一步的对象：按 `to` 从句式的持有者、主对象、事件的起因数，和场合无关。
    fn whom(&self, cx: &Cx, to: Rel) -> Vec<usize> {
        let (a, t) = (cx.actor, cx.main);
        match to {
            Rel::Main => vec![t],
            Rel::Own => vec![a],
            Rel::Attacker => cx.by.into_iter().collect(),
            Rel::AllFoes => self.living(self.units[a].side.other()).collect(),
            Rel::OtherFoes => self
                .living(self.units[t].side)
                .filter(|o| *o != t)
                .collect(),
            Rel::AllAllies => self.living(self.units[a].side).collect(),
        }
    }
}

type Run = for<'a, 'c> fn(&mut Battle<'a, '_>, &mut Cx<'c>, &Then);

/// 执行函数的表，下标和 `data::verb::VERBS` 一样（None：不在战斗里执行）。
const RUN: [Option<Run>; VERBS.len()] = [
    Some(add),
    Some(set),
    Some(convert),
    Some(hurt),
    Some(heal),
    Some(emit),
    Some(transfer),
    None, // modify：常驻，规则去读
    None, // switch：常驻，规则去读
    Some(damage),
    Some(guard),
    Some(extra_action),
    Some(spread),
    Some(amplify),
    None, // leave：指令里的离场，由调度做
    None, // swap：地图上（mech/timed.rs）
    Some(interrupt),
    Some(echo),
];

impl<'a, 'd> Battle<'a, 'd> {
    /// 按顺序做一串步。
    pub(super) fn perform(&mut self, cx: &mut Cx, steps: &[Then]) {
        if super::audit::on() {
            let mode = cx.mode;
            crate::rules::verb::perform(steps, &RUN, |run: Run, o| {
                super::audit::enter(self);
                run(self, cx, o);
                super::audit::leave(self, mode, o);
            });
        } else {
            crate::rules::verb::perform(steps, &RUN, |run: Run, o| run(self, cx, o));
        }
    }

    /// 发事件的地方要自己合成的那几处：听到的句式里某种步，连同来源（按听的顺序）。
    pub(super) fn gather<'s, F: Fn(&Then) -> Option<i32> + 's>(
        &'s self,
        ear: Ear,
        ev: &'s Ev<'s>,
        f: F,
    ) -> impl Iterator<Item = (&'s Source, i32)> + use<'s, 'a, 'd, F> {
        self.heard(ear, ev)
            .flat_map(move |(_, src, s)| s.then.iter().map(move |o| (src, o)))
            .filter_map(move |(src, o)| f(o).map(|v| (src, v)))
    }
}

fn name_or_self(b: &Battle, w: usize, me: usize) -> String {
    if w == me {
        t!("battle.self")
    } else {
        b.units[w].said()
    }
}

/// 按比例算的量：`of` 的万分比 `bp`，算 `k` 次（先乘后除，只取一次整）。
fn share(b: &Battle, cx: &Cx, of: Of, bp: i32, to: usize, k: i64) -> i64 {
    let base = match of {
        Of::MaxHp => b.units[to].n[Num::MaxHp] as i64,
        Of::Def => b.units[to].n[Num::Def] as i64,
        Of::Atk => b.units[cx.actor].n[Num::Atk] as i64,
        Of::Event => cx.n as i64,
    };
    base * bp as i64 * k / 10_000
}

/// `per` 算几次。
fn times(b: &Battle, cx: &Cx, per: Per) -> i64 {
    match per {
        Per::Once => 1,
        Per::ConsumedStack => cx.n as i64,
        Per::OwnStack(tag) => b.units[cx.actor].tags[tag.idx()] as i64,
    }
}

// ---- 通用动词 ----------------------------------------------------------------

fn add(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Add {
        q,
        tag,
        n,
        bp,
        of,
        per,
        to,
    } = o
    else {
        return;
    };
    match q {
        Qty::Stacks => add_stacks(b, cx, tag.expect("checked on load"), *n, *to),
        Qty::Pp if cx.mode.reaches(*to, PP_TO) => {
            let u = b.one(cx, *to);
            b.units[u].pp.gain(*n);
            if cx.log && b.rec() {
                let src = cx.src();
                let text = t!(
                    "battle.log.marked_pp",
                    name = b.units[u].said(),
                    src = src.name(),
                    n = n
                );
                b.push(
                    LogKind::Tag,
                    cx.cause,
                    cx.depth,
                    Some(u),
                    None,
                    Some(&src.label()),
                    1,
                    text,
                    None,
                    cx.tag.into_iter().collect(),
                );
            }
        }
        Qty::Shield
            if matches!(cx.mode, Mode::Support | Mode::React)
                && cx.mode.reaches(*to, SHIELD_TO) =>
        {
            let (a, t) = (cx.actor, b.one(cx, *to));
            let amt = share(b, cx, of.expect("checked on load"), *bp, t, 1) as i32;
            let s = b.give_shield(a, t, amt);
            if cx.mode == Mode::Support {
                cx.bits.push(t!("battle.support.shield", n = s));
                cx.tags.extend(shield_tag());
            } else {
                cx.bits
                    .push(t!("battle.react.shield", name = b.units[t].said(), n = s));
            }
        }
        // 自己的规则结的护盾。
        Qty::Shield if cx.mode == Mode::Rule && cx.mode.reaches(*to, SHIELD_TO) => {
            let t = b.one(cx, *to);
            let amt = share(b, cx, of.expect("checked on load"), *bp, t, 1) as i32;
            let s = b.give_shield(cx.actor, t, amt);
            if s > 0 {
                cx.bits.push(t!("battle.rule.shield", n = s));
            }
        }
        // 入场时带的护盾（像开场的标签一样不记日志）。
        Qty::Shield if cx.mode == Mode::Enter && cx.mode.reaches(*to, SHIELD_TO) => {
            let t = b.one(cx, *to);
            let amt = share(b, cx, of.expect("checked on load"), *bp, t, 1) as i32;
            b.give_shield(cx.actor, t, amt);
        }
        // Paying with blood: straight off the HP, past any shield, never below 1.
        Qty::Hp if cx.mode.reaches(*to, HP_TO) => {
            let a = b.one(cx, *to);
            let k = (b.units[a].n[Num::MaxHp] as i64 * bp.abs() as i64 / 10_000).max(1) as i32;
            let k = if *bp < 0 || *n < 0 { -k } else { k };
            b.units[a].n[Num::Hp] =
                (b.units[a].n[Num::Hp] + k).clamp(1, b.units[a].n[Num::MaxHp].max(1));
            if k < 0 {
                cx.extra.push(t!("battle.extra.self_damage", n = -k));
            }
        }
        // 削防: the defence drops for the rest of the fight, never below zero.
        Qty::Def if cx.mode.reaches(*to, DEF_TO) => {
            let t = b.one(cx, *to);
            let before = b.units[t].n[Num::Def];
            let k = share(
                b,
                cx,
                of.expect("checked on load"),
                *bp,
                t,
                times(b, cx, *per),
            ) as i32;
            b.units[t].n[Num::Def] = (before + k).max(0);
            cx.bits.push(t!(
                "battle.tag_reaction.def",
                name = b.units[t].said(),
                n = b.units[t].n[Num::Def] - before
            ));
        }
        // Wardenship under a defence: so much per stack the event counts.
        Qty::Warden if cx.mode.reaches(*to, WARDEN_TO) => {
            let gain = (*n as i64 * times(b, cx, *per)) as i32;
            if gain <= 0 {
                return;
            }
            b.warden_gain += gain;
            let tag = cx.tag.expect("a consumption names its tag");
            let text = t!(
                "battle.log.grounding",
                n = cx.n,
                tag = tag.said(),
                gain = gain
            );
            let src = cx.src();
            b.push(
                LogKind::Facility,
                cx.cause,
                cx.depth,
                None,
                None,
                Some(&src.label()),
                gain,
                text,
                None,
                vec![tag],
            );
        }
        _ => {}
    }
}

fn add_stacks(b: &mut Battle, cx: &mut Cx, tag: Tag, n: i32, to: Rel) {
    if !cx.mode.reaches(to, STACKS_TO) {
        return;
    }
    let (t, (cause, depth, log)) = (cx.main, cx.mode.tag_at(cx));
    let mut total = 0;
    for w in b.whom(cx, to) {
        let k = b.add_tag(w, tag, n, cause, depth, log);
        total += k;
        if k <= 0 {
            continue;
        }
        match cx.mode {
            Mode::Support => {
                cx.bits
                    .push(t!("battle.support.apply", n = k, tag = tag.said()));
                cx.tags.push(tag);
            }
            Mode::Attack | Mode::OnHit if w == t && to != Rel::Own => cx.applied.push(tag),
            Mode::React => {
                cx.bits.push(t!(
                    "battle.react.apply",
                    name = name_or_self(b, w, cx.actor),
                    n = k,
                    tag = tag.said()
                ));
                if b.units[w].side != b.units[cx.actor].side {
                    cx.applied.push(tag);
                }
            }
            Mode::Row if to == Rel::Main => {
                cx.applied.push(tag);
                cx.bits
                    .push(t!("battle.tag_reaction.apply", n = k, tag = tag.said()));
            }
            Mode::Rule => {
                cx.applied.push(tag);
                cx.bits
                    .push(t!("battle.rule.apply", n = k, tag = tag.said()));
            }
            _ => {}
        }
    }
    match (cx.mode, to) {
        (Mode::Attack, Rel::AllFoes) => {
            cx.extra
                .push(t!("battle.extra.all_enemies", n = n, tag = tag.said()))
        }
        (Mode::Row, Rel::OtherFoes) if total > 0 => cx.bits.push(t!(
            "battle.tag_reaction.spread",
            tag = tag.said(),
            n = total
        )),
        _ => {}
    }
}

fn set(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Set {
        q, tags, n, bp, of, ..
    } = o
    else {
        return;
    };
    if !acts(cx.mode, o) {
        return;
    }
    let t = cx.main;
    // 补满护盾：设成这么多，多了也压回去。
    if *q == Qty::Shield {
        let want = share(b, cx, of.expect("checked on load"), *bp, t, 1) as i32;
        if !b.units[t].alive || want <= 0 {
            return;
        }
        let before = b.units[t].n[Num::Shield];
        b.units[t].n[Num::Shield] = 0;
        let s = b.give_shield(cx.actor, t, want);
        if cx.mode == Mode::Rule && s != before {
            cx.bits.push(t!("battle.rule.shield_set", n = s));
        }
        return;
    }
    for tag in tags.iter().flat_map(|t| t.held_in()) {
        let tag = &tag;
        let k = b.units[t].tags[tag.idx()];
        if k > *n {
            b.units[t].tags[tag.idx()] = *n;
            cx.consumed.push((*tag, k - n));
            cx.n += k - n;
            if cx.mode == Mode::Rule {
                cx.bits
                    .push(t!("battle.rule.clear", n = k - n, tag = tag.said()));
            }
        }
    }
}

fn convert(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Convert { to, n } = o else {
        return;
    };
    if !acts(cx.mode, o) {
        return;
    }
    let target = cx.main;
    let cause = cx.cause.expect("a rule change follows something");
    let landed = b.add_tag(target, *to, *n, Some(cause), cx.depth, false);
    if landed <= 0 {
        return;
    }
    cx.applied.push(*to);
    if b.rec() {
        let from = cx.tag.expect("a rule change names the tag it turns");
        let src = cx.src();
        let verb = t!(match cx.kind {
            Some(EventKind::TagConsumed) => "battle.transmute.consumed",
            Some(EventKind::TagLanded) => "battle.transmute.applied",
            _ => "battle.transmute.tick",
        });
        let text = t!(
            "battle.log.transmute",
            src = src.name(),
            name = b.units[target].said(),
            from = from.said(),
            verb = verb,
            n = landed,
            to = to.said()
        );
        b.push(
            LogKind::Tag,
            Some(cause),
            cx.depth,
            None,
            Some(target),
            Some(&src.label()),
            landed,
            text,
            None,
            vec![from, *to],
        );
    }
}

fn hurt(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Hurt { bp, of, per, to } = o else {
        return;
    };
    if !acts(cx.mode, o) {
        return;
    }
    match cx.mode {
        Mode::Row if *to == Rel::Main => {
            let t = b.one(cx, *to);
            let dmg = share(b, cx, *of, *bp, t, times(b, cx, *per)).max(1) as i32;
            let hp = b.take_damage(t, dmg, Some(cx.actor));
            cx.bits.push(t!("battle.tag_reaction.burst", hp = hp));
        }
        // 群伤: everyone standing on the other side takes the share of their own max HP.
        Mode::Row if *to == Rel::AllFoes => {
            let k = times(b, cx, *per);
            let foes = b.whom(cx, *to);
            let mut hp = 0;
            for &u in &foes {
                let dmg = share(b, cx, *of, *bp, u, k).max(1) as i32;
                hp += b.take_damage(u, dmg, Some(cx.actor));
                cx.struck.push(u);
            }
            cx.bits
                .push(t!("battle.tag_reaction.burst_all", n = foes.len(), hp = hp));
        }
        // Striking back at whoever broke the shield: straight off the HP, past any shield.
        Mode::ShieldBroken => {
            let (d, Some(&a)) = (cx.main, b.whom(cx, *to).first()) else {
                return;
            };
            let back = share(b, cx, *of, *bp, a, times(b, cx, *per)).max(1) as i32;
            if !b.units[a].alive {
                return;
            }
            b.units[a].n[Num::Hp] -= back;
            b.units[a].taken += back;
            b.units[d].dealt += back;
            let src = cx.src();
            let text = t!(
                "battle.log.shield_burst",
                name = b.units[d].said(),
                src = src.name(),
                n = back,
                target = b.units[a].said()
            );
            let id = b.push(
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
            b.check_death(a, id, 2);
        }
        _ => {}
    }
}

fn heal(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Heal {
        bp,
        of,
        scale,
        per,
        to,
    } = o
    else {
        return;
    };
    if !acts(cx.mode, o) {
        return;
    }
    // A building that entered a defence mends one defender at a time, between waves (whatever
    // `to` says: the defenders are gone through one by one).
    if cx.mode == Mode::Mend {
        let t = cx.main;
        let amt = share(b, cx, *of, *bp, t, times(b, cx, *per)) as i32;
        let hp = b.heal(t, t, amt);
        cx.dealt += hp;
        return;
    }
    // A row of the reaction table heals everyone standing on the side that set it off.
    if cx.mode == Mode::Row {
        let k = times(b, cx, *per);
        let allies = b.whom(cx, *to);
        let mut hp = 0;
        for u in allies {
            let amt = share(b, cx, *of, *bp, u, k) as i32;
            hp += b.heal(cx.actor, u, amt);
        }
        cx.bits.push(t!("battle.tag_reaction.heal_all", hp = hp));
        return;
    }
    let (a, w) = (cx.actor, b.one(cx, *to));
    let mut amt = share(b, cx, *of, *bp, w, times(b, cx, *per));
    if *of == Of::Atk {
        let st = scale
            .map(|s| b.units[a].stats[s.idx()])
            .unwrap_or(b.rules.plain_stat);
        amt = amt * b.rules.stat_bp(st) / 10_000;
    }
    let h = b.heal(a, w, amt as i32);
    if cx.mode == Mode::Support {
        cx.bits.push(t!("battle.support.heal", hp = h));
    } else {
        cx.bits
            .push(t!("battle.react.heal", name = b.units[w].said(), hp = h));
    }
}

/// 发一个事件给反应技能听：发生在 `to` 身上，由出手的人引起；那一方是谁听要看事件（被瞄准、
/// 残血是挨的那一方，别的是出手的那一方，和战斗里本来发它们的地方一样）。
fn emit(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Emit { event, to } = o else {
        return;
    };
    if !acts(cx.mode, o) {
        return;
    }
    let a = cx.actor;
    let Some(&on) = b.whom(cx, *to).first() else {
        return;
    };
    if !b.units[on].alive {
        return;
    }
    let e = match event {
        EventKind::AllyTargeted => Event::new(EventKind::AllyTargeted),
        EventKind::AllyHit => Event::new(EventKind::AllyHit),
        EventKind::AllyLowHp => Event::new(EventKind::AllyLowHp),
        EventKind::TagLanded => Event::new(EventKind::TagLanded),
        EventKind::TagConsumed => Event::new(EventKind::TagConsumed),
        _ => return,
    };
    let side = match event {
        EventKind::AllyTargeted | EventKind::AllyLowHp => b.units[on].side,
        _ => b.units[a].side,
    };
    let cause = cx.cause.unwrap_or(0);
    b.react(e.on(on).by(a), side, cause, cx.depth + 1);
}

/// 把主对象身上的标签层数转给别人（`Then::Transfer`）。被转到的人只是被挂上标签：
/// 不起反应表，它自己的日志不记；它放不下的，`spill` 时再发它自己的“加过了上限”。
fn transfer(b: &mut Battle, cx: &mut Cx, o: &Then) {
    use crate::data::verb::{Amount, TransferMode};
    let Then::Transfer {
        mode,
        amount,
        tag,
        to,
        skip_full,
        spill,
    } = o
    else {
        return;
    };
    let t = cx.main;
    let Some(tag) = tag.or(cx.tag) else {
        return;
    };
    let have = b.units[t].tags[tag.idx()];
    let n = match amount {
        Amount::Excess => cx.n,
        Amount::All => have,
        Amount::Fixed(k) => (*k).min(have),
    };
    if n <= 0 {
        return;
    }
    let to = b
        .toward(t, to)
        .into_iter()
        .filter(|x| !skip_full || b.units[*x].tags[tag.idx()] < tag.max())
        .min_by(|x, y| {
            b.units[*x].tags[tag.idx()]
                .cmp(&b.units[*y].tags[tag.idx()])
                .then_with(|| b.default_cmp(*x, *y))
        });
    let Some(to) = to else {
        return;
    };
    if *mode == TransferMode::Move && *amount != Amount::Excess {
        b.units[t].tags[tag.idx()] -= n;
    }
    let dropping = b.no_spill;
    b.no_spill = !spill;
    let k = b.add_tag(to, tag, n, cx.cause, cx.depth + 1, false);
    b.no_spill = dropping;
    if k > 0 && cx.log && b.rec() {
        let src = cx.src();
        let key = match (amount, mode) {
            (Amount::Excess, _) => "battle.log.overflow",
            (_, TransferMode::Move) => "battle.log.transfer_move",
            (_, TransferMode::Copy) => "battle.log.transfer_copy",
        };
        let text = t!(
            key,
            src = src.name(),
            name = b.units[t].said(),
            n = k,
            tag = tag.said(),
            target = b.units[to].said()
        );
        b.push(
            LogKind::Tag,
            cx.cause,
            cx.depth + 1,
            None,
            Some(to),
            Some(&src.label()),
            k,
            text,
            None,
            vec![tag],
        );
    }
}

// ---- 游戏层登记的动词 ----------------------------------------------------------

fn damage(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Damage {
        power,
        scale,
        consume,
        bonus,
    } = o
    else {
        return;
    };
    let (a, t) = (cx.actor, cx.main);
    match cx.mode {
        Mode::Attack => {
            if !b.units[t].alive {
                return;
            }
            let r = b.hit(a, t, *power, *scale, consume.as_ref(), bonus.as_ref());
            cx.dealt += r.dealt;
            cx.consumed.extend(r.consumed);
            cx.formula = r.formula;
        }
        Mode::React => {
            if b.units[t].alive && b.units[t].side != b.units[a].side {
                let r = b.hit(a, t, *power, *scale, consume.as_ref(), bonus.as_ref());
                let _ = r.killed;
                cx.dealt += r.dealt;
                cx.consumed.extend(r.consumed);
                cx.formula = r.formula;
                cx.bits.insert(
                    0,
                    t!(
                        "battle.react.damage",
                        name = b.units[t].said(),
                        dmg = r.dealt
                    ),
                );
            }
        }
        _ => {}
    }
}

fn guard(b: &mut Battle, cx: &mut Cx, o: &Then) {
    if acts(cx.mode, o) {
        cx.guard = Some(cx.actor);
        cx.bits
            .push(t!("battle.react.guard", name = b.units[cx.main].said()));
    }
}

fn extra_action(b: &mut Battle, cx: &mut Cx, _: &Then) {
    let a = cx.actor;
    if !b.units[a].alive {
        return;
    }
    match cx.mode {
        // A row's own cost says how often (`per_round`); it still spends the round's resonance.
        Mode::Row => {
            b.units[a].resonance_used = true;
            b.units[a].ap.gain(1);
            cx.bits.push(t!(
                "battle.tag_reaction.extra_action",
                name = b.units[a].said()
            ));
        }
        Mode::Resonance if !b.units[a].resonance_used => {
            let tg = cx.tag.expect("the tag that reached the threshold");
            b.units[a].resonance_used = true;
            b.units[a].ap.gain(1);
            let src = cx.src();
            let text = t!(
                "battle.log.resonance",
                name = b.units[a].said(),
                src = src.name(),
                target = b.units[cx.main].said(),
                tag = tg.said(),
                n = cx.n
            );
            b.push(
                LogKind::Extra,
                cx.cause,
                1,
                Some(a),
                Some(cx.main),
                Some(&src.label()),
                1,
                text,
                None,
                vec![tg],
            );
        }
        _ => {}
    }
}

/// 打断: the main target skips its next action.
fn interrupt(b: &mut Battle, cx: &mut Cx, o: &Then) {
    if !acts(cx.mode, o) {
        return;
    }
    let t = cx.main;
    if b.units[t].alive {
        b.units[t].skip += 1;
        cx.bits.push(t!(
            "battle.tag_reaction.interrupt",
            name = b.units[t].said()
        ));
    }
}

/// 再打一次: the reaction whose card this row read goes off again — its steps once more, using
/// up nothing (the stacks it used up the first time count again, `cx.n`).
fn echo(b: &mut Battle, cx: &mut Cx, o: &Then) {
    if !acts(cx.mode, o) {
        return;
    }
    let Some(rule) = cx
        .tag
        .filter(|t| t.is_card())
        .and_then(|t| b.book.reaction(t.id()))
        .and_then(|r| r.in_battle())
    else {
        return;
    };
    let steps: Vec<Then> = rule
        .then
        .iter()
        .filter(|o| !matches!(o, Then::Set { .. } | Then::Echo {}))
        .cloned()
        .collect();
    b.perform(cx, &steps);
}

fn spread(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Spread { tag } = o else {
        return;
    };
    if !acts(cx.mode, o) {
        return;
    }
    let t = cx.main;
    if b.units[t].tags[tag.idx()] > 0 {
        let others: Vec<usize> = b.living(b.units[t].side).filter(|o| *o != t).collect();
        let mut n = 0;
        for o in others {
            n += b.add_tag(o, *tag, 1, cx.cause, 1, true);
        }
        if n > 0 {
            cx.extra
                .push(t!("battle.extra.spread", tag = tag.said(), n = n));
        }
    }
}

fn amplify(b: &mut Battle, cx: &mut Cx, o: &Then) {
    let Then::Amplify { n } = o else {
        return;
    };
    if !acts(cx.mode, o) {
        return;
    }
    let t = cx.main;
    if b.units[t].alive {
        for tag in Tag::stacking() {
            if b.units[t].tags[tag.idx()] > 0 && b.add_tag(t, tag, *n, cx.cause, 1, true) > 0 {
                cx.applied.push(tag);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[allow(unused_imports)]
    use crate::mech::unit::{class_unit, enemy_spec};

    /// 每个会在战斗里执行的动词都有执行函数；常驻的、离场、交换不在这里。
    #[test]
    fn every_verb_that_runs_in_a_battle_has_a_function() {
        let bad = crate::rules::verb::mismatches::<Then, Run>(&RUN, &["leave", "swap"]);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(RUN.len(), VERBS.len());
    }

    /// A class as a plain unit with only `skills`, no orders and two PP.
    fn ally(class: &str, key: &str, skills: &[&str]) -> UnitSpec {
        UnitSpec {
            pp: 2,
            skills: skills.iter().map(|s| s.to_string()).collect(),
            orders: vec![],
            ..crate::mech::unit::class_unit(class, key)
        }
    }

    /// `emit` 发的事件和战斗本来发的一样有人回应：同伴挨打（`ally_hit`）时追击的人出手。
    #[test]
    fn an_emitted_event_is_answered_like_one_the_battle_raises() {
        let shock = Tag::named("shock").unwrap();
        let input = BattleInput {
            kind: crate::mech::battle::report::BattleKind::Route,
            allies: vec![
                ally("vanguard", "op:1", &[]),
                ally("marksman", "op:2", &["pursuit_shot"]),
            ],
            waves: vec![vec![enemy_spec("grey_hound", 1, 10_000)]],
            ally_tags: vec![],
            enemy_tags: vec![(shock, 1)],
            scene: vec![],
            setting: Default::default(),
            record: true,
        };
        let mut b = Battle::of(&input);
        b.spawn(&input.allies[0], Side::Ally);
        b.spawn(&input.allies[1], Side::Ally);
        b.spawn(&input.waves[0][0], Side::Enemy);
        assert_eq!(b.units[1].reactions, 0);
        let step = Then::Emit {
            event: EventKind::AllyHit,
            to: Rel::Main,
        };
        let mut cx = Cx::new(Mode::Attack, 0, 2).at(Some(0), 1);
        b.perform(&mut cx, std::slice::from_ref(&step));
        assert_eq!(b.units[1].reactions, 1, "the marksman follows up");
        assert!(b.log.iter().any(|e| e.kind == LogKind::Reaction));
    }

    /// 场合的表（`acts`）和内容对得上（#215 第 2 步）：战斗里每条句式的每一步，在它会被执行的
    /// 场合里至少有一个做事。写了却什么也不做的步，读内容时就该报出来，而不是在战斗里悄悄跳过。
    /// 几种由别处攒在一起算的步（再生、消耗时治疗和爆发）不经过这里，单独认。
    #[test]
    fn every_battle_step_acts_where_it_runs() {
        use crate::data::footprint::battle_sentences;
        use crate::data::sentence::When as W;
        let gathered = |w: W, o: &Then| match (w, o) {
            (
                W::RoundStart,
                Then::Heal {
                    of: Of::MaxHp,
                    scale: None,
                    per: Per::Once,
                    to: Rel::Own,
                    ..
                },
            ) => true,
            (
                W::TagConsumed,
                Then::Heal {
                    of: Of::MaxHp,
                    scale: None,
                    per: Per::ConsumedStack,
                    to: Rel::Own,
                    ..
                }
                | Then::Hurt {
                    of: Of::MaxHp,
                    per: Per::ConsumedStack,
                    to: Rel::Main,
                    ..
                },
            ) => true,
            _ => false,
        };
        let mut bad = Vec::new();
        for (src, s) in battle_sentences() {
            let modes: &[Mode] = if src.starts_with("skill ") {
                match s.when {
                    W::Ordered => &[Mode::Support, Mode::Attack],
                    _ => &[Mode::React],
                }
            } else if src.starts_with("reaction ") {
                &[Mode::Row]
            } else {
                match s.when {
                    W::Always => continue,
                    W::Enter => &[Mode::Enter],
                    W::OwnHit => &[Mode::OnHit],
                    W::Tagged => &[Mode::Tagged],
                    W::TagOverflow => &[Mode::Overflow],
                    W::RoundStart => &[Mode::Rule],
                    W::ShieldBroken => &[Mode::Rule, Mode::ShieldBroken],
                    W::TagConsumed => &[Mode::Consumed, Mode::Transmute],
                    W::TagLanded => &[Mode::Transmute, Mode::Resonance],
                    W::TagTick => &[Mode::Transmute],
                    _ => &[],
                }
            };
            for o in &s.then {
                if !o.spec().runs || gathered(s.when, o) {
                    continue;
                }
                if !modes.iter().any(|m| acts(*m, o)) {
                    bad.push(format!("{src} [{:?}] {:?}", s.when, o));
                }
            }
        }
        assert!(
            bad.is_empty(),
            "steps that do nothing where they run:\n{}",
            bad.join("\n")
        );
    }

    /// 内容里少见的两个动词也开着足迹核对跑一遍（#215）：`emit` 引出的回应各算各的；`echo`
    /// 把每一条战斗里的反应再打一次，写的量都在它登记的足迹里。
    #[test]
    fn emit_and_echo_stay_inside_their_footprints() {
        let input = BattleInput {
            kind: crate::mech::battle::report::BattleKind::Route,
            allies: vec![
                ally("vanguard", "op:1", &[]),
                ally("marksman", "op:2", &["pursuit_shot"]),
            ],
            waves: vec![vec![
                enemy_spec("grey_hound", 1, 10_000),
                enemy_spec("grey_hound", 1, 10_000),
            ]],
            ally_tags: vec![],
            enemy_tags: vec![],
            scene: vec![],
            setting: Default::default(),
            record: true,
        };
        let ((), audit) = super::super::audit::audit_footprints(|| {
            let mut b = Battle::of(&input);
            b.spawn(&input.allies[0], Side::Ally);
            b.spawn(&input.allies[1], Side::Ally);
            b.spawn(&input.waves[0][0], Side::Enemy);
            b.spawn(&input.waves[0][1], Side::Enemy);
            let step = Then::Emit {
                event: EventKind::AllyHit,
                to: Rel::Main,
            };
            let mut cx = Cx::new(Mode::Attack, 0, 2).at(Some(0), 1);
            b.perform(&mut cx, std::slice::from_ref(&step));
            for r in &content().reactions {
                let Some(card) = Tag::named(&r.id).filter(|t| t.is_card()) else {
                    continue;
                };
                if r.in_battle().is_none() {
                    continue;
                }
                let mut cx = Cx::new(Mode::Row, 0, 2).at(Some(0), 1).event(
                    EventKind::TagLanded,
                    Some(card),
                    1,
                );
                b.perform(&mut cx, &[Then::Echo {}]);
            }
        });
        assert!(audit.misses.is_empty(), "{:?}", audit.misses);
        let ran = |v: &str| audit.seen.iter().any(|s| s.0 == v && s.1 > 0);
        assert!(ran("emit") && ran("echo"), "{:?}", audit.seen);
    }

    /// 句式能读站位：自己在哪一排、哪一列，同一列的人、挨着站的人（第 2c 步）。
    #[test]
    fn a_sentence_reads_where_units_stand() {
        use crate::data::condition::Condition;
        use crate::data::sentence::Check;
        let at = |key: &str, row: Row, column: u16| UnitSpec {
            row,
            column: Some(column),
            ..ally("vanguard", key, &[])
        };
        // A front 0, B back 0 (behind A), C front 1 (beside A), D back 2.
        let input = BattleInput {
            kind: crate::mech::battle::report::BattleKind::Route,
            allies: vec![
                at("op:1", Row::Front, 0),
                at("op:2", Row::Back, 0),
                at("op:3", Row::Front, 1),
                at("op:4", Row::Back, 2),
            ],
            waves: vec![vec![enemy_spec("grey_hound", 1, 10_000)]],
            ally_tags: vec![],
            enemy_tags: vec![],
            scene: vec![],
            setting: Default::default(),
            record: false,
        };
        let mut b = Battle::of(&input);
        for u in &input.allies {
            b.spawn(u, Side::Ally);
        }
        b.spawn(&input.waves[0][0], Side::Enemy);
        let (a, bk, c, d) = (0, 1, 2, 3);
        b.units[bk].n[Num::Hp] = 1;
        let shock = Tag::named("shock").unwrap();
        b.add_tag(c, shock, 1, None, 0, false);
        let ev = Ev::of(Event::new(EventKind::AllyHit).on(c));
        let holds = |own: usize, json: &str| {
            let cond: Condition = serde_json::from_str(json).unwrap();
            b.holds(own, &ev, &Check::General(cond))
        };
        let front = r#"{"read":"row","of":"self","at_most":0}"#;
        assert!(holds(a, front) && !holds(bk, front));
        let past_first = r#"{"read":"column","of":"self","at_least":1}"#;
        assert!(!holds(a, past_first) && holds(c, past_first) && holds(d, past_first));
        // The event's target (C) stands in the second column.
        assert!(holds(a, r#"{"read":"column","of":"target","at_least":1}"#));
        let hurt_in_column = r#"{"read":"hp_pct","of":"same_column","below":50}"#;
        assert!(holds(a, hurt_in_column), "B stands behind A");
        assert!(!holds(bk, hurt_in_column), "oneself does not count");
        assert!(!holds(c, hurt_in_column), "nobody hurt in C's column");
        let shocked_next = r#"{"read":"stacks","of":"adjacent","tag":"shock","at_least":1}"#;
        assert!(holds(a, shocked_next), "C stands beside A");
        assert!(
            !holds(bk, shocked_next) && !holds(d, shocked_next),
            "corners do not touch"
        );
    }

    /// 溢出写成句式（第 3a、3e 步）：身上放不下的层数，由它自己听“加过了上限”的那条句式（溢出
    /// 条令给每个敌人的）转给同一方这个标签最少、还没满的人。
    mod overflow {
        use super::*;
        use crate::mech::battle::report::Source;

        const SPILL: &str = r#"{"when": "tag_overflow", "who": "event", "do": [{"verb": "transfer", "mode": "move", "amount": "excess", "to": {"peers": "all"}, "skip_full": true, "spill": true}]}"#;

        /// One ally against `n` hounds, each holding the sentence (as 溢出 hands it to every
        /// foe); `own` goes on the first hound before it.
        fn input(n: usize, own: Vec<(Source, Sentence)>) -> BattleInput {
            let rule: Sentence = serde_json::from_str(SPILL).unwrap();
            let holder = ally("vanguard", "op:1", &[]);
            let mut foes: Vec<UnitSpec> = (0..n)
                .map(|_| enemy_spec("grey_hound", 1, 10_000))
                .collect();
            foes[0].effects.extend(own);
            for f in &mut foes {
                f.effects.push((Source::doctrine("spill"), rule.clone()));
            }
            BattleInput {
                kind: crate::mech::battle::report::BattleKind::Route,
                allies: vec![holder],
                waves: vec![foes],
                ally_tags: vec![],
                enemy_tags: vec![],
                scene: vec![],
                setting: Default::default(),
                record: true,
            }
        }

        fn spawned<'a>(input: &'a BattleInput) -> Battle<'a, 'a> {
            let mut b = Battle::of(input);
            b.spawn(&input.allies[0], Side::Ally);
            for f in &input.waves[0] {
                b.spawn(f, Side::Enemy);
            }
            b
        }

        fn shock() -> Tag {
            Tag::named("shock").unwrap()
        }

        fn spills(b: &Battle) -> usize {
            b.log
                .iter()
                .filter(|e| e.kind == LogKind::Tag && e.source.as_deref() == Some("doctrine:spill"))
                .count()
        }

        #[test]
        fn a_full_target_still_spills_onto_the_fewest() {
            let input = input(3, vec![]);
            let mut b = spawned(&input);
            let (t, max) = (shock(), shock().max());
            b.units[1].tags[t.idx()] = max;
            b.units[2].tags[t.idx()] = 1;
            assert_eq!(
                b.add_tag(1, t, 2, None, 0, true),
                0,
                "nothing more fits on it"
            );
            assert_eq!(b.units[1].tags[t.idx()], max);
            assert_eq!(b.units[2].tags[t.idx()], 1, "not the one with more");
            assert_eq!(b.units[3].tags[t.idx()], 2, "the fewest takes what spilt");
            assert_eq!(spills(&b), 1);
        }

        #[test]
        fn what_the_second_cannot_hold_spills_on_quietly() {
            let input = input(4, vec![]);
            let mut b = spawned(&input);
            let (t, max) = (shock(), shock().max());
            b.units[1].tags[t.idx()] = max;
            b.units[2].tags[t.idx()] = max - 1;
            b.units[3].tags[t.idx()] = max - 1;
            b.units[4].tags[t.idx()] = max;
            b.add_tag(1, t, 3, None, 0, true);
            assert_eq!(b.units[2].tags[t.idx()], max, "the first it spilt onto");
            assert_eq!(b.units[3].tags[t.idx()], max, "spilt on from there");
            assert_eq!(spills(&b), 1, "only the outer spill is written");
        }

        #[test]
        fn an_unlogged_spill_moves_stacks_but_writes_nothing() {
            let input = input(2, vec![]);
            let mut b = spawned(&input);
            let t = shock();
            b.units[1].tags[t.idx()] = t.max();
            b.add_tag(1, t, 1, None, 0, false);
            assert_eq!(b.units[2].tags[t.idx()], 1);
            assert_eq!(spills(&b), 0);
        }

        #[test]
        fn an_absorber_stores_before_anything_spills() {
            let t = shock();
            let absorb = Sentence::rule(crate::data::sentence::Switch::Absorb { tag: t });
            let input = input(2, vec![(Source::enemy("absorber"), absorb)]);
            let mut b = spawned(&input);
            b.units[1].tags[t.idx()] = t.max();
            assert_eq!(b.add_tag(1, t, 2, None, 0, true), 0);
            assert!(b.units[1].charge[t.idx()] > 0, "stored for its next attack");
            assert_eq!(b.units[2].tags[t.idx()], 0, "nothing spilt");
            assert_eq!(spills(&b), 0);
        }
    }
}
