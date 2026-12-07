//! Game state. Everything here is saved; derived values (border, alerts, power) are recomputed.

use crate::data::Resources;
use crate::kernel::cols::{Col, Row, Side};
use crate::kernel::entity::{ContainerId, DefId, Entity, EntityId, Place, Store};
use crate::kernel::geom::Cell;
use crate::kernel::rng::Rng;
use crate::l10n::Text;
use crate::mech::battle::report::{BattleReport, Outcome};
use crate::rules::actor::Cast;
use crate::t;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One track's progress in this cycle.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub level: i32,
    pub breaks: i32,
}

/// A fixed map's script state.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Script {
    /// Entry ids that fired, in the order they fired.
    pub fired: Vec<String>,
    /// When each of `fired` fired, same order (the current goal counts its time from these,
    /// `mech::script::goal`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fired_at: Vec<i64>,
    /// The entry whose hint is shown now (the latest hint that fired).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// When that hint fired.
    #[serde(default)]
    pub hint_at: i64,
    /// 来潮 the script has sent (`Gift::tide`), each until one on its tile is held.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tides: Vec<PlannedTide>,
}

/// A scripted 来潮 on its way: it reaches `tile` at `at`; one not held comes again `every`
/// seconds later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedTide {
    pub tile: Cell,
    pub at: i64,
    pub every: i64,
}

/// A game's unlock state (absent when everything is open). The `done` counters live on the cycle
/// (`Cycle::done`) and founded departments on the organisation (`Org::departments`): both are
/// kept in every game, unlock state or not.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Unlocks {
    /// The start profile (`unlocks.json`, `profiles`): its condition overrides apply.
    pub profile: String,
    /// Unlock ids open now.
    pub open: BTreeSet<String>,
    /// Tiles where a route fight was won (the conditions' `won` quantity).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub won: BTreeSet<Cell>,
}

/// 40: surge events keep battle diagnoses (never shipped on main: 41 came first).
/// 41: the cycle records accumulated offline pause time for periodic rules.
/// 42: both of the above (surge diagnoses on top of 41).
/// 47: an entity that marched away from a building slot remembers it (`State::home`).
/// 48: tiles stand in their district's container (or the map's); owned is a plot mark.
/// 49: fog is a plot mark (`Tile::revealed` is gone).
/// 61: the old tutorial retired (#287): no map ending, no records, hint keys moved to `home`.
/// 62: a squad can sweep a home tile's small map (`Errand::squad`, `Tile::skirmish`, #288).
/// 63: potions carried into a small map (`Skirmish::potions`).
pub const SAVE_VERSION: u32 = 71;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Terrain {
    Hq,
    City,
    Rift,
    Special,
    Barrier,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecialKind {
    /// Claimable; raises trust of adjacent districts.
    Landmark,
    /// One-time supplies on the first win.
    Cache,
    /// One-time intel and a hint on the first win.
    Clue,
    /// This cycle's otherworld core at the map edge. Sealed, never owned.
    Core,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dial {
    Mine,
    Balance,
    Seal,
}

impl Dial {
    pub fn idx(self) -> usize {
        match self {
            Dial::Mine => 0,
            Dial::Balance => 1,
            Dial::Seal => 2,
        }
    }
    pub fn name(self) -> String {
        t!(match self {
            Dial::Mine => "dial.mine",
            Dial::Balance => "dial.balance",
            Dial::Seal => "dial.seal",
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RiftState {
    pub kind: String,
    pub dial: Dial,
    pub residents: i32,
    pub talent: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tile {
    /// 地块标签（占领……）：是否标签，按位存（[`Marks`]）。
    #[serde(default, skip_serializing_if = "Marks::is_empty")]
    pub marks: Marks,
    pub terrain: Terrain,
    /// 镇守度 0..=100.
    pub warden: i32,
    /// Residents living here; they join the district when the tile is claimed.
    #[serde(default)]
    pub natives: i32,
    /// The building slots: position 0 holds the building in use, position 1 a building kept
    /// while the tile is abandoned (it goes back to 0 when the tile is retaken). Opened when the
    /// board is laid (`Cycle::set_tiles`).
    pub site: ContainerId,
    /// The garrison slot: the operative holding this tile.
    pub guard: ContainerId,
    /// Owned at some point this cycle: results count a tile (and a rift) once, however often it
    /// is abandoned and retaken.
    #[serde(default)]
    pub ever_owned: bool,
    /// 巢穴强度: its enemies' HP and attack on top of the ring, in basis points (0 reads as
    /// 10000). Rolled at map generation from `tile_danger_bp`; routes only, not surges.
    #[serde(default)]
    pub danger_bp: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rift: Option<RiftState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special: Option<SpecialKind>,
    #[serde(default)]
    pub special_done: bool,
    /// Enemy content ids per wave.
    pub waves: Vec<Vec<String>>,
    /// 这一格的小地图（`skirmish.json`，#288）：小队能进去逐个击破（`Command::Sweep`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skirmish: Option<String>,
    /// 能反复进的地点（`maps.json` 的 `revisit`）：进出不限次数，打赢不变成能占的地。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub revisit: bool,
    /// Result of the last surge here (for the self-sufficiency check).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_surge: Option<bool>,
    /// 难度档 of a fixed map's tile (in place of the ring, `mech::pressure`); none on random maps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i32>,
    /// 曾经的用途: the facility id (or `housing`) this plot used to be. Set through
    /// `Cycle::set_former`: the plot's entity carries that building's origin tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub former: Option<String>,
    /// Workers who came with a scripted building (`mech::script`): they fill its jobs before the
    /// district's residents do and live on site (no housing). None on random maps.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub staff: i32,
}

impl Tile {
    /// 揭开了：没有迷雾（`Mark::FOG`）。
    #[inline]
    pub fn revealed(&self) -> bool {
        !self.marks.has(Mark::FOG)
    }

    /// 揭开（去掉迷雾），或者重新盖上（测试、调试场景）。
    pub fn set_revealed(&mut self, on: bool) {
        self.marks.set(Mark::FOG, !on);
    }

    /// 巢穴强度 in basis points (10000 = as the ring says).
    pub fn danger(&self) -> i32 {
        if self.danger_bp > 0 {
            self.danger_bp
        } else {
            10_000
        }
    }

    pub fn passable(&self) -> bool {
        self.terrain != Terrain::Barrier
    }
    /// Can this tile become territory once wardenship is full?
    pub fn claimable_kind(&self) -> bool {
        match self.terrain {
            Terrain::City | Terrain::Rift => true,
            Terrain::Special => self.special != Some(SpecialKind::Core),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct District {
    pub id: u16,
    pub name: Text,
    /// Its tiles' container (role `ZONE`, `mech::query`): its tiles in the order they joined.
    /// Opened when the districts are founded (`Cycle::set_districts`).
    pub zone: ContainerId,
    pub trust: i32,
    pub population: i32,
    /// Growth progress toward the next resident, x10000.
    #[serde(default)]
    pub growth: i32,
    /// Talent points x100 per profession.
    #[serde(default)]
    pub talent: BTreeMap<String, i32>,
    #[serde(default)]
    pub instructors: BTreeMap<String, i32>,
    /// Profession fill order for jobs.
    pub priority: Vec<String>,
    #[serde(default)]
    pub policy: Option<String>,
    /// District flavour trait given to candidates raised here.
    pub flavor: String,
    #[serde(default)]
    pub contiguous: bool,
    /// Joined up at some point this cycle (results count a district once).
    #[serde(default)]
    pub ever_contiguous: bool,
    /// 正式街区 (policies, talent and candidates); false: 边街 (`mech::zoning`).
    #[serde(default = "yes")]
    pub formal: bool,
    /// 主色：街区色板（`Content::district_colors`）里的编号。建立时随机给（`mapgen::paint`），
    /// 玩家可以改（`Command::PaintDistrict`）；只是外观。
    pub color: u16,
}

impl District {
    /// Its name as a mention to keep in an event (docs/ref-contract.md).
    pub fn mention(&self) -> crate::l10n::Arg {
        crate::data::refs::RefKind::District.kept(self.id, self.name.clone())
    }

    /// Its name as a mention in a sentence.
    pub fn said(&self) -> String {
        crate::data::refs::RefKind::District.mark(self.id, &self.name.render())
    }
}

fn yes() -> bool {
    true
}

/// 队员数据块：名字、出身、九项属性、特质、经历计数、战术规则、锁定。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Persona {
    pub name: Text,
    /// 0 = N, 1 = R, 2 = SR, 3 = SSR.
    pub rarity: u8,
    /// Where they came from, e.g. "钟表匠巷 · 工程师".
    pub origin: Text,
    #[serde(default)]
    pub origin_district: Option<u16>,
    #[serde(default)]
    pub origin_prof: Option<String>,
    /// One per attribute (`stats.json` order).
    pub stats: Vec<i32>,
    pub traits: Vec<String>,
    /// Traits grown from experience (do not use rarity slots).
    #[serde(default)]
    pub exp_traits: Vec<String>,
    /// Tactic rules, stored as orders (`data::sentence::Order`).
    pub orders: Vec<crate::data::sentence::Order>,
    #[serde(default)]
    pub counters: BTreeMap<String, i32>,
    #[serde(default)]
    pub special: Option<String>,
    #[serde(default)]
    pub locked: bool,
}

/// 可出战数据块：当前血量（缺多少）和倒下的读条（`mech::medic`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fighter {
    /// HP missing, against the max HP of a route fight (`medic::max_hp`); 0 is full health. Kept
    /// absolute, so a fight starts at its own max HP minus this.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub damage: i32,
    /// Downed (HP 0): fights nowhere until healed, passing a medical building, or `up_at`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub down: bool,
    /// When a downed operative stands up by themselves; 0 while the timer has not started (still
    /// out on the trip that downed them).
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub up_at: i64,
    /// Tags carried out of the last route fight into the next (`TagDef::lingers`, only on maps
    /// with `MapDef::carry_tags`); a medical building on the route, a heal or going down clears
    /// them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<(crate::data::Tag, i32)>,
}

impl Fighter {
    /// What they carry into a fight now: the wound, whether they are down, the lingering tags
    /// (`unit::entering`).
    pub fn hurt(&self) -> Hurt {
        Hurt {
            damage: self.damage,
            down: self.down,
            tags: self.tags.clone(),
        }
    }
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}

fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}

/// A trip member's health when the trip is back (`Trip::hp`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hurt {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub damage: i32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub down: bool,
    /// Lingering tags they come back with (`Fighter::tags`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<(crate::data::Tag, i32)>,
}

/// 一个地块标签（`data::hooks::PLOT_MARKS` 里的位置）。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Mark(u8);

impl Mark {
    /// 占领（`hooks::PLOT_OWNED`）。
    pub const OWNED: Mark = Mark(0);
    /// 迷雾（`hooks::PLOT_FOG`）。
    pub const FOG: Mark = Mark(1);

    pub fn name(self) -> &'static str {
        crate::data::hooks::PLOT_MARKS[self.0 as usize]
    }

    pub fn named(name: &str) -> Option<Mark> {
        crate::data::hooks::PLOT_MARKS
            .iter()
            .position(|m| *m == name)
            .map(|k| Mark(k as u8))
    }
}

/// 格子上的是否标签（[`Mark`]），按位存：问“有没有占领”是一次位运算，不比字符串。存档里写成
/// 名字的列表。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks(u32);

impl Marks {
    /// Every mark at once, as bits (to compare or remember a tile's marks whole).
    pub fn bits(self) -> u32 {
        self.0
    }

    pub fn has(self, m: Mark) -> bool {
        self.0 & (1 << m.0) != 0
    }

    pub fn set(&mut self, m: Mark, on: bool) {
        if on {
            self.0 |= 1 << m.0;
        } else {
            self.0 &= !(1 << m.0);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// The marks set, in `PLOT_MARKS` order.
    pub fn iter(self) -> impl Iterator<Item = Mark> {
        (0..crate::data::hooks::PLOT_MARKS.len() as u8)
            .map(Mark)
            .filter(move |m| self.has(*m))
    }
}

impl Serialize for Marks {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.iter().map(Mark::name))
    }
}

impl<'de> Deserialize<'de> for Marks {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let names: Vec<String> = Vec::deserialize(d)?;
        let mut m = Marks::default();
        for n in names {
            let k = Mark::named(&n)
                .ok_or_else(|| serde::de::Error::custom(format!("unknown plot mark {n}")))?;
            m.set(k, true);
        }
        Ok(m)
    }
}

/// An entity's state, in blocks by interface (docs/design-v2-refactor.md, 目标类型): code asks
/// whether a block is there, not what kind of thing it is.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<Box<Persona>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fighter: Option<Fighter>,
    /// A board tile's own state (terrain, wardenship, what is built there…).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<Tile>,
    /// A squad: its route and trips.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub squad: Option<Box<Squad>>,
    /// A district: residents, trust, talent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub district: Option<Box<District>>,
    /// An operative's equipment slot: the container the item it carries is in. Allocated on first equip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear: Option<ContainerId>,
    /// A building's levels above the first (`mech::layout::upgrade`); it travels with the building.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub grade: u8,
    /// 钉子: 自动摆放 leaves this building where it is (`mech::layout`); it travels with it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// 原位：从一格的建筑槽摆进小队的东西记着它从哪来。它在队里期间那个位置给它留着（别的放
    /// 不进去，`Cycle::held`），撤下时回去（`Cycle::stand_down`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<Place>,
}

pub(crate) fn default_board() -> crate::data::board::Board {
    *crate::data::board::default_board()
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// An operative: an entity whose definition is its class, with a persona and a fighter block.
/// The entity number is the operative id seen in views, reports and commands.
pub type Operative = Entity<State>;

impl Entity<State> {
    /// The operative data (panics on an entity without it: only operatives are asked).
    pub fn persona(&self) -> &Persona {
        self.state
            .persona
            .as_ref()
            .unwrap_or_else(|| panic!("entity {} has no persona", self.id.0))
    }

    pub fn persona_mut(&mut self) -> &mut Persona {
        let id = self.id.0;
        self.state
            .persona
            .as_mut()
            .unwrap_or_else(|| panic!("entity {id} has no persona"))
    }

    pub fn fighter(&self) -> &Fighter {
        self.state
            .fighter
            .as_ref()
            .unwrap_or_else(|| panic!("entity {} cannot fight", self.id.0))
    }

    pub fn fighter_mut(&mut self) -> &mut Fighter {
        let id = self.id.0;
        self.state
            .fighter
            .as_mut()
            .unwrap_or_else(|| panic!("entity {id} cannot fight"))
    }

    /// The operative's class (its definition id).
    pub fn class(&self) -> &str {
        &self.def
    }
}

/// A recruit waiting in the pool. `id` is the offer number commands use; the recruit itself is an
/// entity in the cycle's store (`entity`, its future operative id), not on the roster yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Candidate {
    pub id: u32,
    pub entity: EntityId,
    pub source: Text,
    pub arrived: i64,
    /// Hired for nothing (a scripted walk-in, `mech::script`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub free: bool,
    /// Joins the first squad with room when hired.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joins: bool,
    /// 旧人重逢: someone left behind in an earlier cycle, back on the street (`Org::old_faces`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub familiar: bool,
}

/// A special operative kept across cycles (`Org::specials`): its number, definition and persona.
/// It enters the cycle's store when a cycle starts (`sim::choose_map`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SealedSpecial {
    pub id: EntityId,
    pub def: DefId,
    pub persona: Persona,
}

impl SealedSpecial {
    pub fn of(op: &Operative) -> Self {
        SealedSpecial {
            id: op.id,
            def: op.def.clone(),
            persona: op.persona().clone(),
        }
    }

    /// An ordinary operative as they leave a cycle: only the traits picked, experience under
    /// way dropped, ties to the old map cut.
    pub fn carried(op: &Operative, keep: &[String]) -> Self {
        let mut s = Self::of(op);
        let p = &mut s.persona;
        p.traits.retain(|t| keep.contains(t));
        p.exp_traits.retain(|t| keep.contains(t));
        p.counters.clear();
        p.origin_district = None;
        p.locked = false;
        s
    }

    /// The operative as it starts a cycle: idle, rested, carrying nothing.
    pub fn to_operative(&self) -> Operative {
        Entity::new(
            self.id,
            self.def.clone(),
            State {
                persona: Some(Box::new(self.persona.clone())),
                fighter: Some(Fighter::default()),
                gear: None,
                ..Default::default()
            },
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TileResult {
    pub tile: Cell,
    pub outcome: Outcome,
    pub rounds: u32,
    #[serde(default)]
    pub report: Option<u32>,
    /// Fought with something passing a building of ours gave (`Station::boosted`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub boosted: bool,
    /// What the foes' shields did in this fight (诊断“护盾没人处理”).
    #[serde(
        default,
        skip_serializing_if = "crate::mech::battle::report::ShieldRead::is_empty"
    )]
    pub shields: crate::mech::battle::report::ShieldRead,
    /// 战报诊断：这一仗没打赢或赢得吃力时，主要卡在哪（`BattleReport::trouble`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<crate::mech::battle::report::Trouble>,
}

/// One tile of a planned trip in walking order, with the party's health after it (整圈连算:
/// wounds carry from fight to fight). Kept in memory only, like `Trip::inputs`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Station {
    pub tile: Cell,
    /// A fight was fought here.
    pub fought: bool,
    /// A medical building of ours healed the party here.
    pub healed: bool,
    /// The party's health after this tile, percent of everyone's max HP together.
    pub hp_pct: i32,
    /// How many of the party are down after this tile.
    pub down: u32,
    /// 路过: the pass rows of the reaction table that went off here (ids, table order).
    pub passed: Vec<String>,
    /// The fight here was fought with something passing gave (on the party or on a foe).
    pub boosted: bool,
    /// Reactions the fight here set off, by id, how many times.
    pub reactions: Vec<(String, u32)>,
    /// Of `reactions`, how many the foes set off on the party (战报诊断, the eval kit).
    pub foe_reactions: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Trip {
    pub start: i64,
    pub end: i64,
    pub results: Vec<TileResult>,
    /// Tiles actually walked (route prefix up to where the squad turned back).
    pub walked: Vec<Cell>,
    pub outcome: Outcome,
    pub loot: Resources,
    #[serde(default)]
    pub drops: Vec<String>,
    /// Per-operative counter increments to apply on return.
    #[serde(default)]
    pub counters: BTreeMap<u32, BTreeMap<String, i32>>,
    /// Battle inputs per fought tile, kept in memory so a client can replay any fight with the
    /// full cause-chain log (combat is pure, so re-simulating gives the identical result).
    #[serde(skip)]
    pub inputs: Vec<(Cell, crate::mech::battle::report::BattleInput)>,
    /// The tiles walked with the party's health after each (`Station`); in memory only.
    #[serde(skip)]
    pub chain: Vec<Station>,
    /// The tile the squad stopped in front of: the fight there is not a sure win, so it was not
    /// fought (design v2: routes stop at walls). `None` when the route was walked to the end or
    /// the trip was a hard fight.
    #[serde(default)]
    pub stopped_at: Option<Cell>,
    /// Report of the fight the squad turned down at `stopped_at` (why it stopped). Stored again
    /// only when the stop moves, so walls do not fill the report buffer.
    #[serde(default)]
    pub stop_report: Option<u32>,
    /// How the turned-down fight would have ended.
    #[serde(default)]
    pub stop_outcome: Option<Outcome>,
    /// What the foes' shields did in the turned-down fight (诊断“护盾没人处理”).
    #[serde(
        default,
        skip_serializing_if = "crate::mech::battle::report::ShieldRead::is_empty"
    )]
    pub stop_shields: crate::mech::battle::report::ShieldRead,
    /// 战报诊断 of the turned-down fight (`BattleReport::trouble`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_trouble: Option<crate::mech::battle::report::Trouble>,
    /// A hard fight (`Command::Assault`): every tile fought, a loss always sends the squad to rest.
    #[serde(default)]
    pub forced: bool,
    /// No hostile tile fought: the trip only walked owned ground (yields `patrol_loot`).
    #[serde(default)]
    pub patrol: bool,
    /// Who went (the members standing when it set out) and their health when it is back; written
    /// to their fighter blocks on return (`medic::commit`). A heal while they are out changes this.
    #[serde(default)]
    pub hp: BTreeMap<u32, Hurt>,
    /// The turned-down fight would be won at full health: the squad stopped for lack of HP.
    #[serde(default)]
    pub stop_hp: bool,
    /// 环线: the route is a ring back to ground of ours (`routes::anchor`) and was walked whole,
    /// so there was no way back to walk.
    #[serde(default)]
    pub closed: bool,
    /// 暗轨调防: seconds this trip took on top to get the squad to its outpost (`Squad::deploy`).
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub deploy: i64,
    /// Owned medical buildings passed on the way that healed the squad.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub healed_at: Vec<Cell>,
    /// 路过: the pass rows of the reaction table that went off on the way, where (row ids).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passed: Vec<(Cell, String)>,
    /// This trip is a one-off (出击 1 趟): its route and anchors. `None` for a lap of the
    /// standing route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub once: Option<Leg>,
    /// The reactions each fight of this trip set off, filed in the codex at the moment that
    /// fight is over on the trip's timeline (`routes::segments`), not when the trip is worked
    /// out at departure: a name comes out when the fight it went off in is fought. Emptied as
    /// they are filed (`routes::file_found`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<Found>,
}

/// What one fight of a trip set off, and when it is fought (`Trip::found`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Found {
    /// The second the fight is over (`routes::segments`, rounded up).
    pub at: i64,
    pub reactions: Vec<(String, u32)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Squad {
    pub id: u32,
    pub name: Text,
    /// The lineup: the container its members are in (`Cycle::members`).
    pub lineup: ContainerId,
    pub route: Vec<Cell>,
    #[serde(default)]
    pub trip: Option<Trip>,
    #[serde(default)]
    pub last: Option<Trip>,
    #[serde(default)]
    pub trips: u32,
    /// The next trip is a hard fight (`Command::Assault`); cleared when that trip is planned.
    #[serde(default)]
    pub force: bool,
    /// 出击 1 趟 (`Command::Sortie` with `repeat: false`) waiting to go: the next trip walks it
    /// instead of the standing route, which stays and is taken up again when that trip is back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub once: Option<Leg>,
    /// The anchors the player set the standing route by (`route` is them with the way between
    /// filled in, `mech::routes::fill`); kept while the route is put away (`parked`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<Cell>,
    /// Why the squad stays at home with a route to walk (`mech::routes::waiting`); it sets out by
    /// itself once that is over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<Wait>,
    /// 环线 put away: the ground the ring came back to fell into alert, so the squad stands by
    /// at headquarters with the route kept here; it is taken up again once that ground is held
    /// (`mech::routes::try_start`). Setting another route drops it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parked: Vec<Cell>,
    /// 暗轨调防: the route was just taken up and is based on an outpost (`routes::outpost`), so
    /// the next trip takes the way there on top; cleared when that trip is planned.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deploy: bool,
    /// 回来后生效的换人: the lineup set while the squad was out (`Command::SetSquad` or
    /// `Command::Arrange` on a squad with a trip under way), each member with the lineup slot it
    /// will stand in, taken up when that trip is back (`routes::take_pending`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Vec<Spot>>,
    /// 回来后生效的配装调整 (docs/design-v2-tag-flow.md 第 7 节“边角”): a change to what someone
    /// carries asked for while it would move someone out with this squad, applied in order when
    /// this squad is back (`routes::take_refits`), after the trip's wounds are written back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refits: Vec<HeldRefit>,
    /// 世界地图上走的路（`mech::travel`，#447）：没有时站在总部格。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk: Option<Walk>,
}

/// 小队在世界地图上的一段路（`mech::travel`）：`path[0]` 是出发的格，`path[at]` 是现在站的格，
/// `next` 是走进下一格的时刻（走完了是 `None`，站在最后一格）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Walk {
    pub path: Vec<crate::kernel::geom::Cell>,
    pub at: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<i64>,
}

impl Walk {
    /// 现在站的格。
    pub fn here(&self) -> crate::kernel::geom::Cell {
        self.path[self.at]
    }
}

/// One change to what `host` carries held for when the squad it waits on is back
/// (`Squad::refits`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum HeldRefit {
    /// `Command::Equip`: the first item of definition `item` in the stash goes on `host` then;
    /// `None` takes off what it carries.
    Equip { host: u32, item: Option<String> },
    /// `Command::Fit`: roster member `op` goes into `host`'s gear slot then.
    Fit { host: u32, op: u32 },
}

impl HeldRefit {
    pub fn host(&self) -> u32 {
        match self {
            HeldRefit::Equip { host, .. } | HeldRefit::Fit { host, .. } => *host,
        }
    }

    /// Who goes into the slot, for a fit.
    pub fn rider(&self) -> Option<u32> {
        match self {
            HeldRefit::Fit { op, .. } => Some(*op),
            HeldRefit::Equip { .. } => None,
        }
    }
}

/// One member of a lineup and the slot it stands in (`mech::query::LINEUP`: `column × 2 + row`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub op: u32,
    pub slot: u16,
}

impl Squad {
    /// A squad with no route and nobody in it. `Cycle::add_squad` opens its lineup.
    pub fn new(id: u32, name: Text) -> Self {
        Squad {
            id,
            name,
            lineup: ContainerId(u32::MAX),
            route: vec![],
            trip: None,
            last: None,
            trips: 0,
            force: false,
            once: None,
            anchors: vec![],
            wait: None,
            parked: vec![],
            deploy: false,
            pending: None,
            refits: vec![],
            walk: None,
        }
    }
}

impl Squad {
    /// Its name as a mention to keep in an event (docs/ref-contract.md).
    pub fn mention(&self) -> crate::l10n::Arg {
        crate::data::refs::RefKind::Squad.kept(self.id, self.name.clone())
    }

    /// Its name as a mention in a sentence.
    pub fn said(&self) -> String {
        crate::data::refs::RefKind::Squad.mark(self.id, &self.name.render())
    }

    /// The route the next trip walks: the one-off waiting to go, else the standing route.
    pub fn next_route(&self) -> &[Cell] {
        match &self.once {
            Some(l) => &l.route,
            None => &self.route,
        }
    }
}

/// One route as the player gave it (`Command::Sortie`): the anchors, and the whole way with the
/// tiles between them filled in (`mech::routes::fill`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leg {
    pub anchors: Vec<Cell>,
    pub route: Vec<Cell>,
}

/// Why a squad with a route stays at home (`mech::routes::waiting`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wait {
    pub kind: WaitKind,
    /// Who it waits for (the first one in the lineup), when that is one operative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitKind {
    /// The 用药线 is on and someone is below it (or down) and cannot be healed now: medicine or
    /// rest first.
    Hurt,
    /// Everybody in the squad is down.
    Down,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Claimable,
    Claimed,
    Alert,
    SurgeLost,
    SurgeHeld,
    Candidate,
    Trait,
    Trip,
    Contiguous,
    Core,
    Special,
    Rule,
    Drop,
    Info,
    /// A system opened (`mech::unlocks`).
    Unlock,
    /// A fixed map's scripted hint line (`mech::script`).
    Hint,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub id: u32,
    pub t: i64,
    pub kind: EventKind,
    pub text: Text,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<Cell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<crate::mech::battle::report::Trouble>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct CycleStats {
    pub surges_held: i32,
    pub surges_lost: i32,
    pub max_ring: i32,
    pub rifts_suppressed: i32,
    pub core_sealed: bool,
    pub self_sufficient_hours: i32,
    pub tiles_claimed: i32,
    pub route_wins: i32,
    pub candidates: i32,
    pub best_trust: i32,
    pub contiguous_districts: i32,
    #[serde(default)]
    pub hired: i32,
    #[serde(default)]
    pub counters_won: i32,
    #[serde(default)]
    pub customized: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapPreview {
    pub seed: u64,
    pub modifier: String,
    pub barriers: Vec<Cell>,
    pub rifts: i32,
    pub specials: i32,
    pub districts: i32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    ChoosingMap,
    Active,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cycle {
    pub number: u32,
    pub phase: Phase,
    pub previews: Vec<MapPreview>,
    pub seed: u64,
    pub modifier: String,
    /// 这张图的棋盘（#245）：多大、总部在哪。入口用 `data::board::within` 进到它里面算。
    #[serde(default = "crate::mech::state::default_board")]
    pub board: crate::data::board::Board,
    pub started_at: i64,
    /// Wall-clock seconds skipped while this cycle was paused. Periodic rules run on
    /// wall time minus this offset.
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub paused_secs: i64,
    /// 睡着的小地图（`rules::dormant`，按格子号）：能反复进的地点上次离开时冻结下来的样子，
    /// 几点睡下的（图内时刻，扣掉暂停）。醒来时按它摆，再补上睡着这段时间回来的组。
    #[serde(
        default,
        skip_serializing_if = "crate::rules::dormant::Dormant::is_empty"
    )]
    pub asleep: crate::rules::dormant::Dormant<Cell, Frozen>,
    /// Every entity of this cycle: board tiles (numbered `TILE_BASE + index`), districts
    /// (`DISTRICT_BASE + index`), operatives on the roster and candidates (their own numbers),
    /// squads, items and doctrines (high range).
    pub entities: Store<State>,
    /// The roster in hiring order (specials kept from earlier cycles come after the crew, with
    /// their old numbers, so this is not number order).
    pub roster: Vec<EntityId>,
    /// Pool first, then the queue beyond `pool_cap` (never dropped).
    pub candidates: Vec<Candidate>,
    pub resources: Resources,
    /// 账本的余数（`mech::ledger`）：没凑够一整个的产出，单位是 1/10000 个 × 秒，每种资源一个
    /// （`resources.json` 的顺序）。
    #[serde(default = "crate::data::Res::zeros")]
    pub carry: Vec<i64>,
    /// 账本上次结账的时刻（扣掉暂停的秒数，`paused_secs`）。
    #[serde(default)]
    pub ledger_at: i64,
    /// 账本记的每小时产出（x10000，地图节奏的一小时），从上次结账起按它累积。
    #[serde(default = "crate::data::Res::zeros")]
    pub rate: Vec<i64>,
    pub stats: CycleStats,
    #[serde(default)]
    pub core_cut: i32,
    /// Pending research draw: pick one of these.
    #[serde(default)]
    pub research_offers: Vec<String>,
    /// Research draws paid for this cycle (drives the intel price).
    #[serde(default)]
    pub research_count: u32,
    /// 换一批 paid for this cycle (drives the scrap price).
    #[serde(default)]
    pub rerolls: u32,
    /// Tag reactions set off this cycle, by id.
    #[serde(default)]
    pub reactions: BTreeMap<String, u32>,
    /// 路过、守城的行这一局生效了几次（反应表的“给”行，按 id；收束前的整张反应表读它）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rows_hit: BTreeMap<String, u32>,
    /// 军械 levels this cycle, by track id.
    #[serde(default)]
    pub armory: BTreeMap<String, Track>,
    /// 用药线 skipped a heal for lack of medicine since it last healed (said once, `mech::medic`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub med_short: bool,
    /// What is unlocked (`mech::unlocks`); `None` is everything open, as in random-map games.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlocks: Option<Unlocks>,
    /// The fixed map in play (`maps.json`); none on a random map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    /// How many times each counted event happened this cycle (the conditions' `count`, R5): kept
    /// by the event bus (`mech::bus::emit`) for the kinds some condition counts
    /// (`Content::counted`), whether or not the game has unlock state, so departments can be
    /// founded in every game.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub done: BTreeMap<crate::data::event::EventKind, u32>,
    /// A fixed map's script (`mech::script`): which entries fired, the hint shown now. None on
    /// random maps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Script>,
    /// 这张图在运行、暂停还是逐步（时间模型，#273；`mech::errand`）。
    #[serde(default, skip_serializing_if = "MapMode::is_running")]
    pub mode: MapMode,
    /// 从这张图出发、正在进行的小地图（任务，#257 骨架第 2 步）：一次只一个。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errand: Option<Errand>,
    /// 编排改过的“来潮读不读库存”（`Gift::threat_reads_stock`，#263）：有就压过地图设定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threat_reads_stock: Option<bool>,
    /// 编排换过的价格（`Gift::costs`，#266）：有就压过地图设定。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub costs: Option<crate::data::maps::Costs>,
    /// 做成过的任务（`missions.json` 的 id，按做成的先后）：不再上任务板。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missions_done: Vec<String>,
}

/// 一张大地图的推进状态（#273，12-07 方向丙改）：运行时图内时间跟着墙钟走；暂停时不动。队伍在
/// 小地图里不改它：小地图的回合和大地图的时钟脱钩。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapMode {
    #[default]
    Running,
    Paused,
}

impl MapMode {
    pub fn is_running(&self) -> bool {
        *self == MapMode::Running
    }
}

/// 一次正在进行的任务（一张小地图，`mech::errand`）。出发的人和随身物品在 `holds` 这个容器里，
/// 不在花名册、仓库里：人只有一份，这段时间不在家。小地图本身的局面由小地图战斗（#288）放。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Errand {
    /// 放出发的人和东西的容器（`query::role::ASIDE`）；结束时原样成为信箱里那一件。
    pub holds: ContainerId,
    /// 出发的人，按出发时的花名册顺序。
    pub party: Vec<EntityId>,
    /// 出发时这张图的图内时刻。
    pub left_at: i64,
    /// 走了几步。
    pub steps: u32,
    /// 做的是任务板上哪个任务（`missions.json`）；不是任务的出发（测试、以后别的入口）没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission: Option<String>,
    /// 这一趟小地图的种子（任务写死的，或出发时从局面的随机数取）。
    #[serde(default)]
    pub seed: u64,
    /// 小地图里的局面（任务带小地图时，#288）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skirmish: Option<Skirmish>,
    /// 从家进一格清剿的小队（`Command::Sweep`）：人留在小队里，不放到一边，结束时伤直接记回去、
    /// 不进信箱。任务没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub squad: Option<u32>,
}

/// 小地图在哪（#288）：拉近的大地图格子，或者任务（在家外面，难度由任务定义写死）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Site {
    Tile(Cell),
    Away { level: i32, danger_bp: i32 },
}

/// 小地图打到哪儿了（#288，`mech::skirmish`）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// 所有组都打掉了：清剿完成。
    Cleared,
    /// 打输了，或者没人站得起来：带伤出来。
    Lost,
    /// 自己撤出来了（没清完，不带奖励）。
    Left,
}

/// 打过的一仗：在哪一格、第几步、接上了哪几组（按波的先后）、结果。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    pub at: Cell,
    pub step: u32,
    pub groups: Vec<u16>,
    pub outcome: crate::mech::battle::report::Outcome,
}

/// 两组敌人互打的一仗（不同家的组挨上，`mech::skirmish`）：第几步、`at` 那一组当“我方”、
/// `with` 那一组当敌人，谁赢了留下（带着伤），输的那组没了。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brawl {
    pub step: u32,
    pub at: u16,
    pub with: u16,
    pub winner: u16,
}

/// 一队在一张小地图里的局面（#288，`mech::skirmish`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skirmish {
    /// 小地图（`skirmish.json` 的 id）。
    pub map: String,
    /// 在哪打：敌人的强弱、战斗的场合按它。
    pub site: Site,
    /// 进来的人（花名册上的编号，按进来时的顺序；骑在别人身上的跟着宿主）。
    pub party: Vec<EntityId>,
    /// 小队站在哪一格；还没进门时没有。
    pub at: Option<Cell>,
    /// 每个人这一趟到现在的伤（含骑在别人身上的），按编号。
    pub hurt: Vec<(u32, Hurt)>,
    /// 走了几步（进门那一步算一步）。
    pub steps: u32,
    /// 每组的状态，按列存，行号就是组号（`groups` 的先后）。
    pub crew: Crew,
    pub fights: Vec<Fight>,
    pub end: Option<End>,
    /// 带进来还没喝的血瓶（`Command::MissionHeal`）。结束时剩的跟人回去。
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub potions: u32,
    /// 敌人之间打过的仗，按先后。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub brawls: Vec<Brawl>,
    /// 这一趟里点起来的光（闪光弹、篝火）：照亮离 `cell` 不超过 `reach` 格的格子，到第 `until`
    /// 步为止（0 是一直亮）。地形自己的光（路灯）不记在这里。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<Light>,
    /// 带进来还没用的道具（`kits.json` 的 id 和件数，血瓶另记在 `potions`）。结束时剩的跟人回去。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kit: Vec<(String, u32)>,
    /// 扔在地上的道具（诱饵、雷、毒雾）：哪一种、哪一格、到第几步为止（0 是一直在，雷炸了才没）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Dropped>,
    /// 盖好的建筑外壳（据点，`SkirmishDef::build`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shells: Vec<Shell>,
    /// 这一趟打掉的组掉的战利品（`GroupDef::loot`），结束时带回家。
    #[serde(default, skip_serializing_if = "crate::data::Resources::is_zero")]
    pub loot: crate::data::Resources,
    /// 小队的阵营（进来的人的定义上的阵营标签，#378）：和哪些组敌对看它。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<crate::data::Tag>,
    /// 这一趟已经发生过的人和人的互动：（带 `a` 的组和带 `b` 的组、`town.json` 里第几条），
    /// 每对人每条只发生一次（`rules::react` 的限次账，只有一本）。
    #[serde(default, skip_serializing_if = "crate::rules::react::Uses::is_empty")]
    pub met: crate::rules::react::Uses<(u16, u16), u16, ()>,
    /// 这一趟镇上发生的事，按先后（存 key 和组号，不存句子）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chatter: Vec<Chat>,
}

/// 小地图上各组的状态（底座线第 3 项）：一种量一列（`kernel::cols`），行号就是组号；站在哪一格
/// 和见闻、这一回合想做的事一起放在规则层的角色表（`rules::actor::Cast`）。进门前就按定义填好，
/// 不再有“空的时候算默认”。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crew {
    /// 还在不在。
    pub alive: Col<bool>,
    /// 角色表（`rules::actor`），行号对齐组号，最后多一行是小队：
    /// - 站位：每组站在哪一格（一开始是定义写的格子，会走的组走动后跟着变）；小队这一行不放在图上
    ///   （小队的格子是 `Skirmish::at`）。
    /// - 见闻：谁知道镇上哪些事，事是 `chatter` 的下标。
    /// - 承诺：这一回合想做的事（`motives.json` 优先表挑的那一行，对着哪一格；每回合重挑）。
    pub cast: Cast<u16, crate::data::skirmish::Motive, Cell>,
    /// 被惊动了（巡逻、追猎的组在追小队）。
    pub roused: Col<bool>,
    /// 巡逻的组下一个要去的点（`route` 的下标，`route.len()` 是回起点）。
    pub leg: Col<u8>,
    /// 听见哪一格打起来了（声响），正朝那一格走。
    pub heard: Col<Option<Cell>>,
    /// 被闪光弹晃到第几步为止（这几步里不动）。
    pub stun: Col<Option<u32>>,
    /// 这一趟里得到的标签（通缉、气头上……）。
    pub status: Side<crate::data::Tag>,
    /// 每组里的人（`folk` 的行号，按定义里 `foes` 的先后）：组是装人的容器。
    pub members: Side<u32>,
    /// 小地图上的人，一人一行。
    pub folk: Folk,
    /// 上次人和人互动以后变了的组（挪了、标签变了、知道了新事、没了，`kernel::dirty`）：互动只看
    /// 至少一边变了的那几对。`None` 是全都要看（刚进门、刚读档）。不存档。
    #[serde(skip)]
    pub stir: Option<crate::kernel::dirty::Dirty>,
}

/// 小地图上的人（敌人、镇上的人），一人一行：组只是装人的容器，站位跟着组走。阵营在人身上，
/// 组和谁敌对看领头的（第一个）人。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Folk {
    /// 角色定义的 id。
    pub def: Vec<String>,
    /// 在哪一组（组号）。
    pub band: Col<u32>,
    /// 掉了多少生命（和别家互打留下的伤）；-1 是倒下了。
    pub hurt: Col<i32>,
    /// 阵营标签（组上写的为准，没写看定义上的）。
    pub faction: Col<Option<crate::data::Tag>>,
    /// 存续条件（衍生物、召唤物用；普通的人一直在）。
    pub lasts: Col<crate::rules::lasts::Lasts>,
    /// 朝上还是盖着（伪装的人盖着，`rules::reveal`）。
    pub face: Col<crate::rules::reveal::Face>,
}

impl Folk {
    pub fn len(&self) -> usize {
        self.def.len()
    }

    pub fn is_empty(&self) -> bool {
        self.def.is_empty()
    }

    /// 加一个人，给行号。
    pub fn push(&mut self, def: &str, band: u32, faction: Option<crate::data::Tag>) -> Row {
        self.def.push(def.to_string());
        self.hurt.push(0);
        self.faction.push(faction);
        self.lasts.push(crate::rules::lasts::Lasts::Always);
        self.face.push(crate::rules::reveal::Face::Up);
        self.band.push(band)
    }
}

impl Crew {
    /// `groups` 是每组一开始站的格子和组里的人（定义 id、阵营），按组号。
    pub fn new<'a>(
        grid: crate::kernel::geom::Grid,
        groups: impl IntoIterator<Item = (Option<Cell>, Vec<(&'a str, Option<crate::data::Tag>)>)>,
    ) -> Crew {
        let mut c = Crew {
            alive: Col::default(),
            cast: Cast::new(grid, 8, crate::data::balance().lore_cap.max(1) as usize),
            roused: Col::default(),
            leg: Col::default(),
            heard: Col::default(),
            stun: Col::default(),
            status: Side::default(),
            members: Side::default(),
            folk: Folk::default(),
            stir: None,
        };
        for (cell, people) in groups {
            let r = c.alive.push(true);
            assert_eq!(c.cast.push(cell), r);
            c.roused.push(false);
            c.leg.push(0);
            c.heard.push(None);
            c.stun.push(None);
            c.status.push();
            assert_eq!(c.members.push(), r);
            for (def, faction) in people {
                let p = c.folk.push(def, r.0, faction);
                c.members.get_mut(r).push(p.0);
            }
        }
        // 小队的一行（只记见闻）。
        c.cast.push(None);
        c
    }

    pub fn len(&self) -> usize {
        self.alive.len()
    }

    pub fn is_empty(&self) -> bool {
        self.alive.is_empty()
    }
}

/// 小地图上发生的一件事（镇上的人互动、小队和人说话、交易）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    pub step: u32,
    pub what: ChatKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ChatKind {
    /// `town.json` 的第 `rule` 条互动：带 `a` 的组和带 `b` 的组。
    Mingle { rule: u16, a: u16, b: u16 },
    /// 小队和第 `group` 组说话，对方按 `tag` 这个标签答话（`talk.<tag>.text`）。
    Talk { group: u16, tag: crate::data::Tag },
    /// 小队在第 `group` 组的店里买（`buy`）或卖了一件 `item`。
    Trade { group: u16, item: String, buy: bool },
    /// 第 `group` 组把听说的事（`chatter` 的第 `fact` 条）告诉了小队。
    Rumor { group: u16, fact: u16 },
}

/// 离开一个能反复进的地点时冻结下来的小地图（`Tile::revisit`，12-07 方向丙）：哪些组还在
/// （离开时的图内时刻是睡下的时刻，`Cycle::asleep`）。下次进来按它摆，打掉的组按 `respawn_secs` 回来。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frozen {
    pub alive: Vec<bool>,
    /// 留在图上的营地道具（据点的家具）和它们的光。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Dropped>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<Light>,
    /// 盖好的建筑外壳（据点）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shells: Vec<Shell>,
    /// 离开时数出来的每小时入账（据点里摆在外壳里的家具，`stronghold.json` 的 `yields`）。
    #[serde(default, skip_serializing_if = "crate::data::Resources::is_zero")]
    pub yields: crate::data::Resources,
}

/// 盖在小地图上的一个建筑外壳（`stronghold.json` 的 `shells`）：哪一种、左上角在哪一格。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shell {
    pub id: String,
    pub at: Cell,
}

/// 扔在小地图上的一件道具（`Skirmish::marks`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dropped {
    /// `kits.json` 的 id。
    pub item: String,
    pub cell: Cell,
    #[serde(default)]
    pub until: u32,
}

/// 小地图上一处光（`Skirmish::lights`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub cell: Cell,
    pub reach: i32,
    #[serde(default)]
    pub until: u32,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

/// 信箱里的一件（#260）：从任务（以后还有远征）带回来的人、东西和资源，玩家点收才入账。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parcel {
    pub id: u32,
    /// 落进信箱的时刻（墙钟）。
    pub at: i64,
    /// 人和东西在这个容器里（`query::role::ASIDE`）。
    pub holds: ContainerId,
    /// 出发的人，按出发时的顺序（点收时按这个顺序回花名册）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<EntityId>,
    /// 带回的资源（点收时进账本）。
    #[serde(default)]
    pub resources: Resources,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CycleSummary {
    pub number: u32,
    pub modifier: String,
    pub exp: i64,
    pub management: i64,
    pub defense: i64,
    pub exploration: i64,
    pub ended_at: i64,
}

/// 并成一行的更早几轮（#246）：轮数、各项分数的合计，和组织经验最多的那一轮得了多少。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarlierCycles {
    pub cycles: u32,
    pub exp: i64,
    pub management: i64,
    pub defense: i64,
    pub exploration: i64,
    pub best_exp: i64,
}

impl EarlierCycles {
    pub fn add(&mut self, s: &CycleSummary) {
        self.best_exp = if self.cycles == 0 {
            s.exp
        } else {
            self.best_exp.max(s.exp)
        };
        self.cycles += 1;
        self.exp += s.exp;
        self.management += s.management;
        self.defense += s.defense;
        self.exploration += s.exploration;
    }
}

impl Org {
    /// 记下一轮的总结；超过 `kept` 轮的最早几轮并进 [`Org::earlier`]。
    pub fn record(&mut self, s: CycleSummary, kept: usize) {
        self.history.push(s);
        if self.history.len() > kept {
            let n = self.history.len() - kept;
            let e = self.earlier.get_or_insert_with(Default::default);
            for old in self.history.drain(..n) {
                e.add(&old);
            }
        }
    }
}

/// Persists across cycles.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Org {
    pub exp: i64,
    pub cycles: u32,
    pub rules: BTreeMap<String, bool>,
    /// Special operatives recruited (kept across cycles).
    pub specials: Vec<SealedSpecial>,
    /// Specials whose condition was ever met.
    pub met_specials: Vec<String>,
    /// Equipment kept in sealed storage.
    pub sealed: Vec<String>,
    /// 最近几轮的总结（`balance.json` 的 `history_kept`），更早的并进 [`Org::earlier`]。
    pub history: Vec<CycleSummary>,
    /// 并掉的更早几轮：轮数、各项合计和最好的一轮（#246）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earlier: Option<EarlierCycles>,
    /// 知识库: doctrines filed to start every cycle already held.
    #[serde(default)]
    pub archive: Vec<String>,
    /// Doctrines ever held (codex).
    #[serde(default)]
    pub known_doctrines: Vec<String>,
    /// Reaction codex: total times each reaction went off, across cycles.
    #[serde(default)]
    pub codex: BTreeMap<String, u32>,
    /// 见习任务 whose reward has been claimed.
    #[serde(default)]
    pub tasks_done: Vec<String>,
    /// 用药线 settings (the rule itself is `rules[RULE_AUTO_MEDICATE]`).
    #[serde(default)]
    pub med_line: MedLine,
    /// Departments founded (`departments.json`): they stay, and every cycle starts with them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub departments: BTreeSet<String>,
    /// 亮出来的名字（标签、反应的 id），反应图鉴之外的：编排点名亮的、头一回亲眼看见的（#267）。
    /// 只在藏名字的开局（`Profile::hide_tags`）里读，见 `mech::state::hidden_names`。
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub revealed: BTreeSet<String>,
    /// 带走: who goes into the next cycle when this one is collapsed, and which traits they keep
    /// (`roster::carry`). A mark only, like sealing: nothing changes until the collapse.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry: Option<CarryPick>,
    /// The operative carried out of the last cycle; every cycle starts with them in the squad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried: Option<SealedSpecial>,
    /// 旧人重逢池: ordinary operatives left behind at the last collapses, newest last, at most
    /// `balance.old_faces_kept`. One may turn up again as a city candidate (`economy`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub old_faces: Vec<OldFace>,
}

/// `Org::old_faces`: what is remembered of someone left behind: name, class, rarity and one
/// trait to know them by (one grown from experience if they had any, `grown`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OldFace {
    pub name: Text,
    pub def: DefId,
    pub rarity: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grown: bool,
    /// The cycle number it was noted in: only cycles after that can bring them back.
    #[serde(default)]
    pub cycle: u32,
}

impl Org {
    /// The organisation's level: how many of `balance.org_levels` its experience has reached.
    pub fn level(&self) -> u32 {
        crate::data::balance()
            .org_levels
            .iter()
            .filter(|x| self.exp >= **x)
            .count() as u32
    }

    /// Note `faces` (newest last), keeping at most
    /// `balance.old_faces_kept` of the newest.
    pub fn remember_faces(&mut self, faces: impl IntoIterator<Item = OldFace>) {
        self.old_faces.extend(faces);
        let cap = crate::data::balance().old_faces_kept;
        if self.old_faces.len() > cap {
            self.old_faces.drain(..self.old_faces.len() - cap);
        }
    }
}

impl OldFace {
    pub fn of(op: &Operative, cycle: u32) -> Self {
        let p = op.persona();
        let (mark, grown) = match (p.exp_traits.first(), p.traits.first()) {
            (Some(t), _) => (Some(t.clone()), true),
            (None, t) => (t.cloned(), false),
        };
        OldFace {
            name: p.name.clone(),
            def: op.def.clone(),
            rarity: p.rarity,
            mark,
            grown,
            cycle,
        }
    }
}

/// `Org::carry`: the operative marked to be carried and the traits they keep.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CarryPick {
    pub op: u32,
    pub traits: Vec<String>,
}

/// 用药线: heal operatives at home below `below_pct` of max HP to full, as long as medicine stays
/// at or above `reserve`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MedLine {
    pub below_pct: i32,
    pub reserve: i64,
}

impl Default for MedLine {
    fn default() -> Self {
        let b = crate::data::balance();
        MedLine {
            below_pct: b.med_line_below_pct,
            reserve: b.med_line_reserve,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameState {
    pub version: u32,
    /// Bumped on every committed change; used for future sync.
    pub revision: u64,
    pub device: String,
    pub rng: Rng,
    pub time: i64,
    pub next_id: u32,
    pub org: Org,
    pub cycle: Cycle,
    #[serde(default)]
    pub events: Vec<Event>,
    /// 调试局：从调试场景搭出来，或者用过调试命令（`mech::scene`）。评估工具不收这样的局，
    /// 网页和文字版显眼地标出来。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub debug: bool,
    /// Recent full battle reports (not saved; battles can be re-run from state if needed).
    #[serde(skip)]
    pub reports: Vec<(u32, BattleReport)>,
    #[serde(skip)]
    pub(crate) command_shortfall: Option<Resources>,
    /// When set, surges append forecasts here. A copy with this on runs every rule as the real game
    /// does (events, codex, unlocks, specials, the script), so the tide can be carried on from the
    /// copy (`sim::extend_run`); only the battle replays are not kept (`restore_report`).
    #[serde(skip)]
    pub tide_log: Option<Vec<TideEntry>>,
    /// Measurement hook for the evaluation kit (`engine/evalkit`, docs/balance-eval.md): when
    /// `Some`, every route battle, every real surge and every event-log entry is appended here.
    /// Never saved; `None` costs nothing.
    #[serde(skip)]
    pub trace: Option<Vec<Trace>>,
    /// 另一张大地图（`mech::worlds`）：家之外同时在推进的那张（第二期的远征）。家就是上面
    /// `time`、`rng`、`cycle`、`events` 这一份。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub away: Option<Box<crate::mech::worlds::World>>,
    /// 家的信箱（#260）：任务、远征带回来的东西，点收才入账。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mailbox: Vec<Parcel>,
}

/// One measured outcome (see `GameState::trace`).
#[derive(Clone, Debug)]
pub enum Trace {
    Route {
        t: i64,
        tile: Cell,
        won: bool,
        /// Fought with something passing a building gave.
        boosted: bool,
        /// Tag reactions this fight set off (every row of the battle table), and of them how many
        /// were rows research added (第二段反应).
        reactions: u32,
        second: u32,
        /// Of `reactions`, the ones the foes set off on the squad.
        foe_reactions: u32,
        /// 战报诊断 of this fight (`Trouble::kind`), when it was lost or won the hard way.
        trouble: Option<&'static str>,
    },
    /// 路过: a pass row of the reaction table went off for a squad (the building's origin tag).
    Pass {
        t: i64,
        tile: Cell,
        tag: crate::data::Tag,
    },
    Surge {
        t: i64,
        tile: Cell,
        held: bool,
        /// 守城入场的建筑有几座（`defense::muster_buildings`）。
        muster: u32,
        /// 读入场给的标签的反应打出了几次（`defense::muster_reactions`）。
        muster_reactions: u32,
        /// 范围光环读的一方：碰上的读地块标签的守城行，按地块标签（`DefendRow::mark`）。
        marks: Vec<&'static str>,
        trouble: Option<&'static str>,
    },
    /// An event-log entry, by kind and text key (the log itself keeps only the latest ones): the
    /// payoff timeline (docs/balance-eval.md §爽点时间轴) is built from these.
    Event {
        t: i64,
        kind: EventKind,
        key: String,
        tile: Option<Cell>,
    },
    /// An accepted command (`Engine::command`), from any client: a play session's journal
    /// (docs/eval-interface.md), replayed to recompute metrics. The engine is deterministic and
    /// how time is advanced does not change the result, so (time, command) pairs replay exactly.
    Command {
        t: i64,
        cmd: crate::mech::intent::Command,
    },
    /// Medicine spent on a heal (`mech::medic`): by the player, or by the 用药线 rule.
    Heal { t: i64, cost: i64, auto: bool },
    /// An operative went down (HP 0); `wipe` when the whole trip party went down together.
    Down { t: i64, op: u32, wipe: bool },
}

/// 守城入场的一座建筑和它碰上的一行（反应表的守城行）。
#[derive(Clone, Copy, Debug)]
pub struct Muster {
    /// 建筑在哪一格。
    pub tile: Cell,
    pub facility: &'static crate::data::FacilityDef,
    pub row: &'static crate::data::ReactionDef,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TideEntry {
    pub t: i64,
    pub tile: Cell,
    pub held: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost_wave: Option<u8>,
    pub total_waves: u8,
    pub warden_before: i32,
    pub warden_after: i32,
    pub source: Cell,
    pub skipped_alert: bool,
    #[serde(skip)]
    pub muster: Vec<Muster>,
}

impl GameState {
    /// 进到这一局当前这张图里算（`data::board::within`）：推进、命令、画面这些入口先拿一个。
    /// 读写这一局之前立起来的守卫：这一局的棋盘，和这一局还藏着的名字（`l10n::hiding`）。
    pub fn here(&self) -> Here {
        Here(
            crate::data::board::within(self.cycle.board),
            crate::l10n::hiding(hidden_names(self)),
        )
    }
}

/// The names this game still keeps back ("tag:<id>", "reaction:<id>"), for `l10n::hiding`; empty
/// unless the start profile hides tags (`Profile::hide_tags`). A reaction shows once it has gone
/// off (the codex) or was revealed (`Org::revealed`); a tag once it is revealed or is one half of
/// a reaction that shows; a reaction card goes with its reaction.
pub fn hidden_names(state: &GameState) -> Vec<String> {
    use crate::data::content;
    let hides = state
        .cycle
        .unlocks
        .as_ref()
        .and_then(|u| content().unlocks.profile(&u.profile))
        .is_some_and(|p| p.hide_tags);
    if !hides {
        return vec![];
    }
    let org = &state.org;
    let c = content();
    let shown = |id: &str| org.revealed.contains(id) || org.codex.get(id).is_some_and(|&n| n > 0);
    let mut lit: Vec<crate::data::Tag> = Vec::new();
    let mut out = Vec::new();
    for r in &c.reactions {
        if shown(&r.id) {
            if let Some((a, b)) = r.pair() {
                lit.extend([a, b]);
            }
        } else {
            out.push(format!("reaction:{}", r.id));
        }
    }
    for t in crate::data::Tag::all() {
        let on = if t.is_card() {
            shown(t.id())
        } else {
            lit.contains(&t) || org.revealed.contains(t.id())
        };
        if !on {
            out.push(format!("tag:{}", t.id()));
        }
    }
    out
}

/// [`GameState::here`] 的守卫。
pub struct Here(
    #[allow(dead_code)] crate::data::board::Within,
    #[allow(dead_code)] crate::l10n::Hiding,
);

impl GameState {
    /// A copy to try things on (forecasts, previews, dry runs). It starts without the recent battle
    /// reports, and with the measurement logs (`tide_log`, `trace`) switched on or off as here but
    /// empty: rules only ask whether they are on, and nobody reads what a copy appended to them.
    /// Cloning these only to clear or drop them was a large part of every forecast.
    pub fn scratch(&self) -> GameState {
        GameState {
            version: self.version,
            revision: self.revision,
            device: self.device.clone(),
            rng: self.rng.clone(),
            time: self.time,
            next_id: self.next_id,
            org: self.org.clone(),
            cycle: self.cycle.clone(),
            events: self.events.clone(),
            debug: self.debug,
            reports: Vec::new(),
            command_shortfall: self.command_shortfall.clone(),
            tide_log: self.tide_log.as_ref().map(|_| Vec::new()),
            trace: self.trace.as_ref().map(|_| Vec::new()),
            // 试算只看家这张图：另一张图不跟着推进，也不用复制。
            away: None,
            mailbox: self.mailbox.clone(),
        }
    }

    /// 进账：加上 `r`，超出仓库上限（`economy::storage_cap`）的部分丢掉。所有进账都走这里（设计 v2：
    /// 仓库满了，库存不再涨，分数和威胁也跟着停）。已经在上限以上的不会被扣掉。
    pub fn gain(&mut self, r: &Resources) {
        crate::mech::ledger::credit(self, r);
    }

    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// An operative on the roster.
    pub fn op(&self, id: u32) -> Option<&Operative> {
        self.cycle.operative(id)
    }

    /// An operative's (or candidate's) name as a mention to keep in an event
    /// (docs/ref-contract.md).
    pub fn op_mention(&self, id: u32) -> crate::l10n::Arg {
        let name = self
            .op(id)
            .map(|o| o.persona().name.clone())
            .unwrap_or_default();
        crate::data::refs::RefKind::Op.kept(id, name)
    }

    pub fn op_mut(&mut self, id: u32) -> Option<&mut Operative> {
        self.cycle.operative_mut(id)
    }

    pub fn squad_mut(&mut self, id: u32) -> Option<&mut Squad> {
        self.cycle.squad_mut(id)
    }

    pub fn event(
        &mut self,
        kind: EventKind,
        text: Text,
        tile: Option<Cell>,
        op: Option<u32>,
        report: Option<u32>,
    ) {
        self.event_with_trouble(kind, text, tile, op, report, None);
    }

    pub fn event_with_trouble(
        &mut self,
        kind: EventKind,
        text: Text,
        tile: Option<Cell>,
        op: Option<u32>,
        report: Option<u32>,
        trouble: Option<crate::mech::battle::report::Trouble>,
    ) {
        if let Some(tr) = self.trace.as_mut() {
            tr.push(Trace::Event {
                t: self.time,
                kind,
                key: text.key.clone(),
                tile,
            });
        }
        let id = self.alloc_id();
        self.events.push(Event {
            id,
            t: self.time,
            kind,
            text,
            tile,
            op,
            report,
            trouble,
        });
        let keep = crate::data::balance().events_kept;
        if self.events.len() > keep {
            let drop = self.events.len() - keep;
            self.events.drain(0..drop);
        }
    }

    /// Put a report back under the number it had (see `routes::plan_trip`): no new number.
    pub fn restore_report(&mut self, id: u32, report: impl FnOnce() -> BattleReport) {
        if self.tide_log.is_none() {
            self.reports.push((id, report()));
            let keep = crate::data::balance().reports_kept;
            if self.reports.len() > keep {
                let drop = self.reports.len() - keep;
                self.reports.drain(0..drop);
            }
        }
    }

    pub fn store_report(&mut self, report: impl FnOnce() -> BattleReport) -> u32 {
        let id = self.alloc_id();
        self.restore_report(id, report);
        id
    }
}

impl crate::kernel::save::Saved for GameState {
    const FORMAT: &'static str = "idle-proto-save";
    const VERSION: u32 = SAVE_VERSION;
    fn revision(&self) -> u64 {
        self.revision
    }
    fn device(&self) -> &str {
        &self.device
    }
    fn saved_at(&self) -> i64 {
        self.time
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::save::{decode, encode, Envelope};
    use crate::mech::{commands, sim};

    #[test]
    fn old_cycles_fold_into_one_line() {
        let mut org = sim::new_game(7, 1_000_000, "test").org;
        let one = |n: u32| CycleSummary {
            number: n,
            modifier: String::new(),
            exp: n as i64 * 10,
            management: 1,
            defense: 2,
            exploration: 3,
            ended_at: n as i64,
        };
        for n in 1..=25 {
            org.record(one(n), 20);
        }
        assert_eq!(org.history.len(), 20);
        assert_eq!(org.history[0].number, 6);
        assert_eq!(
            org.earlier,
            Some(EarlierCycles {
                cycles: 5,
                exp: 150,
                management: 5,
                defense: 10,
                exploration: 15,
                best_exp: 50,
            })
        );
        // 没到上限时不并。
        let mut fresh = sim::new_game(7, 1_000_000, "test").org;
        fresh.record(one(1), 20);
        assert_eq!(fresh.earlier, None);
    }

    #[test]
    fn forecasts_reserve_report_ids_without_building_replays() {
        let mut s = sim::new_game(7, 1_000_000, "test");
        s.tide_log = Some(Vec::new());
        let next = s.next_id;
        let id = s.store_report(|| panic!("forecast generated a new replay"));
        assert_eq!(id, next);
        s.restore_report(id, || panic!("forecast regenerated a replay"));
        assert_eq!(s.next_id, next + 1);
        assert!(s.reports.is_empty());
    }

    #[test]
    fn round_trip_keeps_state_and_future() {
        let mut s = sim::new_game(7, 1_000_000, "test");
        commands::apply(
            &mut s,
            &crate::mech::intent::Command::ChooseMap { index: 0 },
        )
        .unwrap();
        sim::advance(&mut s, 1_000_000 + 5 * 3600);
        let json = encode(&s);
        let mut loaded: GameState = decode(&json).unwrap();
        assert_eq!(encode(&loaded), json);
        // The loaded copy and the original continue identically.
        sim::advance(&mut s, 1_000_000 + 30 * 3600);
        sim::advance(&mut loaded, 1_000_000 + 30 * 3600);
        assert_eq!(encode(&s), encode(&loaded));
    }

    #[test]
    fn rejects_tampering_and_incompatible_versions() {
        let s = sim::new_game(7, 1_000_000, "test");
        let json = encode(&s);
        let tampered = json.replacen("\"time\":1000000", "\"time\":1000001", 1);
        assert!(decode::<GameState>(&tampered).is_err());
        let mut env: Envelope = serde_json::from_str(&json).unwrap();
        for version in [39, 40, 41] {
            env.version = version;
            assert_eq!(
                decode::<GameState>(&serde_json::to_string(&env).unwrap()).unwrap_err(),
                t!(
                    "err.save.too_old",
                    version = version,
                    current = SAVE_VERSION
                )
            );
        }
        env.version = SAVE_VERSION + 1;
        assert!(decode::<GameState>(&serde_json::to_string(&env).unwrap()).is_err());
    }
}
