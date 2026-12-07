//! 属性管线：一个实体在某个场合下的数值，只在这里算。
//!
//! `attrs_of(&Probe, &Scene)` is the one place numbers come from. Modifiers are collected in a
//! fixed order, which is part of the spec (every step is integer arithmetic that truncates):
//!
//! 1. the definition's base values (class, enemy, facility);
//! 2. what the entity's own state gives (an operative's nine attributes);
//! 3. its own effects (traits, then grown traits);
//! 4. what sits in its slots (equipment);
//! 5. the scene (ring and danger scaling for enemies, head-count for militia, the HQ guard);
//! 6. the host container (doctrines);
//! 7. the faction (军械, by the definition's category tag).
//!
//! `attrs(state, id, scene)` only builds the `Probe` from the entity table. Callers that measure
//! something that is not in a state (evalkit) build a `Probe` themselves.
//!
//! Battles are still assembled in two moves — units first (stages 1 to 5), then the side-wide
//! bonuses over the whole `BattleInput` ([`hand_down`], `armory::apply`). Those two hand the
//! very same stage 6 and 7 modifiers to units that are already built, through [`put`].

use crate::data::defs::Gift;
use crate::data::defs::{cat, Backing, EntityDef};
use crate::data::sentence::{Modifier, Outcome, Sentence};
use crate::data::{balance, content, ArmoryTarget, Stat, StatRole};
use crate::kernel::entity::{ContainerId, Store};
use crate::mech::armory::{self, Levels};
use crate::mech::battle::report::{BattleInput, Source, UnitSpec};
use crate::mech::carry;
use crate::mech::state::State;
use crate::mech::state::{GameState, Persona};

/// The numbers of one entity in one scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attrs {
    pub hp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
    pub ap: i32,
    pub pp: i32,
    /// One per attribute (`stats.json` order).
    pub stats: Vec<i32>,
}

/// One modifier. The three shapes are the three things today's rules do to a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mod {
    /// Plain addition (may go below 1: only `Floor` lifts it back).
    Add {
        hp: i32,
        atk: i32,
        def: i32,
        spd: i32,
        pp: i32,
    },
    /// HP and attack times a basis-point factor, rounded down.
    Scale { hp_bp: i64, atk_bp: i64 },
    /// HP and attack are at least 1.
    Floor,
}

impl Mod {
    pub fn add_def(def: i32) -> Mod {
        Mod::Add {
            hp: 0,
            atk: 0,
            def,
            spd: 0,
            pp: 0,
        }
    }

    /// The modifier a stat effect stands for (other effects carry no numbers).
    pub fn of_effect(e: &Sentence) -> Option<Mod> {
        e.then.iter().find_map(|o| match o {
            Outcome::Modify(Modifier::Stats {
                hp,
                atk,
                def,
                spd,
                pp,
            }) => Some(Mod::Add {
                hp: *hp,
                atk: *atk,
                def: *def,
                spd: *spd,
                pp: *pp,
            }),
            _ => None,
        })
    }
}

impl Attrs {
    pub fn put(&mut self, m: &Mod) {
        match m {
            Mod::Add {
                hp,
                atk,
                def,
                spd,
                pp,
            } => {
                self.hp += hp;
                self.atk += atk;
                self.def += def;
                self.spd += spd;
                self.pp += pp;
            }
            Mod::Scale { hp_bp, atk_bp } => {
                self.hp = (self.hp as i64 * hp_bp / 10_000) as i32;
                self.atk = (self.atk as i64 * atk_bp / 10_000) as i32;
            }
            Mod::Floor => {
                self.hp = self.hp.max(1);
                self.atk = self.atk.max(1);
            }
        }
    }

    fn all(&mut self, mods: impl IntoIterator<Item = Mod>) {
        for m in mods {
            self.put(&m);
        }
    }
}

/// A self-contained description of an entity: enough to compute its attributes without a state.
#[derive(Clone, Debug)]
pub struct Probe<'a> {
    /// Definition id (class, enemy, defender, facility).
    pub def: &'a str,
    /// Quality tier (an operative's rarity; 0 for everything else).
    pub tier: u8,
    /// The operative block, for entities that have one.
    pub persona: Option<&'a Persona>,
    /// What sits in its slots, each with what sits in its own (`carry::Rig`): from the table for
    /// something in the game, or a what-if.
    pub below: Vec<carry::Rig<'a>>,
}

impl<'a> Probe<'a> {
    /// A bare definition: no persona, nothing fitted.
    pub fn plain(def: &'a str) -> Probe<'a> {
        Probe {
            def,
            tier: 0,
            persona: None,
            below: vec![],
        }
    }

    /// The same entity carrying `item` instead of whatever it has fitted.
    pub fn with_item(mut self, item: Option<&'a str>) -> Probe<'a> {
        self.below = carry::Rig::items(item);
        self
    }

    fn entity(&self) -> &'static EntityDef {
        content()
            .def(self.def)
            .unwrap_or_else(|| panic!("{} has no definition", self.def))
    }
}

/// Where the entity stands when its numbers are asked for.
#[derive(Clone, Debug, Default)]
pub struct Scene<'a> {
    /// An enemy's ring and its strength multiplier (attention, modifiers), in basis points.
    pub ring: Option<(i32, i32)>,
    /// Militia workers behind a militia unit.
    pub militia: i32,
    /// How much stronger those workers stand than their number (守备专精), in basis points.
    pub militia_bp: i32,
    /// What is given from above (stage 6: the faction's doctrines, `mech::carry`). `None`: not
    /// asked for.
    pub given: Option<&'a [&'a Sentence]>,
    /// The faction's 军械 (stage 7). `None`: not asked for.
    pub armory: Option<&'a Levels>,
    /// It stands where it only supports (a building in the defended range): it keeps the numbers
    /// it was built with, nothing from the host container or the faction.
    pub support: bool,
}

impl Scene<'_> {
    /// Nothing around: the entity's own numbers (stages 1 to 4, and what stage 5 gives everywhere).
    pub fn bare() -> Scene<'static> {
        Scene::default()
    }
}

/// Stage 2: an operative's attributes turned into numbers. Which attributes feed HP, defence and
/// speed is `stats.json` (`feeds`); each counts from 50, the sum is divided once.
fn own_state(d: &EntityDef, stats: &[i32]) -> Mod {
    let b = balance();
    let s = |k: Stat| stats[k.idx()];
    let fed = |role: StatRole| {
        Stat::feeding(role)
            .map(|k| s(k) - b.stat_pivot)
            .sum::<i32>()
    };
    let atk = d
        .fighter()
        .atk_stat
        .map(|k| (s(k) - b.stat_pivot) / b.stat_atk_div)
        .unwrap_or_default();
    Mod::Add {
        hp: fed(StatRole::Hp) / b.stat_hp_div,
        atk,
        def: fed(StatRole::Def) / b.stat_def_div,
        spd: fed(StatRole::Spd) / b.stat_spd_div,
        pp: 0,
    }
}

/// Stage 3: traits, then grown traits.
fn own_effects<'a>(traits: impl Iterator<Item = &'a String>) -> Vec<Mod> {
    let c = content();
    traits
        .filter_map(|t| c.traits.get(t))
        .flat_map(|t| t.effects.iter().filter_map(Mod::of_effect))
        .collect()
}

/// Stage 4: what is fitted gives it (`carry::passives_up`: the passives that reach it from below).
fn fitted(below: &[carry::Rig]) -> Vec<Mod> {
    carry::passives_up(below)
        .filter_map(|(_, s)| Mod::of_effect(s))
        .collect()
}

/// Stage 5: what the scene gives this definition.
fn scene_mods(d: &EntityDef, scene: &Scene) -> Vec<Mod> {
    let b = balance();
    let mut out = Vec::new();
    if let Some((ring, mult_bp)) = scene.ring {
        let table = &b.enemy_ring_bp;
        let ring_bp = table
            .get(ring.max(0) as usize)
            .or(table.last())
            .copied()
            .unwrap_or(10_000) as i64;
        out.push(Mod::Scale {
            hp_bp: ring_bp,
            atk_bp: ring_bp,
        });
        out.push(Mod::Scale {
            hp_bp: mult_bp as i64,
            atk_bp: mult_bp as i64,
        });
        out.push(Mod::Floor);
        out.push(Mod::add_def((ring - 1).max(0) / 2));
    }
    let backing = d.fighter.as_ref().and_then(|f| f.backing);
    if backing == Some(Backing::Workers) {
        let m = scene.militia;
        let up = |v: i32| (v as i64 * (10_000 + scene.militia_bp as i64) / 10_000) as i32;
        out.push(Mod::Add {
            hp: up(b.militia_base_hp + b.militia_hp_per * m),
            atk: up(b.militia_atk_base + b.militia_atk_per_2 * m / 2),
            def: m / b.militia_def_div,
            spd: 0,
            pp: 0,
        });
    }
    if backing == Some(Backing::Post) {
        out.push(Mod::Add {
            hp: b.hq_guard_hp,
            atk: b.hq_guard_atk,
            def: 0,
            spd: 0,
            pp: 0,
        });
    }
    out
}

/// Stage 6: the stat part of what is given from above (`carry`: the doctrines the faction holds),
/// in the order given.
pub fn host(given: &[&Sentence]) -> Vec<Mod> {
    given.iter().filter_map(|s| Mod::of_effect(s)).collect()
}

/// Stage 6 for a battle's allies, over a `BattleInput` already built: what each gets from above
/// (`mech::carry`; the doctrines, from the faction down to whoever can take the field), and what
/// the side's sources give each foe is [`hand_to_foes`]. Every
/// ally is asked as if it stood in `home` (the battle's place in the chain: a route fight's
/// squads, a defended tile's garrison slot), so the same holds for units that are nobody outside
/// the battle (militia, the HQ guard). Stat passives go into the numbers ([`put`]); the rest ride
/// along as effects, with where they come from; stacks become start tags.
pub fn hand_down(store: &Store<State>, input: &mut BattleInput, home: ContainerId) {
    for u in input.allies.iter_mut() {
        let got = carry::from_above_at(store, u.entity, &u.def_id, home, !u.support());
        hand(store, u, &got);
    }
}

/// What the side fighting from `home` hands each foe, in every wave (`carry::to_foes`: 溢出).
pub fn hand_to_foes(store: &Store<State>, input: &mut BattleInput, home: ContainerId) {
    let foes = carry::to_foes(store, home);
    if !foes.is_empty() {
        for u in input.waves.iter_mut().flatten() {
            hand(store, u, &foes);
        }
    }
}

/// Give a built unit what `got` holds: stat passives into its numbers, the rest as its effects
/// (with the definition each comes from), stacks as start tags.
fn hand(store: &Store<State>, u: &mut UnitSpec, got: &[carry::Carried<'static>]) {
    for c in got {
        match c.gift {
            Gift::Passive(s) => match Mod::of_effect(s) {
                Some(m) => put(u, [m]),
                None => {
                    let from = store
                        .get(c.from)
                        .map(|e| e.def.as_str())
                        .unwrap_or_default();
                    u.effects.push((Source::given_by(from), s.clone()));
                }
            },
            Gift::Stacks(t, n) => u.start_tags.push((*t, *n)),
            Gift::Cat(_) => {}
        }
    }
}

/// Stage 7: 军械. Operatives take the squad tracks; every other definition takes the militia tracks.
pub fn faction(levels: &Levels, def: &str) -> Vec<Mod> {
    let squad = content()
        .def(def)
        .is_some_and(|d| d.has_tag(cat::OPERATIVE));
    let target = if squad {
        ArmoryTarget::Squad
    } else {
        ArmoryTarget::Militia
    };
    let (hp_bp, atk_bp) = armory::total_bp(levels, target);
    vec![Mod::Scale { hp_bp, atk_bp }, Mod::Floor]
}

/// The attributes of what `probe` describes, standing in `scene`.
pub fn attrs_of(probe: &Probe, scene: &Scene) -> Attrs {
    let d = probe.entity();
    let f = d.fighter();
    let support = scene.support;
    // 1. Definition.
    let mut a = Attrs {
        hp: f.base.hp,
        atk: f.base.atk,
        def: f.base.def,
        spd: f.base.spd,
        ap: f.base.ap,
        pp: f.base.pp,
        stats: match probe.persona {
            Some(p) => p.stats.clone(),
            None if support => Stat::flat(balance().support_stat),
            None => Stat::flat(balance().plain_stat),
        },
    };
    // A character with no persona but its own attributes or traits written in its definition
    // (#378) goes through stages 2 and 3 with those; one with neither stays as plain as before.
    let own = d.character.as_ref().filter(|c| !c.is_plain());
    if let Some(p) = probe.persona {
        // 2. Own state.
        a.put(&own_state(d, &p.stats));
        // 3. Own effects.
        a.all(own_effects(p.traits.iter().chain(p.exp_traits.iter())));
    } else if let Some(ch) = own {
        for (k, n) in &ch.stats {
            a.stats[k.idx()] = *n;
        }
        a.put(&own_state(d, &a.stats.clone()));
        a.all(own_effects(ch.traits.iter()));
    }
    // 4. Fitted items.
    a.all(fitted(&probe.below));
    if probe.persona.is_some() || own.is_some() {
        a.put(&Mod::Floor);
    }
    // 5. Scene.
    a.all(scene_mods(d, scene));
    // A facility standing with the defenders stays as built.
    if !support {
        // 6. Host container.
        if let Some(given) = scene.given {
            a.all(host(given));
        }
        // 7. Faction.
        if let Some(levels) = scene.armory {
            a.all(faction(levels, probe.def));
        }
    }
    a
}

/// The skills what `probe` describes can use: those in its own skill slots, then those in the skill
/// slots of each thing fitted to it, level by level (`carry::levels`; what can fight uses its
/// skills itself, from its slot, and what sits on it is its own). A skill given twice counts once,
/// where it first comes.
pub fn skills_of(probe: &Probe) -> Vec<String> {
    sourced_skills(probe).into_iter().map(|(s, _)| s).collect()
}

/// [`skills_of`], each skill with where it first comes from: `None` for its own skill slots, else
/// the definition of the fitted thing that gives it.
pub fn sourced_skills<'a>(probe: &Probe<'a>) -> Vec<(String, Option<&'a str>)> {
    let c = content();
    let mut out: Vec<(String, Option<&'a str>)> = Vec::new();
    let own = probe.entity().skills().map(|s| (s, None));
    // What can fight uses its skills itself, from its slot (`battle`'s riders), and what sits on
    // it is its own.
    let lends = |r: &carry::Rig| c.def(r.def).is_some_and(|d| d.fighter.is_none());
    let mut fitted = Vec::new();
    let mut level: Vec<&carry::Rig<'a>> = probe.below.iter().filter(|r| lends(r)).collect();
    while !level.is_empty() {
        for r in &level {
            if let Some(d) = c.def(r.def) {
                fitted.extend(d.skills().map(|s| (s, Some(r.def))));
            }
        }
        level = level
            .iter()
            .flat_map(|r| r.below.iter())
            .filter(|r| lends(r))
            .collect();
    }
    for (s, from) in own.chain(fitted) {
        if !out.iter().any(|(have, _)| have == s) {
            out.push((s.clone(), from));
        }
    }
    out
}

/// The attributes of operative `id` in `state` (a roster member or a candidate), in `scene`.
pub fn attrs(state: &GameState, id: u32, scene: &Scene) -> Option<Attrs> {
    let op = state.op(id)?;
    let item = state.cycle.equipment(op);
    Some(attrs_of(&crate::mech::operative::probe(op, item), scene))
}

/// Hand modifiers to a battle unit that is already built (stages 6 and 7 over a `BattleInput`).
pub fn put(u: &mut UnitSpec, mods: impl IntoIterator<Item = Mod>) {
    let mut a = Attrs {
        hp: u.max_hp,
        atk: u.atk,
        def: u.def,
        spd: u.spd,
        ap: u.ap,
        pp: u.pp,
        stats: std::mem::take(&mut u.stats),
    };
    a.all(mods);
    u.max_hp = a.hp;
    u.atk = a.atk;
    u.def = a.def;
    u.spd = a.spd;
    u.pp = a.pp;
    u.stats = a.stats;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_step_rounds_down_on_its_own() {
        let mut a = Attrs {
            hp: 19,
            atk: 7,
            def: 0,
            spd: 0,
            ap: 0,
            pp: 0,
            stats: Stat::flat(balance().plain_stat),
        };
        a.put(&Mod::Scale {
            hp_bp: 15_000,
            atk_bp: 1_000,
        });
        assert_eq!((a.hp, a.atk), (28, 0));
        a.put(&Mod::Floor);
        assert_eq!((a.hp, a.atk), (28, 1));
    }

    #[test]
    fn the_whole_pipeline_matches_the_two_step_assembly() {
        // Stages 6 and 7 asked for in the scene give the same numbers as handing them to a unit
        // built without them (what battles do).
        let mut state = crate::mech::sim::new_game(7, 999_997_200, "test");
        crate::mech::sim::choose_map(&mut state, 0).unwrap();
        let op = state
            .cycle
            .operatives()
            .next()
            .expect("a starting operative");
        let held: Vec<String> = content()
            .doctrines
            .iter()
            .take(2)
            .map(|d| d.id.clone())
            .collect();
        let mut levels = Levels::default();
        for d in content().armory.iter() {
            levels.insert(
                d.id.clone(),
                crate::mech::state::Track {
                    level: 3,
                    breaks: 0,
                },
            );
        }
        let probe = crate::mech::operative::probe(op, None);
        let given: Vec<&Sentence> = held
            .iter()
            .flat_map(|d| content().def(d).unwrap().given_passives())
            .collect();
        let whole = attrs_of(
            &probe,
            &Scene {
                given: Some(&given),
                armory: Some(&levels),
                ..Scene::bare()
            },
        );
        let mut u = crate::mech::unit::person(op, None);
        put(&mut u, host(&given));
        let mods = faction(&levels, &u.def_id);
        put(&mut u, mods);
        assert_eq!(
            (whole.hp, whole.atk, whole.def, whole.spd, whole.pp),
            (u.max_hp, u.atk, u.def, u.spd, u.pp)
        );
        assert_eq!(attrs(&state, op.id.0, &Scene::bare()).map(|a| a.hp), {
            Some(crate::mech::operative::derived(op, None).hp)
        });
    }
}
