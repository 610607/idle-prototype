//! 登记表（docs/design-v2-decouple.md“系统怎么登记自己”）：各系统把自己的命令登记在这里。表是
//! `const` 数组，顺序就是写出来的顺序；不用 trait 对象、不用链接期收集、不用 `HashMap`。

use crate::mech::intent::Command;
use crate::mech::state::GameState;
use crate::mech::wiring::{ActResult, CommandFn};
use crate::mech::{
    advance, armory, doctrine, economy, layout, medic, roster, script, sim, squads, stash, tasks,
    territory, unlocks, zoning,
};
use crate::t;

/// 处理命令的系统。每条命令恰好一个系统处理（测试 `tests/registry.rs` 查），所以这张表的顺序不
/// 影响结果。
pub const COMMANDS: &[CommandFn] = &[
    sim::command,       // 选图、收束、离开固定地图
    territory::command, // 占格、反击、弃格、裂隙档位
    roster::command,    // 驻守、招募、辞退、定制、退役、战术、锁定、带走一人
    squads::command,    // 设路线、编队、强攻、派遣
    layout::command,    // 建造、挪、收起、升级、摆放、自动布局、固定
    economy::command,   // 政策、岗位优先
    stash::command,     // 穿戴、封存
    doctrine::command,  // 研究、换一批、选学说、存档学说
    tasks::command,     // 领见习任务
    armory::command,    // 军械升级
    medic::command,     // 治疗、用药线
    advance::command,   // 推进令、停下
    zoning::command,    // 正式街区、划区
    unlocks::command,   // 成立部门
    command,            // 规章开关
];

/// 命令被接受以后，按这个顺序做。
pub const AFTER_COMMAND: &[fn(&mut GameState, &Command)] =
    &[unlocks::after_command, script::refresh_after];

/// 规章的开关（`Command::SetRule`）。
pub fn command(state: &mut GameState, cmd: &Command) -> Option<ActResult> {
    Some(match cmd {
        Command::SetRule { rule, on } => {
            if crate::data::content().rule(rule).is_none() {
                Err(t!("err.no_rule"))
            } else {
                state.org.rules.insert(rule.clone(), *on);
                Ok(())
            }
        }
        _ => return None,
    })
}
