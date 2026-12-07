//! 冒烟测试（快慢分区 #389，设计者 2026-12-07）：快速区（游戏层除战斗、客户端层、内容数据、场景、文字）
//! 玩法没定型，不给它们写死测试，只确认一局开得起来、走得动、画面出得来、存档读得回。
use idle_engine::client::api::Engine;
use idle_engine::mech::intent::Command;

const T0: i64 = 1_700_000_000;

#[test]
fn a_game_starts_runs_and_renders() {
    let mut e = Engine::new(42, T0, "smoke");
    assert!(!e.view_json().is_empty());
    e.command(&Command::ChooseMap { index: 0 }).expect("选地图");
    e.advance(T0 + 3 * 3600);
    let v = e.view_json();
    assert!(v.starts_with('{'), "画面不是一个对象");
    let saved = e.save();
    let mut back = Engine::load(&saved).expect("读档");
    back.advance(T0 + 4 * 3600);
    assert!(!back.view_json().is_empty());
}
