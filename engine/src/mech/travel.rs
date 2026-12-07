//! 小队在世界地图上走（#447，方向丙）：点一格，按最短路一格一格走过去，每格花
//! `balance.json` 的 `world_step_secs`（墙钟，跟着地图暂停）。天险走不进，迷雾里可以走；每走进一格
//! 亮开它周围 `walk_reveal` 格。站在写了小地图的格上才能进去（`missions::sweep`）。
//!
//! 走在路上的小队不出击；不在总部格的小队也不出击（出击从总部出发）。

use crate::data::{balance, board};
use crate::kernel::geom::Cell;
use crate::mech::intent::Command;
use crate::mech::state::{EventKind, GameState, Terrain, Walk};
use crate::mech::wiring::ActResult;
use crate::rules::space::{self, floor::Floor, floor::Steps};
use crate::{t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）。
pub fn command(state: &mut GameState, cmd: &Command) -> Option<ActResult> {
    Some(match cmd {
        Command::Travel { squad, tile } => go(state, *squad, *tile),
        _ => return None,
    })
}

/// 小队 `squad` 现在站的格：没走过就是总部格。
pub fn here(state: &GameState, squad: u32) -> Cell {
    state
        .cycle
        .squad(squad)
        .and_then(|s| s.walk.as_ref())
        .map_or_else(|| home(state), |w| w.here())
}

/// 总部格：地图上画着总部的那一格（固定地图不一定在棋盘的总部位置上），没有就是棋盘的。
pub fn home(state: &GameState) -> Cell {
    (0..state.cycle.tile_count() as Cell)
        .find(|&i| state.cycle.tile(i).terrain == Terrain::Hq)
        .unwrap_or_else(|| state.cycle.board.hq())
}

/// 小队还在路上（下一格还没走进）。
pub fn walking(state: &GameState, squad: u32) -> bool {
    state
        .cycle
        .squad(squad)
        .and_then(|s| s.walk.as_ref())
        .is_some_and(|w| w.next.is_some())
}

/// 小队站在总部格、没在走（能出击）。
pub fn at_home(state: &GameState, squad: u32) -> bool {
    !walking(state, squad) && here(state, squad) == home(state)
}

/// 世界地图上一格走不走得进：天险走不进，格子外面也走不进。
fn open(state: &GameState, i: Cell) -> bool {
    state
        .cycle
        .tile_opt(i)
        .is_some_and(|t| t.terrain != Terrain::Barrier)
}

/// 从 `from` 走到 `to` 的最短路（两头都算，第一格是 `from`）；走不到是 `None`。
pub fn path(state: &GameState, from: Cell, to: Cell) -> Option<Vec<Cell>> {
    if !open(state, to) {
        return None;
    }
    let floor = Floor::new(state.cycle.board.grid(), Steps::Four, |c| {
        open(state, c).then_some(1u32)
    });
    space::shortest(&floor, &[from as usize], to as usize)
        .map(|p| p.into_iter().map(|c| c as Cell).collect())
}

/// 小队现在能不能出门走：有人、站得起来、没在出击、没在小地图里。
fn ready(state: &GameState, squad: u32) -> ActResult {
    let Some(s) = state.cycle.squad(squad) else {
        return Err(t!("err.sweep_squad"));
    };
    if s.trip.is_some() || !s.route.is_empty() || s.once.is_some() {
        return Err(t!("err.sweep_squad_busy"));
    }
    if state
        .cycle
        .errand
        .as_ref()
        .is_some_and(|e| e.squad == Some(squad))
    {
        return Err(t!("err.sweep_squad_inside"));
    }
    if !state.cycle.squad_fighters(squad).any(|o| !o.fighter().down) {
        return Err(t!("err.errand_nobody"));
    }
    Ok(())
}

/// 走到 `tile`（`Command::Travel`）：从现在站的格（走到一半就从走进的那一格）重新找路。
pub fn go(state: &mut GameState, squad: u32, tile: Cell) -> ActResult {
    ready(state, squad)?;
    let from = here(state, squad);
    if from == tile {
        return Err(t!("err.travel_here"));
    }
    let Some(path) = path(state, from, tile) else {
        return Err(t!("err.travel_no_way"));
    };
    let next = Some(state.time + balance().world_step_secs.max(1));
    let s = state.cycle.squad_mut(squad).expect("checked");
    s.walk = Some(Walk { path, at: 0, next });
    Ok(())
}

/// 最早一个严格晚于 `t` 的走进下一格的时刻。
fn next_step(state: &GameState, t: i64) -> Option<i64> {
    state
        .cycle
        .squads()
        .filter_map(|s| s.walk.as_ref()?.next)
        .filter(|&n| n > t)
        .min()
}

/// 这一刻到点的小队各走进下一格；走到头的记一条事。
fn step(state: &mut GameState, t: i64) {
    let ids: Vec<u32> = state
        .cycle
        .squads()
        .filter(|s| s.walk.as_ref().is_some_and(|w| w.next == Some(t)))
        .map(|s| s.id)
        .collect();
    let b = balance();
    for id in ids {
        let s = state.cycle.squad_mut(id).expect("listed");
        let w = s.walk.as_mut().expect("listed");
        w.at += 1;
        let tile = w.here();
        let end = w.at + 1 >= w.path.len();
        w.next = (!end).then_some(t + b.world_step_secs.max(1));
        let who = s.mention();
        crate::mech::world::reveal(&mut state.cycle, tile, b.walk_reveal);
        if end {
            state.event(
                EventKind::Trip,
                txt!(
                    "event.travel.arrived",
                    squad = who,
                    tile = board::mention(tile)
                ),
                Some(tile),
                None,
                None,
            );
        }
    }
}

/// 时钟：在世界地图上走的小队到点走进下一格（`registry::BEATS`）。
pub const WALK: crate::mech::wiring::Beat = crate::mech::wiring::Beat {
    name: "walk",
    next: |s, _, t| next_step(s, t),
    due: |s, _, t| {
        s.cycle
            .squads()
            .any(|q| q.walk.as_ref().is_some_and(|w| w.next == Some(t)))
    },
    pause: Some(|state, gap| {
        let ids: Vec<u32> = state.cycle.squads().map(|s| s.id).collect();
        for id in ids {
            if let Some(n) = state
                .cycle
                .squad_mut(id)
                .and_then(|s| s.walk.as_mut())
                .and_then(|w| w.next.as_mut())
            {
                *n += gap;
            }
        }
    }),
    step: |s, _, t| step(s, t),
};
