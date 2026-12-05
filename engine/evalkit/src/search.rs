//! 参数搜索（issue #153 第二步，方案 https://claude.ai/artifact/7CD6r1fZ9chh6r5cTx9e4B）：在打分式
//! 打法（[`crate::scorer`]）的参数 θ 上跑可分离的 CMA-ES（sep-CMA-ES，Ros & Hansen 2008：协方差
//! 只留对角线，几十维时每代的更新是线性的），找第 `hours` 小时正式局分数最高的打法。
//!
//! - 一组参数跑若干个种子；同一代的参数用同一批种子（比较公平），每代换一批（不对着几个种子调）。
//! - 只算分数（设计者 2026-12-04 定；设计总纲“花了投入的都折成分数，分数是验收的读数”）：一局的
//!   损失是最后一刻总分的相反数，一组参数的 `L_best` 取各种子的上四分位（= 分数的下四分位：多数
//!   种子都要高，不靠运气）。进环、失守都只作读数；`λ` 默认 0，给了才按
//!   `L_sane = L_best + λ × max(0, 失守率中位数 − 上限)` 罚（上限读 `goals.json` 的 `surge_lost.all`）。
//!   搜出来偏到哪一组分数（经营、防守、探索），就是分数的权重在奖励什么。
//! - 每一组参数、每个种子的结果都写进存档（`archive.jsonl`，一行一组；每代的抽样分布写进
//!   `gens.jsonl`），后面的分布报告（重新加权、
//!   按风格分格）从存档里读，不再重跑。
//! - 最后在留出的种子（0..n，搜索时没用过）上把默认参数、最后的均值和存档里最好的几组重跑一遍
//!   对照，免得把运气好当成打法好。

use crate::scorer::{Played, Rivercity, Theta, DEFAULTS, NAMES};
use crate::subject::Subject;
use std::io::Write;

/// 搜索的设定（`eval search` 的参数）。
#[derive(Clone, Debug)]
pub struct Options {
    /// 每代几组参数（0 = CMA-ES 的默认 4 + 3 ln d）。
    pub pop: usize,
    pub gens: usize,
    /// 每组参数跑几个种子。
    pub seeds: usize,
    pub hours: i64,
    pub every: i64,
    /// 初始步长（参数都在 [-1, 1]）。
    pub sigma: f64,
    /// 搜索自己的随机数种子。
    pub rng: u64,
    /// 失守率每超上限 1，损失加多少（分数）。默认 0：只算分数，失守只作读数。
    pub lambda: f64,
    /// 存档和结果写到这里。
    pub out: String,
    /// 对照组（界城专用，`variant.rs`）；存档目录里另写一个 `variant.txt`。
    pub variant: crate::variant::Variant,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            pop: 0,
            gens: 20,
            seeds: 8,
            hours: 72,
            every: 1,
            sigma: 0.3,
            rng: 1,
            lambda: 0.0,
            out: "target/search".into(),
            variant: crate::variant::Variant::Base,
        }
    }
}

/// 存档里的一行：一组参数在一批种子上的结果。`R` 是游戏一局的记录（界城是 [`Played`]）。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(bound(
    serialize = "R: serde::Serialize",
    deserialize = "R: serde::de::DeserializeOwned"
))]
pub struct Sample<R = Played> {
    pub gen: usize,
    /// 实际跑的参数（已截到 [-1, 1]），按 [`NAMES`] 的顺序。
    pub theta: Vec<f64>,
    pub seeds: Vec<u64>,
    pub games: Vec<R>,
    pub l_best: f64,
    pub l_sane: f64,
    /// 失守率中位数（游戏的“吃紧”读数，[`Subject::strain`]）。
    pub lost: f64,
}

/// 一代的抽样分布：`N(mean, sigma² · diag(c))`，抽出来再截到 [-1, 1]；`uniform` 时是参数盒子
/// [-1, 1]^d 里均匀抽（`eval sample`）。`gens.jsonl` 一行一代。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Law {
    pub gen: usize,
    pub mean: Vec<f64>,
    pub sigma: f64,
    pub c: Vec<f64>,
    /// 这一代抽了几组（混合密度按它加权；老文件没有，按每代一样多算）。
    #[serde(default)]
    pub n: usize,
    #[serde(default)]
    pub uniform: bool,
}

/// 一局的损失：游戏给的分数的相反数（越小越好）。界城是最后一刻正式局的总分（只算分数，
/// 设计者 2026-12-04 定）：进环快不快、失守多少都只作读数，搜出来偏到哪一组分数，就是分数权重
/// 在奖励什么。
pub fn game_loss<G: Subject>(g: &G, r: &G::Record) -> f64 {
    -g.score(r)
}

fn quantile(mut v: Vec<f64>, q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let i = ((v.len() - 1) as f64 * q).round() as usize;
    v[i]
}

/// `(L_best, L_sane, 吃紧读数的中位数)`。
pub fn losses<G: Subject>(
    g: &G,
    games: &[G::Record],
    lambda: f64,
    lost_max: f64,
) -> (f64, f64, f64) {
    let best = quantile(games.iter().map(|r| game_loss(g, r)).collect(), 0.75);
    let lost = quantile(games.iter().map(|r| g.strain(r)).collect(), 0.5);
    (best, best + lambda * (lost - lost_max).max(0.0), lost)
}

/// 设计目标里来潮失守率的上限（`goals.json` 的 `surge_lost.all` 那一条的 `max`）。
pub fn lost_max() -> f64 {
    let text = std::fs::read_to_string(crate::review::goals_path()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    fn find(v: &serde_json::Value) -> Option<f64> {
        match v {
            serde_json::Value::Object(m) => m
                .get("surge_lost.all")
                .and_then(|r| r.get(0)?.get("max")?.as_f64())
                .or_else(|| m.values().find_map(find)),
            serde_json::Value::Array(a) => a.iter().find_map(find),
            _ => None,
        }
    }
    find(&v).expect("goals.json 里没有 surge_lost.all 的上限")
}

/// 很多组参数 × 种子一起跑，按核数分线程。
pub fn play_batch<G: Subject>(g: &G, thetas: &[Theta], seeds: &[u64]) -> Vec<Vec<G::Record>> {
    let jobs: Vec<(usize, usize)> = (0..thetas.len())
        .flat_map(|t| (0..seeds.len()).map(move |s| (t, s)))
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(vec![vec![G::Record::default(); seeds.len()]; thetas.len()]);
    std::thread::scope(|sc| {
        for _ in 0..threads.min(jobs.len()) {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&(t, s)) = jobs.get(k) else { break };
                let p = g.play(seeds[s], &thetas[t].0);
                out.lock().unwrap()[t][s] = p;
            });
        }
    });
    out.into_inner().unwrap()
}

/// splitmix64：搜索自己的随机数，和游戏的随机数无关。
pub(crate) struct Rng(pub(crate) u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// (0, 1]
    pub(crate) fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 1.0) / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        let (u, v) = (self.unit(), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// sep-CMA-ES 的状态。
struct Cma {
    n: usize,
    lambda: usize,
    weights: Vec<f64>,
    mueff: f64,
    cs: f64,
    ds: f64,
    cc: f64,
    c1: f64,
    cmu: f64,
    chi_n: f64,
    mean: Vec<f64>,
    sigma: f64,
    /// 协方差的对角线。
    c: Vec<f64>,
    ps: Vec<f64>,
    pc: Vec<f64>,
    gen: usize,
}

impl Cma {
    fn new(mean: Vec<f64>, sigma: f64, pop: usize) -> Cma {
        let n = mean.len();
        let nf = n as f64;
        let lambda = if pop > 0 {
            pop
        } else {
            4 + (3.0 * nf.ln()).floor() as usize
        };
        let mu = lambda / 2;
        let raw: Vec<f64> = (0..mu)
            .map(|i| (mu as f64 + 0.5).ln() - ((i + 1) as f64).ln())
            .collect();
        let sum: f64 = raw.iter().sum();
        let weights: Vec<f64> = raw.iter().map(|w| w / sum).collect();
        let mueff = 1.0 / weights.iter().map(|w| w * w).sum::<f64>();
        let cs = (mueff + 2.0) / (nf + mueff + 5.0);
        let ds = 1.0 + 2.0 * (((mueff - 1.0) / (nf + 1.0)).sqrt() - 1.0).max(0.0) + cs;
        let cc = (4.0 + mueff / nf) / (nf + 4.0 + 2.0 * mueff / nf);
        let c1 = 2.0 / ((nf + 1.3).powi(2) + mueff);
        let cmu = (1.0 - c1).min(2.0 * (mueff - 2.0 + 1.0 / mueff) / ((nf + 2.0).powi(2) + mueff));
        // 只留对角线时学习率可以放大 (n + 2) / 3 倍（Ros & Hansen 2008）。
        let sep = (nf + 2.0) / 3.0;
        let (c1, cmu) = (
            (c1 * sep).min(1.0),
            (cmu * sep).min(1.0 - (c1 * sep).min(1.0)),
        );
        Cma {
            n,
            lambda,
            weights,
            mueff,
            cs,
            ds,
            cc,
            c1,
            cmu,
            chi_n: nf.sqrt() * (1.0 - 1.0 / (4.0 * nf) + 1.0 / (21.0 * nf * nf)),
            mean,
            sigma,
            c: vec![1.0; n],
            ps: vec![0.0; n],
            pc: vec![0.0; n],
            gen: 0,
        }
    }

    /// 这一代的参数（已截到 [-1, 1]）。
    fn ask(&self, rng: &mut Rng) -> Vec<Vec<f64>> {
        (0..self.lambda)
            .map(|_| {
                (0..self.n)
                    .map(|i| {
                        let x = self.mean[i] + self.sigma * self.c[i].sqrt() * rng.normal();
                        x.clamp(-1.0, 1.0)
                    })
                    .collect()
            })
            .collect()
    }

    /// 按损失从小到大排好的这一代参数，更新均值、步长和协方差。截过的点按截后的位置算
    /// （修补法），均值不会跑出边界太远。
    fn tell(&mut self, sorted: &[Vec<f64>]) {
        let n = self.n;
        let ys: Vec<Vec<f64>> = sorted
            .iter()
            .take(self.weights.len())
            .map(|x| (0..n).map(|i| (x[i] - self.mean[i]) / self.sigma).collect())
            .collect();
        let yw: Vec<f64> = (0..n)
            .map(|i| self.weights.iter().zip(&ys).map(|(w, y)| w * y[i]).sum())
            .collect();
        for i in 0..n {
            self.mean[i] += self.sigma * yw[i];
        }
        let k = (self.cs * (2.0 - self.cs) * self.mueff).sqrt();
        for i in 0..n {
            self.ps[i] = (1.0 - self.cs) * self.ps[i] + k * yw[i] / self.c[i].sqrt();
        }
        let ps_norm = self.ps.iter().map(|p| p * p).sum::<f64>().sqrt();
        self.gen += 1;
        let hs = ps_norm / (1.0 - (1.0 - self.cs).powi(2 * self.gen as i32)).sqrt()
            < (1.4 + 2.0 / (n as f64 + 1.0)) * self.chi_n;
        let hs = hs as u8 as f64;
        let kc = (self.cc * (2.0 - self.cc) * self.mueff).sqrt();
        for i in 0..n {
            self.pc[i] = (1.0 - self.cc) * self.pc[i] + hs * kc * yw[i];
            let rank_mu: f64 = self
                .weights
                .iter()
                .zip(&ys)
                .map(|(w, y)| w * y[i] * y[i])
                .sum();
            self.c[i] = (1.0 - self.c1 - self.cmu) * self.c[i]
                + self.c1
                    * (self.pc[i] * self.pc[i]
                        + (1.0 - hs) * self.cc * (2.0 - self.cc) * self.c[i])
                + self.cmu * rank_mu;
        }
        self.sigma *= ((self.cs / self.ds) * (ps_norm / self.chi_n - 1.0)).exp();
    }
}

/// 跑一次搜索：写存档，打印每代的读数和最后的对照（界城）。
pub fn run(o: &Options) {
    let g = Rivercity {
        hours: o.hours,
        every: o.every,
        variant: o.variant,
    };
    mark_variant(o);
    let lost_max = g.strain_max();
    let (all, mean) = search(&g, o);
    report(o, &all, mean, lost_max);
}

/// 在任一游戏上跑 sep-CMA-ES：写存档（`archive.jsonl`、`gens.jsonl`、`mean.json`），打印每代的
/// 读数；返回全部样本和最后的均值。
pub fn search<G: Subject>(game: &G, o: &Options) -> (Vec<Sample<G::Record>>, Theta) {
    let lost_max = game.strain_max();
    std::fs::create_dir_all(&o.out).unwrap();
    let path = format!("{}/archive.jsonl", o.out);
    let mut archive = std::fs::File::create(&path).unwrap();
    let mut laws = std::fs::File::create(format!("{}/gens.jsonl", o.out)).unwrap();
    let mut rng = Rng(o.rng);
    let mut cma = Cma::new(game.defaults().to_vec(), o.sigma, o.pop);
    println!(
        "sep-CMA-ES：{} 维、每代 {} 组 × {} 种子 × {} 小时，失守上限 {lost_max}，λ {}；存档 {path}",
        cma.n, cma.lambda, o.seeds, o.hours, o.lambda
    );
    println!("gen  L_sane(最好/中位，负的分数)  L_best  lost   sigma   用时");
    let mut all: Vec<Sample<G::Record>> = Vec::new();
    for g in 0..o.gens {
        let t0 = std::time::Instant::now();
        // 搜索用的种子从 1000 起，每代一批；0.. 留给最后的对照。
        let seeds: Vec<u64> = (0..o.seeds as u64)
            .map(|k| 1000 + (g * o.seeds) as u64 + k)
            .collect();
        // 这一代从哪个分布里抽（分布报告算重要性权重要用）。
        let law = Law {
            gen: g,
            mean: cma.mean.clone(),
            sigma: cma.sigma,
            c: cma.c.clone(),
            n: cma.lambda,
            uniform: false,
        };
        writeln!(laws, "{}", serde_json::to_string(&law).unwrap()).unwrap();
        let xs = cma.ask(&mut rng);
        let thetas: Vec<Theta> = xs.iter().map(|x| Theta(x.clone())).collect();
        let results = play_batch(game, &thetas, &seeds);
        let mut gen: Vec<Sample<G::Record>> = xs
            .into_iter()
            .zip(results)
            .map(|(theta, games)| {
                let (l_best, l_sane, lost) = losses(game, &games, o.lambda, lost_max);
                Sample {
                    gen: g,
                    theta,
                    seeds: seeds.clone(),
                    games,
                    l_best,
                    l_sane,
                    lost,
                }
            })
            .collect();
        for s in &gen {
            writeln!(archive, "{}", serde_json::to_string(s).unwrap()).unwrap();
        }
        gen.sort_by(|a, b| a.l_sane.total_cmp(&b.l_sane));
        cma.tell(&gen.iter().map(|s| s.theta.clone()).collect::<Vec<_>>());
        println!(
            "{g:<4} {:>7.1} / {:<7.1}  {:>6.1}  {:.2}   {:.3}   {:.0}s",
            gen[0].l_sane,
            gen[gen.len() / 2].l_sane,
            gen[0].l_best,
            gen[0].lost,
            cma.sigma,
            t0.elapsed().as_secs_f64()
        );
        all.extend(gen);
    }
    let mean = Theta(cma.mean.iter().map(|x| x.clamp(-1.0, 1.0)).collect());
    std::fs::write(format!("{}/mean.json", o.out), mean.to_json()).unwrap();
    (all, mean)
}

/// 宽范围抽样（`eval sample`）：在参数盒子 [-1, 1]^d 里均匀抽 `n` 组，都跑同一批种子（从
/// 5000 起），写成和搜索一样的存档（`archive.jsonl` + `gens.jsonl`，一个均匀分布），给
/// `eval dist` 和搜索的存档合在一起用：搜索的样本挤在最好的打法附近，“一般玩家”那头靠这批。
pub fn sample(o: &Options, n: usize) {
    let g = Rivercity {
        hours: o.hours,
        every: o.every,
        variant: o.variant,
    };
    mark_variant(o);
    sample_on(&g, o, n);
}

/// 存档目录里记下是哪个对照组（分布报告别把几组混在一起读）。
fn mark_variant(o: &Options) {
    std::fs::create_dir_all(&o.out).unwrap();
    std::fs::write(format!("{}/variant.txt", o.out), o.variant.name()).unwrap();
}

/// [`sample`] 在任一游戏上。
pub fn sample_on<G: Subject>(g: &G, o: &Options, n: usize) {
    let lost_max = g.strain_max();
    std::fs::create_dir_all(&o.out).unwrap();
    let d = g.names().len();
    let law = Law {
        gen: 0,
        mean: vec![0.0; d],
        sigma: 1.0,
        c: vec![1.0; d],
        n,
        uniform: true,
    };
    std::fs::write(
        format!("{}/gens.jsonl", o.out),
        serde_json::to_string(&law).unwrap() + "\n",
    )
    .unwrap();
    let mut rng = Rng(o.rng);
    let xs: Vec<Vec<f64>> = (0..n)
        .map(|_| (0..d).map(|_| rng.unit() * 2.0 - 1.0).collect())
        .collect();
    let seeds: Vec<u64> = (0..o.seeds as u64).map(|k| 5000 + k).collect();
    let t0 = std::time::Instant::now();
    let thetas: Vec<Theta> = xs.iter().map(|x| Theta(x.clone())).collect();
    let results = play_batch(g, &thetas, &seeds);
    let mut archive = std::fs::File::create(format!("{}/archive.jsonl", o.out)).unwrap();
    let mut l: Vec<f64> = Vec::new();
    for (theta, games) in xs.into_iter().zip(results) {
        let (l_best, l_sane, lost) = losses(g, &games, o.lambda, lost_max);
        l.push(l_sane);
        let s = Sample {
            gen: 0,
            theta,
            seeds: seeds.clone(),
            games,
            l_best,
            l_sane,
            lost,
        };
        writeln!(archive, "{}", serde_json::to_string(&s).unwrap()).unwrap();
    }
    println!(
        "均匀抽了 {n} 组 × {} 种子 × {} 小时，用时 {:.0} 秒；L_sane 最小 {:.1}、中位 {:.1}；存档 {}",
        o.seeds,
        o.hours,
        t0.elapsed().as_secs_f64(),
        quantile(l.clone(), 0.0),
        quantile(l, 0.5),
        o.out
    );
}

/// 留出的种子上对照：默认参数、最后的均值、存档里 `L_sane` 最好的三组。
fn report(o: &Options, all: &[Sample], mean: Theta, lost_max: f64) {
    let mut ranked: Vec<&Sample> = all.iter().collect();
    ranked.sort_by(|a, b| a.l_sane.total_cmp(&b.l_sane));
    let mut names = vec!["默认".to_string(), "均值".to_string()];
    let mut thetas = vec![Theta::default(), mean];
    for (k, s) in ranked.iter().take(3).enumerate() {
        names.push(format!("存档第{}（第{}代）", k + 1, s.gen));
        thetas.push(Theta(s.theta.clone()));
    }
    let seeds: Vec<u64> = (0..o.seeds as u64).collect();
    let g = Rivercity {
        hours: o.hours,
        every: o.every,
        variant: o.variant,
    };
    let results = play_batch(&g, &thetas, &seeds);
    println!("\n留出种子 0..{} 上：", o.seeds);
    println!(
        "{:<18} 分数p25  p50   经营  防守  探索   失守  占够第5环p50",
        ""
    );
    let med = |v: Vec<f64>| quantile(v, 0.5);
    let mut best: Option<(f64, usize)> = None;
    for (k, (name, games)) in names.iter().zip(&results).enumerate() {
        let (_, ls, lost) = losses(&g, games, o.lambda, lost_max);
        if best.is_none_or(|(b, _)| ls < b) {
            best = Some((ls, k));
        }
        let part = |i: usize| med(games.iter().map(|g| g.final_score()[i] as f64).collect());
        let held: Vec<f64> = games.iter().filter_map(|p| p.progress()[5]).collect();
        let held = if held.len() * 2 > games.len() {
            format!("{:.1}", med(held))
        } else {
            "-".into()
        };
        println!(
            "{name:<18} {:>6.0}  {:>5.0}  {:>4.0}  {:>4.0}  {:>4.0}   {lost:.2}  {held}",
            quantile(
                games.iter().map(|g| g.final_score()[0] as f64).collect(),
                0.25
            ),
            part(0),
            part(1),
            part(2),
            part(3),
        );
    }
    let (_, k) = best.unwrap();
    let theta = &thetas[k];
    std::fs::write(format!("{}/best.json", o.out), theta.to_json()).unwrap();
    // 和默认参数差得最多的几项：读作“搜索觉得什么要紧”，也是找漏洞时先看的地方。
    let mut diff: Vec<(f64, &str, f64, f64)> = NAMES
        .iter()
        .enumerate()
        .map(|(i, n)| {
            (
                (theta.0[i] - DEFAULTS[i]).abs(),
                *n,
                DEFAULTS[i],
                theta.0[i],
            )
        })
        .collect();
    diff.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!(
        "\n留出种子上最好的是“{}”（写进 best.json），和默认差得最多的参数：",
        names[k]
    );
    for (_, n, d, t) in diff.iter().take(10) {
        println!("  {n:<14} {d:>6.2} → {t:>6.2}");
    }
    let mut kinds: std::collections::BTreeMap<&str, u32> = Default::default();
    for p in &results[k] {
        for (c, n) in &p.kinds {
            *kinds.entry(c.as_str()).or_default() += n;
        }
    }
    println!("命令：{}", serde_json::to_string(&kinds).unwrap());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 在一个已知的二次函数上，sep-CMA-ES 要能找到最小点。
    #[test]
    fn cma_finds_a_quadratic_minimum() {
        let target = [0.3, -0.5, 0.7, 0.0, -0.2];
        let f = |x: &[f64]| {
            x.iter()
                .zip(&target)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f64>()
        };
        let mut rng = Rng(7);
        let mut cma = Cma::new(vec![0.0; 5], 0.3, 0);
        for _ in 0..150 {
            let mut xs = cma.ask(&mut rng);
            xs.sort_by(|a, b| f(a).total_cmp(&f(b)));
            cma.tell(&xs);
        }
        assert!(f(&cma.mean) < 1e-6, "{:?}", cma.mean);
    }

    /// 一个不是界城的游戏：一局的分数是离目标点多近，记录就是这个分数。
    struct Bowl;

    impl Subject for Bowl {
        type Record = f64;
        fn names(&self) -> &[&str] {
            &["x", "y"]
        }
        fn defaults(&self) -> &[f64] {
            &[0.0, 0.0]
        }
        fn play(&self, seed: u64, theta: &[f64]) -> f64 {
            let wobble = (seed % 3) as f64 * 1e-3;
            -((theta[0] - 0.5).powi(2) + (theta[1] + 0.25).powi(2)) - wobble
        }
        fn score(&self, r: &f64) -> f64 {
            *r
        }
    }

    #[test]
    fn the_search_runs_on_any_subject() {
        let out = std::env::temp_dir().join(format!("search-bowl-{}", std::process::id()));
        let o = Options {
            gens: 40,
            seeds: 2,
            out: out.to_string_lossy().into(),
            ..Options::default()
        };
        let (all, mean) = search(&Bowl, &o);
        assert_eq!(all.len(), 40 * Cma::new(vec![0.0; 2], 0.3, 0).lambda);
        assert!(
            (mean.0[0] - 0.5).abs() < 0.05 && (mean.0[1] + 0.25).abs() < 0.05,
            "{mean:?}"
        );
        let (back, laws) = crate::dist::load::<f64>(&o.out);
        assert_eq!((back.len(), laws.len()), (all.len(), 40));
        std::fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn game_loss_is_minus_final_score() {
        let mut p = Played::default();
        p.score.insert(24, [50, 20, 20, 10]);
        p.score.insert(72, [300, 100, 100, 100]);
        let g = Rivercity {
            hours: 72,
            every: 1,
            variant: crate::variant::Variant::Base,
        };
        assert_eq!(game_loss(&g, &p), -300.0);
    }

    #[test]
    fn goals_have_a_lost_limit() {
        assert!(lost_max() > 0.0 && lost_max() < 1.0);
    }
}
