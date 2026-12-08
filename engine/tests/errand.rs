//! 暂停、任务（一张小地图）的出发和逐步、信箱和点收（#257、#260，家与远征骨架第 2 步，
//! `mech::errand`）。

use idle_engine::client::api::Engine;
use idle_engine::data::{content, Res, Resources};
use idle_engine::kernel::entity::EntityId;
use idle_engine::mech::errand;
use idle_engine::mech::intent::Command;
use idle_engine::mech::sim;
use idle_engine::mech::state::{GameState, MapMode};

const T0: i64 = 1_760_000_000;
const HOUR: i64 = 3600;

fn game(seed: u64) -> GameState {
    let mut s = sim::new_game(seed, T0, "test");
    idle_engine::mech::sim::start_map(&mut s, "world").unwrap();
    s.cycle.unlocks = None;
    s
}

/// 图内时间：墙钟减去这张图暂停（含逐步时没走）的秒数。
fn map_time(s: &GameState) -> i64 {
    s.time - s.cycle.paused_secs
}

/// 一张图的经过：余额、统计、事件的种类和文字（不含墙钟时刻和编号）。
fn course(s: &GameState) -> String {
    let events: Vec<_> = s.events.iter().map(|e| (&e.kind, &e.text)).collect();
    serde_json::to_string(&(&s.cycle.resources, &s.cycle.stats, events)).unwrap()
}

/// 先派一个闲着的人：有闲人就用，没有就从小队里叫下来一个。
fn idle_one(s: &mut GameState) -> u32 {
    if let Some(o) = s.cycle.idle_operatives().next() {
        return o.id.0;
    }
    let id = s.cycle.operatives().last().unwrap().id.0;
    s.cycle.bench(id);
    id
}

#[test]
fn a_paused_map_waits_in_map_time() {
    // 暂停 5 小时再跑 7 小时，和一直跑 7 小时，图内经过一样。
    let mut a = game(7);
    errand::pause(&mut a).unwrap();
    sim::advance(&mut a, T0 + 5 * HOUR);
    assert_eq!(map_time(&a), T0, "暂停时图内时间不动");
    errand::resume(&mut a).unwrap();
    sim::advance(&mut a, T0 + 12 * HOUR);

    let mut b = game(7);
    sim::advance(&mut b, T0 + 7 * HOUR);
    assert_eq!(map_time(&a), map_time(&b));
    assert_eq!(course(&a), course(&b));
}

#[test]
fn pause_and_resume_are_commands() {
    let mut e = Engine::new(3, T0, "test");
    e.state.cycle.unlocks = None;
    e.command(&Command::Pause).unwrap();
    assert!(e.command(&Command::Pause).is_err());
    assert_eq!(e.state.cycle.mode, MapMode::Paused);
    e.command(&Command::Resume).unwrap();
    assert!(e.command(&Command::Resume).is_err());
}

#[test]
fn the_map_keeps_wall_time_while_the_party_is_in_a_small_map() {
    // 12-07 方向丙：小地图回合和世界时钟脱钩。人在小地图里，家照墙钟走；走步不推进家。
    let steps = 240;
    let mut a = game(11);
    let who = idle_one(&mut a);
    errand::depart(&mut a, &[who], &[]).unwrap();
    assert_eq!(a.cycle.mode, MapMode::Running);
    assert!(a.cycle.operative(who).is_none(), "出门的人不在花名册上");
    let wall = a.time;
    for _ in 0..steps {
        errand::step(&mut a).unwrap();
    }
    assert_eq!(a.time, wall, "走步不动墙钟");
    assert_eq!(map_time(&a), T0, "走步不推进家");
    assert_eq!(a.cycle.errand.as_ref().unwrap().steps, steps as u32);
    sim::advance(&mut a, T0 + 2 * HOUR);
    assert_eq!(map_time(&a), T0 + 2 * HOUR, "家照墙钟走");
    // 在小地图里也能暂停。
    errand::pause(&mut a).unwrap();
    sim::advance(&mut a, T0 + 3 * HOUR);
    assert_eq!(map_time(&a), T0 + 2 * HOUR);
}

#[test]
fn people_and_things_come_home_through_the_mailbox() {
    let mut s = game(13);
    let who = idle_one(&mut s);
    let gear = &content().equipment[0].id;
    let item: EntityId = s.cycle.stash(gear);
    let stash_before = s.cycle.stash_ids().len();

    assert!(errand::depart(&mut s, &[], &[]).is_err(), "至少派一个人");
    errand::depart(&mut s, &[who], &[item]).unwrap();
    assert!(
        errand::depart(&mut s, &[who], &[]).is_err(),
        "一次只一个任务"
    );
    assert_eq!(s.cycle.stash_ids().len(), stash_before - 1);
    for _ in 0..3 {
        errand::step(&mut s).unwrap();
    }

    let scrap = Res::all().next().unwrap();
    let mut loot = Resources::default();
    loot[scrap] = 5;
    let before = s.cycle.resources[scrap];
    let id = errand::finish(&mut s, loot).unwrap();
    assert_eq!(s.cycle.mode, MapMode::Running, "回到出发前的状态");
    assert!(s.cycle.errand.is_none());
    assert_eq!(s.mailbox.len(), 1);
    assert!(s.cycle.operative(who).is_none(), "点收前还没回花名册");
    assert_eq!(s.cycle.resources[scrap], before, "点收前不入账");

    // 存档、读档以后点收，和直接点收一样。
    let json = serde_json::to_string(&s).unwrap();
    let mut t: GameState = serde_json::from_str(&json).unwrap();
    let mut e = Engine::from_state(t.clone());
    e.command(&Command::ClaimParcel { parcel: id }).unwrap();
    errand::claim(&mut t, id).unwrap();
    assert_eq!(
        serde_json::to_string(&e.state.cycle).unwrap(),
        serde_json::to_string(&t.cycle).unwrap()
    );

    assert!(t.mailbox.is_empty());
    assert!(t.cycle.operative(who).is_some(), "人回花名册");
    assert_eq!(t.cycle.roster.last().unwrap().0, who, "回到花名册末尾");
    assert_eq!(t.cycle.stash_ids().len(), stash_before, "东西回仓库");
    assert_eq!(t.cycle.resources[scrap], before + 5, "资源入账");
    assert!(errand::claim(&mut t, id).is_err(), "一件只能点收一次");
}

#[test]
fn the_mailbox_shows_in_the_view() {
    let mut s = game(17);
    let who = idle_one(&mut s);
    errand::depart(&mut s, &[who], &[]).unwrap();
    errand::finish(&mut s, Resources::default()).unwrap();
    let mut e = Engine::from_state(s);
    let v = e.view();
    assert_eq!(v.mailbox.len(), 1);
    assert_eq!(v.mailbox[0].people.len(), 1);
}
