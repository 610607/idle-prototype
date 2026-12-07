//! 范围光环读的一方（#99，docs/content-patterns.md“范围光环”）：反应表的守城行读被打的那一格带
//! 的地块标签（`DefendRow::mark`）。正式内容里有两行：
//!
//! - 带“警戒”的格子（瞭望点几格之内给）来潮时，守军开场多一层固守；
//! - 带“点亮”的格子（路灯几格之内给）来潮弱一些（`modify surge`）。
//!
//! 测试按数据找行和给它的建筑（不点名字），只用正式内容，不用叠加层。

use idle_engine::data::{board, content, DefendTo, Occasion, ReactionDef, ReactionRow};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle::report::{BattleKind, Source};
use idle_engine::mech::state::{GameState, Terrain};
use idle_engine::mech::{defense, economy, field, sim};

/// Two owned, held city tiles next to each other in one district: `a` (to build on) and `b` (a
/// border tile a surge reaches).
fn setup() -> (GameState, Cell, Cell) {
    let mut s = sim::new_game(2, 1_000_000_000 - 1_000_000_000 % 3600, "test");
    sim::choose_map(&mut s, 0).unwrap();
    let cy = &s.cycle;
    let (a, b) = cy
        .districts()
        .flat_map(|d| cy.district_tiles(d.id).map(move |t| (d.id, t)))
        .filter(|(_, t)| cy.tile(*t).terrain == Terrain::City)
        .flat_map(|(d, t)| {
            board::neighbors(t)
                .filter(move |n| {
                    cy.district_of(*n) == Some(d)
                        && cy.tile(*n).terrain == Terrain::City
                        && !cy.tile(*n).waves.is_empty()
                })
                .map(move |n| (t, n))
        })
        .next()
        .unwrap();
    let d = s.cycle.district_of(a).unwrap();
    for t in [a, b] {
        s.cycle.annex(t);
        s.cycle.tile_mut(t).warden = 100;
        s.cycle.tile_mut(t).set_revealed(true);
        s.cycle.set_former(t, None);
    }
    s.cycle.district_mut(d).population = 20;
    (s, a, b)
}

/// The defend row reading a plot mark that `pick` likes, and a facility that gives that mark
/// within one step (so built on `a` it reaches `b`).
fn row_and_giver(
    pick: impl Fn(&idle_engine::data::DefendRow) -> bool,
) -> (&'static ReactionDef, String) {
    let row = content()
        .rows(Occasion::Defend)
        .find(|r| matches!(&r.row, ReactionRow::Defend(p) if p.mark.is_some() && pick(p)))
        .expect("a defend row reading a plot mark");
    let ReactionRow::Defend(p) = &row.row else {
        unreachable!()
    };
    let mark = p.mark.clone().unwrap();
    let giver = content()
        .facilities
        .iter()
        .find(|f| {
            content()
                .def(&f.id)
                .and_then(|d| d.gives_around(&mark))
                .is_some_and(|n| n >= 1)
        })
        .expect("a building that gives the mark around")
        .id
        .clone();
    (row, giver)
}

fn surge(s: &GameState, b: Cell) -> defense::SurgeSetup {
    let calc = economy::calc(s);
    defense::surge_setup(s, &calc, b, None, BattleKind::Surge).expect("a surge reaches b")
}

/// The preview of a surge (`field::surge`, what the clients show) fights the same battle as the
/// surge itself (`surge_setup`, what `resolve_surge` fights).
fn preview_is_the_fight(s: &GameState, b: Cell) {
    let mut input = surge(s, b).input;
    input.record = true;
    let fought = idle_engine::mech::battle::simulate(&input);
    let (preview, _) = field::surge(s, b, None, true).unwrap();
    assert_eq!(
        serde_json::to_string(&fought).unwrap(),
        serde_json::to_string(&preview).unwrap()
    );
}

#[test]
fn a_watched_tile_gives_its_defenders_a_stack_more() {
    let (row, giver) = row_and_giver(|p| p.give.is_some_and(|g| g.to == DefendTo::Defenders));
    let gift = match &row.row {
        ReactionRow::Defend(p) => p.give.unwrap(),
        _ => unreachable!(),
    };
    let (mut s, a, b) = setup();
    let from_it = |setup: &defense::SurgeSetup| {
        setup
            .input
            .scene
            .iter()
            .filter(|(src, _)| *src == Source::building(&giver))
            .count()
    };
    // Not watched: no such row, nothing from it.
    let bare = surge(&s, b);
    assert!(bare.muster.iter().all(|m| m.row.id != row.id));
    assert_eq!(from_it(&bare), 0);
    // Watched: the row enters once, on the giver's name, and opens the fight on the defenders.
    s.cycle.build(a, &giver);
    let mark = match &row.row {
        ReactionRow::Defend(p) => p.mark.clone().unwrap(),
        _ => unreachable!(),
    };
    assert!(s.cycle.has_mark(b, &mark));
    let watched = surge(&s, b);
    let entered: Vec<_> = watched
        .muster
        .iter()
        .filter(|m| m.row.id == row.id)
        .collect();
    assert_eq!(entered.len(), 1);
    assert_eq!(
        (entered[0].tile, entered[0].facility.id.as_str()),
        (a, giver.as_str())
    );
    assert!(from_it(&watched) >= 1);
    let mut input = watched.input.clone();
    input.record = true;
    let r = idle_engine::mech::battle::simulate(&input);
    assert!(
        r.log
            .iter()
            .any(|l| l.source.as_deref() == Some(&format!("fac:{giver}"))
                && l.tags.contains(&gift.tag)),
        "the defenders open with {gift:?} from {giver}"
    );
    preview_is_the_fight(&s, b);
    // The view says so: on the struck tile, the row in who enters; on the mark, what it does.
    // Pulled down: gone again.
    s.cycle.raze(a);
    let after = surge(&s, b);
    assert!(after.muster.iter().all(|m| m.row.id != row.id));
    assert_eq!(from_it(&after), 0);
}

#[test]
fn a_lit_tile_takes_a_weaker_surge_until_the_lamp_goes() {
    let (row, giver) = row_and_giver(|p| p.surge_bp() < 0);
    let bp = match &row.row {
        ReactionRow::Defend(p) => p.surge_bp(),
        _ => unreachable!(),
    };
    let (mut s, a, b) = setup();
    let hp = |setup: &defense::SurgeSetup| -> Vec<i32> {
        setup
            .input
            .waves
            .iter()
            .flatten()
            .map(|u| u.max_hp)
            .collect()
    };
    let dark = hp(&surge(&s, b));
    assert!(!dark.is_empty());
    s.cycle.build(a, &giver);
    let lit = surge(&s, b);
    assert!(lit.muster.iter().any(|m| m.row.id == row.id && m.tile == a));
    let lit_hp = hp(&lit);
    assert_eq!(dark.len(), lit_hp.len());
    assert!(
        dark.iter().zip(&lit_hp).all(|(d, l)| l <= d)
            && dark.iter().zip(&lit_hp).any(|(d, l)| l < d),
        "{bp} bp weaker: {dark:?} → {lit_hp:?}"
    );
    preview_is_the_fight(&s, b);
    // Pulled down: as strong as before.
    s.cycle.raze(a);
    assert_eq!(hp(&surge(&s, b)), dark);
}

#[test]
fn the_view_shows_what_a_mark_does() {
    let (row, giver) = row_and_giver(|_| true);
    let (mut s, a, b) = setup();
    s.cycle.build(a, &giver);
    let mut e = idle_engine::client::api::Engine::from_state(s);
    let v = e.view();
    let tile = &v.tiles[b as usize];
    assert!(tile
        .given_marks
        .iter()
        .any(|m| m.rows.iter().any(|r| r.id == row.id)));
}

#[test]
fn a_plot_mark_defend_row_has_no_origin_tag_ref() {
    let (row, giver) = row_and_giver(|p| p.give.is_some_and(|g| g.to == DefendTo::Defenders));
    let (mut s, a, b) = setup();
    s.cycle.build(a, &giver);
    let mut e = idle_engine::client::api::Engine::from_state(s);
    let view: serde_json::Value = serde_json::from_str(&e.view_json()).unwrap();
    let marks = view["tiles"][b as usize]["given_marks"].as_array().unwrap();
    let observed = marks
        .iter()
        .filter_map(|m| m["rows"].as_array())
        .flatten()
        .find(|r| r["id"] == row.id)
        .unwrap();
    assert!(observed["mark"].is_string());
    assert!(observed.get("tag").is_none());
    assert!(observed.get("tag_ref").is_none());
}
