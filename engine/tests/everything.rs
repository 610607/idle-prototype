//! No "this was not expected here" (docs/design-v2-refactor.md, “没有特例”怎么查): every
//! definition that declares it can fight is put in a fight, on either side; every definition
//! that declares it can be placed as a building is put on a tile and the game runs on. Nothing
//! may panic, whatever the thing is (an operative's class, an enemy, a militia unit, a building
//! that only supports).

use idle_engine::client::api::Engine;
use idle_engine::data::content;
use idle_engine::data::defs::cat;
use idle_engine::mech::attrs::Scene;
use idle_engine::mech::battle;
use idle_engine::mech::battle::report::{BattleInput, BattleKind, UnitSpec};
use idle_engine::mech::defense;
use idle_engine::mech::economy;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Built;
use idle_engine::mech::state::Terrain;

const T0: i64 = 1_760_000_000;

fn fight(allies: Vec<UnitSpec>, foes: Vec<UnitSpec>, defense: bool) -> u32 {
    battle::simulate(&BattleInput {
        kind: if defense {
            BattleKind::Surge
        } else {
            BattleKind::Route
        },
        allies,
        waves: vec![foes],
        ally_tags: vec![],
        enemy_tags: vec![],
        scene: vec![],
        setting: if defense {
            idle_engine::mech::battle::report::Setting::defence(vec![])
        } else {
            Default::default()
        },
        record: true,
    })
    .rounds
}

#[test]
fn everything_that_can_fight_fights() {
    // 足迹核对开着跑（#215）：每一步写的量都要在它登记的足迹里。
    let (_, audit) = battle::audit_footprints(fight_everything);
    assert!(
        audit.misses.is_empty(),
        "steps wrote what their footprint (data/footprint.rs) does not declare:\n{}",
        audit.misses.join("\n")
    );
    for (verb, steps, wrote) in &audit.seen {
        eprintln!("footprint: {verb} ran {steps} steps, wrote {wrote:?}");
    }
}

fn fight_everything() {
    let c = content();
    let fighters: Vec<&str> = c
        .defs
        .values()
        .filter(|d| d.fighter.is_some())
        .map(|d| d.id.as_str())
        .collect();
    assert!(fighters.len() > 10, "classes, enemies, defenders, fixtures");
    // Whether it stands on the field or only supports is the side's to say (where it comes
    // from), not the definition's: everything is tried both ways.
    let unit = |id: &str, support: bool| {
        let scene = Scene {
            support,
            ..Scene::bare()
        };
        defense::defender_unit(id, id, &scene)
    };
    let enemy = c.enemies.keys().next().unwrap();
    let mut fought = 0;
    for id in &fighters {
        for support in [false, true] {
            for defending in [false, true] {
                // On our side: alone if it stands on the field, beside a militia unit if it only
                // supports.
                let mut ours = vec![unit(id, support)];
                if support {
                    ours.push(defense::militia_unit(4, 0));
                }
                fought += fight(
                    ours,
                    vec![idle_engine::mech::unit::enemy_spec(enemy, 1, 10_000)],
                    defending,
                );
                // On the other side, whatever it is.
                let mut theirs = vec![unit(id, support)];
                if support {
                    theirs.push(idle_engine::mech::unit::enemy_spec(enemy, 1, 10_000));
                }
                fought += fight(vec![defense::militia_unit(4, 0)], theirs, defending);
            }
        }
        // Against itself.
        fight(vec![unit(id, false)], vec![unit(id, false)], false);
    }
    assert!(fought > 0, "fights took place");
}

#[test]
fn everything_that_can_be_placed_is_placed() {
    let c = content();
    let buildings: Vec<&str> = c
        .defs
        .values()
        .filter(|d| {
            d.placeable
                .as_ref()
                .is_some_and(|p| p.slot == cat::BUILDING)
        })
        .map(|d| d.id.as_str())
        .collect();
    assert!(buildings.len() > 5, "the facilities and housing");
    for id in buildings {
        let mut e = Engine::new(3, T0, "test");
        e.command(&Command::ChooseMap { index: 0 }).unwrap();
        let cy = &mut e.state.cycle;
        let tile = cy
            .tiles()
            .find(|(_, t)| t.terrain == Terrain::City)
            .map(|(i, _)| i)
            .expect("a city tile");
        cy.annex(tile);
        cy.tile_mut(tile).warden = 100;
        cy.build(tile, id);
        assert_ne!(cy.building(tile), Built::Empty, "{id} stands on the tile");
        cy.tile_mut(tile).staff = 1;
        let _ = economy::calc(&e.state);
        // A surge on that tile, with the building standing there.
        let _ = e.preview_surge(tile, None);
        // And the game goes on around it.
        e.advance(T0 + 6 * 3600);
        let _ = e.view_json();
    }
}
