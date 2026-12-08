//! 登记表（`mech::registry`，docs/design-v2-decouple.md“系统怎么登记自己”）。

use idle_engine::client::api::Engine;
use idle_engine::client::textui;
use idle_engine::data::{board, hooks};
use idle_engine::kernel::clock::Timeline;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::registry::{BEATS, COMMANDS, RULES};
use idle_engine::mech::state::GameState;
use idle_engine::mech::{commands, intent::Command};

const T0: i64 = 1_000_000_000 - 1_000_000_000 % 3600;

/// 每条命令恰好一个系统处理：在局面副本上逐个问 `COMMANDS` 里的函数，恰好一个返回 `Some`。
/// 返回 `None` 的不许碰局面。`textui::samples` 由文字版的测试要求覆盖全部命令。
#[test]
fn every_command_has_exactly_one_handler() {
    let mut e = Engine::new(7, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let before = serde_json::to_string(&e.state).unwrap();
    for cmd in textui::samples() {
        let mut takers = 0;
        for (i, h) in COMMANDS.iter().enumerate() {
            let mut copy = e.state.clone();
            match h(&mut copy, &cmd) {
                Some(_) => takers += 1,
                None => assert_eq!(
                    serde_json::to_string(&copy).unwrap(),
                    before,
                    "COMMANDS[{i}] 不处理 {cmd:?}，却改了局面"
                ),
            }
        }
        assert_eq!(takers, 1, "{cmd:?} 有 {takers} 个系统处理，应该恰好一个");
    }
}

/// 同一瞬间的先后：改了 `BEATS` 的顺序要同时改这份单子，diff 里看得见。
#[test]
fn beats_keep_their_order() {
    let names: Vec<&str> = BEATS.iter().map(|b| b.name).collect();
    assert_eq!(
        names,
        [
            "ledger",
            "stand_up",
            "return",
            "surge",
            "settle",
            "self_sufficient",
            "rest",
            "standing_rules",
            "publish",
            "specials",
            "depart",
            "walk",
            "every",
            "unlocks",
            "script",
            "rate",
        ]
    );
}

/// 规章的先后：改了 `RULES` 的顺序要同时改这份单子。
#[test]
fn rules_keep_their_order() {
    let ids: Vec<&str> = RULES.iter().map(|r| r.id).collect();
    assert_eq!(
        ids,
        [
            hooks::RULE_AUTO_MEDICATE,
            hooks::RULE_AUTO_RESEARCH,
            hooks::RULE_AUTO_CLAIM,
            hooks::RULE_AUTO_RECRUIT,
            hooks::RULE_AUTO_COUNTER,
        ]
    );
}

/// Unowned tiles with enemies next to the territory, nearest the HQ first.
fn fronts(s: &GameState) -> Vec<Cell> {
    let cy = &s.cycle;
    let mut v: Vec<Cell> = cy
        .tiles()
        .filter(|(i, t)| {
            !cy.is_owned(*i)
                && t.revealed()
                && t.passable()
                && !t.waves.is_empty()
                && board::neighbors(*i).any(|n| cy.is_owned(n))
        })
        .map(|(i, _)| i)
        .collect();
    v.sort_by_key(|i| (board::ring(*i), *i));
    v
}

/// 一刻一刻地走时钟：结算总有下一次（`next_event` 的 `min` 不落空，展开时会 panic）；一瞬之内
/// 小队不增不减、顺序不变（“回城”和“出发”各自取一次名单，和原来取一次一样）。
fn walk(mut s: GameState, hours: i64) {
    let end = s.time + hours * 3600;
    let mut instants = 0;
    while s.time < end {
        let f = s.frame();
        let t = s.next_event(&f).min(end);
        assert!(t > s.time);
        s.set_now(t);
        let before: Vec<u32> = s.cycle.squads().map(|q| q.id).collect();
        if s.due(&f, t) {
            s.instant(&f, t);
            instants += 1;
        }
        let after: Vec<u32> = s.cycle.squads().map(|q| q.id).collect();
        assert_eq!(before, after, "第 {t} 秒这一刻里小队变了");
        // 有人出门才有回城、来潮以外的事。
        if s.cycle.squads().all(|q| q.trip.is_none()) {
            if let Some(tile) = fronts(&s).first().copied() {
                let sq = s.cycle.squad_at(0).id;
                let _ = commands::apply(
                    &mut s,
                    &Command::Sortie {
                        squad: sq,
                        anchors: vec![tile],
                        repeat: true,
                    },
                );
            }
        }
    }
    assert!(instants > 10, "只走了 {instants} 刻");
}

#[test]
fn the_clock_walks_a_random_map_and_home() {
    let mut e = Engine::new(3, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    walk(e.state, 24);
    let e = Engine::new_map(3, T0, "test", "world").unwrap();
    walk(e.state, 2);
}

/// 规章的订阅（#273 第 2.5 节，#275 第 3 步）：没醒的规章跑了也什么都不做。所以只跑醒了的，和
/// 原来每一刻都跑结果一样。规章全开着走一天，每一刻之后逐条查。
#[test]
fn a_rule_that_is_not_awake_does_nothing() {
    use idle_engine::mech::registry::awake;
    let mut e = Engine::new(3, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    for r in RULES {
        e.command(&Command::SetRule {
            rule: r.id.to_string(),
            on: true,
        })
        .unwrap();
    }
    e.command(&Command::SetMedLine {
        on: true,
        below_pct: 70,
        reserve: 5,
    })
    .unwrap();
    let mut s = e.state;
    let end = s.time + 24 * 3600;
    let (mut asleep, mut woke) = (0, 0);
    while s.time < end {
        let f = s.frame();
        let t = s.next_event(&f).min(end);
        s.set_now(t);
        if s.due(&f, t) {
            s.instant(&f, t);
        }
        for r in RULES {
            if awake(&s, r) {
                woke += 1;
                continue;
            }
            asleep += 1;
            let mut c = s.clone();
            (r.run)(&mut c);
            assert_eq!(
                serde_json::to_string(&c).unwrap(),
                serde_json::to_string(&s).unwrap(),
                "第 {t} 秒没醒的规章 {} 改了局面",
                r.id
            );
        }
        if s.cycle.squads().all(|q| q.trip.is_none()) {
            if let Some(tile) = fronts(&s).first().copied() {
                let sq = s.cycle.squad_at(0).id;
                let _ = commands::apply(
                    &mut s,
                    &Command::Sortie {
                        squad: sq,
                        anchors: vec![tile],
                        repeat: true,
                    },
                );
            }
        }
    }
    assert!(asleep > 100 && woke > 10, "{asleep} {woke}");
}
