//! 战斗沙盘（docs/debug.md）：一支编队（局面里的小队，或手填的几个人）和一组敌人（某一格的
//! 敌人，或手填的几波）直接打一场，出完整战报和逐条因果日志，不动局面。拼战斗的输入走战场
//! 的正规入口（`field::stage`：气候、学说、军械都照算），打走战斗模拟（`battle::simulate`）。

use crate::data::scene::{OpSpec, TileRef};
use crate::data::{board, content};
use crate::mech::battle;
use crate::mech::battle::report::BattleReport;
use crate::mech::field::{self, Lineup, Occasion};
use crate::mech::scene::{active, loadout, recruit, tile_of};
use crate::mech::state::{Cycle, GameState, Operative};
use crate::mech::unit;
use crate::t;
use serde::{Deserialize, Serialize};

/// 战斗沙盘：哪支小队，打哪一格的敌人或者手填的几波敌人。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FightSpec {
    /// 小队编号；不写是第一支有人的小队。
    #[serde(default)]
    pub squad: Option<u32>,
    /// 手填的队员（写了就不用小队）：和场景里的队员一样写。
    #[serde(default)]
    pub crew: Vec<OpSpec>,
    /// 打这一格（路线战斗的敌人和场合）；手填敌人时它只给场合，不写是总部。
    #[serde(default)]
    pub tile: Option<TileRef>,
    /// 手填敌人：一波一行，敌人 id。
    #[serde(default)]
    pub enemies: Vec<Vec<String>>,
    /// 手填敌人的层级（不写是 1）和强度（万分比，不写是 10000）。
    #[serde(default)]
    pub level: Option<i32>,
    #[serde(default)]
    pub strength_bp: Option<i32>,
    /// 我方满血出战（不管现在的伤）。
    #[serde(default)]
    pub full_hp: bool,
}

/// 一名队员进这一仗：和路线的每一仗一样入场（`unit::entering`：倒下的不上，带着已受的伤和
/// 身上的标签）；`full_hp` 时伤和倒下都不算，标签照带。
fn fighter(
    cycle: &Cycle,
    op: &Operative,
    full_hp: bool,
) -> Option<crate::mech::battle::report::UnitSpec> {
    let mut hurt = op.fighter().hurt();
    if full_hp {
        hurt.damage = 0;
        hurt.down = false;
    }
    unit::entering(&unit::fielded(cycle, op), &hurt)
}

/// 战斗沙盘：给定双方直接打一场，出完整战报（逐条日志），不动局面。
pub fn fight(state: &GameState, f: &FightSpec) -> Result<BattleReport, String> {
    active(state)?;
    let cy = &state.cycle;
    let tile = match &f.tile {
        Some(t) => tile_of("scene.tile", t)?,
        None => board::hq(),
    };
    let ours: Vec<crate::mech::battle::report::UnitSpec> = if !f.crew.is_empty() {
        // Hand-written fighters: made on a copy, nothing kept.
        let mut s = state.scratch();
        s.tide_log = Some(vec![]);
        let mut out = Vec::new();
        for spec in &f.crew {
            let id = recruit(&mut s, spec)?;
            loadout(&mut s, id, spec)?;
            out.extend(fighter(&s.cycle, s.op(id).unwrap(), f.full_hp));
        }
        out
    } else {
        let squad = match f.squad {
            Some(id) => cy.squad(id).ok_or_else(|| t!("err.no_squad"))?.id,
            None => {
                cy.manned_squads()
                    .next()
                    .ok_or_else(|| t!("err.no_squad"))?
                    .id
            }
        };
        cy.squad_fighters(squad)
            .filter_map(|op| fighter(cy, op, f.full_hp))
            .collect()
    };
    if ours.is_empty() {
        return Err(t!("err.debug.nobody"));
    }
    let occasion = Occasion::Route { tile };
    let theirs: Vec<Lineup> = if f.enemies.is_empty() {
        field::foes(state, &occasion)
            .map(|x| x.0)
            .filter(|w| !w.is_empty())
            .ok_or_else(|| t!("err.debug.no_foes"))?
    } else {
        let mut waves = Vec::new();
        for w in &f.enemies {
            let mut line = Vec::new();
            for id in w {
                if !content().enemies.contains_key(id) {
                    return Err(t!("err.scene.unknown", field = "scene.enemies", id = id));
                }
                line.push(crate::mech::unit::enemy_spec(
                    id,
                    f.level.unwrap_or(1).max(1),
                    f.strength_bp.unwrap_or(10_000).max(1),
                ));
            }
            waves.push(Lineup::of(&line));
        }
        waves
    };
    let input = field::stage(state, &occasion, Lineup::of(&ours), theirs, true);
    Ok(battle::simulate(&input))
}
