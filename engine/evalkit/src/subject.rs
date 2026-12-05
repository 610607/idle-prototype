//! 被评估的游戏（#208，方案 https://claude.ai/artifact/Qzik1ywWno8q7HTZoU1St9 ）：搜索、宽范围
//! 抽样（`search`）只通过这个接口打局，不认识是哪个游戏。
//!
//! 一个游戏要给的：打法参数 θ 有几维、各叫什么、默认值；按 θ 和种子打一局，记下一局的记录；
//! 记录的分数（越高越好）；可选一个“吃紧”的读数和它的上限（界城是来潮失守率和设计目标里的
//! 上限），搜索给了 λ 才按它罚。界城的实现是 [`crate::scorer::Rivercity`]。

use serde::de::DeserializeOwned;
use serde::Serialize;

/// 一个可以按参数打局的游戏。
pub trait Subject: Sync {
    /// 一局的记录（写进存档，分布报告从存档读）。
    type Record: Clone + Default + Send + Serialize + DeserializeOwned;

    /// 参数的名字，按 θ 的顺序。
    fn names(&self) -> &[&str];
    /// 默认参数（搜索从这里出发）。参数都在 [-1, 1]。
    fn defaults(&self) -> &[f64];
    /// 按 θ、种子打一局。
    fn play(&self, seed: u64, theta: &[f64]) -> Self::Record;
    /// 一局的分数，越高越好。
    fn score(&self, r: &Self::Record) -> f64;
    /// 一局“吃紧”的读数（界城：来潮失守率）；没有的游戏是 0。
    fn strain(&self, _: &Self::Record) -> f64 {
        0.0
    }
    /// “吃紧”的上限，超过的部分乘 λ 罚；没有的游戏是 0。
    fn strain_max(&self) -> f64 {
        0.0
    }
}

/// 可选：一局能一步一步走的游戏（小图上穷举、求界用）。局面要能比较和取哈希（穷举按局面去重）。
pub trait Moves {
    type State: Clone + Eq + std::hash::Hash;
    type Move: Clone;
    /// 这个种子的开局。
    fn start(&self, seed: u64) -> Self::State;
    /// 这个局面上的合法行动；没有就是终局。
    fn moves(&self, s: &Self::State) -> Vec<Self::Move>;
    /// 走一步。
    fn step(&self, s: &Self::State, m: &Self::Move) -> Self::State;
    /// 终局的分数，越高越好。
    fn value(&self, s: &Self::State) -> f64;
}

/// 穷举的结果：这一局能拿到的最高分（上界）、一条拿到它的走法、看了几个不同的局面。
#[derive(Clone, Debug)]
pub struct Bound<M> {
    pub best: f64,
    pub line: Vec<M>,
    pub states: usize,
}

/// 从这个种子的开局穷举所有走法（深度优先，局面相同的只算一次），求最高分。局面超过
/// `limit` 个就放弃（`None`）：图太大了，穷举不了。分数一样时取先列出的行动。
pub fn exhaust<G: Moves>(g: &G, seed: u64, limit: usize) -> Option<Bound<G::Move>> {
    use std::collections::HashMap;
    fn go<G: Moves>(
        g: &G,
        s: &G::State,
        memo: &mut HashMap<G::State, (f64, Option<G::Move>)>,
        limit: usize,
    ) -> Option<f64> {
        if let Some((v, _)) = memo.get(s) {
            return Some(*v);
        }
        if memo.len() >= limit {
            return None;
        }
        let mut best: (f64, Option<G::Move>) = (f64::NEG_INFINITY, None);
        let moves = g.moves(s);
        if moves.is_empty() {
            best.0 = g.value(s);
        }
        for m in moves {
            let v = go(g, &g.step(s, &m), memo, limit)?;
            if v > best.0 {
                best = (v, Some(m));
            }
        }
        let v = best.0;
        memo.insert(s.clone(), best);
        Some(v)
    }
    let mut memo = HashMap::new();
    let start = g.start(seed);
    let best = go(g, &start, &mut memo, limit)?;
    let mut line = Vec::new();
    let mut s = start;
    while let Some((_, Some(m))) = memo.get(&s) {
        let m = m.clone();
        s = g.step(&s, &m);
        line.push(m);
    }
    Some(Bound {
        best,
        line,
        states: memo.len(),
    })
}
