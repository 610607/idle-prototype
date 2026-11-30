//! 效果句式（docs/design-v2-refactor.md“效果句式”）。
//!
//! 学说、词条、装备、技能、反应、战术规则，以及设施和政策里和守城有关的部分，都写成同一种
//! 句式：时机、条件、对象、结果、代价。每一段是一张封闭的清单。内容文件里直接这样写
//! （`skills.json`、`traits.json`、`doctrines.json`、`reactions.json`、`facilities.json` 的
//! `defence` 和 `fixture`、`world.json` 的装备和政策），战斗（`mech/battle.rs` 调度、
//! `mech/effects.rs` 执行）读的就是它。
//!
//! 战术规则有两种写法：玩家编辑、职业默认用的两条件写法（`Gambit`），和存下来、战斗里用的
//! 指令（[`Order`]）；这里负责互相翻译。

use super::condition::{Cmp, Condition, EventFilter, Qty, Reading, Scope, Whom};
use super::{Act, Cond, Gambit, Gauge, Stat, Tag, TagBonus, Target};
use serde::{Deserialize, Serialize};

/// 一条效果：`when` 的时候，如果 `conds` 都成立，对 `who` 依次做 `then`，付 `cost`。
///
/// 内容里条件写成通用的条件式（`"if"`，`data::condition`）；读入时翻译一次成 `conds`：认得出
/// 的写法翻成战斗里的快速路径（[`Check`] 的专用变体），其余的整个留成 [`Check::General`]。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sentence {
    pub when: When,
    #[serde(
        rename = "if",
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "compiled"
    )]
    pub conds: Vec<Check>,
    pub who: Who,
    pub then: Vec<Outcome>,
    #[serde(default, skip_serializing_if = "Cost::is_free")]
    pub cost: Cost,
}

/// 时机。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// 常驻：属性加成、伤害修正、规则开关、地图标记。
    Always,
    /// 入场时。
    Enter,
    /// 回合开始。
    RoundStart,
    /// 被指令选中（主动技能）。
    Ordered,
    /// 己方被瞄准。
    AllyTargeted,
    /// 己方挨打。
    AllyHit,
    /// 己方血量低于残血线（`balance.json` 的 `battle_low_hp_pct`）。
    AllyLowHp,
    /// 标签落下。
    TagLanded,
    /// 标签被消耗。
    TagConsumed,
    /// 标签跳动（回合开始时按层数生效的那一下）。
    TagTick,
    /// 自己命中。
    OwnHit,
    /// 自己被挂上标签。
    Tagged,
    /// 自己的护盾破裂。
    ShieldBroken,
    /// 每隔多久（秒），按游戏时钟的整倍数算（`mech/timed.rs`）。现有内容不用。
    Every { secs: i64 },
}

/// 读入以后的条件（R5 起内容里不再这样写，见 [`compiled`]）。战术规则的条件原样保留（指令
/// 里存的就是它），另加几种战斗里常用、走快速路径的；别的条件式整个放进 `General`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// 战术规则的十一种条件。
    Rule(Cond),
    /// 在守城中。
    Defending,
    /// 对象带着这个标签。
    TargetHasTag { tag: Tag },
    /// 自己带着这个标签。
    SelfHasTag { tag: Tag },
    /// 这次事件说的就是这个标签（落下的、被消耗的、跳动的那个）。
    EventTag { tag: Tag },
    /// 两个标签在对象身上碰到一起（反应表）。
    Pair { a: Tag, b: Tag },
    /// 这次行动把对象身上某个标签推到了这么多层。
    AnyTagReached { n: i32 },
    /// 对象的定义带这个类别标签（`data::defs::cat` 或内容自己起的）。局面里的实体才有类别，
    /// 战斗里的单位不认。
    Kind { cat: String },
    /// 别的条件式，逐项按量的登记表读（`mech/effects.rs`、`mech/timed.rs`）。
    General(Condition),
}

/// 主对象，由指令或触发事件给出。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    /// 指令挑的对象；`ally` 为真时在本方里挑。
    Ordered { ally: bool },
    /// 事件里的那个对象（挨打的、被瞄准的、标签落到的、攻击者由结果另指）。
    Event,
    /// 自己。
    Own,
    /// 本方全体（设施和政策给守军的）。
    Side,
    /// 对方全体。
    Foes,
    /// 不由指令或事件给对象：局面里凡是满足条件的实体（定时效果用）。
    Any,
}

/// 结果相对主对象再指的对象。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rel {
    Main,
    Own,
    Attacker,
    AllFoes,
    OtherFoes,
    AllAllies,
}

/// 按比例的量是谁的比例。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    /// 对象的最大生命。
    MaxHp,
    /// 刚破掉的护盾量。
    BrokenShield,
}

/// 一份量算几次。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Per {
    Once,
    /// 每消耗一层算一次。
    ConsumedStack,
    /// 自己身上这个标签每层算一次。
    OwnStack(Tag),
}

/// 伤害修正在算伤害的哪个阶段生效（顺序照战斗代码）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// 对带标签的对象。
    VsTag,
    /// 自己残血。
    LowHp,
    /// 以自己身上的标签。
    OwnTag,
}

/// 规则开关：整队共用，持有者站着就生效。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Switch {
    ChainReactions,
    Overflow,
    TagReactions,
    /// 落到自己身上的这个标签先存着，转给下一个对象。
    Absorb(Tag),
    /// 接地：对方每消耗一层这个标签，守方得 `per_stack` 点镇守度。
    Grounding {
        tag: Tag,
        per_stack: i32,
    },
}

/// 地图层的标记（路线和驻扎读，战斗不读）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapMark {
    RevealBonus(i32),
    CrossBarrier,
    FogWalk,
    SharedGarrison,
    /// 驻守时，所在街区更信任你。
    TrustGarrison,
}

/// 结果。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// 伤害：倍率、按哪项属性、消耗哪个标签、对带标签的加成。
    Damage {
        power: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<Stat>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        consume: Option<TagBonus>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bonus: Option<TagBonus>,
    },
    AddTag {
        tag: Tag,
        stacks: i32,
        to: Rel,
    },
    /// 把主对象身上这个标签的层数照抄给对方其余的人。
    Spread {
        tag: Tag,
    },
    /// 主对象身上已有的标签各加这么多层。
    Amplify {
        stacks: i32,
    },
    Heal {
        ratio: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<Stat>,
    },
    Shield {
        ratio: i32,
    },
    SelfDamage {
        bp: i32,
    },
    /// 按比例回血（再生、消耗回血）。
    HealShare {
        bp: i32,
        #[serde(default, skip_serializing_if = "Per::is_once")]
        per: Per,
        to: Rel,
    },
    /// 按比例直接扣血，不看防御（反应的爆发、消耗爆裂、护盾爆裂）。
    Burst {
        bp: i32,
        of: Of,
        #[serde(default, skip_serializing_if = "Per::is_once")]
        per: Per,
        to: Rel,
    },
    /// 代为承受。
    Guard,
    /// 再动一次。
    ExtraAction,
    GainPp {
        pp: i32,
    },
    /// 把事件里的标签转成别的标签。
    Transmute {
        to: Tag,
        stacks: i32,
    },
    /// 先把这些标签的层数用光（反应表）。
    Consume {
        tags: Vec<Tag>,
    },
    /// 常驻的数值加成。
    Stats {
        #[serde(default, skip_serializing_if = "is_zero")]
        hp: i32,
        #[serde(default, skip_serializing_if = "is_zero")]
        atk: i32,
        #[serde(default, skip_serializing_if = "is_zero")]
        def: i32,
        #[serde(default, skip_serializing_if = "is_zero")]
        spd: i32,
        #[serde(default, skip_serializing_if = "is_zero")]
        pp: i32,
    },
    Rule(Switch),
    DamageMod {
        stage: Stage,
        bp: i32,
        #[serde(default, skip_serializing_if = "Per::is_once")]
        per: Per,
    },
    /// 这个标签每回合的伤害对自己打折。
    DotCut {
        tag: Tag,
        bp: i32,
    },
    /// 离场：有计划的，或紧急的。
    Leave {
        planned: bool,
    },
    /// 交换位置。现有内容不用。
    Swap,
    Map(MapMark),
    /// 来潮强度的万分比修正（政策）。
    SurgeStrength {
        bp: i32,
    },
}

/// 代价。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cost {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ap: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pp: i32,
    /// 每回合最多几次；共用“每回合一次”计数器的句式写同一个数。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_round: Option<u8>,
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}

impl Cost {
    fn is_free(&self) -> bool {
        *self == Cost::default()
    }
}

impl Per {
    fn is_once(&self) -> bool {
        *self == Per::Once
    }
}

impl Default for Per {
    fn default() -> Per {
        Per::Once
    }
}

/// 指令（战术规则）：`如果 条件，用哪个技能打谁`，或者 `如果 条件，离场`。队员身上存的、
/// 战斗单位带的都是它；玩家编辑时用的两条件写法（`Gambit`）只在命令和局面数据里出现。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub conds: Vec<Check>,
    pub act: Do,
    pub target: Target,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Do {
    Skill(String),
    Leave { planned: bool },
}

impl Sentence {
    /// 这条句式读哪些标签（要对象带着才好用、会消耗、因它触发）。
    pub fn reads(&self) -> Vec<Tag> {
        let mut v = Vec::new();
        let mut names_event = false;
        for c in &self.conds {
            match c {
                Check::TargetHasTag { tag } | Check::SelfHasTag { tag } => v.push(*tag),
                Check::EventTag { tag } => {
                    names_event = true;
                    v.push(*tag);
                }
                Check::Pair { a, b } => v.extend([*a, *b]),
                Check::AnyTagReached { .. } => v.extend(Tag::stacking()),
                Check::General(c) => {
                    names_event |= c
                        .walk()
                        .iter()
                        .any(|x| matches!(x, Condition::Event(EventFilter { tag: Some(_), .. })));
                    v.extend(c.tags());
                }
                Check::Rule(_) | Check::Defending | Check::Kind { .. } => {}
            }
        }
        for o in &self.then {
            match o {
                Outcome::Damage { consume, bonus, .. } => {
                    v.extend(consume.iter().chain(bonus).map(|b| b.tag));
                }
                Outcome::Spread { tag }
                | Outcome::Rule(Switch::Absorb(tag))
                | Outcome::DamageMod {
                    per: Per::OwnStack(tag),
                    ..
                } => v.push(*tag),
                Outcome::Amplify { .. }
                | Outcome::Rule(Switch::Overflow)
                | Outcome::HealShare {
                    per: Per::ConsumedStack,
                    ..
                }
                | Outcome::Burst {
                    per: Per::ConsumedStack,
                    ..
                } => v.extend(Tag::stacking()),
                Outcome::Burst {
                    of: Of::BrokenShield,
                    ..
                } => v.extend(Tag::backed_by(Gauge::Shield)),
                _ => {}
            }
        }
        // 没点名哪个标签的“被消耗时”，是哪个被消耗都算。
        if self.when == When::TagConsumed && !names_event {
            v.extend(Tag::stacking());
        }
        dedup(v)
    }

    /// 这条句式会挂上哪些标签。
    pub fn writes(&self) -> Vec<Tag> {
        let mut v = Vec::new();
        for o in &self.then {
            match o {
                Outcome::AddTag { tag, .. }
                | Outcome::Spread { tag }
                | Outcome::Rule(Switch::Absorb(tag))
                | Outcome::Transmute { to: tag, .. } => v.push(*tag),
                Outcome::Shield { .. } => v.extend(Tag::backed_by(Gauge::Shield)),
                Outcome::Amplify { .. } => v.extend(Tag::stacking()),
                _ => {}
            }
        }
        dedup(v)
    }

    /// 有没有这样的结果。
    pub fn does(&self, f: impl Fn(&Outcome) -> bool) -> bool {
        self.then.iter().any(f)
    }

    /// 常驻的规则开关。工具和测试里手写效果用。
    pub fn rule(sw: Switch) -> Sentence {
        Sentence {
            when: When::Always,
            conds: vec![],
            who: Who::Own,
            then: vec![Outcome::Rule(sw)],
            cost: Cost::default(),
        }
    }

    /// 每回合开始回自己这么多（万分比）。
    pub fn regen(bp: i32) -> Sentence {
        Sentence {
            when: When::RoundStart,
            conds: vec![],
            who: Who::Own,
            then: vec![Outcome::HealShare {
                bp,
                per: Per::Once,
                to: Rel::Own,
            }],
            cost: Cost::default(),
        }
    }

    /// `when`（标签挂上、被消耗、发作）的是 `from` 时，转成 `to`。
    pub fn transmute(when: When, from: Tag, to: Tag, stacks: i32) -> Sentence {
        Sentence {
            when,
            conds: vec![Check::EventTag { tag: from }],
            who: Who::Event,
            then: vec![Outcome::Transmute { to, stacks }],
            cost: Cost::default(),
        }
    }

    /// 每消耗一层标签，对方主目标掉这么多最大生命（万分比）。
    pub fn consume_burst(bp: i32) -> Sentence {
        Sentence {
            when: When::TagConsumed,
            conds: vec![],
            who: Who::Event,
            then: vec![Outcome::Burst {
                bp,
                of: Of::MaxHp,
                per: Per::ConsumedStack,
                to: Rel::Main,
            }],
            cost: Cost::default(),
        }
    }

    /// 只是常驻的数值加成（进属性流水线，不进战斗）。
    pub fn only_stats(&self) -> bool {
        self.then.iter().all(|o| matches!(o, Outcome::Stats { .. }))
    }
}

fn dedup(mut v: Vec<Tag>) -> Vec<Tag> {
    v.sort();
    v.dedup();
    v
}

/// 一组句式里有没有这个地图标记。
pub fn marked(all: &[Sentence], f: impl Fn(&MapMark) -> bool) -> bool {
    all.iter()
        .any(|s| s.does(|o| matches!(o, Outcome::Map(m) if f(m))))
}

/// 一组句式里有没有这个规则开关。
pub fn switched(all: &[Sentence], sw: Switch) -> bool {
    all.iter().any(|s| s.does(|o| *o == Outcome::Rule(sw)))
}

// ---------------------------------------------------------------------------
// 条件式 ⇄ 读入以后的条件

/// 句式的 `if`：内容里写通用的条件式，读入时翻成 `Vec<Check>`（全部成立），写出时翻回去。
pub mod compiled {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[Check], s: S) -> Result<S::Ok, S::Error> {
        decompile(v).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Check>, D::Error> {
        let c = Condition::deserialize(d)?;
        let errs = c.problems(Scope::Battle);
        if !errs.is_empty() {
            return Err(serde::de::Error::custom(errs.join("; ")));
        }
        Ok(compile(&c))
    }
}

fn read(q: Qty, of: Option<Whom>, tag: Option<Tag>, cmp: Cmp, n: i32) -> Condition {
    Condition::Read(Reading {
        q,
        of,
        tag,
        tile: None,
        id: None,
        cmp,
        n,
    })
}

fn has(of: Whom, tag: Tag) -> Condition {
    read(Qty::Stacks, Some(of), Some(tag), Cmp::AtLeast, 1)
}

fn event_tag(tag: Tag) -> Condition {
    Condition::Event(EventFilter {
        tag: Some(tag),
        reached: None,
    })
}

/// 一个条件式翻成全部成立的一串条件：认得出的写法走快速路径。
pub fn compile(c: &Condition) -> Vec<Check> {
    match c {
        Condition::Always => vec![],
        Condition::All(xs) => {
            if let Some(p) = pair(xs) {
                return vec![p];
            }
            xs.iter().flat_map(compile).collect()
        }
        c => vec![quick(c).unwrap_or_else(|| Check::General(c.clone()))],
    }
}

/// 两个标签碰到一起（反应表）：这件事是其中一个，对象两个都带着。
fn pair(xs: &[Condition]) -> Option<Check> {
    let [Condition::Any(either), x, y] = xs else {
        return None;
    };
    let [Condition::Event(ea), Condition::Event(eb)] = either.as_slice() else {
        return None;
    };
    let (a, b) = (ea.tag?, eb.tag?);
    (ea.reached.is_none()
        && eb.reached.is_none()
        && *x == has(Whom::Target, a)
        && *y == has(Whom::Target, b))
    .then_some(Check::Pair { a, b })
}

fn quick(c: &Condition) -> Option<Check> {
    if let Condition::Event(e) = c {
        return match (e.tag, e.reached) {
            (Some(tag), None) => Some(Check::EventTag { tag }),
            (None, Some(n)) => Some(Check::AnyTagReached { n }),
            _ => None,
        };
    }
    let Condition::Read(r) = c else {
        return None;
    };
    if r.tile.is_some() {
        return None;
    }
    let one = r.cmp == Cmp::AtLeast && r.n == 1;
    let rule = |c: Cond| Some(Check::Rule(c));
    match (r.q, r.of, r.tag, r.id.as_deref(), r.cmp) {
        (Qty::Defending, None, None, None, _) if one => Some(Check::Defending),
        (Qty::Cat, Some(Whom::Target), None, Some(cat), _) if one => Some(Check::Kind {
            cat: cat.to_string(),
        }),
        (Qty::Stacks, Some(Whom::Target), Some(tag), None, _) if one => {
            Some(Check::TargetHasTag { tag })
        }
        (Qty::Stacks, Some(Whom::Own), Some(tag), None, _) if one => {
            Some(Check::SelfHasTag { tag })
        }
        (Qty::Stacks, Some(Whom::Foes), Some(tag), None, _) if one => {
            rule(Cond::EnemyHasTag { tag })
        }
        (Qty::Stacks, Some(Whom::Foes), Some(tag), None, Cmp::AtLeast) => {
            rule(Cond::EnemyTagAtLeast { tag, n: r.n })
        }
        (Qty::Stacks, Some(Whom::Foes), None, None, Cmp::AtLeast) => {
            rule(Cond::AnyTagAtLeast { n: r.n })
        }
        (Qty::HpPct, Some(Whom::Own), None, None, Cmp::Below) => {
            rule(Cond::SelfHpBelow { pct: r.n })
        }
        (Qty::HpPct, Some(Whom::Own), None, None, Cmp::AtLeast) => {
            rule(Cond::SelfHpAbove { pct: r.n })
        }
        (Qty::HpPct, Some(Whom::Allies), None, None, Cmp::Below) => {
            rule(Cond::AllyHpBelow { pct: r.n })
        }
        (Qty::Foes, None, None, None, Cmp::AtLeast) => rule(Cond::EnemyCountAtLeast { n: r.n }),
        (Qty::Wave, None, None, None, Cmp::AtLeast) => rule(Cond::WaveAtLeast { n: r.n }),
        (Qty::Round, None, None, None, Cmp::AtLeast) => rule(Cond::RoundAtLeast { n: r.n }),
        _ => None,
    }
}

/// 读入以后的一串条件翻回条件式（[`compile`] 的反方向）。
pub fn decompile(v: &[Check]) -> Condition {
    let mut xs: Vec<Condition> = v.iter().filter_map(back).collect();
    match xs.len() {
        0 => Condition::Always,
        1 => xs.pop().unwrap(),
        _ => Condition::All(xs),
    }
}

fn back(c: &Check) -> Option<Condition> {
    let at_least = |q, of, tag, n| read(q, of, tag, Cmp::AtLeast, n);
    Some(match c {
        Check::Defending => at_least(Qty::Defending, None, None, 1),
        Check::TargetHasTag { tag } => has(Whom::Target, *tag),
        Check::SelfHasTag { tag } => has(Whom::Own, *tag),
        Check::EventTag { tag } => event_tag(*tag),
        Check::Pair { a, b } => Condition::All(vec![
            Condition::Any(vec![event_tag(*a), event_tag(*b)]),
            has(Whom::Target, *a),
            has(Whom::Target, *b),
        ]),
        Check::AnyTagReached { n } => Condition::Event(EventFilter {
            tag: None,
            reached: Some(*n),
        }),
        Check::Kind { cat } => Condition::Read(Reading {
            q: Qty::Cat,
            of: Some(Whom::Target),
            tag: None,
            tile: None,
            id: Some(cat.clone()),
            cmp: Cmp::AtLeast,
            n: 1,
        }),
        Check::General(c) => c.clone(),
        Check::Rule(r) => match r {
            Cond::Always => return None,
            Cond::SelfHpBelow { pct } => read(Qty::HpPct, Some(Whom::Own), None, Cmp::Below, *pct),
            Cond::SelfHpAbove { pct } => at_least(Qty::HpPct, Some(Whom::Own), None, *pct),
            Cond::AllyHpBelow { pct } => {
                read(Qty::HpPct, Some(Whom::Allies), None, Cmp::Below, *pct)
            }
            Cond::EnemyHasTag { tag } => has(Whom::Foes, *tag),
            Cond::SelfHasTag { tag } => has(Whom::Own, *tag),
            Cond::EnemyTagAtLeast { tag, n } => {
                at_least(Qty::Stacks, Some(Whom::Foes), Some(*tag), *n)
            }
            Cond::AnyTagAtLeast { n } => at_least(Qty::Stacks, Some(Whom::Foes), None, *n),
            Cond::EnemyCountAtLeast { n } => at_least(Qty::Foes, None, None, *n),
            Cond::WaveAtLeast { n } => at_least(Qty::Wave, None, None, *n),
            Cond::RoundAtLeast { n } => at_least(Qty::Round, None, None, *n),
        },
    })
}

// ---------------------------------------------------------------------------
// 设施和政策的守城部分
// ---------------------------------------------------------------------------

/// 守城时给一方全体开场挂的标签（`who` 是 `Side` 或 `Foes`）。
pub fn side_tags(all: &[Sentence], who: Who) -> Vec<(Tag, i32)> {
    all.iter()
        .filter(|s| s.when == When::Enter && s.who == who)
        .flat_map(|s| &s.then)
        .filter_map(|o| match o {
            Outcome::AddTag { tag, stacks, .. } => Some((*tag, *stacks)),
            _ => None,
        })
        .collect()
}

/// 接地：对方每消耗一层哪个标签、守方得多少镇守度（同一个标签的几条加起来）。没有接地是 None。
pub fn grounding(all: &[Sentence]) -> Option<(Tag, i32)> {
    let mut found: Option<(Tag, i32)> = None;
    for o in all.iter().flat_map(|s| &s.then) {
        if let Outcome::Rule(Switch::Grounding { tag, per_stack }) = o {
            match &mut found {
                None => found = Some((*tag, *per_stack)),
                Some((t, n)) if t == tag => *n += per_stack,
                Some(_) => {}
            }
        }
    }
    found
}

/// 来潮强度的万分比修正。
pub fn surge_bp(all: &[Sentence]) -> i32 {
    all.iter()
        .flat_map(|s| &s.then)
        .map(|o| match o {
            Outcome::SurgeStrength { bp } => *bp,
            _ => 0,
        })
        .sum()
}

// ---------------------------------------------------------------------------
// 指令（战术规则）
// ---------------------------------------------------------------------------

/// 一条战术规则写成指令。
pub fn of_gambit(g: &Gambit) -> Order {
    let mut conds = vec![Check::Rule(g.cond.clone())];
    conds.extend(g.cond2.iter().cloned().map(Check::Rule));
    Order {
        conds,
        act: match &g.act {
            Act::Skill { skill } => Do::Skill(skill.clone()),
            Act::RetreatPlanned => Do::Leave { planned: true },
            Act::RetreatEmergency => Do::Leave { planned: false },
        },
        target: g.target,
        on: g.on,
    }
}

/// 指令翻回战术规则。
pub fn to_gambit(o: &Order) -> Option<Gambit> {
    let rule = |c: &Check| match c {
        Check::Rule(c) => Some(c.clone()),
        _ => None,
    };
    let (cond, cond2) = match o.conds.as_slice() {
        [a] => (rule(a)?, None),
        [a, b] => (rule(a)?, Some(rule(b)?)),
        _ => return None,
    };
    Some(Gambit {
        cond,
        cond2,
        act: match &o.act {
            Do::Skill(s) => Act::Skill { skill: s.clone() },
            Do::Leave { planned: true } => Act::RetreatPlanned,
            Do::Leave { planned: false } => Act::RetreatEmergency,
        },
        target: o.target,
        on: o.on,
    })
}

/// 一组战术规则写成指令。
pub fn orders_of(gs: &[Gambit]) -> Vec<Order> {
    gs.iter().map(of_gambit).collect()
}

/// 一组指令翻回玩家编辑用的写法（写不出来的跳过；存下来的指令都来自这种写法）。
pub fn rules(os: &[Order]) -> Vec<Gambit> {
    os.iter().filter_map(to_gambit).collect()
}

impl Order {
    /// 条件成立就对 `target` 用这个技能。
    pub fn skill(cond: Cond, skill: &str, target: Target) -> Order {
        Order {
            conds: vec![Check::Rule(cond)],
            act: Do::Skill(skill.to_string()),
            target,
            on: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::content;

    #[test]
    fn every_default_order_translates_and_comes_back() {
        let c = content();
        let mut n = 0;
        for d in c.defs.values() {
            let Some(f) = &d.fighter else { continue };
            if let crate::data::defs::Orders::Listed(gs) = &f.orders {
                for g in gs {
                    assert_eq!(to_gambit(&of_gambit(g)).as_ref(), Some(g), "{}", d.id);
                    n += 1;
                }
            }
        }
        assert!(n > 0);
    }

    /// 被动技能的时机是清单里“会有人响应”的那几个；没点名时机的主动技能都由指令选中。
    #[test]
    fn every_skill_fires_at_a_moment_the_battle_raises() {
        for (id, s) in &content().skills {
            assert!(
                matches!(
                    s.rule.when,
                    When::Ordered
                        | When::AllyTargeted
                        | When::AllyHit
                        | When::AllyLowHp
                        | When::TagLanded
                        | When::TagConsumed
                ),
                "{id}: the battle never raises {:?} for a skill",
                s.rule.when
            );
        }
    }

    #[test]
    fn sentences_survive_a_round_trip_through_json() {
        let c = content();
        let all = c
            .skills
            .values()
            .map(|s| &s.rule)
            .chain(c.reactions.iter().map(|r| &r.rule))
            .chain(c.traits.values().flat_map(|t| &t.effects))
            .chain(c.equipment.iter().flat_map(|e| &e.effects))
            .chain(c.doctrines.iter().flat_map(|d| &d.effects))
            .chain(c.facilities.iter().flat_map(|f| &f.defence))
            .chain(c.policies.iter().flat_map(|p| &p.defence));
        let mut n = 0;
        for s in all {
            let json = serde_json::to_string(s).unwrap();
            assert_eq!(
                &serde_json::from_str::<Sentence>(&json).unwrap(),
                s,
                "{json}"
            );
            n += 1;
        }
        assert!(n > 100, "{n}");
    }
}
