//! Operatives: 底子 (nine fixed attributes), 本事 (skills and traits), 装备 (one item).
//! No levels or XP; experience grows new traits from what they actually do.

use crate::data::defs::Deploy;
use crate::data::event::{Event, EventKind as Happened};
use crate::data::sentence::{self, Sentence, Switch};
use crate::data::{content, Stat, StatRole, Tag};
use crate::kernel::entity::{Entity, EntityId};
use crate::kernel::rng::Rng;
use crate::l10n::{self, Text};
use crate::mech::attrs::{attrs_of, skills_of, Probe, Scene};
use crate::mech::report::{BattleReport, UnitSpec};
use crate::mech::state::{Cycle, EventKind, Fighter, GameState, Operative, Persona, State};
use crate::txt;

pub const RARITY_NAMES: [&str; 4] = ["N", "R", "SR", "SSR"];

pub struct Origin<'a> {
    pub label: crate::l10n::Text,
    pub district: Option<u16>,
    pub profession: Option<&'a str>,
    pub flavor_trait: Option<&'a str>,
    pub policy_trait: Option<&'a str>,
    /// Extra weight toward higher rarity (trust, training).
    pub rarity_bonus_bp: i32,
    /// Customised recruits: rarity is at least this.
    pub min_rarity: u8,
    /// Customised recruits: this trait takes the first slot.
    pub lock_trait: Option<&'a str>,
}

/// 带走: how many traits (rolled and grown together) an operative of this rarity keeps.
pub fn carry_cap(rarity: u8) -> usize {
    crate::data::balance().carry_traits[rarity.min(3) as usize]
}

pub fn trait_slots(rarity: u8) -> usize {
    crate::data::balance().trait_slots[rarity.min(3) as usize]
}

pub fn tactic_slots(op: &Operative) -> usize {
    let stats = &op.persona().stats;
    let fed: i32 = Stat::feeding(StatRole::Research)
        .map(|s| (stats[s.idx()] - 30).max(0))
        .sum();
    (2 + fed / 20) as usize
}

pub fn generate(rng: &mut Rng, id: u32, class_id: &str, origin: &Origin) -> Operative {
    let c = content();
    let class = &c.classes[class_id];
    let bonus = origin.rarity_bonus_bp.max(0);
    let rarity = rng
        .pick_weighted(&[
            6000 - bonus,
            3000 + bonus / 2,
            900 + bonus / 3,
            100 + bonus / 6,
        ])
        .unwrap_or(0) as u8;
    let rarity = rarity.max(origin.min_rarity.min(3));
    let rs = crate::data::balance().recruit_stats;
    let mut stats = vec![0i32; Stat::count()];
    for s in Stat::all() {
        let bias = class.bias.get(&s).copied().unwrap_or(0);
        stats[s.idx()] = (rs.base + rng.range(0, rs.spread) + bias + rarity as i32 * rs.per_rarity)
            .clamp(rs.min, rs.max);
    }
    let mut traits: Vec<String> = class.fixed_traits.clone();
    if traits.is_empty() {
        let slots = trait_slots(rarity);
        if let Some(t) = origin.lock_trait {
            traits.push(t.to_string());
        }
        if let Some(p) = origin.policy_trait {
            if traits.len() < slots && !traits.iter().any(|t| t == p) {
                traits.push(p.to_string());
            }
        }
        if let Some(f) = origin.flavor_trait {
            if traits.len() < slots && !traits.iter().any(|t| t == f) {
                traits.push(f.to_string());
            }
        }
        let mut pool = class.trait_pool.clone();
        rng.shuffle(&mut pool);
        for t in pool {
            if traits.len() >= slots {
                break;
            }
            if !traits.contains(&t) {
                traits.push(t);
            }
        }
    }
    let mut pick = |pool: &str| Text::item(pool, rng.below(l10n::list_len(pool) as u32) as u16);
    let name = if class.side == "otherworld" {
        pick("names.otherworld")
    } else if class.side == "special" {
        l10n::name("class", class_id)
    } else {
        let family = pick("names.family");
        txt!("name.person", family = family, given = pick("names.given"))
    };
    let persona = Persona {
        name,
        rarity: if class.side == "special" {
            crate::data::balance().special_rarity
        } else {
            rarity
        },
        origin: origin.label.clone(),
        origin_district: origin.district,
        origin_prof: origin.profession.map(|s| s.to_string()),
        stats,
        traits,
        exp_traits: vec![],
        orders: crate::data::sentence::orders_of(&class.gambits),
        counters: Default::default(),
        special: if class.side == "special" {
            Some(class_id.to_string())
        } else {
            None
        },
        locked: class.side == "special",
    };
    Entity::new(
        EntityId(id),
        class_id,
        State {
            persona: Some(Box::new(persona)),
            fighter: Some(Fighter::default()),
            gear: None,
            ..Default::default()
        },
    )
}

/// 旧人重逢: a freshly generated recruit (made with `min_rarity` and, for a rolled mark,
/// `lock_trait` set from `face`) becomes the old face: their name and rarity, their mark kept;
/// the rest stays as rolled.
pub fn reunite(op: &mut Operative, face: &crate::mech::state::OldFace) {
    let c = content();
    let fixed = c
        .classes
        .get(&op.def)
        .is_some_and(|k| !k.fixed_traits.is_empty());
    let p = op.persona_mut();
    // `min_rarity` may have rolled higher: back to theirs, with the rarity's stat lift.
    let rs = crate::data::balance().recruit_stats;
    let lift = (p.rarity as i32 - face.rarity as i32).max(0) * rs.per_rarity;
    for s in p.stats.iter_mut() {
        *s = (*s - lift).clamp(rs.min, rs.max);
    }
    p.rarity = face.rarity;
    if !fixed {
        p.traits.truncate(trait_slots(face.rarity));
    }
    p.name = face.name.clone();
    if let Some(m) = face.mark.as_ref().filter(|m| c.traits.contains_key(*m)) {
        if face.grown {
            p.exp_traits.push(m.clone());
        } else if !p.traits.contains(m) {
            p.traits.insert(0, m.clone());
            if !fixed {
                p.traits.truncate(trait_slots(face.rarity));
            }
        }
    }
}

/// All effects that apply to this operative carrying `item` (traits, grown traits, equipment),
/// tagged with their source id. The item is passed in because an operative only stores which item
/// entity it carries: callers with a state ask `Cycle::equipment`, callers measuring a what-if
/// pass whatever they are trying.
pub fn effects(op: &Operative, item: Option<&str>) -> Vec<(String, Sentence)> {
    let c = content();
    let mut out = Vec::new();
    let p = op.persona();
    for t in p.traits.iter().chain(p.exp_traits.iter()) {
        if let Some(def) = c.traits.get(t) {
            for e in &def.effects {
                out.push((t.clone(), e.clone()));
            }
        }
    }
    // What the item gives it (`carry::fitted`: only what reaches one level up).
    let items: Vec<&str> = item.into_iter().collect();
    for (from, e) in crate::mech::carry::fitted_passives(&items) {
        out.push((from.to_string(), e.clone()));
    }
    out
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Derived {
    pub hp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
    pub ap: i32,
    pub pp: i32,
    pub tactic_slots: usize,
}

/// The self-contained description the attribute pipeline reads (`mech::attrs`).
pub fn probe<'a>(op: &'a Operative, item: Option<&'a str>) -> Probe<'a> {
    Probe {
        def: op.class(),
        tier: op.persona().rarity,
        persona: Some(op.persona()),
        fitted: item.into_iter().collect(),
    }
}

pub fn derived(op: &Operative, item: Option<&str>) -> Derived {
    let a = attrs_of(&probe(op, item), &Scene::bare());
    Derived {
        hp: a.hp,
        atk: a.atk,
        def: a.def,
        spd: a.spd,
        ap: a.ap,
        pp: a.pp,
        tactic_slots: tactic_slots(op),
    }
}

/// The operative as a battle unit, carrying `item` (see `effects`).
pub fn spec(op: &Operative, item: Option<&str>) -> UnitSpec {
    let c = content();
    let class = &c.classes[op.class()];
    let p = probe(op, item);
    let a = attrs_of(&p, &Scene::bare());
    let mut orders = op.persona().orders.clone();
    orders.truncate(tactic_slots(op).max(1));
    UnitSpec {
        entity: Some(op.id),
        key: format!("op:{}", op.id.0),
        def_id: op.class().to_string(),
        name: op.persona().name.render(),
        icon: class.icon.clone(),
        row: class.row,
        column: None,
        max_hp: a.hp,
        atk: a.atk,
        def: a.def,
        spd: a.spd,
        ap: a.ap,
        pp: a.pp,
        stats: a.stats,
        skills: skills_of(&p),
        orders,
        effects: effects(op, item)
            .into_iter()
            .filter(|(_, e)| !e.only_stats())
            .map(|(s, e)| (s.into(), e))
            .collect(),
        start_tags: vec![],
        deploy: Deploy::Field,
        damage: 0,
        fitted: vec![],
    }
}

/// Map-layer effects an operative carries (routes / garrisons).
pub fn has_map_effect(op: &Operative, item: Option<&str>, f: impl Fn(&Switch) -> bool) -> bool {
    // Read in place: this is asked for every garrison at every settlement.
    let c = content();
    let p = op.persona();
    p.traits
        .iter()
        .chain(p.exp_traits.iter())
        .filter_map(|t| c.traits.get(t))
        .any(|d| sentence::marked(&d.effects, &f))
        || crate::mech::carry::fitted_passives(&item.into_iter().collect::<Vec<_>>())
            .any(|(_, s)| sentence::marked(std::slice::from_ref(s), &f))
}

pub fn reveal_bonus(op: &Operative, item: Option<&str>) -> i32 {
    effects(op, item)
        .iter()
        .flat_map(|(_, e)| &e.then)
        .map(|o| match o {
            sentence::Outcome::Modify(sentence::Modifier::Reveal { n }) => *n,
            _ => 0,
        })
        .sum()
}

/// Add to an experience counter; returns traits newly grown.
pub fn bump(op: &mut Operative, counter: &str, by: i32) -> Vec<String> {
    if by <= 0 {
        return vec![];
    }
    let op = op.persona_mut();
    *op.counters.entry(counter.to_string()).or_insert(0) += by;
    let have = op.counters[counter];
    let mut grown = Vec::new();
    for x in content().exp_traits.iter().filter(|x| x.counter == counter) {
        if have >= x.need
            && !op.exp_traits.contains(&x.trait_id)
            && !op.traits.contains(&x.trait_id)
            && op.exp_traits.len() < 3
        {
            op.exp_traits.push(x.trait_id.clone());
            grown.push(x.trait_id.clone());
        }
    }
    grown
}

/// Experience traits on their way: each not yet held whose counter has started, with how far it
/// has come (capped at what it needs).
pub fn growth(op: &Operative) -> Vec<(&'static crate::data::ExpTraitDef, i32)> {
    let p = op.persona();
    content()
        .exp_traits
        .iter()
        .filter(|x| !p.exp_traits.contains(&x.trait_id) && !p.traits.contains(&x.trait_id))
        .map(|x| {
            (
                x,
                p.counters.get(&x.counter).copied().unwrap_or(0).min(x.need),
            )
        })
        .filter(|(_, have)| *have > 0)
        .collect()
}

/// The operative as a battle unit where it stands now: its own numbers and what it carries,
/// in the row and column its place in the lineup gives, with whoever rides in its gear slots
/// (`UnitSpec::fitted`), each as it stands, with its own wounds (the downed ride along out of the
/// fight), slot by slot and level by level.
pub fn fielded(cy: &Cycle, op: &Operative) -> UnitSpec {
    let mut u = spec(op, cy.equipment(op));
    if let Some(row) = cy.row(op) {
        u.row = row;
    }
    u.column = cy.column(op);
    u.fitted = cy
        .riders(op)
        .into_iter()
        .filter_map(|r| {
            let o = cy.operative(r)?;
            entering(&fielded(cy, o), &o.fighter().hurt())
        })
        .collect();
    u
}

/// 入场：一名队员带着身上的伤进一场战斗。倒下的不上；上场的带着已受的伤和挂着的标签。`spec`
/// 是他满血时的样子（[`fielded`]）。路线的每一仗、战斗沙盘（`sandbox::fight`）和槽里带来的人
/// 都走这里。
pub fn entering(spec: &UnitSpec, hurt: &crate::mech::state::Hurt) -> Option<UnitSpec> {
    if hurt.down {
        return None;
    }
    let mut unit = UnitSpec {
        damage: hurt.damage,
        ..spec.clone()
    };
    unit.start_tags.extend(hurt.tags.iter().copied());
    Some(unit)
}

// ---------------------------------------------------------------------------
// Experience counters (each fight's caller bumps them after the battle)
// ---------------------------------------------------------------------------

pub fn bump_counter(state: &mut GameState, op_id: u32, counter: &str, by: i32) {
    let forecasting = state.tide_log.is_some();
    let Some(op) = state.op_mut(op_id) else {
        return;
    };
    let grown = bump(op, counter, by);
    let name = op.persona().name.clone();
    if forecasting {
        return;
    }
    for id in grown {
        state.event(
            EventKind::Trait,
            txt!(
                "event.trait_grown",
                op = name.clone(),
                name = l10n::name("trait", &id)
            ),
            None,
            Some(op_id),
            None,
        );
    }
}

/// What one fight did to one unit, as experience events on it, in the order they are counted:
/// the stacks put on it (tag order), the stacks it consumed, standing on low HP, and `won` if its
/// side won. A unit that is nobody outside the fight gets events on no one.
pub fn battle_events(
    u: &crate::mech::report::UnitReport,
    won: Option<Event<u32>>,
) -> Vec<Event<u32>> {
    let on = |e: Event<u32>| match u.entity {
        Some(id) => e.on(id.0),
        None => e,
    };
    let mut v: Vec<Event<u32>> = Tag::states()
        .map(|t| {
            let n = u.tags_received[t.idx()] as i64;
            on(Event::new(Happened::TagReceived).tag(t).n(n))
        })
        .collect();
    v.push(on(
        Event::new(Happened::TagsConsumed).n(u.tags_consumed as i64)
    ));
    if u.alive && u.hp * 100 < u.max_hp * crate::data::balance().low_hp_survival_pct {
        v.push(on(Event::new(Happened::SurvivedLowHp).n(1)));
    }
    if let Some(w) = won {
        v.push(on(w.n(1)));
    }
    v
}

/// After a fight the operative stood in: count what it did to them; `win` is what winning it
/// counts as (an event on no one yet).
pub fn apply_battle_counters(
    state: &mut GameState,
    op_id: u32,
    report: &BattleReport,
    won: bool,
    win: Event<u32>,
) {
    let Some(u) = report
        .units
        .iter()
        .find(|u| u.entity == Some(crate::kernel::entity::EntityId(op_id)))
    else {
        return;
    };
    for ev in battle_events(u, won.then_some(win)) {
        crate::mech::bus::emit(
            state,
            Event {
                on: Some(op_id),
                ..ev
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> Origin<'static> {
        Origin {
            label: crate::txt!("origin.hq"),
            district: None,
            profession: Some("militia"),
            flavor_trait: Some("street_smart"),
            policy_trait: None,
            rarity_bonus_bp: 0,
            min_rarity: 0,
            lock_trait: None,
        }
    }

    #[test]
    fn generation_is_deterministic() {
        let a = generate(&mut Rng::new(3), 1, "vanguard", &origin());
        let b = generate(&mut Rng::new(3), 1, "vanguard", &origin());
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
    }

    #[test]
    fn traits_fit_slots_and_flavor_comes_first() {
        for seed in 0..30 {
            let op = generate(&mut Rng::new(seed), 1, "marksman", &origin());
            assert!(op.persona().traits.len() <= trait_slots(op.persona().rarity));
            assert_eq!(op.persona().traits[0], "street_smart");
        }
    }

    #[test]
    fn experience_grows_traits() {
        let mut op = generate(&mut Rng::new(1), 1, "vanguard", &origin());
        let need = content()
            .exp_traits
            .iter()
            .find(|x| x.counter == "surges_held")
            .unwrap()
            .need;
        assert!(bump(&mut op, "surges_held", need - 1).is_empty());
        assert_eq!(
            bump(&mut op, "surges_held", 1),
            vec!["night_watch".to_string()]
        );
        assert!(bump(&mut op, "surges_held", 1).is_empty());
    }

    #[test]
    fn specials_keep_fixed_traits() {
        let op = generate(&mut Rng::new(1), 7, "old_postman", &origin());
        assert!(op.persona().traits.contains(&"barrier_runner".to_string()));
        assert_eq!(op.persona().rarity, 3);
        assert!(has_map_effect(&op, None, |e| *e == Switch::CrossBarrier));
    }
}
