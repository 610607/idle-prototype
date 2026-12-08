//! Content tables. The JSON files under `engine/content/` are embedded at compile time,
//! parsed once, and shared by every platform. Rules code reads these; UIs only see view models.

pub mod board;
pub mod condition;
pub mod counters;
pub mod defs;
pub mod event;
pub mod footprint;
pub mod grammar;
pub mod hooks;
pub mod maps;
pub mod missions;
pub mod refs;
pub mod res;
pub mod scene;
pub mod sentence;
pub mod skirmish;
pub mod start;
pub mod stat;
pub mod unlocks;
pub mod verb;
pub mod vocab;

pub use res::{Res, ResDef, ResRole, Resources};
pub use stat::{Stat, StatRole};

pub use board::board;

use sentence::{Check, Sentence, When};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// Core enums shared with the rules code
// ---------------------------------------------------------------------------

/// A tag: one line of `tags.json`. Which tags exist, which family each belongs to, how many
/// stacks they hold and what a stack does are all data (`TagDef`); adding a tag is one line there
/// and its text. Tags are numbered once, when the file is read: the state tags first, in file
/// order (the order every battle rule walks them in: resonance, amplify, releasing stored
/// charges), then the origin tags, in file order.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tag(u16);

/// 标签的族 (docs/design-v2-one-vocabulary.md): the two kinds of tag share one table and one
/// reaction table.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagFamily {
    /// 状态类: a condition something is in. It stacks, and reactions use it up.
    State,
    /// 反应牌: a reaction that just went off leaves one of these, named after it, on the target
    /// until the round ends (docs/design-v2-one-vocabulary.md“第 5 步”). It does not stack; rows
    /// of the reaction table can read it (第二段反应).
    Reaction,
    /// 归属类: where something comes from. It is never used up.
    Origin,
    /// 族（#456）：别的标签的上级（`parent`），本身不挂在谁身上。条件、动词里写族，说的是族下
    /// 任何一个（层数是族下合计）；反应表里写在族上的行展开到族下每个标签。
    Group,
}

impl TagFamily {
    /// Tag order: state tags, then reaction cards (both held on a fighter), then origin tags,
    /// then groups (so adding a group renumbers nothing).
    fn rank(self) -> u8 {
        match self {
            TagFamily::State => 0,
            TagFamily::Reaction => 1,
            TagFamily::Origin => 2,
            TagFamily::Group => 3,
        }
    }
}

/// 状态类标签在队员身上留多久（`tags.json` 的 `lasts`，docs/design-v2-one-vocabulary.md
/// “第 4 步”）。战斗里被用掉、被打掉的照旧当场没。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lasts {
    /// 只管这一趟：路过建筑给的，没用掉的留到下一场、再下一场，回到家清零。
    Trip,
    /// 一直带着：在会带标签的地图上（`MapDef::carry_tags`），一仗打完身上还有的或这一仗挨上的
    /// 记在队员身上，下一仗开局就挂着，回家也不清；路线经过医疗建筑、治疗、倒下才清
    /// （`mech::party`、`mech::medic`）。
    Always,
    /// 只到这一回合结束：反应牌（反应族必写这一种；持有「余波」开关的一方打出的多留一回合）。
    Round,
}

impl TagDef {
    /// 一直带着（[`Lasts::Always`]）。
    pub fn lingers(&self) -> bool {
        self.lasts == Some(Lasts::Always)
    }
}

/// The tag ids in tag order, how many of them are state tags, how many are held on a fighter
/// (state tags and reaction cards) and how many are not groups. Read from the embedded file on its own, since reading the rest
/// of the content already needs to turn tag ids into tags.
fn tag_ids() -> &'static (Vec<String>, usize, usize, usize) {
    static IDS: OnceLock<(Vec<String>, usize, usize, usize)> = OnceLock::new();
    IDS.get_or_init(|| {
        #[derive(Deserialize)]
        struct Line {
            id: String,
            family: TagFamily,
        }
        let mut lines: Vec<Line> = parse("tags.json");
        assert!(
            lines.len() <= u16::MAX as usize,
            "tags.json: a tag is numbered by its line"
        );
        // Stable: within a family the file order stays.
        lines.sort_by_key(|l| l.family.rank());
        let count = |f: TagFamily| lines.iter().filter(|l| l.family == f).count();
        let states = count(TagFamily::State);
        let held = states + count(TagFamily::Reaction);
        let leaves = lines.len() - count(TagFamily::Group);
        (
            lines.into_iter().map(|l| l.id).collect(),
            states,
            held,
            leaves,
        )
    })
}

/// 反应表的行 id，按表里的先后编号（`reactions.json` 的行号）。规则开关点名一行时用它
/// （`Switch::OpenRow`），这样开关仍是一个小的、能比较的值。和标签一样，读内容之前单独读一遍
/// 文件里的 id。
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowId(u16);

fn row_ids() -> &'static Vec<String> {
    static IDS: OnceLock<Vec<String>> = OnceLock::new();
    IDS.get_or_init(|| {
        #[derive(Deserialize)]
        struct Line {
            id: String,
        }
        let lines: Vec<Line> = parse("reactions.json");
        lines.into_iter().map(|l| l.id).collect()
    })
}

impl RowId {
    pub fn named(id: &str) -> Option<RowId> {
        row_ids()
            .iter()
            .position(|x| x == id)
            .map(|i| RowId(i as u16))
    }

    pub fn id(self) -> &'static str {
        &row_ids()[self.0 as usize]
    }

    /// 这一行（`Content::reactions` 里的下标就是行号）。
    pub fn def(self) -> &'static ReactionDef {
        &content().reactions[self.0 as usize]
    }

    /// 反应表里第 `i` 行（下标就是行号；别的规则书拼自己的表时用）。
    pub fn at(i: u16) -> RowId {
        RowId(i)
    }
}

impl std::fmt::Debug for RowId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for RowId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for RowId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = String::deserialize(d)?;
        RowId::named(&id)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown reaction row {id}")))
    }
}

impl Tag {
    /// Every tag except groups, in tag order.
    pub fn all() -> impl DoubleEndedIterator<Item = Tag> + ExactSizeIterator + Clone {
        (0..tag_ids().3 as u16).map(Tag)
    }

    /// Every tag, groups included (they come last).
    pub fn every() -> impl DoubleEndedIterator<Item = Tag> + ExactSizeIterator + Clone {
        (0..tag_ids().0.len() as u16).map(Tag)
    }

    /// Every group (族), in file order.
    pub fn groups() -> impl DoubleEndedIterator<Item = Tag> + ExactSizeIterator + Clone {
        (tag_ids().3 as u16..tag_ids().0.len() as u16).map(Tag)
    }

    /// Every state tag, in file order: the ones a fighter carries stacks of.
    pub fn states() -> impl DoubleEndedIterator<Item = Tag> + ExactSizeIterator + Clone {
        (0..tag_ids().1 as u16).map(Tag)
    }

    /// Every reaction card, in file order.
    pub fn cards() -> impl DoubleEndedIterator<Item = Tag> + ExactSizeIterator + Clone {
        (tag_ids().1 as u16..tag_ids().2 as u16).map(Tag)
    }

    /// Every tag a fighter can hold (state tags, then reaction cards): `Stacks` has one number
    /// for each.
    pub fn held() -> impl DoubleEndedIterator<Item = Tag> + ExactSizeIterator + Clone {
        (0..tag_ids().2 as u16).map(Tag)
    }

    /// Every origin tag, in file order.
    pub fn origins() -> impl DoubleEndedIterator<Item = Tag> + ExactSizeIterator + Clone {
        (tag_ids().2 as u16..tag_ids().3 as u16).map(Tag)
    }

    /// Every tag whose stacks are real stacks (not the shadow of a gauge, as the shield is).
    pub fn stacking() -> impl Iterator<Item = Tag> + Clone {
        Tag::states().filter(|t| t.def().backed_by.is_none())
    }

    /// How many tags a fighter can hold (the length of a `Stacks`).
    pub fn held_count() -> usize {
        tag_ids().2
    }

    pub fn named(id: &str) -> Option<Tag> {
        // Asked in hot loops (what a building gives the tiles around it): look the id up in a
        // table built once, the first tag of that id as the linear search found it.
        static BY_ID: OnceLock<std::collections::HashMap<&'static str, u16, defs::FastHash>> =
            OnceLock::new();
        BY_ID
            .get_or_init(|| {
                let mut m = std::collections::HashMap::default();
                for (i, x) in tag_ids().0.iter().enumerate() {
                    m.entry(x.as_str()).or_insert(i as u16);
                }
                m
            })
            .get(id)
            .map(|i| Tag(*i))
    }

    /// The tag whose stacks follow this gauge, if there is one.
    pub fn backed_by(g: Gauge) -> Option<Tag> {
        Tag::states().find(|t| t.def().backed_by == Some(g))
    }

    #[inline]
    pub fn family(self) -> TagFamily {
        let (_, states, held, leaves) = tag_ids();
        if self.idx() < *states {
            TagFamily::State
        } else if self.idx() < *held {
            TagFamily::Reaction
        } else if self.idx() < *leaves {
            TagFamily::Origin
        } else {
            TagFamily::Group
        }
    }

    /// 一个族（[`TagFamily::Group`]）。
    #[inline]
    pub fn is_group(self) -> bool {
        self.idx() >= tag_ids().3
    }

    /// 写在条件、动词里的这个标签说的是哪几个挂得上的标签：不是族就是它自己，是族就是族下
    /// 每个挂得上的（状态、反应牌），按标签顺序。
    pub fn held_in(self) -> impl Iterator<Item = Tag> + Clone {
        let (lo, hi) = if self.is_group() {
            (0, tag_ids().2 as u16)
        } else {
            (self.0, self.0 + 1)
        };
        (lo..hi).map(Tag).filter(move |t| t.under(self))
    }

    #[inline]
    pub fn is_state(self) -> bool {
        self.family() == TagFamily::State
    }

    /// A reaction card (反应牌).
    #[inline]
    pub fn is_card(self) -> bool {
        self.family() == TagFamily::Reaction
    }

    /// Held on a fighter (a state tag or a reaction card): it has a place in `Stacks`.
    #[inline]
    pub fn is_held(self) -> bool {
        self.idx() < tag_ids().2
    }

    /// The reaction card a row of the reaction table leaves (the card with the row's id).
    pub fn card_of(row: &str) -> Option<Tag> {
        Tag::named(row).filter(|t| t.is_card())
    }

    #[inline]
    pub fn idx(self) -> usize {
        self.0 as usize
    }

    pub fn id(self) -> &'static str {
        &tag_ids().0[self.idx()]
    }

    #[inline]
    pub fn def(self) -> &'static TagDef {
        &content().tags[self.idx()]
    }

    /// 上级（族，`tags.json` 的 `parent`）。
    pub fn parent(self) -> Option<Tag> {
        self.def().parent
    }

    /// 是 `fam` 自己，或在它下面（隔几层都算）。
    pub fn under(self, fam: Tag) -> bool {
        let mut at = Some(self);
        while let Some(t) = at {
            if t == fam {
                return true;
            }
            at = t.parent();
        }
        false
    }

    pub fn max(self) -> i32 {
        self.def().max
    }

    /// Damage taken per stack, x10000 (negative = less).
    pub fn taken_bp(self) -> i64 {
        self.def().num.taken_bp as i64
    }

    /// Damage dealt per stack, x10000.
    pub fn dealt_bp(self) -> i64 {
        self.def().num.dealt_bp as i64
    }

    /// Damage at the start of each round per stack, x10000 of max HP.
    pub fn dot_bp(self) -> i64 {
        self.def().num.dot_bp as i64
    }

    /// A reaction card is named after its reaction (the same text, kept once in `locales/`).
    pub fn name(self) -> String {
        let kind = if self.is_card() { "reaction" } else { "tag" };
        crate::l10n::tr(&format!("{kind}.{}.name", self.id()))
    }

    /// Its name as a mention of the tag (`refs::RefKind::mark`): what sentences put in.
    pub fn said(self) -> String {
        refs::RefKind::Tag.mark(self.id(), &self.name())
    }
}

impl Res {
    /// Its name as a mention of the resource.
    pub fn said(self) -> String {
        refs::RefKind::Res.mark(self.id(), &self.name())
    }
}

impl std::fmt::Debug for Tag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for Tag {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for Tag {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = String::deserialize(d)?;
        Tag::named(&id).ok_or_else(|| serde::de::Error::custom(format!("unknown tag {id}")))
    }
}

/// A count per held tag (stacks on a unit, stacks applied in a battle …), indexed by
/// `Tag::idx()`: one number for each state tag and each reaction card of `tags.json`, however many
/// that is (origin tags are not counted in stacks and have no place here). It is written out as a
/// list of exactly that many numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stacks(Box<[i32]>);

impl Default for Stacks {
    fn default() -> Stacks {
        Stacks(vec![0; Tag::held_count()].into_boxed_slice())
    }
}

impl Stacks {
    pub fn as_slice(&self) -> &[i32] {
        &self.0
    }

    pub fn iter(&self) -> std::slice::Iter<'_, i32> {
        self.as_slice().iter()
    }
}

impl std::ops::Index<usize> for Stacks {
    type Output = i32;
    #[inline]
    fn index(&self, i: usize) -> &i32 {
        &self.0[i]
    }
}

impl std::ops::IndexMut<usize> for Stacks {
    #[inline]
    fn index_mut(&mut self, i: usize) -> &mut i32 {
        &mut self.0[i]
    }
}

impl Serialize for Stacks {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // A fixed-size list, as it was when the count was written into the code.
        use serde::ser::SerializeTuple;
        let v = self.as_slice();
        let mut t = s.serialize_tuple(v.len())?;
        for x in v {
            t.serialize_element(x)?;
        }
        t.end()
    }
}

impl<'de> Deserialize<'de> for Stacks {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Vec::<i32>::deserialize(d)?;
        let mut out = Stacks::default();
        for (i, x) in v.into_iter().take(Tag::held_count()).enumerate() {
            out.0[i] = x;
        }
        Ok(out)
    }
}

/// How a tag's "damage taken" number combines with the rest.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TakenMode {
    /// Per stack, added up with every other tag of this mode before multiplying.
    #[default]
    Add,
    /// Once per hit while there is a stack, multiplied on after the added ones.
    Mul,
}

/// A quantity of a fighter that a tag can stand for.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gauge {
    Shield,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Row {
    Front,
    Back,
}

// ---------------------------------------------------------------------------
// Tactics (gambits): condition -> action -> target. Shared by operatives and enemies.
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Cond {
    Always,
    SelfHpBelow { pct: i32 },
    SelfHpAbove { pct: i32 },
    AllyHpBelow { pct: i32 },
    EnemyHasTag { tag: Tag },
    SelfHasTag { tag: Tag },
    EnemyTagAtLeast { tag: Tag, n: i32 },
    AnyTagAtLeast { n: i32 },
    EnemyCountAtLeast { n: i32 },
    WaveAtLeast { n: i32 },
    RoundAtLeast { n: i32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Act {
    Skill { skill: String },
    RetreatPlanned,
    RetreatEmergency,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    #[default]
    Default,
    FrontLowest,
    BackFirst,
    HighestAtk,
    WithTag,
    LowestAlly,
    #[serde(rename = "self")]
    SelfUnit,
    MostTags,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gambit {
    #[serde(rename = "if")]
    pub cond: Cond,
    #[serde(rename = "and", default, skip_serializing_if = "Option::is_none")]
    pub cond2: Option<Cond>,
    #[serde(rename = "do")]
    pub act: Act,
    #[serde(default)]
    pub target: Target,
    #[serde(default = "yes")]
    pub on: bool,
}

// ---------------------------------------------------------------------------
// Skills and traits
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Range {
    Melee,
    Ranged,
    Support,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TagBonus {
    pub tag: Tag,
    pub per_stack: i32,
    #[serde(default)]
    pub max: Option<i32>,
}

/// A skill: what the card shows (name, icon, range) around one sentence. An active skill fires
/// when an order picks it (`when: ordered`); a passive one at the moment its sentence names.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SkillDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    pub range: Range,
    #[serde(flatten)]
    pub rule: Sentence,
    #[serde(default)]
    pub desc: String,
}

impl SkillDef {
    /// Its name as a mention of the skill.
    pub fn said(&self) -> String {
        refs::RefKind::Skill.mark(&self.id, &self.name)
    }

    pub fn passive(&self) -> bool {
        self.rule.when != When::Ordered
    }

    /// Tags this skill reads (needs present to work well / consumes / triggers on).
    pub fn reads(&self) -> Vec<Tag> {
        self.rule.reads()
    }

    /// Tags this skill writes (applies or gives).
    pub fn writes(&self) -> Vec<Tag> {
        self.rule.writes()
    }
}

fn dedup(mut v: Vec<Tag>) -> Vec<Tag> {
    v.sort();
    v.dedup();
    v
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TraitDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    #[serde(default)]
    pub flavor: String,
    pub effects: Vec<Sentence>,
    #[serde(default)]
    pub desc: String,
}

impl TraitDef {
    pub fn reads(&self) -> Vec<Tag> {
        dedup(self.effects.iter().flat_map(|e| e.reads()).collect())
    }
    pub fn writes(&self) -> Vec<Tag> {
        dedup(self.effects.iter().flat_map(|e| e.writes()).collect())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExpTraitDef {
    #[serde(rename = "trait")]
    pub trait_id: String,
    pub counter: String,
    pub need: i32,
    #[serde(default)]
    pub hint: String,
}

// ---------------------------------------------------------------------------
// Units: classes and enemies
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BaseStats {
    pub hp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
    pub ap: i32,
    pub pp: i32,
}

/// 角色定义（#378，`characters.json`）：队员的职业、敌人、民兵和总部守卫是同一种东西，
/// 写在一个文件里、用同一个格式读，进定义表都是带“可出战”块的
/// [`defs::EntityDef`]。哪些字段有，决定它能做什么：有招募规则（`side`）的能招来当队员，
/// 有出现规则（`terrain`、`rings`）的会在大地图上刷出来，有守军来处（`backing`）的是守军。
/// 各自必写的字段在读入后查（[`CharDef::problems`]）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CharDef {
    pub id: String,
    /// 给出（`defs::Give`）：读入时抄进定义表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gives: Vec<defs::Give>,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    /// 类别标签（定义的 `tags`，比如活体 `living`、民兵 `militia`），除了队员、敌人和阵营以外的。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// 可装配（`{}`）：写了它，这种人也能装进别人的装备槽（`Cycle::ride`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fitting: Option<defs::Fitting>,

    // 可出战
    pub row: Row,
    pub base: BaseStats,
    /// 只作读入：技能读定义表的技能槽（[`defs::EntityDef::skills`]）。
    pub(super) skills: Vec<String>,
    /// 默认指令；不写是按技能生成（敌人，`defs::Orders::Auto`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gambits: Vec<Gambit>,
    /// 攻击力按哪项属性换算（队员必写）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atk_stat: Option<Stat>,
    /// 开场就带的状态标签。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub start_tags: Vec<(Tag, i32)>,
    /// 哪一族（`world.json` 的 `kins`）：带着这一族的行为规则（[`KinDef::layers`]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kin: Option<String>,
    /// 自己独有的规则（句式，核心的“每回合重新结盾”这一类）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Sentence>,
    /// 读入时从它的族抄过来的行为规则（第一层）。
    #[serde(skip)]
    pub kin_effects: Vec<Sentence>,
    /// 生命和攻击另有来处（守军：民兵按人数、总部的岗是固定一份）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backing: Option<defs::Backing>,

    /// 固定的九项属性（按属性 id 写，没写的项是平均值）；整个不写就是平均值。招募来的人的属性
    /// 是掷出来的（`bias`），不读这里。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stats: BTreeMap<Stat, i32>,
    /// 固定特质：招募来的人带进人物块，其余的角色按定义带着（[`defs::CharBlock`]）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixed_traits: Vec<String>,
    /// 角色标签（`tags.json` 里写了 `of` 的归属类标签）：职业、性格、爱好、行为、阵营。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Tag>,
    /// 参战条件（`hostile_near`、`in_party`、`attacked`、`never`）。不写的话看性格标签带的，
    /// 再没有就按角色的默认（[`CharDef::usual_join`]）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<grammar::sides::Join>,
    /// 读入时从性格标签抄过来的参战条件（[`TagDef::join`]）。
    #[serde(skip)]
    pub temper_join: Option<grammar::sides::Join>,
    /// 救出来或招降以后成为哪个职业（队员）。写给 NPC 和敌人：营救任务里写的人按它进家。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recruit_as: Option<String>,

    // 招募规则（队员）
    /// 阵营（`city`、`special`……）；有它才是能当队员的职业。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub side: String,
    /// 招募时九项属性的偏向。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bias: BTreeMap<Stat, i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trait_pool: Vec<String>,

    // 出现规则（敌人）
    /// 刷在哪种地形上；有它才是会在大地图上刷出来的敌人。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub terrain: String,
    /// 在第几环到第几环出现。
    #[serde(default)]
    pub rings: [i32; 2],
}

/// 队员的职业（同一个 [`CharDef`]）。
pub type ClassDef = CharDef;
/// 敌人（同一个 [`CharDef`]）。
pub type EnemyDef = CharDef;

impl CharDef {
    /// 这个角色现在算哪一种：有招募规则（`side`）是队员的职业，有出现规则（`terrain`）是敌人，
    /// 有守军来处（`backing`）是守军。正好一种才认；都没有、或者不止一种，读入时报错。
    /// 没写参战条件、性格也没带时的默认：队员跟着小队打，敌人和守军见到敌对就上，NPC 挨打才还手。
    pub fn usual_join(&self) -> grammar::sides::Join {
        use grammar::sides::Join;
        match self.role() {
            Some(Role::Class) => Join::InParty,
            Some(Role::Npc) => Join::Attacked,
            Some(Role::Enemy | Role::Defender) | None => Join::HostileNear,
        }
    }

    /// 这个角色的参战条件：自己写的，否则性格带的，否则默认。
    pub fn joins(&self) -> grammar::sides::Join {
        self.join
            .or(self.temper_join)
            .unwrap_or_else(|| self.usual_join())
    }

    pub fn role(&self) -> Option<Role> {
        let has = [
            (!self.side.is_empty(), Role::Class),
            (!self.terrain.is_empty(), Role::Enemy),
            (self.backing.is_some(), Role::Defender),
        ];
        let mut it = has.iter().filter(|x| x.0).map(|x| x.1);
        match (it.next(), it.next()) {
            (Some(r), None) => Some(r),
            // 三样都没写：不招募、不刷出、不守城，是 NPC。
            (None, _) => Some(Role::Npc),
            _ => None,
        }
    }

    /// 每一种各自必写的字段。
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut need = |ok: bool, field: &str| {
            if !ok {
                out.push(format!("characters.json: {} lacks {field}", self.id));
            }
        };
        match self.role() {
            Some(Role::Class) => {
                need(self.atk_stat.is_some(), "atk_stat");
                need(!self.gambits.is_empty(), "gambits");
            }
            Some(Role::Enemy) => need(self.rings[0] <= self.rings[1], "rings"),
            Some(Role::Defender) => need(!self.gambits.is_empty(), "gambits"),
            Some(Role::Npc) => {}
            None => need(false, "at most one of side, terrain, backing"),
        }
        out
    }
}

/// 角色现在分进哪张表（[`CharDef::role`]）。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Role {
    Class,
    Enemy,
    Defender,
    /// 不招募、不刷出、不守城的人（#378）：被救的人质、以后小镇上的人。
    Npc,
}

/// 敌人的一族（`world.json` 的 `kins`，阶段 6“敌人分族”）：惯用的标签和逐层的行为规则。
/// 现在每一族只写了第一层，这一族的敌人都带着它；深层留给正式局。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KinDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub desc: String,
    pub icon: String,
    /// 惯用的标签（只是给玩家看的：这一族的敌人常带什么）。
    pub uses: Vec<Tag>,
    /// 行为规则，一层一段（句式），第一层在前。
    pub layers: Vec<Vec<Sentence>>,
}

impl CharDef {
    /// 带进战斗的规则：族的（第一层），再是自己独有的。
    pub fn rules(&self) -> impl Iterator<Item = (bool, &Sentence)> {
        self.kin_effects
            .iter()
            .map(|s| (true, s))
            .chain(self.effects.iter().map(|s| (false, s)))
    }

    pub fn writes(&self) -> Vec<Tag> {
        let c = content();
        let mut v: Vec<Tag> = self.start_tags.iter().map(|(t, _)| *t).collect();
        for s in c.def(&self.id).into_iter().flat_map(|d| d.skills()) {
            if let Some(sk) = c.skills.get(s) {
                v.extend(sk.writes());
            }
        }
        for (_, s) in self.rules() {
            v.extend(s.writes());
        }
        dedup(v)
    }
}

// ---------------------------------------------------------------------------
// Economy content
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FacilityKind {
    Production,
    Service,
    Defense,
    Training,
}

/// The first tag's id, or nothing (`FacilityDef::tags` as clients read it).
fn first_tag_id<S: serde::Serializer>(tags: &[Tag], s: S) -> Result<S::Ok, S::Error> {
    tags.first().map(|t| t.id()).serialize(s)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FacilityDef {
    pub id: String,
    /// 给出（`defs::Give`）：读入时抄进定义表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gives: Vec<defs::Give>,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    pub kind: FacilityKind,
    /// 归属类标签 (`tags.json`, family `origin`): where this building belongs. 街区专精 counts
    /// them and 邻格联动 reads them. Clients are still sent the first one as `category`, as they
    /// were when a building had one category.
    #[serde(
        default,
        rename(serialize = "category"),
        serialize_with = "first_tag_id"
    )]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub profession: Option<String>,
    #[serde(default)]
    pub jobs: i32,
    #[serde(default)]
    pub power: i32,
    #[serde(default)]
    pub supply: i32,
    pub cost: Resources,
    #[serde(default)]
    pub output: BTreeMap<String, i32>,
    /// What it does for a defence within `radius`: tags for the defenders or the attackers,
    /// grounding (`data::sentence`).
    #[serde(default)]
    pub defence: Vec<Sentence>,
    #[serde(default)]
    pub radius: i32,
    #[serde(default)]
    pub reveal: i32,
    #[serde(default)]
    pub talent_bp: i32,
    /// 诊所: a district with one restores more wardenship when a counter-attack wins
    /// (`warden_counter_restore_clinic`). What passing it on a route does is the reaction table's
    /// pass row for its origin tag, not this.
    #[serde(default)]
    pub medical: bool,
    /// Stands with the defenders of surges within `radius` (one per facility kind per battle).
    #[serde(default)]
    pub fixture: Option<FixtureDef>,
    /// 它自己带的槽（`defs::SlotDef`；建筑现在只声明装备槽，技能槽由 `fixture` 给）：读入时抄进
    /// 定义表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<defs::SlotDef>,
    /// 造装备（`Command::Craft`，阶段 6“工坊造破盾器”）：自己地上有这座建筑时能造的装备和价钱。
    /// 有这一项的建筑也能拆装备（`Command::Dismantle`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crafts: Vec<CraftDef>,
    #[serde(default)]
    pub desc: String,
}

/// 一样能造的装备：哪一件、花多少。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CraftDef {
    pub item: String,
    pub cost: Resources,
}

/// A facility in a defence battle: cannot be hit and has no turn of its own; it only reacts with
/// its PP skills and lends rule changes to its side. What it gives the defenders within reach is a
/// give of its own (`gives`, `Space::Within`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FixtureDef {
    #[serde(default)]
    pub atk: i32,
    /// 只作读入（设施卡片的局面数据里照旧带着）：技能读定义表的技能槽。
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default)]
    pub effects: Vec<Sentence>,
    /// What it does in battle, for the facility card.
    #[serde(default)]
    pub desc: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfessionDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    pub class: String,
    #[serde(default)]
    pub contribution: String,
    /// Its workers are their district's militia: they stand on its border tiles when the tide
    /// comes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub defends: bool,
}

impl ProfessionDef {
    /// Its name as a mention of the profession.
    pub fn said(&self) -> String {
        refs::RefKind::Profession.mark(&self.id, &self.name)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MixedDef {
    pub a: String,
    pub b: String,
    pub class: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProfessionsFile {
    professions: Vec<ProfessionDef>,
    mixed: Vec<MixedDef>,
}

// ---------------------------------------------------------------------------
// World content
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RiftKindDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    #[serde(default)]
    pub resident: String,
    pub class: String,
    pub residents: [i32; 2],
}

/// 街区色板的一色（`world.json` 的 `district_colors`，docs/design-v2-ui.md 第十二节第 4 条）：
/// 街区建立时从这组色里随机拿一个，玩家可以改（`Command::PaintDistrict`）。街区存的是色板里的
/// 编号（`District::color`），只是外观，不碰任何数值。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DistrictColorDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// 主色，`#rrggbb`。
    pub rgb: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModifierDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub desc: String,
    pub favored_tag: Tag,
    #[serde(default)]
    pub ally_tags: Vec<(Tag, i32)>,
    #[serde(default)]
    pub enemy_tags: Vec<(Tag, i32)>,
    #[serde(default)]
    pub fog_penalty: i32,
    pub core_enemy: String,
    #[serde(default)]
    pub core_name: String,
}

/// How a recruit's attributes are rolled: `base + roll(0..=spread) + class bias + rarity x
/// per_rarity`, kept within `min..=max`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RecruitStats {
    pub base: i32,
    pub spread: i32,
    pub per_rarity: i32,
    pub min: i32,
    pub max: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpecialDef {
    pub id: String,
    pub class: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub side: String,
    /// When they turn up (a condition read on the map, `data::condition`).
    pub when: condition::Condition,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub hint: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PolicyDef {
    pub id: String,
    /// 给出（`defs::Give`）：读入时抄进定义表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gives: Vec<defs::Give>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub desc: String,
    /// What it does for the district's defences: tags for the defenders, surge strength.
    #[serde(default)]
    pub defence: Vec<Sentence>,
    #[serde(default)]
    pub recruit_trait: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EquipDef {
    pub id: String,
    /// 给出（`defs::Give`）：读入时抄进定义表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gives: Vec<defs::Give>,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    pub rarity: i32,
    /// 带给宿主的被动（JSON 里的写法）。只作读入：读入时写成定义上的给出，向上一层给宿主
    /// （`defs::of_equip`），读它走定义表（`EntityDef::given_passives`、`mech::carry`）。
    effects: Vec<Sentence>,
    /// 带给宿主的技能（可不写）。只作读入：技能读定义表的技能槽（[`defs::EntityDef::skills`]），
    /// 宿主能用的技能是 `mech::attrs::skills_of`。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skills: Vec<String>,
    #[serde(default)]
    pub desc: String,
}

/// A 条令 (doctrine, the design's 知识库零件): bought with intel through research, held for the cycle,
/// applied to every ally in route and defence battles. Most are rule changes that only multiply once
/// wired into `react`. (Called doctrines so they are not confused with the 零件 resource.)
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DoctrineDef {
    pub id: String,
    /// 给出（`defs::Give`）：读入时抄进定义表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gives: Vec<defs::Give>,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    pub rarity: i32,
    /// Organisation level at which the doctrine enters the research pool.
    #[serde(default)]
    pub level: u32,
    /// Ring the cycle must have reached (deepest tile owned) before it enters the pool.
    #[serde(default)]
    pub ring: i32,
    /// Doctrines it wires into (shown on the offer when you already hold them).
    #[serde(default)]
    pub links: Vec<String>,
    /// 给全队的被动（JSON 里的写法）。只作读入：读入时写成定义上的给出，从组织向下到头、只给
    /// 能上场出战的（`defs::of_doctrine`），读它走定义表（`EntityDef::given_passives`、
    /// `mech::carry`）。
    effects: Vec<Sentence>,
    #[serde(default)]
    pub desc: String,
}

impl DoctrineDef {
    pub fn desc_said(&self) -> String {
        if crate::l10n::refs_on() {
            crate::l10n::fmt(&format!("doctrine.{}.desc", self.id), &[])
        } else {
            self.desc.clone()
        }
    }
}

/// Who an armory track strengthens.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmoryTarget {
    /// Operatives, in route fights, surges and counters.
    Squad,
    /// The defenders that are not operatives: district militia and the HQ guard.
    Militia,
}

/// 军械：一条用资源逐级升级的全局加成（`content/armory_tracks.json`），一轮之内有效、轮初清零。
/// Level k (from 0) costs `cost` × (`growth_bp` / 10000)^k of each resource. Every `every`
/// levels the track stops until a breakthrough (`breakthrough` × the number of breakthroughs so
/// far plus one), which multiplies the whole track by (1 + `breakthrough_bp` / 10000).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArmoryDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub desc: String,
    pub icon: String,
    pub target: ArmoryTarget,
    pub cost: Resources,
    pub growth_bp: i32,
    /// Added per level to the target's max HP and attack (basis points of their base).
    #[serde(default)]
    pub hp_bp: i32,
    #[serde(default)]
    pub atk_bp: i32,
    pub every: i32,
    pub breakthrough: Resources,
    /// Each breakthrough after the first costs this much more, in basis points of the first.
    #[serde(default = "default_breakthrough_step_bp")]
    pub breakthrough_step_bp: i32,
    pub breakthrough_bp: i32,
    /// Highest level in one cycle.
    pub max: i32,
}

/// 见习任务: a "do it once" task attached to one system, with a small reward.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskDef {
    pub id: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub desc: String,
    /// When it is done (a condition read on the map, `data::condition`).
    pub when: condition::Condition,
    /// Shown once this task has been claimed.
    #[serde(default)]
    pub after: Option<String>,
    pub reward: Resources,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RuleDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub icon: String,
    #[serde(default)]
    pub desc: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct WorldFile {
    district_traits: Vec<String>,
    district_colors: Vec<DistrictColorDef>,
    rift_kinds: Vec<RiftKindDef>,
    #[serde(default)]
    kins: Vec<KinDef>,
    modifiers: Vec<ModifierDef>,
    specials: Vec<SpecialDef>,
    policies: Vec<PolicyDef>,
    equipment: Vec<EquipDef>,
    rules: Vec<RuleDef>,
    #[serde(default)]
    plot_marks: Vec<PlotMarkDef>,
    /// 阵营关系表（#378，`rules::sides`）：没写的一对，同阵营友好、不同阵营敌对。
    #[serde(default)]
    relations: Vec<grammar::sides::Relation<Tag>>,
}

/// 一个只由内容给出的地块标签（`world.json` 的 `plot_marks`）：建筑往几格之内给它
/// （`Space::Within`），现算不存；条件式 `plot` 读它。名字在 `plot.<id>.name`。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlotMarkDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// 建筑升级: what each level above the first costs and how much it adds to the building's
/// output (basis points, by level reached). A level asks for the same tier of the building's
/// category in its district.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BuildingUpgrade {
    pub costs: Vec<Resources>,
    pub output_bp: Vec<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Balance {
    /// The board's size and where the HQ sits (`data::board`).
    pub board: board::Board,
    /// Volunteers = housed residents x trust / volunteer_div, capped.
    pub volunteer_div: i32,
    pub volunteer_cap: i32,
    /// Surges carry this share of the source tile's strength (before attention).
    pub surge_strength_bp: i32,
    /// Defence battles: living defenders heal this share of max HP between waves.
    pub defense_wave_heal_bp: i32,
    /// 守城入场（反应表的守城行）：同一种类别标签最多算几座入场的建筑（给的层数上限）。
    pub defend_layers_max: i32,
    /// 守城时医疗类建筑每打完一波给守军回的血（最大生命的万分比；守城行读它，
    /// `{"balance": "defend_heal_bp"}`）。
    pub defend_heal_bp: i32,
    /// 战报诊断“护盾没人处理”：输了的一场里，敌人的护盾挡下了我方伤害的至少这么多（万分比）。
    pub diagnose_shield_bp: i32,
    /// 战报诊断：赢了但这一仗掉了全队生命的至少这么多（万分比），也算“赢得吃力”，要诊断。
    pub diagnose_hard_bp: i32,
    /// 战报诊断“敌人在我方身上打出反应”：同一种反应打出至少这么多次。
    pub diagnose_foe_reactions: i32,
    /// 战报诊断“我方的标签没用上”：我方往敌人身上挂一种标签至少这么多次，一次也没碰出反应、
    /// 没被用掉。
    pub diagnose_unused: i32,
    /// Militia workers per extra militia unit in a surge (max 3 units).
    pub militia_per_unit: i32,
    pub surge_interval: i64,
    pub surge_slots: i64,
    pub warden_route_win: i32,
    pub warden_patrol: i32,
    pub warden_surge_loss: i32,
    pub warden_counter_restore: i32,
    pub warden_counter_restore_clinic: i32,
    pub start_warden_by_ring: Vec<i32>,
    /// Enemy waves on a tile by its level (index = level, the last entry holds for deeper ones).
    pub waves_by_level: Vec<i32>,
    /// Enemies per wave by the tile's level (same indexing).
    pub wave_size_by_level: Vec<i32>,
    /// The core's level for its enemies, and the size of its three waves (rift, city, then rift
    /// guards next to the modifier's core enemy).
    pub core_level: i32,
    pub core_wave_sizes: [i32; 3],
    pub travel_owned: i64,
    pub travel_unowned: i64,
    pub battle_round_secs: i64,
    /// A downed operative stands up this long after getting home (random maps; fixed maps carry
    /// their own pace), with `get_up_hp_bp` of max HP.
    pub get_up_secs: i64,
    pub get_up_hp_bp: i32,
    /// 在家休养 on random maps (`maps::Pace::rest_bp`): the squad at home, or walking its own
    /// ground, gets back this much of max HP each hour, in basis points. Fixed maps bring their own.
    pub rest_bp: i64,
    /// Passing an owned medical building on a route: everyone heals this share of max HP (the
    /// reaction table's pass row reads it, `{"balance": "route_heal_bp"}`).
    pub route_heal_bp: i32,
    /// Healing (`mech::medic::heal_cost`): healing from missing fraction m to full costs
    /// `heal_full_cost` x (2^(g m) - 1) / (2^g - 1) medicine, g = `heal_growth_bp` / 10000; a partial
    /// heal pays the difference between where it starts and where it ends.
    pub heal_full_cost: i64,
    pub heal_growth_bp: i32,
    /// The view previews heals in steps of this many percent of max HP.
    pub heal_step_pct: i32,
    /// 用药线 defaults: heal at home below this percent of max HP, never below this much medicine.
    pub med_line_below_pct: i32,
    pub med_line_reserve: i64,
    /// Shortest trip, seconds (random maps; fixed maps carry their own pace).
    pub min_trip_secs: i64,
    pub route_max_len: usize,
    pub squad_size: usize,
    /// Enemy HP and attack by the ring they stand on (basis points; index = ring, the last entry
    /// holds for deeper rings). Applies wherever they fight: routes, surges, counters.
    pub enemy_ring_bp: Vec<i32>,
    /// Surge enemies' HP and attack by threat level (in place of `enemy_ring_bp`; index = level,
    /// the last entry holds for higher ones, fractions between levels interpolate). The threat
    /// level comes from the score (`threat_levels`), not from where the border is.
    pub surge_level_bp: Vec<i32>,
    /// Score (`mech::score`) at which each threat level starts (index = level; level 1 from 0).
    pub threat_levels: Vec<i64>,
    /// Whether the stock on hand (the score's `stock` item) counts toward the threat on a map that
    /// does not say (`MapDef::threat_reads_stock`; #275). On: a surge reads the ledger once, at its
    /// own moment.
    pub threat_reads_stock: bool,
    /// Most of each resource the stores hold; income past it is lost.
    pub storage_cap: Resources,
    /// What a patrol brings back per owned border tile it walks (a squad stopped at a wall).
    pub patrol_loot: Resources,
    /// 暗轨调防: seconds per step from headquarters a squad takes, once, to take up a route based
    /// on ground of ours that is cut off from headquarters.
    pub deploy_step_secs: i64,
    /// 小地图上一格打起来，声响比警戒范围多传几格（带“追猎”“掠食”的组听见了朝那一格走）。
    #[serde(default)]
    pub small_map_noise_reach: i32,
    /// 做一瓶血瓶花多少医疗资源（`Command::Brew`，#288）。
    pub potion_medicine: i64,
    /// 小地图里喝一瓶血瓶回多少血（固定数值，设计者 12-06；倒下的人喝不了）。
    pub potion_heal: i32,
    /// 网页和文字版进小地图时默认带几瓶（库存不够就带全部）。
    pub potion_carry: u32,
    /// 世界地图上小队走一格花几秒（墙钟，`mech::travel`，#447）。
    #[serde(default = "one_sec")]
    pub world_step_secs: i64,
    /// 世界地图上小队走进一格，亮开它周围几格。
    #[serde(default)]
    pub walk_reveal: i32,
    /// 小队进一个地点的小地图时，大地图上亮开它周围几格（曼哈顿距离，世界地图 #447）。
    #[serde(default)]
    pub place_reveal: i32,
    /// 小地图的限格背包有几格（血瓶和每种道具各占一格，#288 第三轮）。
    #[serde(default)]
    pub bag_slots: u32,
    /// 文字版和网页一次列出镇上最近几件事。
    #[serde(default)]
    pub chatter_shown: u32,
    /// 镇上一件事发生时，离得不超过几格的人看得见（记进见闻，12-07）。
    #[serde(default)]
    pub lore_sight: i32,
    /// 镇上每人最多记几件见闻（满了忘掉最早的）。
    #[serde(default)]
    pub lore_cap: u32,
    /// 文字版和网页一个人列出他最近知道的几件事。
    #[serde(default)]
    pub lore_shown: u32,
    /// 小地图上远程技能打得到几格（有远程技能的一方，中间没墙挡，12-07）。
    #[serde(default)]
    pub ranged_reach: i32,
    /// 隔着路开打时，最多还差几回合贴身（走不到的也按这么多算）。
    #[serde(default)]
    pub closing_max: u8,
    /// 整圈连算: how many laps ahead a standing route is run for its preview (`Engine::preview_laps`).
    pub lap_preview: u32,
    /// 整圈耗药超标: a standing route whose medicine use runs the stock above the 用药线's reserve
    /// out within this many laps is flagged (`api::laps_ahead`).
    pub lap_med_warn: u32,
    /// 巢穴强度: each tile's enemies get a multiplier drawn from this range (basis points, both
    /// ends included), so a ring has soft and hard nests.
    #[serde(default = "default_tile_danger_bp")]
    pub tile_danger_bp: [i32; 2],
    pub talent_per_candidate: i32,
    pub otherworld_talent_per_candidate: i32,
    pub pool_cap: usize,
    pub roster_cap: usize,
    pub housing_capacity: i32,
    /// Residents born or drawn in per housing tile per hour, x10000, at trust 50 (scaled like
    /// talent: 0.5x at trust 0, 1.5x at trust 100). Only into free housing. 0 = no growth.
    #[serde(default)]
    pub growth_bp: i32,
    /// Share of residents with no home at all (not counting homes on alert tiles, whose people
    /// shelter and come back) who leave each hour, x10000; at least one while any are left. 0 = stay.
    #[serde(default)]
    pub homeless_leave_bp: i32,
    pub natives_base: i32,
    pub natives_per_ring: i32,
    pub natives_rand: i32,
    pub trust_start: i32,
    pub trust_policy: i32,
    pub hq_power: i32,
    /// A hire's price in the currency (`ResRole::Currency`).
    pub hire_cost: i64,
    pub start_resources: Resources,
    /// What an owned rift puts out each hour by dial, in the rift resource (`ResRole::Rift`).
    pub rift_yield: [i64; 3],
    pub rift_surge_bp: [i32; 3],
    /// Loot of a won city / rift tile, times its attack level.
    pub loot_city: Resources,
    pub loot_rift: Resources,
    pub equip_drop_bp: i32,
    /// What a duplicate item turns into.
    pub salvage: Resources,
    /// Left behind by a surge held off an ordinary tile.
    pub surge_residue: Resources,
    pub contiguity_trust: i32,
    pub contiguity_output_bp: i32,
    pub militia_base_hp: i32,
    pub militia_hp_per: i32,
    pub militia_atk_base: i32,
    pub militia_atk_per_2: i32,
    pub hq_guard_hp: i32,
    pub hq_guard_atk: i32,
    /// Left behind by a surge held off a rift.
    pub rift_residue: Resources,
    /// Sealing the core.
    pub core_reward: Resources,
    /// Score points taken off the threat once the core is sealed.
    pub core_threat_cut: i32,
    pub sealed_slots: usize,
    /// 带走: how many traits a carried operative keeps, by rarity (N/R/SR/SSR).
    pub carry_traits: [usize; 4],
    /// Recruits: how many traits a newly generated operative rolls, by rarity (N/R/SR/SSR).
    pub trait_slots: [usize; 4],
    /// Recruits: how each of the nine attributes is rolled.
    pub recruit_stats: RecruitStats,
    /// The rarity a special operative (`world.json` `specials`) always has.
    pub special_rarity: u8,
    /// Experience: a unit that ends a fight standing below this share of its max HP, in percent,
    /// survived on low HP (`counters.json` `survived_low_hp`).
    pub low_hp_survival_pct: i32,
    /// 旧人重逢池: how many operatives left behind are remembered across cycles (newest kept).
    pub old_faces_kept: usize,
    /// 事件日志最多留几条（最新的留下，#246）。
    pub events_kept: usize,
    /// 往轮的总结留最近几轮的明细，更早的并成一行总计（`Org::earlier`，#246）。
    pub history_kept: usize,
    /// 完整战报最多留几份（不进存档，能从局面重算，#246）。
    pub reports_kept: usize,
    /// 旧人重逢池: chance (basis points) that a city candidate is someone remembered instead.
    pub old_face_bp: i32,
    /// Research: intel for the n-th draw of a cycle = base + step x n.
    #[serde(default = "default_research_base")]
    pub research_base: i64,
    #[serde(default = "default_research_step")]
    pub research_step: i64,
    /// Research 换一批: scrap = base + step x rerolls this cycle.
    #[serde(default = "default_reroll_base")]
    pub reroll_base: i64,
    #[serde(default = "default_reroll_step")]
    pub reroll_step: i64,
    /// 知识库 slots at organisation level 1 (more from `org_perks.archive`).
    #[serde(default = "default_archive_slots")]
    pub archive_slots: usize,
    /// Cycle score: one point per this many residents.
    #[serde(default = "default_score_pop_div")]
    pub score_pop_div: i32,
    /// Cycle score weights for the other lines (成果, docs/prototype-v2.md).
    #[serde(default)]
    pub score: ScoreDef,
    /// Customised recruits (docs/ideas.md): residents drawn from the district. The profession
    /// needs at least `customize_base` workers there; choosing the mixed class, locking a trait
    /// and a rarity floor (indexed N/R/SR/SSR) each cost more.
    pub customize_base: i32,
    pub customize_class: i32,
    pub customize_lock: i32,
    pub customize_rarity: [i32; 4],
    /// Organisation experience needed for each level (level 1 at the first entry).
    pub org_levels: Vec<i64>,
    pub org_perks: OrgPerks,
    /// Surge forecast (tide table, pending warnings, previews), seconds ahead.
    pub tide_horizon: i64,
    /// 编排的当前目标开着多久还没做到算卡住（秒），条目自己没写 `goal.stall_secs` 时用这个
    /// （`mech::script::goal`）。
    pub goal_stall_secs: i64,
    /// Claim and building prices (`mech::cost`); a fixed map may bring its own.
    pub costs: maps::Costs,
    /// 旧址对口: output bonus (basis points) of a facility on a plot that used to be one (the
    /// reaction table's `old_plot` row names this number).
    pub former_bonus_bp: i32,
    /// Share (basis points) of a random map's city tiles that have a former use.
    pub former_share_bp: i32,
    /// 正式街区的上限 (`mech::zoning`); a fixed map may bring its own.
    pub zoning: maps::Zoning,
    /// 建筑升级 (`mech::layout::upgrade`).
    pub building_upgrade: BuildingUpgrade,
    /// Full warden: a tile can be claimed, counter-attacks restore towards it.
    pub warden_max: i32,
    /// Talent gain per retired instructor of that profession in the district, x10000.
    pub instructor_talent_bp: i32,
    /// A supply cache / a clue tile, the first time it is won.
    pub cache: Resources,
    pub clue: Resources,
    /// Share of a trip's loot brought back after an emergency retreat / a wipe, x10000.
    pub yield_emergency_bp: i32,
    pub yield_wipe_bp: i32,
    /// Battles: rounds per wave before it times out.
    pub battle_max_rounds: u8,
    /// Battles: actions one unit takes at most in a round, however many action points it has.
    pub battle_max_actions: i32,
    /// Battles: how deep a chain of passives and tag overflow may go.
    pub battle_chain_depth: u8,
    /// Battles: the "ally HP low" trigger fires below this share of max HP, in percent.
    pub battle_low_hp_pct: i32,
    /// Battles: damage after defence = raw x base / (base + def x k).
    pub battle_def_base: i64,
    pub battle_def_k: i64,
    /// Battles: a skill scaled by a stat gets +step_bp per point above the pivot, x10000.
    pub battle_stat_pivot: i32,
    pub battle_stat_step_bp: i64,
    // ---- 信任（`mech::economy`；街区信任的各项来源，玩家在信任明细里看到） ----
    /// 信任的基础一项。
    pub trust_base: i32,
    /// 民居挨着自己的、驻守着的裂隙：每处加这么多（负数是扣）。
    pub trust_rift_adjacent: i32,
    /// 同上，街区政策给了“共居”时改成这个数。
    pub trust_rift_cohabit: i32,
    /// 裂隙邻接这一项合计后截到这个范围（下限、上限）。
    pub trust_rift_range: [i32; 2],
    /// 邻格给来的服务、生产设施这一项合计后截到正负这么多。
    pub trust_service_cap: i32,
    /// 街区里有自己的地挨着自己的地标：加这么多（一个街区只算一次）。
    pub trust_landmark: i32,
    /// 无处可住：每这么多人扣一点，至少扣一点，最多扣 `trust_unhoused_cap`。
    pub trust_unhoused_per: i32,
    pub trust_unhoused_cap: i32,
    /// 每一格告急加这么多（负数是扣）。
    pub trust_per_alert: i32,
    /// 街区里有要电的设施而供电不足：加这么多（负数是扣）。
    pub trust_blackout: i32,
    /// 有带“驻守涨信任”的队员驻守在街区里：加这么多。
    pub trust_garrison: i32,
    /// 信任一天天向目标靠：差得比这多时一次走 `trust_drift_fast_step` 点，否则一点。
    pub trust_drift_fast_over: i32,
    pub trust_drift_fast_step: i32,
    /// 人口增长的信任系数（万分比）：基数 + 信任 × 每点。
    pub trust_growth_base_bp: i32,
    pub trust_growth_per_bp: i32,
    /// 居民搬去别的街区：那边的信任至少高这么多。
    pub migrate_trust_gap: i32,
    /// 把民居改成防御设施时，街区信任当场扣这么多。
    pub trust_lost_military_build: i32,
    /// 来潮失守时，街区信任扣这么多。
    pub trust_lost_surge: i32,
    // ---- 招人、队员（`mech::economy`、`mech::operative`） ----
    /// 街区招人：信任高出这个数的部分，每点给稀有度加成这么多（万分比）。
    pub recruit_trust_from: i32,
    pub recruit_trust_rarity_bp: i32,
    /// 裂隙居民入伍的稀有度加成（万分比）。
    pub rift_recruit_rarity_bp: i32,
    /// 混合职业：另一行业的工人至少这么多时，按这个几率（万分比）出混合职业。
    pub mixed_workers_min: i32,
    pub mixed_chance_bp: i32,
    /// 新队员的稀有度权重（普通、稀有、史诗、传说），和稀有度加成按 `rarity_bonus_div` 分到各档：
    /// 权重 + 加成 / 除数（除数 -1 就是减去全部加成）。
    pub rarity_weights: [i32; 4],
    pub rarity_bonus_div: [i32; 4],
    /// 战术槽：基础几个，研究类属性超出 `tactic_stat_from` 的部分每 `tactic_stat_per` 点多一个。
    pub tactic_slot_base: i32,
    pub tactic_stat_from: i32,
    pub tactic_stat_per: i32,
    /// 经历长出来的特质最多几个。
    pub exp_trait_cap: usize,
    // ---- 属性折算（`mech::attrs`） ----
    /// 没有个人属性的战斗者（敌人、民兵、总部守卫）的属性。
    pub plain_stat: i32,
    /// 和守军站在一起的设施的属性。
    pub support_stat: i32,
    /// 队员属性从这个数起算，高出的部分按下面的除数折成生命、攻击、防御、速度。
    pub stat_pivot: i32,
    pub stat_hp_div: i32,
    pub stat_atk_div: i32,
    pub stat_def_div: i32,
    pub stat_spd_div: i32,
    /// 民兵的防御：工人数除以这个数。
    pub militia_def_div: i32,
    /// 来潮时民兵最多几队。
    pub militia_max_units: i32,
    // ---- 掉落、研究 ----
    /// 裂隙打赢掉装备：几率在 `equip_drop_bp` 上每级攻击等级再加这么多（万分比）。
    pub equip_drop_level_bp: i32,
    /// 掉哪件装备：按稀有度（0～3）的权重。
    pub equip_drop_weights: [i32; 4],
    /// 研究一次给几张条令候选，按稀有度（0～3）的权重抽。
    pub research_offers: usize,
    pub research_weights: [i32; 4],
    /// 计分：街区信任每这么多点算一分。
    pub score_trust_div: i32,
}

impl Balance {
    /// The pace of a random map: the travel, battle, rest, settlement and surge times above.
    pub fn pace(&self) -> maps::Pace {
        maps::Pace {
            travel_owned: self.travel_owned,
            travel_unowned: self.travel_unowned,
            battle_round_secs: self.battle_round_secs,
            battle_secs: 0,
            min_trip_secs: self.min_trip_secs,
            output_mult: 1,
            get_up_secs: self.get_up_secs,
            rest_bp: self.rest_bp,
            surge_interval: self.surge_interval,
            surge_slots: self.surge_slots,
            tide_horizon: self.tide_horizon,
        }
    }
}

/// What each organisation level unlocks. A list gives +1 for every entry at or below the level
/// (so `[3, 5]` is +1 from level 3 and +2 from level 5).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OrgPerks {
    pub squads: Vec<u32>,
    pub archive: Vec<u32>,
    pub pool: Vec<u32>,
    pub sealed: Vec<u32>,
    /// From this level the first ring starts fully held (快反规章).
    pub rapid_response: u32,
    /// From this level a cycle starts with extra materials, x10000 of the start amount.
    pub start_bonus: u32,
    pub start_bonus_bp: i64,
}

impl OrgPerks {
    /// Entries of `list` at or below `level`.
    pub fn count(list: &[u32], level: u32) -> usize {
        list.iter().filter(|&&l| l <= level).count()
    }
}

fn one_sec() -> i64 {
    1
}
fn default_research_base() -> i64 {
    10
}
fn default_research_step() -> i64 {
    18
}
fn default_reroll_base() -> i64 {
    80
}
fn default_reroll_step() -> i64 {
    60
}
fn default_archive_slots() -> usize {
    1
}
fn default_breakthrough_step_bp() -> i32 {
    10_000
}
fn default_tile_danger_bp() -> [i32; 2] {
    [10_000, 10_000]
}
fn default_score_pop_div() -> i32 {
    20
}

/// Points per unit of each cycle stat. Management also counts trust and residents
/// (`score_pop_div`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScoreDef {
    /// Per owned tile (the HQ does not count).
    pub tile: i64,
    /// Per facility on an owned tile.
    pub facility: i64,
    /// 收在库房里的建筑按这个比例（万分比）算 `facility`。
    pub stored_bp: i64,
    /// Per operative on the roster.
    pub operative: i64,
    /// Per item held, equipped or in the stash.
    pub item: i64,
    /// Per doctrine learned this cycle.
    pub doctrine: i64,
    /// Per armory level (all tracks), and per breakthrough.
    pub armory_level: i64,
    pub armory_break: i64,
    /// Per district in the contiguous network.
    pub contiguous: i64,
    /// Per owned rift.
    pub rift: i64,
    /// For the sealed core.
    pub core: i64,
    /// Resources in stock: one point per this many of each (stock counts low); a resource left
    /// out (zero) does not count.
    pub stock_div: Resources,
}

impl Default for ScoreDef {
    fn default() -> Self {
        ScoreDef {
            tile: 4,
            facility: 6,
            stored_bp: 2000,
            operative: 10,
            item: 4,
            doctrine: 8,
            armory_level: 1,
            armory_break: 10,
            contiguous: 5,
            rift: 15,
            core: 120,
            // No stock counts unless `balance.json` says how much of each makes a point.
            stock_div: Resources::default(),
        }
    }
}

/// Two different tags meeting on one enemy (prototype, see docs/gameplay-exploration.md).
/// 反应表的一行（`reactions.json`，docs/design-v2-one-vocabulary.md）。同一张表管战斗里两个
/// 标签在一个单位身上相遇，也管城市里建筑和地块、建筑和邻居、一个街区里叠起来的归属类标签。
/// 每行写明场合（`at`）；行分两种：“碰”（两个标签相遇，出效果 `do`）和“给”（这个场合下
/// 那一边把标签给这一边，`give`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReactionDef {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// 默认不开的行：相邻的行由地图点名才开（`maps.json` 的 `reactions`）；战斗里的行由研究
    /// 加进来：持有带这一行的开关（`switch open_row`）的条令，这一方打出的反应才读它（第二段
    /// 反应）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dormant: bool,
    /// 场合和这一行的内容。
    #[serde(flatten)]
    pub row: ReactionRow,
    #[serde(default)]
    pub desc: String,
    /// Codex hint shown before the reaction has ever gone off (battle rows).
    #[serde(default)]
    pub hint: String,
}

/// 场合：两个标签在哪里碰上。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Occasion {
    /// 同一个目标身上：战斗里，两个状态类标签挂在同一个单位身上。
    Target,
    /// 同格：一座建筑和它脚下的地块。
    Tile,
    /// 相邻：一座建筑和四边的建筑。
    Adjacent,
    /// 叠到门槛：一个街区里同一个标签的层数。
    Stacked,
    /// 路过：小队走过自己的、没告急的格子，和格子上的建筑碰一次。
    Pass,
    /// 守城：来潮打到一格时，这一格和四边己方格子上正在用的建筑带着类别标签入场。
    Defend,
    /// 本街区：街区里的建筑，和别处给全街区的东西（往哪传 `{"space": "district"}`）。
    District,
    /// 挨着（#456 第 2 步）：小地图上两个不敌对的人挨上（以前是 `town.json` 的互动表）。
    Met,
}

impl Occasion {
    pub const ALL: [Occasion; 8] = [
        Occasion::Target,
        Occasion::Tile,
        Occasion::Adjacent,
        Occasion::Stacked,
        Occasion::Pass,
        Occasion::Defend,
        Occasion::District,
        Occasion::Met,
    ];

    #[inline]
    pub fn idx(self) -> usize {
        self as usize
    }
}

/// 一行的内容，按场合（`"at"`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum ReactionRow {
    /// 战斗里的一句：什么时候、条件（哪两个标签）、对谁、做什么、代价。
    Target(Sentence),
    /// 这一边是建筑，那一边是脚下的地块。
    Tile(Touch),
    /// 这一边是建筑，那一边是挨着的建筑。
    Adjacent(Touch),
    Stacked(Pile),
    /// 这一边是路过的小队，那一边是格子上的建筑。
    Pass(PassRow),
    /// 这一边是守城的一方（守军和来犯的敌人），那一边是入场的建筑。
    Defend(DefendRow),
    /// 这一边是街区里的建筑，那一边是给全街区的东西。
    District(DistrictRow),
    /// 这一边和那一边是小地图上挨着的两个人。
    Met(skirmish::MetRow),
}

impl ReactionRow {
    pub fn occasion(&self) -> Occasion {
        match self {
            ReactionRow::Target(_) => Occasion::Target,
            ReactionRow::Tile(_) => Occasion::Tile,
            ReactionRow::Adjacent(_) => Occasion::Adjacent,
            ReactionRow::Stacked(_) => Occasion::Stacked,
            ReactionRow::Pass(_) => Occasion::Pass,
            ReactionRow::Defend(_) => Occasion::Defend,
            ReactionRow::District(_) => Occasion::District,
            ReactionRow::Met(_) => Occasion::Met,
        }
    }
}

/// 城市里两样东西碰上（同格、相邻）：这一边带的标签碰上那一边带的。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Touch {
    pub meet: Meet,
    /// 只在那一边曾经就是这一边这种东西时才算（同格：地块曾经就是这种建筑）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_this: bool,
    /// “碰”：这一边得到什么（常驻的修正，`modify`）。
    #[serde(
        rename = "do",
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "verb::steps"
    )]
    pub then: Vec<sentence::Outcome>,
    /// “给”：那一边把碰上的那个标签给这一边几层。
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub give: i32,
    /// 按给的那一方（那一边的建筑）的等级放大（`layout::graded`）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_level: bool,
}

fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

/// 哪两个标签碰上（写法在 `data::grammar::meet`，这个游戏的标签）。
pub type Meet = grammar::meet::Meet<Tag>;
/// [`Meet::Cat`] 的两边。
pub type CatMeet = grammar::meet::CatMeet<Tag>;
pub use grammar::meet::SameTag;

/// 叠到门槛：一个街区里 `tag` 到了 `reach` 层。同一个标签的几行门槛递增，只算到了的最高
/// 一档。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pile {
    pub tag: Tag,
    pub reach: i32,
    /// 这一档给什么（常驻的修正）：`output` 给街区里带这个标签的建筑，`trust`、`militia` 给街区。
    #[serde(rename = "do", with = "verb::steps")]
    pub then: Vec<sentence::Outcome>,
}

/// 路过：小队走过自己的、没告急的格子上带 `tag` 的建筑。同一种标签一趟（循环是一圈）只碰
/// 一次，碰等级最高的那座（一样高取路上先到的）。行分两半，至少写一半：
///
/// - “给”（`give`）：建筑把几层状态标签给路过的队伍（站着的每个人），或者记在这一趟上、下一场
///   开场挂到一名敌人身上。
/// - “碰”（`do`）：队伍当场得到什么。只认三种步：治疗（`heal`，`of: max_hp`、`to: all_allies`：
///   倒下的也站起来）、用掉标签（`set` 层数为零）、中途入库（`switch` 的 `bank`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PassRow {
    /// 建筑带的归属类标签。
    pub tag: Tag,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub give: Option<PassGift>,
    #[serde(
        rename = "do",
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "verb::steps"
    )]
    pub then: Vec<sentence::Outcome>,
}

/// 路过时给的：几层哪个状态标签，给谁。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassGift {
    pub tag: Tag,
    pub n: i32,
    #[serde(default)]
    pub to: GiftTo,
}

/// 路过给的标签落在谁身上。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GiftTo {
    /// 路过的队伍里站着的每个人，下一场进场时带着。
    #[default]
    Squad,
    /// 下一场开场，一名敌人（按格子定，预演和实战一样）。
    Foe,
}

/// 本街区：街区里有东西给全街区 `tag`（`Gift::Cat`，往哪传 `{"space": "district"}`）时，
/// 街区里正在干活的建筑得到什么。给的每一份各算一次；`by_level` 按给的那一座的等级放大。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DistrictRow {
    /// 给全街区的名字（类别标签，也可以和某个标签同名）。
    pub tag: String,
    /// 只对这种建筑（定义 id）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_level: bool,
    /// 常驻的修正：建筑的 `output`（可只改一种资源 `res`），街区的 `talent`；或者街区的规则
    /// 开关（`switch cohabit`）。
    #[serde(rename = "do", with = "verb::steps")]
    pub then: Vec<sentence::Outcome>,
}

/// 守城：来潮打到一格时，入场的建筑（被打的那一格自己的，和四边己方格子上正在用的；停工、
/// 告急的不算）带着 `tag`。同一种标签每多一座入场的建筑这一行多算一次，最多算
/// `balance.json` 的 `defend_layers_max` 次（层数上限）。行分两半，至少写一半：
///
/// - “给”（`give`）：开场给守军各几层（`to: defenders`），或者给来犯的敌人各几层（`to: foes`，
///   每一波进场的敌人都给）。是普通的状态标签，留到这一场来潮打完。
/// - “碰”（`do`）：只认四种步。治疗（`heal`，`of: max_hp`、`to: all_allies`）和用掉标签（`set`
///   层数为零）在每打完一波、下一波来之前对每个还站着的守军做；`switch` 的 `spoils` 是守住的话
///   多拿一份残骸；`modify surge`（万分比）改这一场来潮的强弱（和街区政策的同一种修正，乘在
///   来潮的倍数上）。
///
/// 读什么二选一：`tag` 是入场的建筑带的归属类标签（同一种标签每多一座多算一次）；`mark` 是被打
/// 的那一格带的地块标签（范围光环读的一方，只算一次）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefendRow {
    /// 入场的建筑带的归属类标签。和 `mark` 二选一。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<Tag>,
    /// 范围光环读的一方：被打的那一格带着这个地块标签（`hooks::PLOT_MARKS`，别处的建筑往几格
    /// 之内给的，`Cycle::has_mark`），这一行算一次，记在给它的那座建筑名下（最近的一座）。和
    /// `tag` 二选一。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub give: Option<DefendGift>,
    #[serde(
        rename = "do",
        default,
        skip_serializing_if = "Vec::is_empty",
        with = "verb::steps"
    )]
    pub then: Vec<sentence::Outcome>,
}

/// 守城时给的：几层哪个状态标签，给哪一边。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefendGift {
    pub tag: Tag,
    pub n: i32,
    pub to: DefendTo,
}

/// 守城时给的标签落在哪一边。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefendTo {
    /// 守军各一份（开场）。
    Defenders,
    /// 来犯的敌人各一份（每一波进场时）。
    Foes,
}

impl DefendRow {
    /// 开场给的写成一句入场的句式（场合的句式，`who`：守军是 `side`，敌人是 `foes`）。
    pub fn opening(&self) -> Option<Sentence> {
        let g = self.give?;
        Some(Sentence {
            when: sentence::When::Enter,
            conds: vec![].into(),
            who: match g.to {
                DefendTo::Defenders => sentence::Who::Side,
                DefendTo::Foes => sentence::Who::Foes,
            },
            then: vec![sentence::Outcome::Add {
                q: condition::Qty::Stacks,
                tag: Some(g.tag),
                n: g.n,
                bp: 0,
                of: None,
                per: sentence::Per::Once,
                to: sentence::Rel::Main,
            }]
            .into(),
            cost: Default::default(),
        })
    }

    /// 每打完一波替每个守军做的步（`do` 里除了开关和来潮的修正的）。
    pub fn between_waves(&self) -> Vec<sentence::Outcome> {
        self.then
            .iter()
            .filter(|o| {
                !matches!(
                    o,
                    sentence::Outcome::Switch(_)
                        | sentence::Outcome::Modify(sentence::Modifier::Surge { .. })
                )
            })
            .cloned()
            .collect()
    }

    /// 这一场来潮的强弱改多少（万分比，`modify surge` 加起来；0：不改）。
    pub fn surge_bp(&self) -> i32 {
        self.then
            .iter()
            .map(|o| match o {
                sentence::Outcome::Modify(sentence::Modifier::Surge { bp }) => *bp,
                _ => 0,
            })
            .sum()
    }

    /// 守住时多拿几份残骸（`switch spoils`）。
    pub fn spoils(&self) -> i32 {
        self.then
            .iter()
            .filter(|o| matches!(o, sentence::Outcome::Switch(sentence::Switch::Spoils)))
            .count() as i32
    }
}

impl ReactionDef {
    /// Its name as a mention of the row.
    pub fn said(&self) -> String {
        refs::RefKind::Reaction.mark(&self.id, &self.name)
    }

    pub fn desc_said(&self) -> String {
        if crate::l10n::refs_on() && !self.desc.is_empty() {
            crate::l10n::fmt(&format!("reaction.{}.desc", self.id), &[])
        } else {
            self.desc.clone()
        }
    }

    /// 研究加的战斗里的行（第二段反应）：默认不开，条令打开。
    pub fn by_research(&self) -> bool {
        self.dormant && self.in_battle().is_some()
    }

    /// 这一行读的反应牌：点名的那几张；条件里写的是“落下的是一张反应牌”（`family: reaction`）
    /// 就是全部。
    pub fn card_reads(&self) -> Vec<Tag> {
        let Some(s) = self.in_battle() else {
            return Vec::new();
        };
        let any = s.conds.iter().any(|c| {
            matches!(c, Check::General(g) if g.walk().iter().any(|x| matches!(
                x,
                condition::Condition::Event(condition::EventFilter {
                    family: Some(TagFamily::Reaction),
                    ..
                })
            )))
        });
        if any {
            return Tag::cards().collect();
        }
        s.reads().into_iter().filter(|t| t.is_card()).collect()
    }

    /// 打开这一行的条令（研究加的行才有），按内容顺序第一条。
    pub fn opener(&self) -> Option<&'static DoctrineDef> {
        let me = RowId::named(&self.id)?;
        content().doctrines.iter().find(|d| {
            d.effects.iter().any(|s| {
                s.does(|o| *o == sentence::Outcome::Switch(sentence::Switch::OpenRow { row: me }))
            })
        })
    }

    /// 战斗里的一行（同一目标身上）的句式。
    pub fn in_battle(&self) -> Option<&Sentence> {
        match &self.row {
            ReactionRow::Target(s) => Some(s),
            _ => None,
        }
    }

    /// The two tags that meet on one target (battle rows).
    pub fn pair(&self) -> Option<(Tag, Tag)> {
        self.in_battle()?.conds.iter().find_map(|c| match c {
            Check::Pair { a, b } => Some((*a, *b)),
            _ => None,
        })
    }

    /// 这一行在读内容时查得出的毛病。
    fn problems(&self) -> Vec<String> {
        use sentence::{Modifier, Outcome};
        let mut errs = Vec::new();
        let mut bad = |b: bool, msg: &str| {
            if b {
                errs.push(format!("reaction {}: {msg}", self.id));
            }
        };
        let only = |then: &[Outcome], ok: fn(&Modifier) -> bool| {
            then.iter()
                .all(|o| matches!(o, Outcome::Modify(m) if ok(m)))
        };
        match &self.row {
            // A base row is two tags meeting; a row research adds reads a reaction card.
            ReactionRow::Target(s) => {
                if self.dormant {
                    bad(
                        self.card_reads().is_empty(),
                        "a row research adds reads a reaction card",
                    );
                    bad(
                        s.when != sentence::When::TagLanded,
                        "a row research adds goes off as a card lands",
                    )
                } else {
                    bad(self.pair().is_none(), "names no pair of tags")
                }
            }
            ReactionRow::Tile(t) | ReactionRow::Adjacent(t) => {
                let tile = self.row.occasion() == Occasion::Tile;
                bad(
                    t.meet.tags().iter().any(|x| x.is_state()),
                    "buildings and plots carry origin tags",
                );
                bad(
                    (t.give != 0) == !t.then.is_empty(),
                    "a row either gives (`give`) or meets (`do`)",
                );
                bad(t.give < 0, "`give` cannot be negative");
                bad(t.give != 0 && !tile, "only a plot gives its tag so far");
                bad(
                    t.was_this && !tile,
                    "`was_this` is about the plot under a building",
                );
                // A building gets output; what reads a category (homes) gets trust.
                let cat = matches!(t.meet, Meet::Cat(_));
                bad(cat && tile, "a row reading a category is an adjacent one");
                bad(
                    !cat && !only(&t.then, |m| matches!(m, Modifier::Output { res: None, .. })),
                    "a building that meets something gets `modify output`",
                );
                bad(
                    cat && !only(&t.then, |m| matches!(m, Modifier::Trust { .. })),
                    "a row reading a category gets `modify trust`",
                );
                bad(
                    t.by_level && tile,
                    "`by_level` scales by the building next door",
                );
            }
            ReactionRow::Pass(p) => {
                use condition::Qty;
                use sentence::{Of, Per, Rel, Switch};
                bad(p.tag.is_state(), "a squad passes a building's origin tag");
                bad(
                    p.give.is_none() && p.then.is_empty(),
                    "a pass row gives (`give`) or does (`do`) something",
                );
                if let Some(g) = &p.give {
                    bad(!g.tag.is_state(), "a pass row gives a state tag");
                    bad(g.n < 1, "a pass row gives at least one stack");
                }
                bad(
                    !p.then.iter().all(|o| match o {
                        Outcome::Heal {
                            of, per, to, scale, ..
                        } => {
                            *of == Of::MaxHp
                                && *per == Per::Once
                                && *to == Rel::AllAllies
                                && scale.is_none()
                        }
                        Outcome::Set { q, n, .. } => *q == Qty::Stacks && *n == 0,
                        Outcome::Switch(Switch::Bank) => true,
                        _ => false,
                    }),
                    "a pass row does `heal` (max_hp, all_allies), `set` stacks to 0 or `switch` bank",
                );
            }
            ReactionRow::Met(m) => {
                bad(
                    m.meet.iter().any(|t| t.is_held()),
                    "people meet with their origin tags",
                );
            }
            ReactionRow::Defend(p) => {
                use condition::Qty;
                use sentence::{Of, Per, Rel, Switch};
                bad(
                    p.tag.is_some() == p.mark.is_some(),
                    "a defend row reads a building's tag (`tag`) or the struck tile's plot mark (`mark`)",
                );
                bad(
                    p.tag.is_some_and(|t| t.is_state()),
                    "a building enters a defence with its origin tag",
                );
                // 范围光环读的一方: a plot mark given from around (declared in `plot_marks`,
                // checked with the content in `validate`); the ones the rules leave (owned, fog)
                // have nobody who gives them.
                bad(
                    p.mark
                        .as_deref()
                        .is_some_and(|m| hooks::PLOT_MARKS.contains(&m)),
                    "`mark` is a plot mark given from around (`plot_marks`), not owned or fog",
                );
                bad(
                    p.give.is_none() && p.then.is_empty(),
                    "a defend row gives (`give`) or does (`do`) something",
                );
                if let Some(g) = &p.give {
                    bad(!g.tag.is_state(), "a defend row gives a state tag");
                    bad(g.n < 1, "a defend row gives at least one stack");
                }
                bad(
                    !p.then.iter().all(|o| match o {
                        Outcome::Heal {
                            of, per, to, scale, ..
                        } => {
                            *of == Of::MaxHp
                                && *per == Per::Once
                                && *to == Rel::AllAllies
                                && scale.is_none()
                        }
                        Outcome::Set { q, n, .. } => *q == Qty::Stacks && *n == 0,
                        Outcome::Switch(Switch::Spoils) => true,
                        Outcome::Modify(Modifier::Surge { .. }) => true,
                        _ => false,
                    }),
                    "a defend row does `heal` (max_hp, all_allies), `set` stacks to 0, `switch` spoils or `modify` surge",
                );
            }
            ReactionRow::District(p) => {
                bad(p.then.is_empty(), "a district row does something");
                bad(
                    p.then.iter().any(|o| {
                        !matches!(
                            o,
                            sentence::Outcome::Modify(
                                Modifier::Output { .. } | Modifier::Talent { .. }
                            ) | sentence::Outcome::Switch(sentence::Switch::Cohabit)
                        )
                    }),
                    "a district row gives `modify output` or `talent`, or `switch cohabit`",
                );
            }
            ReactionRow::Stacked(p) => {
                bad(p.tag.is_state(), "a district stacks origin tags");
                bad(p.reach < 1, "`reach` is at least one");
                bad(
                    !only(&p.then, |m| {
                        matches!(
                            m,
                            Modifier::Output { res: None, .. }
                                | Modifier::Trust { .. }
                                | Modifier::Militia { .. }
                        )
                    }),
                    "a stack gives `modify` output, trust or militia",
                );
            }
        }
        errs
    }
}

/// 反应表按场合分好的行号（表里的先后不变）；叠到门槛的行再按标签分组。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReactionIndex {
    by_occasion: [Vec<u16>; 8],
    piles: Vec<(Tag, Vec<u16>)>,
}

impl ReactionIndex {
    fn of(rows: &[ReactionDef]) -> Self {
        let mut ix = ReactionIndex::default();
        for (i, r) in rows.iter().enumerate() {
            ix.by_occasion[r.row.occasion().idx()].push(i as u16);
            if let ReactionRow::Stacked(p) = &r.row {
                match ix.piles.iter_mut().find(|(t, _)| *t == p.tag) {
                    Some((_, v)) => v.push(i as u16),
                    None => ix.piles.push((p.tag, vec![i as u16])),
                }
            }
        }
        ix
    }
}

/// A tag's numbers, per stack (see `Tag::taken_bp` and friends). Unused ones stay 0.
#[derive(Copy, Clone, Debug, Default, Serialize, Deserialize)]
pub struct TagNum {
    #[serde(skip)]
    pub max: i32,
    #[serde(default)]
    pub taken_bp: i32,
    #[serde(default)]
    pub dealt_bp: i32,
    #[serde(default)]
    pub dot_bp: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TagDef {
    pub id: Tag,
    /// 上级（族，#404）：这个标签属于哪一个更大的标签，例：火的上级是元素。反应表里写在上级
    /// 上的行，按标签查表时展开到它下面的每一个；同一对上具体的盖过族的。不写是顶层。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Tag>,
    /// 族: a state (stacks, used up by reactions) or an origin (never used up). Clients are sent
    /// every tag with its family (`client::view::content_view`).
    pub family: TagFamily,
    #[serde(default)]
    pub name: String,
    /// 图标（族可以不写）。
    #[serde(default)]
    pub icon: String,
    /// The most stacks a fighter holds (state tags; an origin tag is not stacked on a fighter).
    #[serde(default)]
    pub max: i32,
    #[serde(flatten)]
    pub num: TagNum,
    #[serde(default)]
    pub desc: String,
    // The behaviours below are read by the battle rules only; clients are sent the fields above,
    // as before.
    /// How `taken_bp` combines.
    #[serde(default, skip_serializing)]
    pub taken_mode: TakenMode,
    /// Stacks that wear off each time the round-start damage (`dot_bp`) ticks.
    #[serde(default, skip_serializing)]
    pub dot_decay: i32,
    /// Stacks lost each time the bearer is hit; they count as consumed.
    #[serde(default, skip_serializing)]
    pub lose_on_hit: i32,
    /// The stacks are not counted: there is one while this gauge of the bearer is above zero.
    /// Sent to clients (a tag that is a gauge's shadow is drawn with the gauge, not as a chip).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backed_by: Option<Gauge>,
    /// 标签留多久（状态类必写）：`trip` 只管这一趟（路过建筑给的留到这一趟回家），`always` 一直
    /// 带着（会带标签的地图上打完一场还留在身上，过医疗建筑、治疗、倒下才清）。见 [`Lasts`]。
    #[serde(default, skip_serializing)]
    pub lasts: Option<Lasts>,
    /// The operative experience counter (`exp_traits.json` `counter`) that the stacks of this tag
    /// put on an operative in a fight add to, if any.
    #[serde(default, skip_serializing)]
    pub received_counter: Option<String>,
    /// 角色标签（#378）：归属类里写给角色的那些，是哪一类（职业、性格、爱好、行为、阵营）。
    /// 角色定义的 `labels` 只收这种标签。
    #[serde(default, skip_serializing)]
    pub of: Option<CharTag>,
    /// 性格标签带的参战条件（#378：性格只改参战条件）。角色自己没写 `join` 时用它。
    #[serde(default, skip_serializing)]
    pub join: Option<grammar::sides::Join>,
}

/// 角色标签的类（[`TagDef::of`]）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharTag {
    /// 职业：干什么活的。
    Job,
    /// 性格。
    Temper,
    /// 爱好。
    Hobby,
    /// 行为：在地图上怎么走（守点、巡逻、追猎……），一人最多一个。
    Act,
    /// 阵营：敌友看它（`rules::sides`），一人最多一个。
    Faction,
}

// ---------------------------------------------------------------------------
// The content bundle
// ---------------------------------------------------------------------------

pub struct Content {
    pub tags: Vec<TagDef>,
    pub skills: defs::IdTable<SkillDef>,
    pub traits: BTreeMap<String, TraitDef>,
    pub exp_traits: Vec<ExpTraitDef>,
    /// What happening to an operative adds to which experience counter (`counters.json`).
    pub counters: Vec<counters::CounterRule>,
    /// How a new cycle starts (`start.json`).
    pub start: start::Start,
    /// 经历计数表的订阅表：每种事件由哪几行听（`counters::index`）。
    pub counter_subs: Vec<Vec<u16>>,
    /// Map events some condition counts (`{"count": …}`), by `EventKind::idx`: the event bus keeps
    /// a per-cycle count of these (`Cycle::done`).
    pub counted: [bool; event::EventKind::N],
    pub classes: BTreeMap<String, ClassDef>,
    pub enemies: BTreeMap<String, EnemyDef>,
    pub facilities: Vec<FacilityDef>,
    pub professions: Vec<ProfessionDef>,
    pub mixed: Vec<MixedDef>,
    pub district_traits: Vec<String>,
    /// 街区色板（`world.json` 的 `district_colors`），街区存的是这里的编号。
    pub district_colors: Vec<DistrictColorDef>,
    pub rift_kinds: Vec<RiftKindDef>,
    /// 敌人的族（`world.json` 的 `kins`）。
    pub kins: Vec<KinDef>,
    pub modifiers: Vec<ModifierDef>,
    pub specials: Vec<SpecialDef>,
    pub policies: Vec<PolicyDef>,
    pub equipment: Vec<EquipDef>,
    pub rules: Vec<RuleDef>,
    /// 只由内容给出的地块标签（[`PlotMarkDef`]）。
    pub plot_marks: Vec<PlotMarkDef>,
    /// 阵营关系表（`world.json` 的 `relations`，#378）。
    pub relations: Vec<grammar::sides::Relation<Tag>>,
    /// 反应表（`reactions.json`），所有场合的行，表里的先后。
    pub reactions: Vec<ReactionDef>,
    /// 反应表按场合分好的行号（[`Content::rows`]）。
    pub reaction_index: ReactionIndex,
    pub doctrines: Vec<DoctrineDef>,
    pub armory: Vec<ArmoryDef>,
    pub tasks: Vec<TaskDef>,
    /// 任务板（`missions.json`，#259）。
    pub missions: Vec<missions::MissionDef>,
    /// Fixed maps (`maps.json`).
    pub maps: Vec<maps::MapDef>,
    /// 小地图（`skirmish.json`，#288）。
    pub skirmishes: Vec<skirmish::SkirmishDef>,
    /// 小地图的地形（`terrains.json`）。
    pub terrains: Vec<skirmish::TerrainDef>,
    /// 小地图的道具（`kits.json`）。
    pub kits: Vec<skirmish::KitDef>,
    /// 镇上的规矩（`town.json`）：人和人的互动、店。
    pub town: skirmish::TownFile,
    /// 据点的规矩（`stronghold.json`）：建筑外壳、家具入账。
    pub stronghold: skirmish::StrongholdFile,
    /// 小地图上各组每回合挑事做的优先表（`motives.json`）。
    pub motives: Vec<skirmish::Motive>,
    /// 见闻里的陈述收哪些角色（`claims.json`）。
    pub claims: grammar::claim::Grammar<vocab::Game>,
    /// The defenders that are not operatives (`characters.json`, with `backing`): the HQ guard and the militia.
    pub defenders: BTreeMap<String, defs::DefenderDef>,
    /// NPC（`characters.json` 里不招募、不刷出、不守城的，#378）：被救的人质等。
    pub npcs: BTreeMap<String, CharDef>,
    /// Every kind above that is a thing in the world, as one definition table (`defs`).
    pub defs: defs::DefTable,
    /// Definitions carrying an "every so often" effect, in id order (`mech/timed.rs`).
    pub timed: Vec<crate::kernel::entity::DefId>,
    /// Ids used by two kinds (kept namespaced in `defs`; validation reports them).
    pub def_clashes: Vec<String>,
    pub balance: Balance,
    /// The unlock registry (`unlocks.json`).
    pub unlocks: unlocks::Registry,
    /// Departments (`departments.json`).
    pub departments: unlocks::Departments,
}

impl Content {
    /// 所有角色定义（#378）：职业、敌人、守军、NPC。
    pub fn characters(&self) -> impl Iterator<Item = &CharDef> {
        self.classes
            .values()
            .chain(self.enemies.values())
            .chain(self.defenders.values())
            .chain(self.npcs.values())
    }

    /// 救出来的这个人进家当哪个职业：写的是职业就是它，是别的角色就看它的 `recruit_as`。
    pub fn recruit_class<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        if self.classes.contains_key(id) {
            return Some(id);
        }
        self.characters()
            .find(|x| x.id == id)
            .and_then(|x| x.recruit_as.as_deref())
    }

    pub fn facility(&self, id: &str) -> Option<&FacilityDef> {
        self.facilities.iter().find(|f| f.id == id)
    }
    pub fn profession(&self, id: &str) -> Option<&ProfessionDef> {
        self.professions.iter().find(|p| p.id == id)
    }
    pub fn kin(&self, id: &str) -> Option<&KinDef> {
        self.kins.iter().find(|k| k.id == id)
    }
    pub fn modifier(&self, id: &str) -> Option<&ModifierDef> {
        self.modifiers.iter().find(|m| m.id == id)
    }
    pub fn rift_kind(&self, id: &str) -> Option<&RiftKindDef> {
        self.rift_kinds.iter().find(|r| r.id == id)
    }

    /// A plot mark only content gives (`world.json` `plot_marks`), by id.
    pub fn plot_mark(&self, id: &str) -> Option<&PlotMarkDef> {
        self.plot_marks.iter().find(|m| m.id == id)
    }
    pub fn policy(&self, id: &str) -> Option<&PolicyDef> {
        self.policies.iter().find(|p| p.id == id)
    }
    pub fn special(&self, id: &str) -> Option<&SpecialDef> {
        self.specials.iter().find(|s| s.id == id)
    }
    pub fn equip(&self, id: &str) -> Option<&EquipDef> {
        self.equipment.iter().find(|e| e.id == id)
    }
    pub fn doctrine(&self, id: &str) -> Option<&DoctrineDef> {
        self.doctrines.iter().find(|p| p.id == id)
    }
    pub fn reaction(&self, id: &str) -> Option<&ReactionDef> {
        self.reactions.iter().find(|r| r.id == id)
    }
    /// 反应表里一个场合的行，按表里的先后。
    pub fn rows(&self, at: Occasion) -> impl Iterator<Item = &ReactionDef> + Clone + '_ {
        self.reaction_index.by_occasion[at.idx()]
            .iter()
            .map(|&i| &self.reactions[i as usize])
    }
    /// 战斗里的行（同一目标身上）和它们的句式，按表里的先后。
    pub fn battle_rows(&self) -> impl Iterator<Item = (&ReactionDef, &Sentence)> + Clone + '_ {
        self.rows(Occasion::Target)
            .filter_map(|r| Some((r, r.in_battle()?)))
    }
    /// 同一目标身上那个场合的行号，按表里的先后（战斗的规则书 `battle::Book` 拿它）。
    pub fn target_rows(&self) -> &[u16] {
        &self.reaction_index.by_occasion[Occasion::Target.idx()]
    }
    /// 战斗里的行和各自相遇的两个标签，按表里的先后。
    pub fn pairs(&self) -> impl Iterator<Item = (&ReactionDef, Tag, Tag)> + Clone + '_ {
        self.rows(Occasion::Target)
            .filter_map(|r| r.pair().map(|(a, b)| (r, a, b)))
    }
    /// 叠到门槛的行，按标签分组（标签按在表里第一次出现的先后，组里按表里的先后）。
    pub fn piles(
        &self,
    ) -> impl Iterator<Item = (Tag, impl Iterator<Item = &ReactionDef> + '_)> + '_ {
        self.reaction_index
            .piles
            .iter()
            .map(|(t, v)| (*t, v.iter().map(|&i| &self.reactions[i as usize])))
    }
    pub fn rule(&self, id: &str) -> Option<&RuleDef> {
        self.rules.iter().find(|r| r.id == id)
    }
    pub fn armory_track(&self, id: &str) -> Option<&ArmoryDef> {
        self.armory.iter().find(|a| a.id == id)
    }
    /// A fixed map (`maps.json`).
    pub fn map(&self, id: &str) -> Option<&maps::MapDef> {
        self.maps.iter().find(|m| m.id == id)
    }
    /// 任务板上的一条（`missions.json`）。
    pub fn mission(&self, id: &str) -> Option<&missions::MissionDef> {
        self.missions.iter().find(|m| m.id == id)
    }
    /// A small map (`skirmish.json`).
    pub fn skirmish(&self, id: &str) -> Option<&skirmish::SkirmishDef> {
        self.skirmishes.iter().find(|m| m.id == id)
    }

    /// A small-map item (`kits.json`).
    pub fn kit(&self, id: &str) -> Option<&skirmish::KitDef> {
        self.kits.iter().find(|k| k.id == id)
    }

    /// The small-map terrain written as `glyph` (`terrains.json`).
    pub fn terrain(&self, glyph: char) -> Option<&skirmish::TerrainDef> {
        self.terrains.iter().find(|t| t.glyph == glyph)
    }
    /// A definition from the one table (`defs`).
    pub fn def(&self, id: &str) -> Option<&defs::EntityDef> {
        self.defs.get(id)
    }

    /// 内容表里“向下到头”的给出（docs/design-v2-tag-flow.md 5.4 第 8 条：单列，便于审），
    /// 按定义 id。
    pub fn gives_all_the_way_down(&self) -> Vec<(&str, &defs::Give)> {
        self.defs
            .values()
            .flat_map(|d| {
                d.gives
                    .iter()
                    .filter(|g| g.all_the_way_down())
                    .map(move |g| (d.id.as_str(), g))
            })
            .collect()
    }
}

/// Every content file, embedded once: `load` parses them and `fingerprint` hashes them.
const FILES: &[(&str, &str)] = &[
    ("tags.json", include_str!("../../content/tags.json")),
    (
        "resources.json",
        include_str!("../../content/resources.json"),
    ),
    ("stats.json", include_str!("../../content/stats.json")),
    ("skills.json", include_str!("../../content/skills.json")),
    ("traits.json", include_str!("../../content/traits.json")),
    (
        "exp_traits.json",
        include_str!("../../content/exp_traits.json"),
    ),
    ("counters.json", include_str!("../../content/counters.json")),
    ("start.json", include_str!("../../content/start.json")),
    (
        "characters.json",
        include_str!("../../content/characters.json"),
    ),
    (
        "facilities.json",
        include_str!("../../content/facilities.json"),
    ),
    (
        "professions.json",
        include_str!("../../content/professions.json"),
    ),
    ("world.json", include_str!("../../content/world.json")),
    ("balance.json", include_str!("../../content/balance.json")),
    (
        "reactions.json",
        include_str!("../../content/reactions.json"),
    ),
    (
        "doctrines.json",
        include_str!("../../content/doctrines.json"),
    ),
    ("tasks.json", include_str!("../../content/tasks.json")),
    ("missions.json", include_str!("../../content/missions.json")),
    (
        "armory_tracks.json",
        include_str!("../../content/armory_tracks.json"),
    ),
    ("unlocks.json", include_str!("../../content/unlocks.json")),
    (
        "departments.json",
        include_str!("../../content/departments.json"),
    ),
    ("maps.json", include_str!("../../content/maps.json")),
    ("skirmish.json", include_str!("../../content/skirmish.json")),
    ("terrains.json", include_str!("../../content/terrains.json")),
    ("kits.json", include_str!("../../content/kits.json")),
    ("town.json", include_str!("../../content/town.json")),
    (
        "stronghold.json",
        include_str!("../../content/stronghold.json"),
    ),
    ("motives.json", include_str!("../../content/motives.json")),
    ("claims.json", include_str!("../../content/claims.json")),
];

/// `claims.json`：陈述的语法。
#[derive(Deserialize)]
struct ClaimsFile {
    grammar: grammar::claim::Grammar<vocab::Game>,
}

fn parse<T: for<'de> Deserialize<'de>>(name: &str) -> T {
    let text = FILES
        .iter()
        .find(|f| f.0 == name)
        .unwrap_or_else(|| panic!("content/{name}: not embedded"))
        .1;
    serde_json::from_str(text).unwrap_or_else(|e| panic!("content/{name}: {e}"))
}

/// `maps.json`：每张图在它自己的棋盘里读（#245），图里写的格子标签按这张图换成下标。
fn parse_maps() -> Vec<maps::MapDef> {
    let all: Vec<serde_json::Value> = parse("maps.json");
    all.into_iter()
        .map(|v| {
            let b = match v.get("board") {
                Some(b) => serde_json::from_value(b.clone())
                    .unwrap_or_else(|e| panic!("content/maps.json board: {e}")),
                None => *board::default_board(),
            };
            board::on(b, || serde_json::from_value(v))
                .unwrap_or_else(|e| panic!("content/maps.json: {e}"))
        })
        .collect()
}

/// Game version fingerprint for play sessions (docs/eval-interface.md, manifest `build`): FNV-1a
/// 64 over the state's save version, every embedded content file (with `balance.json`) and any
/// balance patch, first 8 hex digits. Only a hint: engine code changes do not move it. Callers
/// use `mech::fingerprint`, which knows the save version.
pub fn fingerprint(save_version: u32) -> String {
    let mut s = format!("save:{}\n", save_version);
    for (name, text) in FILES.iter() {
        s += &format!("{name}:{}\n{text}\n", text.len());
    }
    if let Some(p) = BALANCE_PATCH.get() {
        s += &format!("patch:{}\n", serde_json::to_string(p).unwrap_or_default());
    }
    crate::kernel::hash::fnv64(s.as_bytes())[..8].to_string()
}

/// `balance.json` with the balance patch (if any) laid over it.
fn balance_value() -> serde_json::Value {
    let mut v: serde_json::Value = parse("balance.json");
    if let (Some(patch), Some(obj)) = (BALANCE_PATCH.get(), v.as_object_mut()) {
        for (k, x) in patch {
            obj.insert(k.clone(), x.clone());
        }
    }
    v
}

/// Replace every `{"balance": "<name>"}` in a content file by that top-level number of
/// `balance.json` (patched or not).
fn from_balance(v: &mut serde_json::Value, balance: &serde_json::Value) {
    use serde_json::Value;
    match v {
        Value::Object(m) => {
            if let (1, Some(Value::String(k))) = (m.len(), m.get("balance")) {
                let n = balance
                    .get(k)
                    .filter(|n| n.is_number())
                    .unwrap_or_else(|| panic!("balance.json has no number {k}"));
                *v = n.clone();
                return;
            }
            m.values_mut().for_each(|x| from_balance(x, balance));
        }
        Value::Array(a) => a.iter_mut().for_each(|x| from_balance(x, balance)),
        _ => {}
    }
}

fn load() -> Content {
    // Content names are looked up in the active language from here on.
    crate::l10n::freeze();
    // In tag order (`Tag::idx`): the state tags, then the origin tags.
    let mut tags: Vec<TagDef> = parse("tags.json");
    tags.sort_by_key(|t| t.id);
    for (i, t) in tags.iter().enumerate() {
        assert_eq!(t.id.idx(), i, "tags.json: tag order");
    }
    let skills: Vec<SkillDef> = parse("skills.json");
    let traits: Vec<TraitDef> = parse("traits.json");
    let exp_traits: Vec<ExpTraitDef> = parse("exp_traits.json");
    let counters: Vec<counters::CounterRule> = parse("counters.json");
    let start: start::Start = parse("start.json");
    // 角色（#378）：队员的职业、敌人、守军在一个文件里，按带哪种规则分进三张表。
    let mut classes: Vec<ClassDef> = Vec::new();
    let mut enemies: Vec<EnemyDef> = Vec::new();
    let mut defenders: Vec<CharDef> = Vec::new();
    let mut npcs: Vec<CharDef> = Vec::new();
    for x in parse::<Vec<CharDef>>("characters.json") {
        match x.role() {
            Some(Role::Class) => classes.push(x),
            Some(Role::Enemy) => enemies.push(x),
            Some(Role::Defender) => defenders.push(x),
            Some(Role::Npc) => npcs.push(x),
            None => panic!(
                "content/characters.json: {} has more than one of side, terrain, backing",
                x.id
            ),
        }
    }
    let mut facilities: Vec<FacilityDef> = parse("facilities.json");
    let mut shared: Vec<String> = Vec::new();
    if let Some(o) = OVERLAY.get() {
        shared.extend(o.classes.iter().map(|x| x.id.clone()));
        shared.extend(o.facilities.iter().map(|x| x.id.clone()));
        shared.extend(o.equipment.iter().map(|x| x.id.clone()));
        classes.extend(o.classes.iter().cloned());
        facilities.extend(o.facilities.iter().cloned());
    }
    let prof: ProfessionsFile = parse("professions.json");
    let mut world: WorldFile = parse("world.json");
    if let Some(o) = OVERLAY.get() {
        world.equipment.extend(o.equipment.iter().cloned());
    }
    // 族的行为规则（第一层）抄到这一族的每个敌人身上。
    for e in &mut enemies {
        if let Some(k) = e
            .kin
            .as_ref()
            .and_then(|k| world.kins.iter().find(|x| &x.id == k))
        {
            e.kin_effects = k.layers.first().cloned().unwrap_or_default();
        }
    }
    // 性格标签带的参战条件抄到角色身上（角色自己写了 `join` 的以自己为准）。
    for x in classes
        .iter_mut()
        .chain(enemies.iter_mut())
        .chain(defenders.iter_mut())
        .chain(npcs.iter_mut())
    {
        x.temper_join = x.labels.iter().find_map(|t| tags[t.idx()].join);
    }
    let balance: Balance = serde_json::from_value(balance_value())
        .unwrap_or_else(|e| panic!("content/balance.json: {e}"));
    // A number in the reaction table may be written as the name of a top-level number of
    // `balance.json` (`{"balance": "former_bonus_bp"}`), so one number has one home.
    let mut rows: serde_json::Value = parse("reactions.json");
    from_balance(&mut rows, &balance_value());
    let reactions: Vec<ReactionDef> =
        serde_json::from_value(rows).unwrap_or_else(|e| panic!("content/reactions.json: {e}"));
    let doctrines: Vec<DoctrineDef> = parse("doctrines.json");
    let tasks: Vec<TaskDef> = parse("tasks.json");
    let skirmishes: Vec<skirmish::SkirmishDef> = parse("skirmish.json");
    let terrains: Vec<skirmish::TerrainDef> = parse("terrains.json");
    let kits: Vec<skirmish::KitDef> = parse("kits.json");
    let mut town: skirmish::TownFile = parse("town.json");
    // 人和人碰上会怎样写在反应表里（场合“挨着”），小地图按表里的先后读。
    town.mingle = reactions
        .iter()
        .filter_map(|r| match &r.row {
            ReactionRow::Met(m) => Some(m.to_mingle(&r.id)),
            _ => None,
        })
        .collect();
    let stronghold: skirmish::StrongholdFile = parse("stronghold.json");
    let motives: skirmish::MotiveFile = parse("motives.json");
    let claims: ClaimsFile = parse("claims.json");
    let mut missions: Vec<missions::MissionDef> = parse("missions.json");
    // 任务的敌人只写在它的小地图里（#288）：几波就是小地图里的组，按写的先后。
    for m in &mut missions {
        if let Some(map) = skirmishes.iter().find(|x| Some(&x.id) == m.map.as_ref()) {
            if m.waves.is_empty() {
                m.waves = map.groups.iter().map(|g| g.foes.clone()).collect();
            }
        }
    }
    let mut armory: Vec<ArmoryDef> = parse("armory_tracks.json");
    if let Some(o) = OVERLAY.get() {
        armory.extend(o.armory.iter().cloned());
    }
    let unlocks: unlocks::Registry = parse("unlocks.json");
    let departments: unlocks::Departments = parse("departments.json");
    let mut maps = parse_maps();
    for m in &mut maps {
        if m.unlocks.is_empty() {
            m.unlocks = start.profile.clone();
        }
        // 写了小地图的格子：大地图车轮战的几波就是小地图的全部组（敌人只定义一份）。
        for t in m.legend.values_mut() {
            if let Some(map) = t
                .skirmish
                .as_ref()
                .and_then(|x| skirmishes.iter().find(|s| &s.id == x))
            {
                if t.waves.is_empty() {
                    t.waves = map.groups.iter().map(|g| g.foes.clone()).collect();
                }
            }
        }
    }
    // Which skills trigger on their own (reactive) rather than on orders: the skill slots of a
    // definition are split by it.
    let reactive_ids: BTreeSet<&str> = skills
        .iter()
        .filter(|s| s.passive())
        .map(|s| s.id.as_str())
        .collect();
    let reactive = |id: &str| reactive_ids.contains(id);
    let mut table = defs::table(
        classes
            .iter()
            .map(|x| ("class", defs::of_char(x, &reactive)))
            .chain(
                enemies
                    .iter()
                    .map(|x| ("enemy", defs::of_char(x, &reactive))),
            )
            .chain(
                defenders
                    .iter()
                    .map(|x| ("defender", defs::of_char(x, &reactive))),
            )
            .chain(npcs.iter().map(|x| ("npc", defs::of_char(x, &reactive))))
            .chain(
                facilities
                    .iter()
                    .map(|x| ("facility", defs::of_facility(x, &reactive))),
            )
            .chain(std::iter::once(("building", defs::housing())))
            .chain(
                world
                    .equipment
                    .iter()
                    .map(|x| ("equip", defs::of_equip(x, &reactive))),
            )
            .chain(doctrines.iter().map(|x| ("doctrine", defs::of_doctrine(x))))
            .chain(
                world
                    .policies
                    .iter()
                    .map(|x| ("policy", defs::of_policy(x))),
            ),
        &shared,
    );
    if let Some(o) = OVERLAY.get() {
        for x in &o.extras {
            match table.by_id.get_mut(&x.id) {
                Some(d) => d.extend(&x.tags, &x.effects, &x.gives),
                None => panic!("overlay: no definition {}", x.id),
            }
        }
    }
    let mut c = Content {
        tags,
        skills: skills.into_iter().map(|s| (s.id.clone(), s)).collect(),
        traits: traits.into_iter().map(|t| (t.id.clone(), t)).collect(),
        exp_traits,
        counter_subs: counters::index(&counters),
        counted: [false; event::EventKind::N],
        counters,
        start,
        classes: classes.into_iter().map(|c| (c.id.clone(), c)).collect(),
        enemies: enemies.into_iter().map(|e| (e.id.clone(), e)).collect(),
        facilities,
        professions: prof.professions,
        mixed: prof.mixed,
        district_traits: world.district_traits,
        district_colors: world.district_colors,
        rift_kinds: world.rift_kinds,
        kins: world.kins,
        modifiers: world.modifiers,
        specials: world.specials,
        policies: world.policies,
        equipment: world.equipment,
        rules: world.rules,
        plot_marks: world.plot_marks,
        relations: world.relations,
        reaction_index: ReactionIndex::of(&reactions),
        reactions,
        doctrines,
        armory,
        tasks,
        missions,
        maps,
        skirmishes,
        terrains,
        kits,
        town,
        stronghold,
        motives: motives.order,
        claims: claims.grammar,
        defenders: defenders.into_iter().map(|d| (d.id.clone(), d)).collect(),
        npcs: npcs.into_iter().map(|d| (d.id.clone(), d)).collect(),
        timed: table
            .by_id
            .values()
            .filter(|d| {
                d.effects
                    .iter()
                    .any(|s| matches!(s.when, When::Every { .. }))
            })
            .map(|d| d.id.clone())
            .collect(),
        defs: table.by_id.into(),
        def_clashes: table.clashes,
        balance,
        unlocks,
        departments,
    };
    let counted: Vec<event::EventKind> = map_conditions(&c)
        .flat_map(|(_, x)| x.counts().collect::<Vec<_>>())
        .collect();
    for k in counted {
        c.counted[k.idx()] = true;
    }
    localize(&mut c);
    c
}

/// Every condition read on the map (unlocks and their profiles, departments, fixed maps' scripts
/// and endings, tasks, specials), with where it is written.
pub fn map_conditions(c: &Content) -> impl Iterator<Item = (String, &condition::Condition)> {
    let unlocks = c
        .unlocks
        .unlocks
        .iter()
        .map(|u| (format!("unlock {}", u.id), &u.when));
    let profiles = c.unlocks.profiles.iter().flat_map(|(pid, p)| {
        p.when
            .iter()
            .map(move |(id, w)| (format!("unlock {id} (profile {pid})"), w))
            .chain(
                p.departments
                    .iter()
                    .map(move |(id, w)| (format!("department {id} (profile {pid})"), w)),
            )
    });
    let departments = c
        .departments
        .departments
        .iter()
        .map(|d| (format!("department {}", d.id), &d.when));
    let maps = c.maps.iter().flat_map(|m| {
        m.script
            .iter()
            .map(move |e| (format!("map {} script {}", m.id, e.id), &e.when))
    });
    let tasks = c
        .tasks
        .iter()
        .map(|t| (format!("task {}", t.id), &t.when))
        .chain(
            c.missions
                .iter()
                .map(|m| (format!("mission {}", m.id), &m.when)),
        );
    let specials = c
        .specials
        .iter()
        .map(|s| (format!("special {}", s.id), &s.when));
    unlocks
        .chain(profiles)
        .chain(departments)
        .chain(maps)
        .chain(tasks)
        .chain(specials)
}

/// What a condition read on the map names must exist: buildings, departments, resources,
/// experience counters, tiles.
fn check_map_condition(c: &Content, ctx: &str, x: &condition::Condition) -> Vec<String> {
    use condition::{Condition as C, Qty};
    let mut errs: Vec<String> = x
        .problems(condition::Scope::Map)
        .into_iter()
        .map(|e| format!("{ctx}: {e}"))
        .collect();
    for leaf in x.walk() {
        let C::Read(r) = leaf else { continue };
        let id = r.id.as_deref().unwrap_or_default();
        let known = match r.q {
            Qty::Built | Qty::OwnedFormer => {
                r.id.is_none() || id == unlocks::HOUSING || c.facility(id).is_some()
            }
            Qty::Department => c.departments.get(id).is_some(),
            Qty::Reactions => r.id.is_none() || c.reactions.iter().any(|x| x.id == id),
            Qty::Counter => {
                c.counters.iter().any(|x| x.counter == id)
                    || c.tags
                        .iter()
                        .any(|t| t.received_counter.as_deref() == Some(id))
            }
            _ => true,
        };
        if !known {
            errs.push(format!("{ctx}: {:?} of unknown {id}", r.q));
        }
        if let Some(t) = r.tile {
            if (t as usize) >= board::tiles() {
                errs.push(format!("{ctx}: tile {t} is off the board"));
            }
        }
    }
    errs
}

/// Content data holds ids and numbers only; names and descriptions come from the active locale's
/// catalog (`locales/<lang>/content.json`, keys `<kind>.<id>.<field>`).
fn localize(c: &mut Content) {
    fn text(kind: &str, id: &str, field: &str) -> String {
        let key = format!("{kind}.{id}.{field}");
        if !crate::l10n::has(&key) {
            panic!("locales: missing {key}");
        }
        crate::l10n::plain(&crate::l10n::fmt(&key, &[]))
    }
    for t in &mut c.tags {
        // A reaction card is named after its reaction; what a card is, is said once for all.
        if t.id.is_card() {
            t.name = text("reaction", t.id.id(), "name");
            t.desc = crate::l10n::tr("tag.card.desc");
        } else {
            t.name = text("tag", t.id.id(), "name");
            t.desc = text("tag", t.id.id(), "desc");
        }
    }
    for s in c.skills.values_mut() {
        s.name = text("skill", &s.id, "name");
        s.desc = text("skill", &s.id, "desc");
    }
    for t in c.traits.values_mut() {
        t.name = text("trait", &t.id, "name");
        t.flavor = text("trait", &t.id, "flavor");
        t.desc = text("trait", &t.id, "desc");
    }
    for x in &mut c.exp_traits {
        x.hint = text("exp_trait", &x.trait_id, "hint");
    }
    // A test overlay's entries are never shown to a player: they go by their id.
    let probe = |id: &str| {
        OVERLAY.get().is_some_and(|o| {
            o.classes.iter().any(|x| x.id == id)
                || o.facilities.iter().any(|x| x.id == id)
                || o.equipment.iter().any(|x| x.id == id)
                || o.armory.iter().any(|x| x.id == id)
        })
    };
    for k in c.classes.values_mut() {
        if probe(&k.id) {
            k.name = k.id.clone();
            continue;
        }
        k.name = text("class", &k.id, "name");
    }
    for e in c.enemies.values_mut() {
        e.name = text("enemy", &e.id, "name");
    }
    for k in &mut c.kins {
        k.name = text("kin", &k.id, "name");
        k.desc = text("kin", &k.id, "desc");
    }
    for f in &mut c.facilities {
        if probe(&f.id) {
            f.name = f.id.clone();
            continue;
        }
        f.name = text("facility", &f.id, "name");
        f.desc = text("facility", &f.id, "desc");
        if let Some(fx) = &mut f.fixture {
            fx.desc = text("facility", &f.id, "fixture_desc");
        }
    }
    for p in &mut c.professions {
        p.name = text("profession", &p.id, "name");
        p.contribution = text("profession", &p.id, "contribution");
    }
    for m in &mut c.mixed {
        m.name = text("mixed", &m.class, "name");
    }
    for x in &mut c.district_colors {
        x.name = text("district_color", &x.id, "name");
    }
    for x in &mut c.plot_marks {
        x.name = text("plot", &x.id, "name");
    }
    for r in &mut c.rift_kinds {
        r.name = text("rift", &r.id, "name");
        r.resident = text("rift", &r.id, "resident");
    }
    for m in &mut c.modifiers {
        m.name = text("modifier", &m.id, "name");
        m.desc = text("modifier", &m.id, "desc");
        m.core_name = text("modifier", &m.id, "core_name");
    }
    for s in &mut c.specials {
        s.name = text("special", &s.id, "name");
        s.side = text("special", &s.id, "side");
        s.rule = text("special", &s.id, "rule");
        s.hint = text("special", &s.id, "hint");
    }
    for p in &mut c.policies {
        p.name = text("policy", &p.id, "name");
        p.desc = text("policy", &p.id, "desc");
    }
    for e in &mut c.equipment {
        if probe(&e.id) {
            e.name = e.id.clone();
            continue;
        }
        e.name = text("equip", &e.id, "name");
        e.desc = text("equip", &e.id, "desc");
    }
    for r in &mut c.rules {
        r.name = text("rule", &r.id, "name");
        r.desc = text("rule", &r.id, "desc");
    }
    for r in &mut c.reactions {
        // Every row has a name (the glossary card shows it); the battle rows also have the
        // codex's effect text and rumour, the city rows are told by the district and the
        // building they pay (and the glossary writes their effect from the row itself).
        r.name = text("reaction", &r.id, "name");
        if r.in_battle().is_some() {
            r.desc = text("reaction", &r.id, "desc");
            r.hint = text("reaction", &r.id, "hint");
        }
    }
    for d in &mut c.doctrines {
        d.name = text("doctrine", &d.id, "name");
        d.desc = text("doctrine", &d.id, "desc");
    }
    for a in &mut c.armory {
        if probe(&a.id) {
            a.name = a.id.clone();
            continue;
        }
        a.name = text("armory", &a.id, "name");
        a.desc = text("armory", &a.id, "desc");
    }
    for u in &mut c.unlocks.unlocks {
        u.name = text("unlock", &u.id, "name");
        u.hint = text("unlock", &u.id, "hint");
    }
    for d in &mut c.departments.departments {
        d.name = text("department", &d.id, "name");
        d.desc = text("department", &d.id, "desc");
    }
    for m in &mut c.maps {
        m.name = text("map", &m.id, "name");
    }
    for sh in &mut c.stronghold.shells {
        sh.name = text("shell", &sh.id, "name");
    }
    for m in &mut c.skirmishes {
        m.name = text("area", &m.id, "name");
        for g in &mut m.groups {
            if let Some(w) = &g.who {
                g.name = text("person", w, "name");
            }
        }
    }
    for m in &mut c.missions {
        m.name = text("mission", &m.id, "name");
        m.desc = text("mission", &m.id, "desc");
    }
    for t in &mut c.tasks {
        t.group = text("task", &t.id, "group");
        t.name = text("task", &t.id, "name");
        t.desc = text("task", &t.id, "desc");
    }
}

static CONTENT: OnceLock<Content> = OnceLock::new();
static BALANCE_PATCH: OnceLock<serde_json::Map<String, serde_json::Value>> = OnceLock::new();
static OVERLAY: OnceLock<Overlay> = OnceLock::new();

/// Extra content laid over the shipped files, for tests only (docs/design-v2-refactor.md, C5):
/// definitions that exist to probe the engine and are not part of the game. An id listed under
/// several kinds becomes one definition with every interface those kinds give.
#[derive(Deserialize, Default)]
struct Overlay {
    #[serde(default)]
    classes: Vec<ClassDef>,
    #[serde(default)]
    facilities: Vec<FacilityDef>,
    #[serde(default)]
    equipment: Vec<EquipDef>,
    /// Extra category tags and effects for a definition (shipped or from this overlay), by id.
    #[serde(default)]
    extras: Vec<OverlayExtra>,
    /// Extra armory tracks after the shipped ones (an evaluation variant's standing bonus).
    #[serde(default)]
    armory: Vec<ArmoryDef>,
}

#[derive(Deserialize)]
struct OverlayExtra {
    id: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    effects: Vec<Sentence>,
    #[serde(default)]
    gives: Vec<defs::Give>,
}

/// Tests only: lay extra content (a JSON object, see `Overlay`) over the shipped files, before
/// content is first used.
pub fn overlay(json: &str) -> Result<(), String> {
    let o: Overlay = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if CONTENT.get().is_some() {
        return Err("content already loaded".into());
    }
    OVERLAY
        .set(o)
        .map_err(|_| "content already overlaid".to_string())
}

/// Experiments only: override top-level balance fields (a JSON object) before content is first
/// used, so a probe can compare balance variants without editing `balance.json`.
pub fn patch_balance(json: &str) -> Result<(), String> {
    let map: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(json).map_err(|e| e.to_string())?;
    if CONTENT.get().is_some() {
        return Err("content already loaded".into());
    }
    BALANCE_PATCH
        .set(map)
        .map_err(|_| "balance already patched".to_string())
}

pub fn loaded() -> bool {
    CONTENT.get().is_some()
}

pub fn content() -> &'static Content {
    CONTENT.get_or_init(load)
}

pub fn balance() -> &'static Balance {
    &content().balance
}

/// Cross-reference check: every id mentioned anywhere exists. Returns a list of problems.
/// 街区色板：至少一色，id 不重，色值是 `#rrggbb`，两两分得开（RGB 直线距离不小于
/// [`DISTRICT_COLOR_GAP`]；和敌方、中立地面色分开靠挑色时对照网页的调色，见 docs/design-v2-ui.md
/// 第十二节）。
pub fn district_colors_check(colors: &[DistrictColorDef]) -> Vec<String> {
    let mut errs = Vec::new();
    if colors.is_empty() {
        errs.push("world.json district_colors: empty".into());
    }
    let rgb: Vec<Option<[i32; 3]>> = colors.iter().map(|x| parse_rgb(&x.rgb)).collect();
    for (i, x) in colors.iter().enumerate() {
        if rgb[i].is_none() {
            errs.push(format!("district color {}: {} is not #rrggbb", x.id, x.rgb));
        }
        for (j, y) in colors.iter().enumerate().skip(i + 1) {
            if x.id == y.id {
                errs.push(format!("district color {}: listed twice", x.id));
            }
            if let (Some(a), Some(b)) = (rgb[i], rgb[j]) {
                let d2: i32 = (0..3).map(|k| (a[k] - b[k]).pow(2)).sum();
                if d2 < DISTRICT_COLOR_GAP * DISTRICT_COLOR_GAP {
                    errs.push(format!("district colors {} and {}: too close", x.id, y.id));
                }
            }
        }
    }
    errs
}

/// 两种街区色之间最少隔多远（RGB 直线距离，0..255 每通道）。
pub const DISTRICT_COLOR_GAP: i32 = 60;

fn parse_rgb(s: &str) -> Option<[i32; 3]> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6)?;
    let ch = |k: usize| i32::from_str_radix(h.get(k..k + 2)?, 16).ok();
    Some([ch(0)?, ch(2)?, ch(4)?])
}

pub fn validate() -> Vec<String> {
    let c = content();
    let mut errs = hooks::check(c);
    // 标签的上下级不能绕成圈。
    for t in &c.tags {
        let mut at = t.parent;
        let mut steps = 0;
        while let Some(p) = at {
            steps += 1;
            if steps > c.tags.len() {
                errs.push(format!(
                    "tags.json {}: parent goes round in a loop",
                    t.id.id()
                ));
                break;
            }
            at = c.tags[p.idx()].parent;
        }
        // 上级只能是族；族不挂在谁身上，没有层数、留多久、数值和图标以外的东西。
        if t.parent.is_some_and(|p| !p.is_group()) {
            errs.push(format!(
                "tags.json {}: parent {} is not a group",
                t.id.id(),
                t.parent.unwrap().id()
            ));
        }
        if t.id.is_group() && (t.max != 0 || t.lasts.is_some() || t.of.is_some()) {
            errs.push(format!(
                "tags.json {}: a group is never held, it has no max, lasts or of",
                t.id.id()
            ));
        }
        if !t.id.is_group() && t.icon.is_empty() {
            errs.push(format!("tags.json {}: no icon", t.id.id()));
        }
    }
    errs.extend(counters::check(c));
    errs.extend(c.start.check(c));
    errs.extend(c.balance.board.check());
    errs.extend(res::check());
    errs.extend(stat::check());
    for f in &c.facilities {
        for k in f.output.keys() {
            if Res::named(k).is_none() {
                errs.push(format!("facility {}: output {k} is not a resource", f.id));
            }
        }
    }
    if c.balance.board != *board::default_board() {
        errs.push("balance.json board: patched after the board was first read".into());
    }
    errs.extend(c.balance.pace().check("balance.json pace"));
    for s in &c.skirmishes {
        errs.extend(s.check_with(|id| c.enemies.contains_key(id), |g| c.terrain(g).is_some()));
    }
    for m in skirmish::Motive::ALL {
        let n = c.motives.iter().filter(|&&x| x == m).count();
        if n != 1 {
            errs.push(format!(
                "motives.json: {m:?} listed {n} times (each exactly once)"
            ));
        }
    }
    for s in &c.skirmishes {
        for (k, g) in s.groups.iter().enumerate() {
            if let Some(shop) = &g.shop {
                if !c.town.shops.iter().any(|x| &x.id == shop) {
                    errs.push(format!("skirmish.json {} group {k}: no shop {shop}", s.id));
                }
            }
        }
    }
    for shop in &c.town.shops {
        for w in shop.sells.iter().chain(&shop.buys) {
            if Res::named(&w.item).is_none() {
                errs.push(format!(
                    "town.json shop {}: no resource {}",
                    shop.id, w.item
                ));
            }
        }
    }
    for y in &c.stronghold.yields {
        if !c.stronghold.shells.iter().any(|s| s.id == y.shell) {
            errs.push(format!("stronghold.json yield: no shell {}", y.shell));
        }
        if c.kit(&y.item).is_none_or(|k| !k.effect.camp()) {
            errs.push(format!(
                "stronghold.json yield: {} is not a camp item",
                y.item
            ));
        }
    }
    for m in &c.town.mingle {
        if !crate::l10n::has(&format!("mingle.{}.text", m.id)) {
            errs.push(format!("reactions.json {}: no mingle text", m.id));
        }
    }
    for k in &c.kits {
        if Res::named(&k.id).is_none() {
            errs.push(format!("kits.json {}: no resource {}", k.id, k.id));
        }
        if let skirmish::KitUse::Fog { terrain, .. } = &k.effect {
            if !c.terrains.iter().any(|t| &t.id == terrain) {
                errs.push(format!("kits.json {}: no terrain {terrain}", k.id));
            }
        }
        if k.effect.on_cell() && k.reach <= 0 {
            errs.push(format!("kits.json {}: a cell item needs a reach", k.id));
        }
    }
    for (k, t) in c.terrains.iter().enumerate() {
        if matches!(t.glyph, '.' | '#' | 'E') || c.terrains[..k].iter().any(|u| u.glyph == t.glyph)
        {
            errs.push(format!(
                "terrains.json {}: glyph {:?} is taken",
                t.id, t.glyph
            ));
        }
    }
    for m in &c.maps {
        errs.extend(m.check(c));
    }
    for m in &c.missions {
        errs.extend(m.check(c));
    }
    // 角色标签（#378）：只收写了 `of` 的标签；行为、阵营一人最多一个。关系表只写阵营。
    for x in c.characters() {
        let of = |t: &Tag| c.tags[t.idx()].of;
        for t in &x.labels {
            if of(t).is_none() {
                errs.push(format!(
                    "characters.json: {} label {} is not a character tag",
                    x.id,
                    t.id()
                ));
            }
        }
        if x.labels
            .iter()
            .filter(|t| c.tags[t.idx()].join.is_some())
            .count()
            > 1
        {
            errs.push(format!(
                "characters.json: {} has more than one label that sets join",
                x.id
            ));
        }
        for one in [CharTag::Act, CharTag::Faction] {
            if x.labels.iter().filter(|t| of(t) == Some(one)).count() > 1 {
                errs.push(format!(
                    "characters.json: {} has more than one {one:?} label",
                    x.id
                ));
            }
        }
    }
    for t in &c.tags {
        if t.join.is_some() && t.of != Some(CharTag::Temper) {
            errs.push(format!(
                "tags.json: {} sets join but is not a temper tag",
                t.id.id()
            ));
        }
    }
    for r in &c.relations {
        for t in [r.a, r.b] {
            if c.tags[t.idx()].of != Some(CharTag::Faction) {
                errs.push(format!(
                    "world.json relations: {} is not a faction tag",
                    t.id()
                ));
            }
        }
    }
    // 角色定义（#378）：三个文件同一个格式，各自必写的字段在这里查。
    for x in c.classes.values() {
        errs.extend(x.problems());
    }
    for x in c.enemies.values() {
        errs.extend(x.problems());
    }
    for x in c.defenders.values() {
        errs.extend(x.problems());
    }
    for x in c.npcs.values() {
        errs.extend(x.problems());
    }
    for x in c.characters() {
        if let Some(cl) = &x.recruit_as {
            if !c.classes.contains_key(cl) {
                errs.push(format!(
                    "characters.json: {} recruit_as {cl} is not a class",
                    x.id
                ));
            }
        }
    }
    let skill = |id: &str, ctx: &str, errs: &mut Vec<String>| {
        if !c.skills.contains_key(id) {
            errs.push(format!("{ctx}: unknown skill {id}"));
        }
    };
    let trait_ok = |id: &str, ctx: &str, errs: &mut Vec<String>| {
        if !c.traits.contains_key(id) {
            errs.push(format!("{ctx}: unknown trait {id}"));
        }
    };
    let gambits = |gs: &[Gambit], ctx: &str, errs: &mut Vec<String>| {
        for g in gs {
            if let Act::Skill { skill: s } = &g.act {
                if !c.skills.contains_key(s) {
                    errs.push(format!("{ctx}: gambit uses unknown skill {s}"));
                }
            }
        }
    };
    for cl in c.characters() {
        for t in cl.trait_pool.iter().chain(cl.fixed_traits.iter()) {
            trait_ok(t, &cl.id, &mut errs);
        }
    }
    // 给出: what is given has to be something a definition can carry.
    for d in c.defs.values() {
        for g in &d.gives {
            errs.extend(g.problems().into_iter().map(|e| format!("{}: {e}", d.id)));
            // 邻格联动 and 路过 read tags: what is given next door or to those passing names one.
            if let (
                defs::Gift::Cat(name),
                defs::Toward::Space(defs::Space::Adjacent | defs::Space::Passing),
            ) = (&g.give, &g.to)
            {
                if Tag::named(name).is_none() {
                    errs.push(format!("{}: gives {name} around, which is not a tag", d.id));
                }
            }
            // 本街区: something in the reaction table reads what is given to a district.
            if let (defs::Gift::Cat(name), defs::Toward::Space(defs::Space::District)) =
                (&g.give, &g.to)
            {
                if !c
                    .rows(Occasion::District)
                    .any(|r| matches!(&r.row, ReactionRow::District(p) if &p.tag == name))
                {
                    errs.push(format!(
                        "{}: gives {name} to its district, which no district row reads",
                        d.id
                    ));
                }
            }
            // 范围光环 gives plot marks: the name is one the content declares (`plot_marks`).
            if let (defs::Gift::Cat(name), defs::Toward::Space(defs::Space::Within(_))) =
                (&g.give, &g.to)
            {
                if c.plot_mark(name).is_none() {
                    errs.push(format!(
                        "{}: gives {name} around, which is not a plot mark",
                        d.id
                    ));
                }
            }
        }
    }
    // 范围光环读的一方: a defend row reads a declared plot mark.
    for r in c.rows(Occasion::Defend) {
        if let ReactionRow::Defend(p) = &r.row {
            if let Some(m) = p.mark.as_deref() {
                if c.plot_mark(m).is_none() && !hooks::PLOT_MARKS.contains(&m) {
                    errs.push(format!(
                        "reaction {}: reads the plot mark {m}, which `plot_marks` does not declare",
                        r.id
                    ));
                }
            }
        }
    }
    // A district row reads what something gives a district.
    for r in c.rows(Occasion::District) {
        if let ReactionRow::District(p) = &r.row {
            let given = c.defs.values().flat_map(|d| &d.gives).any(|g| {
                matches!(
                    (&g.give, &g.to),
                    (defs::Gift::Cat(n), defs::Toward::Space(defs::Space::District)) if *n == p.tag
                )
            });
            if !given {
                errs.push(format!(
                    "reaction {}: nothing gives {} to a district",
                    r.id, p.tag
                ));
            }
            if p.on.as_ref().is_some_and(|f| c.facility(f).is_none()) {
                errs.push(format!("reaction {}: `on` names no building", r.id));
            }
        }
    }
    // Skills live in the skill slots of every definition; listed orders use only its own.
    for d in c.defs.values() {
        let own: Vec<&String> = d.skills().collect();
        for (i, s) in own.iter().enumerate() {
            skill(s, &d.id, &mut errs);
            if own[..i].contains(s) {
                errs.push(format!("{}: skill {s} listed twice", d.id));
            }
        }
        for slot in &d.slots {
            if slot.is_skill() && slot.content.len() != slot.count as usize {
                errs.push(format!(
                    "{}: skill slot count does not match its skills",
                    d.id
                ));
            }
        }
        if let Some(defs::Orders::Listed(gs)) = d.fighter.as_ref().map(|f| &f.orders) {
            gambits(gs, &d.id, &mut errs);
            for g in gs {
                if let Act::Skill { skill: s } = &g.act {
                    if !own.contains(&s) {
                        errs.push(format!("{}: gambit skill {s} not in its skills", d.id));
                    }
                }
            }
        }
    }
    // Stacks are counted of state tags only: a fighter, a skill or a battle sentence that names
    // an origin tag would have nowhere to count it.
    let battle = c
        .skills
        .values()
        .map(|s| (&s.id, &s.rule))
        .chain(
            c.traits
                .values()
                .flat_map(|t| t.effects.iter().map(move |e| (&t.id, e))),
        )
        // What equipment and doctrines give away (their JSON `effects` are read into it).
        .chain(
            c.defs
                .values()
                .flat_map(|d| d.given_passives().map(move |e| (&d.id, e))),
        )
        .chain(
            c.facilities
                .iter()
                .flat_map(|x| x.defence.iter().map(move |e| (&x.id, e))),
        )
        .chain(
            c.policies
                .iter()
                .flat_map(|x| x.defence.iter().map(move |e| (&x.id, e))),
        )
        .chain(c.battle_rows().map(|(r, s)| (&r.id, s)));
    for (id, s) in battle {
        // What did not fit is only known when something overflowed.
        let excess = s.does(|o| {
            matches!(
                o,
                verb::Outcome::Transfer {
                    amount: verb::Amount::Excess,
                    ..
                }
            )
        });
        for o in &s.then {
            if let verb::Outcome::Transfer { tag: Some(t), .. } = o {
                if t.def().backed_by.is_some() {
                    errs.push(format!(
                        "{id}: {t:?} follows a gauge, it is not transferred"
                    ));
                }
            }
        }
        if excess && s.when != When::TagOverflow {
            errs.push(format!(
                "{id}: `transfer` of the `excess` goes with `when: tag_overflow`"
            ));
        }
        for t in s.writes() {
            if !t.is_state() {
                errs.push(format!(
                    "{id}: {t:?} is not a state tag, a battle cannot stack it"
                ));
            }
        }
        // A reaction card is read like a state tag (第二段反应), never put on by hand.
        for t in s.reads() {
            if !t.is_held() {
                errs.push(format!(
                    "{id}: {t:?} is not held in a battle, nothing can read it there"
                ));
            }
        }
        // 护盾这类标签只是一个数值的显示，挂层数挂不上（「壁垒」曾经这样写，什么也没发生）。
        for (t, _, _) in s.then.iter().filter_map(|o| o.tag_added()) {
            if t.is_group() {
                errs.push(format!(
                    "{id}: {t:?} is a group, add stacks of one tag in it instead"
                ));
            }
            if let Some(g) = t.def().backed_by {
                errs.push(format!(
                    "{id}: {t:?} only shows the {g:?} gauge, add the gauge (`q`) instead of stacks"
                ));
            }
        }
    }
    for t in &c.tags {
        if t.id.is_held() && t.max < 1 {
            errs.push(format!(
                "tag {:?}: a state tag holds at least one stack",
                t.id
            ));
        }
        if t.id.is_held() != t.lasts.is_some() {
            errs.push(format!(
                "tag {:?}: a state tag or a card says how long it lasts (`lasts`), an origin tag does not",
                t.id
            ));
        }
        // 反应牌: one, for the round, named after a row of the battle table.
        if t.id.is_card() != (t.lasts == Some(Lasts::Round)) {
            errs.push(format!(
                "tag {:?}: a reaction card, and only a card, lasts the round",
                t.id
            ));
        }
        if t.id.is_card() {
            if t.max != 1 {
                errs.push(format!("tag {:?}: a reaction card does not stack", t.id));
            }
            if !c
                .reaction(t.id.id())
                .is_some_and(|r| r.in_battle().is_some())
            {
                errs.push(format!(
                    "tag {:?}: a reaction card is named after a battle row",
                    t.id
                ));
            }
        }
    }
    for f in &c.facilities {
        for t in &f.tags {
            if t.is_state() {
                errs.push(format!("facility {}: {t:?} is not an origin tag", f.id));
            }
        }
    }
    // Rows a doctrine opens (`switch open_row`): the battle rows research adds.
    let opened: Vec<RowId> = c
        .doctrines
        .iter()
        .flat_map(|d| &d.effects)
        .flat_map(|s| &s.then)
        .filter_map(|o| match o {
            sentence::Outcome::Switch(sentence::Switch::OpenRow { row }) => Some(*row),
            _ => None,
        })
        .collect();
    for r in &c.reactions {
        errs.extend(r.problems());
        let opens = RowId::named(&r.id).is_some_and(|x| opened.contains(&x));
        match &r.row {
            // A map switches on a dormant adjacent row (`maps.json` `reactions`).
            ReactionRow::Adjacent(_) => {}
            // Research adds a dormant battle row; a base row leaves its card.
            ReactionRow::Target(_) => {
                if r.dormant != opens {
                    errs.push(format!(
                        "reaction {}: a battle row is dormant exactly when a doctrine opens it",
                        r.id
                    ));
                }
                if !r.dormant && Tag::card_of(&r.id).is_none() {
                    errs.push(format!(
                        "reaction {}: a base battle row leaves a reaction card of its name (tags.json)",
                        r.id
                    ));
                }
            }
            _ if r.dormant => errs.push(format!(
                "reaction {}: only an adjacent or a battle row waits to be switched on",
                r.id
            )),
            _ => {}
        }
    }
    // The tiers of one stacked tag climb.
    for (tag, rows) in c.piles() {
        let reach: Vec<i32> = rows
            .filter_map(|r| match &r.row {
                ReactionRow::Stacked(p) => Some(p.reach),
                _ => None,
            })
            .collect();
        if reach.windows(2).any(|w| w[0] >= w[1]) {
            errs.push(format!(
                "reactions.json: the stacked rows of {tag:?} do not climb"
            ));
        }
    }
    for e in c.enemies.values() {
        for (t, _) in &e.start_tags {
            if !t.is_state() {
                errs.push(format!(
                    "{}: starts with {t:?}, which is not a state tag",
                    e.id
                ));
            }
        }
        if let Some(k) = &e.kin {
            if c.kin(k).is_none() {
                errs.push(format!("{}: unknown kin {k}", e.id));
            }
        }
        // An enemy's own rules (and its kin's) run on itself: at the start of a round, when its
        // shield breaks, or as it enters.
        for (_, s) in e.rules() {
            if !matches!(s.when, When::Enter | When::RoundStart | When::ShieldBroken)
                || s.who != sentence::Who::Own
            {
                errs.push(format!(
                    "{}: its rules act on itself on entering, at a round's start or when its shield breaks",
                    e.id
                ));
            }
            for t in s.writes().into_iter().chain(s.reads()) {
                if !t.is_state() {
                    errs.push(format!("{}: its rules name {t:?}, not a state tag", e.id));
                }
            }
        }
    }
    for k in &c.kins {
        if k.layers.is_empty() {
            errs.push(format!("kin {}: no layer", k.id));
        }
        for t in &k.uses {
            if !t.is_state() {
                errs.push(format!("kin {}: uses {t:?}, not a state tag", k.id));
            }
        }
    }
    errs.extend(c.def_clashes.iter().cloned());
    errs.extend(
        c.unlocks
            .check(|f| c.facility(f).is_some(), |r| c.rule(r).is_some()),
    );
    errs.extend(c.departments.check(&c.unlocks));
    for (ctx, x) in map_conditions(c) {
        errs.extend(check_map_condition(c, &ctx, x));
    }
    for p in &c.professions {
        if !c.classes.contains_key(&p.class) {
            errs.push(format!("profession {}: unknown class {}", p.id, p.class));
        }
    }
    for m in &c.mixed {
        if !c.classes.contains_key(&m.class)
            || c.profession(&m.a).is_none()
            || c.profession(&m.b).is_none()
        {
            errs.push(format!("mixed {}: bad reference", m.class));
        }
    }
    for f in &c.facilities {
        if let Some(p) = &f.profession {
            if c.profession(p).is_none() {
                errs.push(format!("facility {}: unknown profession {p}", f.id));
            }
        }
        for x in &f.crafts {
            if c.equip(&x.item).is_none() {
                errs.push(format!("facility {}: crafts unknown item {}", f.id, x.item));
            }
        }
        // A building's skills come with its fixture; the slots it declares are for gear.
        if f.slots.iter().any(|s| s.is_skill() || s.count == 0) {
            errs.push(format!("facility {}: declares only gear slots", f.id));
        }
    }
    for x in &c.exp_traits {
        trait_ok(&x.trait_id, "exp_traits", &mut errs);
    }
    for t in &c.district_traits {
        trait_ok(t, "district_traits", &mut errs);
    }
    errs.extend(district_colors_check(&c.district_colors));
    for r in &c.rift_kinds {
        if !c.classes.contains_key(&r.class) {
            errs.push(format!("rift {}: unknown class {}", r.id, r.class));
        }
    }
    for m in &c.modifiers {
        if !c.enemies.contains_key(&m.core_enemy) {
            errs.push(format!(
                "modifier {}: unknown core enemy {}",
                m.id, m.core_enemy
            ));
        }
    }
    for s in &c.specials {
        if !c.classes.contains_key(&s.class) {
            errs.push(format!("special {}: unknown class {}", s.id, s.class));
        }
    }
    for p in &c.policies {
        if let Some(t) = &p.recruit_trait {
            trait_ok(t, &p.id, &mut errs);
        }
    }
    // Rifts are never generated on ring 1 (see mapgen), so their enemy table starts at ring 2.
    for (terrain, first_ring) in [("city", 1), ("rift", 2)] {
        for ring in first_ring..=board::max_ring() {
            let any = c
                .enemies
                .values()
                .any(|e| e.terrain == terrain && e.rings[0] <= ring && ring <= e.rings[1]);
            if !any {
                errs.push(format!("no {terrain} enemy for ring {ring}"));
            }
        }
    }
    let tl = &c.balance.threat_levels;
    if tl.len() < 3 || tl[1..].windows(2).any(|w| w[0] >= w[1]) {
        errs.push("balance.threat_levels needs two or more rising entries".into());
    }
    if c.balance.waves_by_level.is_empty() || c.balance.wave_size_by_level.is_empty() {
        errs.push("balance.waves_by_level and wave_size_by_level need entries".into());
    }
    if c.balance.start_warden_by_ring.len() < 8 {
        errs.push("balance.start_warden_by_ring needs 8 entries".into());
    }
    errs
}

#[cfg(test)]
mod tests {
    use super::*;
    use sentence::{Outcome, Per};

    #[test]
    fn content_loads_and_references_resolve() {
        let errs = validate();
        assert!(errs.is_empty(), "content errors:\n{}", errs.join("\n"));
    }

    #[test]
    fn every_kind_is_in_the_definition_table() {
        let c = content();
        let ids: Vec<&str> = c
            .classes
            .keys()
            .map(|s| s.as_str())
            .chain(c.enemies.keys().map(|s| s.as_str()))
            .chain(c.defenders.keys().map(|s| s.as_str()))
            .chain(c.npcs.keys().map(|s| s.as_str()))
            .chain(c.facilities.iter().map(|x| x.id.as_str()))
            .chain(std::iter::once(hooks::HOUSING))
            .chain(c.equipment.iter().map(|x| x.id.as_str()))
            .chain(c.doctrines.iter().map(|x| x.id.as_str()))
            .chain(c.policies.iter().map(|x| x.id.as_str()))
            .collect();
        assert!(c.def_clashes.is_empty(), "{:?}", c.def_clashes);
        assert_eq!(ids.len(), c.defs.len());
        for id in ids {
            assert_eq!(c.def(id).map(|d| d.id.as_str()), Some(id));
        }
        for id in c.characters().map(|x| &x.id) {
            assert!(c.defs[id].fighter.is_some(), "{id} cannot fight");
        }
        for f in &c.facilities {
            let d = &c.defs[&f.id];
            assert!(d.placeable.is_some() && d.converter.is_some());
            assert_eq!(d.fighter.is_some(), f.fixture.is_some(), "{}", f.id);
            // A building does not march on its own (it stands in a lineup only when something
            // below gives it that).
            assert!(!d.has_tag(defs::cat::MOBILE), "{}", f.id);
        }
        for id in c.classes.keys() {
            assert!(c.defs[id].has_tag(defs::cat::MOBILE), "{id}");
        }
        for id in c.defenders.keys() {
            assert!(c.defs[id].has_tag(defs::cat::MILITIA));
        }
    }

    #[test]
    fn skill_slots_read_back_as_the_listed_skills() {
        // Every definition that can fight: its skill slots, slot by slot, are the skill list its
        // content wrote, in that order; the active skills sit in active slots and the reactive in
        // reactive ones.
        let c = content();
        let listed: Vec<(&str, &Vec<String>)> = c
            .classes
            .values()
            .map(|x| (x.id.as_str(), &x.skills))
            .chain(c.enemies.values().map(|x| (x.id.as_str(), &x.skills)))
            .chain(c.defenders.values().map(|x| (x.id.as_str(), &x.skills)))
            .chain(c.npcs.values().map(|x| (x.id.as_str(), &x.skills)))
            .chain(
                c.facilities
                    .iter()
                    .filter_map(|f| f.fixture.as_ref().map(|x| (f.id.as_str(), &x.skills))),
            )
            .chain(c.equipment.iter().map(|x| (x.id.as_str(), &x.skills)))
            .collect();
        assert!(!listed.is_empty());
        for (id, old) in listed {
            let d = &c.defs[id];
            let slots: Vec<&String> = d.skills().collect();
            assert_eq!(slots, old.iter().collect::<Vec<_>>(), "{id}");
            for slot in d.slots.iter().filter(|s| s.is_skill()) {
                let reactive = slot.kind == defs::SlotKind::Reactive;
                assert_eq!(slot.count as usize, slot.content.len(), "{id}");
                for s in &slot.content {
                    assert_eq!(c.skills[s].passive(), reactive, "{id}: {s}");
                }
            }
        }
        // Every character (operatives, enemies, defenders: #378) has one gear slot; a building
        // has what its content declares; nothing else has any.
        for d in c.defs.values() {
            let gear = if d.character.is_some() {
                1
            } else {
                c.facility(&d.id)
                    .map_or(0, |f| f.slots.iter().map(|s| s.count).sum())
            };
            assert_eq!(d.gear_slots(), gear, "{}", d.id);
        }
    }

    #[test]
    fn tag_principle_every_tag_is_read_by_a_generic_rule() {
        // Principle 2: every tag (except the shield buffer) is read by at least one rule that reads any tag.
        let c = content();
        for tag in Tag::stacking() {
            // The two generic readers: "any tag reached n stacks" and "per stack consumed".
            let generic = c.traits.values().any(|t| {
                t.effects.iter().any(|e| {
                    e.conds
                        .iter()
                        .any(|c| matches!(c, Check::AnyTagReached { .. }))
                        || e.does(|o| {
                            matches!(
                                o,
                                Outcome::Heal {
                                    per: Per::ConsumedStack,
                                    ..
                                }
                            )
                        })
                }) && t.reads().contains(&tag)
            });
            assert!(generic, "{tag:?} has no generic reader");
        }
    }

    #[test]
    fn tag_principle_every_tag_is_both_threat_and_resource() {
        // Principle 1: each tag enemies write is also read by something on our side.
        let c = content();
        let enemy_writes: Vec<Tag> = c.enemies.values().flat_map(|e| e.writes()).collect();
        for tag in Tag::stacking() {
            if !enemy_writes.contains(&tag) {
                continue;
            }
            let ally_reads = c.classes.values().any(|cl| {
                c.defs[&cl.id]
                    .skills()
                    .any(|s| c.skills[s].reads().contains(&tag))
                    || cl
                        .trait_pool
                        .iter()
                        .any(|t| c.traits[t].reads().contains(&tag))
            }) || c
                .exp_traits
                .iter()
                .any(|x| c.traits[&x.trait_id].reads().contains(&tag));
            assert!(ally_reads, "{tag:?} is only a threat");
        }
    }
}
