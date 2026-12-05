//! 动词和动词登记表（docs/design-v2-decouple.md“第二阶段”R6，“R6 记录”）。
//!
//! 句式的“做什么”（`sentence::Sentence` 的 `do`）是一串**步**，每一步是一个动词加它的参数：
//!
//! ```json
//! {"verb": "add", "q": "stacks", "tag": "shock", "n": 2}
//! ```
//!
//! 动词分两半，都列在 [`VERBS`] 里（名字、是哪一半、句式触发时执行还是常驻被读）：
//!
//! - **通用动词**（规则层）：不认识具体玩法的动作——对一个量加减（`add`，量是 R5 的
//!   `condition::Qty`）、把一个量设成多少（`set`）、把事件里的标签转成另一个（`convert`）、
//!   直接扣血（`hurt`）、治疗（`heal`）、发一个事件（`emit`）、把标签层数转给别人（`transfer`）、
//!   常驻的修正（`modify`）、规则开关（`switch`）。
//! - **游戏层登记的动词**：这个游戏独有的复杂动作——走命中、防御、增伤管线的一击（`damage`）、
//!   替队友挡刀（`guard`）、再行动一次（`extra_action`）、扩散（`spread`）、增幅（`amplify`）、
//!   离场（`leave`）、交换位置（`swap`）、打断（`interrupt`）、把引出它的反应再打一次（`echo`）。
//!
//! 读内容时就把名字换成枚举（serde 按 `verb` 认），参数多了、少了、搭配不对都报错
//! （[`Outcome::problems`]）。执行的地方按 [`Outcome::verb`] 的下标查执行函数的表（战斗里是
//! `battle/verbs.rs` 的 `RUN`），热循环里不查名字。
//!
//! 登记表一行的格式（[`VerbSpec`]）和动词要满足的接口（`grammar::Verb`）是数据层的通用部分
//! （`data::grammar::verb`，R8）；按下标执行的表是规则层的 `rules::verb`。这里是这个游戏登记的
//! 动词：通用的八个的参数（量、标签、`of`、`per`、`to`）也是这个游戏的写法。
//!
//! 修正（`modify` 的 `what`）和开关（`switch` 的 `rule`）的种类也是游戏层登记的清单
//! （[`Modifier`]、[`Switch`]）：它们不执行，由用到它的规则去读。

use super::condition::Qty;
pub use super::defs::Toward;
use super::event::EventKind;
use super::{RowId, Stat, Tag, TagBonus};
use serde::{Deserialize, Serialize};

pub use super::grammar::VerbSpec;

const fn general(name: &'static str, runs: bool) -> VerbSpec {
    VerbSpec::general(name, runs)
}

const fn game(name: &'static str) -> VerbSpec {
    VerbSpec::own(name)
}

/// 动词登记表：下标就是 [`Outcome::verb`]。顺序和 [`Outcome`] 的变体一样（测试拦着）。
pub const VERBS: [VerbSpec; 18] = [
    general("add", true),
    general("set", true),
    general("convert", true),
    general("hurt", true),
    general("heal", true),
    general("emit", true),
    general("transfer", true),
    general("modify", false),
    general("switch", false),
    game("damage"),
    game("guard"),
    game("extra_action"),
    game("spread"),
    game("amplify"),
    game("leave"),
    game("swap"),
    game("interrupt"),
    game("echo"),
];

/// 一步：一个动词和它的参数。读入时按 `verb` 认，参数由 [`Outcome::problems`] 再查一遍。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    // ---- 通用动词 ----
    /// 给对象的一个量加 `n`，或按 `of` 的万分比 `bp` 加（可以是负的）。能写的量：`stacks`
    /// （标签层数，`tag` 必写）、`pp`（反应点）、`shield`（护盾）、`hp`（血量：直接改，不过
    /// 护盾、不致死）、`def`（防御，这一场里一直算，不低于零）、`warden`（这一场的镇守度，一场
    /// 一个，不看 `to`）。`per` 是算几次。
    Add {
        q: Qty,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tag: Option<Tag>,
        #[serde(default, skip_serializing_if = "is_zero")]
        n: i32,
        #[serde(default, skip_serializing_if = "is_zero")]
        bp: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        of: Option<Of>,
        #[serde(default, skip_serializing_if = "Per::is_once")]
        per: Per,
        #[serde(default, skip_serializing_if = "Rel::is_main")]
        to: Rel,
    },
    /// 把对象的一个量设成多少：标签层数（`tags` 设成 `n`，降下来的层数算被消耗），或者护盾
    /// （`q: shield`，设成 `of` 的万分比 `bp`：补满一层护盾，多了也压回去）。
    Set {
        q: Qty,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<Tag>,
        #[serde(default, skip_serializing_if = "is_zero")]
        n: i32,
        #[serde(default, skip_serializing_if = "is_zero")]
        bp: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        of: Option<Of>,
    },
    /// 把事件里的那个标签（条件里点名的）转成 `n` 层另一个标签，落在事件的对象身上。
    Convert { to: Tag, n: i32 },
    /// 直接扣血，不看防御：`of` 的万分比 `bp`，`per` 算几次。
    Hurt {
        bp: i32,
        of: Of,
        #[serde(default, skip_serializing_if = "Per::is_once")]
        per: Per,
        #[serde(default, skip_serializing_if = "Rel::is_main")]
        to: Rel,
    },
    /// 治疗：`of` 的万分比 `bp`（`of: atk` 时可再按一项属性 `scale` 加成），`per` 算几次。
    Heal {
        bp: i32,
        of: Of,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<Stat>,
        #[serde(default, skip_serializing_if = "Per::is_once")]
        per: Per,
        #[serde(default, skip_serializing_if = "Rel::is_main")]
        to: Rel,
    },
    /// 发一个事件：发生在 `to` 身上、由句式的持有者引起（战斗里给反应技能听）。
    Emit {
        event: EventKind,
        #[serde(default, skip_serializing_if = "Rel::is_main")]
        to: Rel,
    },
    /// 把主对象身上的标签层数转给别人：移走（`mode: move`）还是复制（`copy`）；多少
    /// （`amount`：`excess` 事件里放不下的层数，`all` 全部，`{"fixed": n}`）；哪个标签（不写
    /// 是事件里的）；给谁（`to`，和给出的“往哪传”同一套写法，从主对象数：`{"peers": "all"}`
    /// 同一方站着的其他人，`"adjacent"`、`"same_column"` 挨着它、和它同一列的；`{"up": 1}`
    /// 它的宿主；`{"down": {"n": 1}}` 它槽里的；`{"side": {"with": "living"}}` 它这一方的
    /// 全体，连槽里的，可按类别标签筛），在里面挑这个标签最少的（同样少按默认的目标次序）；
    /// `skip_full` 已经满了的不挑；落下后还放不下的，`spill` 让它再溢（发它自己的“加过了上
    /// 限”），不写就丢掉。被转到的人不起反应表。
    Transfer {
        mode: TransferMode,
        amount: Amount,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tag: Option<Tag>,
        to: Toward,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        skip_full: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        spill: bool,
    },
    /// 常驻的修正。
    Modify(Modifier),
    /// 规则开关。
    Switch(Switch),
    // ---- 游戏层登记的 ----
    /// 一击：倍率、按哪项属性、消耗哪个标签、对带标签的加成，走命中、防御、增伤的管线。
    Damage {
        power: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        scale: Option<Stat>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        consume: Option<TagBonus>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bonus: Option<TagBonus>,
    },
    /// 代为承受。（空的结构体变体：这样写了多余的参数也会报错。）
    Guard {},
    /// 再动一次（每回合一次）。
    ExtraAction {},
    /// 主对象带着这个标签时，对方其余的人各挂一层。
    Spread { tag: Tag },
    /// 主对象身上已有的可叠加标签各加 `n` 层。
    Amplify { n: i32 },
    /// 离场：有计划的，或紧急的。
    Leave { planned: bool },
    /// 交换位置（地图上的定时句式）。
    Swap {},
    /// 打断：主对象跳过它的下一次行动（这一回合还没动就是这一回合的，否则是下一回合的）。
    Interrupt {},
    /// 再打一次：把引出这一行的那条反应（事件里落下的反应牌是它的名字）的效果再做一遍，不再
    /// 用掉标签（第二段反应“那一下效果加倍”）。
    Echo {},
}

/// 常驻的修正（`{"verb": "modify", "what": …}`）：由用到它的规则读，不执行。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case", deny_unknown_fields)]
pub enum Modifier {
    /// 自己出手的伤害，在算伤害的哪个阶段乘上 `bp`（`per` 算几次）。
    Damage {
        stage: Stage,
        bp: i32,
        #[serde(default, skip_serializing_if = "Per::is_once")]
        per: Per,
    },
    /// 这个标签每回合的伤害对自己打折。
    DotCut { tag: Tag, bp: i32 },
    /// 常驻的数值加成（进属性流水线）。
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
    /// 来潮强度的万分比（政策）。
    Surge { bp: i32 },
    /// 出征时多揭开几格。
    Reveal { n: i32 },
    // 城市里（反应表的同格、相邻、叠到门槛的行）
    /// 建筑产出的万分比；写了 `res` 的只改这一种资源的产出（本街区的行）。
    Output {
        bp: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        res: Option<crate::data::Res>,
    },
    /// 街区的信任。
    Trust { n: i32 },
    /// 街区民兵强度的万分比。
    Militia { bp: i32 },
    /// 街区人才积累的万分比（本街区的行）。
    Talent { bp: i32 },
}

/// 规则开关（`{"verb": "switch", "rule": …}`）：持有者在场就生效，由用到它的规则读。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case", deny_unknown_fields)]
pub enum Switch {
    // 战斗里（整队共用，持有者站着就生效）
    /// 余波：这一方打出的反应留下的反应牌多留一回合。
    Afterglow,
    /// 研究加的反应表的行（第二段反应，`dormant` 的战斗行）：这一方打出的反应读它。
    OpenRow {
        row: RowId,
    },
    /// 落到自己身上的这个标签先存着，转给下一个对象。
    Absorb {
        tag: Tag,
    },
    // 地图上（路线和驻扎读，战斗不读）
    CrossBarrier,
    FogWalk,
    SharedGarrison,
    /// 驻守时，所在街区更信任你。
    TrustGarrison,
    // 街区（反应表本街区的行）
    /// 共居：街区里挨着裂隙的民居不再降低信任，反而加（数在经济里，和裂隙邻接一起）。
    Cohabit,
    // 路过（反应表的路过行）
    /// 中途入库：这一趟到这里为止拿到的战利品先存进仓库，后面输了也不折。
    Bank,
    // 守城（反应表的守城行）
    /// 守住的话多拿一份残骸。
    Spoils,
}

/// 结果相对主对象再指的对象。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rel {
    #[default]
    Main,
    Own,
    Attacker,
    AllFoes,
    OtherFoes,
    AllAllies,
}

/// `transfer` 移走还是复制。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferMode {
    Move,
    Copy,
}

/// `transfer` 转多少层。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Amount {
    /// 事件里放不下的那些（“加过了上限”的数）。
    Excess,
    /// 主对象身上这个标签的全部层数。
    All,
    /// 固定几层（主对象身上不够就转它有的）。
    Fixed(i32),
}

/// 按比例的量是谁的什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    /// 收到的那个人的最大生命。
    MaxHp,
    /// 收到的那个人的防御。
    Def,
    /// 句式持有者的攻击。
    Atk,
    /// 事件里的那个数（`data::event::Event` 的 `n`，量是事件的 `q`，比如刚破掉的护盾）。
    Event,
}

/// 一份量算几次。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Per {
    #[default]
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

fn is_zero(v: &i32) -> bool {
    *v == 0
}

impl Per {
    pub fn is_once(&self) -> bool {
        *self == Per::Once
    }
}

impl Rel {
    pub fn is_main(&self) -> bool {
        *self == Rel::Main
    }
}

impl Outcome {
    /// 这一步的动词在 [`VERBS`] 里的下标。
    pub fn verb(&self) -> usize {
        match self {
            Outcome::Add { .. } => 0,
            Outcome::Set { .. } => 1,
            Outcome::Convert { .. } => 2,
            Outcome::Hurt { .. } => 3,
            Outcome::Heal { .. } => 4,
            Outcome::Emit { .. } => 5,
            Outcome::Transfer { .. } => 6,
            Outcome::Modify(_) => 7,
            Outcome::Switch(_) => 8,
            Outcome::Damage { .. } => 9,
            Outcome::Guard {} => 10,
            Outcome::ExtraAction {} => 11,
            Outcome::Spread { .. } => 12,
            Outcome::Amplify { .. } => 13,
            Outcome::Leave { .. } => 14,
            Outcome::Swap {} => 15,
            Outcome::Interrupt {} => 16,
            Outcome::Echo {} => 17,
        }
    }

    pub fn spec(&self) -> &'static VerbSpec {
        &VERBS[self.verb()]
    }

    /// 挂标签：`add` 标签层数（标签、层数、给谁）。
    pub fn tag_added(&self) -> Option<(Tag, i32, Rel)> {
        match self {
            Outcome::Add {
                q: Qty::Stacks,
                tag: Some(tag),
                n,
                to,
                ..
            } => Some((*tag, *n, *to)),
            _ => None,
        }
    }

    /// 参数搭配上的毛病（读内容时查；serde 已经拦下了没有的动词、多余和缺少的字段）。
    pub fn problems(&self) -> Vec<String> {
        let mut errs = Vec::new();
        let mut bad = |b: bool, msg: &str| {
            if b {
                errs.push(format!("{}: {msg}", self.spec().name));
            }
        };
        match self {
            Outcome::Add {
                q, tag, n, bp, of, ..
            } => {
                bad(
                    !q.writable(),
                    "this quantity cannot be changed by a sentence",
                );
                bad(
                    (*q == Qty::Stacks) != tag.is_some(),
                    "`tag` goes with `q: stacks` and only with it",
                );
                bad((*bp != 0) != of.is_some(), "`bp` and `of` come together");
                bad(
                    (*n != 0) == of.is_some(),
                    "write either `n` or `bp` with `of`",
                );
                bad(
                    of.is_some() && !matches!(q, Qty::Shield | Qty::Hp | Qty::Def),
                    "only `shield`, `hp` and `def` take a share of something",
                );
                bad(
                    (*q == Qty::Def) != (*of == Some(Of::Def)),
                    "`def` changes by a share of the defence (`of: def`), and only it does",
                );
            }
            Outcome::Set { q, tags, n, bp, of } => match q {
                Qty::Stacks => {
                    bad(tags.is_empty(), "name at least one tag");
                    bad(*n < 0, "`n` cannot be negative");
                    bad(
                        *bp != 0 || of.is_some(),
                        "tag stacks are set to `n`, not to a share",
                    );
                }
                Qty::Shield => {
                    bad(!tags.is_empty() || *n != 0, "a shield is set to a share");
                    bad(
                        *bp <= 0 || *of != Some(Of::MaxHp),
                        "a shield is set to `bp` of `max_hp`",
                    );
                }
                _ => bad(true, "only tag stacks and the shield can be set"),
            },
            Outcome::Hurt { of, .. } => bad(
                matches!(of, Of::Atk | Of::Def),
                "hurt takes `max_hp` or `event`",
            ),
            Outcome::Heal { of, scale, .. } => {
                bad(
                    matches!(of, Of::Event | Of::Def),
                    "heal takes `max_hp` or `atk`",
                );
                bad(
                    scale.is_some() && *of != Of::Atk,
                    "`scale` goes with `of: atk`",
                );
            }
            Outcome::Emit { event, .. } => bad(
                !matches!(
                    event,
                    EventKind::AllyTargeted
                        | EventKind::AllyHit
                        | EventKind::AllyLowHp
                        | EventKind::TagLanded
                        | EventKind::TagConsumed
                ),
                "only the battle events reaction skills answer can be sent",
            ),
            Outcome::Transfer {
                mode,
                amount,
                tag,
                to,
                ..
            } => {
                bad(
                    matches!(to, Toward::Space(_) | Toward::Foes(_)),
                    "a transfer goes to someone in this fight on this side",
                );
                bad(
                    *amount == Amount::Excess && tag.is_some(),
                    "`excess` is the event's tag: leave `tag` out",
                );
                bad(
                    *amount == Amount::Excess && *mode == TransferMode::Copy,
                    "`excess` never landed, so it can only be moved",
                );
                bad(
                    matches!(amount, Amount::Fixed(n) if *n <= 0),
                    "a fixed amount is at least one stack",
                );
                // (Whether it stacks, not a gauge's shadow, is checked with the content:
                // `data::validate`; the tag table is not read while content loads.)
                bad(
                    tag.is_some_and(|t| !t.is_state()),
                    "only state tags are transferred",
                );
            }
            _ => {}
        }
        errs
    }
}

impl super::grammar::Verb for Outcome {
    const SPECS: &'static [VerbSpec] = &VERBS;
    fn verb(&self) -> usize {
        Outcome::verb(self)
    }
}

/// 句式的 `do`：一串步，读入时逐步查参数。
pub mod steps {
    use super::Outcome;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &[Outcome], s: S) -> Result<S::Ok, S::Error> {
        v.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Outcome>, D::Error> {
        let v = Vec::<Outcome>::deserialize(d)?;
        let errs: Vec<String> = v.iter().flat_map(Outcome::problems).collect();
        if !errs.is_empty() {
            return Err(serde::de::Error::custom(errs.join("; ")));
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag() -> Tag {
        Tag::stacking().next().unwrap()
    }

    fn samples() -> Vec<Outcome> {
        vec![
            Outcome::Add {
                q: Qty::Stacks,
                tag: Some(tag()),
                n: 1,
                bp: 0,
                of: None,
                per: Per::Once,
                to: Rel::Main,
            },
            Outcome::Set {
                q: Qty::Stacks,
                tags: vec![tag()],
                n: 0,
                bp: 0,
                of: None,
            },
            Outcome::Convert { to: tag(), n: 1 },
            Outcome::Hurt {
                bp: 100,
                of: Of::MaxHp,
                per: Per::Once,
                to: Rel::Main,
            },
            Outcome::Heal {
                bp: 100,
                of: Of::MaxHp,
                scale: None,
                per: Per::Once,
                to: Rel::Own,
            },
            Outcome::Emit {
                event: EventKind::AllyHit,
                to: Rel::Main,
            },
            Outcome::Transfer {
                mode: TransferMode::Move,
                amount: Amount::Excess,
                tag: None,
                to: Toward::Peers(crate::data::defs::PeerPick::All),
                skip_full: true,
                spill: true,
            },
            Outcome::Modify(Modifier::Surge { bp: 100 }),
            Outcome::Switch(Switch::Afterglow),
            Outcome::Damage {
                power: 100,
                scale: None,
                consume: None,
                bonus: None,
            },
            Outcome::Guard {},
            Outcome::ExtraAction {},
            Outcome::Spread { tag: tag() },
            Outcome::Amplify { n: 1 },
            Outcome::Leave { planned: true },
            Outcome::Swap {},
            Outcome::Interrupt {},
            Outcome::Echo {},
        ]
    }

    /// 登记表的下标、名字和枚举的变体一一对上，每个动词都能来回。
    #[test]
    fn the_table_names_every_verb_in_order() {
        let all = samples();
        assert_eq!(all.len(), VERBS.len());
        for (i, o) in all.iter().enumerate() {
            assert_eq!(o.verb(), i);
            let json = serde_json::to_value(o).unwrap();
            assert_eq!(json["verb"], VERBS[i].name, "{json}");
            assert!(o.problems().is_empty(), "{json}: {:?}", o.problems());
            assert_eq!(&serde_json::from_value::<Outcome>(json).unwrap(), o);
        }
    }

    #[test]
    fn unknown_verbs_and_fields_and_bad_pairs_are_refused() {
        let parse = |s: &str| -> Result<Vec<Outcome>, String> {
            let mut de = serde_json::Deserializer::from_str(s);
            steps::deserialize(&mut de).map_err(|e| e.to_string())
        };
        assert!(parse(r#"[{"verb": "add", "q": "pp", "n": 1}]"#).is_ok());
        assert!(parse(r#"[{"verb": "explode"}]"#).is_err());
        assert!(parse(r#"[{"verb": "guard", "n": 1}]"#).is_err());
        assert!(parse(r#"[{"verb": "add", "q": "pp", "n": 1, "power": 3}]"#).is_err());
        assert!(parse(r#"[{"verb": "add", "q": "stacks", "n": 1}]"#).is_err());
        assert!(parse(r#"[{"verb": "add", "q": "tiles_owned", "n": 1}]"#).is_err());
        assert!(parse(r#"[{"verb": "add", "q": "shield", "bp": 100}]"#).is_err());
        assert!(parse(r#"[{"verb": "set", "q": "shield", "bp": 2000, "of": "max_hp"}]"#).is_ok());
        assert!(parse(r#"[{"verb": "set", "q": "shield", "n": 5}]"#).is_err());
        assert!(parse(r#"[{"verb": "set", "q": "hp", "n": 5}]"#).is_err());
        assert!(parse(r#"[{"verb": "modify", "what": "surge", "bp": 1, "x": 2}]"#).is_err());
        assert!(parse(r#"[{"verb": "switch", "rule": "nope"}]"#).is_err());
        assert!(parse(r#"[{"verb": "emit", "event": "clock"}]"#).is_err());
        let transfer = |rest: &str| {
            parse(&format!(
                r#"[{{"verb": "transfer", "to": {{"peers": "all"}}, {rest}}}]"#
            ))
        };
        assert!(transfer(r#""mode": "move", "amount": "excess""#).is_ok());
        assert!(transfer(r#""mode": "copy", "amount": "excess""#).is_err());
        assert!(transfer(r#""mode": "move", "amount": "excess", "tag": "shock""#).is_err());
        assert!(transfer(r#""mode": "copy", "amount": {"fixed": 2}, "tag": "shock""#).is_ok());
        assert!(transfer(r#""mode": "move", "amount": {"fixed": 0}, "tag": "shock""#).is_err());
    }
}
