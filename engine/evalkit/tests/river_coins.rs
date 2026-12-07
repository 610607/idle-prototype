//! 评估工具接第二个游戏（#208 验收）：一张五乘五的小图，和 `engine/tests/tactics.rs` 同一张图
//! （中间一列是河，只有正中一座桥，对岸两格林子）。一名步兵从左边出发，有几点移动力，捡地上的
//! 钱；对岸桥头一名弓手看着两格之内，走进去就挨一箭（一共两箭）。一局的分数是钱乘三加剩下的血。
//!
//! 这个游戏实现评估工具的两个接口：
//!
//! - `Moves`（合法行动、走一步、终局分数）：通用的穷举（`subject::exhaust`）求出每张图的最高分；
//! - `Subject`（按参数打一局）：打法是“给每个候选的一步按几项特征打分、取最高的，不如停下就停”，
//!   特征的权重就是参数 θ。CMA-ES（`search::search`）在它上面搜。
//!
//! 验收：搜到的最好打法不超过穷举的上界，而且能逼近它。

use evalkit::search::{self, Options};
use evalkit::subject::{exhaust, Moves, Subject};
use idle_engine::kernel::geom::Cell;
use idle_engine::kernel::geom::Grid;
use idle_engine::rules::space::{self, Graph};

const GRID: Grid = Grid { w: 5, h: 5 };
const ARCHER: (i32, i32) = (4, 2);
const RANGE: i32 = 2;
const ARROWS: u8 = 2;
const HIT: i32 = 3;
const HP: i32 = 10;
const BUDGET: u8 = 9;

fn at(x: i32, y: i32) -> Cell {
    GRID.idx(x, y).unwrap()
}

/// 走进一格花几点：平地、桥 1，林子 2，河和弓手站的格过不去。
fn cost(v: Cell) -> Option<u8> {
    match GRID.xy(v) {
        ARCHER => None,
        (2, 2) => Some(1),
        (2, _) => None,
        (3, 1) | (3, 3) => Some(2),
        _ => Some(1),
    }
}

fn watched(v: Cell) -> bool {
    GRID.manhattan(at(ARCHER.0, ARCHER.1), v) <= RANGE
}

/// 三张图：钱放在哪（种子取模选一张）。
fn coins(seed: u64) -> Vec<Cell> {
    match seed % 3 {
        0 => vec![at(0, 0), at(1, 4), at(3, 0), at(4, 4)],
        1 => vec![at(1, 0), at(3, 1), at(3, 4), at(0, 4)],
        _ => vec![at(1, 1), at(1, 3), at(4, 0), at(3, 3)],
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct State {
    at: Cell,
    left: u8,
    hp: i32,
    arrows: u8,
    /// 还在地上的钱（按位，对应 `coins` 的下标）。
    coins: u8,
    got: u8,
    stopped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Go(Cell),
    Stop,
}

struct Game {
    seed: u64,
}

impl Game {
    fn coins(&self) -> Vec<Cell> {
        coins(self.seed)
    }
}

impl Moves for Game {
    type State = State;
    type Move = Move;
    fn start(&self, _: u64) -> State {
        State {
            at: at(0, 2),
            left: BUDGET,
            hp: HP,
            arrows: ARROWS,
            coins: (1 << self.coins().len()) - 1,
            got: 0,
            stopped: false,
        }
    }
    fn moves(&self, s: &State) -> Vec<Move> {
        if s.stopped || s.hp <= 0 {
            return Vec::new();
        }
        let mut out: Vec<Move> = GRID
            .neighbors(s.at)
            .filter(|&v| cost(v).is_some_and(|c| c <= s.left))
            .map(Move::Go)
            .collect();
        out.push(Move::Stop);
        out
    }
    fn step(&self, s: &State, m: &Move) -> State {
        let mut n = s.clone();
        match *m {
            Move::Stop => n.stopped = true,
            Move::Go(v) => {
                n.at = v;
                n.left -= cost(v).unwrap();
                if watched(v) && n.arrows > 0 {
                    n.arrows -= 1;
                    n.hp -= HIT;
                }
                if let Some(k) = self.coins().iter().position(|&c| c == v) {
                    if n.coins & (1 << k) != 0 {
                        n.coins &= !(1 << k);
                        n.got += 1;
                    }
                }
            }
        }
        n
    }
    fn value(&self, s: &State) -> f64 {
        (s.got as i32 * 3 + s.hp.max(0)) as f64
    }
}

/// 只走得通的格（钱的最短路要用）。
struct Map;

impl Graph for Map {
    type Cost = u32;
    fn size(&self) -> usize {
        GRID.tiles()
    }
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        GRID.neighbors(u as Cell).map(|c| c as usize)
    }
    fn enter(&self, v: usize) -> Option<u32> {
        cost(v as Cell).map(u32::from)
    }
}

/// 按参数打：每个候选的一步的特征（捡到钱、挨箭、离最近的钱近了几步、花几点），乘权重相加；
/// 停下的分数是 θ 的最后一项。分数最高的一步，一样高取先列出的。
struct Policy;

impl Subject for Policy {
    type Record = f64;
    fn names(&self) -> &[&str] {
        &["coin", "arrow", "closer", "cost", "stop"]
    }
    fn defaults(&self) -> &[f64] {
        &[0.0, 0.0, 0.0, 0.0, 0.0]
    }
    fn play(&self, seed: u64, theta: &[f64]) -> f64 {
        let g = Game { seed };
        let coins = g.coins();
        let near = |s: &State, v: Cell| -> f64 {
            let left: Vec<usize> = (0..coins.len())
                .filter(|&k| s.coins & (1 << k) != 0)
                .map(|k| coins[k] as usize)
                .collect();
            space::reach(&Map, &[v as usize], 99)
                .into_iter()
                .filter(|(c, _)| left.contains(c))
                .map(|(_, d)| d as f64)
                .fold(9.0, f64::min)
        };
        let mut s = g.start(seed);
        loop {
            let moves = g.moves(&s);
            if moves.is_empty() {
                return g.value(&s);
            }
            let rate = |m: &Move| match *m {
                Move::Stop => theta[4],
                Move::Go(v) => {
                    let n = g.step(&s, m);
                    theta[0] * (n.got - s.got) as f64
                        + theta[1] * (s.hp - n.hp) as f64 / HIT as f64
                        + theta[2] * (near(&s, s.at) - near(&n, v))
                        + theta[3] * (s.left - n.left) as f64
                }
            };
            let best = moves
                .iter()
                .fold(None::<(&Move, f64)>, |b, m| {
                    let r = rate(m);
                    match b {
                        Some((_, x)) if x >= r => b,
                        _ => Some((m, r)),
                    }
                })
                .unwrap()
                .0;
            s = g.step(&s, best);
        }
    }
    fn score(&self, r: &f64) -> f64 {
        *r
    }
}

#[test]
fn the_bound_holds_and_the_search_gets_close() {
    // 穷举：三张图各自的最高分。
    let bounds: Vec<f64> = (0..3)
        .map(|seed| {
            let b = exhaust(&Game { seed }, seed, 1_000_000).expect("a small map");
            // 照着穷举给的走法走一遍，分数就是它说的。
            let g = Game { seed };
            let mut s = g.start(seed);
            for m in &b.line {
                s = g.step(&s, m);
            }
            assert!(g.moves(&s).is_empty());
            assert_eq!(g.value(&s), b.best);
            b.best
        })
        .collect();
    // 什么都不做（原地停下）是满血零钱；最高分要高过它。
    assert!(bounds.iter().all(|&b| b > HP as f64), "{bounds:?}");
    // 搜索：每组参数三张图都打（种子 1000 起，取模正好三张都有）。
    let out = std::env::temp_dir().join(format!("river-coins-{}", std::process::id()));
    let o = Options {
        gens: 30,
        seeds: 3,
        out: out.to_string_lossy().into(),
        ..Options::default()
    };
    let (all, _) = search::search(&Policy, &o);
    std::fs::remove_dir_all(&out).unwrap();
    let mean_bound = bounds.iter().sum::<f64>() / 3.0;
    let best = all
        .iter()
        .map(|s| s.games.iter().sum::<f64>() / s.games.len() as f64)
        .fold(f64::NEG_INFINITY, f64::max);
    let default = (0..3)
        .map(|seed| Policy.play(seed, Policy.defaults()))
        .sum::<f64>()
        / 3.0;
    eprintln!("上界 {bounds:?}（平均 {mean_bound:.2}），搜到最好 {best:.2}，默认参数 {default:.2}");
    // 上界：搜到的不会比穷举高。逼近：比默认参数好，而且离上界不到一成。
    assert!(best <= mean_bound + 1e-9, "{best} > {mean_bound}");
    assert!(best > default, "{best} vs default {default}");
    assert!(best >= 0.9 * mean_bound, "{best} vs bound {mean_bound}");
}
