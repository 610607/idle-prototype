//! 账本（#273 第 2.4、2.5 节，#275 第 4 步）：连续累积和“每秒累加一次”逐字节一样，订阅在
//! 余额刚够的那一秒醒。

use idle_engine::client::api::Engine;
use idle_engine::data::{Res, Resources};
use idle_engine::mech::ledger;
use idle_engine::mech::state::GameState;

const T0: i64 = 1_000_000_000 - 1_000_000_000 % 3600;

fn started(seed: u64) -> GameState {
    let mut e = Engine::new(seed, T0, "test");
    e.state.cycle.unlocks = None;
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
