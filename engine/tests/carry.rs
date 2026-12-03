//! 给出的骨架（docs/design-v2-tag-flow-impl.md 第 3b 步，`mech::carry`）：叠加层里给一件装备、
//! 两个职业加上“给出”，验链上的规矩。正式内容里没有给出，所以这里没有任何内容 id 被引擎认。
//!
//! 链：装备（`glow_charm`）在先锋的装备槽里 → 先锋在小队的队列里 → 小队在组织名下。
//! - 装备：类别 `glow` 向上一层；一层 `shock` 向上两层；一条被动向上一层。
//! - 先锋：类别 `held` 向上一层；类别 `lit` 向下到头，只给装备槽里的。
//! - 射手：同一条被动给同层的每一个；类别 `seen` 从小队往下到头，只给装备槽里的。
//!
//! This file is its own test program, so the overlay touches no other test.

use idle_engine::client::api::Engine;
use idle_engine::data::defs::Gift;
use idle_engine::data::{self, Tag};
use idle_engine::kernel::entity::EntityId;
use idle_engine::mech::carry::{admitted, received};
use idle_engine::mech::intent::Command;
use idle_engine::mech::stash;

const CHARM: &str = "glow_charm";

struct Chain {
    e: Engine,
    charm: EntityId,
    host: EntityId,
    mate: EntityId,
    squad: EntityId,
}

fn chain() -> Chain {
    let _ = data::overlay(include_str!("overlay/carry.json"));
    let mut e = Engine::new(5, 1_760_000_000, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let cy = &e.state.cycle;
    let find = |class: &str| cy.operatives().find(|o| o.class() == class).unwrap().id;
    let (host, mate) = (find("vanguard"), find("marksman"));
    assert_eq!(
        cy.squad_of(cy.operative(host.0).unwrap()),
        cy.squad_of(cy.operative(mate.0).unwrap()),
        "the two start in one squad"
    );
    e.state.cycle.stash(CHARM);
    stash::equip(&mut e.state, host.0, Some(CHARM)).unwrap();
    let cy = &e.state.cycle;
    let charm = cy.worn(cy.operative(host.0).unwrap()).unwrap();
    let lineup = cy.entities.get(host).unwrap().at.unwrap().container;
    let squad = cy.entities.container(lineup).unwrap().owner.unwrap();
    Chain {
        e,
        charm,
        host,
        mate,
        squad,
    }
}

fn cats(c: &Chain, id: EntityId) -> Vec<String> {
    received(&c.e.state.cycle.entities, id)
        .iter()
        .filter_map(|x| match x.gift {
            Gift::Cat(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

fn stacks(c: &Chain, id: EntityId) -> Vec<(Tag, i32, EntityId)> {
    received(&c.e.state.cycle.entities, id)
        .iter()
        .filter_map(|x| match x.gift {
            Gift::Stacks(t, n) => Some((*t, *n, x.from)),
            _ => None,
        })
        .collect()
}

fn passives(c: &Chain, id: EntityId) -> Vec<EntityId> {
    received(&c.e.state.cycle.entities, id)
        .iter()
        .filter(|x| matches!(x.gift, Gift::Passive(_)))
        .map(|x| x.from)
        .collect()
}

#[test]
fn one_level_up_reaches_the_host_only() {
    let c = chain();
    assert!(cats(&c, c.host).contains(&"glow".to_string()));
    assert!(!cats(&c, c.squad).contains(&"glow".to_string()));
}

#[test]
fn two_levels_up_reach_every_level_on_the_way() {
    let c = chain();
    let shock = Tag::named("shock").unwrap();
    assert_eq!(stacks(&c, c.host), vec![(shock, 1, c.charm)]);
    assert_eq!(stacks(&c, c.squad), vec![(shock, 1, c.charm)]);
}

#[test]
fn down_to_a_kind_of_slot_skips_the_rest() {
    let c = chain();
    // The host's own `lit`, and the mate's `seen` from the squad down: only what sits in gear.
    let on_charm = cats(&c, c.charm);
    assert!(on_charm.contains(&"lit".to_string()));
    assert!(on_charm.contains(&"seen".to_string()));
    assert!(
        !cats(&c, c.host).contains(&"seen".to_string()),
        "the host is in a lineup"
    );
    assert!(!cats(&c, c.mate).contains(&"lit".to_string()));
}

#[test]
fn what_was_received_is_not_given_on() {
    let c = chain();
    // The host got `glow` from below and gives `held` up one level: the squad has `held` only.
    let squad = cats(&c, c.squad);
    assert!(squad.contains(&"held".to_string()));
    assert!(!squad.contains(&"glow".to_string()));
    // And the charm does not get back what it gave.
    assert!(!cats(&c, c.charm).contains(&"glow".to_string()));
}

#[test]
fn one_passive_from_two_places_counts_once() {
    let c = chain();
    // From the charm below (first) and from the mate beside: one.
    assert_eq!(passives(&c, c.host), vec![c.charm]);
    // The mate gives to its peers, not to itself.
    assert!(passives(&c, c.mate).is_empty());
}

#[test]
fn admission_reads_only_ones_own_and_what_comes_from_below() {
    let c = chain();
    let store = &c.e.state.cycle.entities;
    assert!(admitted(store, c.host, "glow"), "given from below");
    assert!(admitted(store, c.host, "operative"), "its own");
    assert!(cats(&c, c.charm).contains(&"lit".to_string()));
    assert!(
        !admitted(store, c.charm, "lit"),
        "given from above does not count"
    );
    assert!(admitted(store, c.charm, "equipment"));
}

/// 内容表里“向下到头”的条目单列（5.4 第 8 条），这里打印出来。
#[test]
fn gives_all_the_way_down_are_listed() {
    let _ = chain();
    let all = data::content().gives_all_the_way_down();
    for (id, g) in &all {
        println!("{id}: {}", serde_json::to_string(g).unwrap());
    }
    let ids: Vec<&str> = all.iter().map(|(id, _)| *id).collect();
    // The overlay's two, and every doctrine that hands its people something (from the faction
    // down to whoever takes the field; 溢出 goes to the foes instead).
    assert!(ids.contains(&"marksman") && ids.contains(&"vanguard"));
    for d in &data::content().doctrines {
        let def = data::content().def(&d.id).unwrap();
        let down = def.gives.iter().any(|g| g.all_the_way_down());
        assert_eq!(ids.contains(&d.id.as_str()), down, "{}", d.id);
    }
}

/// 默认不给（5.4 第 1 条）：一件只有自己的句式、没写给出的装备，对宿主没有任何效果。
#[test]
fn an_item_that_gives_nothing_does_nothing_for_its_host() {
    use idle_engine::mech::operative;
    let mut c = chain();
    let own = data::content().def("own_charm").unwrap();
    assert!(!own.effects.is_empty() && own.gives.is_empty());
    let before = {
        let o = c.e.state.op(c.mate.0).unwrap();
        let s = operative::spec(o, c.e.state.cycle.equipment(o));
        (s.max_hp, s.atk, s.def, s.spd, s.pp, s.effects.len())
    };
    c.e.state.cycle.stash("own_charm");
    stash::equip(&mut c.e.state, c.mate.0, Some("own_charm")).unwrap();
    let o = c.e.state.op(c.mate.0).unwrap();
    assert_eq!(c.e.state.cycle.equipment(o), Some("own_charm"));
    let s = operative::spec(o, c.e.state.cycle.equipment(o));
    assert_eq!(
        (s.max_hp, s.atk, s.def, s.spd, s.pp, s.effects.len()),
        before
    );
}

/// 条令从组织向下到头、只给能上场出战的：小队里的人收到，装备收不到。
#[test]
fn a_doctrine_reaches_the_squads_members_and_not_their_items() {
    let mut c = chain();
    let d = data::content().doctrines[0].id.clone();
    let doctrine = c.e.state.cycle.hold_doctrine(&d);
    let from = |id: EntityId| -> Vec<EntityId> {
        received(&c.e.state.cycle.entities, id)
            .iter()
            .filter(|x| matches!(x.gift, Gift::Passive(_)))
            .map(|x| x.from)
            .collect()
    };
    assert!(from(c.host).contains(&doctrine));
    assert!(from(c.mate).contains(&doctrine));
    assert!(
        !from(c.charm).contains(&doctrine),
        "an item does not take the field"
    );
}

/// 给对手（第 3e 步）：组织持有的条令经对面的队列给每个敌人一条被动，每一波都给；同一条两处
/// 给来（同一条条令持有两份）只算一次。
#[test]
fn the_foes_get_what_is_given_to_the_foes_once_in_every_wave() {
    use idle_engine::mech::battle::enemy_spec;
    use idle_engine::mech::query::SQUADS;
    use idle_engine::mech::report::{BattleInput, BattleKind};
    let mut c = chain();
    let foes_gift = data::content()
        .defs
        .values()
        .find(|d| {
            d.gives
                .iter()
                .any(|g| matches!(g.to, idle_engine::data::defs::Toward::Foes(_)))
        })
        .map(|d| d.id.clone())
        .expect("a definition that gives to the foes");
    c.e.state.cycle.hold_doctrine(&foes_gift);
    c.e.state.cycle.hold_doctrine(&foes_gift);
    let store = &c.e.state.cycle.entities;
    assert_eq!(idle_engine::mech::carry::to_foes(store, SQUADS).len(), 1);
    let hound = || enemy_spec("grey_hound", 1, 10_000);
    let mut input = BattleInput {
        kind: BattleKind::Route,
        allies: vec![],
        waves: vec![vec![hound(), hound()], vec![hound()]],
        ally_tags: vec![],
        enemy_tags: vec![],
        scene: vec![],
        mend: vec![],
        defense: false,
        record: false,
    };
    let before: Vec<usize> = input
        .waves
        .iter()
        .flatten()
        .map(|u| u.effects.len())
        .collect();
    idle_engine::mech::attrs::hand_to_foes(store, &mut input, SQUADS);
    for (u, n) in input.waves.iter().flatten().zip(before) {
        assert_eq!(u.effects.len(), n + 1, "every foe of every wave, once");
    }
}
