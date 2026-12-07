//! 战斗的输入和输出（`battle` 跑一场用的类型）：一名参战者、一场战斗的输入、战报。存档里存
//! 战报和出征的输入，所以这些类型放在局面组（docs/design-v2-decouple.md 第 1 步），战斗模拟
//! 本身留在 `battle`。

use crate::data::sentence::{Order, Sentence};
use crate::data::{balance, content, Row, Stacks, Tag};
use crate::kernel::entity::EntityId;
use crate::t;
use serde::{Deserialize, Serialize};

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Ally,
    Enemy,
}

impl Side {
    pub(crate) fn other(self) -> Side {
        match self {
            Side::Ally => Side::Enemy,
            Side::Enemy => Side::Ally,
        }
    }
}

/// 出战方式：拼战场的一方按它从哪个容器来定（队列、驻守槽、民兵和敌人上场；守城范围里的建筑
/// 支援），定义上不写。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Deploy {
    /// 上场：占位置、能被选中、有回合。
    #[default]
    Field,
    /// 支援：不占位置、不能被选中、没有回合，只用被动技能（守城建筑）。
    Support,
}

/// Everything the battle needs to know about one combatant.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitSpec {
    /// The entity this unit is, when it is one that outlives the battle (an operative). Enemies,
    /// militia and guards have none: the battle numbers them itself and forgets them afterwards.
    #[serde(skip)]
    pub entity: Option<EntityId>,
    /// A label for reports and clients (operatives carry their number, the rest their definition
    /// id). Nothing in the rules reads it: identity is `entity`.
    pub key: String,
    /// Definition id (class, enemy, defender, facility). Not part of reports: it is only read
    /// while the battle is being assembled (军械 goes by the definition's category).
    #[serde(skip)]
    pub def_id: String,
    pub name: String,
    pub icon: String,
    pub row: Row,
    /// The column it stands in (`mech::query::LINEUP`): an operative's place in its squad's
    /// lineup. Without one (enemies, militia, guards, facilities, anyone not in a squad) it takes
    /// its order of entry among its side's units in that row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u16>,
    pub max_hp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
    pub ap: i32,
    pub pp: i32,
    pub stats: Vec<i32>,
    pub skills: Vec<String>,
    /// Tactic rules, as orders.
    pub orders: Vec<Order>,
    /// Combat-relevant effects from traits and equipment, with the id of their source.
    pub effects: Vec<(Source, Sentence)>,
    pub start_tags: Vec<(Tag, i32)>,
    /// How the unit stands in the fight (set by whoever puts the field together, by where it comes
    /// from). A supporting unit (a building standing with the defenders) cannot be targeted, has
    /// no turn of its own and never counts toward a side being alive; it only reacts (PP skills)
    /// and lends its rule changes to its side.
    #[serde(default)]
    pub deploy: Deploy,
    /// HP missing when the battle starts (an operative's carried wounds, `mech::medic`): the unit
    /// starts at `max_hp - damage`, at least 1. Applied after every bonus to `max_hp`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub damage: i32,
    /// 槽里带来的单位：装在它身上、能出战的东西（按槽的顺序）。它们没有自己的回合：宿主的
    /// 行动循环结束后各跑一遍，花自己的点数；选不到、不算“全体队员”；宿主倒下就停。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fitted: Vec<UnitSpec>,
}

impl UnitSpec {
    pub fn support(&self) -> bool {
        self.deploy == Deploy::Support
    }
}

/// Where an effect comes from: a definition id and the table it is in. Nothing reads the table
/// off the id's spelling.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub kind: SourceKind,
    pub id: String,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// A trait or an item (they share one namespace), or a bare label from a test or a lab.
    Trait,
    Doctrine,
    Facility,
    /// What the occasion gives (`BattleInput::scene`): a facility or a policy around the fight.
    /// Its log lines show its bare id, as grounding always did.
    Site,
    /// A building entering a defence with its origin tag (反应表的守城行): its log lines name the
    /// building.
    Building,
    /// 敌人的族的行为规则（`world.json` 的 `kins`）：日志写族名。
    Kin,
    /// 敌人自己独有的规则（核心）：日志写敌人的名字。
    Enemy,
}

impl Default for Source {
    fn default() -> Source {
        Source::from("")
    }
}

impl From<&str> for Source {
    fn from(id: &str) -> Source {
        Source {
            kind: SourceKind::Trait,
            id: id.to_string(),
        }
    }
}

impl From<String> for Source {
    fn from(id: String) -> Source {
        Source {
            kind: SourceKind::Trait,
            id,
        }
    }
}

impl Source {
    /// Where something given along the containers (`mech::carry`) comes from, for the log: a
    /// doctrine or a facility by its category tag, anything else by its bare id (as a trait or an
    /// item always was).
    pub fn given_by(def: &str) -> Source {
        use crate::data::defs::cat;
        match content().def(def) {
            Some(d) if d.has_tag(cat::DOCTRINE) => Source::doctrine(def),
            Some(d) if d.has_tag(cat::FACILITY) => Source::facility(def),
            _ => Source::from(def),
        }
    }

    pub fn doctrine(id: &str) -> Source {
        Source {
            kind: SourceKind::Doctrine,
            id: id.to_string(),
        }
    }
    pub fn facility(id: &str) -> Source {
        Source {
            kind: SourceKind::Facility,
            id: id.to_string(),
        }
    }
    pub fn site(id: &str) -> Source {
        Source {
            kind: SourceKind::Site,
            id: id.to_string(),
        }
    }
    pub fn kin(id: &str) -> Source {
        Source {
            kind: SourceKind::Kin,
            id: id.to_string(),
        }
    }
    pub fn enemy(id: &str) -> Source {
        Source {
            kind: SourceKind::Enemy,
            id: id.to_string(),
        }
    }
    pub fn building(id: &str) -> Source {
        Source {
            kind: SourceKind::Building,
            id: id.to_string(),
        }
    }
    /// The name a log line shows.
    pub(crate) fn name(&self) -> String {
        use crate::data::refs::RefKind;
        let c = content();
        match self.kind {
            SourceKind::Trait => c
                .traits
                .get(&self.id)
                .map(|t| RefKind::Trait.mark(&t.id, &t.name))
                .or_else(|| {
                    c.equip(&self.id)
                        .map(|e| RefKind::Equip.mark(&e.id, &e.name))
                })
                .unwrap_or_else(|| self.id.clone()),
            SourceKind::Doctrine => match c.doctrine(&self.id) {
                Some(d) => t!(
                    "battle.doctrine",
                    name = RefKind::Doctrine.mark(&d.id, &d.name)
                ),
                None => self.label(),
            },
            // A facility has no line of its own here yet: it shows as its label, as it did when
            // sources were strings (kept as it was; see the refactor notes).
            SourceKind::Facility | SourceKind::Site => self.label(),
            SourceKind::Building => c
                .facility(&self.id)
                .map(|f| RefKind::Facility.mark(&f.id, &f.name))
                .unwrap_or_else(|| self.label()),
            SourceKind::Kin => c
                .kin(&self.id)
                .map(|k| RefKind::Kin.mark(&k.id, &k.name))
                .unwrap_or_else(|| self.label()),
            SourceKind::Enemy => t!("battle.own_rule"),
        }
    }
    /// The `source` field of a log entry, spelled as it always was.
    pub(crate) fn label(&self) -> String {
        match self.kind {
            SourceKind::Trait => self.id.clone(),
            SourceKind::Doctrine => format!("doctrine:{}", self.id),
            SourceKind::Facility | SourceKind::Building => format!("fac:{}", self.id),
            SourceKind::Site => self.id.clone(),
            SourceKind::Kin => format!("kin:{}", self.id),
            SourceKind::Enemy => format!("enemy:{}", self.id),
        }
    }
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BattleKind {
    Route,
    Surge,
    Core,
    Counter,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BattleInput {
    pub kind: BattleKind,
    pub allies: Vec<UnitSpec>,
    pub waves: Vec<Vec<UnitSpec>>,
    /// Extra tags every ally starts with (the cycle modifier).
    pub ally_tags: Vec<(Tag, i32)>,
    /// Extra tags every enemy starts with (the cycle modifier).
    pub enemy_tags: Vec<(Tag, i32)>,
    /// What the occasion itself says (R6): the sentences of the facilities and the policy around
    /// a defence. They hear the battle's events like a unit's own (`who`: `side` is the allies',
    /// `foes` the enemies'): tags put on everyone entering, grounding turning consumed stacks
    /// into wardenship.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scene: Vec<(Source, Sentence)>,
    /// What the occasion says to the fight (the battle does not ask what kind of fight it is).
    #[serde(default)]
    pub setting: Setting,
    /// Keep the full log (previews and offline batches can skip it).
    pub record: bool,
}

/// 场合对这场仗说的话（战斗不问这是哪一种仗）：
/// - `defending`：这是在守（条件“守城时”、量“守城”读它）；
/// - 波与波之间（只在还有下一波时）：先给每个还站着的己方回 `heal_bp`（最大生命的万分比，守城的
///   “喘口气”），再按顺序做 `mend`（守城入场的建筑的 `do`：回血、用掉标签）。
///
/// 路上的仗什么都没有（`Default`）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Setting {
    #[serde(default)]
    pub defending: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub heal_bp: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mend: Vec<(Source, Vec<crate::data::sentence::Outcome>)>,
    /// 每一波开打时还差几回合贴身（小地图上隔着几格开打，12-07）：贴身之前双方只能用远程和支援
    /// 技能，这几回合不算进超时。不写（或 0）是已贴身，大地图上的仗都是这样。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub closing: Vec<u8>,
}

impl Setting {
    /// 守城：在守，喘口气按 `defense_wave_heal_bp`，再做入场建筑的 `mend`。
    pub fn defence(mend: Vec<(Source, Vec<crate::data::sentence::Outcome>)>) -> Self {
        Setting {
            defending: true,
            heal_bp: balance().defense_wave_heal_bp,
            mend,
            closing: Vec::new(),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Victory,
    Planned,
    Emergency,
    Wipe,
}

impl Outcome {
    pub fn yield_bp(self) -> i32 {
        match self {
            Outcome::Victory | Outcome::Planned => 10_000,
            Outcome::Emergency => balance().yield_emergency_bp,
            Outcome::Wipe => balance().yield_wipe_bp,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogKind {
    Wave,
    Round,
    Action,
    Reaction,
    Dot,
    Tag,
    Extra,
    Facility,
    Death,
    Retreat,
    End,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    /// 许诺核对用的行动者实体，不进客户端战报。
    #[serde(skip)]
    pub(crate) actor_entity: Option<EntityId>,
    pub id: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<u32>,
    pub depth: u8,
    pub wave: u8,
    pub round: u8,
    pub kind: LogKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Which rule fired: skill, trait, equipment or facility id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub amount: i32,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Tag>,
    /// Everyone on the field right after this entry, for step-by-step playback.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snap: Vec<SnapUnit>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapUnit {
    pub name: String,
    pub icon: String,
    pub side: Side,
    pub front: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub shield: i32,
    pub pp: i32,
    pub tags: Stacks,
    pub alive: bool,
    /// A facility standing with the defenders (no HP of its own on the field).
    #[serde(
        default,
        rename = "fixture",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub support: bool,
    /// The name of the unit whose slot it rides in, when it rides in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitReport {
    /// The unit whose slot it rode in (its key), when it rode in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The entity this unit was (see `UnitSpec::entity`). Not kept in saved reports: whoever
    /// settles a fight reads it from the report it just got.
    #[serde(skip)]
    pub entity: Option<EntityId>,
    pub key: String,
    pub name: String,
    pub icon: String,
    pub side: Side,
    pub alive: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub dealt: i32,
    pub taken: i32,
    pub healed: i32,
    pub reactions: i32,
    pub tags_received: Stacks,
    pub tags_consumed: i32,
    /// The stacks the unit still carries when the battle ends (what lingers into the next route
    /// fight, `TagDef::lingers`). In memory only, like `entity`.
    #[serde(skip)]
    pub end_tags: Stacks,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BattleReport {
    pub kind: BattleKind,
    pub outcome: Outcome,
    pub waves_cleared: u8,
    pub total_waves: u8,
    pub rounds: u32,
    /// Defence previews say "lost at wave N".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost_wave: Option<u8>,
    pub yield_bp: i32,
    pub applied: Stacks,
    pub consumed: Stacks,
    pub warden_gain: i32,
    /// Tag reactions set off, by id (prototype rule; empty unless a side holds `tag_reactions`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<(String, u32)>,
    /// What the foes' shields did in this fight (战报诊断“护盾没人处理”、预演里“护盾撑过的回合”).
    #[serde(default, skip_serializing_if = "ShieldRead::is_empty")]
    pub shields: ShieldRead,
    /// The part of `reactions` the foes set off on the squad (战报诊断).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub foe_reactions: Vec<(String, u32)>,
    /// Tags the squad put on foes that no row of theirs read and nobody used up: the tag and how
    /// many times it was put on (战报诊断).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmet: Vec<(Tag, u32)>,
    pub units: Vec<UnitReport>,
    /// 敌方每个单位打完还剩多少生命（倒下的是 0），按进场的先后（第一波在前）。只在内存里，像
    /// `UnitReport::end_tags`：小地图上两组敌人互打以后，赢的一组带着伤留下（`mech::skirmish::brawl`）。
    #[serde(skip)]
    pub foes_hp: Vec<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<LogEntry>,
}

/// 战报诊断：一仗打得不顺的主要原因（[`BattleReport::trouble`]）。存在出征的每格结果和停下的那
/// 一仗上（`TileResult::trouble`、`Trip::stop_trouble`），视图和文字版翻成一句话。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Trouble {
    /// 敌人身上挡伤害的量（护盾）挡下了我方伤害的 `bp`：护盾没人处理。
    Blocked { tag: Tag, bp: i32 },
    /// 敌人在我方身上打出了反应（反应表的 id）`n` 次。
    FoeReaction { row: String, n: u32 },
    /// 我方往敌人身上挂了 `n` 次这个标签，一次也没碰出反应、没被用掉。
    Unused { tag: Tag, n: u32 },
}

impl Trouble {
    /// 哪一类（存档和视图里的 `kind`）：`blocked`、`foe_reaction`、`unused`。
    pub fn kind(&self) -> &'static str {
        match self {
            Trouble::Blocked { .. } => "blocked",
            Trouble::FoeReaction { .. } => "foe_reaction",
            Trouble::Unused { .. } => "unused",
        }
    }
}

/// 敌人的护盾在一场里做了什么：替他们挡下的伤害、打进他们血量的伤害、结束时还有敌人在
/// 护盾后面的回合数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShieldRead {
    pub absorbed: i32,
    pub hurt: i32,
    pub rounds: u32,
}

impl ShieldRead {
    pub fn is_empty(&self) -> bool {
        self.absorbed == 0 && self.rounds == 0
    }

    /// 我方打出去的伤害里，被敌人的护盾挡下的万分比。
    pub fn share_bp(&self) -> i32 {
        let all = self.absorbed as i64 + self.hurt as i64;
        if all <= 0 {
            0
        } else {
            (self.absorbed as i64 * 10_000 / all) as i32
        }
    }
}

impl BattleReport {
    /// 我方在敌人身上打出的反应（反应表的 id 和次数，按第一次出现的先后）：敌人在我方身上
    /// 打出的不算。
    pub fn our_reactions(&self) -> Vec<(String, u32)> {
        self.reactions
            .iter()
            .filter_map(|(id, n)| {
                let foe = self
                    .foe_reactions
                    .iter()
                    .find(|(x, _)| x == id)
                    .map_or(0, |x| x.1);
                (*n > foe).then(|| (id.clone(), n - foe))
            })
            .collect()
    }

    /// 我方这一仗掉的血占全队生命上限的万分比（挨的减去回的，每人不低于零）。
    pub fn lost_bp(&self) -> i32 {
        let max: i64 = self.units.iter().map(|u| u.max_hp as i64).sum();
        let lost: i64 = self
            .units
            .iter()
            .map(|u| (u.taken - u.healed).clamp(0, u.max_hp) as i64)
            .sum();
        if max <= 0 {
            0
        } else {
            (lost * 10_000 / max) as i32
        }
    }

    /// 战报诊断：没打赢，或者赢了但掉血到 `diagnose_hard_bp` 的一仗，主要卡在哪（[`Trouble`]）。
    /// 从这一仗的账里归纳，不认敌人和反应的 id：每种原因的读数除以它在 `balance.json` 里的门槛，
    /// 过了门槛的里面取比值最大的（一样大按护盾、敌人的反应、没用上的标签的先后）。
    pub fn trouble(&self) -> Option<Trouble> {
        let b = balance();
        if self.won() && self.lost_bp() < b.diagnose_hard_bp {
            return None;
        }
        let mut best: Option<(i64, Trouble)> = None;
        let mut offer = |score: i64, t: Trouble| {
            if score >= 10_000 && best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, t));
            }
        };
        if self.shields.absorbed > 0 {
            if let Some(tag) = Tag::backed_by(crate::data::Gauge::Shield) {
                let bp = self.shields.share_bp();
                offer(
                    bp as i64 * 10_000 / b.diagnose_shield_bp.max(1) as i64,
                    Trouble::Blocked { tag, bp },
                );
            }
        }
        for (row, n) in &self.foe_reactions {
            offer(
                *n as i64 * 10_000 / b.diagnose_foe_reactions.max(1) as i64,
                Trouble::FoeReaction {
                    row: row.clone(),
                    n: *n,
                },
            );
        }
        // Only the halves of a row of the battle table: a tag nothing reads is no lack of a match.
        let halves: Vec<Tag> = content()
            .rows(crate::data::Occasion::Target)
            .filter(|r| !r.dormant)
            .filter_map(|r| r.pair())
            .flat_map(|(a, b)| [a, b])
            .collect();
        for (tag, n) in self.unmet.iter().filter(|(t, _)| halves.contains(t)) {
            offer(
                *n as i64 * 10_000 / b.diagnose_unused.max(1) as i64,
                Trouble::Unused { tag: *tag, n: *n },
            );
        }
        best.map(|x| x.1)
    }

    pub fn won(&self) -> bool {
        self.outcome == Outcome::Victory
    }
    pub fn seconds(&self) -> i64 {
        self.rounds as i64 * balance().battle_round_secs
    }
}
