//! **旧玩法**（#392，2026-12-07）：守的是旧的大地图挂机和旧教学关，最小环（据点 + 小镇 + 地下城）跑通后再删；
//! 新功能别再往这里接。
//!
//! 见习任务 (apprentice tasks): one to three "do it once" tasks per system, unlocked one after
//! another, each with a small reward. No scripted tutorial: the conditions read the state
//! (`data::condition`, `mech::measure`), so a task is done however the player got there.

use crate::data::{content, TaskDef};
use crate::mech::state::*;
use crate::mech::wiring::ActResult;
use crate::{l10n, t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::ClaimTask { task } => claim(state, task),
        _ => return None,
    })
}

/// How many open tasks the checklist shows at once.
pub const SHOWN: usize = 3;

/// Whether a task's condition holds now (`TaskDef::when`, read by `mech::measure`).
pub fn done(state: &GameState, t: &TaskDef) -> bool {
    crate::mech::measure::holds(state, &t.when)
}

/// Open tasks in order: not yet claimed, and whatever they follow has been claimed.
pub fn open(state: &GameState) -> Vec<&'static TaskDef> {
    let claimed = &state.org.tasks_done;
    content()
        .tasks
        .iter()
        .filter(|t| !claimed.contains(&t.id))
        .filter(|t| t.after.as_ref().is_none_or(|a| claimed.contains(a)))
        .take(SHOWN)
        .collect()
}

pub fn claim(state: &mut GameState, id: &str) -> ActResult {
    let t = open(state)
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| t!("err.task_unavailable"))?;
    if !done(state, t) {
        return Err(t!("err.task_not_done"));
    }
    let has_reward = !t.reward.is_zero();
    if has_reward && state.cycle.phase != Phase::Active {
        return Err(t!("err.task_needs_cycle"));
    }
    state.gain(&t.reward);
    state.org.tasks_done.push(t.id.clone());
    state.event(
        EventKind::Info,
        txt!("event.task_done", name = l10n::name("task", &t.id)),
        None,
        None,
        None,
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mech::sim::{choose_map, new_game};

    #[test]
    fn tasks_unlock_in_order_and_pay_once() {
        let mut s = new_game(4, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        choose_map(&mut s, 0).unwrap();
        let first: Vec<_> = open(&s).iter().map(|t| t.id.clone()).collect();
        assert_eq!(
            first,
            vec!["route".to_string()],
            "only the first step at the start"
        );
        assert!(claim(&mut s, "route").is_err(), "not done yet");
        assert!(claim(&mut s, "win").is_err(), "not open yet");
        let hq = crate::data::board::hq();
        let n = crate::data::board::neighbors(hq)
            .find(|n| s.cycle.tile(*n).claimable_kind() && !s.cycle.is_owned(*n))
            .unwrap();
        let sq = s.cycle.squad_at(0).id;
        crate::mech::squads::sortie(&mut s, sq, &[n], true).unwrap();
        let scrap = s.cycle.resources[crate::data::Res::get("scrap")];
        claim(&mut s, "route").unwrap();
        assert_eq!(
            s.cycle.resources[crate::data::Res::get("scrap")],
            scrap + 30
        );
        assert!(claim(&mut s, "route").is_err(), "pays once");
        assert_eq!(open(&s)[0].id, "win");
    }
}
