//! 从定义造战斗单位：一个入口，按接口块分派（docs/design-v2-tag-flow-impl.md 第 4 节，5a）。
//!
//! - 有人物块的（队员）：人物块里的九项属性、特质、战术规则，加上槽里装着的东西（[`person`]）；
//! - 其余的（敌人、民兵、总部守卫、守城建筑，以后随队的建筑）：只看定义的可出战块——排、基础
//!   数值、默认指令、开场标签——和角色块里写的固定属性、固定特质（#378），数值按它站的场景过属性
//!   流水线（[`of_def`]）；上场还是支援由场景
//!   说（`Scene::support`，拼战场的一方按它从哪个容器来定）。
//!
//! 站在哪（排、列、槽里带着谁）由 [`fielded`] 按实体所在的容器补上，带着的伤由 [`entering`]
//! 补上。代码不问“这是哪一种东西”，只问有没有人物块、可出战块。

use crate::data::defs::{cat, EntityDef, Orders};
use crate::data::sentence::{Order, Outcome as Then};
use crate::data::{content, Cond, TagBonus, Target};
use crate::kernel::entity::EntityId;
use crate::l10n;
use crate::mech::attrs::{attrs_of, skills_of, Scene};
use crate::mech::battle::report::{Deploy, Source, UnitSpec};
use crate::mech::carry::Rig;
use crate::mech::operative::{effects_with, probe_with, tactic_slots};
use crate::mech::state::{Cycle, Hurt, Operative};

/// 一个没有人物块的单位站在哪：报告里的标签（`key`）、显示的名字、算数值用的场景，以及它是
/// 不是一个战后还在的实体。
pub struct Stand<'a> {
    pub key: String,
    pub name: String,
    pub scene: Scene<'a>,
    pub entity: Option<EntityId>,
    /// What is in its gear slots (`carry::Rig`): what that gives up reaches it.
    pub below: Vec<Rig<'a>>,
}

impl<'a> Stand<'a> {
    /// Nobody outside the fight, measured in `scene`.
    pub fn new(key: impl Into<String>, name: impl Into<String>, scene: Scene<'a>) -> Stand<'a> {
        Stand {
            key: key.into(),
            name: name.into(),
            scene,
            entity: None,
            below: vec![],
        }
    }
}

fn def(id: &str) -> &'static EntityDef {
    content()
        .def(id)
        .unwrap_or_else(|| panic!("{id} has no definition"))
}

/// The name a definition shows by, to keep (its category says which table of names it is in).
fn def_label(id: &str) -> Option<l10n::Text> {
    let d = def(id);
    let kind = if d.has_tag(cat::OPERATIVE) {
        "class"
    } else if d.has_tag(cat::ENEMY) {
        "enemy"
    } else if d.has_tag(cat::FACILITY) {
        "facility"
    } else if d.has_tag(cat::NPC) {
        "npc"
    } else {
        return None;
    };
    Some(l10n::name(kind, id))
}

/// The name a definition shows by now (its id when it has none).
pub fn def_name(id: &str) -> String {
    def_label(id).map_or_else(|| id.to_string(), |t| t.render())
}

/// Something that can fight, by name, to keep: a persona's name, else its definition's.
pub fn name(e: &Operative) -> l10n::Arg {
    match &e.state.persona {
        Some(p) => p.name.clone().into(),
        None => def_label(&e.def).map_or_else(|| e.def.clone().into(), Into::into),
    }
}

/// Something that can fight, as a mention to keep in an event (docs/ref-contract.md): someone with
/// a persona by their number and name, anything else by its definition's name.
pub fn mention(e: &Operative) -> l10n::Arg {
    match &e.state.persona {
        Some(p) => crate::data::refs::RefKind::Op.kept(e.id.0, p.name.clone()),
        None => def_label(&e.def).map_or_else(|| e.def.clone().into(), Into::into),
    }
}

/// Where a definition's own sentences come from, for the log: its kin's behaviour rules first (the
/// fighter block says how many), then its own, by its category.
fn sources(d: &EntityDef) -> impl Iterator<Item = Source> + '_ {
    let kin = d.fighter().kin.as_ref();
    let own = if d.has_tag(cat::ENEMY) {
        Source::enemy(&d.id)
    } else if d.has_tag(cat::FACILITY) {
        Source::facility(&d.id)
    } else {
        Source::from(d.id.as_str())
    };
    (0..d.effects.len()).map(move |i| match kin {
        Some(k) if i < k.rules => Source::kin(&k.id),
        _ => own.clone(),
    })
}

/// Default orders made from the skills (`Orders::Auto`): each in the order listed, one that feeds
/// on a tag waiting for a target carrying it.
fn auto_orders(skills: &[String]) -> Vec<Order> {
    let c = content();
    skills
        .iter()
        .map(|s| {
            let consume = c.skills[s].rule.then.iter().find_map(|o| match o {
                Then::Damage {
                    consume: Some(TagBonus { tag, .. }),
                    ..
                } => Some(*tag),
                _ => None,
            });
            match consume {
                Some(tag) => Order::skill(Cond::EnemyHasTag { tag }, s, Target::WithTag),
                None => Order::skill(Cond::Always, s, Target::Default),
            }
        })
        .collect()
}

/// The fixed traits a character carries by its definition (#378), as (trait id, sentence), the
/// stat-only ones left to the attribute pipeline: what a person carries by their persona instead.
fn def_traits(
    d: &EntityDef,
) -> impl Iterator<Item = (Source, crate::data::sentence::Sentence)> + '_ {
    let c = content();
    d.character
        .iter()
        .flat_map(|ch| ch.traits.iter())
        .filter_map(move |t| c.traits.get(t).map(|x| (t, x)))
        .flat_map(|(t, x)| {
            x.effects
                .iter()
                .filter(|e| !e.only_stats())
                .map(move |e| (Source::from(t.as_str()), e.clone()))
        })
}

/// A unit straight from a definition that can fight, with no person behind it: its fighter block
/// (row, default orders, opening tags), its own sentences, its skills, and the numbers the
/// attribute pipeline gives it where it stands (`stand.scene`, which also says whether it takes
/// the field or only supports).
pub fn of_def(id: &str, stand: Stand) -> UnitSpec {
    let d = def(id);
    let f = d.fighter();
    let mut probe = crate::mech::attrs::Probe::plain(id);
    probe.below = stand.below;
    let skills = skills_of(&probe);
    let orders = match &f.orders {
        Orders::Listed(g) => crate::data::sentence::orders_of(g),
        Orders::Auto => auto_orders(&skills),
    };
    let a = attrs_of(&probe, &stand.scene);
    UnitSpec {
        entity: stand.entity,
        key: stand.key,
        def_id: d.id.clone(),
        name: stand.name,
        icon: d.icon.clone(),
        row: f.row,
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
        effects: sources(d)
            .zip(d.effects.iter().cloned())
            .chain(def_traits(d))
            .chain(
                crate::mech::carry::passives_up(&probe.below)
                    .filter(|(_, e)| !e.only_stats())
                    .map(|(from, e)| (Source::from(from), e.clone())),
            )
            .collect(),
        start_tags: f.start_tags.clone(),
        deploy: if stand.scene.support {
            Deploy::Support
        } else {
            Deploy::Field
        },
        damage: 0,
        fitted: vec![],
    }
}

/// Someone with a persona as a battle unit, carrying `item`: their nine attributes, traits and
/// tactic rules on top of their definition, and what the item gives them.
pub fn person(op: &Operative, item: Option<&str>) -> UnitSpec {
    person_with(op, Rig::items(item))
}

/// [`person`] with `below` in their slots (`carry::Rig`: as the table has it, or a what-if).
pub fn person_with(op: &Operative, below: Vec<Rig>) -> UnitSpec {
    let d = def(op.class());
    let f = d.fighter();
    let effects = effects_with(op, &below);
    let p = probe_with(op, below);
    let a = attrs_of(&p, &Scene::bare());
    let mut orders = op.persona().orders.clone();
    orders.truncate(tactic_slots(op).max(1));
    UnitSpec {
        entity: Some(op.id),
        key: format!("op:{}", op.id.0),
        def_id: d.id.clone(),
        name: op.persona().name.render(),
        icon: d.icon.clone(),
        row: f.row,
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
        effects: effects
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

/// An entity that can fight as a battle unit at full health, by its blocks: one with a persona as
/// a person carrying what is in its slot, anything else from its definition.
pub fn spec(cy: &Cycle, e: &Operative) -> UnitSpec {
    if e.state.persona.is_some() {
        return person_with(e, Rig::of(&cy.entities, e.id, None).below);
    }
    of_def(
        &e.def,
        Stand {
            key: format!("ent:{}", e.id.0),
            name: def_name(&e.def),
            scene: Scene::bare(),
            entity: Some(e.id),
            below: Rig::of(&cy.entities, e.id, None).below,
        },
    )
}

/// The entity as a battle unit where it stands now: its own numbers and what it carries, in the
/// row and column its place in the lineup gives, with whatever fights riding in its gear slots
/// (`UnitSpec::fitted`), each as it stands, with its own wounds (the downed ride along out of the
/// fight), slot by slot and level by level.
pub fn fielded(cy: &Cycle, e: &Operative) -> UnitSpec {
    let mut u = spec(cy, e);
    if let Some(row) = cy.row(e) {
        u.row = row;
    }
    u.column = cy.column(e);
    u.fitted = cy
        .riders(e)
        .into_iter()
        .filter_map(|r| {
            let o = cy.fighter(r)?;
            entering(&fielded(cy, o), &o.fighter().hurt())
        })
        .collect();
    u
}

/// 入场：一个能出战的实体带着身上的伤进一场战斗。倒下的不上；上场的带着已受的伤和挂着的标签。
/// `spec` 是它满血时的样子（[`fielded`]）。路线的每一仗、战斗沙盘（`sandbox::fight`）和槽里带来
/// 的都走这里。
pub fn entering(spec: &UnitSpec, hurt: &Hurt) -> Option<UnitSpec> {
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

/// A class as a plain unit with no person behind it, for examples and tests: the class's own
/// numbers with average attributes, its skills and default orders ([`of_def`]).
pub fn class_unit(class: &str, key: &str) -> UnitSpec {
    of_def(class, Stand::new(key, def_name(class), Scene::bare()))
}

/// An enemy at `ring`, scaled by `mult_bp` (attention, modifiers): its definition as a unit
/// ([`of_def`]); enemies scale with ring through their stats, their attributes stay average.
pub fn enemy_spec(id: &str, ring: i32, mult_bp: i32) -> UnitSpec {
    let scene = Scene {
        ring: Some((ring, mult_bp)),
        ..Scene::bare()
    };
    of_def(id, Stand::new(id, def_name(id), scene))
}
