//! 调试命令和调试入口（docs/debug.md，`mech/debug.rs`、`client/debug.rs`）：调试命令改得动局面，
//! 并把局面标成调试局；没做成的命令说清为什么、局面不动；正常局不带标记。
use idle_engine::client::api::Engine;
use idle_engine::client::textui;
use idle_engine::data::scene::parse_label;

const T0: i64 = 1_700_000_000;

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
