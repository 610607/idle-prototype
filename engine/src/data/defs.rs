//! 定义表：职业、敌人、设施、装备、学说、政策，以及民兵和总部守卫，读入时各自转成一份
//! [`EntityDef`]，进同一张按 id 查的表（docs/design-v2-refactor.md，B1）。
//!
//! 队员的职业、敌人、守军是同一个角色格式（`CharDef`，#378），用 [`of_char`] 进表；设施、装备
//! 这些旧的定义结构暂时都还在，机制层大多仍读它们；这张表是将来
//! 实体（`kernel::entity`）的 `def` 指向的地方。一个定义有哪些接口块，决定了这种东西能做什么：
//! 能出战的有 `fighter`，能放进格子槽的有 `placeable`，能装到别人身上的有 `fitting`……
//! 代码问“有没有这个块”或“带不带这个类别标签”，不问“是哪一种”。
//!
//! 还没有读者的块（`mover`、`passable`、`scoring`）先是空的结构，不往里放没用到的东西。

use super::{
    BaseStats, DoctrineDef, EquipDef, FacilityDef, Gambit, PolicyDef, Resources, Row, Stat, Tag,
};
use crate::kernel::entity::DefId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 类别标签（定义的 `tags`）：这个定义算哪一类东西，容器收什么、军械给谁按它认，是字符串。
/// 标签表（`tags.json`）里的归属类标签是另一回事，在定义的 `origins` 里。
pub mod cat {
    /// 队员（职业）。
    pub const OPERATIVE: &str = "operative";
    /// 可行进：能进小队的队列、格子的驻守槽（自己带的，或从下面传上来的，`carry::admitted`）。
    pub const MOBILE: &str = "mobile";
    pub const ENEMY: &str = "enemy";
    pub const FACILITY: &str = "facility";
    pub const EQUIPMENT: &str = "equipment";
    pub const DOCTRINE: &str = "doctrine";
    pub const POLICY: &str = "policy";
    pub const HOUSING: &str = "housing";
    /// 建筑槽（可放置的东西放进去的那个槽）。
    pub const BUILDING: &str = "building";
    /// 不是队员的守军：街区民兵和总部守卫（军械的 `militia` 轨道给的就是它们）。
    pub const MILITIA: &str = "militia";
    /// NPC：不招募、不刷出、不守城的人（被救的人质等，#378）。
    pub const NPC: &str = "npc";
}

/// 默认指令（战术规则）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orders {
    /// 写在定义里的一串。
    Listed(Vec<Gambit>),
    /// 按技能生成（敌人：带“消耗某标签”的技能配“敌人有这个标签”的条件，见 `battle::enemy_spec`）。
    Auto,
}

/// 可出战：基础数值、默认指令。技能在定义的技能槽里（[`EntityDef::skills`]）。上场还是支援不写在
/// 这里：由拼战场的一方按它从哪个容器来定（`battle::report::Deploy`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FighterDef {
    pub row: Row,
    pub base: BaseStats,
    /// 攻击力按哪项属性换算（队员）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atk_stat: Option<Stat>,
    pub orders: Orders,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub start_tags: Vec<(Tag, i32)>,
    /// 生命和攻击另有来处的守军（民兵、总部守卫）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backing: Option<Backing>,
    /// 族：定义的效果里前几条是它所属的族的行为规则（战报里记成族的）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kin: Option<KinRules>,
}

/// 一个能出战的东西所属的族，和它的效果里前几条是族的行为规则。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KinRules {
    pub id: String,
    pub rules: usize,
}

/// 守军的生命和攻击从哪来（数字在 `balance.json`）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backing {
    /// 按身后的民兵人数算。
    Workers,
    /// 固定的一份（总部的岗）。
    Post,
}

/// 可放置：能放进什么槽。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Placeable {
    pub slot: String,
}

/// 可装配：能装到别人的槽里，宿主那边的槽声明收不收它（[`SlotDef::takes`]）。不装的时候待在
/// 哪（装备在库房、学说在学说栏）由那些容器按类别标签认，不是这一块的事。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fitting {}

/// 可转化：经济上的投入产出（保持设施现有的字段）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Converter {
    pub profession: Option<String>,
    pub jobs: i32,
    pub power: i32,
    pub supply: i32,
    pub cost: Resources,
    pub output: BTreeMap<String, i32>,
}

/// 槽的种类。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    /// 主动技：下指令才用的技能。
    Active,
    /// 反应技：自己触发的技能（被动）。
    Reactive,
    /// 装备：装进来的东西。
    Gear,
}

/// 一个槽收什么。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Takes {
    /// 技能 id（槽的内容就是技能）。
    Skill,
    /// 定义上有“可装配”块的东西。
    Fitting,
}

/// 有槽位：一组槽的声明——种类、几个、收什么、默认装着什么。
///
/// 技能槽的内容是技能 id，由定义给出（现在玩家不能换）；装备槽的内容是实体，开局是空的，放在
/// 宿主名下的容器里（`mech/query.rs` 按 `count` 开槽）。一个定义的技能按槽的先后、槽内的先后
/// 排，就是它原来写的技能顺序。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SlotDef {
    pub kind: SlotKind,
    pub count: u32,
    pub takes: Takes,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub content: Vec<String>,
}

impl SlotDef {
    /// `n` gear slots, empty.
    pub fn gear(n: u32) -> SlotDef {
        SlotDef {
            kind: SlotKind::Gear,
            count: n,
            takes: Takes::Fitting,
            content: vec![],
        }
    }

    pub fn is_skill(&self) -> bool {
        self.takes == Takes::Skill
    }

    /// Whether a thing of definition `item` may go in this slot.
    pub fn takes(&self, item: &EntityDef) -> bool {
        match self.takes {
            Takes::Skill => false,
            Takes::Fitting => item.fitting.is_some(),
        }
    }
}

/// A skill list as skill slots, one slot per run of skills of the same kind (`reactive` tells
/// which), so the slots read back in the listed order: active skills then reactive ones for every
/// list in the content, but a list that mixes them keeps its order too.
fn skill_slots(ids: &[String], reactive: &dyn Fn(&str) -> bool) -> Vec<SlotDef> {
    let mut out: Vec<SlotDef> = Vec::new();
    for id in ids {
        let kind = if reactive(id) {
            SlotKind::Reactive
        } else {
            SlotKind::Active
        };
        match out.last_mut() {
            Some(s) if s.kind == kind => {
                s.count += 1;
                s.content.push(id.clone());
            }
            _ => out.push(SlotDef {
                kind,
                count: 1,
                takes: Takes::Skill,
                content: vec![id.clone()],
            }),
        }
    }
    out
}

/// 角色块（#378）：队员、NPC、敌人、守军都有。没有人物块（招募来的人才有，属性是掷出来的）
/// 的角色，属性和特质就按这里写的算（`mech::attrs` 第 2、3 步）；有人物块的读人物块。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CharBlock {
    /// 固定的九项属性（按属性写，没写的项是平均值）；整个不写就不算第 2 步。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stats: BTreeMap<super::Stat, i32>,
    /// 固定特质。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub traits: Vec<String>,
    /// 角色标签：职业、性格、爱好、行为、阵营（`tags.json` 写了 `of` 的）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<super::Tag>,
    /// 参战条件（自己写的、性格带的或默认的，读入时已经定好）。读法在 `rules::sides::joins`。
    pub join: super::grammar::sides::Join,
}

impl CharBlock {
    /// 有没有自己的属性或特质（没有的话管线和以前一样只看定义的基础数值）。
    pub fn is_plain(&self) -> bool {
        self.stats.is_empty() && self.traits.is_empty()
    }
}

/// 可行进。还没有读者。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Mover {}

/// 可经过。还没有读者。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Passable {}

/// 计分。还没有读者（分数的权重在 `balance.score`）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Scoring {}

/// 一种东西的定义。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntityDef {
    pub id: DefId,
    /// 图标 id（`icons/pixel/<icon>.txt`）；政策没有图标，是空的。
    pub icon: String,
    /// 类别标签（[`cat`]）。
    pub tags: Vec<String>,
    /// 归属类标签（`tags.json` 里族是 `origin` 的）：这种东西的出身，放到哪都带着。现在只有
    /// 设施有。
    pub origins: Vec<Tag>,
    pub placeable: Option<Placeable>,
    pub fighter: Option<FighterDef>,
    /// 角色块：职业、敌人、守军（以后的 NPC）都有。
    pub character: Option<CharBlock>,
    pub mover: Option<Mover>,
    pub passable: Option<Passable>,
    pub fitting: Option<Fitting>,
    pub converter: Option<Converter>,
    pub slots: Vec<SlotDef>,
    pub scoring: Option<Scoring>,
    /// 这个东西带的效果（句式）。
    pub effects: Vec<super::sentence::Sentence>,
    /// 给出（[`Give`]）：它让别的东西也带上什么、往哪传。没写的都不传。
    pub gives: Vec<Give>,
}

/// 给出：一样东西（[`Gift`]）往哪传（[`Toward`]）。常驻：来源在那里，目标就带着，不存；不带
/// 条件。传多远只从来源数，收到的不再转传（`mech::carry`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Give {
    pub give: Gift,
    pub to: Toward,
}

/// 给什么。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Gift {
    /// 一个类别标签（`{"cat": "glow"}`）。
    Cat(String),
    /// 几层状态标签（`{"stacks": ["shock", 2]}`）：开打时抄进战斗。
    Stacks(Tag, i32),
    /// 一条无消耗、不带条件的被动句式（`{"passive": {…}}`）。同一条从几处给来只算一次。
    Passive(super::sentence::Sentence),
}

/// 传几层：几步，或到头（`"end"`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Reach {
    Steps(u8),
    End(End),
}

/// [`Reach::End`] 的写法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    End,
}

impl Reach {
    /// 走 `d` 步还在范围里。
    pub fn covers(self, d: u8) -> bool {
        match self {
            Reach::Steps(n) => d <= n,
            Reach::End(_) => true,
        }
    }
}

/// 往哪传。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Toward {
    /// 向上：所在容器的主人，再往上，几层（`{"up": 1}`、`{"up": "end"}`）。路过的每一层都得到。
    Up(Reach),
    /// 向下：从自己（或往上 `from` 层的那一个）名下的容器往下，几层。
    Down(Down),
    /// 同层：同一个容器里的其他东西。
    Peers(PeerPick),
    /// 空间上：相邻格、几格之内、经过者。（这一步只定数据的样子，还没有执行。）
    Space(Space),
    /// 对手：这场战斗对面的队列，开打时才确定，再向下几层（现在只有一层：每个敌人，每一波）。
    /// 来源管得着的战斗：它所在容器的主人名下打的每一场（条令在组织名下：组织的每一场）。
    Foes(Foes),
    /// 这一方的全体（战斗里：连槽里带来的，一层层往下），可限带某类别标签（`"with": "living"`
    /// 是全体我方活体）。只在战斗里的动词用（`transfer` 的 `to`），常驻的给出不用。
    Side(Kin),
}

/// [`Toward::Side`] 的限定。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<String>,
}

/// 向下传的范围和限定。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Down {
    /// 从哪一个往下：自己是 0，所在容器的主人是 1……（条令从组织往下：1）。
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub from: u8,
    pub n: Reach,
    /// 只给待在这种槽里的。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<SlotKind>,
    /// 只给带这个类别标签的。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<String>,
    /// 只给能上场出战的（有“可出战”块、出战方式是上场）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fighters: bool,
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// 同层怎么挑。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerPick {
    /// 每一个。
    All,
    /// 挨着站的（队列里同列前后、同排左右）。
    Adjacent,
    /// 同一列的。
    SameColumn,
}

/// 空间上怎么传（第 6 步执行）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Space {
    Adjacent,
    Within(u8),
    Passing,
    /// 本街区（`"district"`）：给的一方所在的街区（建筑：它那一格的街区）。读的是反应表里
    /// “本街区”场合的行。
    District,
}

/// 给对手：对面的队列，再向下几层（1：每个敌人）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Foes {
    #[serde(default)]
    pub down: u8,
}

impl Give {
    /// 数据上的毛病（读内容时查）。
    pub fn problems(&self) -> Vec<String> {
        let mut errs = Vec::new();
        match &self.give {
            Gift::Stacks(t, n) => {
                if *n <= 0 || !t.is_state() || t.def().backed_by.is_some() {
                    errs.push("gives: stacks are a stacking state tag and at least one".into());
                }
            }
            // The giving has no condition (5.4 rule 5: nothing in `Give` says when); the passive
            // keeps its own moment and test, as it would on its holder.
            Gift::Passive(s) => {
                // 无消耗: no points spent (a limit per round is not a cost).
                if s.cost.ap != 0 || s.cost.pp != 0 || s.when == super::sentence::When::Ordered {
                    errs.push("gives: only a passive that costs nothing is given".into());
                }
            }
            Gift::Cat(c) => {
                if c.is_empty() {
                    errs.push("gives: name the category tag".into());
                }
            }
        }
        if matches!(self.to, Toward::Side(_)) {
            errs.push("gives: a whole side is for what is done in a fight, not for giving".into());
        }
        if let Toward::Foes(f) = &self.to {
            if f.down != 1 {
                errs.push("gives: to the foes goes one level down (each foe) for now".into());
            }
        }
        errs
    }

    /// 给出的是一条被动时，是哪一条。
    pub fn passive(&self) -> Option<&super::sentence::Sentence> {
        match &self.give {
            Gift::Passive(s) => Some(s),
            _ => None,
        }
    }

    /// “向下到头”：给到它下面的每一层（内容表里单列，便于审）。
    pub fn all_the_way_down(&self) -> bool {
        matches!(&self.to, Toward::Down(d) if matches!(d.n, Reach::End(_)))
    }
}

impl EntityDef {
    fn new(id: &str, icon: &str, tags: Vec<String>) -> Self {
        EntityDef {
            id: id.to_string(),
            icon: icon.to_string(),
            tags,
            origins: vec![],
            placeable: None,
            fighter: None,
            character: None,
            mover: None,
            passable: None,
            fitting: None,
            converter: None,
            slots: vec![],
            scoring: None,
            effects: vec![],
            gives: vec![],
        }
    }

    /// Take on the interface blocks of another definition of the same id (its tags too); a block
    /// both have stays as it is here.
    fn absorb(&mut self, other: EntityDef) {
        for tag in other.tags {
            if !self.has_tag(&tag) {
                self.tags.push(tag);
            }
        }
        for tag in other.origins {
            if !self.origins.contains(&tag) {
                self.origins.push(tag);
            }
        }
        self.placeable = self.placeable.take().or(other.placeable);
        // Skill slots go with the fighter block they were declared beside.
        let (skills, rest): (Vec<SlotDef>, Vec<SlotDef>) =
            other.slots.into_iter().partition(SlotDef::is_skill);
        if self.fighter.is_none() {
            self.slots.extend(skills);
        }
        self.slots.extend(rest);
        self.gives.extend(other.gives);
        self.fighter = self.fighter.take().or(other.fighter);
        self.character = self.character.take().or(other.character);
        self.mover = self.mover.take().or(other.mover);
        self.passable = self.passable.take().or(other.passable);
        self.fitting = self.fitting.take().or(other.fitting);
        self.converter = self.converter.take().or(other.converter);
        self.scoring = self.scoring.take().or(other.scoring);
        self.effects.extend(other.effects);
    }

    /// More category tags and effects for this definition (a test overlay's extras).
    pub(super) fn extend(
        &mut self,
        tags: &[String],
        effects: &[super::sentence::Sentence],
        gives: &[Give],
    ) {
        for tag in tags {
            if !self.has_tag(tag) {
                self.tags.push(tag.clone());
            }
        }
        self.effects.extend(effects.iter().cloned());
        self.gives.extend(gives.iter().cloned());
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    /// The passives it gives away, in the order written (what it does for whoever it reaches;
    /// `mech::carry` says who that is).
    pub fn given_passives(&self) -> impl Iterator<Item = &super::sentence::Sentence> {
        self.gives.iter().filter_map(Give::passive)
    }

    /// Its own skills: the content of its skill slots, slot by slot. What it gets from things
    /// fitted to it is `mech::attrs::skills_of`.
    pub fn skills(&self) -> impl Iterator<Item = &String> {
        self.slots
            .iter()
            .filter(|s| s.is_skill())
            .flat_map(|s| &s.content)
    }

    /// How many gear slots it declares (0: nothing can be fitted to it).
    pub fn gear_slots(&self) -> u32 {
        self.slots
            .iter()
            .filter(|s| s.kind == SlotKind::Gear)
            .map(|s| s.count)
            .sum()
    }

    /// 范围光环: how many steps around it gives the category tag (or plot mark) `name`
    /// (`{"give": {"cat": name}, "to": {"space": {"within": n}}}`); `None`: it does not.
    pub fn gives_around(&self, name: &str) -> Option<u8> {
        self.gives.iter().find_map(|g| match (&g.give, &g.to) {
            (Gift::Cat(c), Toward::Space(Space::Within(n))) if c == name => Some(*n),
            _ => None,
        })
    }

    /// Whether a thing of definition `item` fits one of its gear slots.
    pub fn takes_gear(&self, item: &EntityDef) -> bool {
        self.slots
            .iter()
            .any(|s| s.kind == SlotKind::Gear && s.takes(item))
    }

    /// The fighter block (panics for a definition without one: a caller that fields it knows).
    pub fn fighter(&self) -> &FighterDef {
        self.fighter
            .as_ref()
            .unwrap_or_else(|| panic!("definition {} cannot fight", self.id))
    }
}

/// 民兵和总部守卫（`content/characters.json` 里带 `backing` 的）：不是队员的守军，和队员、敌人同一个角色格式
/// （[`super::CharDef`]）。名字随人数变，在代码里拼；生命和攻击来自 `balance.json`（民兵还按
/// 人数加），这里的 `base.hp`、`base.atk` 不用。
pub type DefenderDef = super::CharDef;

fn tags(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// 一个角色定义（[`super::CharDef`]：职业、敌人、守军）进定义表的样子。类别标签看它带哪些
/// 规则：有招募规则（`side`）是队员（可行进，带一个装备槽），有出现规则（`terrain`）是敌人，
/// 有守军来处（`backing`）是民兵；再加定义自己写的类别标签。指令写了就照写的，没写按技能生成。
///
/// `reactive` tells a skill that triggers on its own from one used on orders (by skill id).
pub fn of_char(c: &super::CharDef, reactive: &dyn Fn(&str) -> bool) -> EntityDef {
    let mut t: Vec<String> = Vec::new();
    if !c.side.is_empty() {
        t.extend(tags(&[cat::OPERATIVE, &c.side, cat::MOBILE]));
    }
    if !c.terrain.is_empty() {
        t.extend(tags(&[cat::ENEMY, &c.terrain]));
    }
    if c.backing.is_some() && !c.tags.iter().any(|x| x == cat::MILITIA) {
        t.push(cat::MILITIA.into());
    }
    if c.role() == Some(super::Role::Npc) {
        t.push(cat::NPC.into());
    }
    let mut d = EntityDef::new(&c.id, &c.icon, t);
    for t in &c.tags {
        if !d.has_tag(t) {
            d.tags.push(t.clone());
        }
    }
    d.gives = c.gives.clone();
    d.fighter = Some(FighterDef {
        row: c.row,
        base: c.base.clone(),
        atk_stat: c.atk_stat,
        orders: if c.gambits.is_empty() {
            Orders::Auto
        } else {
            Orders::Listed(c.gambits.clone())
        },
        start_tags: c.start_tags.clone(),
        backing: c.backing,
        kin: c.kin.as_ref().map(|k| KinRules {
            id: k.clone(),
            rules: c.kin_effects.len(),
        }),
    });
    d.character = Some(CharBlock {
        stats: c.stats.clone(),
        traits: c.fixed_traits.clone(),
        labels: c.labels.clone(),
        join: c.joins(),
    });
    d.slots = skill_slots(&c.skills, reactive);
    // 人人一个装备槽（#378 放开给所有角色）。
    d.slots.push(SlotDef::gear(1));
    d.fitting = c.fitting.clone();
    d.effects = c.rules().map(|(_, s)| s.clone()).collect();
    d
}

pub fn of_facility(f: &FacilityDef, reactive: &dyn Fn(&str) -> bool) -> EntityDef {
    let kind = serde_json::to_value(f.kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    let mut d = EntityDef::new(&f.id, &f.icon, vec![cat::FACILITY.into(), kind]);
    d.gives = f.gives.clone();
    d.origins = f.tags.clone();
    d.placeable = Some(Placeable {
        slot: cat::BUILDING.into(),
    });
    d.converter = Some(Converter {
        profession: f.profession.clone(),
        jobs: f.jobs,
        power: f.power,
        supply: f.supply,
        cost: f.cost.clone(),
        output: f.output.clone(),
    });
    if let Some(fx) = &f.fixture {
        // A fixture with a skill of its own to use (not only answers) takes a turn every round,
        // after everyone else (speed 0); one with answers only never does.
        let acts = fx.skills.iter().any(|s| !reactive(s));
        d.fighter = Some(FighterDef {
            row: Row::Back,
            base: BaseStats {
                hp: 1,
                atk: fx.atk,
                def: 0,
                spd: 0,
                ap: acts as i32,
                pp: 1,
            },
            atk_stat: None,
            orders: if acts {
                Orders::Auto
            } else {
                Orders::Listed(vec![])
            },
            start_tags: vec![],
            backing: None,
            kin: None,
        });
        d.slots = skill_slots(&fx.skills, reactive);
        d.effects = fx.effects.clone();
    }
    d.slots.extend(f.slots.iter().cloned());
    d
}

/// 住宅：一个建筑定义，只有“可放置”一个接口（图标就是格子自己的，这里不给）。
pub fn housing() -> EntityDef {
    let mut d = EntityDef::new(crate::data::hooks::HOUSING, "", vec![cat::HOUSING.into()]);
    d.placeable = Some(Placeable {
        slot: cat::BUILDING.into(),
    });
    d
}

pub fn of_equip(e: &EquipDef, reactive: &dyn Fn(&str) -> bool) -> EntityDef {
    let mut d = EntityDef::new(&e.id, &e.icon, tags(&[cat::EQUIPMENT]));
    d.fitting = Some(Fitting {});
    d.slots = skill_slots(&e.skills, reactive);
    // What it does is given to its host, one level up (默认不给: only what is written passes).
    d.gives = e
        .effects
        .iter()
        .map(|s| Give {
            give: Gift::Passive(s.clone()),
            to: Toward::Up(Reach::Steps(1)),
        })
        .chain(e.gives.iter().cloned())
        .collect();
    d
}

pub fn of_doctrine(x: &DoctrineDef) -> EntityDef {
    let mut d = EntityDef::new(&x.id, &x.icon, tags(&[cat::DOCTRINE]));
    // 学说挂在组织上：给组织名下每一个能上场出战的（挪到小队是阶段 4 的事）。
    d.fitting = Some(Fitting {});
    d.gives = x
        .effects
        .iter()
        .map(|s| Give {
            give: Gift::Passive(s.clone()),
            to: Toward::Down(Down {
                from: 1,
                n: Reach::End(End::End),
                slot: None,
                with: None,
                fighters: true,
            }),
        })
        .chain(x.gives.iter().cloned())
        .collect();
    d
}

pub fn of_policy(p: &PolicyDef) -> EntityDef {
    let mut d = EntityDef::new(&p.id, "", tags(&[cat::POLICY]));
    d.gives = p.gives.clone();
    d.fitting = Some(Fitting {});
    d
}

/// The one table, keyed by id. Ids are unique across kinds today; a clash would be kept under
/// `<kind>:<id>` and reported in `clashes` (content validation fails on it).
///
/// An id in `shared` may come from several kinds on purpose (a test overlay's probe that is both
/// a class and a facility): those become one definition carrying every interface block.
pub fn table(defs: impl IntoIterator<Item = (&'static str, EntityDef)>, shared: &[DefId]) -> Table {
    let mut t = Table::default();
    for (kind, d) in defs {
        if shared.contains(&d.id) {
            match t.by_id.get_mut(&d.id) {
                Some(have) => have.absorb(d),
                None => {
                    t.by_id.insert(d.id.clone(), d);
                }
            }
        } else if t.by_id.contains_key(&d.id) {
            t.clashes
                .push(format!("definition id {} is used twice ({kind})", d.id));
            let key = format!("{kind}:{}", d.id);
            t.by_id.insert(key, d);
        } else {
            t.by_id.insert(d.id.clone(), d);
        }
    }
    t
}

#[derive(Default)]
pub struct Table {
    pub by_id: BTreeMap<DefId, EntityDef>,
    pub clashes: Vec<String>,
}

/// 按 id 查的内容表：按键排好（遍历顺序和按键排序的表一样），另带一张散列索引。机制层每一刻要按
/// id 取成千上万次定义、技能，有序表每次要比七八次字符串（采样里约占一成半的时间），散列只算一次
/// 散列再比一次。
#[derive(Clone, Debug)]
pub struct IdTable<T> {
    keys: Vec<String>,
    items: Vec<T>,
    index: std::collections::HashMap<String, u32, FastHash>,
}

/// 定义表（键一般就是定义 id；两种东西用了同一个 id 时，后来的那个键带了种类前缀）。
pub type DefTable = IdTable<EntityDef>;

impl<T> Default for IdTable<T> {
    fn default() -> Self {
        IdTable {
            keys: Vec::new(),
            items: Vec::new(),
            index: Default::default(),
        }
    }
}

impl<T> IdTable<T> {
    pub fn get(&self, key: &str) -> Option<&T> {
        self.index.get(key).map(|&i| &self.items[i as usize])
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 全部，按键排序。
    pub fn values(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    /// 全部，按键排序（改值不改键，索引照旧有效）。
    pub fn values_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.items.iter_mut()
    }

    /// （键，值），按键排序。
    pub fn iter(&self) -> std::iter::Zip<std::slice::Iter<'_, String>, std::slice::Iter<'_, T>> {
        self.into_iter()
    }

    pub fn keys(&self) -> std::slice::Iter<'_, String> {
        self.keys.iter()
    }
}

impl<T> From<BTreeMap<String, T>> for IdTable<T> {
    fn from(m: BTreeMap<String, T>) -> Self {
        let (keys, items): (Vec<String>, Vec<T>) = m.into_iter().unzip();
        let index = keys
            .iter()
            .enumerate()
            .map(|(i, k)| (k.clone(), i as u32))
            .collect();
        IdTable { keys, items, index }
    }
}

impl<T> FromIterator<(String, T)> for IdTable<T> {
    fn from_iter<I: IntoIterator<Item = (String, T)>>(it: I) -> Self {
        it.into_iter().collect::<BTreeMap<String, T>>().into()
    }
}

impl<'a, T> IntoIterator for &'a IdTable<T> {
    type Item = (&'a String, &'a T);
    type IntoIter = std::iter::Zip<std::slice::Iter<'a, String>, std::slice::Iter<'a, T>>;
    fn into_iter(self) -> Self::IntoIter {
        self.keys.iter().zip(&self.items)
    }
}

impl<T> std::ops::Index<&str> for IdTable<T> {
    type Output = T;
    fn index(&self, key: &str) -> &T {
        self.get(key).unwrap_or_else(|| panic!("no entry {key}"))
    }
}

impl<T> std::ops::Index<&String> for IdTable<T> {
    type Output = T;
    fn index(&self, key: &String) -> &T {
        &self[key.as_str()]
    }
}

/// 定义表索引用的散列（rustc 的 FxHash 那种乘-移位：不防碰撞攻击，键是内容里的 id，用不着）。
#[derive(Clone, Copy, Debug, Default)]
pub struct FastHash;

impl std::hash::BuildHasher for FastHash {
    type Hasher = FastHasher;
    fn build_hasher(&self) -> FastHasher {
        FastHasher(0)
    }
}

pub struct FastHasher(u64);

impl FastHasher {
    #[inline]
    fn add(&mut self, w: u64) {
        self.0 = (self.0.rotate_left(5) ^ w).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

impl std::hash::Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for c in &mut chunks {
            self.add(u64::from_le_bytes(c.try_into().unwrap()));
        }
        let rest = chunks.remainder();
        if !rest.is_empty() {
            let mut b = [0u8; 8];
            b[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(b));
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(i as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}
