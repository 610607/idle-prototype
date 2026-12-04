//! Deterministic auto-battle.
//!
//! Front/back rows, AP actions driven by tactic rules (condition -> action -> target), PP reactions,
//! and six tags. Same input, same result, on every platform: integer maths only, percentages in basis
//! points, no floats, fixed iteration order. The log is a cause chain: every reaction points at the
//! entry that triggered it, and damage lines carry the formula that produced the number.

use crate::data::defs::Deploy;
use crate::data::event::{Event, EventKind};
use crate::data::grammar::Hears;
use crate::data::sentence::{
    Check, Do, Modifier, Of, Order, Outcome as Then, Per, Rel, Sentence, Stage, Switch, When, Who,
};
use crate::data::{
    balance, content, Cond, Gauge, ReactionDef, Row, RowId, Stacks, Stat, Tag, TagBonus, TakenMode,
    Target,
};
use crate::kernel::entity::{EntityId, HIGH};
use crate::mech::attrs::{attrs_of, skills_of, Probe, Scene};
use crate::rules::bus::Subs;
use crate::t;
use listen::{Ear, Ev};
use verbs::{Cx, Mode};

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

use crate::mech::report::{
    BattleInput, BattleReport, LogEntry, LogKind, Outcome, Side, SnapUnit, Source, UnitReport,
    UnitSpec,
};

// ---------------------------------------------------------------------------
// Building enemy specs
// ---------------------------------------------------------------------------

/// A class as a plain unit with no person behind it, for examples and tests: the class's base
/// numbers, average attributes, its skills and default orders, no effects.
pub fn class_unit(class: &str, key: &str) -> UnitSpec {
    let cl = &content().classes[class];
    UnitSpec {
        key: key.into(),
        def_id: class.into(),
        name: cl.name.clone(),
        icon: cl.icon.clone(),
        row: cl.row,
        column: None,
        max_hp: cl.base.hp,
        atk: cl.base.atk,
        def: cl.base.def,
        spd: cl.base.spd,
        ap: cl.base.ap,
        pp: cl.base.pp,
        stats: Stat::flat(55),
        skills: skills_of(&Probe::plain(class)),
        orders: crate::data::sentence::orders_of(&cl.gambits),
        effects: vec![],
        start_tags: vec![],
        deploy: Deploy::Field,
        entity: None,
        damage: 0,
        fitted: vec![],
    }
}

/// Turn an enemy content id into a unit at `ring`, scaled by `mult_bp` (attention, modifiers).
pub fn enemy_spec(id: &str, ring: i32, mult_bp: i32) -> UnitSpec {
    let c = content();
    let e = &c.enemies[id];
    // An enemy uses its skills in the order listed; one that feeds on a tag waits for a target
    // carrying it.
    let skills = skills_of(&Probe::plain(id));
    let mut orders = Vec::new();
    for s in &skills {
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
        column: None,
        max_hp: a.hp,
        atk: a.atk,
        def: a.def,
        spd: a.spd,
        ap: a.ap,
        pp: a.pp,
        stats: a.stats,
        skills,
        orders,
        // 族的行为规则和自己独有的规则（回合开始、护盾破裂时对自己做）。
        effects: e
            .rules()
            .map(|(kin, s)| {
                let src = match (kin, &e.kin) {
                    (true, Some(k)) => Source::kin(k),
                    _ => Source::enemy(&e.id),
                };
                (src, s.clone())
            })
            .collect(),
        start_tags: e.start_tags.clone(),
        deploy: Deploy::Field,
        entity: None,
        damage: 0,
        fitted: vec![],
    }
}

/// A fighter that comes into the fight behind a shield (what entering does for it, read without
/// fighting; 路过给敌人的标签挑人用，`routes::gift_target`): it starts with stacks of the tag a shield
/// gauge stands for, or one of its own sentences (its kin's, its own rule) puts a shield on itself
/// when it enters or at the start of a round. Read off the sentences, no enemy named.
pub fn comes_shielded(u: &UnitSpec) -> bool {
    use crate::data::condition::Qty;
    use crate::data::sentence::{Outcome, Rel, When, Who};
    let tag = crate::data::Tag::backed_by(crate::data::Gauge::Shield);
    if tag.is_some_and(|t| u.start_tags.iter().any(|(x, n)| *x == t && *n > 0)) {
        return true;
    }
    u.effects.iter().any(|(_, s)| {
        matches!(s.when, When::Enter | When::RoundStart | When::Always)
            && s.who == Who::Own
            && s.then.iter().any(|o| match o {
                Outcome::Add {
                    q: Qty::Shield,
                    n,
                    bp,
                    to,
                    ..
                } => (*n > 0 || *bp > 0) && matches!(to, Rel::Main | Rel::Own),
                Outcome::Set {
                    q: Qty::Shield,
                    bp,
                    n,
                    ..
                } => *n > 0 || *bp > 0,
                _ => false,
            })
    })
}

// ---------------------------------------------------------------------------
// Runtime
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Unit<'a> {
    /// This unit's number for the length of the battle: its own entity number, or a temporary
    /// one for a unit that is nobody outside it.
    #[allow(dead_code)]
    id: EntityId,
    entity: Option<EntityId>,
    support: bool,
    key: String,
    /// Definition id (`UnitSpec::def_id`): what a log line mentions it as.
    def_id: String,
    name: String,
    icon: String,
    side: Side,
    /// What it rides in a slot of (`UnitSpec::fitted`): no turn of its own, nobody's target;
    /// out of the fight once its host is.
    host: Option<usize>,
    /// Its definition's category tags (conditions read them: `cat`).
    cats: &'static [String],
    row: Row,
    /// The column it stands in (`UnitSpec::column`, else its order of entry in its row).
    column: u16,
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
    /// The last round each reaction card on this unit stays (`TagFamily::Reaction`).
    card_until: Stacks,
    /// Actions this unit will skip (打断, `interrupt`).
    skip: i32,
    charge: Stacks,
    stats: Vec<i32>,
    skills: Vec<String>,
    /// Tactic rules, as orders.
    orders: Vec<Order>,
    /// Everything this unit carries (traits, gear, doctrines, facility rules), as sentences:
    /// borrowed from the battle's input, so a verb can run while the battle changes.
    rules: &'a [(Source, Sentence)],
    /// Which of `rules` hear which event (and which are standing), in rule order.
    subs: Subs<EventKind>,
    /// Which of `skills` (by position) react to which event, in skill order.
    reacts: Subs<EventKind>,
    resonance_used: bool,
    dealt: i32,
    taken: i32,
    healed: i32,
    reactions: i32,
    tags_received: Stacks,
    tags_consumed: i32,
}

impl<'a> Unit<'a> {
    /// Its name as a mention for a log line (docs/ref-contract.md): an operative by its number, a
    /// building by its facility, an enemy by its kind; militia and guards stay plain names.
    fn said(&self) -> String {
        use crate::data::refs::RefKind;
        if !crate::l10n::refs_on() {
            return self.name.clone();
        }
        let c = content();
        if let Some(e) = self.entity {
            RefKind::Op.mark(e.0, &self.name)
        } else if c.facility(&self.def_id).is_some() {
            RefKind::Facility.mark(&self.def_id, &self.name)
        } else if c.enemies.contains_key(&self.def_id) {
            RefKind::Enemy.mark(&self.def_id, &self.name)
        } else {
            self.name.clone()
        }
    }

    fn from_spec(spec: &'a UnitSpec, side: Side, entry: u16, id: EntityId) -> Unit<'a> {
        let c = content();
        Unit {
            id: spec.entity.unwrap_or(id),
            entity: spec.entity,
            support: spec.support(),
            key: spec.key.clone(),
            def_id: spec.def_id.clone(),
            name: spec.name.clone(),
            icon: spec.icon.clone(),
            side,
            host: None,
            cats: c.def(&spec.def_id).map_or(&[], |d| d.tags.as_slice()),
            row: spec.row,
            column: spec.column.unwrap_or(entry),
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
            card_until: Stacks::default(),
            skip: 0,
            charge: Stacks::default(),
            stats: spec.stats.clone(),
            skills: spec.skills.clone(),
            orders: spec.orders.clone(),
            rules: &spec.effects,
            subs: Subs::build(spec.effects.iter().map(|(_, s)| s.when.hears())),
            reacts: Subs::build(spec.skills.iter().map(|sid| {
                c.skills
                    .get(sid)
                    .map_or(Hears::Nothing, |sk| sk.rule.when.hears())
            })),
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

    /// Whether this unit holds a rule switch (a standing sentence), and from what.
    fn switch(&self, sw: Switch) -> Option<&'a Source> {
        self.subs.standing().iter().find_map(|&i| {
            let (src, s) = &self.rules[i as usize];
            s.then.contains(&Then::Switch(sw)).then_some(src)
        })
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
    units: Vec<Unit<'a>>,
    /// Which of the occasion's sentences (`BattleInput::scene`) hear which event.
    scene: Subs<EventKind>,
    log: Vec<LogEntry>,
    next_id: u32,
    wave: u8,
    round: u8,
    applied: Stacks,
    consumed: Stacks,
    warden_gain: i32,
    tag_reactions: Vec<(String, u32)>,
    /// Rows of the reaction table gone off, for their costs: (who, row, false) for the one who set
    /// it off this round, (who, row, true) for the one it happened to this wave.
    row_uses: Vec<(usize, RowId, bool)>,
    /// Reactions each unit has made to the current action.
    reacted: Vec<u8>,
    /// Damage the foes' shields took for them, and what got through to their HP (诊断：护盾
    /// 没人处理).
    absorbed: i32,
    foe_hurt: i32,
    /// Rounds that ended with a foe still behind a shield.
    shield_rounds: u32,
    /// 战报诊断: rows of the reaction table the foes set off on the allies, by id.
    foe_rows: Vec<(String, u32)>,
    /// 战报诊断: how many times the allies put each tag on a foe, and whether a row the allies
    /// set off read it (`Battle::tag_reactions`).
    put_on_foes: Vec<(Tag, u32, bool)>,
    /// A `transfer` that drops what does not fit is putting its stacks down: what overflows
    /// there raises no `TagOverflow`.
    no_spill: bool,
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
        // A kept log names things as mentions (docs/ref-contract.md); clients get them as segments
        // and the text tools read `l10n::plain` of it.
        crate::l10n::with_refs(|| Battle::new(input).run())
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
            scene: Subs::build(input.scene.iter().map(|(_, s)| s.when.hears())),
            log: Vec::new(),
            next_id: 1,
            wave: 0,
            round: 0,
            applied: Stacks::default(),
            consumed: Stacks::default(),
            warden_gain: 0,
            tag_reactions: Vec::new(),
            row_uses: Vec::new(),
            reacted: Vec::new(),
            absorbed: 0,
            foe_hurt: 0,
            shield_rounds: 0,
            foe_rows: Vec::new(),
            put_on_foes: Vec::new(),
            no_spill: false,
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
            let actor_entity = actor.and_then(|i| self.units[i].entity);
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
                    tags: u.tags.clone(),
                    alive: u.alive,
                    support: u.support,
                    host: u.host.map(|h| self.units[h].name.clone()),
                })
                .collect();
            self.log.push(LogEntry {
                actor_entity,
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

    /// A unit enters, and then what it carries in its slots (`UnitSpec::fitted`), slot by slot,
    /// each with what it carries in turn.
    fn spawn(&mut self, spec: &'a UnitSpec, side: Side) {
        let idx = self.spawn_one(spec, side, None);
        self.spawn_fitted(spec, side, idx);
    }

    fn spawn_fitted(&mut self, spec: &'a UnitSpec, side: Side, host: usize) {
        for f in &spec.fitted {
            let idx = self.spawn_one(f, side, Some(host));
            self.spawn_fitted(f, side, idx);
        }
    }

    fn spawn_one(&mut self, spec: &'a UnitSpec, side: Side, host: Option<usize>) -> usize {
        // Order of entry among the side's units in that row: the column of a unit without one
        // (what rides in a slot stands nowhere).
        let same_row = self
            .units
            .iter()
            .filter(|u| u.side == side && u.row == spec.row && !u.support && u.host.is_none())
            .count() as u16;
        // Units that are nobody outside the battle get a number from the high band for as long
        // as it lasts.
        let mut u = Unit::from_spec(
            spec,
            side,
            same_row,
            EntityId(HIGH + self.units.len() as u32),
        );
        let idx = self.units.len();
        u.resonance_used = false;
        u.host = host;
        self.units.push(u);
        self.reacted.push(0);
        // Start tags: the spec's, then what the unit's own sentences put on as it enters (some
        // only in defence), the cycle's battle-wide tags, and what the occasion puts on everyone
        // of its side (`scene`). Who hears is settled before any of it lands.
        let enter = Ev::of(Event::new(EventKind::Enter).on(idx));
        let own: Vec<&'a Sentence> = self.heard(Ear::On, &enter).map(|(_, _, s)| s).collect();
        let site: Vec<(&'a Source, &'a Sentence)> = self.heard_scene(side, idx, &enter).collect();
        for &(tag, n) in &spec.start_tags {
            self.add_tag(idx, tag, n, None, 0, false);
        }
        for s in own {
            let mut cx = Cx::new(Mode::Enter, idx, idx);
            self.perform(&mut cx, &s.then);
        }
        let extra = match side {
            Side::Ally => &self.input.ally_tags,
            Side::Enemy => &self.input.enemy_tags,
        };
        for &(tag, n) in extra {
            self.add_tag(idx, tag, n, None, 0, false);
        }
        for (src, s) in site {
            let before = self.units[idx].tags.clone();
            let mut cx = Cx::new(Mode::Enter, idx, idx).from(src);
            self.perform(&mut cx, &s.then);
            // A building entering a defence (反应表的守城行): the report says who gave what.
            if self.rec() && src.kind == crate::mech::report::SourceKind::Building {
                for o in &s.then {
                    let Then::Add { tag: Some(tag), .. } = o else {
                        continue;
                    };
                    let n = self.units[idx].tags[tag.idx()] - before[tag.idx()];
                    if n <= 0 {
                        continue;
                    }
                    let text = t!(
                        "battle.log.muster",
                        src = src.name(),
                        name = self.units[idx].said(),
                        n = n,
                        tag = tag.said()
                    );
                    self.push(
                        LogKind::Facility,
                        None,
                        0,
                        None,
                        Some(idx),
                        Some(&src.label()),
                        n,
                        text,
                        None,
                        vec![*tag],
                    );
                }
            }
        }
        idx
    }

    /// 守城时入场的建筑，打完一波以后对每个还站着的守军做它们的 `do`（`BattleInput::mend`）。
    fn mend(&mut self) {
        let input = self.input;
        for (src, steps) in &input.mend {
            let allies: Vec<usize> = self.living(Side::Ally).collect();
            for a in allies {
                let mut cx = Cx::new(Mode::Mend, a, a).from(src);
                self.perform(&mut cx, steps);
                let healed = cx.dealt;
                let cleared: Vec<Tag> = cx.consumed.iter().map(|(t, _)| *t).collect();
                if self.rec() && (healed > 0 || !cleared.is_empty()) {
                    let names: Vec<String> = cleared.iter().map(|t| t.said()).collect();
                    let text = match (healed > 0, cleared.is_empty()) {
                        (true, true) => t!(
                            "battle.log.mend_heal",
                            src = src.name(),
                            name = self.units[a].said(),
                            hp = healed
                        ),
                        (false, _) => t!(
                            "battle.log.mend_clear",
                            src = src.name(),
                            name = self.units[a].said(),
                            tags = names.join(&t!("battle.sep.list"))
                        ),
                        (true, false) => t!(
                            "battle.log.mend_both",
                            src = src.name(),
                            name = self.units[a].said(),
                            hp = healed,
                            tags = names.join(&t!("battle.sep.list"))
                        ),
                    };
                    self.push(
                        LogKind::Facility,
                        None,
                        0,
                        None,
                        Some(a),
                        Some(&src.label()),
                        healed,
                        text,
                        None,
                        cleared,
                    );
                }
            }
        }
    }

    /// The units standing on the field for `side`: alive, not a fixture, not riding in a slot.
    fn living(&self, side: Side) -> impl Iterator<Item = usize> + '_ {
        self.units
            .iter()
            .enumerate()
            .filter(move |(_, u)| u.side == side && u.alive && !u.support && u.host.is_none())
            .map(|(i, _)| i)
    }

    /// Living units plus fixtures and what rides in slots of the living: everyone who can react
    /// or lend a rule.
    fn present(&self, side: Side) -> impl Iterator<Item = usize> + '_ {
        (0..self.units.len()).filter(move |&i| self.units[i].side == side && self.active(i))
    }

    /// Alive, and so is every host it rides on (a host that falls takes its slots out).
    fn active(&self, u: usize) -> bool {
        let mut x = u;
        loop {
            if !self.units[x].alive {
                return false;
            }
            match self.units[x].host {
                Some(h) => x = h,
                None => return true,
            }
        }
    }

    /// Whom `to` names, counted from unit `t` (the shared words of `Toward`, as in the gives):
    /// peers on the field (all, the ones touching it, the ones in its column); its host and the
    /// hosts above (`up`); what rides in its slots and in theirs (`down`, by category tag); its
    /// whole side, riders included (`side`, by category tag). Never `t`, never the fallen.
    fn toward(&self, t: usize, to: &crate::data::defs::Toward) -> Vec<usize> {
        use crate::data::defs::{PeerPick, Toward};
        let side = self.units[t].side;
        let has = |u: usize, with: &Option<String>| {
            with.as_ref()
                .is_none_or(|c| self.units[u].cats.iter().any(|x| x == c))
        };
        let at = |u: usize| (self.units[u].row, self.units[u].column);
        let mut out: Vec<usize> = match to {
            Toward::Peers(pick) => self
                .living(side)
                .filter(|x| match pick {
                    PeerPick::All => true,
                    PeerPick::Adjacent => crate::mech::query::touching(at(t), at(*x)),
                    PeerPick::SameColumn => self.units[*x].column == self.units[t].column,
                })
                .collect(),
            Toward::Up(n) => {
                let mut v = Vec::new();
                let (mut x, mut d) = (self.units[t].host, 1u8);
                while let Some(h) = x {
                    if !n.covers(d) {
                        break;
                    }
                    v.push(h);
                    x = self.units[h].host;
                    d = d.saturating_add(1);
                }
                v
            }
            Toward::Down(dn) => {
                let mut v = Vec::new();
                let mut level = vec![t];
                let mut d = 1u8;
                while !level.is_empty() && dn.n.covers(d) {
                    let next: Vec<usize> = level.iter().flat_map(|h| self.riders(*h)).collect();
                    v.extend(next.iter().copied().filter(|x| has(*x, &dn.with)));
                    level = next;
                    d = d.saturating_add(1);
                }
                v
            }
            Toward::Side(kin) => (0..self.units.len())
                .filter(|x| {
                    self.units[*x].side == side && !self.units[*x].support && has(*x, &kin.with)
                })
                .collect(),
            Toward::Space(_) | Toward::Foes(_) => vec![],
        };
        out.retain(|x| *x != t && self.active(*x));
        out
    }

    /// What rides directly in `host`'s slots, slot by slot.
    fn riders(&self, host: usize) -> Vec<usize> {
        (0..self.units.len())
            .filter(|&i| self.units[i].host == Some(host))
            .collect()
    }

    fn side_alive(&self, side: Side) -> bool {
        self.units
            .iter()
            .any(|u| u.side == side && u.alive && !u.support && u.host.is_none())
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
            // Clear the previous wave's enemies but keep ally state (HP, tags) between waves.
            let keep: Vec<bool> = self.units.iter().map(|u| u.side == Side::Ally).collect();
            let mut k = 0;
            self.units.retain(|_| {
                let r = keep[k];
                k += 1;
                r
            });
            // Round numbers restart in each wave; surviving allies keep only the remaining
            // duration of a reaction card. Expire it before any new enemy's entry effects.
            if wi > 0 {
                for u in &mut self.units {
                    for card in Tag::cards() {
                        let until = &mut u.card_until[card.idx()];
                        *until = (*until - i32::from(self.round)).max(0);
                        if *until == 0 {
                            u.tags[card.idx()] = 0;
                        }
                    }
                }
            }
            self.round = 0;
            self.reacted = vec![0; self.units.len()];
            self.row_uses.clear();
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
                    // 反应牌 stay to the end of their round.
                    for card in Tag::cards() {
                        if u.card_until[card.idx()] < r as i32 {
                            u.tags[card.idx()] = 0;
                        }
                    }
                }
                self.row_uses.retain(|x| x.2);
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
                // A unit's own rules first (a core shields itself anew), then the tags that hurt.
                self.round_rules();
                self.dots();
                if !self.side_alive(Side::Enemy) {
                    cleared = true;
                    break;
                }
                if !self.side_alive(Side::Ally) {
                    break;
                }
                for actor in self.turn_order() {
                    // Its turn, then what rides in its slots, slot by slot, on their own points.
                    if self.turn(actor) || self.rider_turns(actor) {
                        outcome = Outcome::Emergency;
                        break 'waves;
                    }
                    if !self.side_alive(Side::Enemy) || !self.side_alive(Side::Ally) {
                        break;
                    }
                }
                if self.living(Side::Enemy).any(|u| self.units[u].shield > 0) {
                    self.shield_rounds += 1;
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
                            name = self.units[a].said(),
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

            // Buildings that entered the defence patch the defenders up too (反应表的守城行).
            if input.defense && (wi as u8) + 1 < total_waves {
                self.mend();
            }

            // Planned retreat is only possible between waves.
            if (wi as u8) + 1 < total_waves {
                let allies: Vec<usize> = self.living(Side::Ally).collect();
                for a in allies {
                    let leaves = self.units[a].orders.iter().any(|g| {
                        g.on && g.act == (Do::Leave { planned: true })
                            && g.conds.iter().all(|c| self.holds(a, &Ev::none(), c))
                    });
                    {
                        if leaves {
                            outcome = Outcome::Planned;
                            let text = t!(
                                "battle.log.retreat_planned",
                                wave = self.wave,
                                name = self.units[a].said()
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
                host: u.host.map(|h| self.units[h].key.clone()),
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
                tags_received: u.tags_received.clone(),
                tags_consumed: u.tags_consumed,
                end_tags: u.tags.clone(),
            })
            .collect();

        let unmet = self
            .put_on_foes
            .iter()
            .filter(|(t, _, met)| !met && self.consumed[t.idx()] == 0)
            .map(|(t, n, _)| (*t, *n))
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
            foe_reactions: self.foe_rows,
            unmet,
            shields: crate::mech::report::ShieldRead {
                absorbed: self.absorbed,
                hurt: self.foe_hurt,
                rounds: self.shield_rounds,
            },
            units,
            log: self.log,
        }
    }

    /// One unit's actions this round, while it stands and has action points; true when it calls
    /// an emergency retreat (the battle ends there).
    fn turn(&mut self, actor: usize) -> bool {
        let mut safety = 0;
        while self.active(actor)
            && self.units[actor].ap > 0
            && safety < balance().battle_max_actions
        {
            safety += 1;
            if !self.side_alive(Side::Enemy) || !self.side_alive(Side::Ally) {
                break;
            }
            // 打断: this action is lost.
            if self.units[actor].skip > 0 {
                self.units[actor].skip -= 1;
                self.units[actor].ap -= 1;
                if self.rec() {
                    let text = t!("battle.log.interrupted", name = self.units[actor].said());
                    self.push(
                        LogKind::Tag,
                        None,
                        0,
                        None,
                        Some(actor),
                        None,
                        0,
                        text,
                        None,
                        vec![],
                    );
                }
                continue;
            }
            match self.choose(actor) {
                Some(Choice::Skill {
                    skill,
                    target,
                    rule,
                }) => self.act(actor, &skill, target, rule),
                Some(Choice::Emergency) => {
                    let text = t!(
                        "battle.log.retreat_emergency",
                        name = self.units[actor].said()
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
                    return true;
                }
                None => break,
            }
        }
        false
    }

    /// What rides in `host`'s slots takes its turn after it, slot by slot (and what rides in
    /// theirs after each), on its own points; true on an emergency retreat.
    fn rider_turns(&mut self, host: usize) -> bool {
        for r in self.riders(host) {
            if !self.active(r) || !self.side_alive(Side::Enemy) || !self.side_alive(Side::Ally) {
                continue;
            }
            if self.rec() && self.units[r].ap > 0 {
                let text = t!(
                    "battle.log.rider_turn",
                    name = self.units[r].said(),
                    host = self.units[host].said()
                );
                self.push(
                    LogKind::Extra,
                    None,
                    0,
                    Some(r),
                    None,
                    None,
                    0,
                    text,
                    None,
                    vec![],
                );
            }
            if self.turn(r) || self.rider_turns(r) {
                return true;
            }
        }
        false
    }

    fn turn_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.units.len())
            .filter(|i| {
                let u = &self.units[*i];
                u.alive && !u.support && u.host.is_none()
            })
            .collect();
        order.sort_by(|&a, &b| {
            let ua = &self.units[a];
            let ub = &self.units[b];
            ub.spd
                .cmp(&ua.spd)
                .then_with(|| (ua.side != Side::Ally).cmp(&(ub.side != Side::Ally)))
                .then_with(|| (ua.row != Row::Front).cmp(&(ub.row != Row::Front)))
                .then_with(|| ua.column.cmp(&ub.column))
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
        let ok = |o: &Order| o.conds.iter().all(|c| self.holds(a, &Ev::none(), c));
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
            .then(ux.column.cmp(&uy.column))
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
#[path = "listen.rs"]
mod listen;
#[path = "verbs.rs"]
mod verbs;

#[cfg(test)]
mod tests {
    use super::*;

    fn squad() -> Vec<UnitSpec> {
        vec![
            class_unit("vanguard", "op:1"),
            class_unit("marksman", "op:2"),
            class_unit("technician", "op:3"),
        ]
    }

    fn input(allies: Vec<UnitSpec>, waves: Vec<Vec<UnitSpec>>, record: bool) -> BattleInput {
        BattleInput {
            kind: crate::mech::report::BattleKind::Route,
            allies,
            waves,
            ally_tags: vec![],
            enemy_tags: vec![],
            scene: vec![],
            mend: vec![],
            defense: false,
            record,
        }
    }

    #[test]
    fn reaction_cards_keep_only_their_remaining_rounds_across_waves() {
        use crate::mech::field::{self, Lineup, Occasion};
        let state =
            crate::mech::scene::build_named("workshop_stock", 1_700_000_000, "test").unwrap();
        let squad = state.cycle.squad_at(0).id;
        let allies: Vec<_> = state
            .cycle
            .member_ops(squad)
            .map(|o| crate::mech::operative::fielded(&state.cycle, o))
            .collect();
        let card = Tag::card_of("short_circuit").unwrap();
        for afterglow in [false, true] {
            let mut first = vec![
                enemy_spec("grey_hound", 1, 6000),
                enemy_spec("signal_ghost", 1, 6000),
            ];
            if afterglow {
                for foe in &mut first {
                    foe.effects
                        .push(("test".into(), Sentence::rule(Switch::Afterglow)));
                }
            }
            let second = vec![enemy_spec("rust_drone", 1, 6000)];
            let mut input = field::stage(
                &state,
                &Occasion::Route {
                    tile: crate::data::board::hq(),
                },
                Lineup::of(&allies),
                vec![Lineup::of(&first), Lineup::of(&second)],
                true,
            );
            let full = simulate(&input);
            let has_card = |entry: &crate::mech::report::LogEntry| {
                entry
                    .snap
                    .iter()
                    .any(|u| u.side == Side::Ally && u.tags[card.idx()] > 0)
            };
            assert!(full.log.iter().filter(|e| e.wave == 1).any(has_card));
            let mut rounds = full
                .log
                .iter()
                .filter(|e| e.wave == 2 && e.kind == LogKind::Round);
            assert_eq!(has_card(rounds.next().unwrap()), afterglow);
            assert!(!has_card(rounds.next().expect("second round")));
            input.record = false;
            let quiet = simulate(&input);
            assert_eq!(
                (quiet.outcome, quiet.rounds, quiet.reactions),
                (full.outcome, full.rounds, full.reactions)
            );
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

    /// 守城时入场的医疗一类：每打完一波（最后一波不算）给还站着的守军回血、清标签，战报写建筑。
    #[test]
    fn a_building_that_entered_mends_the_defenders_between_waves() {
        use crate::data::{content, Occasion, ReactionRow};
        let (row, steps) = content()
            .rows(Occasion::Defend)
            .find_map(|r| match &r.row {
                ReactionRow::Defend(p) if !p.between_waves().is_empty() => {
                    Some((r, p.between_waves()))
                }
                _ => None,
            })
            .expect("a defend row that mends");
        let ReactionRow::Defend(p) = &row.row else {
            unreachable!()
        };
        let fac = content()
            .facilities
            .iter()
            .find(|f| f.tags.contains(&p.tag))
            .unwrap();
        let wave = || vec![enemy_spec("grey_hound", 1, 10_000)];
        let mut inp = input(squad(), vec![wave(), wave()], true);
        inp.defense = true;
        let plain = simulate(&inp);
        inp.mend = vec![(Source::building(&fac.id), steps)];
        let mended = simulate(&inp);
        let label = format!("fac:{}", fac.id);
        let lines: Vec<&LogEntry> = mended
            .log
            .iter()
            .filter(|l| l.source.as_deref() == Some(label.as_str()))
            .collect();
        assert!(!lines.is_empty());
        assert!(lines.iter().all(|l| l.wave == 1));
        let hp = |r: &BattleReport| r.units.iter().map(|u| u.hp).sum::<i32>();
        assert!(hp(&mended) >= hp(&plain));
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
        let shock = Tag::named("shock").unwrap();
        let grid = content().facility("grounding_grid").unwrap();
        inp.scene = grid
            .defence
            .iter()
            .filter(|s| !s.opens())
            .map(|s| (Source::site(&grid.id), s.clone()))
            .collect();
        assert!(!inp.scene.is_empty());
        inp.defense = true;
        let r = simulate(&inp);
        assert_eq!(r.warden_gain, r.consumed[shock.idx()]);
        assert!(
            r.consumed[shock.idx()] > 0,
            "technician should consume shock"
        );
    }

    #[test]
    fn conductor_stores_shock_and_passes_it_on() {
        let shock = Tag::named("shock").unwrap();
        let mut v = class_unit("vanguard", "op:9");
        v.effects.push((
            "conductor".into(),
            Sentence::rule(Switch::Absorb { tag: shock }),
        ));
        let mut inp = input(
            vec![v],
            vec![vec![enemy_spec("lamp_ghoul", 1, 10_000)]],
            true,
        );
        inp.ally_tags = vec![(shock, 1)];
        let r = simulate(&inp);
        assert!(
            r.log
                .iter()
                .any(|e| e.source.as_deref() == Some("conductor")),
            "conductor should fire"
        );
    }

    /// 基本反应不用研究；打出来留下同名的反应牌；研究加的行（打开了的一方）读这张牌接着打出。
    #[test]
    fn reactions_leave_cards_that_research_rows_read() {
        // The vanguard shocks; a foe that starts eroded short-circuits (`backflow` reads it).
        let erosion = Tag::named("erosion").unwrap();
        let row = content().reaction("backflow").unwrap();
        assert!(row.by_research());
        let card = Tag::card_of("short_circuit").unwrap();
        assert_eq!(row.card_reads(), vec![card]);
        let run = |open: bool| {
            let mut allies = squad();
            if open {
                for u in allies.iter_mut() {
                    u.effects.push((
                        "test".into(),
                        Sentence::rule(Switch::OpenRow {
                            row: RowId::named(&row.id).unwrap(),
                        }),
                    ));
                }
            }
            let mut inp = input(
                allies,
                vec![vec![enemy_spec("lamp_ghoul", 3, 10_000)]],
                true,
            );
            inp.enemy_tags = vec![(erosion, 4)];
            simulate(&inp)
        };
        let fired = |r: &BattleReport, id: &str| r.reactions.iter().any(|(x, _)| x == id);
        let closed = run(false);
        assert!(fired(&closed, "short_circuit"), "{:?}", closed.reactions);
        assert!(
            !fired(&closed, &row.id),
            "a research row waits to be opened"
        );
        assert!(closed
            .log
            .iter()
            .any(|e| e.snap.iter().any(|u| u.tags[card.idx()] > 0)));
        let open = run(true);
        assert!(fired(&open, &row.id), "{:?}", open.reactions);
    }

    /// 导电甲打断：固守的敌人挨了震荡，跳过下一次行动。
    #[test]
    fn conductive_armor_interrupts() {
        let fortify = Tag::named("fortify").unwrap();
        // Every hit shocks (the 电击操典 doctrine's sentence).
        let mut v = class_unit("vanguard", "op:1");
        for s in content().def("shock_drill").unwrap().given_passives() {
            v.effects.push(("test".into(), s.clone()));
        }
        let mut inp = input(
            vec![v],
            vec![vec![enemy_spec("lamp_ghoul", 3, 10_000)]],
            true,
        );
        inp.enemy_tags = vec![(fortify, 2)];
        let r = simulate(&inp);
        assert!(
            r.reactions.iter().any(|(x, _)| x == "conductive_armor"),
            "{:?}",
            r.log.iter().map(|e| &e.text).collect::<Vec<_>>()
        );
        let foe = r.log[0].snap.iter().find(|u| u.side == Side::Enemy);
        let name = foe.map(|u| u.name.clone()).unwrap_or_default();
        let skipped = t!("battle.log.interrupted", name = name);
        assert!(r.log.iter().any(|e| crate::l10n::plain(&e.text) == skipped));
    }

    #[test]
    fn damage_formula_matches_amount() {
        let waves = vec![vec![enemy_spec("grey_hound", 1, 10_000)]];
        let r = simulate(&input(vec![class_unit("striker", "op:4")], waves, true));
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

    /// 战斗里有宿主的单位（第 4a 步）：手工搭一个先锋，槽里带一个射手。
    mod riders {
        use super::*;
        use crate::data::defs::{Kin, Toward};

        fn carrying() -> BattleInput {
            let mut host = class_unit("vanguard", "op:1");
            host.fitted = vec![class_unit("marksman", "op:2")];
            input(
                host_wave(host),
                vec![vec![enemy_spec("grey_hound", 1, 10_000)]],
                true,
            )
        }

        fn host_wave(host: UnitSpec) -> Vec<UnitSpec> {
            vec![host, class_unit("medic", "op:3")]
        }

        fn spawned(input: &BattleInput) -> Battle<'_> {
            let mut b = Battle::new(input);
            for a in &input.allies {
                b.spawn(a, Side::Ally);
            }
            for e in &input.waves[0] {
                b.spawn(e, Side::Enemy);
            }
            b
        }

        const HOST: usize = 0;
        const RIDER: usize = 1;

        #[test]
        fn a_rider_has_no_turn_and_is_nobodys_target() {
            let inp = carrying();
            let b = spawned(&inp);
            assert_eq!(b.units[RIDER].host, Some(HOST));
            assert!(!b.turn_order().contains(&RIDER), "no turn of its own");
            assert!(
                !b.living(Side::Ally).any(|u| u == RIDER),
                "not on the field"
            );
            assert!(b.present(Side::Ally).any(|u| u == RIDER), "there to react");
            // “全体队员” leaves it out; the whole side of the living takes it in.
            let living = Toward::Side(Kin {
                with: Some("living".into()),
            });
            assert!(b.toward(2, &living).contains(&RIDER));
            assert!(b
                .toward(
                    HOST,
                    &Toward::Down(crate::data::defs::Down {
                        from: 0,
                        n: crate::data::defs::Reach::Steps(1),
                        slot: None,
                        with: None,
                        fighters: false,
                    })
                )
                .contains(&RIDER));
            assert_eq!(
                b.toward(RIDER, &Toward::Up(crate::data::defs::Reach::Steps(1))),
                vec![HOST]
            );
            // Category tags are read in a fight now.
            assert!(b.units[RIDER].cats.iter().any(|c| c == "living"));
        }

        #[test]
        fn each_spends_its_own_points_the_rider_after_its_host() {
            let inp = carrying();
            let mut b = spawned(&inp);
            for u in &mut b.units {
                u.ap = u.max_ap;
            }
            let rider_ap = b.units[RIDER].ap;
            b.turn(HOST);
            assert_eq!(b.units[HOST].ap, 0, "the host spends its own");
            assert_eq!(b.units[RIDER].ap, rider_ap, "and not the rider's");
            b.rider_turns(HOST);
            assert_eq!(b.units[RIDER].ap, 0, "then the rider spends its own");
            assert!(
                b.log.iter().any(|e| e.kind == LogKind::Extra),
                "the log says who acts"
            );
            // A whole fight: the rider acts, and its report names its host.
            let r = simulate(&inp);
            let rider = r.units.iter().find(|u| u.key == "op:2").unwrap();
            assert_eq!(rider.host.as_deref(), Some("op:1"));
            assert!(rider.dealt > 0, "it fought from its slot");
        }

        #[test]
        fn a_fallen_rider_or_host_stops_it() {
            let inp = carrying();
            let mut b = spawned(&inp);
            b.units[RIDER].alive = false;
            assert!(
                !b.present(Side::Ally).any(|u| u == RIDER),
                "down: it stays but stops"
            );
            b.units[RIDER].alive = true;
            b.units[HOST].alive = false;
            assert!(!b.active(RIDER), "its host down: it stops too");
            assert!(!b.present(Side::Ally).any(|u| u == RIDER));
            b.units[RIDER].ap = 1;
            assert!(!b.turn(RIDER));
            assert_eq!(b.units[RIDER].ap, 1, "no action");
        }
    }
}
