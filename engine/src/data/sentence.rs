//! 效果句式（docs/design-v2-refactor.md“效果句式”）。
//!
//! 学说、词条、装备、技能、反应、战术规则，以及设施和政策里和守城有关的部分，都写成同一种
//! 句式：时机、条件、对象、结果、代价。每一段是一张封闭的清单。
//!
//! 内容文件还是旧写法，读进来以后在这里翻译成句式；战斗（`mech/battle.rs` 调度、
//! `mech/effects.rs` 执行）只读句式。翻译是无损的——每条句式都能翻回原来的写法，`tests` 里
//! 逐条核对，所以没有落下的内容，也没有翻译时丢掉的字段。

use super::{
    balance, content, hooks, Act, ApplyTo, Cond, Effect, FacilityDef, Gambit, PolicyDef,
    ReactionDef, ReactionEffect, SkillDef, SkillKind, Stat, Tag, TagBonus, TagEvent, Target,
    TraitEffect, Trigger,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// 一条效果：`when` 的时候，如果 `conds` 都成立，对 `who` 依次做 `then`，付 `cost`。
#[derive(Clone, Debug, PartialEq)]
pub struct Sentence {
    pub when: When,
    pub conds: Vec<Check>,
    pub who: Who,
    pub then: Vec<Outcome>,
    pub cost: Cost,
}

/// 时机。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// 己方血量低于某线（百分比）。
    AllyLowHp { pct: i32 },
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
    /// 每隔多久（秒）。现有内容不用。
    Every { secs: i64 },
}

/// 条件。战术规则的条件原样保留，另加几种只有效果用得到的。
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
}

/// 主对象，由指令或触发事件给出。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
}

/// 结果相对主对象再指的对象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rel {
    Main,
    Own,
    Attacker,
    AllFoes,
    OtherFoes,
    AllAllies,
}

/// 按比例的量是谁的比例。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// 对象的最大生命。
    MaxHp,
    /// 刚破掉的护盾量。
    BrokenShield,
}

/// 一份量算几次。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Per {
    Once,
    /// 每消耗一层算一次。
    ConsumedStack,
    /// 自己身上这个标签每层算一次。
    OwnStack(Tag),
}

/// 伤害修正在算伤害的哪个阶段生效（顺序照战斗代码）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 对带标签的对象。
    VsTag,
    /// 自己残血。
    LowHp,
    /// 以自己身上的标签。
    OwnTag,
}

/// 规则开关：整队共用，持有者站着就生效。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    ChainReactions,
    Overflow,
    TagReactions,
    /// 落到自己身上的这个标签先存着，转给下一个对象。
    Absorb(Tag),
    /// 接地：对方每次给本方挂感电时少挂这么多层。
    Grounding(i32),
}

/// 地图层的标记（路线和驻扎读，战斗不读）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapMark {
    RevealBonus(i32),
    CrossBarrier,
    FogWalk,
    SharedGarrison,
}

/// 结果。
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// 伤害：倍率、按哪项属性、消耗哪个标签、对带标签的加成。
    Damage {
        power: i32,
        scale: Option<Stat>,
        consume: Option<TagBonus>,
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
        per: Per,
        to: Rel,
    },
    /// 按比例直接扣血，不看防御（反应的爆发、消耗爆裂、护盾爆裂）。
    Burst {
        bp: i32,
        of: Of,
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
        hp: i32,
        atk: i32,
        def: i32,
        spd: i32,
        pp: i32,
    },
    Rule(Switch),
    DamageMod {
        stage: Stage,
        bp: i32,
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub ap: i32,
    pub pp: i32,
    /// 每回合最多几次；共用“每回合一次”计数器的句式写同一个数。
    pub per_round: Option<u8>,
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
    fn new(when: When, who: Who, then: Vec<Outcome>) -> Sentence {
        Sentence {
            when,
            conds: vec![],
            who,
            then,
            cost: Cost::default(),
        }
    }
    fn given(mut self, c: Check) -> Sentence {
        self.conds.push(c);
        self
    }
}

// ---------------------------------------------------------------------------
// 词条、装备、学说的效果
// ---------------------------------------------------------------------------

fn tag_when(on: TagEvent) -> When {
    match on {
        TagEvent::Consumed => When::TagConsumed,
        TagEvent::Applied => When::TagLanded,
        TagEvent::Tick => When::TagTick,
    }
}

/// 一条词条效果写成句式。
pub fn of_trait(e: &TraitEffect) -> Sentence {
    use Outcome as O;
    let always = |o: Outcome| Sentence::new(When::Always, Who::Own, vec![o]);
    match e {
        TraitEffect::Stat {
            hp,
            atk,
            def,
            spd,
            pp,
        } => always(O::Stats {
            hp: *hp,
            atk: *atk,
            def: *def,
            spd: *spd,
            pp: *pp,
        }),
        TraitEffect::StartTag {
            tag,
            stacks,
            defense_only,
        } => {
            let s = Sentence::new(
                When::Enter,
                Who::Own,
                vec![O::AddTag {
                    tag: *tag,
                    stacks: *stacks,
                    to: Rel::Own,
                }],
            );
            if *defense_only {
                s.given(Check::Defending)
            } else {
                s
            }
        }
        TraitEffect::OnHitApply { tag, stacks } => Sentence::new(
            When::OwnHit,
            Who::Event,
            vec![O::AddTag {
                tag: *tag,
                stacks: *stacks,
                to: Rel::Main,
            }],
        ),
        TraitEffect::BonusVsTag { tag, bp } => always(O::DamageMod {
            stage: Stage::VsTag,
            bp: *bp,
            per: Per::Once,
        })
        .given(Check::TargetHasTag { tag: *tag }),
        TraitEffect::Absorb { tag } => always(O::Rule(Switch::Absorb(*tag))),
        TraitEffect::Resonance { threshold } => {
            let mut s = Sentence::new(When::TagLanded, Who::Event, vec![O::ExtraAction])
                .given(Check::AnyTagReached { n: *threshold });
            s.cost.per_round = Some(1);
            s
        }
        TraitEffect::ConsumeHeal { bp } => Sentence::new(
            When::TagConsumed,
            Who::Event,
            vec![O::HealShare {
                bp: *bp,
                per: Per::ConsumedStack,
                to: Rel::Own,
            }],
        ),
        TraitEffect::FeedOn {
            tag,
            bp_per_stack,
            dot_cut_bp,
        } => Sentence::new(
            When::Always,
            Who::Own,
            vec![
                O::DamageMod {
                    stage: Stage::OwnTag,
                    bp: *bp_per_stack,
                    per: Per::OwnStack(*tag),
                },
                O::DotCut {
                    tag: *tag,
                    bp: *dot_cut_bp,
                },
            ],
        ),
        TraitEffect::ShieldBurst { bp } => Sentence::new(
            When::ShieldBroken,
            Who::Own,
            vec![O::Burst {
                bp: *bp,
                of: Of::BrokenShield,
                per: Per::Once,
                to: Rel::Attacker,
            }],
        ),
        TraitEffect::MarkedGainPp { pp } => {
            Sentence::new(When::Tagged, Who::Own, vec![O::GainPp { pp: *pp }])
                .given(Check::EventTag { tag: hooks::mark() })
        }
        TraitEffect::LowHpBonus { below, bp } => always(O::DamageMod {
            stage: Stage::LowHp,
            bp: *bp,
            per: Per::Once,
        })
        .given(Check::Rule(Cond::SelfHpBelow { pct: *below })),
        TraitEffect::Transmute {
            on,
            from,
            to,
            stacks,
        } => Sentence::new(
            tag_when(*on),
            Who::Event,
            vec![O::Transmute {
                to: *to,
                stacks: *stacks,
            }],
        )
        .given(Check::EventTag { tag: *from }),
        TraitEffect::ChainReactions => always(O::Rule(Switch::ChainReactions)),
        TraitEffect::Overflow => always(O::Rule(Switch::Overflow)),
        TraitEffect::ConsumeBurst { bp_per_stack } => Sentence::new(
            When::TagConsumed,
            Who::Event,
            vec![O::Burst {
                bp: *bp_per_stack,
                of: Of::MaxHp,
                per: Per::ConsumedStack,
                to: Rel::Main,
            }],
        ),
        TraitEffect::TagReactions => always(O::Rule(Switch::TagReactions)),
        TraitEffect::Regen { bp } => Sentence::new(
            When::RoundStart,
            Who::Own,
            vec![O::HealShare {
                bp: *bp,
                per: Per::Once,
                to: Rel::Own,
            }],
        ),
        TraitEffect::RevealBonus { tiles } => always(O::Map(MapMark::RevealBonus(*tiles))),
        TraitEffect::CrossBarrier => always(O::Map(MapMark::CrossBarrier)),
        TraitEffect::FogWalk => always(O::Map(MapMark::FogWalk)),
        TraitEffect::SharedGarrison => always(O::Map(MapMark::SharedGarrison)),
    }
}

/// 句式翻回词条效果（翻译层在的时候用；`None` 表示这条句式旧写法写不出来）。
pub fn to_trait(s: &Sentence) -> Option<TraitEffect> {
    use Outcome as O;
    let conds = s.conds.as_slice();
    Some(match (s.when, conds, s.then.as_slice()) {
        (
            When::Always,
            [],
            [O::Stats {
                hp,
                atk,
                def,
                spd,
                pp,
            }],
        ) => TraitEffect::Stat {
            hp: *hp,
            atk: *atk,
            def: *def,
            spd: *spd,
            pp: *pp,
        },
        (
            When::Enter,
            c,
            [O::AddTag {
                tag,
                stacks,
                to: Rel::Own,
            }],
        ) if c.is_empty() || c == [Check::Defending] => TraitEffect::StartTag {
            tag: *tag,
            stacks: *stacks,
            defense_only: !c.is_empty(),
        },
        (
            When::OwnHit,
            [],
            [O::AddTag {
                tag,
                stacks,
                to: Rel::Main,
            }],
        ) => TraitEffect::OnHitApply {
            tag: *tag,
            stacks: *stacks,
        },
        (
            When::Always,
            [Check::TargetHasTag { tag }],
            [O::DamageMod {
                stage: Stage::VsTag,
                bp,
                per: Per::Once,
            }],
        ) => TraitEffect::BonusVsTag { tag: *tag, bp: *bp },
        (When::Always, [], [O::Rule(Switch::Absorb(tag))]) => TraitEffect::Absorb { tag: *tag },
        (When::TagLanded, [Check::AnyTagReached { n }], [O::ExtraAction]) => {
            TraitEffect::Resonance { threshold: *n }
        }
        (
            When::TagConsumed,
            [],
            [O::HealShare {
                bp,
                per: Per::ConsumedStack,
                to: Rel::Own,
            }],
        ) => TraitEffect::ConsumeHeal { bp: *bp },
        (
            When::Always,
            [],
            [O::DamageMod {
                stage: Stage::OwnTag,
                bp,
                per: Per::OwnStack(tag),
            }, O::DotCut { tag: t2, bp: cut }],
        ) if tag == t2 => TraitEffect::FeedOn {
            tag: *tag,
            bp_per_stack: *bp,
            dot_cut_bp: *cut,
        },
        (
            When::ShieldBroken,
            [],
            [O::Burst {
                bp,
                of: Of::BrokenShield,
                per: Per::Once,
                to: Rel::Attacker,
            }],
        ) => TraitEffect::ShieldBurst { bp: *bp },
        (When::Tagged, [Check::EventTag { tag }], [O::GainPp { pp }]) if *tag == hooks::mark() => {
            TraitEffect::MarkedGainPp { pp: *pp }
        }
        (
            When::Always,
            [Check::Rule(Cond::SelfHpBelow { pct })],
            [O::DamageMod {
                stage: Stage::LowHp,
                bp,
                per: Per::Once,
            }],
        ) => TraitEffect::LowHpBonus {
            below: *pct,
            bp: *bp,
        },
        (
            when @ (When::TagConsumed | When::TagLanded | When::TagTick),
            [Check::EventTag { tag }],
            [O::Transmute { to, stacks }],
        ) => TraitEffect::Transmute {
            on: match when {
                When::TagConsumed => TagEvent::Consumed,
                When::TagLanded => TagEvent::Applied,
                _ => TagEvent::Tick,
            },
            from: *tag,
            to: *to,
            stacks: *stacks,
        },
        (When::Always, [], [O::Rule(Switch::ChainReactions)]) => TraitEffect::ChainReactions,
        (When::Always, [], [O::Rule(Switch::Overflow)]) => TraitEffect::Overflow,
        (When::Always, [], [O::Rule(Switch::TagReactions)]) => TraitEffect::TagReactions,
        (
            When::TagConsumed,
            [],
            [O::Burst {
                bp,
                of: Of::MaxHp,
                per: Per::ConsumedStack,
                to: Rel::Main,
            }],
        ) => TraitEffect::ConsumeBurst { bp_per_stack: *bp },
        (
            When::RoundStart,
            [],
            [O::HealShare {
                bp,
                per: Per::Once,
                to: Rel::Own,
            }],
        ) => TraitEffect::Regen { bp: *bp },
        (When::Always, [], [O::Map(m)]) => match m {
            MapMark::RevealBonus(tiles) => TraitEffect::RevealBonus { tiles: *tiles },
            MapMark::CrossBarrier => TraitEffect::CrossBarrier,
            MapMark::FogWalk => TraitEffect::FogWalk,
            MapMark::SharedGarrison => TraitEffect::SharedGarrison,
        },
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// 技能
// ---------------------------------------------------------------------------

fn rel_of(to: ApplyTo) -> Rel {
    match to {
        ApplyTo::Target => Rel::Main,
        ApplyTo::SelfUnit => Rel::Own,
        ApplyTo::Attacker => Rel::Attacker,
        ApplyTo::AllEnemies => Rel::AllFoes,
    }
}

fn apply_to(rel: Rel) -> Option<ApplyTo> {
    Some(match rel {
        Rel::Main => ApplyTo::Target,
        Rel::Own => ApplyTo::SelfUnit,
        Rel::Attacker => ApplyTo::Attacker,
        Rel::AllFoes => ApplyTo::AllEnemies,
        Rel::OtherFoes | Rel::AllAllies => return None,
    })
}

fn of_effect(e: &Effect) -> Outcome {
    match e {
        Effect::Damage {
            power,
            scale,
            consume,
            bonus,
        } => Outcome::Damage {
            power: *power,
            scale: *scale,
            consume: consume.clone(),
            bonus: bonus.clone(),
        },
        Effect::Apply { tag, stacks, to } => Outcome::AddTag {
            tag: *tag,
            stacks: *stacks,
            to: rel_of(*to),
        },
        Effect::Heal { ratio, scale } => Outcome::Heal {
            ratio: *ratio,
            scale: *scale,
        },
        Effect::Shield { ratio } => Outcome::Shield { ratio: *ratio },
        Effect::SelfDamage { bp } => Outcome::SelfDamage { bp: *bp },
        Effect::Spread { tag } => Outcome::Spread { tag: *tag },
        Effect::Amplify { stacks } => Outcome::Amplify { stacks: *stacks },
        Effect::Guard => Outcome::Guard,
    }
}

fn to_effect(o: &Outcome) -> Option<Effect> {
    Some(match o {
        Outcome::Damage {
            power,
            scale,
            consume,
            bonus,
        } => Effect::Damage {
            power: *power,
            scale: *scale,
            consume: consume.clone(),
            bonus: bonus.clone(),
        },
        Outcome::AddTag { tag, stacks, to } => Effect::Apply {
            tag: *tag,
            stacks: *stacks,
            to: apply_to(*to)?,
        },
        Outcome::Heal { ratio, scale } => Effect::Heal {
            ratio: *ratio,
            scale: *scale,
        },
        Outcome::Shield { ratio } => Effect::Shield { ratio: *ratio },
        Outcome::SelfDamage { bp } => Effect::SelfDamage { bp: *bp },
        Outcome::Spread { tag } => Effect::Spread { tag: *tag },
        Outcome::Amplify { stacks } => Effect::Amplify { stacks: *stacks },
        Outcome::Guard => Effect::Guard,
        _ => return None,
    })
}

/// 技能里归句式管的部分（名字、图标、射程、说明不在句式里）。
#[derive(Clone, Debug, PartialEq)]
pub struct SkillShape {
    pub kind: SkillKind,
    pub ap: i32,
    pub pp: i32,
    pub trigger: Option<Trigger>,
    pub trigger_tag: Option<Tag>,
    pub self_tag: Option<Tag>,
    pub target_ally: bool,
    pub effects: Vec<Effect>,
}

impl SkillShape {
    pub fn of(s: &SkillDef) -> SkillShape {
        SkillShape {
            kind: s.kind,
            ap: s.ap,
            pp: s.pp,
            trigger: s.trigger,
            trigger_tag: s.trigger_tag,
            self_tag: s.self_tag,
            target_ally: s.target_ally,
            effects: s.effects.clone(),
        }
    }
}

/// 一个技能写成句式。
pub fn of_skill(s: &SkillDef) -> Sentence {
    let when = match (s.kind, s.trigger) {
        (SkillKind::Active, _) => When::Ordered,
        (SkillKind::Passive, Some(Trigger::AllyTargeted)) => When::AllyTargeted,
        (SkillKind::Passive, Some(Trigger::AllyHit)) => When::AllyHit,
        (SkillKind::Passive, Some(Trigger::TagApplied)) => When::TagLanded,
        (SkillKind::Passive, Some(Trigger::TagConsumed)) => When::TagConsumed,
        (SkillKind::Passive, Some(Trigger::AllyLowHp)) => When::AllyLowHp {
            pct: balance().battle_low_hp_pct,
        },
        // 没写触发时机的被动技能永远不会发动；内容里没有，`tests` 会拦。
        (SkillKind::Passive, None) => When::Always,
    };
    let who = match s.kind {
        SkillKind::Active => Who::Ordered {
            ally: s.target_ally,
        },
        SkillKind::Passive if s.target_ally => Who::Ordered { ally: true },
        SkillKind::Passive => Who::Event,
    };
    let mut out = Sentence::new(when, who, s.effects.iter().map(of_effect).collect());
    // 被动技能的 `trigger_tag`：标签落下时指落下的那个，挨打和被消耗时指挨打的人带着的。
    // 另外两种时机不看它，内容里也不写（`tests` 会拦）。
    if let Some(tag) = s.trigger_tag {
        match when {
            When::TagLanded => out.conds.push(Check::EventTag { tag }),
            When::AllyHit | When::TagConsumed => out.conds.push(Check::TargetHasTag { tag }),
            _ => {}
        }
    }
    if let Some(tag) = s.self_tag {
        out.conds.push(Check::SelfHasTag { tag });
    }
    out.cost = Cost {
        ap: s.ap,
        pp: s.pp,
        per_round: None,
    };
    out
}

/// 句式翻回技能的形状。
pub fn to_skill(s: &Sentence) -> Option<SkillShape> {
    let (kind, trigger) = match s.when {
        When::Ordered => (SkillKind::Active, None),
        When::AllyTargeted => (SkillKind::Passive, Some(Trigger::AllyTargeted)),
        When::AllyHit => (SkillKind::Passive, Some(Trigger::AllyHit)),
        When::TagLanded => (SkillKind::Passive, Some(Trigger::TagApplied)),
        When::TagConsumed => (SkillKind::Passive, Some(Trigger::TagConsumed)),
        When::AllyLowHp { pct } if pct == balance().battle_low_hp_pct => {
            (SkillKind::Passive, Some(Trigger::AllyLowHp))
        }
        _ => return None,
    };
    let target_ally = match s.who {
        Who::Ordered { ally } => ally,
        Who::Event => false,
        _ => return None,
    };
    let (mut trigger_tag, mut self_tag) = (None, None);
    for c in &s.conds {
        match c {
            Check::EventTag { tag } if trigger_tag.is_none() && s.when == When::TagLanded => {
                trigger_tag = Some(*tag)
            }
            Check::TargetHasTag { tag }
                if trigger_tag.is_none() && matches!(s.when, When::AllyHit | When::TagConsumed) =>
            {
                trigger_tag = Some(*tag)
            }
            Check::SelfHasTag { tag } if self_tag.is_none() => self_tag = Some(*tag),
            _ => return None,
        }
    }
    Some(SkillShape {
        kind,
        ap: s.cost.ap,
        pp: s.cost.pp,
        trigger,
        trigger_tag,
        self_tag,
        target_ally,
        effects: s.then.iter().map(to_effect).collect::<Option<_>>()?,
    })
}

// ---------------------------------------------------------------------------
// 反应表
// ---------------------------------------------------------------------------

/// 反应表的一行写成句式：两个标签碰到一起，先把该消耗的用光，再依次生效。
pub fn of_reaction(r: &ReactionDef) -> Sentence {
    let mut then = vec![Outcome::Consume {
        tags: r.consume.clone(),
    }];
    then.extend(r.effects.iter().map(|e| match e {
        ReactionEffect::Burst { bp_per_stack } => Outcome::Burst {
            bp: *bp_per_stack,
            of: Of::MaxHp,
            per: Per::ConsumedStack,
            to: Rel::Main,
        },
        ReactionEffect::Apply { tag, stacks } => Outcome::AddTag {
            tag: *tag,
            stacks: *stacks,
            to: Rel::Main,
        },
        ReactionEffect::Spread { tag, stacks } => Outcome::AddTag {
            tag: *tag,
            stacks: *stacks,
            to: Rel::OtherFoes,
        },
        ReactionEffect::ExtraAction => Outcome::ExtraAction,
    }));
    let mut s =
        Sentence::new(When::TagLanded, Who::Event, then).given(Check::Pair { a: r.a, b: r.b });
    // 额外行动和共鸣共用“每回合一次”。
    if r.effects.contains(&ReactionEffect::ExtraAction) {
        s.cost.per_round = Some(1);
    }
    s
}

/// 句式翻回反应表的一行：两个标签、消耗哪些、效果。
pub fn to_reaction(s: &Sentence) -> Option<(Tag, Tag, Vec<Tag>, Vec<ReactionEffect>)> {
    let (When::TagLanded, [Check::Pair { a, b }]) = (s.when, s.conds.as_slice()) else {
        return None;
    };
    let (Outcome::Consume { tags }, rest) = s.then.split_first().map(|(f, r)| (f.clone(), r))?
    else {
        return None;
    };
    let effects = rest
        .iter()
        .map(|o| {
            Some(match o {
                Outcome::Burst {
                    bp,
                    of: Of::MaxHp,
                    per: Per::ConsumedStack,
                    to: Rel::Main,
                } => ReactionEffect::Burst { bp_per_stack: *bp },
                Outcome::AddTag {
                    tag,
                    stacks,
                    to: Rel::Main,
                } => ReactionEffect::Apply {
                    tag: *tag,
                    stacks: *stacks,
                },
                Outcome::AddTag {
                    tag,
                    stacks,
                    to: Rel::OtherFoes,
                } => ReactionEffect::Spread {
                    tag: *tag,
                    stacks: *stacks,
                },
                Outcome::ExtraAction => ReactionEffect::ExtraAction,
                _ => return None,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((*a, *b, tags, effects))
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

// ---------------------------------------------------------------------------
// 设施和政策的守城部分
// ---------------------------------------------------------------------------

fn side_tags(tags: &[(Tag, i32)], who: Who) -> Option<Sentence> {
    if tags.is_empty() {
        return None;
    }
    Some(
        Sentence::new(
            When::Enter,
            who,
            tags.iter()
                .map(|(tag, stacks)| Outcome::AddTag {
                    tag: *tag,
                    stacks: *stacks,
                    to: Rel::Main,
                })
                .collect(),
        )
        .given(Check::Defending),
    )
}

/// 设施在守城里做的事：给守军的标签、给来犯的标签、接地、站在守军里时自己的效果、发给每个
/// 守军的效果。投入产出、相邻加成这些经济字段不在句式里。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FacilityDefense {
    pub side: Vec<Sentence>,
    /// 站在守军里时它自己带的。
    pub own: Vec<Sentence>,
    /// 发给每个守军的。
    pub lent: Vec<Sentence>,
}

pub fn of_facility(f: &FacilityDef) -> FacilityDefense {
    let mut d = FacilityDefense::default();
    d.side.extend(side_tags(&f.defender_tags, Who::Side));
    d.side.extend(side_tags(&f.enemy_tags, Who::Foes));
    if f.grounding != 0 {
        d.side.push(
            Sentence::new(
                When::Always,
                Who::Side,
                vec![Outcome::Rule(Switch::Grounding(f.grounding))],
            )
            .given(Check::Defending),
        );
    }
    if let Some(fx) = &f.fixture {
        d.own = fx.effects.iter().map(of_trait).collect();
        d.lent = fx.defender_effects.iter().map(of_trait).collect();
    }
    d
}

/// 政策在守城里做的事：给守军的标签、来潮强度。
pub fn of_policy(p: &PolicyDef) -> Vec<Sentence> {
    let mut out: Vec<Sentence> = side_tags(&p.defender_tags, Who::Side).into_iter().collect();
    if p.surge_bp != 0 {
        out.push(Sentence::new(
            When::Always,
            Who::Side,
            vec![Outcome::SurgeStrength { bp: p.surge_bp }],
        ));
    }
    out
}

#[cfg(test)]
fn tags_back(s: &Sentence, who: Who) -> Option<Vec<(Tag, i32)>> {
    if s.when != When::Enter || s.who != who || s.conds != [Check::Defending] {
        return None;
    }
    s.then
        .iter()
        .map(|o| match o {
            Outcome::AddTag {
                tag,
                stacks,
                to: Rel::Main,
            } => Some((*tag, *stacks)),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 读入时翻译好的整本
// ---------------------------------------------------------------------------

/// 全部内容翻译成的句式，按定义 id 取。
#[derive(Default)]
pub struct Book {
    pub skills: BTreeMap<String, Sentence>,
    /// 词条、装备、学说（三者的 id 不重名，`tests` 会拦）。
    pub effects: BTreeMap<String, Vec<Sentence>>,
    /// 反应表，顺序和内容文件一致（先写的先匹配）。
    pub reactions: Vec<Sentence>,
    pub facilities: BTreeMap<String, FacilityDefense>,
    pub policies: BTreeMap<String, Vec<Sentence>>,
    /// 职业、敌人、守军的默认指令。
    pub orders: BTreeMap<String, Vec<Order>>,
}

/// 内容读入后翻译一次。
pub fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(|| {
        let c = content();
        let mut b = Book::default();
        for (id, s) in &c.skills {
            b.skills.insert(id.clone(), of_skill(s));
        }
        let all = |fx: &[TraitEffect]| fx.iter().map(of_trait).collect::<Vec<_>>();
        for (id, t) in &c.traits {
            b.effects.insert(id.clone(), all(&t.effects));
        }
        for e in &c.equipment {
            b.effects.insert(e.id.clone(), all(&e.effects));
        }
        for d in &c.doctrines {
            b.effects.insert(d.id.clone(), all(&d.effects));
        }
        for r in &c.reactions {
            b.reactions.push(of_reaction(r));
        }
        for f in &c.facilities {
            b.facilities.insert(f.id.clone(), of_facility(f));
        }
        for p in &c.policies {
            b.policies.insert(p.id.clone(), of_policy(p));
        }
        for d in c.defs.values() {
            if let Some(super::defs::Orders::Listed(g)) = d.fighter.as_ref().map(|f| &f.orders) {
                b.orders
                    .insert(d.id.clone(), g.iter().map(of_gambit).collect());
            }
        }
        b
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_trait_effect_translates_and_comes_back() {
        let c = content();
        let mut n = 0;
        let groups = c
            .traits
            .values()
            .map(|t| (&t.id, &t.effects))
            .chain(c.equipment.iter().map(|e| (&e.id, &e.effects)))
            .chain(c.doctrines.iter().map(|d| (&d.id, &d.effects)));
        for (id, effects) in groups {
            for e in effects {
                assert_eq!(to_trait(&of_trait(e)).as_ref(), Some(e), "{id}");
                n += 1;
            }
            assert_eq!(book().effects[id].len(), effects.len(), "{id}");
        }
        for f in &c.facilities {
            if let Some(fx) = &f.fixture {
                for e in fx.effects.iter().chain(&fx.defender_effects) {
                    assert_eq!(to_trait(&of_trait(e)).as_ref(), Some(e), "{}", f.id);
                    n += 1;
                }
            }
        }
        assert!(n > 0);
    }

    #[test]
    fn effect_ids_do_not_repeat_across_tables() {
        let c = content();
        let n = c.traits.len() + c.equipment.len() + c.doctrines.len();
        assert_eq!(
            book().effects.len(),
            n,
            "a trait, item or doctrine shares an id"
        );
    }

    #[test]
    fn every_skill_translates_and_comes_back() {
        let c = content();
        for (id, s) in &c.skills {
            assert!(
                s.kind == SkillKind::Active || s.trigger.is_some(),
                "{id}: a passive skill with no trigger never fires"
            );
            // 主动技能上的触发时机没有意义，内容里也不写。
            assert!(
                s.kind == SkillKind::Passive || s.trigger.is_none(),
                "{id}: an active skill carries a trigger"
            );
            assert_eq!(
                to_skill(&of_skill(s)),
                Some(SkillShape::of(s)),
                "skill {id}"
            );
        }
        assert_eq!(book().skills.len(), c.skills.len());
    }

    #[test]
    fn every_reaction_translates_and_comes_back() {
        let c = content();
        assert!(!c.reactions.is_empty());
        for r in &c.reactions {
            let back = to_reaction(&of_reaction(r));
            assert_eq!(
                back,
                Some((r.a, r.b, r.consume.clone(), r.effects.clone())),
                "{}",
                r.id
            );
        }
    }

    #[test]
    fn every_listed_order_translates_and_comes_back() {
        let c = content();
        let mut n = 0;
        for d in c.defs.values() {
            let Some(f) = &d.fighter else { continue };
            if let super::super::defs::Orders::Listed(gs) = &f.orders {
                for g in gs {
                    assert_eq!(to_gambit(&of_gambit(g)).as_ref(), Some(g), "{}", d.id);
                    n += 1;
                }
            }
        }
        assert!(n > 0);
    }

    #[test]
    fn the_defence_side_of_facilities_and_policies_translates() {
        let c = content();
        let mut seen = 0;
        for f in &c.facilities {
            let d = of_facility(f);
            let tags = |who| -> Vec<(Tag, i32)> {
                d.side
                    .iter()
                    .filter_map(|s| tags_back(s, who))
                    .flatten()
                    .collect()
            };
            assert_eq!(tags(Who::Side), f.defender_tags, "{}", f.id);
            assert_eq!(tags(Who::Foes), f.enemy_tags, "{}", f.id);
            let grounding: i32 = d
                .side
                .iter()
                .flat_map(|s| &s.then)
                .map(|o| match o {
                    Outcome::Rule(Switch::Grounding(n)) => *n,
                    _ => 0,
                })
                .sum();
            assert_eq!(grounding, f.grounding, "{}", f.id);
            let (own, lent) = f
                .fixture
                .as_ref()
                .map(|fx| (fx.effects.len(), fx.defender_effects.len()))
                .unwrap_or((0, 0));
            assert_eq!((d.own.len(), d.lent.len()), (own, lent), "{}", f.id);
            seen += d.side.len() + own + lent;
        }
        for p in &c.policies {
            let s = of_policy(p);
            let tags: Vec<(Tag, i32)> = s
                .iter()
                .filter_map(|s| tags_back(s, Who::Side))
                .flatten()
                .collect();
            assert_eq!(tags, p.defender_tags, "{}", p.id);
            let surge: i32 = s
                .iter()
                .flat_map(|s| &s.then)
                .map(|o| match o {
                    Outcome::SurgeStrength { bp } => *bp,
                    _ => 0,
                })
                .sum();
            assert_eq!(surge, p.surge_bp, "{}", p.id);
            seen += s.len();
        }
        assert!(seen > 0);
    }
}
