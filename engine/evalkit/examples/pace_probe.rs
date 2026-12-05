//! 节奏探针（实验用，不进主线）：按 60 秒一步跑一局，记下每一趟出击（出发、回家、走了几格、
//! 第一场仗前走了多久、打了几场、带回什么）和每小时的分数、格数、最深环、库存。
//!
//! ```text
//! cargo run --profile fast -p evalkit --example pace_probe -- greedy|THETA.json SEEDS HOURS [PATCH_JSON] > out.jsonl
//! ```
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use evalkit::run::{self, Persona};
use idle_engine::mech::pressure;
use std::collections::BTreeSet;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let who = args[0].clone();
    let seeds: u64 = args[1].parse().unwrap();
    let hours: i64 = args[2].parse().unwrap();
    if let Some(p) = args.get(3).filter(|p| !p.is_empty()) {
        idle_engine::data::patch_balance(p).unwrap();
    }
    // 第 5 个参数：几分钟上线一次（默认 60）。
    let every_min: i64 = args.get(4).map_or(60, |s| s.parse().unwrap());
    let theta = (who != "greedy").then(|| {
        let s = std::fs::read_to_string(&who).unwrap();
        evalkit::scorer::Theta::from_json(&s).unwrap()
    });
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicU64::new(0);
    let out = std::sync::Mutex::new(Vec::<String>::new());
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if seed >= seeds {
                    break;
                }
                let lines = play(seed, theta.as_ref(), hours, every_min);
                out.lock().unwrap().extend(lines);
            });
        }
    });
    for l in out.into_inner().unwrap() {
        println!("{l}");
    }
}

fn play(
    seed: u64,
    theta: Option<&evalkit::scorer::Theta>,
    hours: i64,
    every_min: i64,
) -> Vec<String> {
    let (mut e, mut bot) = run::new_game(seed, Persona::parse("greedy").unwrap());
    e.state.trace = Some(Vec::new());
    let t0 = run::T0;
    let mut seen: BTreeSet<(u32, i64)> = BTreeSet::new();
    let mut lines = Vec::new();
    let step = 60;
    for h in 0..hours {
        for k in 1..=3600 / step {
            if ((k - 1) * step / 60 + h * 60) % every_min == 0 {
                match theta {
                    Some(t) => {
                        evalkit::scorer::turn(&mut e, t);
                    }
                    None => bot.step(&mut e),
                }
            }
            let now = t0 + h * 3600 + k * step;
            e.advance(now);
            let cy = &e.state.cycle;
            for s in cy.squads() {
                let Some(tr) = &s.trip else { continue };
                if !seen.insert((s.id, tr.start)) {
                    continue;
                }
                // 第一场仗之前走了多久（按出发时的归属算）：走过的格子里第一个打过的之前。
                let fought: BTreeSet<u16> = tr.results.iter().map(|r| r.tile).collect();
                let pace = idle_engine::data::content().balance.pace();
                let mut before = 0i64;
                let mut first = None;
                for &t in &tr.walked {
                    if fought.contains(&t) {
                        first = Some(t);
                        before += pace.travel_unowned;
                        break;
                    }
                    before += if cy.is_owned(t) {
                        pace.travel_owned
                    } else {
                        pace.travel_unowned
                    };
                }
                let rounds: u32 = tr.results.iter().map(|r| r.rounds).sum();
                let wins = tr
                    .results
                    .iter()
                    .filter(|r| r.outcome == idle_engine::mech::report::Outcome::Victory)
                    .count();
                let deep = tr
                    .results
                    .iter()
                    .map(|r| pressure::depth(cy, r.tile))
                    .max()
                    .unwrap_or(-1);
                let loot: Vec<i64> = tr.loot.iter().map(|(_, v)| v).collect();
                lines.push(format!(
                    "{{\"k\":\"trip\",\"seed\":{seed},\"sq\":{},\"start\":{},\"end\":{},\"walked\":{},\"fights\":{},\"wins\":{wins},\"rounds\":{rounds},\"to_first\":{},\"deep\":{deep},\"loot\":{:?},\"ring_now\":{}}}",
                    s.id,
                    tr.start - t0,
                    tr.end - t0,
                    tr.walked.len(),
                    tr.results.len(),
                    if first.is_some() { before } else { -1 },
                    loot,
                    pressure::deepest_owned(cy),
                ));
            }
        }
        let cy = &e.state.cycle;
        let owned = cy.tiles().filter(|(i, _)| cy.is_owned(*i as u16)).count();
        let res: Vec<i64> = cy.resources.iter().map(|(_, v)| v).collect();
        lines.push(format!(
            "{{\"k\":\"hour\",\"seed\":{seed},\"h\":{},\"score\":{},\"owned\":{owned},\"ring\":{},\"res\":{:?},\"squads\":{},\"research\":{}}}",
            h + 1,
            idle_engine::mech::score::total(&e.state),
            pressure::deepest_owned(cy),
            res,
            cy.squads().count(),
            cy.research_count,
        ));
    }
    lines
}
