//! 任务板（#259，家与远征骨架第 4 步）：从板上挑一个任务、带几个人几件东西出门，打完人和带回的
//! 东西进家的信箱（`mech::errand`）。任务的定义在 `missions.json`（`data::missions`）。
//!
//! 一次只一个任务（问题 3 已定）；难度由定义写死（问题 8）；任务里家已研究的全部生效、规章不跑
//! （问题 4：出门的人在 `query::role::ASIDE` 里，家里的规章看不见他们）。
//!
//! 小地图战斗（#288）做好以前，一个任务按“一进去就和所有组同时接触”打一仗（[`fight`]）：先把
//! 定义写的步数走完（家过 步数 × `small_map_step_secs`），再在家外面打一场（`field::Occasion::Away`），
//! 敌人是定义写的几波。#288 接进来以后由它逐步走、在接触时打，最后同样调 `errand::finish`。

use crate::data::event::{Event, EventKind as Happened};
use crate::data::missions::MissionDef;
use crate::data::{content, Resources};
use crate::kernel::entity::EntityId;
use crate::mech::battle;
use crate::mech::errand;
use crate::mech::field::{self, Lineup, Occasion};
use crate::mech::intent::Command;
use crate::mech::state::{EventKind, GameState};
use crate::mech::wiring::ActResult;
use crate::mech::{operative, unit};
use crate::{l10n, t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）。
pub fn command(state: &mut GameState, cmd: &Command) -> Option<ActResult> {
    Some(match cmd {
        Command::StartMission {
            mission,
            people,
            items,
        } => start(state, mission, people, items),
        Command::MissionFight => fight(state).map(|_| ()),
        _ => return None,
    })
}

/// 任务板上现在有的任务，按 `missions.json` 的先后：没做成过、`after` 已做成、`when` 成立。
/// 任务板是家的（任务从家出发、回家的信箱），别的图上没有。
pub fn board(state: &GameState) -> Vec<&'static MissionDef> {
    if !state.cycle.is_home() {
        return vec![];
    }
    let done = &state.cycle.missions_done;
    content()
        .missions
        .iter()
        .filter(|m| !done.contains(&m.id))
        .filter(|m| m.after.as_ref().is_none_or(|a| done.contains(a)))
        .filter(|m| crate::mech::measure::holds(state, &m.when))
        .collect()
}

/// 正在做的任务（家在逐步、出门的是任务板上的一个）。
pub fn current(state: &GameState) -> Option<&'static MissionDef> {
    let id = state.cycle.errand.as_ref()?.mission.as_deref()?;
    content().mission(id)
}

/// 出发做任务 `id`：`people`（花名册上闲着的人，至多 `party_max` 个）和 `items`（仓库里的装备，
/// 至多 `items_max` 件）离开家。小地图的种子是定义写死的，没写就从局面的随机数取一个。
pub fn start(state: &mut GameState, id: &str, people: &[u32], items: &[u32]) -> ActResult {
    let Some(m) = board(state).into_iter().find(|m| m.id == id) else {
        return Err(t!("err.mission_none"));
    };
    if people.len() > m.party_max {
        return Err(t!("err.mission_party", n = m.party_max));
    }
    if items.len() > m.items_max {
        return Err(t!("err.mission_items", n = m.items_max));
    }
    let items: Vec<EntityId> = items.iter().map(|i| EntityId(*i)).collect();
    errand::depart(state, people, &items)?;
    let seed = match m.seed {
        Some(s) => s,
        None => state.rng.next_u64() >> 11,
    };
    let e = state.cycle.errand.as_mut().expect("just departed");
    e.mission = Some(m.id.clone());
    e.seed = seed;
    crate::mech::bus::emit(state, Event::new(Happened::Departed));
    state.event(
        EventKind::Info,
        txt!("event.mission.left", mission = l10n::name("mission", &m.id)),
        None,
        None,
        None,
    );
    Ok(())
}

/// 打这个任务（小地图战斗做好以前的整趟）：走完定义的步数，打一仗，结束。赢了带回定义的资源和
/// 救出的人，任务做成；输了只有人回来。人带着这一仗留下的伤，倒下的回家点收后才开始起身计时。
/// 返回打赢没有。
pub fn fight(state: &mut GameState) -> Result<bool, String> {
    let Some(m) = current(state) else {
        return Err(t!("err.mission_not_on"));
    };
    let (holds, party, walked) = {
        let e = state.cycle.errand.as_ref().unwrap();
        (e.holds, e.party.clone(), e.steps)
    };
    for _ in walked..m.steps {
        errand::step(state)?;
    }
    let cy = &state.cycle;
    let (ops, _) = cy.aside(holds, &party);
    let ours: Vec<_> = ops
        .iter()
        .filter_map(|o| unit::entering(&unit::spec(cy, o), &o.fighter().hurt()))
        .collect();
    let won = if ours.is_empty() {
        false
    } else {
        let theirs: Vec<Lineup> = m
            .waves
            .iter()
            .map(|w| {
                let stands: Vec<_> = w
                    .iter()
                    .map(|id| unit::enemy_spec(id, m.level, m.danger_bp))
                    .collect();
                Lineup::of(&stands)
            })
            .collect();
        let input = field::stage(state, &Occasion::Away, Lineup::of(&ours), theirs, false);
        let report = battle::simulate(&input);
        for u in &report.units {
            let Some(id) = u.entity.filter(|e| party.contains(e)) else {
                continue;
            };
            let down = !u.alive || u.hp <= 0;
            let damage = if down {
                u.max_hp
            } else {
                (u.max_hp - u.hp).max(0)
            };
            state.cycle.hurt_aside(holds, id, damage, down);
        }
        report.won()
    };
    let mut loot = Resources::default();
    let name = l10n::name("mission", &m.id);
    if won {
        loot = m.reward.clone();
        let steady = state
            .cycle
            .map
            .as_deref()
            .and_then(|x| content().map(x))
            .is_some_and(|x| x.steady_crew);
        for class in &m.rescue {
            let id = state.alloc_id();
            let mut op = operative::starter(&mut state.rng, id, class);
            if steady {
                operative::steady(&mut op);
            }
            let eid = op.id;
            state.cycle.rescue_into(holds, op);
            state.cycle.errand.as_mut().unwrap().party.push(eid);
        }
        state.cycle.missions_done.push(m.id.clone());
        crate::mech::bus::emit(state, Event::new(Happened::MissionDone));
        state.event(
            EventKind::Info,
            txt!("event.mission.won", mission = name),
            None,
            None,
            None,
        );
    } else {
        state.event(
            EventKind::Info,
            txt!("event.mission.lost", mission = name),
            None,
            None,
            None,
        );
    }
    errand::finish(state, loot)?;
    Ok(won)
}
