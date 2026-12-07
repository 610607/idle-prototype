//! 空间上的给出（docs/design-v2-tag-flow-impl.md 第 6 节）：叠加层里两座只为这个测试写的建筑，
//! 引擎里没有点它们的名字。
//!
//! - `warm_post`：几格之内（`{"space": {"within": 1}}`）给 1 层固守：守它一格之内的格子时，每个
//!   上场的守军开场带着；再远就没有。
//! - `sign_post`：自己不是集市，却把“集市”给邻格（`{"space": "adjacent"}`）：挨着它的工坊按
//!   反应表的 `works_by_market` 多产。
//! - `toll_post`：自己什么也不是，却把“守备”给路过的（`{"space": "passing"}`）：路过它的小队碰上
//!   反应表的守备路过行（`pass_guard`）；一趟里同一标签只碰一座。
//!
//! - `test_lamp`：几格之内给地块标签“点亮”：一格之内的格子带着，条件式（`Qty::Plot`）读得到；
//!   拆了、地不是我们的了，就没有。
//!
//! This file is its own test program, so the overlay touches no other test.

use idle_engine::client::api::Engine;
use idle_engine::data::{self, board, content, Tag};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle::report::BattleKind;
use idle_engine::mech::field::{self, Occasion};
use idle_engine::mech::intent::Command;
use idle_engine::mech::state::Terrain;
use idle_engine::mech::{economy, reactions};

const T0: i64 = 1_760_000_000;

/// A started game with two owned, held city tiles next to each other (`a` next to `b`) and a third
/// two steps from `a`.
fn setup() -> (Engine, Cell, Cell, Cell) {
    let _ = data::overlay(include_str!("overlay/space.json"));
    let mut e = Engine::new(3, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let cy = &mut e.state.cycle;
    let city = |i: Cell| cy.tile_opt(i).is_some_and(|t| t.terrain == Terrain::City);
    let (a, b, far) = (0..cy.tile_count() as Cell)
        .filter(|&a| city(a))
        .find_map(|a| {
            let b = board::neighbors(a).find(|&b| city(b))?;
            let far = (0..cy.tile_count() as Cell)
                .find(|&f| city(f) && board::manhattan(a, f) == 2 && board::manhattan(b, f) >= 2)?;
            Some((a, b, far))
        })
        .expect("three city tiles");
    for i in [a, b, far] {
        cy.annex(i);
        cy.tile_mut(i).warden = 100;
        cy.tile_mut(i).set_revealed(true);
    }
    (e, a, b, far)
}

/// The start tags of the first defender of a surge on `tile`.
fn opening(e: &Engine, tile: Cell) -> Vec<(Tag, i32)> {
    let calc = economy::calc(&e.state);
    let occasion = Occasion::Defence {
        tile,
        kind: BattleKind::Surge,
        calc: &calc,
    };
    let (ours, _) = field::defenders(&e.state, &calc, tile, None);
    let input = field::stage(&e.state, &occasion, ours, vec![], false);
    input
        .allies
        .iter()
        .find(|u| !u.support())
        .map(|u| u.start_tags.clone())
        .unwrap_or_default()
}

#[test]
fn within_reach_every_defender_gets_what_is_given() {
    let (mut e, a, b, far) = setup();
    let fortify = Tag::named("fortify").unwrap();
    let before = |e: &Engine, t| opening(e, t).iter().filter(|(x, _)| *x == fortify).count();
    let (at_a, at_b, at_far) = (before(&e, a), before(&e, b), before(&e, far));
    e.state.cycle.build(a, "warm_post");
    assert_eq!(before(&e, b), at_b + 1, "one step away: given");
    assert_eq!(before(&e, a), at_a + 1, "on its own tile too");
    assert_eq!(before(&e, far), at_far, "two steps away: nothing");
}

#[test]
fn a_tag_given_next_door_is_read_by_the_neighbours_output() {
    let (mut e, a, b, _) = setup();
    let market = Tag::named("market").unwrap();
    let cy = &mut e.state.cycle;
    cy.build(b, "workshop");
    let def = content().facility("workshop").unwrap();
    assert!(reactions::links(cy, b, def).iter().all(|l| l.tag != market));
    cy.build(a, "sign_post");
    let links = reactions::links(cy, b, def);
    assert!(
        links
            .iter()
            .any(|l| l.tag == market && l.near == a && l.output_bp > 0),
        "{links:?}"
    );
}

#[test]
fn what_is_given_to_those_passing_is_met_once_a_trip() {
    let (mut e, a, b, _) = setup();
    let cy = &mut e.state.cycle;
    let guard = Tag::named("guard").unwrap();
    let met = |cy: &idle_engine::mech::state::Cycle, t: Cell| {
        reactions::pass_rows(cy, t)
            .filter(|r| matches!(&r.row, idle_engine::data::ReactionRow::Pass(p) if p.tag == guard))
            .count()
    };
    assert_eq!(met(cy, a), 0);
    cy.build(a, "toll_post");
    cy.build(b, "toll_post");
    assert_eq!(met(cy, a), 1, "it gives guard to those passing");
    // Two of them on one route: the row goes off once, at the first walked to (same level).
    let fired: Vec<Cell> = reactions::passes(cy, &[a, b])
        .into_iter()
        .filter(
            |(_, r)| matches!(&r.row, idle_engine::data::ReactionRow::Pass(p) if p.tag == guard),
        )
        .map(|(t, _)| t)
        .collect();
    assert_eq!(fired, vec![a]);
}

#[test]
fn a_plot_mark_given_around_is_there_while_the_building_stands() {
    let (mut e, a, b, far) = setup();
    let lit = |e: &Engine, t: Cell| {
        let c: idle_engine::data::condition::Condition = serde_json::from_value(
            serde_json::json!({"read": "plot", "tile": t, "id": "lit", "at_least": 1}),
        )
        .unwrap();
        idle_engine::mech::measure::holds(&e.state, &c)
    };
    assert!(!lit(&e, b));
    e.state.cycle.build(a, "test_lamp");
    assert!(lit(&e, a) && lit(&e, b), "its tile and the next");
    assert!(!lit(&e, far), "two steps away");
    let marks = e.state.cycle.given_marks(b);
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0], ("lit", a));
    // The view says so, with who gives it.
    let v = e.view();
    assert_eq!(v.tiles[b as usize].given_marks.len(), 1);
    assert_eq!(v.tiles[b as usize].given_marks[0].from_tile, a);
    // Not ours any more: it gives nothing; pulled down: nothing either.
    e.state.cycle.cede(a);
    assert!(!lit(&e, b));
    e.state.cycle.annex(a);
    assert!(lit(&e, b));
    e.state.cycle.raze(a);
    assert!(!lit(&e, b));
}
