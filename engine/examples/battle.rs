//! Print one battle log: `cargo run --example battle`.
use idle_engine::data::content;
use idle_engine::mech::attrs::{skills_of, Probe};
use idle_engine::mech::battle::*;
use idle_engine::mech::report::*;

fn ally(class: &str, key: &str) -> UnitSpec {
    let cl = &content().classes[class];
    UnitSpec {
        key: key.into(),
        def_id: class.into(),
        name: cl.name.clone(),
        icon: cl.icon.clone(),
        row: cl.row,
        max_hp: cl.base.hp,
        atk: cl.base.atk,
        def: cl.base.def,
        spd: cl.base.spd,
        ap: cl.base.ap,
        pp: cl.base.pp,
        stats: idle_engine::data::Stat::flat(55),
        skills: skills_of(&Probe::plain(class)),
        orders: idle_engine::data::sentence::orders_of(&cl.gambits),
        effects: vec![],
        start_tags: vec![],
        deploy: Default::default(),
        entity: None,
        damage: 0,
    }
}

fn main() {
    let input = BattleInput {
        kind: BattleKind::Route,
        allies: vec![
            ally("vanguard", "op:1"),
            ally("marksman", "op:2"),
            ally("technician", "op:3"),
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
        mend: vec![],
        defense: true,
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
