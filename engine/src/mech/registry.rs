//! 登记表（docs/design-v2-decouple.md“系统怎么登记自己”）：各系统把自己的命令、定时步骤、规章
//! 登记在这里。表是 `const` 数组，顺序就是写出来的顺序；不用 trait 对象、不用链接期收集、不用 `HashMap`。

use crate::data::hooks;
use crate::mech::intent::Command;
use crate::mech::state::GameState;
use crate::mech::wiring::{ActResult, Beat, CommandFn, Rule};
use crate::mech::{
    advance, armory, doctrine, economy, layout, medic, roster, routes, script, sim, specials,
    squads, stash, tasks, territory, timed, unlocks, zoning,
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

/// 时钟的步骤。同一瞬间的先后就是这张表的顺序（和 2026-11-30 的 `process_instant` 一样）；
/// 改顺序要同时改 `tests/registry.rs` 里那份单子。
pub const BEATS: &[Beat] = &[
    medic::STAND_UP,      // 0. 倒下的人到点起身
    routes::RETURN,       // 1. 出征回城（按小队顺序）
    sim::SURGE,           // 2. 来潮（按格子顺序，边境在这一刻固定），然后固定地图编排的来潮
    economy::SETTLE,      // 3. 结算
    sim::SELF_SUFFICIENT, //    整点：防线自给计时
    medic::REST,          //    整点：休养
    RULES_BEAT,           // 4. 规章
    specials::ARRIVE,     //    特别队员
    routes::DEPART,       //    空闲的小队出发（按小队顺序）
    timed::EVERY,         // 5. 每隔多久的句式（时钟事件）
    unlocks::REFRESH,     //    解锁
    script::REFRESH,      //    编排
];

/// 规章：开着时每一刻跑一次，按这张表的顺序（和原来 `sim::run_rules` 里一样）。
pub const RULES: &[Rule] = &[
    Rule {
        id: hooks::RULE_AUTO_MEDICATE,
        run: medic::med_line,
    },
    Rule {
        id: hooks::RULE_AUTO_RESEARCH,
        run: auto_research,
    },
    Rule {
        id: hooks::RULE_AUTO_CLAIM,
        run: territory::auto_claim,
    },
    Rule {
        id: hooks::RULE_AUTO_RECRUIT,
        run: roster::auto_recruit,
    },
    Rule {
        id: hooks::RULE_AUTO_COUNTER,
        run: territory::auto_counter,
    },
];

/// 时钟：规章（每一刻都跑）。
pub const RULES_BEAT: Beat = Beat::each_instant("standing_rules", |state, _, _| run_rules(state));

/// 开着的规章按 [`RULES`] 的顺序各跑一次。开关先复制一份再逐条看（一条规章改不了别的开关）。
pub fn run_rules(state: &mut GameState) {
    let on = state.org.rules.clone();
    for r in RULES {
        if on.get(r.id).copied().unwrap_or(false) {
            (r.run)(state);
        }
    }
}

/// 研究队列要等规章解锁（固定地图上）；解锁在“进度”组，学说够不着，所以在这里查。
fn auto_research(state: &mut GameState) {
    if unlocks::rule_open(state, hooks::RULE_AUTO_RESEARCH) {
        doctrine::auto_research(state);
    }
}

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
