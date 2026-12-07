//! 任务板（#259，家与远征骨架第 4 步，`mech::missions`）：板上有什么、出发的限制、打完人和
//! 带回的东西进信箱、救出来的人点收后进花名册、一个任务只做成一次。

use idle_engine::client::api::Engine;
use idle_engine::data::content;
use idle_engine::kernel::entity::EntityId;
use idle_engine::mech::intent::Command;
use idle_engine::mech::missions;
use idle_engine::mech::operative;
use idle_engine::mech::skirmish;
use idle_engine::mech::state::{GameState, MapMode};

const T0: i64 = 1_760_000_000;

/// 家开局，任务板开着，花名册上多两个闲着的人（固定属性，和教学送的一样）。
fn game(seed: u64) -> (Engine, Vec<u32>) {
    let mut e = Engine::new_map(seed, T0, "test", "home").unwrap();
    idle_engine::mech::unlocks::grant(&mut e.state, "missions");
    let (c, _) = e.state.cycle.set_aside(&[], &[]);
    let mut idle = vec![];
    for class in ["striker", "marksman"] {
        let id = e.state.alloc_id();
        let mut op = operative::starter(&mut e.state.rng, id, class);
        operative::steady(&mut op);
        e.state.cycle.rescue_into(c, op);
        idle.push(id);
    }
    let ids: Vec<_> = idle.iter().map(|i| EntityId(*i)).collect();
    e.state.cycle.bring_home(c, &ids);
    (e, idle)
}

fn board(s: &GameState) -> Vec<&'static str> {
    missions::board(s).iter().map(|m| m.id.as_str()).collect()
}

#[test]
fn the_board_opens_in_order() {
    let (e, _) = game(3);
    assert_eq!(board(&e.state), ["rescue"]);
    let mut s = e.state.clone();
    s.cycle.missions_done.push("rescue".into());
    assert_eq!(board(&s), ["ruins", "siege"]);
}

#[test]
fn starting_checks_the_party_and_the_board() {
    let (mut e, idle) = game(5);
    let m = content().mission("rescue").unwrap();
    let start = |people: Vec<u32>| Command::StartMission {
        mission: "rescue".into(),
        people,
        items: vec![],
        potions: 0,
        kit: vec![],
    };
    assert!(e
        .command(&Command::StartMission {
            mission: "nowhere".into(),
            people: idle.clone(),
            items: vec![],
            potions: 0,
            kit: vec![],
        })
        .is_err());
    let too_many: Vec<u32> = e.state.cycle.operatives().map(|o| o.id.0).collect();
    assert!(too_many.len() > m.party_max);
    assert!(e.command(&start(too_many)).is_err());
    e.command(&start(idle.clone())).unwrap();
    assert_eq!(e.state.cycle.mode, MapMode::Stepping);
    let on = e.state.cycle.errand.as_ref().unwrap();
    assert_eq!(on.mission.as_deref(), Some("rescue"));
    assert_eq!(on.seed, m.seed.unwrap(), "固定种子的任务用它自己的种子");
    assert!(e.command(&start(idle)).is_err(), "一次一个任务");
    let v = e.view();
    assert_eq!(v.missions.on.as_ref().unwrap().id, "rescue");
}

#[test]
fn a_won_rescue_brings_the_party_and_the_rescued_home_through_the_mailbox() {
    let (mut e, idle) = game(7);
    let m = content().mission("rescue").unwrap();
    let before = e.state.cycle.operatives().count();
    let wall = e.state.time;
    let map_time = |s: &GameState| s.time - s.cycle.paused_secs;
    let t0 = map_time(&e.state);
    e.command(&Command::StartMission {
        mission: "rescue".into(),
        people: idle.clone(),
        items: vec![],
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    assert_eq!(e.state.cycle.operatives().count(), before - idle.len());
    let won = missions::fight(&mut e.state).unwrap();
    assert_eq!(e.state.time, wall, "打任务不动墙钟");
    // 家按小地图上真走的步数推进（定义写的步数只是估计）。
    let step = idle_engine::data::balance().small_map_step_secs;
    let walked = map_time(&e.state) - t0;
    assert!(walked > 0 && walked % step == 0, "{walked}");
    assert_eq!(e.state.cycle.mode, MapMode::Running);
    assert_eq!(e.state.mailbox.len(), 1);
    let parcel = &e.state.mailbox[0];
    let rescued = if won { m.rescue.len() } else { 0 };
    assert_eq!(parcel.people.len(), idle.len() + rescued);
    if won {
        assert_eq!(parcel.resources, m.reward);
        assert!(!board(&e.state).contains(&"rescue"), "做成的任务不再上板");
    }
    // 存读档后点收：人（连救出来的）回花名册。
    let json = serde_json::to_string(&e.state).unwrap();
    let mut back = Engine::from_state(serde_json::from_str(&json).unwrap());
    let id = back.state.mailbox[0].id;
    back.command(&Command::ClaimParcel { parcel: id }).unwrap();
    assert_eq!(back.state.cycle.operatives().count(), before + rescued);
    for p in &idle {
        assert!(back.state.cycle.operative(*p).is_some());
    }
}

#[test]
fn the_rescue_is_won_by_two_starters() {
    // 第一个任务是教学的一拍：开局的人带两个去应当打得下来。
    let (mut e, idle) = game(11);
    e.command(&Command::StartMission {
        mission: "rescue".into(),
        people: idle,
        items: vec![],
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    assert!(missions::fight(&mut e.state).unwrap());
}

#[test]
fn the_rescue_map_is_walked_step_by_step_and_can_be_left() {
    // 任务写了小地图（#288）：进门、走向一组、撤出；撤出没做成，人带伤回信箱。
    let (mut e, idle) = game(13);
    e.command(&Command::StartMission {
        mission: "rescue".into(),
        people: idle.clone(),
        items: vec![],
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    let sk = missions::skirmish(&e.state).expect("营救任务有小地图");
    assert_eq!(sk.at, None);
    assert!(
        e.command(&Command::MissionWalk { cell: 0 }).is_err(),
        "没进门走不了"
    );
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    let sk = missions::skirmish(&e.state).unwrap();
    assert_eq!(sk.steps, 1);
    let map = sk.def().unwrap();
    let (group, cell) = skirmish::nearest(map, sk).unwrap();
    assert_eq!(
        e.state.cycle.errand.as_ref().unwrap().steps,
        1,
        "家跟着走一步"
    );
    assert!(e.command(&Command::MissionEnter { entrance: 0 }).is_err());
    e.command(&Command::MissionWalk { cell }).unwrap();
    let sk = missions::skirmish(&e.state).expect("一组打掉了，还没清完");
    assert!(!sk.alive[group]);
    assert_eq!(sk.fights.len(), 1);
    let steps = sk.steps;
    assert_eq!(e.state.cycle.errand.as_ref().unwrap().steps, steps);
    e.command(&Command::MissionLeave).unwrap();
    assert!(e.state.cycle.errand.is_none());
    assert_eq!(e.state.cycle.mode, MapMode::Running);
    assert!(e.state.cycle.missions_done.is_empty(), "撤出不算做成");
    assert_eq!(e.state.mailbox.len(), 1);
    assert_eq!(
        e.state.mailbox[0].people.len(),
        idle.len(),
        "撤出没有救出的人"
    );
    assert_eq!(board(&e.state), ["rescue"], "没做成还在板上");
}

#[test]
fn the_home_opens_the_board_at_the_rift_gate() {
    let def = content().map("home").unwrap();
    let gate = def.script.iter().find(|x| x.id == "rift_gate").unwrap();
    assert_eq!(gate.after.as_deref(), Some("heart_won"));
    assert_eq!(gate.give.unlock, ["missions"]);
    let mut e = Engine::new_map(1, T0, "test", "home").unwrap();
    assert!(e.view().missions.board.is_empty(), "家开局任务板没开");
    // 任务板是家的：别的图上没有。
    let mut r = Engine::new(1, T0, "test");
    r.command(&Command::ChooseMap { index: 0 }).unwrap();
    assert!(missions::board(&r.state).is_empty());
}

#[test]
fn counts_of_departures_wins_and_claims_are_conditions() {
    use idle_engine::data::condition::Condition;
    let (mut e, idle) = game(13);
    let read = |s: &GameState, j: &str| {
        let c: Condition = serde_json::from_str(j).unwrap();
        idle_engine::mech::measure::holds(s, &c)
    };
    e.command(&Command::StartMission {
        mission: "rescue".into(),
        people: idle,
        items: vec![],
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    assert!(read(&e.state, r#"{"count":"departed","at_least":1}"#));
    let won = missions::fight(&mut e.state).unwrap();
    assert_eq!(
        read(&e.state, r#"{"count":"mission_done","at_least":1}"#),
        won
    );
    let id = e.state.mailbox[0].id;
    e.command(&Command::ClaimParcel { parcel: id }).unwrap();
    assert!(read(&e.state, r#"{"count":"parcel_claimed","at_least":1}"#));
}
