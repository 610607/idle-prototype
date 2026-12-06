//! 暂停、任务（一张小地图）的出发和结束、家的信箱（#257、#260，家与远征骨架第 2 步）。
//!
//! 时间模型（#273 已定，时间模型原型）：一张大地图在运行时图内时间跟着墙钟走；暂停时不动；
//! 逐步时（玩家在这张图的一张小地图里）只随小地图的步数走，每步 `small_map_step_secs`。
//! 不动的那段墙钟按“跳过”算（`sim::advance` 里，和离线封顶同一个办法：周期规则的相位和
//! 等着的倒计时都留着）。
//!
//! 任务：出发时人和随身装备从家里放到一边（`Cycle::set_aside`），不在花名册、仓库里，家里的
//! 规则看不见他们（人只有一份）；这张图进入逐步。小地图本身怎么走、怎么打由小地图战斗（#288）
//! 做，它每走一步调 [`step`]。结束时（打完、撤出或失败）放到一边的人和东西原样成为信箱里的
//! 一件，带回的资源记在这一件上；玩家点收（`Command::ClaimParcel`）才回花名册、进仓库、入账本。
//! 信箱是家的，以后远征回家也落在这里。
//!
//! 暂停中下的命令照常执行：图内时间停着，“暂停中下的命令恢复后执行”在图内时刻上就是同一刻。

use crate::data::{balance, Resources};
use crate::kernel::entity::EntityId;
use crate::mech::intent::Command;
use crate::mech::state::{Errand, GameState, MapMode, Parcel};
use crate::mech::wiring::ActResult;
use crate::t;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）。
pub fn command(state: &mut GameState, cmd: &Command) -> Option<ActResult> {
    Some(match cmd {
        Command::Pause => pause(state),
        Command::Resume => resume(state),
        Command::ClaimParcel { parcel } => claim(state, *parcel),
        _ => return None,
    })
}

/// 暂停这张图。逐步中（在小地图里）不能暂停，本来就只随步数走。
pub fn pause(state: &mut GameState) -> ActResult {
    match state.cycle.mode {
        MapMode::Running => {
            state.cycle.mode = MapMode::Paused;
            Ok(())
        }
        MapMode::Paused => Err(t!("err.map_paused")),
        MapMode::Stepping => Err(t!("err.map_stepping")),
    }
}

pub fn resume(state: &mut GameState) -> ActResult {
    match state.cycle.mode {
        MapMode::Paused => {
            state.cycle.mode = MapMode::Running;
            Ok(())
        }
        MapMode::Running => Err(t!("err.map_running")),
        MapMode::Stepping => Err(t!("err.map_stepping")),
    }
}

/// 出发去一张小地图：`people`（花名册上的编号，要在家闲着）和 `items`（仓库里的装备）放到一边，
/// 这张图进入逐步。一次只能有一个任务。
pub fn depart(state: &mut GameState, people: &[u32], items: &[EntityId]) -> ActResult {
    if state.cycle.errand.is_some() {
        return Err(t!("err.errand_busy"));
    }
    if people.is_empty() {
        return Err(t!("err.errand_nobody"));
    }
    let idle: Vec<u32> = state.cycle.idle_operatives().map(|o| o.id.0).collect();
    if people.iter().any(|p| !idle.contains(p)) {
        return Err(t!("err.errand_not_idle"));
    }
    let stash = state.cycle.stash_ids();
    if items.iter().any(|i| !stash.contains(i)) {
        return Err(t!("err.errand_no_item"));
    }
    crate::mech::ledger::sync(state);
    let left_at = state.time - state.cycle.paused_secs;
    let (holds, party) = state.cycle.set_aside(people, items);
    state.cycle.errand = Some(Errand {
        holds,
        party,
        left_at,
        steps: 0,
        was: state.cycle.mode,
        mission: None,
        skirmish: None,
        squad: None,
        seed: 0,
    });
    state.cycle.mode = MapMode::Stepping;
    Ok(())
}

/// 一支小队从家进一格的小地图（`Command::Sweep`）：人留在小队里（不放到一边），这张图进入逐步。
/// 小队要在家待命（没出门、没有循环路线），至少一个人站得起来。
pub fn enter_squad(state: &mut GameState, squad: u32) -> ActResult {
    if state.cycle.errand.is_some() {
        return Err(t!("err.errand_busy"));
    }
    let Some(s) = state.cycle.squad(squad) else {
        return Err(t!("err.sweep_squad"));
    };
    if s.trip.is_some() || !s.route.is_empty() || s.once.is_some() {
        return Err(t!("err.sweep_squad_busy"));
    }
    let party: Vec<EntityId> = state.cycle.squad_fighters(squad).map(|o| o.id).collect();
    let standing = state.cycle.squad_fighters(squad).any(|o| !o.fighter().down);
    if party.is_empty() || !standing {
        return Err(t!("err.errand_nobody"));
    }
    crate::mech::ledger::sync(state);
    let left_at = state.time - state.cycle.paused_secs;
    let (holds, _) = state.cycle.set_aside(&[], &[]);
    state.cycle.errand = Some(Errand {
        holds,
        party,
        left_at,
        steps: 0,
        was: state.cycle.mode,
        mission: None,
        skirmish: None,
        squad: Some(squad),
        seed: 0,
    });
    state.cycle.mode = MapMode::Stepping;
    Ok(())
}

/// 小队从家进的那一趟结束（[`enter_squad`]）：伤记回小队里的人（倒下的现在开始起身计时），这张图
/// 回到出发前的状态。没有信箱这一步。
pub fn end_in_place(
    state: &mut GameState,
    hp: &std::collections::BTreeMap<u32, crate::mech::state::Hurt>,
) -> ActResult {
    let Some(errand) = state.cycle.errand.take() else {
        return Err(t!("err.errand_none"));
    };
    state.cycle.mode = errand.was;
    if let Some(squad) = errand.squad {
        let now = state.time;
        crate::mech::medic::commit_hp(state, squad, hp, now);
    }
    Ok(())
}

/// 小地图走了一步：这张图推进一步的时间（墙钟不动）。
pub fn step(state: &mut GameState) -> ActResult {
    let Some(errand) = state.cycle.errand.as_mut() else {
        return Err(t!("err.errand_none"));
    };
    errand.steps += 1;
    crate::mech::sim::step_map(state, balance().small_map_step_secs);
    Ok(())
}

/// 任务结束（打完、撤出或失败都走这里）：放到一边的人和东西连同带回的 `loot` 成为信箱里的
/// 一件，这张图回到出发前的状态（运行或暂停）。返回这一件的编号。
pub fn finish(state: &mut GameState, loot: Resources) -> Result<u32, String> {
    let Some(errand) = state.cycle.errand.take() else {
        return Err(t!("err.errand_none"));
    };
    state.cycle.mode = errand.was;
    let id = state.alloc_id();
    state.mailbox.push(Parcel {
        id,
        at: state.time,
        holds: errand.holds,
        people: errand.party,
        resources: loot,
    });
    Ok(id)
}

/// 点收信箱里的一件：人按出发时的顺序回花名册，东西进仓库，资源进账本（按仓库上限截）。
pub fn claim(state: &mut GameState, parcel: u32) -> ActResult {
    let Some(k) = state.mailbox.iter().position(|p| p.id == parcel) else {
        return Err(t!("err.parcel_none"));
    };
    let p = state.mailbox.remove(k);
    state.cycle.bring_home(p.holds, &p.people);
    // 在外面倒下的人回到家才开始起身计时（家里的医疗）。
    for id in &p.people {
        crate::mech::medic::back_home_down(state, id.0);
    }
    state.gain(&p.resources);
    crate::mech::bus::emit(
        state,
        crate::data::event::Event::new(crate::data::event::EventKind::ParcelClaimed),
    );
    Ok(())
}
