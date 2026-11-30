//! Deterministic auto-battle.
//!
//! Front/back rows, AP actions driven by tactic rules (condition -> action -> target), PP reactions,
//! and six tags. Same input, same result, on every platform: integer maths only, percentages in basis
//! points, no floats, fixed iteration order. The log is a cause chain: every reaction points at the
//! entry that triggered it, and damage lines carry the formula that produced the number.

use crate::data::defs::Deploy;
use crate::data::hooks;
use crate::data::sentence::{
    Check, Do, Of, Order, Outcome as Then, Per, Rel, Sentence, Stage, Switch, When, Who,
};
use crate::data::{
    balance, content, Cond, Gauge, Row, Stacks, Stat, Tag, TagBonus, TakenMode, Target,
};
use crate::kernel::entity::{EntityId, HIGH};
use crate::mech::attrs::{attrs_of, Probe, Scene};
use crate::t;
use serde::{Deserialize, Serialize};

/// Rounds per wave before a battle times out (`battle_max_rounds` in balance.json).
/// The tag that shadows the shield gauge: one stack while a unit has any shield.
fn shield_tag() -> Option<Tag> {
    static T: std::sync::OnceLock<Option<Tag>> = std::sync::OnceLock::new();
    *T.get_or_init(|| Tag::backed_by(Gauge::Shield))
}

pub fn max_rounds() -> u8 {
    balance().battle_max_rounds
}

/// How deep a chain of passives and tag overflow may go (`battle_chain_depth`).
fn chain_depth() -> u8 {
    balance().battle_chain_depth
}

/// The stat bonus of a scaled skill, x10000: +`battle_stat_step_bp` per point above
/// `battle_stat_pivot`.
fn stat_bp(stat: i32) -> i64 {
    let b = balance();
    10_000 + (stat - b.battle_stat_pivot).max(0) as i64 * b.battle_stat_step_bp
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Ally,
    Enemy,
}

impl Side {
    fn other(self) -> Side {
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
    pub stats: [i32; 9],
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
    /// The name a log line shows.
    fn name(&self) -> String {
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
            SourceKind::Facility => self.label(),
        }
    }
    /// The `source` field of a log entry, spelled as it always was.
    fn label(&self) -> String {
        match self.kind {
            SourceKind::Trait => self.id.clone(),
            SourceKind::Doctrine => format!("doctrine:{}", self.id),
            SourceKind::Facility => format!("fac:{}", self.id),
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

/// Grounding under a defence: the facility that gives it (the source its log lines show) and the
/// wardenship gained per stack of [shock] the attackers have consumed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grounding {
    pub source: String,
    pub per_stack: i32,
}

impl Grounding {
    pub fn of(source: &str, per_stack: i32) -> Option<Grounding> {
        Some(Grounding {
            source: source.into(),
            per_stack,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BattleInput {
    pub kind: BattleKind,
    pub allies: Vec<UnitSpec>,
    pub waves: Vec<Vec<UnitSpec>>,
    /// Extra tags every ally starts with (cycle modifier, facilities, policies).
    pub ally_tags: Vec<(Tag, i32)>,
    /// Extra tags every enemy starts with (watchtowers, street lamps).
    pub enemy_tags: Vec<(Tag, i32)>,
    /// What stands under the fight and turns consumed [shock] into wardenship, if anything.
    pub grounding: Option<Grounding>,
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

// ---------------------------------------------------------------------------
// Building enemy specs
// ---------------------------------------------------------------------------

/// Turn an enemy content id into a unit at `ring`, scaled by `mult_bp` (attention, modifiers).
pub fn enemy_spec(id: &str, ring: i32, mult_bp: i32) -> UnitSpec {
    let c = content();
    let e = &c.enemies[id];
    // An enemy uses its skills in the order listed; one that feeds on a tag waits for a target
    // carrying it.
    let mut orders = Vec::new();
    for s in &e.skills {
        let consume_tag = c.skills[s].rule.then.iter().find_map(|o| match o {
            Then::Damage {
                consume: Some(TagBonus { tag, .. }),
                ..
            } => Some(*tag),
            _ => None,
        });
        orders.push(match consume_tag {
            Some(tag) => Order::skill(Cond::EnemyHasTag { tag }, s, Target::WithTag),
            None => Order::skill(Cond::Always, s, Target::Default),
        });
    }
    // Enemies scale with ring through their stats; their attributes stay average.
    let a = attrs_of(
        &Probe::plain(id),
        &Scene {
            ring: Some((ring, mult_bp)),
            ..Scene::bare()
        },
    );
    UnitSpec {
        key: e.id.clone(),
        def_id: e.id.clone(),
        name: e.name.clone(),
        icon: e.icon.clone(),
        row: e.row,
        max_hp: a.hp,
        atk: a.atk,
        def: a.def,
        spd: a.spd,
        ap: a.ap,
        pp: a.pp,
        stats: a.stats,
        skills: e.skills.clone(),
        orders,
        effects: vec![],
        start_tags: e.start_tags.clone(),
        deploy: Deploy::Field,
        entity: None,
        damage: 0,
    }
}

// ---------------------------------------------------------------------------
// Runtime
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Unit {
    /// This unit's number for the length of the battle: its own entity number, or a temporary
    /// one for a unit that is nobody outside it.
    #[allow(dead_code)]
    id: EntityId,
    entity: Option<EntityId>,
    support: bool,
    key: String,
    name: String,
    icon: String,
    side: Side,
    row: Row,
    slot: u8,
    hp: i32,
    max_hp: i32,
    shield: i32,
    atk: i32,
    def: i32,
    spd: i32,
    ap: i32,
    max_ap: i32,
    pp: i32,
    max_pp: i32,
    alive: bool,
    tags: Stacks,
    charge: Stacks,
    stats: [i32; 9],
    skills: Vec<String>,
    /// Tactic rules, as orders.
    orders: Vec<Order>,
    /// Everything this unit carries (traits, gear, doctrines, facility rules), as sentences.
    rules: Vec<(Source, Sentence)>,
    resonance_used: bool,
    dealt: i32,
    taken: i32,
    healed: i32,
    reactions: i32,
    tags_received: Stacks,
    tags_consumed: i32,
}

impl Unit {
    fn from_spec(spec: &UnitSpec, side: Side, slot: u8, id: EntityId) -> Unit {
        Unit {
            id: spec.entity.unwrap_or(id),
            entity: spec.entity,
            support: spec.support(),
            key: spec.key.clone(),
            name: spec.name.clone(),
            icon: spec.icon.clone(),
            side,
            row: spec.row,
            slot,
            hp: (spec.max_hp - spec.damage.max(0)).max(1),
            max_hp: spec.max_hp,
            shield: 0,
            atk: spec.atk,
            def: spec.def,
            spd: spec.spd,
            ap: spec.ap,
            max_ap: spec.ap,
            pp: spec.pp,
            max_pp: spec.pp,
            alive: true,
            tags: Stacks::default(),
            charge: Stacks::default(),
            stats: spec.stats,
            skills: spec.skills.clone(),
            orders: spec.orders.clone(),
            rules: spec.effects.clone(),
            resonance_used: false,
            dealt: 0,
            taken: 0,
            healed: 0,
            reactions: 0,
            tags_received: Stacks::default(),
            tags_consumed: 0,
        }
    }

    fn hp_pct_lt(&self, pct: i32) -> bool {
        (self.hp as i64) * 100 < (pct as i64) * (self.max_hp as i64)
    }

    fn total_tags(&self) -> i32 {
        Tag::stacking().map(|t| self.tags[t.idx()]).sum()
    }

    /// The results of this unit's rules for one moment, in rule order.
    fn outs(&self, when: When) -> impl Iterator<Item = (&Source, &Sentence, &Then)> {
        self.rules
            .iter()
            .filter(move |(_, s)| s.when == when)
            .flat_map(|(src, s)| s.then.iter().map(move |o| (src, s, o)))
    }

    /// Whether this unit holds a rule switch, and from what.
    fn switch(&self, sw: Switch) -> Option<&Source> {
        self.outs(When::Always)
            .find(|(_, _, o)| **o == Then::Rule(sw))
            .map(|(src, _, _)| src)
    }
}

/// What a sentence's conditions are checked against.
#[derive(Copy, Clone)]
struct Ev {
    own: usize,
    target: Option<usize>,
    /// The tag the event is about (the one that landed, was consumed, or ticked).
    tag: Option<Tag>,
    /// The target's tags before this action, for "reached n stacks".
    before: Option<Stacks>,
}

impl Ev {
    fn own(own: usize) -> Ev {
        Ev {
            own,
            target: None,
            tag: None,
            before: None,
        }
    }
    fn on(own: usize, target: usize) -> Ev {
        Ev {
            target: Some(target),
            ..Ev::own(own)
        }
    }
}

enum Choice {
    Skill {
        skill: String,
        target: usize,
        rule: Option<usize>,
    },
    Emergency,
}

struct HitResult {
    dealt: i32,
    consumed: Vec<(Tag, i32)>,
    formula: Option<String>,
    killed: bool,
}

struct Battle<'a> {
    input: &'a BattleInput,
    units: Vec<Unit>,
    log: Vec<LogEntry>,
    next_id: u32,
    wave: u8,
    round: u8,
    applied: Stacks,
    consumed: Stacks,
    warden_gain: i32,
    tag_reactions: Vec<(String, u32)>,
    /// Reactions each unit has made to the current action.
    reacted: Vec<u8>,
}

fn pct(bp: i64) -> String {
    let sign = if bp < 0 { "-" } else { "" };
    let bp = bp.abs();
    if bp % 100 == 0 {
        format!("{sign}{}%", bp / 100)
    } else {
        format!("{sign}{}.{}%", bp / 100, (bp % 100) / 10)
    }
}

pub fn simulate(input: &BattleInput) -> BattleReport {
    if input.record {
        Battle::new(input).run()
    } else {
        // Forecasts run these many times and keep no log, so skip building its text.
        crate::l10n::quiet(|| Battle::new(input).run())
    }
}

impl<'a> Battle<'a> {
    fn new(input: &'a BattleInput) -> Self {
        Battle {
            input,
            units: Vec::new(),
            log: Vec::new(),
            next_id: 1,
            wave: 0,
            round: 0,
            applied: Stacks::default(),
            consumed: Stacks::default(),
            warden_gain: 0,
            tag_reactions: Vec::new(),
            reacted: Vec::new(),
        }
    }

    // ---- logging -----------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        kind: LogKind,
        cause: Option<u32>,
        depth: u8,
        actor: Option<usize>,
        target: Option<usize>,
        source: Option<&str>,
        amount: i32,
        text: String,
        formula: Option<String>,
        tags: Vec<Tag>,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        if self.input.record {
            let actor = actor.map(|i| self.units[i].name.clone());
            let target = target.map(|i| self.units[i].name.clone());
            let snap = self
                .units
                .iter()
                .map(|u| SnapUnit {
                    name: u.name.clone(),
                    icon: u.icon.clone(),
                    side: u.side,
                    front: u.row == Row::Front,
                    hp: u.hp.max(0),
                    max_hp: u.max_hp,
                    shield: u.shield,
                    pp: u.pp,
                    tags: u.tags,
                    alive: u.alive,
                    support: u.support,
                })
                .collect();
            self.log.push(LogEntry {
                id,
                cause,
                depth,
                wave: self.wave,
                round: self.round,
                kind,
                actor,
                target,
                source: source.map(|s| s.to_string()),
                amount,
                text,
                formula,
                tags,
                snap,
            });
        }
        id
    }

    fn rec(&self) -> bool {
        self.input.record
    }

    // ---- setup -------------------------------------------------------------

    fn spawn(&mut self, spec: &UnitSpec, side: Side) {
        let same_row = self
            .units
            .iter()
            .filter(|u| u.side == side && u.row == spec.row && !u.support)
            .count() as u8;
        // Units that are nobody outside the battle get a number from the high band for as long
        // as it lasts.
        let mut u = Unit::from_spec(
            spec,
            side,
            same_row,
            EntityId(HIGH + self.units.len() as u32),
        );
        let idx = self.units.len();
        // Start tags: spec, effects (some only in defence), and battle-wide tags.
        let mut start: Vec<(Tag, i32)> = spec.start_tags.clone();
        u.resonance_used = false;
        self.units.push(u);
        self.reacted.push(0);
        for (_, s) in &self.units[idx].rules {
            if s.when != When::Enter || !self.all_hold(Ev::own(idx), s) {
                continue;
            }
            for o in &s.then {
                if let Then::AddTag {
                    tag,
                    stacks,
                    to: Rel::Own | Rel::Main,
                } = o
                {
                    start.push((*tag, *stacks));
                }
            }
        }
        let extra = match side {
            Side::Ally => &self.input.ally_tags,
            Side::Enemy => &self.input.enemy_tags,
        };
        start.extend(extra.iter().copied());
        for (tag, n) in start {
            self.add_tag(idx, tag, n, None, 0, false);
        }
    }

    fn living(&self, side: Side) -> impl Iterator<Item = usize> + '_ {
        self.units
            .iter()
            .enumerate()
            .filter(move |(_, u)| u.side == side && u.alive && !u.support)
            .map(|(i, _)| i)
    }

    /// Living units plus fixtures: everyone who can react or lend a rule.
    fn present(&self, side: Side) -> impl Iterator<Item = usize> + '_ {
        self.units
            .iter()
            .enumerate()
            .filter(move |(_, u)| u.side == side && u.alive)
            .map(|(i, _)| i)
    }

    fn side_alive(&self, side: Side) -> bool {
        self.units
            .iter()
            .any(|u| u.side == side && u.alive && !u.support)
    }

    // ---- main loop ---------------------------------------------------------

    fn run(mut self) -> BattleReport {
        let input = self.input;
        for spec in &input.allies {
            self.spawn(spec, Side::Ally);
        }
        let total_waves = input.waves.len() as u8;
        let mut outcome = Outcome::Victory;
        let mut waves_cleared = 0u8;
        let mut lost_wave = None;
        let mut rounds = 0u32;

        'waves: for (wi, wave) in input.waves.iter().enumerate() {
            self.wave = wi as u8 + 1;
            self.round = 0;
            // Clear the previous wave's enemies but keep ally state (HP, tags) between waves.
            let keep: Vec<bool> = self.units.iter().map(|u| u.side == Side::Ally).collect();
            let mut k = 0;
            self.units.retain(|_| {
                let r = keep[k];
                k += 1;
                r
            });
            self.reacted = vec![0; self.units.len()];
            for spec in wave {
                self.spawn(spec, Side::Enemy);
            }
            if self.rec() {
                let names: Vec<String> = self
                    .units
                    .iter()
                    .filter(|u| u.side == Side::Enemy)
                    .map(|u| {
                        t!(
                            "battle.wave.enemy",
                            name = u.name,
                            row = t!(if u.row == Row::Front {
                                "battle.row.front"
                            } else {
                                "battle.row.back"
                            })
                        )
                    })
                    .collect();
                let text = t!(
                    "battle.wave.engaged",
                    wave = self.wave,
                    total = total_waves,
                    names = names.join(&t!("battle.sep.list"))
                );
                self.push(
                    LogKind::Wave,
                    None,
                    0,
                    None,
                    None,
                    None,
                    0,
                    text,
                    None,
                    vec![],
                );
            }

            let mut cleared = false;
            for r in 1..=max_rounds() {
                self.round = r;
                rounds += 1;
                for u in self.units.iter_mut().filter(|u| u.alive) {
                    u.ap = u.max_ap;
                    u.pp = u.max_pp;
                    u.resonance_used = false;
                }
                if self.rec() {
                    self.push(
                        LogKind::Round,
                        None,
                        0,
                        None,
                        None,
                        None,
                        0,
                        t!("battle.log.round", round = r),
                        None,
                        vec![],
                    );
                }
                self.dots();
                if !self.side_alive(Side::Enemy) {
                    cleared = true;
                    break;
                }
                if !self.side_alive(Side::Ally) {
                    break;
                }
                for actor in self.turn_order() {
                    let mut safety = 0;
                    while self.units[actor].alive
                        && self.units[actor].ap > 0
                        && safety < balance().battle_max_actions
                    {
                        safety += 1;
                        if !self.side_alive(Side::Enemy) || !self.side_alive(Side::Ally) {
                            break;
                        }
                        match self.choose(actor) {
                            Some(Choice::Skill {
                                skill,
                                target,
                                rule,
                            }) => self.act(actor, &skill, target, rule),
                            Some(Choice::Emergency) => {
                                outcome = Outcome::Emergency;
                                let text = t!(
                                    "battle.log.retreat_emergency",
                                    name = self.units[actor].name
                                );
                                self.push(
                                    LogKind::Retreat,
                                    None,
                                    0,
                                    Some(actor),
                                    None,
                                    None,
                                    0,
                                    text,
                                    None,
                                    vec![],
                                );
                                break 'waves;
                            }
                            None => break,
                        }
                    }
                    if !self.side_alive(Side::Enemy) || !self.side_alive(Side::Ally) {
                        break;
                    }
                }
                if !self.side_alive(Side::Enemy) {
                    cleared = true;
                    break;
                }
                if !self.side_alive(Side::Ally) {
                    break;
                }
            }

            if !cleared {
                outcome = Outcome::Wipe;
                lost_wave = Some(self.wave);
                let text = if self.side_alive(Side::Ally) {
                    t!(
                        "battle.log.timeout",
                        wave = self.wave,
                        rounds = max_rounds()
                    )
                } else {
                    t!("battle.log.wipe", wave = self.wave)
                };
                self.push(
                    LogKind::End,
                    None,
                    0,
                    None,
                    None,
                    None,
                    0,
                    text,
                    None,
                    vec![],
                );
                break;
            }
            waves_cleared += 1;

            // Defence breather: the neighbourhood patches up the defenders between waves.
            if input.defense && (wi as u8) + 1 < total_waves {
                let bp = crate::data::balance().defense_wave_heal_bp;
                let allies: Vec<usize> = self.living(Side::Ally).collect();
                for a in allies {
                    let amount = (self.units[a].max_hp as i64 * bp as i64 / 10_000) as i32;
                    let before = self.units[a].hp;
                    self.units[a].hp = (before + amount).min(self.units[a].max_hp);
                    let healed = self.units[a].hp - before;
                    if healed > 0 && self.rec() {
                        let text = t!(
                            "battle.log.breather",
                            name = self.units[a].name,
                            hp = healed
                        );
                        let formula = Some(t!(
                            "battle.formula.max_hp",
                            max = self.units[a].max_hp,
                            pct = pct(bp as i64),
                            n = amount
                        ));
                        self.push(
                            LogKind::Facility,
                            None,
                            0,
                            None,
                            Some(a),
                            Some("breather"),
                            healed,
                            text,
                            formula,
                            vec![],
                        );
                    }
                }
            }

            // Planned retreat is only possible between waves.
            if (wi as u8) + 1 < total_waves {
                let allies: Vec<usize> = self.living(Side::Ally).collect();
                for a in allies {
                    let leaves = self.units[a].orders.iter().any(|g| {
                        g.on && g.act == (Do::Leave { planned: true })
                            && g.conds.iter().all(|c| self.holds(Ev::own(a), c))
                    });
                    {
                        if leaves {
                            outcome = Outcome::Planned;
                            let text = t!(
                                "battle.log.retreat_planned",
                                wave = self.wave,
                                name = self.units[a].name
                            );
                            self.push(
                                LogKind::Retreat,
                                None,
                                0,
                                Some(a),
                                None,
                                None,
                                0,
                                text,
                                None,
                                vec![],
                            );
                            break 'waves;
                        }
                    }
                }
            }
        }

        if outcome == Outcome::Victory {
            let text = t!("battle.log.victory", waves = total_waves);
            self.push(
                LogKind::End,
                None,
                0,
                None,
                None,
                None,
                0,
                text,
                None,
                vec![],
            );
        }

        let units = self
            .units
            .iter()
            .filter(|u| u.side == Side::Ally)
            .map(|u| UnitReport {
                entity: u.entity,
                key: u.key.clone(),
                name: u.name.clone(),
                icon: u.icon.clone(),
                side: u.side,
                alive: u.alive,
                hp: u.hp.max(0),
                max_hp: u.max_hp,
                dealt: u.dealt,
                taken: u.taken,
                healed: u.healed,
                reactions: u.reactions,
                tags_received: u.tags_received,
                tags_consumed: u.tags_consumed,
                end_tags: u.tags,
            })
            .collect();

        BattleReport {
            kind: input.kind,
            outcome,
            waves_cleared,
            total_waves,
            rounds,
            lost_wave,
            yield_bp: outcome.yield_bp(),
            applied: self.applied,
            consumed: self.consumed,
            warden_gain: self.warden_gain,
            reactions: self.tag_reactions,
            units,
            log: self.log,
        }
    }

    fn turn_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.units.len())
            .filter(|i| self.units[*i].alive && !self.units[*i].support)
            .collect();
        order.sort_by(|&a, &b| {
            let ua = &self.units[a];
            let ub = &self.units[b];
            ub.spd
                .cmp(&ua.spd)
                .then_with(|| (ua.side != Side::Ally).cmp(&(ub.side != Side::Ally)))
                .then_with(|| (ua.row != Row::Front).cmp(&(ub.row != Row::Front)))
                .then_with(|| ua.slot.cmp(&ub.slot))
                .then_with(|| a.cmp(&b))
        });
        order
    }

    // ---- choosing an action ------------------------------------------------

    fn cond_ok(&self, a: usize, cond: &Cond) -> bool {
        let me = &self.units[a];
        let own = me.side;
        let opp = own.other();
        match cond {
            Cond::Always => true,
            Cond::SelfHpBelow { pct } => me.hp_pct_lt(*pct),
            Cond::SelfHpAbove { pct } => !me.hp_pct_lt(*pct),
            Cond::AllyHpBelow { pct } => self.living(own).any(|i| self.units[i].hp_pct_lt(*pct)),
            Cond::EnemyHasTag { tag } => {
                self.living(opp).any(|i| self.units[i].tags[tag.idx()] > 0)
            }
            Cond::SelfHasTag { tag } => me.tags[tag.idx()] > 0,
            Cond::EnemyTagAtLeast { tag, n } => self
                .living(opp)
                .any(|i| self.units[i].tags[tag.idx()] >= *n),
            Cond::AnyTagAtLeast { n } => self
                .living(opp)
                .any(|i| Tag::stacking().any(|t| self.units[i].tags[t.idx()] >= *n)),
            Cond::EnemyCountAtLeast { n } => self.living(opp).count() as i32 >= *n,
            Cond::WaveAtLeast { n } => self.wave as i32 >= *n,
            Cond::RoundAtLeast { n } => self.round as i32 >= *n,
        }
    }

    /// The tag an order is about: the one its conditions name, else the one its skill feeds on.
    fn rule_tag(o: &Order, skill: &Sentence) -> Option<Tag> {
        o.conds
            .iter()
            .find_map(|c| match c {
                Check::Rule(Cond::EnemyHasTag { tag } | Cond::EnemyTagAtLeast { tag, .. }) => {
                    Some(*tag)
                }
                _ => None,
            })
            .or_else(|| {
                skill.then.iter().find_map(|e| match e {
                    Then::Damage {
                        consume: Some(b), ..
                    }
                    | Then::Damage { bonus: Some(b), .. } => Some(b.tag),
                    _ => None,
                })
            })
    }

    fn choose(&self, a: usize) -> Option<Choice> {
        let c = content();
        let me = &self.units[a];
        let ok = |o: &Order| o.conds.iter().all(|c| self.holds(Ev::own(a), c));
        for (ri, g) in me.orders.iter().enumerate() {
            if !g.on {
                continue;
            }
            match &g.act {
                Do::Leave { planned: true } => continue,
                Do::Leave { planned: false } => {
                    if me.side == Side::Ally && ok(g) {
                        return Some(Choice::Emergency);
                    }
                }
                Do::Skill(skill) => {
                    let Some(sk) = c.skills.get(skill) else {
                        continue;
                    };
                    let sen = &sk.rule;
                    if sen.when != When::Ordered
                        || !me.skills.contains(skill)
                        || me.ap < sen.cost.ap
                    {
                        continue;
                    }
                    if !ok(g) {
                        continue;
                    }
                    let tag = Self::rule_tag(g, sen);
                    if let Some(t) = self.select_target(
                        a,
                        sen.who == (Who::Ordered { ally: true }),
                        sk.range == crate::data::Range::Melee,
                        g.target,
                        tag,
                    ) {
                        return Some(Choice::Skill {
                            skill: skill.clone(),
                            target: t,
                            rule: Some(ri),
                        });
                    }
                }
            }
        }
        None
    }

    fn select_target(
        &self,
        a: usize,
        ally: bool,
        melee: bool,
        sel: Target,
        tag: Option<Tag>,
    ) -> Option<usize> {
        let me = &self.units[a];
        let side = if ally { me.side } else { me.side.other() };
        let mut cands: Vec<usize> = self.living(side).collect();
        if cands.is_empty() {
            return None;
        }
        if ally {
            return match sel {
                Target::SelfUnit => Some(a),
                _ => {
                    cands.sort_by(|&x, &y| {
                        let ux = &self.units[x];
                        let uy = &self.units[y];
                        // Lowest HP ratio first: compare hp_x / max_x with hp_y / max_y without division.
                        ((ux.hp as i64) * (uy.max_hp as i64))
                            .cmp(&((uy.hp as i64) * (ux.max_hp as i64)))
                            .then_with(|| self.default_cmp(x, y))
                    });
                    cands.first().copied()
                }
            };
        }
        if sel == Target::SelfUnit {
            return None;
        }
        if melee {
            let front: Vec<usize> = cands
                .iter()
                .copied()
                .filter(|i| self.units[*i].row == Row::Front)
                .collect();
            if !front.is_empty() {
                cands = front;
            }
        }
        match sel {
            Target::Default | Target::LowestAlly | Target::SelfUnit => {
                cands.sort_by(|&x, &y| self.default_cmp(x, y));
            }
            Target::FrontLowest => cands.sort_by(|&x, &y| {
                let (ux, uy) = (&self.units[x], &self.units[y]);
                (ux.row != Row::Front)
                    .cmp(&(uy.row != Row::Front))
                    .then(ux.hp.cmp(&uy.hp))
                    .then_with(|| self.default_cmp(x, y))
            }),
            Target::BackFirst => cands.sort_by(|&x, &y| {
                let (ux, uy) = (&self.units[x], &self.units[y]);
                (ux.row != Row::Back)
                    .cmp(&(uy.row != Row::Back))
                    .then(ux.hp.cmp(&uy.hp))
                    .then_with(|| self.default_cmp(x, y))
            }),
            Target::HighestAtk => cands.sort_by(|&x, &y| {
                self.units[y]
                    .atk
                    .cmp(&self.units[x].atk)
                    .then_with(|| self.default_cmp(x, y))
            }),
            Target::WithTag => {
                cands.retain(|i| match tag {
                    Some(t) => self.units[*i].tags[t.idx()] > 0,
                    None => self.units[*i].total_tags() > 0,
                });
                cands.sort_by(|&x, &y| {
                    self.units[x]
                        .hp
                        .cmp(&self.units[y].hp)
                        .then_with(|| self.default_cmp(x, y))
                });
            }
            Target::MostTags => cands.sort_by(|&x, &y| {
                self.units[y]
                    .total_tags()
                    .cmp(&self.units[x].total_tags())
                    .then_with(|| self.default_cmp(x, y))
            }),
        }
        cands.first().copied()
    }

    fn default_cmp(&self, x: usize, y: usize) -> std::cmp::Ordering {
        let (ux, uy) = (&self.units[x], &self.units[y]);
        (ux.row != Row::Front)
            .cmp(&(uy.row != Row::Front))
            .then(ux.slot.cmp(&uy.slot))
            .then(x.cmp(&y))
    }

    fn fill(
        &mut self,
        id: u32,
        text: String,
        formula: Option<String>,
        tags: Vec<Tag>,
        amount: i32,
        rule: Option<String>,
    ) {
        if let Some(e) = self.log.iter_mut().rev().find(|e| e.id == id) {
            e.text = match rule {
                Some(r) => t!("battle.rule_note", text = text, rule = r),
                None => text,
            };
            e.formula = formula;
            e.tags = tags;
            e.amount = amount;
        }
    }
}

#[path = "effects.rs"]
mod effects;

#[cfg(test)]
mod tests {
    use super::*;

    fn ally(class: &str, key: &str) -> UnitSpec {
        let c = content();
        let cl = &c.classes[class];
        UnitSpec {
            key: key.into(),
            def_id: class.into(),
            name: cl.name.clone(),
            icon: cl.icon.clone(),
            row: cl.row,
            max_hp: cl.base.hp,
            atk: cl.base.atk,
            def: cl.base.def,
            spd: cl.base.spd,
            ap: cl.base.ap,
            pp: cl.base.pp,
            stats: [55; 9],
            skills: cl.skills.clone(),
            orders: crate::data::sentence::orders_of(&cl.gambits),
            effects: vec![],
            start_tags: vec![],
            deploy: Deploy::Field,
            entity: None,
            damage: 0,
        }
    }

    fn squad() -> Vec<UnitSpec> {
        vec![
            ally("vanguard", "op:1"),
            ally("marksman", "op:2"),
            ally("technician", "op:3"),
        ]
    }

    fn input(allies: Vec<UnitSpec>, waves: Vec<Vec<UnitSpec>>, record: bool) -> BattleInput {
        BattleInput {
            kind: BattleKind::Route,
            allies,
            waves,
            ally_tags: vec![],
            enemy_tags: vec![],
            grounding: None,
            defense: false,
            record,
        }
    }

    #[test]
    fn same_input_same_report() {
        let waves = vec![vec![
            enemy_spec("grey_hound", 2, 10_000),
            enemy_spec("lamp_ghoul", 2, 10_000),
        ]];
        let a = simulate(&input(squad(), waves.clone(), true));
        let b = simulate(&input(squad(), waves, true));
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
    }

    #[test]
    fn starting_squad_beats_ring_one() {
        let waves = vec![vec![
            enemy_spec("grey_hound", 1, 10_000),
            enemy_spec("lamp_ghoul", 1, 10_000),
        ]];
        let r = simulate(&input(squad(), waves, true));
        assert_eq!(
            r.outcome,
            Outcome::Victory,
            "{:#?}",
            r.log.iter().map(|e| &e.text).collect::<Vec<_>>()
        );
    }

    #[test]
    fn deep_ring_beats_starting_squad() {
        let waves = vec![
            vec![
                enemy_spec("gate_guard", 7, 10_000),
                enemy_spec("rift_observer", 7, 10_000),
            ],
            vec![
                enemy_spec("gate_guard", 7, 10_000),
                enemy_spec("clock_crow", 7, 10_000),
            ],
        ];
        let r = simulate(&input(squad(), waves, false));
        assert_ne!(r.outcome, Outcome::Victory);
        assert_eq!(r.lost_wave, Some(1));
    }

    #[test]
    fn reactions_point_at_their_cause() {
        let waves = vec![vec![
            enemy_spec("rust_drone", 2, 10_000),
            enemy_spec("signal_ghost", 2, 10_000),
        ]];
        let r = simulate(&input(squad(), waves, true));
        let ids: Vec<u32> = r.log.iter().map(|e| e.id).collect();
        for e in r.log.iter().filter(|e| e.kind == LogKind::Reaction) {
            let cause = e.cause.expect("reaction without cause");
            assert!(ids.contains(&cause));
            assert!(cause < e.id, "cause must come first");
        }
        assert!(
            r.log.iter().any(|e| e.kind == LogKind::Reaction),
            "expected at least one PP reaction"
        );
    }

    #[test]
    fn grounding_turns_consumed_shock_into_wardenship() {
        let mut inp = input(
            squad(),
            vec![vec![
                enemy_spec("signal_ghost", 2, 10_000),
                enemy_spec("lamp_ghoul", 2, 10_000),
            ]],
            true,
        );
        inp.grounding = Grounding::of("grounding_grid", 1);
        inp.defense = true;
        let r = simulate(&inp);
        assert_eq!(r.warden_gain, r.consumed[hooks::shock().idx()]);
        assert!(
            r.consumed[hooks::shock().idx()] > 0,
            "technician should consume shock"
        );
    }

    #[test]
    fn conductor_stores_shock_and_passes_it_on() {
        let mut v = ally("vanguard", "op:9");
        v.effects.push((
            "conductor".into(),
            Sentence::rule(Switch::Absorb(hooks::shock())),
        ));
        let mut inp = input(
            vec![v],
            vec![vec![enemy_spec("lamp_ghoul", 1, 10_000)]],
            true,
        );
        inp.ally_tags = vec![(hooks::shock(), 1)];
        let r = simulate(&inp);
        assert!(
            r.log
                .iter()
                .any(|e| e.source.as_deref() == Some("conductor")),
            "conductor should fire"
        );
    }

    #[test]
    fn damage_formula_matches_amount() {
        let waves = vec![vec![enemy_spec("grey_hound", 1, 10_000)]];
        let r = simulate(&input(vec![ally("striker", "op:4")], waves, true));
        for e in r
            .log
            .iter()
            .filter(|e| e.kind == LogKind::Action && e.amount > 0)
        {
            let f = e.formula.as_ref().expect("damage line needs a formula");
            assert!(
                f.ends_with(&e.amount.to_string()),
                "formula `{f}` does not end in {}",
                e.amount
            );
        }
    }
}
