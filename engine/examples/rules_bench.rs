//! 规则层的性能读数（底座线第 7 项）：255×255 的随机图上量寻路、视野和反应表查表，只出读数、
//! 不设门槛。每日整套在 `main` 上跑一遍，读数写进跟踪帖（`scripts/daily.mjs`），改实体和反应表时
//! 看得出变慢没有。只用固定区的公开接口，不认识这个游戏。
//!
//! `cargo run --profile fast --example rules_bench`（`--json` 只打一行 JSON）

use idle_engine::kernel::geom::{Grid, Metric};
use idle_engine::kernel::pairs::PairTable;
use idle_engine::kernel::rng::Rng;
use idle_engine::rules::space::floor::{Floor, Steps};
use idle_engine::rules::space::sight::{self, Walls};
use idle_engine::rules::space::{self};
use std::time::Instant;

/// 边长：格子编号是 u16，256×256 正好多一格，`Grid::all()` 会是空的（#440），先用 255。
const SIDE: i32 = 255;
/// 每项量几遍，取中位数。
const RUNS: usize = 5;

/// 跑 `RUNS` 遍取中位数（毫秒），`f` 返回一个数防止被优化掉。
fn time(mut f: impl FnMut() -> u64) -> (f64, u64) {
    let mut ms = Vec::with_capacity(RUNS);
    let mut sum = 0;
    for _ in 0..RUNS {
        let t = Instant::now();
        sum = f();
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (ms[RUNS / 2], sum)
}

fn main() {
    let json = std::env::args().any(|a| a == "--json");
    let g = Grid { w: SIDE, h: SIDE };
    let n = g.tiles();
    let mut rng = Rng::new(2026);
    // 两成墙，其余每格花 1–3。
    let cost: Vec<Option<u32>> = (0..n)
        .map(|_| (rng.below(100) >= 20).then(|| 1 + rng.below(3)))
        .collect();
    let open: Vec<usize> = (0..n).filter(|&i| cost[i].is_some()).collect();
    let floor = Floor::new(g, Steps::Eight, |c: u16| cost[c as usize]);
    let mut out: Vec<(&str, f64, u64)> = Vec::new();

    // 寻路：20 对随机的空格之间花得最少的路。
    let pairs: Vec<(usize, usize)> = (0..20)
        .map(|_| {
            let a = open[rng.below(open.len() as u32) as usize];
            let b = open[rng.below(open.len() as u32) as usize];
            (a, b)
        })
        .collect();
    let (ms, sum) = time(|| {
        pairs
            .iter()
            .map(|&(a, b)| space::shortest(&floor, &[a], b).map_or(0, |p| p.len() as u64))
            .sum()
    });
    out.push(("path_20", ms, sum));

    // 预算内能到哪：从 20 格各走 60 点。
    let (ms, sum) = time(|| {
        pairs
            .iter()
            .map(|&(a, _)| space::reach(&floor, &[a], 60).len() as u64)
            .sum()
    });
    out.push(("reach_20x60", ms, sum));

    // 连通分量：整张图一遍。
    let (ms, sum) = time(|| {
        space::components(&floor)
            .iter()
            .filter_map(|c| *c)
            .max()
            .map_or(0, |c| c as u64 + 1)
    });
    out.push(("components", ms, sum));

    // 视野：1000 格各看半径 12。
    let walls = Walls(|c: u16| cost[c as usize].is_none());
    let eyes: Vec<u16> = (0..1000)
        .map(|_| open[rng.below(open.len() as u32) as usize] as u16)
        .collect();
    let (ms, sum) = time(|| {
        eyes.iter()
            .map(|&e| sight::view(g, e, 12, Metric::Chebyshev, &walls).len() as u64)
            .sum()
    });
    out.push(("view_1000x12", ms, sum));

    // 反应表：4096 种标签、8192 行（每行一对，三成不写那一边）；每格 8 个标签（常见的多），
    // 每格拿自己的标签对四邻的标签查一遍。
    let keys = 4096u32;
    let zipf = |rng: &mut Rng| -> u32 {
        // 近似齐夫分布：取两次均匀数的乘积，小号常见。
        let a = rng.below(keys) as u64;
        let b = rng.below(keys) as u64;
        (a * b / keys as u64) as u32
    };
    let items: Vec<(u32, Option<u32>)> = (0..keys * 2)
        .map(|_| {
            let a = zipf(&mut rng);
            let b = (rng.below(10) >= 3).then(|| zipf(&mut rng));
            (a, b)
        })
        .collect();
    let table = PairTable::new(keys, &items);
    let tags: Vec<Vec<u32>> = (0..n)
        .map(|_| {
            let mut t: Vec<u32> = (0..8).map(|_| zipf(&mut rng)).collect();
            t.sort_unstable();
            t.dedup();
            t
        })
        .collect();
    let mut hits = Vec::new();
    let mut near: Vec<u32> = Vec::new();
    let (ms, sum) = time(|| {
        let mut total = 0u64;
        for c in 0..n {
            near.clear();
            for m in g.neighbors(c as u16) {
                near.extend_from_slice(&tags[m as usize]);
            }
            near.sort_unstable();
            near.dedup();
            table.find(&tags[c], &near, &mut hits);
            total += hits.len() as u64;
        }
        total
    });
    out.push(("react_map", ms, sum));

    if json {
        let fields: Vec<String> = out
            .iter()
            .map(|(k, ms, _)| format!("\"{k}\":{ms:.2}"))
            .collect();
        println!("{{{}}}", fields.join(","));
    } else {
        for (k, ms, sum) in &out {
            println!("{k:<14} {ms:>9.2} ms   ({sum})");
        }
    }
}
