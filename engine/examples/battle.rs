//! Print one battle log: `cargo run --example battle`.
use idle_engine::data::content;
use idle_engine::mech::battle::report::*;
use idle_engine::mech::battle::*;
use idle_engine::mech::unit::{class_unit, enemy_spec};

fn main() {
    let input = BattleInput {
        kind: BattleKind::Route,
        allies: vec![
            class_unit("vanguard", "op:1"),
            class_unit("marksman", "op:2"),
            class_unit("technician", "op:3"),
        ],
        waves: vec![vec![
            enemy_spec("rust_drone", 3, 10_000),
            enemy_spec("signal_ghost", 3, 10_000),
        ]],
        ally_tags: vec![],
        enemy_tags: vec![],
        // The grounding grid underfoot: its own sentence says which tag it drains and how much
        // it gives.
        scene: content()
            .facility("grounding_grid")
            .unwrap()
            .defence
            .iter()
            .filter(|s| !s.opens())
            .map(|s| (Source::site("grounding_grid"), s.clone()))
            .collect(),
        setting: idle_engine::mech::battle::report::Setting::defence(vec![]),
        record: true,
    };
    let r = simulate(&input);
    for e in &r.log {
        let pad = "  ".repeat(e.depth as usize);
        println!("{:>3} {}{}", e.id, pad, e.text);
        if let Some(f) = &e.formula {
            println!("    {}  = {}", pad, f);
        }
    }
    println!(
        "{:?} waves {}/{} rounds {} warden+{}",
        r.outcome, r.waves_cleared, r.total_waves, r.rounds, r.warden_gain
    );
}
