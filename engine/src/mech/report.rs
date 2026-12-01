//! 战斗的输入和输出（`mech::battle` 跑一场用的类型）：一名参战者、一场战斗的输入、战报。存档里存
//! 战报和出征的输入，所以这些类型放在局面组（docs/design-v2-decouple.md 第 1 步），战斗模拟
//! 本身留在 `mech::battle`。

use crate::data::defs::Deploy;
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
    /// How the unit stands in the fight (`FighterDef::deploy`). A supporting unit (a facility
    /// standing with the defenders) cannot be targeted, has no turn of its own and never counts
    /// toward a side being alive; it only reacts (PP skills) and lends its rule changes to its
    /// side.
    #[serde(default)]
    pub deploy: Deploy,
    /// HP missing when the battle starts (an operative's carried wounds, `mech::medic`): the unit
    /// starts at `max_hp - damage`, at least 1. Applied after every bonus to `max_hp`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub damage: i32,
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
    pub fn building(id: &str) -> Source {
        Source {
            kind: SourceKind::Building,
            id: id.to_string(),
        }
    }
    /// The name a log line shows.
    pub(crate) fn name(&self) -> String {
        let c = content();
        match self.kind {
            SourceKind::Trait => c
                .traits
                .get(&self.id)
                .map(|t| t.name.clone())
                .or_else(|| c.equip(&self.id).map(|e| e.name.clone()))
                .unwrap_or_else(|| self.id.clone()),
            SourceKind::Doctrine => match c.doctrine(&self.id) {
                Some(d) => t!("battle.doctrine", name = d.name),
                None => self.label(),
            },
            // A facility has no line of its own here yet: it shows as its label, as it did when
            // sources were strings (kept as it was; see the refactor notes).
            SourceKind::Facility | SourceKind::Site => self.label(),
            SourceKind::Building => c
                .facility(&self.id)
                .map(|f| f.name.clone())
                .unwrap_or_else(|| self.label()),
        }
    }
    /// The `source` field of a log entry, spelled as it always was.
    pub(crate) fn label(&self) -> String {
        match self.kind {
            SourceKind::Trait => self.id.clone(),
            SourceKind::Doctrine => format!("doctrine:{}", self.id),
            SourceKind::Facility | SourceKind::Building => format!("fac:{}", self.id),
            SourceKind::Site => self.id.clone(),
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
    /// What buildings entering a defence do for every defender still standing after each wave
    /// but the last (反应表的守城行的 `do`: heal, use up tags), in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mend: Vec<(Source, Vec<crate::data::sentence::Outcome>)>,
    /// Defence battles enable `defense_only` start tags.
    pub defense: bool,
    /// Keep the full log (previews and offline batches can skip it).
    pub record: bool,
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitReport {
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
    pub units: Vec<UnitReport>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<LogEntry>,
}

impl BattleReport {
    pub fn won(&self) -> bool {
        self.outcome == Outcome::Victory
    }
    pub fn seconds(&self) -> i64 {
        self.rounds as i64 * balance().battle_round_secs
    }
}
