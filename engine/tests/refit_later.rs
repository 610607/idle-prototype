//! 外出时调整配装，回城后生效（issue #164，docs/design-v2-tag-flow.md 第 7 节“边角”）：小队在外时，
//! 会动到在外的人的换装（卸下寄生者、换普通装备、换宿主）先挂在那支小队上（`Squad::refits`），
//! 回城写回本趟伤势以后再按顺序做；做不成的照原样并说明。等待期间实际槽位、在途归属和本趟阵容都
//! 不变，下一趟的预演按回城后的配装算。

use idle_engine::client::api::Engine;
use idle_engine::data::content;
use idle_engine::data::defs::cat;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Post;
use idle_engine::mech::routes::out_with;
use idle_engine::mech::state::HeldRefit;

struct G {
    e: Engine,
    host: u32,
    moth: u32,
    squad: u32,
}

/// The lantern moth riding its host out with the squad (`moth_rider`).
fn game() -> G {
    let e = Engine::from_state(
        idle_engine::mech::scene::build_named("moth_rider", 1_760_000_000, "test").unwrap(),
    );
    let cy = &e.state.cycle;
    let (moth, host) = cy
        .operatives()
        .find_map(|o| match cy.post(o) {
            Post::Fitted { host } => Some((o.id.0, host)),
            _ => None,
        })
        .unwrap();
    let squad = out_with(&e.state, host).expect("out on a trip");
    G {
        e,
        host,
        moth,
        squad,
    }
}

fn post(g: &G, id: u32) -> Post {
    let cy = &g.e.state.cycle;
    cy.post(cy.operative(id).unwrap())
}

fn refits(g: &G) -> Vec<HeldRefit> {
    g.e.state.cycle.squad(g.squad).unwrap().refits.clone()
}

/// Nothing moves while it waits: the slot, who is out with whom, the trip's lineup.
fn unmoved(g: &G) {
    assert_eq!(post(g, g.moth), Post::Fitted { host: g.host });
    assert_eq!(out_with(&g.e.state, g.moth), Some(g.squad));
    let trip =
        g.e.state
            .cycle
            .squad(g.squad)
            .unwrap()
            .trip
            .clone()
            .unwrap();
    assert!(trip.hp.contains_key(&g.moth));
}

/// Back home: the end of the trip under way.
fn back(g: &mut G) {
    let end =
        g.e.state
            .cycle
            .squad(g.squad)
            .unwrap()
            .trip
            .as_ref()
            .unwrap()
            .end;
    g.e.advance(end);
}

fn keys(g: &G) -> Vec<String> {
    g.e.state
        .events
        .iter()
        .map(|e| e.text.key.clone())
        .collect()
}

/// Another member out with the squad and an item its gear slot takes (tried on a copy), put in
/// the stash.
fn item_for_member(g: &mut G) -> (u32, String) {
    let c = content();
    let members: Vec<u32> =
        g.e.state
            .cycle
            .members(g.squad)
            .filter(|m| *m != g.host)
            .collect();
    let (m, id) = members
        .iter()
        .find_map(|&m| {
            c.defs
                .values()
                .filter(|d| d.has_tag(cat::EQUIPMENT) && d.fighter.is_none())
                .find(|d| {
                    let mut s = g.e.state.scratch();
                    let e = s.cycle.stash(&d.id);
                    s.cycle.equip(m, Some(e)).is_ok()
                })
                .map(|d| (m, d.id.clone()))
        })
        .expect("an item for someone in the squad");
    g.e.state.cycle.stash(&id);
    (m, id)
}

#[test]
fn taking_the_moth_off_on_a_trip_waits_for_home() {
    let mut g = game();
    let hp =
        g.e.state
            .cycle
            .squad(g.squad)
            .unwrap()
            .trip
            .as_ref()
            .unwrap()
            .hp[&g.moth]
            .clone();
    g.e.command(&Command::Equip {
        op: g.host,
        item: None,
    })
    .unwrap();
    assert_eq!(
        refits(&g),
        vec![HeldRefit::Equip {
            host: g.host,
            item: None
        }]
    );
    unmoved(&g);
    // The next trip's preview goes without it; the trip under way still has it.
    let anchors = g.e.state.cycle.squad(g.squad).unwrap().anchors.clone();
    let p = idle_engine::mech::preview::sortie(&g.e.state, g.squad, &anchors, true);
    assert!(!p.trip.expect("a next trip").hp.contains_key(&g.moth));
    unmoved(&g);
    back(&mut g);
    assert_eq!(post(&g, g.moth), Post::Idle, "on the bench once home");
    assert!(refits(&g).is_empty());
    // Its wounds from the trip are written back once, before it comes off.
    assert_eq!(
        g.e.state.op(g.moth).unwrap().fighter().damage,
        hp.damage,
        "the trip's wounds"
    );
    assert!(keys(&g).iter().any(|k| k == "event.refit.off"));
}

#[test]
fn another_item_and_another_host_wait_too_and_go_in_order() {
    let mut g = game();
    let (m, item) = item_for_member(&mut g);
    // Another member out with the squad whose slot takes the moth (tried on a copy).
    let other =
        g.e.state
            .cycle
            .members(g.squad)
            .filter(|x| *x != g.host && *x != m)
            .find(|x| g.e.state.scratch().cycle.ride(*x, g.moth).is_ok())
            .expect("someone else to carry the moth");
    g.e.command(&Command::Equip {
        op: m,
        item: Some(item.clone()),
    })
    .unwrap();
    g.e.command(&Command::Fit {
        host: other,
        op: g.moth,
    })
    .unwrap();
    assert_eq!(refits(&g).len(), 2);
    unmoved(&g);
    assert!(
        g.e.state.cycle.stashed(&item).is_some(),
        "still in the stash"
    );
    let cy = &g.e.state.cycle;
    assert!(
        cy.worn(cy.operative(m).unwrap()).is_none(),
        "nothing on yet"
    );
    let e2 = Engine::load(&g.e.save()).unwrap();
    assert_eq!(
        e2.state.cycle.squad(g.squad).unwrap().refits,
        refits(&g),
        "kept in the save"
    );
    back(&mut g);
    let cy = &g.e.state.cycle;
    let worn = cy.worn(cy.operative(m).unwrap()).unwrap();
    assert_eq!(cy.def_of(worn), item, "the item went on");
    assert_eq!(
        post(&g, g.moth),
        Post::Fitted { host: other },
        "the moth changed hosts"
    );
    assert!(cy.worn(cy.operative(g.host).unwrap()).is_none());
    assert!(refits(&g).is_empty());
    let k = keys(&g);
    assert!(k.iter().any(|x| x == "event.refit.equip"));
    assert!(k.iter().any(|x| x == "event.refit.fit"));
}

#[test]
fn a_save_and_load_while_it_waits_changes_nothing() {
    let mut a = game();
    a.e.command(&Command::Equip {
        op: a.host,
        item: None,
    })
    .unwrap();
    let mut b = game();
    b.e = Engine::load(&a.e.save()).unwrap();
    back(&mut a);
    back(&mut b);
    assert_eq!(a.e.save(), b.e.save());
}

#[test]
fn asking_for_what_it_carries_now_calls_it_off() {
    let mut g = game();
    g.e.command(&Command::Equip {
        op: g.host,
        item: None,
    })
    .unwrap();
    assert_eq!(refits(&g).len(), 1);
    g.e.command(&Command::Fit {
        host: g.host,
        op: g.moth,
    })
    .unwrap();
    assert!(refits(&g).is_empty(), "the moth stays: nothing held");
    back(&mut g);
    assert_eq!(post(&g, g.moth), Post::Fitted { host: g.host });
}

#[test]
fn what_can_no_longer_be_done_is_dropped_and_said() {
    let mut g = game();
    let (m, item) = item_for_member(&mut g);
    g.e.command(&Command::Equip {
        op: m,
        item: Some(item.clone()),
    })
    .unwrap();
    // The item leaves the stash before the squad is back.
    assert!(g.e.state.cycle.unstash(&item));
    back(&mut g);
    let cy = &g.e.state.cycle;
    assert!(
        cy.worn(cy.operative(m).unwrap()).is_none(),
        "kept as it was"
    );
    assert!(refits(&g).is_empty());
    assert!(keys(&g).iter().any(|k| k == "event.refit.dropped"));
}

#[test]
fn something_that_would_not_fit_is_refused_at_once() {
    let mut g = game();
    // The host is not something that can be fitted.
    assert!(g
        .e
        .command(&Command::Fit {
            host: g.moth,
            op: g.host
        })
        .is_err());
    assert!(refits(&g).is_empty());
    unmoved(&g);
}
