//! 提示和场景许诺的结果（`data::maps::Promise`）照着走一遍核对：教学关的提示说“往东去打巡逻
//! 机傀，看震荡碰上标记会怎样”，场景说明说“下一仗就能打出第一次反应”，这些话要有测试拴住
//! （issue 5）。打的是战斗沙盘（`mech::sandbox`，和真打同一个入口）：第一支有人的小队、满血，打
//! 许诺里那一格的敌人。只读，不改局面。
//!
//! 核对的人：`tests/scenes.rs`（每个内置场景搭好以后）、评估工具的标准走法重放
//! （`eval tutorial --check`：编排条目出现的那一刻）。游戏规则不读许诺。

use crate::data::maps::Promise;
use crate::data::{board, content};
use crate::mech::sandbox::{self, FightSpec};
use crate::mech::state::GameState;

/// 照许诺打一仗：许诺兑现时 Ok，落空时 Err 写清差在哪（给开发者看的，英文）。
pub fn check(state: &GameState, p: &Promise) -> Result<(), String> {
    for id in &p.reaction {
        if content().reaction(id).is_none() {
            return Err(format!(
                "promise names a reaction that does not exist: {id}"
            ));
        }
    }
    let spec = FightSpec {
        tile: Some(p.fight.clone()),
        full_hp: true,
        ..Default::default()
    };
    let r = sandbox::fight(state, &spec)?;
    let tile = p
        .fight
        .index()
        .map(board::label)
        .unwrap_or_else(|| format!("{:?}", p.fight));
    let ours = r.our_reactions();
    let total: u32 = ours.iter().map(|(_, n)| n).sum();
    let mut short = Vec::new();
    if p.won && !r.won() {
        short.push(format!("not won ({:?}, {} rounds)", r.outcome, r.rounds));
    }
    if total < p.reactions {
        short.push(format!(
            "{total} reactions, promised at least {}",
            p.reactions
        ));
    }
    if (ours.len() as u32) < p.kinds {
        short.push(format!(
            "{} kinds of reaction, promised at least {}",
            ours.len(),
            p.kinds
        ));
    }
    for id in &p.reaction {
        if !ours.iter().any(|(x, _)| x == id) {
            short.push(format!("{id} never went off"));
        }
    }
    if let Some(want) = &p.diagnosis {
        let found = r.trouble();
        if found.as_ref().map(|t| t.kind()) != Some(want.as_str()) {
            short.push(format!("diagnosis {found:?}, promised {want}"));
        }
    }
    if short.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "the fight at {tile} breaks its promise: {} (our reactions: {:?})",
            short.join("; "),
            ours
        ))
    }
}

/// 一组许诺全部核对，落空的每条一句。
pub fn broken(state: &GameState, ps: &[Promise]) -> Vec<String> {
    ps.iter().filter_map(|p| check(state, p).err()).collect()
}
