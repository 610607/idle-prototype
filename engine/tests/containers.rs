//! The container operations behind "equip, send out, build, garrison"
//! (docs/design-v2-refactor.md, C 段): one `fits` / `place` / `swap` for all of them.

use idle_engine::client::api::Engine;
use idle_engine::data::hooks;
use idle_engine::kernel::entity::EntityId;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::{Built, Post};
use idle_engine::mech::state::Terrain;

const T0: i64 = 1_760_000_000;

fn started(seed: u64) -> Engine {
    let mut e = Engine::new(seed, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    e
}

/// Two city tiles, owned and held, the first with a clinic and the second with housing.
fn plots(e: &mut Engine) -> (u16, u16) {
    let cy = &mut e.state.cycle;
    let city: Vec<u16> = cy
        .tiles()
        .filter(|(_, t)| t.terrain == Terrain::City)
        .map(|(i, _)| i)
        .take(2)
        .collect();
    for i in &city {
        cy.annex(*i);
        let t = cy.tile_mut(*i);
        t.warden = 100;
    }
    cy.build(city[0], "clinic");
    cy.build(city[1], hooks::HOUSING);
    (city[0], city[1])
}

#[test]
fn a_building_can_be_packed_up_and_set_down() {
    let mut e = started(3);
    let (a, b) = plots(&mut e);
    let cy = &mut e.state.cycle;
    let clinic = cy.pack_up(a).expect("a building in use");
    assert_eq!(cy.building(a), Built::Empty);
    assert_eq!(cy.depot().collect::<Vec<_>>(), vec![(clinic, "clinic")]);
    // A tile with a building in use has no room; an empty one takes it.
    assert!(!cy.set_down(clinic, b));
    assert_eq!(cy.building(b), Built::Housing);
    assert!(cy.set_down(clinic, a));
    assert_eq!(cy.building(a), Built::Facility("clinic"));
    assert_eq!(cy.depot().count(), 0);
    // The stash is for items: a packed building does not show up there.
    cy.pack_up(a);
    assert_eq!(cy.inventory_len(), 0);
}

#[test]
fn an_abandoned_tile_keeps_its_building_out_of_use() {
    let mut e = started(3);
    let (a, _) = plots(&mut e);
    let cy = &mut e.state.cycle;
    cy.mothball(a);
    assert_eq!(cy.building(a), Built::Empty);
    assert_eq!(cy.frozen(a), Some(Built::Facility("clinic")));
    assert!(cy.reopen(a));
    assert_eq!(cy.building(a), Built::Facility("clinic"));
    assert_eq!(cy.frozen(a), None);
    assert!(!cy.reopen(a));
}

#[test]
fn people_and_buildings_do_not_fit_each_others_places() {
    let mut e = started(3);
    let (a, b) = plots(&mut e);
    let sq = e.state.cycle.squad_at(0).id;
    let ops: Vec<u32> = e.state.cycle.members(sq).collect();
    e.command(&Command::Garrison {
        op: ops[0],
        tile: Some(b),
    })
    .unwrap();
    let cy = &mut e.state.cycle;
    let guard = cy.operative(ops[0]).unwrap();
    assert_eq!(cy.post(guard), Post::Garrison { tile: b });
    assert_eq!(cy.garrison_on(b), Some(ops[0]));
    let clinic = cy.pack_up(a).unwrap();
    cy.set_down(clinic, a);
    // An operative is not a building and a building does not fight: neither swap goes through,
    // and nothing has moved.
    assert!(!cy.swap(EntityId(ops[0]), clinic));
    assert!(!cy.swap(EntityId(ops[1]), clinic));
    assert_eq!(cy.building(a), Built::Facility("clinic"));
    assert_eq!(cy.garrison_on(b), Some(ops[0]));
    assert_eq!(cy.members(sq).collect::<Vec<_>>(), ops[1..].to_vec());
    // Two operatives do swap: the garrison and a squad member trade places.
    assert!(cy.swap(EntityId(ops[0]), EntityId(ops[1])));
    assert_eq!(cy.garrison_on(b), Some(ops[1]));
    let mut now: Vec<u32> = cy.members(sq).collect();
    now.sort();
    let mut want = vec![ops[0]];
    want.extend(&ops[2..]);
    want.sort();
    assert_eq!(now, want);
}

/// C4: a tile is owned exactly when it is in the faction's territory, the territory survives a
/// save, and every tile's district is read from the districts' own lists.
#[test]
fn territory_is_a_container_of_the_faction() {
    use idle_engine::data::board;
    use idle_engine::mech::query::{FACTION, LAND, SHELF};
    let mut e = started(3);
    let (a, b) = plots(&mut e);
    let cy = &mut e.state.cycle;
    for c in [LAND, SHELF] {
        assert_eq!(cy.entities.container(c).unwrap().owner, Some(FACTION));
    }
    let mut want = vec![board::hq(), a, b];
    want.sort();
    assert_eq!(cy.owned_tiles().collect::<Vec<_>>(), want);
    cy.cede(a);
    assert!(!cy.is_owned(a) && cy.is_owned(b));
    cy.tile_mut(b).warden = 0;
    assert!(cy.is_alert(b) && !cy.is_alert(a));

    let back: idle_engine::mech::state::Cycle =
        serde_json::from_str(&serde_json::to_string(&*cy).unwrap()).unwrap();
    assert_eq!(
        back.owned_tiles().collect::<Vec<_>>(),
        cy.owned_tiles().collect::<Vec<_>>()
    );
    for d in back.districts() {
        for &t in &d.tiles {
            assert_eq!(back.district_of(t), Some(d.id));
        }
    }
    let zoned: usize = back.districts().map(|d| d.tiles.len()).sum();
    let listed = (0..back.tile_count() as u16)
        .filter(|i| back.district_of(*i).is_some())
        .count();
    assert_eq!(zoned, listed);
}

#[test]
fn gear_is_allocated_on_first_equip_and_failed_swaps_leave_the_store_intact() {
    use idle_engine::client::api::Engine;
    use idle_engine::mech::intent::Command;
    use idle_engine::mech::query::STASH;
    let mut game = Engine::scene("workshop_stock", 1_700_000_000, "test").unwrap();
    let id = game.state.cycle.roster[0];
    let slot = |e: &Engine| e.state.op(id.0).unwrap().state.gear;
    let equip = |item: Option<&str>| Command::Equip {
        op: id.0,
        item: item.map(str::to_string),
    };
    assert!(slot(&game).is_none());
    game.command(&equip(None)).unwrap();
    assert!(slot(&game).is_none());
    let shield = game.state.cycle.stashed("riot_shield").unwrap();
    let ink = game.state.cycle.stashed("rift_ink").unwrap();

    // This host category cannot receive equipment. Check both a new slot and a replacement.
    let class = game.state.cycle.entities.get(id).unwrap().def.clone();
    for occupied in [false, true] {
        if occupied {
            game.command(&equip(Some("riot_shield"))).unwrap();
        }
        game.state.cycle.entities.get_mut(id).unwrap().def = "workshop".into();
        let before = game.save();
        assert!(game.command(&equip(Some("rift_ink"))).is_err());
        assert_eq!(game.save(), before);
        game.state.cycle.entities.get_mut(id).unwrap().def = class.clone();
    }
    let existing = slot(&game).unwrap();
    game = Engine::load(&game.save()).unwrap();
    game.command(&equip(Some("rift_ink"))).unwrap();
    assert_eq!(slot(&game), Some(existing));
    assert_eq!(
        game.state
            .cycle
            .entities
            .within(STASH)
            .next_back()
            .unwrap()
            .1,
        shield
    );
    assert_eq!(game.state.cycle.entities.in_slot(existing, 0), Some(ink));
    game.command(&equip(None)).unwrap();
    assert_eq!(slot(&game), Some(existing));
    assert_eq!(
        game.state
            .cycle
            .entities
            .within(STASH)
            .next_back()
            .unwrap()
            .1,
        ink
    );
}

#[test]
fn candidate_turnover_without_equipment_keeps_the_saved_container_table() {
    use idle_engine::client::api::Engine;
    use idle_engine::data::scene::{OpSpec, Patch};
    use idle_engine::mech::{intent::Command, scene};

    let mut game = Engine::scene("workshop_stock", 1_700_000_000, "test").unwrap();
    let containers =
        |e: &Engine| serde_json::to_value(&e.state.cycle.entities).unwrap()["containers"].clone();
    let before = containers(&game);
    let offer = Patch {
        candidates: vec![OpSpec {
            class: Some("medic".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    for hire in [false, true] {
        scene::apply(&mut game.state, &offer).unwrap();
        let (candidate, op) = game.state.cycle.candidate_ops().last().unwrap();
        let (candidate, id) = (candidate.id, op.id.0);
        assert!(op.state.gear.is_none());
        if hire {
            game.command(&Command::Hire { candidate }).unwrap();
            assert!(game.state.op(id).unwrap().state.gear.is_none());
            game.command(&Command::Retire { op: id }).unwrap();
        } else {
            game.command(&Command::Dismiss { candidate }).unwrap();
        }
        assert_eq!(containers(&game), before);
    }
}
