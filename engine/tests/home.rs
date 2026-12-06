//! 家（#263，家与远征骨架第 3 步）：一张一直玩下去的固定地图。开局照搬旧教学关的四章
//! （`MapDef::follows`，逐拍对照在 `evalkit` 的 `the_home_opening_walks_like_the_tutorial`），
//! 外面多一圈，打下核心才露出来；没有收束、带走一人、离开；来潮读不读库存能被编排切一次。

use idle_engine::client::api::Engine;
use idle_engine::data::{board, content, start::start, unlocks::parse_label};
use idle_engine::mech::intent::Command;
use idle_engine::mech::pressure;
use idle_engine::mech::state::GameState;

const T0: i64 = 1_760_000_000;

fn home() -> Engine {
    Engine::new_map(5, T0, "test", &start().home_map).unwrap()
}

fn at(l: &str) -> u16 {
    parse_label(l).unwrap()
}

#[test]
fn home_is_the_tutorial_board_with_one_more_ring() {
    let e = home();
    let t = Engine::new_map(5, T0, "test", &start().tutorial_map).unwrap();
    let def = content().map(&start().home_map).unwrap();
    assert!(def.home && def.ending.is_none());
    assert_eq!(def.size, [9, 9]);
    assert!(e.state.cycle.is_home());
    assert!(!t.state.cycle.is_home());
    // 中间 7×7 和教学关一样：同样的格子、同样露着哪些。
    let tut = content().map(&start().tutorial_map).unwrap();
    for i in 0..board::tiles() as u16 {
        if tut.contains(i) {
            let (a, b) = (e.state.cycle.tile(i), t.state.cycle.tile(i));
            assert_eq!(a.revealed(), b.revealed(), "{}", board::label(i));
            assert_eq!(a.level, b.level, "{}", board::label(i));
        }
    }
    // 外圈在家地图上，开局藏着。
    for l in ["D4", "L4", "D12", "L12", "D8"] {
        assert!(def.contains(at(l)) && !tut.contains(at(l)), "{l}");
        assert!(!e.state.cycle.tile(at(l)).revealed(), "{l}");
    }
    // 编排是教学关的那一份，文字也是（只有核心那一拍换成家自己的）。
    let ids: Vec<_> = def.script.iter().map(|x| &x.id).collect();
    let mut want: Vec<_> = tut.script.iter().map(|x| x.id.as_str()).collect();
    want.extend(["rift_gate", "departed", "mission_done", "parcel_home"]);
    let ids: Vec<_> = ids.iter().map(|x| x.as_str()).collect();
    assert_eq!(ids, want);
    let heart = def.script.iter().find(|x| x.id == "heart_won").unwrap();
    assert!(heart.give.unlock.is_empty(), "家不开收束");
    assert_eq!(heart.text_map(&def.id), def.id);
}

#[test]
fn home_does_not_collapse_carry_or_leave() {
    let mut e = home();
    let who = e.state.cycle.operatives().next().unwrap().id.0;
    for cmd in [
        Command::Collapse,
        Command::LeaveMap,
        Command::Carry {
            op: Some(who),
            traits: vec![],
        },
    ] {
        let before = serde_json::to_string(&e.state).unwrap();
        assert!(
            idle_engine::mech::commands::apply(&mut e.state, &cmd).is_err(),
            "{cmd:?}"
        );
        assert_eq!(serde_json::to_string(&e.state).unwrap(), before, "{cmd:?}");
    }
}

#[test]
fn the_surge_stock_setting_can_be_switched_and_is_saved() {
    let mut e = home();
    let def = content().map(&start().home_map).unwrap();
    let base = def
        .threat_reads_stock
        .unwrap_or(idle_engine::data::balance().threat_reads_stock);
    assert_eq!(pressure::reads_stock(&e.state.cycle), base);
    e.state.cycle.threat_reads_stock = Some(!base);
    assert_eq!(pressure::reads_stock(&e.state.cycle), !base);
    let json = serde_json::to_string(&e.state).unwrap();
    let back: GameState = serde_json::from_str(&json).unwrap();
    assert_eq!(pressure::reads_stock(&back.cycle), !base);
}

/// 开局走完（打下核心那一拍）换一条家自己的价格（#266）：旧四章照教学关的价格走，外圈和以后
/// 占格便宜得多，仓库装得下；换过的价格进存档。
#[test]
fn prices_switch_once_the_opening_is_done() {
    use idle_engine::mech::cost::claim_price;
    let mut e = home();
    let def = content().map(&start().home_map).unwrap();
    let heart = def.script.iter().find(|x| x.id == "heart_won").unwrap();
    let after = heart.give.costs.clone().expect("核心那一拍换价格");
    assert_eq!(e.state.cycle.map_costs(), def.costs.clone().unwrap());
    // 照开局走完时的占格数比：教学关的价格已经超过仓库上限，换过的装得下。
    e.state.cycle.stats.tiles_claimed = 35;
    let cap = e.state.cycle.storage_cap();
    let before = claim_price(&e.state);
    assert!(!cap.covers(&before), "{before:?}");
    e.state.cycle.costs = Some(after.clone());
    assert_eq!(e.state.cycle.map_costs(), after);
    let now = claim_price(&e.state);
    assert!(cap.covers(&now), "{now:?}");
    let json = serde_json::to_string(&e.state).unwrap();
    let back: GameState = serde_json::from_str(&json).unwrap();
    assert_eq!(back.cycle.map_costs(), after);
}
