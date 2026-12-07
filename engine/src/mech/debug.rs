//! 调试命令（docs/debug.md）：运行中改局面。用的是场景的同一张改动清单（`mech::scene::apply`），
//! 外加几样只在运行中有意义的：往后推时间、打一次来潮、弹出研究、直接打一仗（战斗沙盘，
//! `mech::sandbox`）、整局换成一个场景。
//!
//! 它们不是玩家命令（`mech::intent::Command`）：不进命令表、不进命令记录和会话协议，评估机器人
//! 碰不到；用过一次，局面就标成调试局（`GameState::debug`），评估工具不收这样的局。

use crate::data::balance;
use crate::data::scene::{OpSpec, Patch, TileRef};
use crate::mech::battle::report::BattleReport;
use crate::mech::doctrine;
use crate::mech::economy;
use crate::mech::sandbox::{self, FightSpec};
use crate::mech::scene::{self, active, free, set_resources, tile_of};
use crate::mech::state::GameState;
use crate::mech::{defense, sim};
use crate::t;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 一条调试命令（JSON 的样子：`{"dbg": "give", "resources": {"scrap": 100}}`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "dbg", rename_all = "snake_case")]
pub enum DebugCmd {
    /// 套用一张改动清单（场景能写的这里都能写）。
    Patch { patch: Patch },
    /// 给资源（名字 → 加多少，可以是负数）。
    Give { resources: BTreeMap<String, i64> },
    /// 改一名队员：血量、标签、装备、特质、属性、编队、驻守……
    Op { op: u32, set: OpSpec },
    /// 往后推时间（真模拟）。
    Skip {
        #[serde(default)]
        hours: i64,
        #[serde(default)]
        secs: i64,
    },
    /// 把一格的镇守度打满（能占了）。
    Clear { tile: TileRef },
    /// 直接占下一格（免费）。
    Claim { tile: TileRef },
    /// 直接定一格的镇守度。
    Warden { tile: TileRef, value: i32 },
    /// 这一格现在来一次潮（照常结算：守住、失守、告急）。
    Surge { tile: TileRef },
    /// 弹出研究三选一（免费）。
    Research,
    /// 直接打一仗，只出战报，不改局面（战斗沙盘）。
    Fight(FightSpec),
    /// 换成一个内置场景（整局换掉，时间接着现在）。
    Scene { name: String },
}

/// 调试命令的结果：直接打的一仗有战报。
#[derive(Clone, Debug, Default, Serialize)]
pub struct DebugOut {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<BattleReport>,
}

/// 在局面的一份副本上执行一条调试命令，给回改好的局面：没做成时原来的局面一点不动（一张
/// 改动清单做到一半出错，也不会留下半个局面）。直接打一仗不改局面，给回 `None`。
pub fn debugged(
    state: &GameState,
    cmd: &DebugCmd,
) -> Result<(Option<GameState>, DebugOut), String> {
    if let DebugCmd::Fight(f) = cmd {
        let report = Some(sandbox::fight(state, f)?);
        return Ok((None, DebugOut { report }));
    }
    // 不是试算：改好的副本会成为真的局面，所以整份复制（战报、另一张图都要留着），不用 `scratch`。
    let mut next = state.clone();
    let out = debug(&mut next, cmd)?;
    Ok((Some(next), out))
}

/// 执行一条调试命令。除了直接打一仗（不改局面），都会把局面标成调试局。
pub fn debug(state: &mut GameState, cmd: &DebugCmd) -> Result<DebugOut, String> {
    if let DebugCmd::Fight(f) = cmd {
        return Ok(DebugOut {
            report: Some(sandbox::fight(state, f)?),
        });
    }
    match cmd {
        DebugCmd::Patch { patch } => scene::apply(state, patch)?,
        DebugCmd::Give { resources } => {
            active(state)?;
            set_resources(state, resources, true)?;
        }
        DebugCmd::Op { op, set } => {
            if state.op(*op).is_none() {
                return Err(t!("err.no_op"));
            }
            if set.class.is_some() {
                return Err(t!("err.debug.no_class_change"));
            }
            let o = state.op_mut(*op).unwrap();
            scene::persona(o, set)?;
            scene::place(state, *op, set)?;
        }
        DebugCmd::Skip { hours, secs } => {
            let to = state.time + hours.max(&0) * 3600 + secs.max(&0);
            sim::advance(state, to);
        }
        DebugCmd::Clear { tile } => {
            active(state)?;
            scene::clear(state, tile_of("scene.tile", tile)?);
        }
        DebugCmd::Claim { tile } => {
            active(state)?;
            scene::claim(state, tile_of("scene.tile", tile)?)?;
        }
        DebugCmd::Warden { tile, value } => {
            active(state)?;
            let i = tile_of("scene.tile", tile)?;
            state.cycle.tile_mut(i).warden = (*value).clamp(0, balance().warden_max);
        }
        DebugCmd::Surge { tile } => {
            active(state)?;
            let i = tile_of("scene.tile", tile)?;
            if crate::mech::world::surge_source(&state.cycle, i).is_none() {
                return Err(t!("err.debug.no_surge"));
            }
            let calc = economy::calc(state);
            defense::resolve_surge(state, &calc, i);
        }
        DebugCmd::Research => {
            active(state)?;
            free(state, doctrine::research)?;
        }
        DebugCmd::Scene { name } => {
            *state = scene::build_named(name, state.time, &state.device.clone())?;
        }
        DebugCmd::Fight(_) => unreachable!(),
    }
    state.debug = true;
    state.revision += 1;
    Ok(DebugOut::default())
}
