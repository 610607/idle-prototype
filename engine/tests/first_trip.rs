//! 评估机器人筛路线只看首趟胜负（issue #166）：`preview::first_trip_wins` 和完整出击预演
//! （`Engine::preview_sortie`，多算后面几圈和给玩家看的东西）对同一局面、同一队、同一组锚点
//! 逐条判得一样。候选和评分机器人一样：每个内置场景、每支队，一步和两步的路线；再加一份
//! “队在外、换了阵等回城生效”的局面。拒绝、半路折返、胜利和回城后换阵都要碰到。

use idle_engine::client::api::Engine;
use idle_engine::data::{board, scene};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle::report::Outcome;
use idle_engine::mech::intent::Command;
use idle_engine::mech::preview::first_trip_wins;

#[derive(Default, Debug)]
struct Seen {
    refused: usize,
    stopped: usize,
    won: usize,
    lost: usize,
    pending: usize,
}

fn compare(e: &Engine, at: &str, seen: &mut Seen) {
    let cy = &e.state.cycle;
    let targets: Vec<Cell> = cy
        .tiles()
        .filter(|(_, t)| !t.waves.is_empty())
        .map(|(i, _)| i)
        .filter(|i| !cy.is_owned(*i))
        .collect();
    let squads: Vec<u32> = cy.squads().map(|s| s.id).collect();
    for sq in squads {
        for &t in targets.iter().take(12) {
            let mut routes = vec![vec![t]];
            routes.extend(board::neighbors(t).map(|n| vec![n, t]));
            for anchors in routes {
                let p = e.preview_sortie(sq, &anchors, true);
                let full = p.ok && p.stopped.is_none() && p.outcome == Some(Outcome::Victory);
                let fast = first_trip_wins(&e.state, sq, &anchors, true);
                assert_eq!(
                    fast, full,
                    "{at} 队 {sq} 锚点 {anchors:?}：ok={} stopped={:?} outcome={:?} error={:?}",
                    p.ok, p.stopped, p.outcome, p.error
                );
                match (p.ok, p.stopped, p.outcome) {
                    (false, _, _) => seen.refused += 1,
                    (true, Some(_), _) => seen.stopped += 1,
                    (true, None, Some(Outcome::Victory)) => seen.won += 1,
                    _ => seen.lost += 1,
                }
            }
        }
    }
}

#[test]
fn the_first_trip_verdict_matches_the_full_preview() {
    let mut seen = Seen::default();
    for name in scene::names() {
        let mut e = Engine::scene(name, 1_760_000_000, "test").unwrap();
        compare(&e, name, &mut seen);
        // 队在外时换阵：下一趟按回城后生效的阵容走。
        let away: Vec<(u32, Vec<u32>)> = e
            .state
            .cycle
            .squads()
            .filter(|s| s.trip.is_some())
            .map(|s| (s.id, e.state.cycle.members(s.id).collect()))
            .collect();
        for (sq, members) in away {
            if members.len() > 1 {
                let fewer = members[..members.len() - 1].to_vec();
                if e.command(&Command::SetSquad {
                    squad: sq,
                    members: fewer,
                })
                .is_ok()
                {
                    assert!(e.state.cycle.squad(sq).unwrap().pending.is_some());
                    seen.pending += 1;
                    compare(&e, &format!("{name}（回城后换阵）"), &mut seen);
                }
            }
        }
    }
    // 输了的一趟在半路就折返（stopped），所以“打完输了”可以是零。
    eprintln!("{seen:?}");
    assert!(
        seen.refused > 0 && seen.stopped > 0 && seen.won > 0 && seen.pending > 0,
        "{seen:?}"
    );
}
