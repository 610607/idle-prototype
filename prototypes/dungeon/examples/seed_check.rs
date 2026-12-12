//! 开包不改来人：同一种子，买不买包，接下来来的人（种类、名字）一样。
use dicheng::Game;
fn arrivals(mut g: Game, n: u64) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for _ in 0..n {
        g.beat();
        for a in &g.advs {
            if seen.insert(a.id) {
                out.push(format!("{}:{}:{:?}", a.id, a.kind, a.name));
            }
        }
    }
    out
}
fn main() {
    let mut g = Game::new(7);
    g.magic = 1_000_000;
    let _ = g.dawn();
    let a = arrivals(g.clone(), 200);
    let mut h = g.clone();
    for _ in 0..3 {
        if h.buy_pack(0).is_ok() {
            let _ = h.pick(0);
        }
    }
    let b = arrivals(h, 200);
    println!("来人 {} 个，一致 {}", a.len(), a == b);
}
