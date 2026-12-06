//! 新家开局“点灯”（#267“12-06 重做”）：家门口的巷子开局就是自己的，先点灯；第一圈按强度分档，
//! 不管先打哪格，第二、三仗都会碰上“打不过”，换站位才赢；第三名队员在换站位赢过以后才来；
//! 东北角的巢要三个人换好站位才打得下；占到五格敌袭来，守住以后才轮到北边的裂隙口。

use idle_engine::client::api::Engine;
use idle_engine::data::board;
use idle_engine::mech::intent::Command;

const T0: i64 = 1_700_000_000;

fn at(l: &str) -> u16 {
    idle_engine::data::unlocks::parse_label(l).unwrap()
}

fn hearth(seed: u64) -> Engine {
    Engine::new_map(seed, T0, "test", "hearth").unwrap()
}

fn squad(e: &Engine) -> u32 {
    e.state.cycle.squads().next().unwrap().id
}

fn wins(e: &Engine, tile: u16) -> bool {
    let p = e.preview_sortie(squad(e), &[tile], false);
    p.ok && p.stopped.is_none()
}

fn fired(e: &Engine, id: &str) -> bool {
    e.state
        .cycle
        .script
        .as_ref()
        .is_some_and(|s| s.fired.iter().any(|x| x == id))
}

/// Every place change of the first squad's lineup the engine accepts; keep the first that turns
/// `tile`'s preview into a win.
fn rearrange_to_win(e: &mut Engine, tile: u16) -> bool {
    let sq = squad(e);
    let ops: Vec<u32> = e.state.cycle.members(sq).collect();
    for op in ops {
        for slot in 0..6u16 {
            let cmd = Command::Arrange {
                squad: sq,
                op,
                slot,
            };
            let mut t = Engine::load(&e.save()).unwrap();
            if t.command(&cmd).is_ok() && wins(&t, tile) {
                e.command(&cmd).unwrap();
                return true;
            }
        }
    }
    false
}

/// 出击一趟 to `tile` and back, then rest at home until everyone is up and at full health (at most
/// ten minutes) so the next preview is at full strength.
fn sortie(e: &mut Engine, tile: u16) {
    let sq = squad(e);
    e.command(&Command::Sortie {
        squad: sq,
        anchors: vec![tile],
        repeat: false,
    })
    .unwrap();
    let end = e.state.cycle.squad(sq).unwrap().trip.as_ref().unwrap().end;
    e.advance(end);
}

fn rest(e: &mut Engine) {
    let mut t = e.state.time;
    let until = t + 600;
    while t < until {
        let v = e.view();
        if v.operatives.iter().all(|o| o.health.hp >= o.health.max) {
            return;
        }
        t += 5;
        e.advance(t);
    }
}

/// 点灯、招下巷子里来的那个人：第一坐开头的两步。
fn light_and_hire(e: &mut Engine) {
    e.command(&Command::Build {
        tile: at("H9"),
        facility: Some("streetlamp".into()),
    })
    .unwrap();
    e.advance(e.state.time + 1);
    let cand = e.state.cycle.candidates[0].id;
    e.command(&Command::Hire { candidate: cand }).unwrap();
}

fn claim(e: &mut Engine, tile: u16) {
    assert!(
        e.state.cycle.is_claimable(tile),
        "{} not claimable",
        board::label(tile)
    );
    let mut t = e.state.time;
    loop {
        let price = idle_engine::mech::cost::claim_price_at(&e.state, tile);
        if e.state.cycle.resources.covers(&price) {
            break;
        }
        t += 5;
        assert!(
            t < e.state.cycle.started_at + 3600,
            "never afforded {}",
            board::label(tile)
        );
        e.advance(t);
    }
    e.command(&Command::Claim {
        tile,
        garrison: None,
    })
    .unwrap();
}

#[test]
fn the_alley_is_ours_and_dark_until_the_lamp() {
    let mut e = hearth(0);
    let alley = at("H9");
    assert!(e.state.cycle.is_owned(alley));
    assert!(e.state.cycle.is_housing(alley));
    assert_eq!(e.state.cycle.operatives().count(), 1);
    assert!(!fired(&e, "lit"));
    e.command(&Command::Build {
        tile: alley,
        facility: Some("streetlamp".into()),
    })
    .unwrap();
    e.advance(T0 + 1);
    assert!(fired(&e, "lit"), "lighting the lamp fires the first beat");
    assert_eq!(
        e.state.cycle.candidates.len(),
        1,
        "someone from the alley wants to join"
    );
}

/// The first ring in grades: two easy tiles win as the pair stands; three need the pair to swap;
/// one needs a third person; the nest needs three, swapped.
#[test]
fn the_first_ring_comes_in_grades() {
    for seed in 0..6 {
        let mut e = hearth(seed);
        light_and_hire(&mut e);
        for l in ["G8", "I9"] {
            assert!(wins(&e, at(l)), "seed {seed}: {l} should be easy");
        }
        for l in ["H7", "I8", "G9", "G7", "I7"] {
            assert!(
                !wins(&e, at(l)),
                "seed {seed}: {l} should not fall as the pair stands"
            );
        }
        for l in ["H7", "I8", "G9"] {
            let mut t = Engine::load(&e.save()).unwrap();
            assert!(
                rearrange_to_win(&mut t, at(l)),
                "seed {seed}: no swap wins {l}"
            );
        }
        for l in ["G7", "I7"] {
            let mut t = Engine::load(&e.save()).unwrap();
            assert!(
                !rearrange_to_win(&mut t, at(l)),
                "seed {seed}: the pair alone took {l}"
            );
        }
    }
}

/// The first sitting as a player plays it: lamp, the easy tiles first (the worst order for the
/// lesson), then the swap, the third person, the nest, the raid.
#[test]
fn the_first_sitting_plays_through() {
    for seed in 0..4 {
        let mut e = hearth(seed);
        light_and_hire(&mut e);
        for l in ["G8", "I9"] {
            assert!(wins(&e, at(l)), "seed {seed}: {l}");
            sortie(&mut e, at(l));
            claim(&mut e, at(l));
            rest(&mut e);
        }
        assert!(
            !fired(&e, "third"),
            "seed {seed}: no third person before the swap"
        );
        // Whatever is left of the ring needs a swap now.
        let lineup = at("H7");
        assert!(!wins(&e, lineup), "seed {seed}");
        assert!(rearrange_to_win(&mut e, lineup), "seed {seed}");
        sortie(&mut e, lineup);
        claim(&mut e, lineup);
        e.advance(e.state.time + 1);
        assert!(fired(&e, "formation") && fired(&e, "third"), "seed {seed}");
        let cand = e.state.cycle.candidates[0].id;
        e.command(&Command::Hire { candidate: cand }).unwrap();
        assert_eq!(e.state.cycle.members(squad(&e)).count(), 3, "seed {seed}");
        rest(&mut e);
        let tile = at("G7");
        if !wins(&e, tile) {
            assert!(
                rearrange_to_win(&mut e, tile),
                "seed {seed}: three cannot take G7"
            );
        }
        sortie(&mut e, tile);
        claim(&mut e, tile);
        rest(&mut e);
        // 巢进小地图逐个击破（#288 野格清剿）。
        let nest = at("I7");
        assert!(
            e.view().missions.sweeps.iter().any(|x| x.tile == nest),
            "seed {seed}: the nest is offered"
        );
        e.command(&Command::Sweep {
            squad: squad(&e),
            tile: nest,
            potions: 0,
        })
        .unwrap();
        for _ in 0..6 {
            if e.state.cycle.errand.is_none() {
                break;
            }
            e.command(&Command::MissionFight).unwrap();
        }
        assert!(
            e.state.cycle.is_claimable(nest),
            "seed {seed}: nest cleared"
        );
        claim(&mut e, nest);
        rest(&mut e);
        assert!(
            fired(&e, "nest") && fired(&e, "raid_warning"),
            "seed {seed}"
        );
        // A few minutes of game time to here (the player's reading time comes on top).
        assert!(
            e.state.time - T0 < 600,
            "seed {seed}: {}s",
            e.state.time - T0
        );
        let at0 = e.state.cycle.script.as_ref().unwrap().tides[0].at;
        // Left alone, the raid takes the alley's lamp out; one stationed there holds it.
        let mut bare = Engine::load(&e.save()).unwrap();
        bare.advance(at0 + 1);
        assert_eq!(
            bare.state.cycle.stats.surges_lost, 1,
            "seed {seed}: the bare alley falls"
        );
        let op = e.state.cycle.members(squad(&e)).last().unwrap();
        e.command(&Command::Garrison {
            op,
            tile: Some(at("H9")),
        })
        .unwrap();
        e.advance(at0 + 1);
        assert_eq!(
            e.state.cycle.stats.surges_held, 1,
            "seed {seed}: one stationed holds"
        );
        assert!(fired(&e, "raid_held"), "seed {seed}");
    }
}

/// 招募在前期（设计者 12-06）：点灯就来一个人；街区有人上工以后，自己也会冒候选。
#[test]
fn candidates_come_early() {
    let mut e = hearth(0);
    e.command(&Command::Build {
        tile: at("H9"),
        facility: Some("streetlamp".into()),
    })
    .unwrap();
    let cand = e.state.cycle.candidates[0].id;
    e.command(&Command::Hire { candidate: cand }).unwrap();
    sortie(&mut e, at("I9"));
    claim(&mut e, at("I9"));
    let mut t = e.state.time;
    while e.state.cycle.candidates.is_empty() && t < T0 + 3600 {
        t += 10;
        e.advance(t);
    }
    assert!(
        !e.state.cycle.candidates.is_empty(),
        "the alley's district grows a candidate"
    );
}
