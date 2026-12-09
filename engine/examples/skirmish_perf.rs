//! 小地图的性能读数（第三轮第 6 步）：在大验证图 `field` 和把它铺成 2×2、3×3 的大图上，量
//! 一回合敌人行动（待机）、一次走路预演（`plan`）和整趟逐格走的耗时。
//!
//! `cargo run --profile fast --example skirmish_perf`

use idle_engine::data::content;
use idle_engine::data::skirmish::{GroupDef, SkirmishDef};
use idle_engine::kernel::entity::EntityId;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::sim;
use idle_engine::mech::skirmish::{self, Site, Skirmish};
use idle_engine::mech::state::GameState;
use std::time::Instant;

fn game() -> GameState {
    let mut s = sim::new_game(7, 1_760_000_000, "perf");
    idle_engine::mech::sim::start_map(&mut s, "world").unwrap();
    s.cycle.unlocks = None;
    s
}

fn party(s: &GameState) -> Vec<EntityId> {
    let q = s.cycle.squads().next().unwrap().id;
    s.cycle.squad_fighters(q).map(|o| o.id).collect()
}

/// `base` 铺成 `n`×`n`：格子照抄，每一块的组照抄并挪到那一块里；入口只留左上那块的。
fn tiled(base: &SkirmishDef, n: usize) -> SkirmishDef {
    let (w, h) = (base.rows[0].len(), base.rows.len());
    let mut rows = Vec::new();
    for by in 0..n {
        for r in &base.rows {
            let mut line = String::new();
            for bx in 0..n {
                let part = if bx == 0 && by == 0 {
                    r.clone()
                } else {
                    r.replace('E', ".")
                };
                line.push_str(&part);
            }
            rows.push(line);
        }
    }
    let _ = h;
    let mut groups: Vec<GroupDef> = Vec::new();
    for by in 0..n {
        for bx in 0..n {
            let (dx, dy) = ((bx * w) as i32, (by * base.rows.len()) as i32);
            for g in &base.groups {
                let mut g = g.clone();
                g.at = [g.at[0] + dx, g.at[1] + dy];
                g.route = g.route.iter().map(|p| [p[0] + dx, p[1] + dy]).collect();
                groups.push(g);
            }
        }
    }
    SkirmishDef {
        id: format!("{}x{n}", base.id),
        name: base.name.clone(),
        respawn_secs: 0,
        build: false,
        places: Vec::new(),
        floor: None,
        edges: Vec::new(),
        objects: Vec::new(),
        mounts: Vec::new(),
        border: 0,
        overlays: Vec::new(),
        scatter: None,
        lights: Vec::new(),
        edge_ix: Vec::new(),
        obj_ix: Vec::new(),
        solid_ix: Vec::new(),
        rows,
        groups,
    }
}

fn main() {
    let s = game();
    let tile = s
        .cycle
        .tiles()
        .find(|(i, t)| !s.cycle.is_owned(*i) && !t.waves.is_empty())
        .map(|(i, _)| i)
        .unwrap();
    let base = content().skirmish("field").expect("field map").clone();
    println!("图\t格数\t组数\t待机一回合(微秒)\t走路预演(微秒)\t逐格走一趟(毫秒, 步数)");
    for n in [1usize, 2, 3] {
        let m = tiled(&base, n);
        let g = m.grid();
        let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
        skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
        // 待机：取 20 回合的平均（敌人越走越散，图上的情况会变）。
        let mut w = sk.clone();
        let t = Instant::now();
        let mut rounds = 0;
        for _ in 0..20 {
            if w.end.is_some() {
                break;
            }
            let _ = skirmish::wait_on(&s, &m, &mut w);
            rounds += 1;
        }
        let wait_us = t.elapsed().as_micros() as f64 / rounds.max(1) as f64;
        // 预演：到对角的格子。
        let goal = (0..g.tiles() as Cell)
            .rev()
            .find(|&c| skirmish::path_to(&m, &sk, c).is_ok())
            .unwrap();
        let t = Instant::now();
        for _ in 0..10 {
            let _ = skirmish::plan(&s, &m, &sk, goal);
        }
        let plan_us = t.elapsed().as_micros() as f64 / 10.0;
        // 逐格走：一路走到对角，遇敌就停下打，打完接着走，直到走到或结束。
        let mut w = sk.clone();
        let t = Instant::now();
        for _ in 0..50 {
            if w.end.is_some() || w.at == Some(goal) {
                break;
            }
            if skirmish::walk_to_on(&s, &m, &mut w, goal).is_err() {
                break;
            }
        }
        let walk_ms = t.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{}\t{}\t{}\t{:.0}\t{:.0}\t{:.1}（{} 步，{} 仗）",
            m.id,
            g.tiles(),
            m.groups.len(),
            wait_us,
            plan_us,
            walk_ms,
            w.steps,
            w.fights.len()
        );
    }
}
