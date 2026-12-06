//! 灯蛾（docs/design-v2-tag-flow.md 第 6 节）：正式内容里第一个能出战又能装配的定义。引擎里
//! 没有为它写的代码，这里按它自己的场景（`moth_rider` 里装在别人槽里的那个）找到它，再验内容写对了：
//! 装在别人身上时宿主发光、它在槽里替宿主吸走侵蚀；轮回能带它（人、物两个名额都行）。

use idle_engine::client::api::Engine;
use idle_engine::data::content;
use idle_engine::data::defs::Gift;
use idle_engine::mech::battle::report::{BattleInput, BattleKind};
use idle_engine::mech::battle::simulate;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Post;
use idle_engine::mech::unit::{class_unit, enemy_spec};

/// The lantern moth, by its own scene: whatever rides in someone's slot in `moth_rider`. Other
/// definitions that can fight and be fitted may come (`tests/parasite.rs` holds what they all
/// share); this file checks what the moth's own content gives.
fn moth() -> String {
    let e = Engine::from_state(
        idle_engine::mech::scene::build_named("moth_rider", 1_760_000_000, "test").unwrap(),
    );
    let cy = &e.state.cycle;
    let m = cy
        .operatives()
        .find(|o| matches!(cy.post(o), Post::Fitted { .. }))
        .expect("something rides in the scene");
    let d = content().def(&m.def).unwrap();
    assert!(d.fighter.is_some() && d.fitting.is_some(), "{}", d.id);
    m.def.clone()
}

#[test]
fn it_is_living_gives_its_host_glow_and_rides_in_the_scene() {
    let id = moth();
    let d = content().def(&id).unwrap();
    assert!(d.has_tag("living"));
    let e = Engine::from_state(
        idle_engine::mech::scene::build_named("moth_rider", 1_760_000_000, "test").unwrap(),
    );
    let cy = &e.state.cycle;
    let m = cy
        .operatives()
        .find(|o| o.def == id)
        .expect("on the roster");
    let Post::Fitted { host } = cy.post(m) else {
        panic!("it rides in someone's slot")
    };
    let given = cy.received(idle_engine::kernel::entity::EntityId(host));
    assert!(
        given
            .iter()
            .any(|c| c.from == m.id && matches!(c.gift, Gift::Cat(t) if t == "glow")),
        "the host glows, from it"
    );
}

#[test]
fn from_its_slot_it_takes_erosion_off_its_host() {
    let id = moth();
    let erosion = idle_engine::data::Tag::named("erosion").unwrap();
    let mut host = class_unit("vanguard", "op:1");
    host.start_tags = vec![(erosion, 3)];
    host.fitted = vec![class_unit(&id, "op:2")];
    let input = BattleInput {
        kind: BattleKind::Route,
        allies: vec![host],
        waves: vec![vec![enemy_spec("grey_hound", 1, 10_000)]],
        ally_tags: vec![],
        enemy_tags: vec![],
        scene: vec![],
        setting: Default::default(),
        record: true,
    };
    let r = simulate(&input);
    let m = r.units.iter().find(|u| u.key == "op:2").unwrap();
    assert_eq!(m.host.as_deref(), Some("op:1"));
    assert!(
        m.tags_received[erosion.idx()] > 0,
        "it took erosion off its host"
    );
    assert!(m.reactions > 0);
}

#[test]
fn it_takes_either_place_when_carried_out() {
    let id = moth();
    let mut e = Engine::from_state(
        idle_engine::mech::scene::build_named("moth_rider", 1_760_000_000, "test").unwrap(),
    );
    let m = e
        .state
        .cycle
        .operatives()
        .find(|o| o.def == id)
        .unwrap()
        .id
        .0;
    // 物: it can be sealed (anything that can be fitted).
    e.command(&Command::Seal {
        item: id.clone(),
        on: true,
    })
    .unwrap();
    // 人: and carried as a person.
    e.command(&Command::Carry {
        op: Some(m),
        traits: vec![],
    })
    .unwrap();
}
