//! 登记表（docs/design-v2-decouple.md“系统怎么登记自己”）：各系统把自己的命令、定时步骤、规章
//! 登记在这里。表是 `const` 数组，顺序就是写出来的顺序；不用 trait 对象、不用链接期收集、不用 `HashMap`。

use crate::data::hooks;
use crate::mech::intent::Command;
use crate::mech::state::GameState;
use crate::mech::wiring::{ActResult, Beat, CommandFn, Rule, Wake};
use crate::mech::{
    armory, doctrine, economy, layout, medic, roster, routes, script, sim, specials, squads, stash,
    tasks, territory, timed, unlocks, zoning,
};
use crate::t;

/// 处理命令的系统。每条命令恰好一个系统处理（测试 `tests/registry.rs` 查），所以这张表的顺序不
/// 影响结果。
pub const COMMANDS: &[CommandFn] = &[
    sim::command,       // 选图、收束、离开固定地图
    territory::command, // 占格、反击、弃格、裂隙档位
    roster::command,    // 驻守、招募、辞退、定制、退役、战术、锁定、带走一人
    squads::command,    // 出击、召回、编队、强攻
    layout::command,    // 建造、挪、收起、升级、摆放、自动布局、固定
    economy::command,   // 政策、岗位优先
    stash::command,     // 穿戴、封存
    doctrine::command,  // 研究、换一批、选学说、存档学说
    tasks::command,     // 领见习任务
    armory::command,    // 军械升级
    medic::command,     // 治疗、用药线
    zoning::command,    // 正式街区、划区
    unlocks::command,   // 成立部门
    command,            // 规章开关
];

/// 时钟的步骤。同一瞬间的先后就是这张表的顺序（和 2026-11-30 的 `process_instant` 一样）；
/// 改顺序要同时改 `tests/registry.rs` 里那份单子。
///
/// 账本的三个阶段（#273 第 2.5 节，`mech::ledger`）：阶段 1 结账和到货是起身到休养，来潮在
/// 回城的战利品之后、结算之前读一次威胁，再记自己的残留；阶段 2 交易是规章；阶段 3 发布现在
/// 只有用药线的“药不够了”，还和治疗交错在规章里（见 `medic::med_line`，第 4 步挪出来）。后面的标签层步骤（特别队员、出发、每隔多久、解锁、编排）这一刻里做完，它们写进
/// 账本的东西到下一刻的阶段 1、2 才被看到（和原来一样）。
pub const BEATS: &[Beat] = &[
    medic::STAND_UP,      // 0. 倒下的人到点起身
    routes::RETURN,       // 1. 出征回城（按小队顺序）
    sim::SURGE,           // 2. 来潮（按格子顺序，边境在这一刻固定），然后固定地图编排的来潮
    economy::SETTLE,      // 3. 结算
    sim::SELF_SUFFICIENT, //    整点：防线自给计时
    medic::REST,          //    整点：休养
    RULES_BEAT,           // 4. 规章（账本阶段 2：交易）
    specials::ARRIVE,     //    特别队员
    routes::DEPART,       //    空闲的小队出发（按小队顺序）
    timed::EVERY,         // 5. 每隔多久的句式（时钟事件）
    unlocks::REFRESH,     //    解锁
    script::REFRESH,      //    编排
];

/// 规章，按这张表的顺序（优先级；同一刻里后面的看得到前面扣过的钱）。读余额的四条向账本
/// 订阅（`wake`），自动反击不读余额，照旧每一刻跑。
pub const RULES: &[Rule] = &[
    Rule {
        id: hooks::RULE_AUTO_MEDICATE,
        wake: medic::med_line_wake,
        run: medic::med_line,
    },
    Rule {
        id: hooks::RULE_AUTO_RESEARCH,
        wake: research_wake,
        run: auto_research,
    },
    Rule {
        id: hooks::RULE_AUTO_CLAIM,
        wake: territory::auto_claim_wake,
        run: territory::auto_claim,
    },
    Rule {
        id: hooks::RULE_AUTO_RECRUIT,
        wake: roster::auto_recruit_wake,
        run: roster::auto_recruit,
    },
    Rule {
        id: hooks::RULE_AUTO_COUNTER,
        wake: |_| Wake::Always,
        run: territory::auto_counter,
    },
];

/// 时钟：规章（每一刻都看一下谁醒了）。
pub const RULES_BEAT: Beat = Beat::each_instant("standing_rules", |state, _, _| run_rules(state));

/// 开着、醒了的规章按 [`RULES`] 的顺序各跑一次。开关先复制一份再逐条看（一条规章改不了别的
/// 开关）；醒没醒在轮到它时才问，看得到前面的规章扣过的钱。
pub fn run_rules(state: &mut GameState) {
    let on = state.org.rules.clone();
    for r in RULES {
        if on.get(r.id).copied().unwrap_or(false) && awake(state, r) {
            (r.run)(state);
        }
    }
}

/// 这条规章现在醒着吗（不管开没开）。
pub fn awake(state: &GameState, r: &Rule) -> bool {
    match (r.wake)(state) {
        Wake::Never => false,
        Wake::Always => true,
        Wake::Covers(wants) => crate::mech::ledger::due(&state.cycle, &wants),
    }
}

/// 研究队列要等规章解锁（固定地图上）；解锁在“进度”组，学说够不着，所以在这里查。
fn auto_research(state: &mut GameState) {
    if unlocks::rule_open(state, hooks::RULE_AUTO_RESEARCH) {
        doctrine::auto_research(state);
    }
}

/// 研究队列订阅：规章开放、三张候选已经挑完，就等情报够下一抽。
fn research_wake(state: &GameState) -> Wake {
    if unlocks::rule_open(state, hooks::RULE_AUTO_RESEARCH) {
        doctrine::auto_research_wake(state)
    } else {
        Wake::Never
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
