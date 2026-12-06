//! 调试命令和调试入口（docs/debug.md，`mech/debug.rs`、`client/debug.rs`）：调试命令改得动局面，
//! 并把局面标成调试局；没做成的命令说清为什么、局面不动；正常局不带标记。
use idle_engine::client::api::Engine;
use idle_engine::client::textui;
use idle_engine::data::scene::parse_label;
use idle_engine::mech::state::EventKind;

const T0: i64 = 1_700_000_000;

/// What a catalog line says before its first unfilled parameter, without the indent: the words a
/// test looks for, taken from `locales/` rather than written into the test.
fn lead(line: &str) -> &str {
    line.split('{').next().unwrap_or_default().trim()
}

fn ok(e: &mut Engine, json: &str) {
    let ack = e.debug_json(json);
    assert!(ack.contains("\"ok\":true"), "{json}: {ack}");
}

#[test]
fn normal_games_carry_no_mark_and_scenes_do() {
    let mut e = textui::new_game(0);
    assert!(!e.is_debug());
    assert!(!e.save().contains("\"debug\""), "a normal save has no mark");
    assert!(!e.view_json().contains("\"debug\""));
    let mut s = Engine::scene("midgame", T0, "test").unwrap();
    assert!(s.is_debug() && s.view().debug);
    assert!(s.save().contains("\"debug\":true"));
}

#[test]
fn info_lists_surge_details_even_without_tile_tags() {
    use idle_engine::data::board;
    use idle_engine::mech::intent::Command;
    use idle_engine::mech::state::Terrain;

    let mut e = Engine::new(0, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let hq = e
        .state
        .cycle
        .tiles()
        .find(|(_, tile)| tile.terrain == Terrain::Hq)
        .unwrap()
        .0;
    assert!(!e.glossary().tiles.iter().any(|tile| tile.tile == hq));
    let label = board::label(hq);
    let surge = idle_engine::t!("cli.term.tile_surge");
    let detail = textui::term(&mut e, &label);
    let direction = detail
        .lines()
        .find(|line| line.contains(lead(&surge)))
        .expect("the headquarters has a regular tide");
    let header = idle_engine::t!("cli.term.tile_head", tile = label);
    let info = textui::info(&mut e);
    assert_eq!(info.matches(&header).count(), 1);
    let card = info.split_once(&header).unwrap().1;
    assert_eq!(card.lines().nth(1), Some(direction));

    let mut patrol = Engine::from_state(e.state.clone());
    patrol.state.cycle.build(hq, "streetlamp");
    let squad = patrol.state.cycle.squad_at(0).id;
    patrol
        .command(&Command::Sortie {
            squad,
            anchors: vec![hq],
            repeat: true,
        })
        .unwrap();
    let trip = patrol.state.cycle.squad_at(0).trip.as_ref().unwrap();
    assert!(trip.patrol && trip.walked.contains(&hq));
    let returns_at = trip.end;
    patrol.state.cycle.tile_mut(hq).warden = 0;
    let forecast = patrol.view();
    let tile = &forecast.tiles[hq as usize];
    assert!(tile.alert);
    let attack = forecast.tide.iter().find(|t| t.tile == hq).unwrap();
    assert!(returns_at < attack.t && !attack.skipped && attack.warden_before > 0);
    assert!(tile.surge_direction.is_some());
    assert!(tile
        .muster
        .iter()
        .any(|m| m.tile == hq && m.facility == "streetlamp"));
    assert!(tile.holds.iter().any(|h| h.tile == hq));
    let side = serde_json::to_value(tile.surge_direction.unwrap()).unwrap();
    let side = idle_engine::t!(&format!("cli.tide.direction.{}", side.as_str().unwrap()));
    let from = board::label(attack.source);
    let lamp = &idle_engine::data::content()
        .facility("streetlamp")
        .unwrap()
        .name;
    let muster = idle_engine::t!(
        "cli.term.tile_muster",
        list = idle_engine::t!("cli.muster.item", tile = label, building = lamp)
    );
    let holds = format!("{}{label}", lead(&idle_engine::t!("cli.term.tile_holds")));
    let detail = textui::term(&mut patrol, &label);
    assert!(detail.contains(&idle_engine::t!(
        "cli.term.tile_surge",
        side = side,
        from = from
    )));
    assert!(detail.contains(lead(&muster)), "{detail}");
    assert!(detail.contains(&holds), "{detail}");
    patrol.advance(attack.t + 1);
    assert!(
        patrol
            .state
            .cycle
            .rows_hit
            .get("defend_market")
            .copied()
            .unwrap_or(0)
            > 0
    );

    e.state.cycle.tile_mut(hq).warden = 0;
    let mut e = Engine::from_state(e.state);
    let view = e.view();
    let tile = &view.tiles[hq as usize];
    assert!(tile.alert && tile.border && tile.surge_source.is_some());
    assert!(view.tide.iter().any(|t| t.tile == hq && t.skipped));
    assert!(tile.surge_direction.is_none());
    assert!(tile.muster.is_empty() && tile.holds.is_empty());
    assert!(!textui::term(&mut e, &label).contains(lead(&surge)));
    assert!(!textui::info(&mut e).contains(&header));

    let mut no_patrol = Engine::from_state(e.state);
    no_patrol.state.cycle.build(hq, "streetlamp");
    let view = no_patrol.view();
    let tile = &view.tiles[hq as usize];
    assert!(view.tide.iter().any(|t| t.tile == hq && t.skipped));
    assert!(tile.muster.is_empty() && tile.holds.is_empty());
}

#[test]
fn debug_commands_change_the_game_and_mark_it() {
    let mut e = textui::new_game(0);
    let scrap = e.state.cycle.resources[idle_engine::data::Res::get("scrap")];
    ok(&mut e, r#"{"dbg":"give","resources":{"scrap":100}}"#);
    assert_eq!(
        e.state.cycle.resources[idle_engine::data::Res::get("scrap")],
        scrap + 100
    );
    assert!(e.is_debug());
    // An operative: wounds, tags, gear.
    let op = e.state.cycle.roster_ids()[0];
    ok(
        &mut e,
        &format!(
            r#"{{"dbg":"op","op":{op},"set":{{"hp_pct":25,"tags":{{"shock":2}},"item":"riot_shield"}}}}"#
        ),
    );
    let o = e.state.op(op).unwrap();
    assert!(o.fighter().damage > 0);
    assert_eq!(o.fighter().tags.len(), 1);
    assert_eq!(e.state.cycle.equipment(o), Some("riot_shield"));
    // Claim a tile next to HQ, surge it, skip time.
    ok(&mut e, r#"{"dbg":"claim","tile":"H7"}"#);
    assert!(e.state.cycle.is_owned(parse_label("H7").unwrap()));
    ok(&mut e, r#"{"dbg":"surge","tile":"H7"}"#);
    let t = e.state.time;
    ok(&mut e, r#"{"dbg":"skip","hours":2}"#);
    assert_eq!(e.state.time, t + 7200);
    // Research pick and a patch.
    ok(&mut e, r#"{"dbg":"research"}"#);
    assert_eq!(e.state.cycle.research_offers.len(), 3);
    ok(
        &mut e,
        r#"{"dbg":"patch","patch":{"doctrines":["react"],"threat":300}}"#,
    );
    assert_eq!(idle_engine::mech::pressure::threat(&e.state), 300);
    // Swap in a scene.
    ok(&mut e, r#"{"dbg":"scene","name":"research_pick"}"#);
    assert_eq!(e.state.cycle.research_offers.len(), 3);
    assert!(Engine::load(&e.save()).is_ok());
}

#[test]
fn refused_debug_commands_say_why_and_change_nothing() {
    let mut e = textui::new_game(0);
    let before = e.save();
    for (json, says) in [
        (r#"{"dbg":"give","resources":{"gold":1}}"#, "gold"),
        (r#"{"dbg":"nope"}"#, "nope"),
        // The first doctrine is fine, the second is not: nothing of the patch stays.
        (
            r#"{"dbg":"patch","patch":{"doctrines":["react","no_such"]}}"#,
            "no_such",
        ),
        (r#"{"dbg":"op","op":999,"set":{}}"#, ""),
    ] {
        let ack = e.debug_json(json);
        assert!(
            ack.contains("\"ok\":false") && ack.contains(says),
            "{json}: {ack}"
        );
        assert_eq!(e.save(), before, "{json} changed the game");
    }
    assert!(!e.is_debug());
}

/// The battle sandbox: a report with its full log, nothing changed; it fights the squad, a
/// hand-written crew, a tile's enemies or hand-written waves.
#[test]
fn the_sandbox_fights_and_changes_nothing() {
    let mut e = Engine::scene("reaction_squad", T0, "test").unwrap();
    let before = e.save();
    let drone =
        r#"{"dbg":"fight","enemies":[["rust_drone","grey_hound"]],"level":2,"full_hp":true}"#;
    for json in [
        r#"{"dbg":"fight","tile":"I6","full_hp":true}"#,
        drone,
        r#"{"dbg":"fight","crew":[{"class":"vanguard"},{"class":"medic"}],"enemies":[["lamp_ghoul"]]}"#,
    ] {
        let ack = e.debug_json(json);
        assert!(
            ack.contains("\"report\"") && ack.contains("\"log\""),
            "{json}: {ack}"
        );
    }
    assert_eq!(e.save(), before, "the sandbox changes nothing");
    // This squad sets off three kinds of reaction against a drone and a hound.
    let out = e.debug(&serde_json::from_str(drone).unwrap()).unwrap();
    let kinds = out.report.unwrap().reactions.len();
    assert!(kinds >= 3, "{kinds} kinds of reaction");
    // Nothing to fight (headquarters, no enemies written), an unknown enemy: said why.
    let ack = e.debug_json(r#"{"dbg":"fight"}"#);
    assert!(ack.contains("\"ok\":false"), "{ack}");
    let ack = e.debug_json(r#"{"dbg":"fight","enemies":[["dragon"]]}"#);
    assert!(ack.contains("dragon"), "{ack}");
}

#[test]
fn sandbox_uses_the_same_equipment_wounds_and_tags_as_the_roster() {
    use idle_engine::mech::sandbox::{fight, FightSpec};
    let member = serde_json::json!({"class":"vanguard","traits":[],"rarity":1,"hp_pct":25,"item":"riot_shield","tags":{"erosion":2}});
    let mut scene_member = member.clone();
    scene_member["squad"] = 0.into();
    let scene = serde_json::json!({"seed":0,"crew":[scene_member]});
    let game = Engine::scene_from_json(&scene.to_string(), T0, "test").unwrap();
    let saved = game.save();
    let first = |spec: &FightSpec| {
        let report = fight(&game.state, spec).unwrap();
        report
            .log
            .into_iter()
            .find(|e| e.kind == idle_engine::mech::battle::report::LogKind::Wave)
            .unwrap()
            .snap
            .remove(0)
    };
    let mut hand: FightSpec =
        serde_json::from_value(serde_json::json!({"crew":[member],"enemies":[["grey_hound"]]}))
            .unwrap();
    // The roster member and hand-written member roll separately; set all base stats equally.
    let persona = game.state.cycle.operatives().next().unwrap().persona();
    hand.crew[0].stats = idle_engine::data::Stat::all()
        .map(|s| (s.id().to_owned(), persona.stats[s.idx()]))
        .collect();
    let roster = FightSpec {
        crew: vec![],
        ..hand.clone()
    };
    let (a, b) = (first(&hand), first(&roster));
    assert_eq!(
        a.tags[idle_engine::data::Tag::named("erosion").unwrap().idx()],
        2
    );
    assert_eq!((a.hp, a.max_hp, a.tags), (b.hp, b.max_hp, b.tags));
    assert_eq!(a.hp, (a.max_hp / 4).max(1));
    hand.crew[0].down = true;
    assert!(fight(&game.state, &hand).is_err());
    hand.full_hp = true;
    let full = first(&hand);
    assert_eq!(full.hp, full.max_hp);
    hand.crew[0].item = Some("unknown-item".into());
    assert!(fight(&game.state, &hand).is_err());
    assert_eq!(game.save(), saved);
}

/// 战报诊断（`BattleReport::trouble`）是从一仗的账里通用归纳的：在一批编队和敌人的组合上，
/// 账对得上（我方的反应加敌人在我方身上打出的就是全部）、只诊断没打赢或赢得吃力的仗、说的原因
/// 确实在账里；并且“敌人在我方身上打出反应”这一类真的会被诊断出来（issue 7 第 3 点）。不为哪个
/// 敌人、哪种反应写特例，所以这里也不点名：职业和敌人都是整张表遍历。
#[test]
fn diagnosis_is_read_off_the_fight() {
    use idle_engine::data::content;
    use idle_engine::data::scene::OpSpec;
    use idle_engine::mech::battle::report::Trouble;
    use idle_engine::mech::sandbox::{fight, FightSpec};
    let e = Engine::scene("reaction_squad", T0, "test").unwrap();
    let c = content();
    let classes: Vec<&String> = c.classes.keys().collect();
    let foes: Vec<&String> = c.enemies.keys().collect();
    let hard = idle_engine::data::balance().diagnose_hard_bp;
    let mut seen_foe_rows = 0;
    let mut diagnosed = std::collections::BTreeMap::<&str, u32>::new();
    for (i, a) in classes.iter().enumerate() {
        // Each class with the next one round the table: every class fights twice.
        let b = classes[(i + 1) % classes.len()];
        for f in &foes {
            for level in [2, 4] {
                let spec = FightSpec {
                    crew: vec![
                        OpSpec {
                            class: Some((*a).clone()),
                            ..Default::default()
                        },
                        OpSpec {
                            class: Some(b.clone()),
                            ..Default::default()
                        },
                    ],
                    enemies: vec![vec![(*f).clone(), (*f).clone()]],
                    level: Some(level),
                    ..Default::default()
                };
                let Ok(r) = fight(&e.state, &spec) else {
                    continue;
                };
                // The books add up.
                let total: u32 = r.reactions.iter().map(|x| x.1).sum();
                let ours: u32 = r.our_reactions().iter().map(|x| x.1).sum();
                let theirs: u32 = r.foe_reactions.iter().map(|x| x.1).sum();
                assert_eq!(total, ours + theirs, "{a}+{b} vs {f}");
                seen_foe_rows += (theirs > 0) as u32;
                let Some(t) = r.trouble() else { continue };
                assert!(!r.won() || r.lost_bp() >= hard, "{a}+{b} vs {f}: {t:?}");
                let kind = match &t {
                    Trouble::Blocked { bp, .. } => {
                        assert!(r.shields.absorbed > 0 && *bp == r.shields.share_bp());
                        "blocked"
                    }
                    Trouble::FoeReaction { row, n } => {
                        assert!(r.foe_reactions.contains(&(row.clone(), *n)));
                        "foe_reaction"
                    }
                    Trouble::Unused { tag, n } => {
                        assert!(r.unmet.contains(&(*tag, *n)));
                        assert!(r.our_reactions().iter().all(|(id, _)| {
                            c.reaction(id)
                                .and_then(|x| x.pair())
                                .is_none_or(|(x, y)| x != *tag && y != *tag)
                        }));
                        "unused"
                    }
                };
                *diagnosed.entry(kind).or_default() += 1;
            }
        }
    }
    assert!(
        seen_foe_rows > 0,
        "no foe ever set a reaction off on the squad"
    );
    assert!(
        diagnosed.get("foe_reaction").copied().unwrap_or(0) > 0,
        "a reaction the foes set off on us is never the diagnosis: {diagnosed:?}"
    );
    eprintln!("diagnosed: {diagnosed:?}, fights with foe reactions: {seen_foe_rows}");
}

#[test]
fn surge_diagnosis_is_read_off_the_fight() {
    use idle_engine::data::{balance, content};
    use idle_engine::mech::battle::report::Trouble;
    use idle_engine::mech::{economy, world};
    use serde_json::json;
    use std::collections::BTreeSet;

    let mut scene: serde_json::Value =
        serde_json::from_str(include_str!("../scenes/surge_eve.json")).unwrap();
    let tile = parse_label("H7").unwrap();
    let c = content();
    let b = balance();
    let mut kinds = BTreeSet::new();
    let mut shown = BTreeSet::new();
    let mut easy_holds = 0;
    for class in c.classes.keys() {
        scene["crew"][0]["class"] = json!(class);
        let base = Engine::scene_from_json(&scene.to_string(), T0, "test").unwrap();
        let source = world::surge_source(&base.state.cycle, tile).unwrap();
        for foe in c.enemies.keys() {
            for threat in [b.threat_levels[1], b.threat_levels[3]] {
                let mut e = Engine::from_state(base.state.clone());
                ok(
                    &mut e,
                    &json!({"dbg":"patch","patch":{"threat":threat}}).to_string(),
                );
                e.state.cycle.tile_mut(source).waves = vec![vec![foe.clone(), foe.clone()]];
                let r = e.preview_surge(tile, None).unwrap();
                let held = r.won();
                let hard = r.lost_bp() >= b.diagnose_hard_bp;
                let ours: u32 = r.our_reactions().iter().map(|x| x.1).sum();
                let theirs: u32 = r.foe_reactions.iter().map(|x| x.1).sum();
                assert_eq!(r.reactions.iter().map(|x| x.1).sum::<u32>(), ours + theirs);
                let trouble = r.trouble();
                if let Some(t) = &trouble {
                    assert!(!held || hard, "{class} vs {foe}: {t:?}");
                    kinds.insert(t.kind());
                    match t {
                        Trouble::Blocked { bp, .. } => {
                            assert_eq!(*bp, r.shields.share_bp());
                            assert!(*bp >= b.diagnose_shield_bp);
                        }
                        Trouble::FoeReaction { row, n } => {
                            assert!(r.foe_reactions.contains(&(row.clone(), *n)));
                            assert!(*n >= b.diagnose_foe_reactions as u32);
                        }
                        Trouble::Unused { tag, n } => {
                            assert!(r.unmet.contains(&(*tag, *n)));
                            assert!(*n >= b.diagnose_unused as u32);
                            assert!(r.our_reactions().iter().all(|(id, _)| {
                                c.reaction(id)
                                    .and_then(|x| x.pair())
                                    .is_none_or(|(x, y)| x != *tag && y != *tag)
                            }));
                        }
                    }
                }
                let calc = economy::calc(&e.state);
                let since = e.state.time - 1;
                if trouble.is_some() && !shown.contains(&held) {
                    for _ in 0..12 {
                        e.state.event(
                            EventKind::Claimable,
                            idle_engine::txt!(
                                "event.claimable.city",
                                tile = idle_engine::data::board::mention(tile)
                            ),
                            Some(tile),
                            None,
                            None,
                        );
                    }
                }
                let before = e.state.events.last().map_or(0, |ev| ev.id);
                idle_engine::mech::defense::resolve_surge(&mut e.state, &calc, tile);
                let event = e
                    .state
                    .events
                    .iter()
                    .rev()
                    .find(|ev| ev.id > before && ev.tile == Some(tile) && ev.report.is_some());
                if held && !hard {
                    assert!(event.is_none(), "{class} vs {foe}");
                    easy_holds += 1;
                    continue;
                }
                let event =
                    event.unwrap_or_else(|| panic!("{class} vs {foe}: missing surge report"));
                assert_eq!(event.trouble, trouble);
                let report: serde_json::Value =
                    serde_json::from_str(&e.report_json(event.report.unwrap())).unwrap();
                assert_eq!(
                    report["diagnosis"]["kind"],
                    json!(trouble.as_ref().map(Trouble::kind))
                );
                if trouble.is_some() && shown.insert(held) {
                    let text = report["diagnosis"]["text"].as_str().unwrap();
                    assert_eq!(report["diagnosis"]["tile"], tile);
                    assert!(report["diagnosis"]["text_segs"].is_array());
                    let mut loaded = Engine::load(&e.save()).unwrap();
                    // The replay is not saved; the diagnosis is, with its event.
                    let id = event.report.unwrap();
                    assert_eq!(loaded.report_json(id), "null");
                    let kept: serde_json::Value =
                        serde_json::from_str(&loaded.report_diagnosis_json(id)).unwrap();
                    assert_eq!(kept["text"], report["diagnosis"]["text"]);
                    assert!(loaded.state.events.iter().filter(|ev| ev.t > since).count() > 12);
                    assert!(
                        textui::board(&mut loaded, since, &textui::Options::default())
                            .contains(text)
                    );
                    assert!(
                        !textui::board(&mut loaded, since + 1, &textui::Options::default())
                            .contains(text)
                    );
                }
            }
        }
    }
    assert!(easy_holds > 0, "no easy holds");
    assert_eq!(kinds, BTreeSet::from(["blocked", "foe_reaction", "unused"]));
    assert_eq!(shown, BTreeSet::from([false, true]));
}
