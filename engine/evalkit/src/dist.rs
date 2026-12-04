//! 分布报告（issue #153 第三步，方案 https://claude.ai/artifact/7CD6r1fZ9chh6r5cTx9e4B）：不再
//! 重跑，直接读 `eval search` 的存档，回答两件事。
//!
//! 1. **各种水平的玩家会看到什么**：把存档里的每组参数当一个“玩家”，按水平加权，
//!    `w ∝ exp(−(L − L_min)/T) / q(θ)`。`q` 是搜索实际抽样的分布（各代 CMA-ES 高斯的混合，
//!    读 `gens.jsonl`；老存档没有它就按每代样本的均值和方差估），除以它把“搜索在好的地方抽得多”
//!    的偏差去掉（重要性重新加权）。`T` 越小越像会算的玩家，`T = ∞` 是在参数盒子里随便取。
//!    单个权重截在平均的 √N 倍（截断重要性采样）。报每个 `T` 下各环到达时间和失守率的分位数，
//!    和有效样本数（ESS，太小就别信）。
//!    参数截到 [-1, 1] 时落在边界上的点，密度按截后的位置算，边界附近的权重有偏差。
//! 2. **哪些风格能赢**（风格图，MAP-Elites 的分格法，格子边界按样本的三分位数滑动）：三轴是
//!    防守占比（调守备和反击占全部命令）、出击强度（每局每天出击几次）、研究占比（研究和挑学说
//!    占全部命令），每格报样本数和最好的一组。最好的格子都挤在一个角上，说明别的打法没有活路。

use crate::scorer::Played;
use crate::search::{game_loss, Law, Sample};
use std::collections::BTreeMap;

/// 读一次搜索的目录。
pub fn load(dir: &str) -> (Vec<Sample>, Vec<Law>) {
    let read = |name: &str| std::fs::read_to_string(format!("{dir}/{name}")).ok();
    let samples: Vec<Sample> = read("archive.jsonl")
        .expect("目录里没有 archive.jsonl")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let laws = match read("gens.jsonl") {
        Some(t) => t
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect(),
        None => estimate_laws(&samples),
    };
    (samples, laws)
}

/// 没有 `gens.jsonl` 的老存档：每代按样本的均值、方差估一个对角高斯。
fn estimate_laws(samples: &[Sample]) -> Vec<Law> {
    let mut by_gen: BTreeMap<usize, Vec<&Sample>> = BTreeMap::new();
    for s in samples {
        by_gen.entry(s.gen).or_default().push(s);
    }
    by_gen
        .into_iter()
        .map(|(gen, ss)| {
            let d = ss[0].theta.len();
            let n = ss.len() as f64;
            let mean: Vec<f64> = (0..d)
                .map(|i| ss.iter().map(|s| s.theta[i]).sum::<f64>() / n)
                .collect();
            let c: Vec<f64> = (0..d)
                .map(|i| {
                    let v = ss
                        .iter()
                        .map(|s| (s.theta[i] - mean[i]).powi(2))
                        .sum::<f64>()
                        / (n - 1.0).max(1.0);
                    v.max(1e-4)
                })
                .collect();
            Law {
                gen,
                mean,
                sigma: 1.0,
                c,
            }
        })
        .collect()
}

/// `ln q(θ)`：各代高斯的等权混合。
pub fn log_q(theta: &[f64], laws: &[Law]) -> f64 {
    let logs: Vec<f64> = laws
        .iter()
        .map(|l| {
            theta
                .iter()
                .zip(&l.mean)
                .zip(&l.c)
                .map(|((x, m), c)| {
                    let v = l.sigma * l.sigma * c;
                    -0.5 * ((x - m).powi(2) / v + (std::f64::consts::TAU * v).ln())
                })
                .sum::<f64>()
        })
        .collect();
    let top = logs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    top + (logs.iter().map(|l| (l - top).exp()).sum::<f64>() / logs.len() as f64).ln()
}

/// 一组参数在风格图上的位置：（防守占比、每局每天出击几次、研究占比）。
pub fn style(s: &Sample, hours: f64) -> [f64; 3] {
    let mut k: BTreeMap<&str, f64> = BTreeMap::new();
    for g in &s.games {
        for (c, n) in &g.kinds {
            *k.entry(c.as_str()).or_default() += *n as f64;
        }
    }
    let get = |c: &str| k.get(c).copied().unwrap_or(0.0);
    let all = k.values().sum::<f64>().max(1.0);
    let games = s.games.len().max(1) as f64;
    [
        (get("garrison") + get("counter")) / all,
        get("sortie") / games / (hours / 24.0),
        (get("research") + get("pick_doctrine")) / all,
    ]
}

/// 带权的分位数；`None` 的（没到）排在最后，分位数落在那里就是“没到”。
fn wquantile(v: &[(Option<f64>, f64)], q: f64) -> Option<f64> {
    let mut v: Vec<(Option<f64>, f64)> = v.to_vec();
    v.sort_by(|a, b| match (a.0, b.0) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    let total: f64 = v.iter().map(|x| x.1).sum();
    let mut acc = 0.0;
    for (x, w) in v {
        acc += w;
        if acc >= q * total {
            return x;
        }
    }
    None
}

/// 一行加权读数：每局的到达时间和失守率，按局所属那组参数的权重。
pub struct Tempered {
    pub t: f64,
    pub ess: f64,
    /// `(环, [p25, p50, p75])`，`None` 是没到。
    pub reach: Vec<(usize, [Option<f64>; 3])>,
    pub lost: [f64; 3],
}

/// 每组参数的权重 `exp(−(L − L_min)/T) / q`，截断后归一化；`t` 为无穷时只除以 q。
pub fn weights(samples: &[Sample], laws: &[Law], t: f64) -> Vec<f64> {
    let lmin = samples
        .iter()
        .map(|s| s.l_sane)
        .fold(f64::INFINITY, f64::min);
    let logw: Vec<f64> = samples
        .iter()
        .map(|s| {
            let skill = if t.is_finite() {
                -(s.l_sane - lmin) / t
            } else {
                0.0
            };
            skill - log_q(&s.theta, laws)
        })
        .collect();
    let top = logw.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let w: Vec<f64> = logw.iter().map(|l| (l - top).exp()).collect();
    // 截断：单个权重不超过平均的 √N 倍（Ionides 2008）。几十维里密度差得极大，不截的话
    // 一两个样本拿走全部权重；截了有一点偏差，换来方差小得多。
    let n = w.len() as f64;
    let cap = w.iter().sum::<f64>() / n * n.sqrt();
    let w: Vec<f64> = w.into_iter().map(|x| x.min(cap)).collect();
    let sum: f64 = w.iter().sum();
    w.into_iter().map(|x| x / sum).collect()
}

pub fn tempered(samples: &[Sample], laws: &[Law], t: f64) -> Tempered {
    let w = weights(samples, laws, t);
    let ess = 1.0 / w.iter().map(|x| x * x).sum::<f64>();
    let per_game = |f: &dyn Fn(&Played) -> Option<f64>| -> Vec<(Option<f64>, f64)> {
        samples
            .iter()
            .zip(&w)
            .flat_map(|(s, wi)| {
                let n = s.games.len().max(1) as f64;
                s.games.iter().map(move |g| (f(g), wi / n))
            })
            .collect()
    };
    let qs = [0.25, 0.5, 0.75];
    let reach = (3..=6)
        .map(|r| {
            let v = per_game(&|g| g.reach_h[r]);
            (r, qs.map(|q| wquantile(&v, q)))
        })
        .collect();
    let lost_v = per_game(&|g| Some(g.lost_rate()));
    let lost = qs.map(|q| wquantile(&lost_v, q).unwrap_or(f64::NAN));
    Tempered {
        t,
        ess,
        reach,
        lost,
    }
}

/// `eval dist <目录>` 的输出。
pub fn print(dir: &str, hours: f64) {
    let (samples, laws) = load(dir);
    println!(
        "存档 {dir}：{} 组参数 × {} 局，{} 代抽样分布{}",
        samples.len(),
        samples.first().map_or(0, |s| s.games.len()),
        laws.len(),
        if std::path::Path::new(&format!("{dir}/gens.jsonl")).exists() {
            ""
        } else {
            "（没有 gens.jsonl，按每代样本估）"
        }
    );
    println!("\n一、按水平加权（T 小 = 会算的玩家，∞ = 参数随便取）；格子里是 p25 / p50 / p75 小时，- 是没到：");
    println!(
        "{:<6} {:>6}  {:<20} {:<20} {:<20} {:<20} 失守",
        "T", "ESS", "第 3 环", "第 4 环", "第 5 环", "第 6 环"
    );
    let h = |x: Option<f64>| x.map_or("-".to_string(), |v| format!("{v:.0}"));
    for t in [2.0, 5.0, 10.0, 20.0, 40.0, f64::INFINITY] {
        let r = tempered(&samples, &laws, t);
        let cells: Vec<String> = r
            .reach
            .iter()
            .map(|(_, q)| format!("{} / {} / {}", h(q[0]), h(q[1]), h(q[2])))
            .collect();
        println!(
            "{:<6} {:>6.1}  {:<20} {:<20} {:<20} {:<20} {:.2} / {:.2} / {:.2}",
            if t.is_finite() {
                format!("{t}")
            } else {
                "∞".into()
            },
            r.ess,
            cells[0],
            cells[1],
            cells[2],
            cells[3],
            r.lost[0],
            r.lost[1],
            r.lost[2]
        );
    }

    // 风格图：每轴按样本的三分位数切三格。
    let styles: Vec<[f64; 3]> = samples.iter().map(|s| style(s, hours)).collect();
    let cuts: Vec<[f64; 2]> = (0..3)
        .map(|a| {
            let mut v: Vec<f64> = styles.iter().map(|s| s[a]).collect();
            v.sort_by(f64::total_cmp);
            [v[v.len() / 3], v[2 * v.len() / 3]]
        })
        .collect();
    let bin = |a: usize, x: f64| (x >= cuts[a][0]) as usize + (x >= cuts[a][1]) as usize;
    let mut cells: BTreeMap<[usize; 3], Vec<usize>> = BTreeMap::new();
    for (i, s) in styles.iter().enumerate() {
        cells
            .entry([bin(0, s[0]), bin(1, s[1]), bin(2, s[2])])
            .or_default()
            .push(i);
    }
    println!(
        "\n二、风格图（每轴按三分位切成 低/中/高；防守占比 {:.2}/{:.2}，出击每局每天 {:.1}/{:.1}，研究占比 {:.3}/{:.3}）：",
        cuts[0][0], cuts[0][1], cuts[1][0], cuts[1][1], cuts[2][0], cuts[2][1]
    );
    println!("防守 出击 研究  样本   最好L_sane  它的失守  它的第5环p50");
    let level = ["低", "中", "高"];
    let mut rows: Vec<([usize; 3], usize, &Sample)> = cells
        .iter()
        .map(|(k, v)| {
            let best = v
                .iter()
                .map(|&i| &samples[i])
                .min_by(|a, b| a.l_sane.total_cmp(&b.l_sane))
                .unwrap();
            (*k, v.len(), best)
        })
        .collect();
    rows.sort_by(|a, b| a.2.l_sane.total_cmp(&b.2.l_sane));
    for (k, n, best) in rows {
        let mut r5: Vec<f64> = best.games.iter().filter_map(|g| g.reach_h[5]).collect();
        r5.sort_by(f64::total_cmp);
        let r5 = if r5.len() * 2 > best.games.len() {
            format!("{:.0}", r5[best.games.len() / 2])
        } else {
            "-".into()
        };
        println!(
            "{}   {}   {}    {:>4}   {:>9.1}   {:>7.2}   {:>8}",
            level[k[0]], level[k[1]], level[k[2]], n, best.l_sane, best.lost, r5
        );
    }
    let losses: Vec<f64> = samples
        .iter()
        .flat_map(|s| s.games.iter().map(|g| game_loss(g, hours as i64)))
        .collect();
    let reached = samples
        .iter()
        .flat_map(|s| &s.games)
        .filter(|g| g.reach_h[5].is_some())
        .count();
    println!(
        "\n全部 {} 局里 {} 局到了第 5 环；单局损失最小 {:.1} 小时。",
        losses.len(),
        reached,
        losses.iter().copied().fold(f64::INFINITY, f64::min)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(gen: usize, theta: Vec<f64>, l: f64) -> Sample {
        Sample {
            gen,
            theta,
            seeds: vec![],
            games: vec![Played::default()],
            l_best: l,
            l_sane: l,
            lost: 0.0,
        }
    }

    /// 重要性权重：样本密的地方每个样本分到的权重少；T 很小时权重全落在最好的那组。
    #[test]
    fn weights_undo_sampling_density_and_follow_skill() {
        let laws = vec![Law {
            gen: 0,
            mean: vec![0.0],
            sigma: 0.2,
            c: vec![1.0],
        }];
        let s = vec![sample(0, vec![0.0], 10.0), sample(0, vec![0.4], 20.0)];
        let w = weights(&s, &laws, f64::INFINITY);
        assert!(w[1] > w[0], "{w:?}");
        let w = weights(&s, &laws, 0.01);
        assert!(w[0] > 0.999, "{w:?}");
    }

    #[test]
    fn weighted_quantile_puts_missing_last() {
        let v = vec![(Some(1.0), 1.0), (Some(3.0), 1.0), (None, 2.0)];
        assert_eq!(wquantile(&v, 0.25), Some(1.0));
        assert_eq!(wquantile(&v, 0.5), Some(3.0));
        assert_eq!(wquantile(&v, 0.75), None);
    }
}
