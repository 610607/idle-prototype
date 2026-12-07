//! The container operations behind "equip, send out, build, garrison"
//! (docs/design-v2-refactor.md, C 段): one `fits` / `place` / `swap` for all of them.

use idle_engine::client::api::Engine;
use idle_engine::data::hooks;
use idle_engine::data::Row;
use idle_engine::kernel::entity::{EntityId, Place};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query;
use idle_engine::mech::query::{Built, Post};
use idle_engine::mech::state::Terrain;
use idle_engine::mech::unit;

const T0: i64 = 1_760_000_000;

fn started(seed: u64) -> Engine {
    let mut e = Engine::new(seed, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    e
}

/// Two city tiles, owned and held, the first with a clinic and the second with housing.
fn plots(e: &mut Engine) -> (Cell, Cell) {
    let cy = &mut e.state.cycle;
    let city: Vec<Cell> = cy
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

/// A tile is owned exactly when it carries the mark, that survives a save, every tile stands in
/// its district's container (or on the map) and every district in the faction's territory.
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
        for t in back.district_tiles(d.id) {
            assert_eq!(back.district_of(t), Some(d.id));
        }
    }
    // Each district stands in the territory and holds its tiles; a tile in no district is on the
    // map; whether a tile is ours is its mark, wherever it stands.
    use idle_engine::mech::query::MAP;
    for d in back.districts() {
        let zone = back.entities.container(d.zone).unwrap();
        let owner = zone.owner.unwrap();
        assert_eq!(
            back.entities.get(owner).unwrap().at.unwrap().container,
            LAND
        );
    }
    for i in 0..back.tile_count() as Cell {
        let at = back
            .entities
            .get(idle_engine::kernel::entity::EntityId(
                idle_engine::mech::query::TILE_BASE + i as u32,
            ))
            .unwrap()
            .at
            .unwrap();
        assert_eq!(
            back.district_of(i).is_none(),
            at.container == MAP,
            "tile {i}"
        );
    }
    assert!(
        !back.is_owned(a) && back.district_of(a).is_some(),
        "given up, still in its district"
    );
    let zoned: usize = back
        .districts()
        .map(|d| back.district_tiles(d.id).count())
        .sum();
    let listed = (0..back.tile_count() as Cell)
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

/// A squad's lineup is six places, two rows by three columns (`slot = column × 2 + row`).
#[test]
fn a_lineup_has_six_places_and_one_column_holds_two() {
    let mut e = started(3);
    let cy = &mut e.state.cycle;
    let squad = cy.squad_ids()[0];
    let lineup = cy.squad(squad).unwrap().lineup;
    let members: Vec<u32> = cy.members(squad).collect();
    assert_eq!(members.len(), 3, "the starting squad has three members");
    // As enlisted: one column each, in lineup order.
    let columns: Vec<Option<u16>> = members
        .iter()
        .map(|m| cy.column(cy.operative(*m).unwrap()))
        .collect();
    assert_eq!(columns, vec![Some(0), Some(1), Some(2)]);
    // A battle unit made from where it stands carries that column.
    let unit = unit::fielded(cy, cy.operative(members[2]).unwrap());
    assert_eq!(unit.column, Some(2));
    // The first two stand one behind the other in the first column.
    let (a, b) = (members[0], members[1]);
    let front = query::cell(Row::Front, 0).unwrap();
    let back = query::cell(Row::Back, 0).unwrap();
    let to = |slot| Place {
        container: lineup,
        slot: Some(slot),
    };
    assert!(cy.place(EntityId(a), to(front)));
    assert!(
        cy.place(EntityId(b), to(back)),
        "front and back of one column"
    );
    let (oa, ob) = (cy.operative(a).unwrap(), cy.operative(b).unwrap());
    assert_eq!(
        (cy.row(oa), cy.row(ob)),
        (Some(Row::Front), Some(Row::Back))
    );
    assert!(cy.same_column(oa, ob) && cy.adjacent(oa, ob));
    let oc = cy.operative(members[2]).unwrap();
    assert!(!cy.same_column(oa, oc));
    // There is no seventh place.
    assert!(!cy.place(EntityId(members[2]), to(6)));
    assert_eq!(cy.column(cy.operative(members[2]).unwrap()), Some(2));
}

/// Enlisting after someone left: nobody moves; the newcomer takes its class's row, past whoever
/// stands in that row already, or the first free place of that row when there is none past them.
#[test]
fn enlisting_into_a_lineup_with_a_gap_moves_nobody() {
    let mut e = started(3);
    let cy = &mut e.state.cycle;
    let squad = cy.squad_ids()[0];
    let before = cy.spots(squad);
    let first = before[0];
    cy.bench(first.op);
    let rest: Vec<_> = cy.spots(squad);
    assert_eq!(rest, before[1..].to_vec(), "the others keep their places");
    cy.enlist(squad, first.op);
    let now = cy.spots(squad);
    assert_eq!(&now[1..], &before[1..]);
    let o = cy.operative(first.op).unwrap();
    assert_eq!(
        cy.row(o),
        Some(cy.default_row(first.op)),
        "back in its class's row"
    );
    // A default slot: past the row's last column, else the first free one, else the other row.
    let s = |r, c| query::cell(r, c).unwrap();
    assert_eq!(query::default_slot(&[], Row::Back), Some(s(Row::Back, 0)));
    assert_eq!(
        query::default_slot(&[s(Row::Front, 1)], Row::Back),
        Some(s(Row::Back, 2))
    );
    assert_eq!(
        query::default_slot(&[s(Row::Front, 2)], Row::Front),
        Some(s(Row::Front, 0))
    );
    let front = [s(Row::Front, 0), s(Row::Front, 1), s(Row::Front, 2)];
    assert_eq!(
        query::default_slot(&front, Row::Front),
        Some(s(Row::Back, 0))
    );
}

/// 摆位置 at home, and 换人 keeping the places of whoever stays.
#[test]
fn arranging_moves_or_swaps_and_a_new_lineup_keeps_places() {
    use idle_engine::mech::squads::{arrange, set_squad};
    let mut e = started(3);
    let squad = e.state.cycle.squad_ids()[0];
    let before = e.state.cycle.spots(squad);
    let (a, b) = (before[0], before[1]);
    // Into an empty place: only `a` moves.
    let empty = (0..6u16)
        .find(|k| !before.iter().any(|s| s.slot == *k))
        .unwrap();
    arrange(&mut e.state, squad, a.op, empty).unwrap();
    let cy = &e.state.cycle;
    assert_eq!(cy.cell(cy.operative(a.op).unwrap()), Some(empty));
    // Onto someone: the two change places.
    arrange(&mut e.state, squad, a.op, b.slot).unwrap();
    let cy = &e.state.cycle;
    assert_eq!(cy.cell(cy.operative(a.op).unwrap()), Some(b.slot));
    assert_eq!(cy.cell(cy.operative(b.op).unwrap()), Some(empty));
    assert!(
        arrange(&mut e.state, squad, a.op, 6).is_err(),
        "no seventh place"
    );
    let bench = e.state.cycle.idle_operatives().next().map(|o| o.id.0);
    if let Some(x) = bench {
        assert!(arrange(&mut e.state, squad, x, 0).is_err(), "not a member");
    }
    // A new lineup: whoever stays keeps their place.
    let placed = e.state.cycle.spots(squad);
    let stay: Vec<u32> = placed.iter().map(|s| s.op).take(2).collect();
    set_squad(&mut e.state, squad, &stay).unwrap();
    let now = e.state.cycle.spots(squad);
    assert_eq!(now.len(), 2);
    for s in &now {
        assert!(placed.contains(s), "{s:?} kept its place");
    }
}

/// 地块标签：占领和迷雾是格子上按位存的标签，存档里写名字，读回来一样；名字和位对得上登记表。
#[test]
fn plot_marks_are_named_bits_that_survive_a_save() {
    use idle_engine::data::hooks;
    use idle_engine::mech::state::{Mark, Marks};
    assert_eq!(Mark::OWNED.name(), hooks::PLOT_OWNED);
    assert_eq!(Mark::FOG.name(), hooks::PLOT_FOG);
    let mut e = started(3);
    let (a, _) = plots(&mut e);
    let cy = &mut e.state.cycle;
    let far = cy
        .tiles()
        .find(|(_, t)| !t.revealed())
        .map(|(i, _)| i)
        .expect("a tile under fog");
    assert!(cy.is_owned(a));
    let json = serde_json::to_value(cy.tile(far)).unwrap();
    assert_eq!(json["marks"], serde_json::json!([hooks::PLOT_FOG]));
    cy.tile_mut(far).set_revealed(true);
    let back: Marks =
        serde_json::from_value(serde_json::to_value(cy.tile(a).marks).unwrap()).unwrap();
    assert_eq!(back, cy.tile(a).marks);
    assert!(cy.tile(far).revealed());
}
