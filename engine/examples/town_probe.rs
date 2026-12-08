//! 小镇量尺：小队从一个入口进小镇，原地等若干回合，数镇上自己发生了多少事、各是哪一行、
//! 最长的连锁几环、最后一件在第几步、有事发生的回合占几成（让居民自己互动起来的方案第 1 步）。
//!
//! `cargo run --profile fast --example town_probe -- [回合数，默认 200] [入口，默认 0] [--log]`
//! `--watch` 不进门，在外面看（`MissionObserve`）。
//! `--log` 逐条打出每件事（第几步、种类、起因、句子）；`--board` 最后打出文字版看到的局面。

use idle_engine::client::api::Engine;
use idle_engine::data::content;
use idle_engine::mech::intent::Command;
use idle_engine::mech::state::{ChatKind, Walk};
use idle_engine::mech::{missions, scene, skirmish};
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let log = args.iter().any(|a| a == "--log");
    let board = args.iter().any(|a| a == "--board");
    let watch = args.iter().any(|a| a == "--watch");
    // `--provoke=K`：第 10 回合对第 K 组动手（看旁观的人怎么反应）。
    let provoke: Option<u16> = args
        .iter()
        .find_map(|a| a.strip_prefix("--provoke=").and_then(|x| x.parse().ok()));
    let nums: Vec<usize> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let rounds = nums.first().copied().unwrap_or(200);
    let door = nums.get(1).copied().unwrap_or(0);

    let mut e = Engine::from_state(
        scene::build_named("world_start", 1_760_000_000, "probe").expect("scene"),
    );
    let tile = missions::sweepable(&e.state)
        .into_iter()
        .find(|x| e.state.cycle.tile(x.0).skirmish.as_deref() == Some("town"))
        .expect("no town on the world map")
        .0;
    let sq = e.state.cycle.squads().next().expect("no squad").id;
    e.state.cycle.squad_mut(sq).expect("squad").walk = Some(Walk {
        path: vec![tile],
        at: 0,
        next: None,
    });
    e.command(&Command::Sweep {
        squad: sq,
        tile,
        potions: 0,
        kit: vec![],
    })
    .expect("sweep");
    if !watch {
        e.command(&Command::MissionEnter { entrance: door })
            .expect("enter");
    }
    let step = if watch {
        Command::MissionObserve
    } else {
        Command::MissionWait
    };
    let map = content().skirmish("town").expect("town map");

    let mut active = 0usize;
    let mut seen = 0usize;
    let mut done = 0usize;
    for i in 0..rounds {
        if let Some(group) = provoke.filter(|_| i == 10) {
            e.command(&Command::MissionProvoke { group })
                .expect("provoke");
        }
        if e.command(&step).is_err() {
            break;
        }
        done += 1;
        let sk = missions::skirmish(&e.state).expect("still in town");
        if sk.chatter.len() > seen {
            active += 1;
        }
        seen = sk.chatter.len();
    }

    if board {
        println!(
            "{}",
            idle_engine::client::textui::board(&mut e, 0, &Default::default())
        );
    }
    let sk = missions::skirmish(&e.state).expect("still in town");
    let rules = &content().town.mingle;
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    // 每件事在第几环：没有起因的是 1，有起因的是起因那件 + 1。
    let mut depth: Vec<usize> = Vec::with_capacity(sk.chatter.len());
    for (i, c) in sk.chatter.iter().enumerate() {
        let name = match &c.what {
            ChatKind::Mingle { rule, .. } => rules
                .get(*rule as usize)
                .map_or("?".into(), |m| m.id.clone()),
            ChatKind::Doubt { kept: true, .. } => "doubt_kept".into(),
            ChatKind::Doubt { .. } => "doubt_changed".into(),
            ChatKind::Talk { .. } => "talk".into(),
            ChatKind::Trade { .. } => "trade".into(),
            ChatKind::Rumor { .. } => "rumor".into(),
        };
        *count.entry(name.clone()).or_default() += 1;
        let d = c
            .cause
            .and_then(|k| depth.get(k as usize))
            .map_or(1, |d| d + 1);
        depth.push(d);
        if log {
            let cause = c.cause.map_or("-".into(), |k| format!("#{k}"));
            println!(
                "#{i}\t{}\t{name}\t{cause}\t{}",
                c.step,
                skirmish::chat_text(map, &sk.claims, c)
            );
        }
    }
    let total = sk.chatter.len();
    println!("回合 {done}（入口 {door}）");
    println!("事件 {total}，有事的回合 {active}/{done}");
    println!(
        "最后一件在第 {} 步",
        sk.chatter.last().map_or(0, |c| c.step)
    );
    println!("最长连锁 {} 环", depth.iter().max().copied().unwrap_or(0));
    let silent = rules
        .iter()
        .filter(|m| {
            m.a_gets.is_empty()
                && m.b_gets.is_empty()
                && m.a_loses.is_empty()
                && m.b_loses.is_empty()
                && !m.a_leaves
                && m.a_pays == 0
                && m.b_pays == 0
                && m.a_hands == 0
                && m.b_hands == 0
                && !m.b_leaves
        })
        .count();
    println!("没结果的碰面行 {silent}/{}", rules.len());
    println!(
        "发生过的行 {}/{}",
        rules.iter().filter(|m| count.contains_key(&m.id)).count(),
        rules.len()
    );
    for (k, n) in &count {
        println!("  {k}\t{n}");
    }
}
