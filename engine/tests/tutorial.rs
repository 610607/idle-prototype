//! The tutorial map (`content/maps.json`, docs/design-v2-stage3.md S1 and S2): it loads in the
//! middle of the board with one operative, its first fight resolves in a few seconds, its economy
//! settles every few seconds at the map's multiplier, its gate holds a lone operative back but
//! not two, and random maps are untouched.

use idle_engine::client::api::Engine;
use idle_engine::client::view::Bounds;
use idle_engine::data::board;
use idle_engine::data::Row;
use idle_engine::data::{balance, content, hooks};
use idle_engine::kernel::rng::Rng;
use idle_engine::mech::battle;
use idle_engine::mech::battle::report::UnitSpec;
use idle_engine::mech::intent::Command;
use idle_engine::mech::operative::{self};
use idle_engine::mech::query::Built;
use idle_engine::mech::routes;
use idle_engine::mech::state::GameState;
use idle_engine::mech::unit;

const T0: i64 = 1_700_000_000;

#[test]
fn tile_actions_name_each_shortfall_in_preview_and_textui() {
    use idle_engine::client::textui;
    use idle_engine::data::{Res, Resources};
    use idle_engine::mech::{cost, layout};

    let mut e = Engine::scene("chapter3_eve", T0, "test").unwrap();
    let scrap = Res::get("scrap");
    let parts = Res::get("parts");
    let upgrade_tile = at("E9");
    let layout::Step::Ready(upgrade) = layout::next_level(&e.state.cycle, upgrade_tile) else {
        panic!("the old scrapyard should have an upgrade");
    };
    let claim_tile = at("J8");
    for i in board::neighbors(claim_tile) {
        e.state.cycle.cede(i);
    }
    e.state.cycle.tile_mut(claim_tile).warden = balance().warden_max;
    let claim_cost = cost::claim_price_at(&e.state, claim_tile);
    assert!(claim_cost[scrap] > cost::claim_price(&e.state)[scrap]);
    for (cmd, price, term_tile) in [
        (
            Command::Build {
                tile: at("F9"),
                facility: Some("clinic".into()),
            },
            cost::build_price(&e.state, "clinic").unwrap(),
            None,
        ),
        (
            Command::UpgradeBuilding { tile: upgrade_tile },
            upgrade,
            Some(upgrade_tile),
        ),
        (
            Command::Claim {
                tile: claim_tile,
                garrison: None,
            },
            claim_cost,
            Some(claim_tile),
        ),
    ] {
        e.state.cycle.resources = Resources::of(scrap, price[scrap] - 3);
        let short = |r: Res, n: i64| idle_engine::t!("err.shortfall_item", name = r.name(), n = n);
        let mut items = vec![short(scrap, 3)];
        if price[parts] > 0 {
            assert!(price[parts] > 1);
            e.state.cycle.resources[parts] = price[parts] - 2;
            items.push(short(parts, 2));
        }
        let sep = idle_engine::t!("err.shortfall_sep");
        let expected = idle_engine::t!("err.shortfall", list = items.join(&sep));
        let preview: serde_json::Value =
            serde_json::from_str(&e.dry_run_json(&serde_json::to_string(&cmd).unwrap())).unwrap();
        assert_eq!(preview["ok"], false);
        assert_eq!(preview["error"], expected);
        let mut missing = Resources::of(scrap, 3);
        if price[parts] > 0 {
            missing[parts] = 2;
        }
        assert_eq!(preview["shortfall"], serde_json::to_value(missing).unwrap());
        assert_eq!(
            textui::run(&mut e, &cmd, &textui::Options::default()),
            Err(expected.clone())
        );
        let text = match term_tile {
            Some(tile) => textui::term(&mut e, &board::label(tile)),
            None => textui::info(&mut e),
        };
        assert!(text.contains(&expected), "{cmd:?}: {text}");
        e.state.cycle.resources = price;
        assert!(e.accepts(&cmd), "{cmd:?}");
        assert!(e.dry_run(&cmd).shortfall.is_none());
    }
}

fn tutorial(seed: u64) -> Engine {
    Engine::new_map(
        seed,
        T0,
        "test",
        &idle_engine::data::start::start().tutorial_map,
    )
    .unwrap()
}

fn hq(s: &GameState) -> u16 {
    s.cycle
        .tiles()
        .find(|(_, t)| t.terrain == idle_engine::mech::state::Terrain::Hq)
        .map(|(i, _)| i)
        .unwrap()
}

/// The gate: the tile with the strongest enemies.
fn gate(s: &GameState) -> u16 {
    s.cycle
        .tiles()
        .filter(|(_, t)| !t.waves.is_empty())
        .max_by_key(|(_, t)| t.level)
        .map(|(i, _)| i)
        .unwrap()
}

fn fight(
    s: &GameState,
    team: &[UnitSpec],
    tile: u16,
) -> idle_engine::mech::battle::report::BattleReport {
    battle::simulate(&routes::route_battle(s, team, tile, false))
}

/// A walk-in as the tutorial's script makes one (`MapDef::steady_crew`).
fn recruit(seed: u64, class: &str) -> UnitSpec {
    let mut op = operative::starter(&mut Rng::new(seed), 900, class);
    operative::steady(&mut op);
    unit::person(&op, None)
}

#[test]
fn the_tutorial_starts_small_in_the_middle_of_the_board() {
    let mut e = tutorial(0);
    let v = e.view();
    let b = v.bounds.expect("a fixed map has bounds");
    assert_eq!(
        b,
        Bounds {
            x: 4,
            y: 4,
            w: 7,
            h: 7
        }
    );
    assert_eq!(
        v.pace,
        Some(
            content()
                .map(&idle_engine::data::start::start().tutorial_map)
                .unwrap()
                .pace
        )
    );
    for t in &v.tiles {
        let (x, y) = board::xy(t.i);
        let inside = (b.x..b.x + b.w).contains(&x) && (b.y..b.y + b.h).contains(&y);
        if !inside {
            assert_eq!(t.terrain, "barrier", "{}", t.r#ref.name);
        }
    }
    let s = &e.state;
    assert_eq!(board::label(hq(s)), "H10", "bottom middle of the 7x7");
    let ops: Vec<_> = s.cycle.operatives().collect();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].class(), "vanguard");
    assert_eq!(s.cycle.squads().count(), 1);
    let sq = s.cycle.squads().next().unwrap().id;
    assert_eq!(s.cycle.members(sq).collect::<Vec<_>>(), vec![ops[0].id.0]);
    assert_eq!(s.cycle.owned_tiles().collect::<Vec<_>>(), vec![hq(s)]);
    let res = &s.cycle.resources;
    assert!(
        res[idle_engine::data::Res::get("scrap")]
            < balance().start_resources[idle_engine::data::Res::get("scrap")]
    );
    // The plots know what they used to be, and the ring does not decide how hard a tile is.
    let formers: Vec<&str> = s
        .cycle
        .tiles()
        .filter_map(|(_, t)| t.former.as_deref())
        .collect();
    for f in ["scrapyard", "clinic", "housing"] {
        assert!(formers.contains(&f), "{f}");
    }
    let g = gate(s);
    assert_eq!(board::label(g), "H7", "three north of the HQ");
    assert!(
        idle_engine::mech::pressure::depth(&s.cycle, g) > board::ring(g),
        "the tile's own level, not the ring"
    );
}

#[test]
fn the_first_fight_takes_seconds_and_the_tile_can_be_claimed() {
    let mut e = tutorial(0);
    let north = hq(&e.state) - board::w() as u16;
    let sq = e.state.cycle.squads().next().unwrap().id;
    e.command(&once(sq, north)).unwrap();
    let trip = e.state.cycle.squad(sq).unwrap().trip.clone().unwrap();
    assert!(trip.end - trip.start <= 5, "{} s", trip.end - trip.start);
    e.advance(T0 + 5);
    let last = e.state.cycle.squad(sq).unwrap().last.clone().unwrap();
    assert_eq!(
        last.outcome,
        idle_engine::mech::battle::report::Outcome::Victory
    );
    assert!(e.state.cycle.is_claimable(north));
    e.command(&Command::Claim {
        tile: north,
        garrison: None,
    })
    .unwrap();
    assert!(e.state.cycle.is_owned(north));
}

#[test]
fn the_economy_accrues_every_second_at_the_multiplier() {
    let mut e = tutorial(0);
    let pace = e.state.cycle.pace();
    assert_eq!(pace.hour_secs(), 30);
    // A staffed scrapyard on the plot next to the HQ.
    let plot = e
        .state
        .cycle
        .tiles()
        .find(|(_, t)| t.former.as_deref() == Some("scrapyard"))
        .map(|(i, _)| i)
        .unwrap();
    {
        let cy = &mut e.state.cycle;
        cy.annex(plot);
        let t = cy.tile_mut(plot);
        t.warden = 100;
        t.waves.clear();
        let d = cy.district_of(plot).unwrap();
        cy.district_mut(d).population = 8;
        // Homes for the workers, so nobody leaves at the hour's step.
        let home = cy.district_tiles(d).find(|i| *i != plot).unwrap();
        cy.annex(home);
        let h = cy.tile_mut(home);
        h.warden = 100;
        h.waves.clear();
        cy.build(plot, "scrapyard");
        cy.build(home, hooks::HOUSING);
    }
    let hourly = idle_engine::mech::economy::calc(&e.state).income[0];
    assert!(hourly > 0);
    let start = e.state.cycle.resources[idle_engine::data::Res::get("scrap")];
    let mut t = e.state.time;
    let mut seen = vec![];
    for _ in 0..12 {
        t += 1;
        e.advance(t);
        seen.push(e.state.cycle.resources[idle_engine::data::Res::get("scrap")] - start);
    }
    // The ledger accrues second by second (#273 2.4): never down, and up within a few seconds.
    assert!(seen.windows(2).all(|w| w[1] >= w[0]), "{seen:?}");
    assert!(*seen.last().unwrap() > 0, "{seen:?}");
    for _ in 0..(30 - 12) {
        t += 1;
        e.advance(t);
    }
    // One hour of the map brings in the hourly amount (give or take the remainder carried).
    let gained = e.state.cycle.resources[idle_engine::data::Res::get("scrap")] - start;
    let whole = hourly / 10_000;
    assert!(
        gained == whole || gained == whole + 1,
        "{gained} {whole} {seen:?}"
    );
    // The view counts per hour of real time.
    let v = e.view();
    assert_eq!(v.income[0], hourly * pace.output_mult / 100);
}

#[test]
fn random_maps_have_no_bounds_and_the_old_pace() {
    let mut e = Engine::new(0, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let json = e.view_json();
    for k in ["\"bounds\"", "\"pace\""] {
        assert!(!json.contains(k), "{k}");
    }
    assert_eq!(e.state.cycle.pace(), balance().pace());
    // Random maps do have 旧址 (plots that used to make something), never plain housing ones.
    assert!(!e.save().contains("\"former\":\"housing\""));
}

/// The gate is won by formation: a lone vanguard loses, and so do vanguard and striker as they
/// line up by default (both in the front row, where the beast only ever claws the vanguard). With
/// the striker in front and the vanguard behind it, the vanguard's cover takes the blows and the
/// pair wins at full health. The first fights next to the HQ are easy wins for the vanguard alone.
#[test]
fn the_gate_is_won_by_formation() {
    for seed in 0..12 {
        let e = tutorial(seed);
        let s = &e.state;
        let van: Vec<UnitSpec> = s
            .cycle
            .operatives()
            .map(|o| unit::spec(&s.cycle, o))
            .collect();
        let g = gate(s);
        let alone = fight(s, &van, g);
        assert!(!alone.won(), "seed {seed}: a lone vanguard beat the gate");
        let mut two = van.clone();
        two.push(recruit(seed * 7 + 1, "striker"));
        assert!(
            !fight(s, &two, g).won(),
            "seed {seed}: the default line-up beat the gate"
        );
        two[0].row = Row::Back;
        two[0].column = Some(0);
        two[1].row = Row::Front;
        two[1].column = Some(0);
        assert!(
            fight(s, &two, g).won(),
            "seed {seed}: striker in front, vanguard covering lost the gate"
        );
        for n in board::neighbors(hq(s)) {
            if !s.cycle.tile(n).waves.is_empty() {
                let r = fight(s, &van, n);
                assert!(r.won(), "seed {seed}: lost {}", board::label(n));
            }
        }
    }
}

fn at(l: &str) -> u16 {
    idle_engine::data::unlocks::parse_label(l).unwrap()
}

/// What a catalog line says before its first unfilled parameter, without the indent: the words a
/// test looks for, taken from `locales/` rather than written into the test.
fn lead(line: &str) -> &str {
    line.split('{').next().unwrap_or_default().trim()
}

fn squad(e: &Engine) -> u32 {
    e.state.cycle.squads().next().unwrap().id
}

/// 出击一趟 to one tile (the way there filled in by the engine).
fn once(squad: u32, tile: u16) -> Command {
    Command::Sortie {
        squad,
        anchors: vec![tile],
        repeat: false,
    }
}

/// One 出击一趟 of the first squad to `tile`, to its return: it stands by afterwards.
/// Nobody is healed by hand here: wounds carry over (S4).
fn sortie(e: &mut Engine, tile: u16) {
    let sq = squad(e);
    e.command(&once(sq, tile)).unwrap();
    let end = e.state.cycle.squad(sq).unwrap().trip.as_ref().unwrap().end;
    e.advance(end);
    let s = e.state.cycle.squad(sq).unwrap();
    assert!(
        s.trip.is_none() && s.route.is_empty(),
        "back and standing by"
    );
}

/// Wait (at most a minute) until the next claim is affordable, then claim `tile` at the price
/// the view shows. On the tutorial a claimable tile is not fought again: the scrapyard pays.
fn claim(e: &mut Engine, tile: u16) {
    assert!(e.state.cycle.is_claimable(tile), "{}", board::label(tile));
    let price = e.view().claim_price.unwrap();
    let mut t = e.state.time;
    while !e.state.cycle.resources.covers(&price) {
        t += 1;
        assert!(
            t < e.state.cycle.started_at + 3600,
            "never afforded the claim"
        );
        e.advance(t);
    }
    let before = e.state.cycle.resources[idle_engine::data::Res::get("scrap")];
    e.command(&Command::Claim {
        tile,
        garrison: None,
    })
    .unwrap();
    assert_eq!(
        before - e.state.cycle.resources[idle_engine::data::Res::get("scrap")],
        price[idle_engine::data::Res::get("scrap")]
    );
}

fn win_and_claim(e: &mut Engine, tile: u16) {
    sortie(e, tile);
    claim(e, tile);
}

/// Heal the first squad with what medicine there is, as a player would between fights.
fn heal(e: &mut Engine) {
    let sq = squad(e);
    let ids: Vec<u32> = e.state.cycle.members(sq).collect();
    for id in ids {
        let h = idle_engine::mech::medic::health(&e.state, id).unwrap();
        if h.hp < h.max
            && e.allows(&Command::Heal { op: id, hp: None })
            && e.state.cycle.resources[idle_engine::data::Res::get("medicine")] > 0
        {
            e.command(&Command::Heal { op: id, hp: None }).unwrap();
        }
    }
}

fn dispatched(e: &Engine) -> i32 {
    use idle_engine::data::event::EventKind;
    e.state
        .cycle
        .done
        .get(&EventKind::Dispatched)
        .copied()
        .unwrap_or(0) as i32
}

/// The tutorial map starts with the tutorial unlock profile: only dispatching and claiming;
/// the former clinic opens healing, two tiles open building, four open hiring (with the
/// walk-in striker; docs/design-v2-tutorial.md chapter one, docs/unlocks.md).
#[test]
fn the_tutorial_opens_systems_as_chapter_one_goes() {
    use idle_engine::data::unlocks::System;
    let mut e = tutorial(0);
    let v = e.view();
    let open: Vec<System> = System::ALL.into_iter().filter(|s| v.shows(*s)).collect();
    // 暂停、信箱（#257）和任务板（#259）也开着：教学关里不会有信箱，恢复只在暂停时出现，任务板
    // 只在家里有任务，所以画面和录下的轨迹不变；旧教学关要弃用（#287），家用自己的档案
    // （`home`）把它们按自己的排法藏起来。
    assert_eq!(
        open,
        vec![
            System::Dispatch,
            System::Claim,
            System::Pause,
            System::Mailbox,
            System::Missions
        ]
    );
    let next: Vec<(&str, i32, i32)> = v
        .next
        .iter()
        .map(|n| (n.id.as_str(), n.have, n.need))
        .collect();
    assert_eq!(next, [("build", 0, 2), ("healing", 0, 1)]);
    // What chapter one has no use for yet is not in the view at all.
    let json = e.view_json();
    for k in [
        "\"threat\"",
        "\"results\"",
        "\"power\"",
        "\"tide\"",
        "\"perks\"",
    ] {
        assert!(!json.contains(&format!("{k}:")), "{k}");
    }
    let build = Command::Build {
        tile: at("H9"),
        facility: None,
    };
    // The former scrapyard: a working scrapyard with its own staff, no residents needed.
    win_and_claim(&mut e, at("I10"));
    assert!(!e.allows(&build));
    assert_eq!(
        e.state.cycle.building(at("I10")),
        Built::Facility("scrapyard")
    );
    assert!(e.view().income[0] > 0);
    // The former clinic: a working clinic, healing open; two tiles open building.
    win_and_claim(&mut e, at("G10"));
    let v = e.view();
    assert!(v.shows(System::Medicine) && v.shows(System::Build));
    assert_eq!(e.state.cycle.building(at("G10")), Built::Facility("clinic"));
    assert!(v.income[4] > 0, "it makes medicine");
    win_and_claim(&mut e, at("H9"));
    assert!(e.allows(&build));
    let v = e.view();
    assert!(v.shows(System::Build) && !v.shows(System::Hire));
    assert_eq!(
        (v.next[0].id.as_str(), v.next[0].have, v.next[0].need),
        ("hire", 0, 1)
    );
    assert!(!e.allows(&Command::Hire { candidate: 1 }));
    assert!(!v.shows(System::Research) && !v.shows(System::Routes));
    // Owning more tiles does not bring anyone; the former housing at F8 does: its residents bring
    // the walk-in striker and open hiring.
    for tile in ["G9", "F9", "F8"].map(at) {
        assert!(!e.view().shows(System::Hire));
        heal(&mut e);
        win_and_claim(&mut e, tile);
    }
    assert!(e.view().shows(System::Hire));
    assert!(idle_engine::mech::script::fired(&e.state, "striker"));
    // Hired, they join the squad and the hint sends the squad on to the gate.
    let cand = e.state.cycle.candidates[0].id;
    e.command(&Command::Hire { candidate: cand }).unwrap();
    assert!(idle_engine::mech::script::fired(&e.state, "striker_joined"));
    assert_eq!(
        e.view().hint.unwrap().text,
        idle_engine::l10n::tr("event.hint.tutorial.striker_joined")
    );
    // Next to the territory, the gate is in the text client's dispatch menu even with more
    // targets than the menu lists.
    win_and_claim(&mut e, at("H8"));
    let items = idle_engine::client::textui::menu(&mut e, &Default::default());
    let ones = |i: &&idle_engine::client::textui::Item| matches!(&i.cmd, Command::Sortie { repeat: false, anchors, .. } if anchors.len() == 1);
    let dispatches = items.iter().filter(ones).count();
    assert!(dispatches >= 6, "{dispatches}");
    assert!(items
        .iter()
        .filter(ones)
        .any(|i| matches!(&i.cmd, Command::Sortie { anchors, .. } if anchors[0] == at("H7"))));
}

/// S4 with chapter one's content: the lone vanguard wins the first fights and keeps what they
/// cost; the dispatch preview turns them down for lack of HP after a few; the former clinic heals
/// them with no hand-granted unlock, medicine or building.
#[test]
fn the_vanguard_carries_wounds_until_the_clinic_heals_them() {
    use idle_engine::mech::medic;
    let mut e = tutorial(0);
    let sq = squad(&e);
    let id = e.state.cycle.members(sq).next().unwrap();
    let mut wounds = 0;
    let mut fights = 0;
    // Fight around the HQ (not the clinic plot) until the preview turns the squad back.
    for tile in ["H9", "I10", "H11", "I9", "I11", "J10", "H8"].map(at) {
        let p = e.preview_sortie(sq, &[tile], false);
        if !p.ok {
            continue;
        }
        if p.stopped.is_some() {
            assert!(p.low_hp, "stopped for lack of HP, not a wall");
            break;
        }
        sortie(&mut e, tile);
        fights += 1;
        let now = e.state.op(id).unwrap().fighter().damage;
        assert!(now > wounds, "a won fight costs HP and it stays");
        wounds = now;
        if e.state.cycle.is_claimable(tile) {
            claim(&mut e, tile);
        }
    }
    assert!(
        (3..=6).contains(&fights),
        "the first HP shortage comes after {fights} fights"
    );
    let heal = Command::Heal { op: id, hp: None };
    assert!(!e.allows(&heal), "healing waits for a clinic");
    // No medicine yet: resting at home (slowly) gets them back on their feet, so the clinic
    // plot is never out of reach.
    let mut t = e.state.time;
    while e.preview_sortie(sq, &[at("G10")], false).stopped.is_some() {
        t += 1;
        assert!(t < e.state.cycle.started_at + 600, "stuck without medicine");
        e.advance(t);
    }
    win_and_claim(&mut e, at("G10"));
    assert!(e.allows(&heal));
    assert!(e.view().operatives[0].health.heal.is_some(), "cost preview");
    let before = medic::health(&e.state, id).unwrap();
    let med = e.state.cycle.resources[idle_engine::data::Res::get("medicine")];
    assert!(med > 0, "a small stock to start with");
    e.command(&heal).unwrap();
    let after = medic::health(&e.state, id).unwrap();
    assert!(after.hp > before.hp);
    assert!(e.state.cycle.resources[idle_engine::data::Res::get("medicine")] < med);
    // The clinic makes more.
    let t = e.state.time;
    e.advance(t + 60);
    assert!(e.state.cycle.resources[idle_engine::data::Res::get("medicine")] > 0);
}

/// Chapter one's opening by hand: three dispatches (each fights once and the squad stands by),
/// claims, then the dispatch office is founded and the first route is set; the route fights on
/// the unclaimed tile it walks through.
#[test]
fn chapter_one_opening_dispatches_founds_the_dispatch_office_and_sets_a_route() {
    use idle_engine::data::unlocks::System;
    let mut e = tutorial(0);
    let sq = squad(&e);
    let route = Command::Sortie {
        squad: sq,
        anchors: vec![at("H9")],
        repeat: true,
    };
    assert!(
        !e.allows(&route),
        "standing routes wait for the dispatch office"
    );
    // A one-off reaches further from the start: the way there is filled in.
    let far = once(sq, at("H8"));
    assert!(!board::neighbors(at("H8")).any(|n| e.state.cycle.is_owned(n)));
    assert!(e.allows(&far));
    let p = e.preview_sortie(sq, &[at("H8")], false);
    if e.state.cycle.tile(at("H8")).revealed() {
        assert!(
            p.ok && p.route.len() == 2 && p.route[1] == at("H8"),
            "{:?}",
            p.route
        );
    } else {
        let fog = idle_engine::t!("err.route_fog", tile = "H8");
        assert_eq!(p.error, Some(fog), "not scouted yet");
    }
    let found = Command::FoundDepartment {
        department: "dispatch_office".into(),
    };
    let dept = |e: &mut Engine| {
        e.view()
            .departments
            .into_iter()
            .find(|d| d.id == "dispatch_office")
            .unwrap()
    };
    assert_eq!(
        e.view().departments.len(),
        1,
        "only the dispatch office in chapter one"
    );
    // Claims get dearer: 8, 10, 11 scrap for the first three (maps.json costs, ×1.15, rounded up).
    // Three dispatches by hand are what the tutorial's dispatch office asks for.
    let mut prices = vec![];
    for tile in ["I10", "G10", "H9"].map(at) {
        prices.push(e.view().claim_price.unwrap()[idle_engine::data::Res::get("scrap")]);
        let d = dept(&mut e);
        assert_eq!((d.have, d.need), (dispatched(&e).min(3), 3));
        assert!(e.command(&found).is_err());
        win_and_claim(&mut e, tile);
        heal(&mut e);
    }
    assert_eq!(prices, [8, 10, 11]);
    assert_eq!(dispatched(&e), 3);
    let cost = content()
        .departments
        .get("dispatch_office")
        .unwrap()
        .cost
        .clone();
    let mut t = e.state.time;
    while !e.state.cycle.resources.covers(&cost) {
        t += 1;
        e.advance(t);
    }
    let d = dept(&mut e);
    assert!(d.ready && d.can_found, "{:?}", e.state.cycle.resources);
    let scrap = e.state.cycle.resources[idle_engine::data::Res::get("scrap")];
    e.command(&found).unwrap();
    assert_eq!(
        scrap - e.state.cycle.resources[idle_engine::data::Res::get("scrap")],
        d.cost[idle_engine::data::Res::get("scrap")]
    );
    let v = e.view();
    assert!(v.shows(System::Routes));
    assert!(dept(&mut e).founded);
    assert!(e.allows(&route), "standing routes come with the office");
    assert!(v.next.iter().all(|n| n.id != "routes"));
    // The first route fights on the way: H8 is not claimed, so the squad fights it on every lap
    // (the tutorial does not walk through claimable tiles), then stops at the gate.
    heal(&mut e);
    e.command(&Command::Sortie {
        squad: sq,
        anchors: vec![at("H8"), at("H7")],
        repeat: true,
    })
    .unwrap();
    let trip = e.state.cycle.squad(sq).unwrap().trip.clone().unwrap();
    assert!(!trip.results.is_empty(), "the route fights on H8");
    assert_eq!(trip.stopped_at, Some(at("H7")));
    let t = e.state.time;
    e.advance(t + 30);
    let s = e.state.cycle.squad(sq).unwrap();
    assert!(s.trips >= 3, "the route runs by itself: {} trips", s.trips);
    assert!(idle_engine::mech::script::fired(&e.state, "gate_stop"));
    assert!(e.view().hint.is_some());
}

/// Chapter one from the first move to the gate, with the text client's menu only (what a player
/// can do): every few seconds take the most useful item. It reaches the gate win within a bound,
/// the striker arrives and joins, and every scripted hint on the way shows up.
#[test]
fn chapter_one_plays_through_to_the_gate_with_the_menu() {
    use idle_engine::client::textui;
    let mut e = tutorial(0);
    let opts = textui::Options::default();
    let gate = at("H7");
    // The lone vanguard at full health cannot win the gate.
    let van: Vec<UnitSpec> = e
        .state
        .cycle
        .operatives()
        .map(|o| unit::spec(&e.state.cycle, o))
        .collect();
    assert!(!fight(&e.state, &van, gate).won());
    let order = ["I10", "G10", "H9", "G9", "F9", "F8", "H8", "H11", "I9"].map(at);
    let rank = |t: u16| order.iter().position(|x| *x == t).unwrap_or(order.len());
    let mut commands = 0;
    let mut arranged = false;
    let mut t = T0;
    while !idle_engine::mech::script::fired(&e.state, "gate_won") {
        assert!(t < T0 + 600, "chapter one took longer than ten minutes");
        assert!(commands < 300, "a command loop");
        let sq = squad(&e);
        let items = textui::menu(&mut e, &opts);
        let v = e.view();
        // Two in the squad: heal to full for the gate; alone, heal what is badly hurt.
        let pair = v.squads[0].members.len() >= 2;
        let hurt = |id: u32| {
            v.operatives.iter().find(|o| o.id == id).is_some_and(|o| {
                let h = &o.health;
                if pair {
                    h.hp < h.max
                } else {
                    h.hp * 3 < h.max * 2
                }
            })
        };
        let pick = |c: &Command| -> Option<i32> {
            Some(match c {
                Command::Claim { tile, .. } => rank(*tile) as i32,
                Command::Hire { .. } => 20,
                Command::FoundDepartment { .. } => 21,
                Command::SetMedLine { on: true, .. } => 22,
                Command::Heal { op, .. } if hurt(*op) => 23,
                Command::Build { .. } => 24,
                _ => return None,
            })
        };
        let mut best: Option<(i32, Command)> = None;
        for it in &items {
            if let Some(p) = pick(&it.cmd) {
                if best.as_ref().is_none_or(|(b, _)| p < *b) {
                    best = Some((p, it.cmd.clone()));
                }
            }
        }
        // Fighting: a route through the gate once it would be won, else the next tile.
        let s = &v.squads[0];
        let to_gate = |c: &Command| match c {
            Command::Sortie {
                anchors, repeat, ..
            } if anchors.last() == Some(&gate) => Some((anchors.clone(), *repeat)),
            _ => None,
        };
        let gate_route = items.iter().find_map(|it| to_gate(&it.cmd));
        let gate_wins = gate_route
            .as_ref()
            .is_some_and(|(r, rep)| e.preview_sortie(sq, r, *rep).stopped.is_none());
        // In front of the gate at full health and still losing: try each place change the menu
        // offers and take one that turns the gate's preview into a win (the striker in front,
        // the vanguard behind it).
        let full = v.operatives.iter().all(|o| o.health.hp >= o.health.max);
        if pair && full && best.is_none() && !gate_wins {
            if let Some((r, rep)) = &gate_route {
                let save = e.save();
                let flip = items.iter().find(|it| {
                    matches!(it.cmd, Command::Arrange { .. }) && {
                        let mut t = Engine::load(&save).unwrap();
                        t.command(&it.cmd).is_ok()
                            && t.preview_sortie(sq, r, *rep).stopped.is_none()
                    }
                });
                if let Some(it) = flip {
                    e.command(&it.cmd).unwrap();
                    commands += 1;
                    arranged = true;
                    continue;
                }
            }
        }
        let stale = s
            .route
            .iter()
            .all(|x| v.tiles[*x as usize].owned || v.tiles[*x as usize].claimable);
        let fight_cmd = items
            .iter()
            .filter(|it| match &it.cmd {
                Command::Sortie {
                    anchors,
                    repeat: false,
                    ..
                } => {
                    anchors.last() != Some(&gate)
                        && s.running.is_none()
                        && e.preview_sortie(sq, anchors, false).stopped.is_none()
                }
                Command::Sortie {
                    anchors,
                    repeat: true,
                    ..
                } => {
                    anchors.last() != Some(&gate)
                        && stale
                        && e.preview_sortie(sq, anchors, true).stopped.is_none()
                }
                _ => false,
            })
            .min_by_key(|it| match &it.cmd {
                Command::Sortie { anchors, .. } => rank(*anchors.last().unwrap()),
                _ => 99,
            })
            .map(|it| it.cmd.clone());
        let cmd = match (best, gate_wins) {
            (Some((_, c)), _) => Some(c),
            (None, true) => items
                .iter()
                .find(|it| to_gate(&it.cmd).is_some())
                .map(|it| it.cmd.clone()),
            (None, false) => fight_cmd,
        };
        if let Some(c) = cmd {
            e.command(&c).unwrap();
            commands += 1;
            continue;
        }
        t += 2;
        e.advance(t);
    }
    let took = e.state.time - T0;
    assert!(took < 600, "{took} s");
    for id in [
        "opening",
        "first_win",
        "scrapyard",
        "clinic",
        "healed",
        "striker",
        "striker_joined",
        "dispatch_office",
        "gate_won",
    ] {
        assert!(idle_engine::mech::script::fired(&e.state, id), "{id}");
    }
    let sq = squad(&e);
    let members: Vec<&str> = e.state.cycle.member_ops(sq).map(|o| o.class()).collect();
    assert_eq!(
        members,
        ["vanguard", "striker"],
        "the walk-in joined the squad"
    );
    // 连续账本（#275 第 4 步）以后药一秒一秒地到账，这个走法小额治疗多了：151 条（原来 96）。
    assert!(commands < 160, "{commands} commands");
    assert!(arranged, "the gate was won by changing places");
    // The current hint is the gate's, or the first reaction's: the vanguard's cover shocks the
    // beast, whose frenzy overloads it, so the gate fight can be where the first one happens.
    let hint = e.view().hint.unwrap();
    assert!(
        ["gate_won", "first_reaction"]
            .map(|k| idle_engine::l10n::tr(&format!("event.hint.tutorial.{k}")))
            .contains(&hint.text),
        "{}",
        hint.text
    );
    // The gate opens chapter two: the east of the map appears, the map is not over yet.
    let v = e.view();
    assert!(v.chapter_end.is_none());
    for l in ["I7", "J7", "K7", "K8"] {
        let tv = &v.tiles[at(l) as usize];
        assert!(tv.revealed && !tv.enemies.is_empty(), "{l}");
    }
    assert_eq!(
        e.command(&Command::LeaveMap),
        Err(idle_engine::t!("err.map_not_done"))
    );
    // The nest in the north-east opens chapter three (the walk of chapters two and three is the
    // walkthrough's, `evalkit::tutorial`): the west appears, the map is not over yet.
    e.state.cycle.unlocks.as_mut().unwrap().won.insert(at("K8"));
    t += 10;
    e.advance(t);
    let v = e.view();
    assert!(v.chapter_end.is_none());
    for l in ["E8", "E9", "E10", "E11"] {
        let tv = &v.tiles[at(l) as usize];
        assert!(tv.revealed && !tv.enemies.is_empty(), "{l}");
    }
    // The first tide held opens chapter four: the glass source in the north, the map is not
    // over yet.
    idle_engine::mech::script::fire_through(&mut e.state, "tide_held");
    t += 10;
    e.advance(t);
    let v = e.view();
    assert!(v.chapter_end.is_none());
    for l in ["G5", "H5", "I5", "G6", "H6", "I6"] {
        let tv = &v.tiles[at(l) as usize];
        assert!(tv.revealed && !tv.enemies.is_empty(), "{l}");
    }
    // The core won ends the map: the record is kept, the whole reaction table is laid out on the
    // board, collapsing is open and the way on to a formal run is first in the menu.
    e.state.cycle.unlocks.as_mut().unwrap().won.insert(at("H5"));
    t += 10;
    e.advance(t);
    let v = e.view();
    assert!(v.chapter_end.is_some());
    assert!(v.shows(idle_engine::data::unlocks::System::Collapse));
    let records: Vec<(&str, bool)> = v.records.iter().map(|r| (r.id.as_str(), r.done)).collect();
    assert_eq!(records, [("glass_heart", true)]);
    assert!(e.state.org.records.contains("glass_heart"));
    let text = textui::board(&mut e, T0, &opts);
    assert!(text.contains(&idle_engine::t!("cli.ledger.title")));
    let items = textui::menu(&mut e, &opts);
    assert!(matches!(items[0].cmd, Command::LeaveMap));
    // 带走一人、封存一件 (#131): the picks still open come right after it, one per member of the
    // roster and one per piece of equipment this cycle has.
    assert!(matches!(items[1].cmd, Command::Carry { op: Some(_), .. }));
    let carry = items
        .iter()
        .find(|i| matches!(i.cmd, Command::Carry { .. }))
        .unwrap()
        .cmd
        .clone();
    e.state.cycle.stash("shield_breaker");
    let items = textui::menu(&mut e, &opts);
    let seal = items
        .iter()
        .find(|i| matches!(&i.cmd, Command::Seal { item, on: true } if item == "shield_breaker"))
        .expect("the breaker can be sealed from the menu")
        .cmd
        .clone();
    e.command(&carry).unwrap();
    e.command(&seal).unwrap();
    let items = textui::menu(&mut e, &opts);
    assert!(
        !items.iter().any(|i| match &i.cmd {
            Command::Carry { .. } => true,
            Command::Seal { item, .. } => item == "shield_breaker",
            _ => false,
        }),
        "picked, the menu leaves them out"
    );
    let exp = e.state.org.exp;
    e.command(&Command::LeaveMap).unwrap();
    let v = e.view();
    assert_eq!(v.phase, idle_engine::mech::state::Phase::ChoosingMap);
    assert_eq!(v.previews.len(), 3);
    assert_eq!(v.records.len(), 1, "the page stays with the organisation");
    assert!(
        e.state.org.exp >= exp,
        "leaving banks the cycle like a collapse"
    );
    assert_eq!(e.state.org.history.len(), 1);
    let text = textui::board(&mut e, T0, &opts);
    assert!(text.contains(&idle_engine::l10n::tr("record.glass_heart.did")));
    // The formal run: a random map, everything open, the dispatch office in place for free.
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    assert!(e.state.cycle.unlocks.is_none());
    assert!(e.state.cycle.map.is_none() && e.state.cycle.script.is_none());
    assert!(e.state.org.departments.contains("dispatch_office"));
    assert!(e.view().chapter_end.is_none());
}

/// Leaving the map is only possible once its chapter is over.
#[test]
fn the_tutorial_cannot_be_left_before_the_gate() {
    let mut e = tutorial(0);
    assert!(e.view().chapter_end.is_none());
    assert_eq!(
        e.command(&Command::LeaveMap),
        Err(idle_engine::t!("err.map_not_done"))
    );
    let v = e.view();
    let records: Vec<(&str, bool)> = v.records.iter().map(|r| (r.id.as_str(), r.done)).collect();
    assert_eq!(records, [("glass_heart", false)]);
    // A random-map game has no page until something is kept.
    let mut r = Engine::new(0, T0, "test");
    r.command(&Command::ChooseMap { index: 0 }).unwrap();
    assert!(r.view().records.is_empty());
    assert!(!r.view_json().contains("\"records\""));
}

/// A long absence on the tutorial: the first hours are played out, the rest is skipped as if
/// paused, so the clock lands on the target and every settlement before the cap happened.
#[test]
fn a_long_absence_on_the_tutorial_is_capped() {
    let mut e = tutorial(0);
    win_and_claim(&mut e, at("I10"));
    let cap = content()
        .map(&idle_engine::data::start::start().tutorial_map)
        .unwrap()
        .offline_cap_secs;
    assert!(cap > 0);
    let scrap = e.state.cycle.resources[idle_engine::data::Res::get("scrap")];
    let t = e.state.time;
    let target = t + 30 * 24 * 3600;
    e.advance(target);
    assert_eq!(e.state.time, target);
    let gained = e.state.cycle.resources[idle_engine::data::Res::get("scrap")] - scrap;
    // The scrapyard ran for the capped time (storage caps it), not for a month.
    assert!(gained > 0);
    let mut short = tutorial(0);
    win_and_claim(&mut short, at("I10"));
    short.advance(t + cap);
    assert_eq!(
        short.state.cycle.resources[idle_engine::data::Res::get("scrap")] - scrap,
        gained
    );
    // And it goes on afterwards: the next settlement still comes.
    let before = e.state.cycle.resources.clone();
    e.advance(target + 60);
    assert!(
        e.state.cycle.resources[idle_engine::data::Res::get("scrap")]
            >= before[idle_engine::data::Res::get("scrap")]
    );
}

#[test]
fn a_real_scripted_tide_keeps_its_delay_after_a_capped_absence() {
    use idle_engine::mech::script::next_tide_after;

    let mut scene: serde_json::Value =
        serde_json::from_str(include_str!("../scenes/chapter3_eve.json")).unwrap();
    // With no guards, the scripted tide stays pending and retries on its normal interval.
    let buildings = scene["build"].as_object_mut().unwrap();
    buildings.remove("E10");
    buildings.remove("F10");
    scene["guards"] = serde_json::json!({});
    let initial = Engine::scene_from_json(&scene.to_string(), T0, "test").unwrap();
    let cap = content()
        .map(&idle_engine::data::start::start().tutorial_map)
        .unwrap()
        .offline_cap_secs;
    let save = initial.save();
    let start = initial.state.time;
    let limit = start + cap;
    let mut online = Engine::load(&save).unwrap();
    online.advance(start + cap / 2);
    online = Engine::load(&online.save()).unwrap();
    online.advance(limit);
    let delay = next_tide_after(&online.state.cycle, limit).unwrap() - limit;
    let losses = online.state.cycle.stats.surges_lost;
    assert_eq!(delay, 12);
    assert_eq!(losses, 640);

    for gap in [1, delay, 29, 2 * cap] {
        let resumed_at = limit + gap;
        let next = resumed_at + delay;
        let mut offline = Engine::load(&save).unwrap();
        offline.advance(resumed_at);
        assert_eq!(offline.state.time, resumed_at);
        assert_eq!(offline.state.cycle.stats.surges_lost, losses, "gap: {gap}");
        assert_eq!(
            next_tide_after(&offline.state.cycle, resumed_at),
            Some(next)
        );
        assert_eq!(offline.tide().first().unwrap().t, next);

        let mut loaded = Engine::load(&offline.save()).unwrap();
        loaded.advance(next - 1);
        assert_eq!(loaded.state.cycle.stats.surges_lost, losses);
        loaded.advance(next);
        offline.advance(next);
        assert_eq!(loaded.save(), offline.save());
        assert_eq!(loaded.state.cycle.stats.surges_lost, losses + 1);
        assert!(next_tide_after(&loaded.state.cycle, next).unwrap() > next);
    }
}

#[test]
fn a_short_pause_preserves_trip_discovery_and_stand_up_deadlines() {
    use idle_engine::mech::state::Found;

    let mut travelling = tutorial(0);
    let sq = squad(&travelling);
    let op = travelling.state.cycle.members(sq).next().unwrap();
    let north = hq(&travelling.state) - board::w() as u16;
    let cap = content()
        .map(&idle_engine::data::start::start().tutorial_map)
        .unwrap()
        .offline_cap_secs;
    let gap = 3;
    let resumed_at = T0 + cap + gap;
    travelling.command(&once(sq, north)).unwrap();
    let trip = travelling
        .state
        .squad_mut(sq)
        .unwrap()
        .trip
        .as_mut()
        .unwrap();
    // Keep a real sortie pending across the test's entire catch-up window.
    trip.end = T0 + cap + 2;
    trip.found = vec![Found {
        at: T0 + cap + 1,
        reactions: vec![],
    }];
    travelling.advance(resumed_at);
    let mut travelling = Engine::load(&travelling.save()).unwrap();
    let pending = travelling
        .state
        .cycle
        .squad(sq)
        .unwrap()
        .trip
        .as_ref()
        .unwrap();
    assert_eq!((pending.start, pending.end), (T0 + gap, resumed_at + 2));
    assert_eq!(pending.found[0].at, resumed_at + 1);
    travelling.advance(resumed_at + 1);
    let pending = travelling
        .state
        .cycle
        .squad(sq)
        .unwrap()
        .trip
        .as_ref()
        .unwrap();
    assert!(pending.found.is_empty());
    travelling.advance(resumed_at + 2);
    assert!(travelling.state.cycle.squad(sq).unwrap().trip.is_none());

    let mut recovering = tutorial(0);
    let fighter = recovering.state.op_mut(op).unwrap().fighter_mut();
    fighter.down = true;
    fighter.up_at = T0 + cap + 1;
    recovering.advance(resumed_at);
    let mut recovering = Engine::load(&recovering.save()).unwrap();
    assert!(recovering.state.op(op).unwrap().fighter().down);
    assert_eq!(
        recovering.state.op(op).unwrap().fighter().up_at,
        resumed_at + 1
    );
    recovering.advance(resumed_at + 1);
    assert!(!recovering.state.op(op).unwrap().fighter().down);
}

/// 暂停的零头不是整小时（教学关一小时 30 秒，这里多暂停 17 秒）：整点的休养和防线自给计时照
/// “玩过的时间”的整点走（`Frame::hour_due`），暂停前玩的那段一小时一次，暂停后接着一小时一次，
/// 时刻都平移了暂停的秒数，不按墙上的钟。
#[test]
fn hourly_rest_and_self_sufficiency_keep_the_played_hour_after_a_ragged_pause() {
    use idle_engine::mech::{medic, sim, world};

    let mut e = tutorial(0);
    let map = content()
        .map(&idle_engine::data::start::start().tutorial_map)
        .unwrap();
    let (cap, hour) = (map.offline_cap_secs, map.pace.hour_secs());
    let gap = 17;
    assert!(cap > 0 && gap % hour != 0);
    let start = e.state.time;
    // Every border tile proven held: each hour counts towards 防线自给.
    for i in world::border_tiles(&e.state.cycle) {
        e.state.cycle.tile_mut(i).last_surge = Some(true);
    }
    assert!(sim::self_sufficient(&e.state));
    let on_the_hour = |t: i64, paused: i64| (t - paused).rem_euclid(hour) == 0;
    let played = (start + 1..=start + cap)
        .filter(|t| on_the_hour(*t, 0))
        .count();
    let resumed_at = start + cap + gap;
    e.advance(resumed_at);
    assert_eq!(e.state.time, resumed_at);
    assert_eq!(e.state.cycle.paused_secs, gap);
    assert!(sim::self_sufficient(&e.state));
    let counted = |e: &Engine| e.state.cycle.stats.self_sufficient_hours as usize;
    assert_eq!(
        counted(&e),
        played,
        "one count per hour played, none while paused"
    );

    // Someone at home with half their health gone heals on each hour from here.
    let op = e.state.cycle.members(squad(&e)).next().unwrap();
    let max = medic::max_hp(&e.state, e.state.op(op).unwrap());
    e.state.op_mut(op).unwrap().fighter_mut().damage = max / 2;
    let damage = |e: &Engine| e.state.op(op).unwrap().fighter().damage;
    let (mut rests, mut ticks) = (Vec::new(), Vec::new());
    for t in resumed_at + 1..=resumed_at + 4 * hour {
        let (hurt, hours) = (damage(&e), counted(&e));
        e.advance(t);
        if damage(&e) < hurt {
            rests.push(t);
        }
        if counted(&e) > hours {
            ticks.push(t);
        }
    }
    let want: Vec<i64> = (resumed_at + 1..=resumed_at + 4 * hour)
        .filter(|t| on_the_hour(*t, gap))
        .collect();
    assert_eq!(want.len(), 4);
    assert_eq!(rests, want);
    assert_eq!(ticks, want);
    // The first hour after the pause comes a whole hour of play after the last one before it.
    let last_before = (start..=start + cap)
        .rev()
        .find(|t| on_the_hour(*t, 0))
        .unwrap();
    assert_eq!(want[0] - gap - last_before, hour);
}

/// 正式街区 are capped on the tutorial (`maps.json` zoning) and none is formal by itself: every
/// district claimed into is a 边街 until the player makes one formal (chapter three), and there
/// is room for one.
#[test]
fn the_tutorial_has_room_for_one_formal_district() {
    use idle_engine::mech::zoning;
    let mut e = tutorial(0);
    let caps = zoning::caps(&e.state.cycle);
    assert_eq!((caps.formal_max, caps.size_max, caps.auto), (1, 8, false));
    let ids: Vec<u16> = e.state.cycle.districts().map(|d| d.id).collect();
    let mut entered = 0;
    for d in ids {
        let Some(t) = e
            .state
            .cycle
            .district_tiles(d)
            .find(|t| !e.state.cycle.is_owned(*t))
        else {
            continue;
        };
        if e.state
            .cycle
            .district_tiles(d)
            .any(|t| e.state.cycle.is_owned(t))
        {
            continue;
        }
        e.state.cycle.annex(t);
        zoning::on_claim(&mut e.state, t);
        entered += 1;
        assert_eq!(zoning::formal_count(&e.state.cycle), 0);
    }
    assert!(entered >= 2, "the tutorial has two districts to claim into");
    let ours: Vec<u16> = e
        .state
        .cycle
        .districts()
        .filter(|d| idle_engine::mech::world::district_owned(&e.state.cycle, d.id) > 0)
        .map(|d| d.id)
        .collect();
    zoning::set_formal(&mut e.state, ours[0], true).unwrap();
    assert_eq!(zoning::formal_count(&e.state.cycle), 1);
    assert!(zoning::set_formal(&mut e.state, ours[1], true).is_err());
}

#[test]
fn tutorial_does_not_show_a_surge_direction_before_one_is_scheduled() {
    let mut e = tutorial(0);
    let i = hq(&e.state);
    let v = e.view();
    let tile = &v.tiles[i as usize];
    assert!(tile.surge_source.is_some(), "HQ has a hostile neighbour");
    assert!(v.tiles.iter().all(|tile| tile.surge_direction.is_none()));
    let text = idle_engine::client::textui::term(&mut e, &board::label(i));
    assert!(
        !text.contains(lead(&idle_engine::t!("cli.term.tile_surge"))),
        "{text}"
    );
}

#[test]
fn scripted_tides_still_show_direction_on_alert_tiles() {
    let mut e = Engine::scene("chapter3_eve", T0, "test").unwrap();
    let tile = at("E10");
    e.state.cycle.tile_mut(tile).warden = 0;
    let v = e.view();
    assert!(v.tiles[tile as usize].alert);
    assert!(v.tide.iter().any(|t| t.tile == tile && !t.skipped));
    assert!(v.tiles[tile as usize].surge_direction.is_some());
}

/// Chapter three's end (`chapter3_eve`): the scripted tide comes when it said, the medic and the
/// west's defences hold it, chapter four opens. Without anyone stationed and without the
/// watchtower and barricade it is lost, and it comes again until one is held.
#[test]
fn the_first_tide_comes_on_time_and_ends_chapter_three() {
    let mut e = Engine::scene("chapter3_eve", T0, "test").unwrap();
    let e10 = at("E10");
    let planned = e.state.cycle.script.as_ref().unwrap().tides.clone();
    assert_eq!(planned.len(), 1);
    assert_eq!(planned[0].tile, e10);
    // The forecast sees it and says it holds; the tile shows when.
    let v = e.view();
    let first = v.tide.first().expect("the tide is in the forecast");
    assert!(first.tile == e10 && first.held && first.source == at("E11"));
    assert_eq!(v.tiles[e10 as usize].next_surge, Some(planned[0].at));
    let json: serde_json::Value = serde_json::from_str(&e.view_json()).unwrap();
    let tile = &json["tiles"][e10 as usize];
    assert_eq!(tile["surge_source"], at("E11"));
    assert_eq!(tile["surge_direction"], "south");
    assert!(json["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .all(|(i, tile)| i == e10 as usize || tile.get("surge_direction").is_none()));
    assert!(json["tiles"][at("E11") as usize]
        .get("surge_direction")
        .is_none());
    let text = idle_engine::client::textui::term(&mut e, "E10");
    let from_south = idle_engine::t!(
        "cli.term.tile_surge",
        side = idle_engine::t!("cli.tide.direction.south"),
        from = "E11"
    );
    assert!(text.contains(&from_south), "{text}");
    let muster = tile["muster"].as_array().unwrap();
    assert!(muster.iter().any(|m| m["facility"] == "barricade"));
    assert!(muster.iter().any(|m| m["facility"] == "watchtower"));
    for building in muster {
        let supporting = building["tile"].as_u64().unwrap() as usize;
        assert!(json["tiles"][supporting]["holds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["tile"] == e10));
        assert!(
            text.contains(building["facility_ref"]["name"].as_str().unwrap()),
            "{text}"
        );
    }
    e.advance(planned[0].at + 1);
    assert_eq!(e.state.cycle.stats.surges_held, 1);
    assert!(e.state.cycle.script.as_ref().unwrap().tides.is_empty());
    assert!(e.view().tiles[e10 as usize].surge_direction.is_none());
    assert!(e.view().chapter_end.is_none());
    assert!(idle_engine::mech::script::fired(&e.state, "tide_held"));
    assert!(e.view().shows(idle_engine::data::unlocks::System::Craft));
    assert!(e.view().tiles[at("H5") as usize].revealed);
    // Nobody stationed and no defence buildings: lost, and again a while later.
    let mut bare = Engine::scene("chapter3_eve", T0, "test").unwrap();
    let ops: Vec<u32> = bare.state.cycle.operatives().map(|o| o.id.0).collect();
    for op in ops {
        if bare.state.cycle.garrison_on(e10) == Some(op) {
            bare.command(&Command::Garrison { op, tile: None }).unwrap();
        }
    }
    bare.state.cycle.raze(e10);
    bare.state.cycle.raze(at("F10"));
    let text = idle_engine::client::textui::term(&mut bare, "E10");
    assert!(text.contains(&from_south), "{text}");
    for gone in ["barricade", "watchtower"] {
        let name = &content().facility(gone).unwrap().name;
        assert!(!text.contains(name.as_str()), "{text}");
    }
    let at0 = planned[0].at;
    bare.advance(at0 + 1);
    assert_eq!(bare.state.cycle.stats.surges_lost, 1);
    assert!(bare.view().chapter_end.is_none());
    let again = bare.state.cycle.script.as_ref().unwrap().tides.clone();
    assert_eq!(again.len(), 1);
    assert!(again[0].at > at0);
}

/// 自动摆放 (the formal game's; the tutorial no longer teaches it) on chapter three's west with a
/// planning office, a market and the clinic raised a level and pinned: the market sent to the
/// depot goes next to the works, a pinned building stays where it is, and the plan the menu
/// shows is what the command does.
#[test]
fn auto_layout_places_the_market_and_leaves_pins_alone() {
    use idle_engine::mech::layout;
    let mut scene: serde_json::Value =
        serde_json::from_str(include_str!("../scenes/chapter3_eve.json")).unwrap();
    scene["departments"]
        .as_array_mut()
        .unwrap()
        .push("planning_office".into());
    scene["unlock"] = serde_json::json!(["layout"]);
    scene["build"]["G9"] = "market".into();
    scene["levels"] = serde_json::json!({ "E8": 2 });
    scene["pins"] = serde_json::json!(["E8"]);
    let mut e = Engine::scene_from_json(&scene.to_string(), T0, "test").unwrap();
    // Take the market back into the depot and pin the clinic.
    let g9 = at("G9");
    assert_eq!(e.state.cycle.facility_on(g9), Some("market"));
    e.command(&Command::StoreBuilding { tile: g9 }).unwrap();
    assert!(e.state.cycle.building_pinned(at("E8")));
    let d = e.state.cycle.district_of(g9).unwrap();
    let plan = layout::auto_preview(&e.state, d).unwrap();
    assert!(plan.iter().any(|(f, _)| f == "market"), "{plan:?}");
    e.command(&Command::AutoLayout { district: d }).unwrap();
    for (f, tile) in &plan {
        assert_eq!(e.state.cycle.facility_on(*tile), Some(f.as_str()));
    }
    let market = plan.iter().find(|(f, _)| f == "market").unwrap().1;
    let works = |i: u16| {
        e.state
            .cycle
            .facility_on(i)
            .and_then(|f| content().facility(f))
            .is_some_and(|f| f.tags.iter().any(|t| t.id() == "works"))
    };
    assert!(
        board::neighbors(market).any(works),
        "the market links with the works"
    );
    // Again: nothing left to improve, and the pinned clinic never moved.
    assert_eq!(layout::auto_preview(&e.state, d), Some(vec![]));
    assert_eq!(e.state.cycle.facility_on(at("E8")), Some("clinic"));
    assert_eq!(e.state.cycle.building_level(at("E8")), 2);
}

/// Ground the script lays down later (`behind`) carries the tags of what it used to be, like the
/// ground laid at the start.
#[test]
fn ground_opened_later_carries_the_tags_of_its_former_use() {
    let e = tutorial(1);
    let mut s = e.state.clone();
    let map = content()
        .map(&idle_engine::data::start::start().tutorial_map)
        .unwrap();
    let mut later = 0;
    for entry in &map.script {
        for i in idle_engine::mech::mapgen::open(&mut s.cycle, map, &entry.id) {
            later += s.cycle.tile(i).former.is_some() as usize;
        }
    }
    assert!(later > 0, "the tutorial opens no old plots later");
    for (i, t) in s.cycle.tiles() {
        let want: Vec<_> = t
            .former
            .as_deref()
            .and_then(|f| content().facility(f))
            .map(|f| f.tags.clone())
            .unwrap_or_default();
        assert_eq!(s.cycle.plot_tags(i).collect::<Vec<_>>(), want, "tile {i}");
    }
}

/// 编排的当前目标（`mech::script::goal`，#127）：开局就有一个目标；没做到之前一直是它，开着超过
/// 卡住的时长就指出它的格子；做到以后换成下一个，从做到的那一刻重新计时；局面和文字版都看得到。
#[test]
fn the_current_goal_waits_points_when_stalled_and_moves_on() {
    let mut e = tutorial(0);
    let g = e.view().goal.expect("the tutorial opens with a goal");
    assert_eq!(g.since, e.state.cycle.started_at);
    assert!(!g.stalled);
    let first = g.text.clone();
    let text = idle_engine::client::textui::board(&mut e, T0 - 1, &Default::default());
    assert!(text.contains(&first), "the text client shows the goal");

    // Waiting does not change the goal, only stalls it.
    let stall = balance().goal_stall_secs;
    e.advance(e.state.time + stall);
    let g = e.view().goal.unwrap();
    assert_eq!(g.text, first);
    assert!(g.stalled);
    assert_eq!(g.tile, Some(at("I10")));

    // Done: the next goal, open since the moment the first was done.
    let sq = squad(&e);
    e.command(&once(sq, at("I10"))).unwrap();
    let end = e.state.cycle.squad(sq).unwrap().trip.as_ref().unwrap().end;
    e.advance(end);
    let g = e.view().goal.unwrap();
    assert_ne!(g.text, first);
    assert!(g.since > e.state.cycle.started_at && g.since <= end);
    assert!(!g.stalled);
}

/// 当前目标只由送出的时刻算，所以一口气推进和分几段推进、存档往返以后都一样。
#[test]
fn the_current_goal_is_the_same_however_time_is_cut() {
    let mut a = tutorial(3);
    let mut b = tutorial(3);
    let sq = squad(&a);
    for e in [&mut a, &mut b] {
        e.command(&once(sq, at("I10"))).unwrap();
    }
    let t = a.state.time + 300;
    a.advance(t);
    for k in 1..=10 {
        b.advance(b.state.time.max(t - 300 + k * 30));
    }
    let saved = serde_json::to_string(&b.state).unwrap();
    let back: GameState = serde_json::from_str(&saved).unwrap();
    let ga = idle_engine::mech::script::goal(&a.state);
    assert_eq!(ga, idle_engine::mech::script::goal(&b.state));
    assert_eq!(ga, idle_engine::mech::script::goal(&back));
}
