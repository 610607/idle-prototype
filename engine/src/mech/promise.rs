//! **旧玩法**（#392，2026-12-07）：守的是旧的大地图挂机和旧教学关，最小环（据点 + 小镇 + 地下城）跑通后再删；
//! 新功能别再往这里接。
//!
//! 提示和场景许诺的结果（`data::maps::Promise`）照着走一遍核对：教学关的提示说“往东去打巡逻
//! 机傀，看震荡碰上标记会怎样”，场景说明说“下一仗就能打出第一次反应”，这些话要有测试拴住
//! （issue 5）。按数据试走出击路线、换装或试看来潮。只读，不改局面。
//!
//! 核对的人：`tests/scenes.rs`（每个内置场景搭好以后）、评估工具的标准走法重放
//! （`eval tutorial --check`：编排条目出现的那一刻）。游戏规则不读许诺。

use crate::data::maps::Promise;
use crate::data::{board, content};
use crate::kernel::entity::EntityId;
use crate::kernel::geom::Cell;
use crate::mech::battle::report::{BattleReport, LogKind, Side};
use crate::mech::intent::Command;
use crate::mech::sandbox::{self, FightSpec};
use crate::mech::scene::tile_of;
use crate::mech::state::GameState;

/// 照许诺打一仗：许诺兑现时 Ok，落空时 Err 写清差在哪（给开发者看的，英文）。
pub fn check(state: &GameState, p: &Promise) -> Result<(), String> {
    if let Some(on) = &p.reaction_on {
        if !content().enemies.contains_key(on) || p.reaction.is_empty() {
            return Err(format!(
                "promise reaction_on needs a known enemy and a reaction: {on}"
            ));
        }
    }
    for id in &p.reaction {
        if content().reaction(id).is_none() {
            return Err(format!(
                "promise names a reaction that does not exist: {id}"
            ));
        }
    }
    let (tile, r, first) =
        match (&p.fight, &p.surge) {
            (Some(fight), None) => {
                let tile = tile_of("promise.fight", fight)?;
                let (r, first) = sortie(state, p, fight, tile)?;
                (tile, r, first)
            }
            (None, Some(surge))
                if p.via.is_empty()
                    && p.pass.is_none()
                    && p.equip.is_none()
                    && p.stand_in.is_none() =>
            {
                let tile = tile_of("promise.surge", surge)?;
                let (r, _) = crate::mech::field::surge(state, tile, None, false)
                    .ok_or_else(|| format!("no surge at {}", board::label(tile)))?;
                (tile, r, None)
            }
            _ => return Err(
                "promise needs one fight or surge; via, pass, equip and stand_in require a fight"
                    .into(),
            ),
        };
    let tile = board::label(tile);
    let ours = r.our_reactions();
    let total: u32 = ours.iter().map(|(_, n)| n).sum();
    let mut short = Vec::new();
    if let Some(op) = first {
        let actor = r
            .log
            .iter()
            .filter(|e| e.kind == LogKind::Action)
            .filter_map(|e| e.actor_entity)
            .find(|id| {
                r.units
                    .iter()
                    .any(|u| u.entity == Some(*id) && u.side == Side::Ally)
            });
        if actor != Some(op) {
            short.push(format!("operative {} did not act first on our side", op.0));
        }
    }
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
        } else if let Some(on) = &p.reaction_on {
            let name = crate::mech::unit::def_name(on);
            let hit = r.log.iter().any(|e| {
                e.kind == LogKind::Tag
                    && e.source.as_deref() == Some(id.as_str())
                    && e.target.as_deref() == Some(name.as_str())
            });
            if !hit {
                short.push(format!("{id} never went off on {on}"));
            }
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

fn sortie(
    state: &GameState,
    p: &Promise,
    fight: &crate::data::scene::TileRef,
    tile: Cell,
) -> Result<(BattleReport, Option<EntityId>), String> {
    let direct = |state| {
        sandbox::fight(
            state,
            &FightSpec {
                tile: Some(fight.clone()),
                full_hp: true,
                ..Default::default()
            },
        )
    };
    if p.pass.is_some() && p.via.is_empty() {
        return Err("promise pass requires a route".into());
    }
    if p.via.is_empty() && p.equip.is_none() && p.stand_in.is_none() {
        return Ok((direct(state)?, None));
    }
    let mut trial = state.scratch();
    trial.trace = None;
    let squad = trial
        .cycle
        .manned_squads()
        .next()
        .ok_or("promise needs a manned squad")?
        .id;
    if let Some(si) = &p.stand_in {
        stand_in(&mut trial, squad, si)?;
    }
    let mut first = None;
    if let Some(equip) = &p.equip {
        let op = trial
            .cycle
            .member_ops(squad)
            .find(|op| op.class() == equip.class)
            .ok_or_else(|| format!("squad has no {} to equip", equip.class))?;
        let id = op.id;
        if trial.cycle.equipment(op) != Some(equip.item.as_str()) {
            crate::mech::commands::apply(
                &mut trial,
                &Command::Equip {
                    op: id.0,
                    item: Some(equip.item.clone()),
                },
            )?;
        }
        first = equip.first.then_some(id);
    }
    if p.via.is_empty() {
        return Ok((direct(&trial)?, first));
    }
    let members: Vec<_> = trial.cycle.member_ops(squad).map(|op| op.id.0).collect();
    for id in members {
        let f = trial.op_mut(id).unwrap().fighter_mut();
        f.damage = 0;
        f.down = false;
    }
    let mut anchors = p
        .via
        .iter()
        .map(|a| tile_of("promise.via", a))
        .collect::<Result<Vec<_>, _>>()?;
    anchors.push(tile);
    let forecast = crate::mech::preview::sortie(&trial, squad, &anchors, false);
    if let Some(err) = forecast.error {
        return Err(err);
    }
    let trip = forecast.trip.ok_or("promise route does not leave home")?;
    if let Some(pass) = &p.pass {
        let stations = trip
            .chain
            .iter()
            .take_while(|s| !(s.tile == tile && s.fought));
        if !stations
            .into_iter()
            .any(|s| anchors[..anchors.len() - 1].contains(&s.tile) && s.passed.contains(pass))
        {
            return Err(format!(
                "promise route did not trigger {pass} before the fight"
            ));
        }
    }
    let (_, mut input) = trip
        .inputs
        .into_iter()
        .find(|(at, _)| *at == tile)
        .ok_or_else(|| format!("promise route does not fight at {}", board::label(tile)))?;
    input.record = first.is_some() || p.reaction_on.is_some();
    Ok((crate::mech::battle::simulate(&input), first))
}

/// 让一座能随队的建筑顶替小队里这一职阶的人（站到他的槽里）；建筑已经在队里、那人不在时
/// 什么也不做。
fn stand_in(
    trial: &mut GameState,
    squad: u32,
    si: &crate::data::maps::PromiseStandIn,
) -> Result<(), String> {
    let cy = &trial.cycle;
    let building = (0..cy.tile_count() as Cell)
        .filter_map(|i| cy.building_entity(i))
        .chain(cy.members(squad).filter_map(|m| cy.fighter(m)))
        .find(|o| o.def == si.building)
        .map(|o| o.id.0)
        .ok_or_else(|| format!("promise stand_in: no {} of ours", si.building))?;
    let out = cy
        .spots(squad)
        .into_iter()
        .find(|s| cy.operative(s.op).is_some_and(|o| o.class() == si.out));
    let inside = cy.members(squad).any(|m| m == building);
    match (out, inside) {
        (Some(spot), false) => crate::mech::commands::apply(
            trial,
            &Command::Arrange {
                squad,
                op: building,
                slot: spot.slot,
            },
        )
        .map_err(|e| format!("promise stand_in: {e}")),
        (Some(spot), true) => {
            // Both in: the one it stands in for steps down.
            let members: Vec<u32> = cy.members(squad).filter(|m| *m != spot.op).collect();
            crate::mech::commands::apply(trial, &Command::SetSquad { squad, members })
                .map_err(|e| format!("promise stand_in: {e}"))
        }
        (None, true) => Ok(()),
        (None, false) => Err(format!("promise stand_in: no {} in the squad", si.out)),
    }
}

/// 一组许诺全部核对，落空的每条一句。
pub fn broken(state: &GameState, ps: &[Promise]) -> Vec<String> {
    ps.iter().filter_map(|p| check(state, p).err()).collect()
}
