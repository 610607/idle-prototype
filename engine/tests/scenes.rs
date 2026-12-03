//! 调试场景（docs/debug.md，`mech/scene.rs`）：每个内置场景都搭得出来、存读档往返不变、往后推
//! 一段不崩；坏场景报得出错在哪；导出的场景搭得回来。
use idle_engine::data::board;
use idle_engine::data::scene;
use idle_engine::kernel::save;
use idle_engine::mech::query::Post;
use idle_engine::mech::scene::{build, build_named, export};
use idle_engine::mech::sim;
use idle_engine::mech::state::{Cycle, GameState, Phase};

const T0: i64 = 1_700_000_000;

fn built(name: &str) -> GameState {
    build_named(name, T0, "test").unwrap_or_else(|e| panic!("scene {name}: {e}"))
}

fn from_json(json: &str) -> Result<GameState, String> {
    build(&scene::parse(json)?, T0, "test")
}

#[test]
fn every_scene_file_is_listed_and_holds_no_text() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            assert!(
                !text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                "{} has display text",
                p.display()
            );
            p.file_stem().unwrap().to_string_lossy().to_string()
        })
        .collect();
    files.sort();
    let listed: Vec<String> = scene::names().map(String::from).collect();
    assert_eq!(
        files, listed,
        "engine/scenes/ and the list in data/scene.rs differ"
    );
}

#[test]
fn every_scene_builds_saves_loads_and_plays_on() {
    for name in scene::names() {
        let mut s = built(name);
        assert!(s.debug, "{name}: a scene is a debug game");
        assert_eq!(s.cycle.phase, Phase::Active, "{name}");
        // Save and load give the same game, which goes on the same way.
        let json = save::encode(&s);
        let mut back: GameState = save::decode(&json).unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(save::encode(&back), json, "{name}: round trip");
        assert!(back.debug, "{name}: the mark is saved");
        let to = s.time + s.cycle.pace().hour_secs() * 3;
        sim::advance(&mut s, to);
        sim::advance(&mut back, to);
        assert_eq!(
            save::encode(&s),
            save::encode(&back),
            "{name}: the loaded copy plays on alike"
        );
    }
}

#[test]
fn scenes_build_what_they_say() {
    let s = built("midgame");
    let cy = &s.cycle;
    assert_eq!(cy.squad_count(), 2);
    assert_eq!(cy.roster_size(), 6);
    assert!(cy.holds_doctrine("react"));
    assert_eq!(cy.owned_tiles().count(), 9, "HQ and the first ring");
    assert_eq!(s.time, T0);
    assert_eq!(s.time - cy.started_at, 30 * 3600);
    assert_eq!(idle_engine::mech::pressure::threat(&s), 100);

    let s = built("research_pick");
    assert_eq!(s.cycle.research_offers.len(), 3);

    let s = built("chapter2_reaction");
    let cy = &s.cycle;
    assert!(!cy.holds_doctrine("react"), "reactions need no doctrine");
    assert_eq!(cy.roster_size(), 3, "vanguard, striker, marksman");
    assert!(cy.candidates().next().is_none());

    let s = built("surge_eve");
    let tide = sim::forecast(&s, 3600);
    let first = tide.iter().map(|x| x.t).min().expect("a surge is coming");
    assert!(first - s.time <= 300, "the surge is minutes away");
    assert!(tide
        .iter()
        .filter(|x| x.t == first)
        .all(|x| board::label(x.tile) == "H7" && x.held));
    assert!(s.cycle.garrisons().any(|(_, t)| board::label(t) == "H7"));

    let s = built("low_medicine");
    let low = s
        .cycle
        .operatives()
        .filter(|o| o.fighter().damage > 0)
        .count();
    assert_eq!(low, 2);

    // Chapter four in front of the core: the pick of three, the tide held, reactions known.
    let s = built("chapter4_heart");
    let cy = &s.cycle;
    assert_eq!(cy.research_offers.len(), 3);
    assert!(cy.stats.surges_held >= 1, "the chapter three tide is held");
    assert!(s.org.codex.contains_key("lock_on"));
    assert!(cy
        .squad_at(0)
        .anchors
        .iter()
        .any(|t| board::label(*t) == "H5"));
    assert!(
        idle_engine::mech::stash::crafters(&s).next().is_some(),
        "the workshop can make one"
    );

    // A tide minutes away with buildings of three kinds coming in to the defence.
    let s = built("tide_entry");
    let tide = sim::forecast(&s, 3600);
    let first = tide.iter().map(|x| x.t).min().expect("a surge is coming");
    assert!(first - s.time <= 120);
    assert!(tide
        .iter()
        .any(|x| x.t == first && board::label(x.tile) == "H6"));

    // Gear in the store and a workshop: making and taking apart.
    let s = built("workshop_stock");
    assert_eq!(s.cycle.inventory().count(), 3);
    assert!(idle_engine::mech::stash::crafters(&s).next().is_some());

    // A squad out with a change of lineup held for when it is back, and taken up then.
    let mut s = built("squad_swap");
    let sq = s.cycle.squad_at(0);
    assert!(sq.trip.is_some(), "out on its route");
    let held = sq.pending.clone().expect("a lineup held");
    assert_eq!(held.len(), 3);
    let end = sq.trip.as_ref().unwrap().end;
    sim::advance(&mut s, end);
    let mut now: Vec<u32> = s.cycle.members(s.cycle.squad_at(0).id).collect();
    let mut want = held;
    now.sort_unstable();
    want.sort_unstable();
    assert_eq!(now, want, "taken up when it is back");
}

#[test]
fn duplicate_squad_members_are_rejected_and_old_pending_lineups_apply_once() {
    use idle_engine::client::api::Engine;
    use idle_engine::mech::intent::Command;

    for scene in ["squad_swap", "workshop_stock"] {
        let mut game = Engine::from_state(built(scene));
        let squad = game.state.cycle.squad_at(0).id;
        assert_eq!(
            game.state.cycle.squad(squad).unwrap().trip.is_some(),
            scene == "squad_swap"
        );
        let member = game.state.cycle.members(squad).next().unwrap();
        let before = game.save();
        assert!(game
            .command(&Command::SetSquad {
                squad,
                members: vec![member, member]
            })
            .is_err());
        assert_eq!(game.save(), before);
    }

    let mut state = built("squad_swap");
    let squad = state.cycle.squad_at(0);
    let (id, end) = (squad.id, squad.trip.as_ref().unwrap().end);
    let held = squad.pending.as_ref().unwrap();
    let (a, b) = (held[1], held[2]);
    state.squad_mut(id).unwrap().pending = Some(vec![a, a, b]);
    let mut game = Engine::load(&save::encode(&state)).unwrap();
    game.advance(end);
    let mut members: Vec<_> = game.state.cycle.members(id).collect();
    members.sort_unstable();
    let mut wanted = [a, b];
    wanted.sort_unstable();
    assert_eq!(members, wanted);
    for member in wanted {
        assert_eq!(
            game.state
                .events
                .iter()
                .filter(|e| e.op == Some(member) && e.text.key == "event.squad.swap_in")
                .count(),
            1
        );
    }
}

#[test]
fn bad_scenes_say_what_is_wrong() {
    let err = |j: &str| from_json(j).err().unwrap();
    assert!(err(r#"{"crew":[{"class":"nobody"}]}"#).contains("nobody"));
    assert!(err(r#"{"own":["Z99"]}"#).contains("Z99"));
    assert!(err(r#"{"doctrines":["no_such"]}"#).contains("no_such"));
    assert!(err(r#"{"resources":{"gold":5}}"#).contains("gold"));
    assert!(err(r#"{"map":"atlantis"}"#).contains("atlantis"));
    assert!(err(r#"{"not_a_field":1}"#).contains("not_a_field"));
    assert!(build_named("no_such_scene", T0, "test").is_err());
}

/// Where an operative stands, with the squad as its position in the squad list (squad numbers
/// differ between two games).
fn post(c: &Cycle, o: &idle_engine::mech::state::Operative) -> (u8, usize) {
    match c.post(o) {
        Post::Squad { squad } => (1, c.squads().position(|s| s.id == squad).unwrap()),
        Post::Garrison { tile } => (2, tile as usize),
        Post::Idle => (0, 0),
    }
}

/// What a game exports as a scene builds into the same board, crew and holdings.
#[test]
fn exported_scenes_build_back() {
    for name in [
        "midgame",
        "collapse_eve",
        "chapter2_reaction",
        "surge_eve",
        "squad_swap",
    ] {
        let s = built(name);
        let json = export(&s).to_json();
        let back = from_json(&json).unwrap_or_else(|err| panic!("{name}: {err}\n{json}"));
        let (a, b) = (&s.cycle, &back.cycle);
        let owned = |c: &Cycle| c.owned_tiles().collect::<Vec<_>>();
        assert_eq!(owned(a), owned(b), "{name}");
        assert_eq!(a.roster_size(), b.roster_size(), "{name}");
        assert_eq!(a.held_doctrines(), b.held_doctrines(), "{name}");
        assert_eq!(a.resources, b.resources, "{name}");
        for (x, y) in a.operatives().zip(b.operatives()) {
            assert_eq!(x.def, y.def, "{name}");
            assert_eq!(x.persona().traits, y.persona().traits, "{name}");
            assert_eq!(x.persona().stats, y.persona().stats, "{name}");
            assert_eq!(post(a, x), post(b, y), "{name}");
        }
        assert_eq!(s.org.codex, back.org.codex, "{name}");
        let pending = |c: &Cycle| c.squads().map(|q| q.pending.clone()).collect::<Vec<_>>();
        assert_eq!(pending(a), pending(b), "{name}");
    }
}

/// 场景许诺的结果（`promise`：说明里写的“往东打就能打出第一次反应”这类）照着打一遍都兑现
/// （issue 5：`chapter2_reaction` 说 I7 能打出第一次反应，实际是 0 次）。
#[test]
fn every_scene_keeps_its_promises() {
    let mut checked = 0;
    for name in scene::names() {
        let def = scene::get(name).unwrap().unwrap();
        let s = built(name);
        let bad = idle_engine::mech::promise::broken(&s, &def.head.promise);
        assert!(bad.is_empty(), "scene {name}: {bad:?}");
        checked += def.head.promise.len();
    }
    assert!(checked >= 2, "{checked} promises");
}

#[test]
fn a_route_promise_checks_the_pass_reaction_before_the_fight() {
    use idle_engine::data::maps::Promise;
    use idle_engine::mech::promise;

    let s = built("chapter4_heart");
    let mut p: Promise =
        serde_json::from_str(r#"{"fight":"H5","via":["J7"],"pass":"pass_academic"}"#).unwrap();
    assert_eq!(promise::check(&s, &p), Ok(()));
    p.pass = Some("lock_on".into());
    let err = promise::check(&s, &p).unwrap_err();
    assert!(
        err.contains("did not trigger lock_on before the fight"),
        "{err}"
    );
}

#[test]
fn a_queued_route_uses_the_lineup_that_will_actually_leave() {
    use idle_engine::client::api::Engine;
    use idle_engine::mech::intent::Command;
    let mut game = Engine::from_state(built("squad_swap"));
    let sq = game.state.cycle.squad_at(0);
    let (id, anchors) = (sq.id, sq.anchors.clone());
    let trip = serde_json::to_value(sq.trip.as_ref().unwrap()).unwrap();
    let held = sq.pending.clone().unwrap();
    game.command(&Command::SetSquad {
        squad: id,
        members: vec![],
    })
    .unwrap();
    let order = Command::Sortie {
        squad: id,
        anchors: anchors.clone(),
        repeat: true,
    };
    let before = game.save();
    let forecast = game.preview_sortie(id, &anchors, true);
    assert!(!forecast.ok);
    assert_eq!(forecast.error, game.command(&order).err());
    assert_eq!(game.save(), before);
    game.command(&Command::SetSquad {
        squad: id,
        members: held,
    })
    .unwrap();
    assert!(game.preview_sortie(id, &anchors, true).ok);
    game.command(&order).unwrap();
    assert_eq!(
        serde_json::to_value(game.state.cycle.squad(id).unwrap().trip.as_ref().unwrap()).unwrap(),
        trip
    );
}

/// 强攻也按下一趟出门的人判断（和出击一样，`routes::next_members`）：在外的小队把回来后的名单
/// 换成空的，强攻被拒、局面不动；换回有人的名单，强攻就接下。
#[test]
fn an_assault_counts_the_lineup_that_will_actually_leave() {
    use idle_engine::client::api::Engine;
    use idle_engine::mech::intent::Command;
    let mut game = Engine::from_state(built("squad_swap"));
    let sq = game.state.cycle.squad_at(0);
    let id = sq.id;
    assert!(sq.trip.is_some() && !sq.next_route().is_empty());
    let held = sq.pending.clone().unwrap();
    game.command(&Command::SetSquad {
        squad: id,
        members: vec![],
    })
    .unwrap();
    assert!(
        game.state.cycle.members(id).next().is_some(),
        "the squad out still has the people it left with"
    );
    // The views do not offer what the command would refuse.
    let offered = |game: &mut Engine| {
        game.view()
            .squads
            .iter()
            .find(|s| s.id == id)
            .unwrap()
            .assault
    };
    assert!(!offered(&mut game));
    let before = game.save();
    assert_eq!(
        game.command(&Command::Assault { squad: id }),
        Err(idle_engine::t!("err.assault_no_route"))
    );
    assert_eq!(game.save(), before);
    game.command(&Command::SetSquad {
        squad: id,
        members: held,
    })
    .unwrap();
    assert!(offered(&mut game));
    game.command(&Command::Assault { squad: id }).unwrap();
    assert!(game.state.cycle.squad(id).unwrap().force);
    assert!(!offered(&mut game), "ordered once, not offered again");
}

#[test]
fn the_next_crews_fog_walker_controls_both_route_filling_and_ordering() {
    use idle_engine::client::api::Engine;
    use idle_engine::mech::intent::Command;
    let mut game = Engine::from_state(built("squad_swap"));
    let sq = game.state.cycle.squad_at(0);
    let (id, tile) = (sq.id, sq.anchors[0]);
    let current: Vec<_> = game.state.cycle.members(id).collect();
    let next = *sq
        .pending
        .as_ref()
        .unwrap()
        .iter()
        .find(|m| !current.contains(m))
        .unwrap();
    for op in game.state.cycle.roster_ids() {
        let persona = game.state.op_mut(op).unwrap().persona_mut();
        persona.traits.clear();
        persona.exp_traits.clear();
    }
    game.state
        .op_mut(next)
        .unwrap()
        .persona_mut()
        .traits
        .push("fog_sight".into());
    game.state.cycle.tile_mut(tile).revealed = false;
    for (members, allowed) in [(vec![next], true), (current, false)] {
        game.command(&Command::SetSquad { squad: id, members })
            .unwrap();
        assert_eq!(game.preview_sortie(id, &[tile], true).ok, allowed);
        assert_eq!(
            game.command(&Command::Sortie {
                squad: id,
                anchors: vec![tile],
                repeat: true
            })
            .is_ok(),
            allowed
        );
    }
}

#[test]
fn route_preview_observes_the_same_unlock_as_issuing_the_order() {
    use idle_engine::client::api::Engine;
    use idle_engine::mech::intent::Command;
    let mut game = Engine::from_state(built("tutorial_start"));
    let squad = game.state.cycle.squad_at(0).id;
    let hq = idle_engine::data::board::hq();
    for anchors in [vec![hq], vec![]] {
        let forecast = game.preview_sortie(squad, &anchors, true);
        assert!(!forecast.ok);
        assert_eq!(
            forecast.error,
            game.command(&Command::Sortie {
                squad,
                anchors,
                repeat: true
            })
            .err()
        );
    }
}
