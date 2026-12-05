//! 账本（#273 第 2.4、2.5 节，#275 第 4 步）：连续累积和“每秒累加一次”逐字节一样，订阅在
//! 余额刚够的那一秒醒。

use idle_engine::client::api::Engine;
use idle_engine::data::{hooks, Res, ResRole, Resources};
use idle_engine::mech::intent::Command;
use idle_engine::mech::state::GameState;
use idle_engine::mech::{ledger, scene};

const T0: i64 = 1_000_000_000 - 1_000_000_000 % 3600;

fn started(seed: u64) -> GameState {
    let mut e = Engine::new(seed, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    e.state
}

fn books(s: &GameState) -> (Vec<i64>, Vec<i64>, i64) {
    (
        Res::all().map(|k| s.cycle.resources[k]).collect(),
        s.cycle.carry.clone(),
        s.cycle.ledger_at,
    )
}

/// 同样的写入（入账、扣款、改速率）在同样的时刻，每秒结一次账和只在写入时结账，余额、余数
/// 逐字节一样；仓库到上限时停住、余数清零也一样。
#[test]
fn settling_only_on_writes_is_settling_every_second() {
    for seed in 0..6u64 {
        let base = started(seed);
        let cap = base.cycle.storage_cap();
        let mut a = base.clone();
        let mut b = base.clone();
        for s in [&mut a, &mut b] {
            s.cycle.rate = Res::all()
                .enumerate()
                .map(|(i, _)| (7_919 * (i as i64 + 1) + 123_457 * (seed as i64 + 1)) * 50)
                .collect();
            for k in Res::all() {
                s.cycle.resources[k] = cap[k] / 2;
            }
        }
        let mut hit = false;
        let mut h: u64 = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let start = base.time;
        for sec in 1..=4 * 3600 {
            h ^= h << 13;
            h ^= h >> 7;
            h ^= h << 17;
            let write = h % 97 == 0;
            a.time = start + sec;
            ledger::sync(&mut a);
            hit |= Res::all().any(|k| a.cycle.resources[k] >= cap[k]);
            if write {
                b.time = start + sec;
                let k = Res::all().nth((h >> 8) as usize % Res::count()).unwrap();
                let n = ((h >> 16) % 50) as i64;
                for s in [&mut a, &mut b] {
                    match (h >> 24) % 3 {
                        0 => ledger::credit(s, &Resources::of(k, n)),
                        1 => {
                            let _ = ledger::try_debit_one(s, k, n);
                        }
                        _ => {
                            let mut r = s.cycle.rate.clone();
                            r[k.idx()] = ((h >> 32) % 400_000) as i64;
                            ledger::set_rate(s, r);
                        }
                    }
                }
                assert_eq!(books(&a), books(&b), "seed {seed}, second {sec}");
            }
        }
        b.time = a.time;
        ledger::sync(&mut b);
        assert_eq!(books(&a), books(&b), "seed {seed}, end");
        assert!(hit, "seed {seed}: something reached the cap");
    }
}

/// 研究队列订阅“情报 ≥ 下一抽的价钱”：最晚在按速率算出的那一秒抽卡；抽的那一刻早一秒还付不起。
#[test]
fn the_research_queue_wakes_the_second_the_intel_covers_it() {
    // 局中段（情报有产出）。
    let mut e = Engine::from_state(scene::build_named("midgame", T0, "test").unwrap());
    e.state.cycle.research_offers.clear();
    e.command(&Command::SetRule {
        rule: hooks::RULE_AUTO_RESEARCH.to_string(),
        on: true,
    })
    .unwrap();
    let intel = Res::with(ResRole::Research);
    e.state.cycle.resources[intel] = 0;
    e.state.cycle.carry[intel.idx()] = 0;
    let t = e.state.time;
    e.advance(t + 1);
    assert!(e.state.cycle.rate[intel.idx()] > 0, "midgame makes intel");
    let cost = idle_engine::mech::doctrine::research_cost(&e.state);
    let at = ledger::ready_at(&e.state.cycle, &Resources::of(intel, cost)).unwrap()
        + e.state.cycle.paused_secs;
    assert!(at > e.state.time + 60, "{at}");
    let drew = e.state.cycle.research_count;
    let before = e.state.clone();
    e.advance(at);
    assert_eq!(e.state.cycle.research_count, drew + 1, "drawn by {at}");
    let said = e
        .state
        .events
        .iter()
        .rev()
        .find(|x| x.text.key == "event.rule.researched")
        .unwrap()
        .t;
    // 一秒也没晚：早一秒还付不起（来潮、回城的入账可能让它比照速率算的更早）。
    let mut early = Engine::from_state(before);
    early.advance(said - 1);
    assert_eq!(early.state.cycle.research_count, drew);
    assert!(early.state.cycle.resources[intel] < cost);
}
