//! 小地图的走查轨迹（底座线第 3 项）：内容里的每张小地图、每个入口，按固定的一串动作走 60 回合
//! （等、射、走、说话轮着来），每回合把网页看到的小地图画面（`skirmish_view`）和这一回合的战报
//! 打成一行 JSON。重构小地图的存法前后各跑一次，输出逐字节相同就算表现没变。
//!
//! `cargo run --profile fast --example skirmish_trace > /tmp/before.txt`

use idle_engine::client::view::skirmish_view;
use idle_engine::data::content;
use idle_engine::kernel::entity::EntityId;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::sim;
use idle_engine::mech::skirmish::{self, Site, Skirmish};
use idle_engine::mech::state::GameState;

fn game() -> GameState {
    let mut s = sim::new_game(7, 1_760_000_000, "trace");
    sim::choose_map(&mut s, 0).unwrap();
    s
}

fn party(s: &GameState) -> Vec<EntityId> {
    let q = s.cycle.squads().next().unwrap().id;
    s.cycle.squad_fighters(q).map(|o| o.id).collect()
}

fn main() {
    let s = game();
    let tile = s
        .cycle
        .tiles()
        .find(|(i, t)| !s.cycle.is_owned(*i) && !t.waves.is_empty())
        .map(|(i, _)| i)
        .unwrap();
    let mut maps: Vec<_> = content().skirmishes.iter().collect();
    maps.sort_by(|a, b| a.id.cmp(&b.id));
    for m in maps {
        let g = m.grid();
        for door in 0..m.entrances().len() {
            let mut sk = Skirmish::new(&s, m, Site::Tile(tile), &party(&s));
            if skirmish::enter_on(&s, m, &mut sk, door).is_err() {
                continue;
            }
            for i in 0..60u32 {
                if sk.end.is_some() {
                    break;
                }
                let mut reports = Vec::new();
                let did = match i % 5 {
                    0 => skirmish::wait_reporting(&s, &mut sk)
                        .map(|r| reports = r)
                        .is_ok(),
                    1 => {
                        let k = (0..m.groups.len()).find(|&k| skirmish::can_shoot(&s, m, &sk, k));
                        match k {
                            Some(k) => skirmish::shoot_on(&s, m, &mut sk, k)
                                .map(|r| reports = r)
                                .is_ok(),
                            None => false,
                        }
                    }
                    2 => {
                        let k = (0..m.groups.len()).find(|&k| skirmish::beside(m, &sk, k));
                        match k {
                            Some(k) => skirmish::talk(m, &mut sk, k).is_ok(),
                            None => false,
                        }
                    }
                    _ => {
                        let open: Vec<Cell> = (0..g.tiles() as Cell)
                            .filter(|&c| skirmish::path_to(m, &sk, c).is_ok())
                            .collect();
                        if open.is_empty() {
                            false
                        } else {
                            let goal = open[(i as usize * 37 + door * 11) % open.len()];
                            skirmish::go_reporting(&s, &mut sk, goal)
                                .map(|r| reports = r)
                                .is_ok()
                        }
                    }
                };
                let view = skirmish_view(&s, &sk).map(|v| serde_json::to_string(&v).unwrap());
                let reps: Vec<String> = reports
                    .iter()
                    .map(|r| serde_json::to_string(r).unwrap())
                    .collect();
                println!(
                    "{}\t{door}\t{i}\t{did}\t{}\t{}",
                    m.id,
                    view.unwrap_or_default(),
                    reps.join("|")
                );
            }
        }
    }
}
