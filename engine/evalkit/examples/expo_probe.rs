//! 挂机折扣和远征周期的探针（实验用，不进主线）：按 60 秒一步跑一局，每小时记下格数、分数、
//! 挂机产出（按建筑所在环分开，含“基础量”= 去掉按环倍数）、出击带回的战利品（按打赢的格子分到各环），
//! 并可按“每环搜刮量”做衰减：每环已拿到的基础量 S_r，收益乘 2^(−S_r / H_r)，H_r = 半衰小时 × 参考速率 R_r，
//! 少拿的部分直接从库存扣掉（所以衰减会反过来拖慢占格）。价值统一按分数的库存折算（score.stock_div）。
//!
//! ```text
//! cargo run --profile fast -p evalkit --example expo_probe -- greedy|THETA.json SEEDS HOURS [PATCH] [每几分钟动一次] [半衰小时] [R_r 数组]
//! ```
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use evalkit::run::{self, Persona};
use idle_engine::data::Res;
use idle_engine::mech::{economy, pressure};
use std::collections::BTreeMap;

const RINGS: usize = 8;

struct Cfg {
    hours: i64,
    every_min: i64,
    half_h: f64,
    refr: Vec<f64>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let who = args[0].clone();
    let seeds: u64 = args[1].parse().unwrap();
    let hours: i64 = args[2].parse().unwrap();
    if let Some(p) = args.get(3).filter(|p| !p.is_empty()) {
        idle_engine::data::patch_balance(p).unwrap();
    }
    let every_min: i64 = args.get(4).map_or(60, |s| s.parse().unwrap());
    let half_h: f64 = args.get(5).map_or(0.0, |s| s.parse().unwrap());
    let refr: Vec<f64> = args
        .get(6)
        .map(|s| serde_json::from_str(s).unwrap())
        .unwrap_or_else(|| vec![1.0; RINGS]);
    let cfg = Cfg {
        hours,
        every_min,
        half_h,
        refr,
    };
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
                let lines = play(seed, theta.as_ref(), &cfg);
                out.lock().unwrap().extend(lines);
            });
        }
    });
    for l in out.into_inner().unwrap() {
        println!("{l}");
    }
}

/// 一份资源按分数的库存折算成“点”。
fn value(per_res: &[f64]) -> f64 {
    let div = &idle_engine::data::balance().score.stock_div;
    Res::all()
        .map(|r| {
            let d = div[r];
            if d > 0 {
                per_res[r.idx()] / d as f64
            } else {
                0.0
            }
        })
        .sum()
}

fn level_bp(v: &[i64], level: usize) -> f64 {
    v.get(level).or(v.last()).copied().unwrap_or(10_000) as f64 / 10_000.0
}

fn play(seed: u64, theta: Option<&evalkit::scorer::Theta>, cfg: &Cfg) -> Vec<String> {
    use idle_engine::mech::state::Trace;
    let (mut e, mut bot) = run::new_game(seed, Persona::parse("greedy").unwrap());
    e.state.trace = Some(Vec::new());
    let t0 = run::T0;
    let costs = idle_engine::mech::cost::of(&e.state.cycle).clone();
    let nres = Res::count();
    let mut looted = [0.0f64; RINGS]; // S_r：每环已拿到的基础量（点）
    let mut lines = Vec::new();
    let step = 60;
    let decay = |looted: &[f64; RINGS], r: usize| -> f64 {
        if cfg.half_h <= 0.0 {
            return 1.0;
        }
        let h = cfg.half_h * cfg.refr.get(r).copied().unwrap_or(1.0).max(1e-6);
        (2f64).powf(-looted[r] / h)
    };
    let lv = |l: i32| l.clamp(0, RINGS as i32 - 1) as usize;
    // 挂机产出按环的份额（点），整点前按经济数算一次。
    let mut idle_share = [0.0f64; RINGS];
    let (mut cum_gross, mut cum_got, mut cum_net) = (0.0, 0.0, 0.0);
    for h in 0..cfg.hours {
        let (mut loot_g, mut loot_got, mut loot_n) = (0.0, 0.0, 0.0);
        let (mut idle_g, mut idle_got, mut idle_n) = (0.0, 0.0, 0.0);
        let mut trips = 0u32;
        let mut wins = 0usize;
        let mut patrol = 0.0f64;
        let mut patrols = 0u32;
        let mut idle_res = vec![0i64; nres];
        let mut loot_res = vec![0i64; nres];
        let mut idle_by_ring = [0.0f64; RINGS];
        let mut loot_by_ring = [0.0f64; RINGS];
        for k in 1..=3600 / step {
            if ((k - 1) * step / 60 + h * 60) % cfg.every_min == 0 {
                match theta {
                    Some(t) => {
                        evalkit::scorer::turn(&mut e, t, true);
                    }
                    None => bot.step(&mut e),
                }
            }
            let now = t0 + h * 3600 + k * step;
            if k * step == 3600 {
                let calc = economy::calc(&e.state);
                let cy = &e.state.cycle;
                idle_share = [0.0; RINGS];
                for f in &calc.facilities {
                    let mut res = vec![0.0f64; nres];
                    for (key, v) in &f.output {
                        if let Some(r) = Res::named(key) {
                            res[r.idx()] += *v as f64 / 10_000.0;
                        }
                    }
                    idle_share[lv(pressure::attack_level(cy, f.tile))] += value(&res);
                }
            }
            e.advance(now);
            let evs = std::mem::take(e.state.trace.as_mut().unwrap());
            let mut tax = vec![0.0f64; nres];
            for ev in evs {
                let Trace::Income {
                    loot,
                    gross,
                    got,
                    levels,
                    ..
                } = ev
                else {
                    continue;
                };
                let g: Vec<f64> = Res::all().map(|r| gross[r] as f64).collect();
                let a: Vec<f64> = Res::all().map(|r| got[r] as f64).collect();
                let (vg, va) = (value(&g), value(&a));
                for r in Res::all() {
                    if loot {
                        loot_res[r.idx()] += got[r];
                    } else {
                        idle_res[r.idx()] += got[r];
                    }
                }
                // 每环的权重。
                let mut w = [0.0f64; RINGS];
                let bp: &Vec<i64>;
                if loot {
                    trips += 1;
                    wins += levels.len();
                    for &l in &levels {
                        let l = lv(l);
                        w[l] += l.max(1) as f64 * level_bp(&costs.loot_level_bp, l);
                    }
                    bp = &costs.loot_level_bp;
                } else {
                    w = idle_share;
                    bp = &costs.output_level_bp;
                }
                let wsum: f64 = w.iter().sum();
                if wsum <= 0.0 {
                    // 巡逻、裂隙等：不分环、不衰减。
                    if loot {
                        loot_g += vg;
                        loot_got += va;
                        loot_n += va;
                        patrol += va;
                        patrols += 1;
                    } else {
                        idle_g += vg;
                        idle_got += va;
                        idle_n += va;
                    }
                    continue;
                }
                for l in 0..RINGS {
                    if w[l] <= 0.0 {
                        continue;
                    }
                    let share = w[l] / wsum;
                    let fct = decay(&looted, l);
                    let got_l = va * share;
                    if loot {
                        loot_by_ring[l] += got_l;
                        loot_n += got_l * fct;
                    } else {
                        idle_by_ring[l] += got_l;
                        idle_n += got_l * fct;
                    }
                    looted[l] += got_l * fct / level_bp(bp, l);
                    for i in 0..nres {
                        tax[i] += a[i] * share * (1.0 - fct);
                    }
                }
                if loot {
                    loot_g += vg;
                    loot_got += va;
                } else {
                    idle_g += vg;
                    idle_got += va;
                }
            }
            if cfg.half_h > 0.0 {
                let st = &mut e.state.cycle.resources;
                for r in Res::all() {
                    let cut = tax[r.idx()].round() as i64;
                    if cut > 0 {
                        st[r] = (st[r] - cut).max(0);
                    }
                }
            }
        }
        cum_gross += idle_g + loot_g;
        cum_got += idle_got + loot_got;
        cum_net += idle_n + loot_n;
        let cy = &e.state.cycle;
        let owned = cy.tiles().filter(|(i, _)| cy.is_owned(*i as u16)).count();
        let mut by_ring_owned = [0u32; RINGS];
        for (i, _) in cy.tiles() {
            if cy.is_owned(i as u16) {
                by_ring_owned[lv(pressure::depth(cy, i as u16))] += 1;
            }
        }
        let res: BTreeMap<&str, i64> = Res::all().map(|r| (r.id(), cy.resources[r])).collect();
        let r2 = |v: [f64; RINGS]| v.map(|x| (x * 100.0).round() / 100.0);
        lines.push(format!(
            "{{\"seed\":{seed},\"h\":{},\"score\":{},\"owned\":{owned},\"ring\":{},\"idle_g\":{idle_g:.2},\"idle_got\":{idle_got:.2},\"idle_n\":{idle_n:.2},\"loot_g\":{loot_g:.2},\"loot_got\":{loot_got:.2},\"loot_n\":{loot_n:.2},\"cum_g\":{cum_gross:.2},\"cum_got\":{cum_got:.2},\"cum_n\":{cum_net:.2},\"trips\":{trips},\"wins\":{wins},\"patrols\":{patrols},\"patrol\":{patrol:.2},\"idle_res\":{idle_res:?},\"loot_res\":{loot_res:?},\"idle_r\":{:?},\"loot_r\":{:?},\"looted\":{:?},\"owned_r\":{:?},\"res\":{}}}",
            h + 1,
            idle_engine::mech::score::total(&e.state),
            pressure::deepest_owned(cy),
            r2(idle_by_ring),
            r2(loot_by_ring),
            looted.map(|v| (v * 10.0).round() / 10.0),
            by_ring_owned,
            serde_json::to_string(&res).unwrap(),
        ));
    }
    lines
}
