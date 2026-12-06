//! 装备带技能（docs/design-v2-tag-flow-impl.md 1c，写法见 docs/content-patterns.md“装备带技能”）：
//! 叠加层里一件只为测试存在的装备 `skill_charm`，技能槽里放着先锋自己也有的 `baton_strike` 和
//! 先锋没有的 `snap_shot`。引擎里没有为它写的代码：宿主能用的技能是 `mech::attrs::skills_of`
//! 从自己的技能槽往下收到装备的技能槽。
//!
//! This file is its own test program, so the overlay touches no other test.

use idle_engine::client::api::Engine;
use idle_engine::client::textui;
use idle_engine::data::{self, content, Gambit};
use idle_engine::mech::battle::report::{BattleInput, BattleKind, LogKind};
use idle_engine::mech::battle::simulate;
use idle_engine::mech::intent::Command;
use idle_engine::mech::unit;
use idle_engine::mech::unit::enemy_spec;
use idle_engine::mech::{roster, stash};
use idle_engine::t;

const CHARM: &str = "skill_charm";
const OWN: &str = "baton_strike";
const GIVEN: &str = "snap_shot";

/// A started game, the starting vanguard and the charm in the stash.
fn setup() -> (Engine, u32) {
    // Laid once per program; later calls find it there already.
    let _ = data::overlay(include_str!("overlay/fitted_skills.json"));
    let mut e = Engine::new(5, 1_760_000_000, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let op = e
        .state
        .cycle
        .operatives()
        .find(|o| {
            let own: Vec<&String> = content().def(o.class()).unwrap().skills().collect();
            own.iter().any(|s| *s == OWN) && !own.iter().any(|s| *s == GIVEN)
        })
        .expect("a starting operative whose class has baton_strike but not snap_shot")
        .id
        .0;
    e.state.cycle.stash(CHARM);
    (e, op)
}

fn skills(e: &Engine, op: u32) -> Vec<String> {
    let o = e.state.op(op).unwrap();
    unit::spec(&e.state.cycle, o).skills
}

#[test]
fn a_skill_given_twice_counts_once_and_the_other_source_stays() {
    let (mut e, op) = setup();
    let before = skills(&e, op);
    stash::equip(&mut e.state, op, Some(CHARM)).unwrap();
    let worn = skills(&e, op);
    // Its own skills first, in order; then what only the charm gives. baton_strike once.
    let mut want = before.clone();
    want.push(GIVEN.to_string());
    assert_eq!(worn, want);
    assert_eq!(worn.iter().filter(|s| *s == OWN).count(), 1);
    // The panel says where the given one comes from, and nothing for its own.
    let v = e.view();
    let o = v.operatives.iter().find(|x| x.id == op).unwrap();
    let from: Vec<Option<&str>> = o
        .skills
        .iter()
        .map(|s| s.from.as_ref().map(|r| r.id.as_str()))
        .collect();
    let mut want_from = vec![None; before.len()];
    want_from.push(Some(CHARM));
    assert_eq!(from, want_from);
    // The text client says it too.
    let text = textui::info(&mut e);
    assert!(
        text.contains(&t!("cli.op.skill_from", name = CHARM)),
        "{text}"
    );
    // Taking it off takes away only what nothing else gives.
    stash::equip(&mut e.state, op, None).unwrap();
    assert_eq!(skills(&e, op), before);
    assert!(skills(&e, op).iter().any(|s| s == OWN));
}

#[test]
fn an_order_for_a_skill_that_is_gone_is_skipped() {
    let (mut e, op) = setup();
    stash::equip(&mut e.state, op, Some(CHARM)).unwrap();
    let order: Gambit = serde_json::from_str(&format!(
        r#"{{"if": {{"t": "always"}}, "do": {{"t": "skill", "skill": "{GIVEN}"}}, "target": "front_lowest"}}"#
    ))
    .unwrap();
    // Allowed while the charm gives it.
    roster::set_gambits(&mut e.state, op, vec![order]).unwrap();
    let used = |e: &Engine| {
        let o = e.state.op(op).unwrap();
        let unit = unit::spec(&e.state.cycle, o);
        let input = BattleInput {
            kind: BattleKind::Route,
            allies: vec![unit],
            waves: vec![vec![enemy_spec("rust_drone", 1, 10_000)]],
            ally_tags: vec![],
            enemy_tags: vec![],
            scene: vec![],
            setting: Default::default(),
            record: true,
        };
        let name = e.state.op(op).unwrap().persona().name.render();
        simulate(&input)
            .log
            .iter()
            .filter(|x| x.kind == LogKind::Action && x.actor.as_deref() == Some(name.as_str()))
            .any(|x| x.source.as_deref() == Some(GIVEN))
    };
    assert!(used(&e), "the order fires while the charm is worn");
    stash::equip(&mut e.state, op, None).unwrap();
    // The order is still there, but the skill is not: the battle passes over it.
    assert_eq!(e.state.op(op).unwrap().persona().orders.len(), 1);
    assert!(
        !used(&e),
        "an order for a skill the unit no longer has is skipped"
    );
}
