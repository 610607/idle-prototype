//! 世界（#257，家与远征骨架第 1 步）：一张大地图连同它自己的推进状态。
//!
//! 家是 `GameState` 本身那一份：`time`、`rng`、`cycle`、`events`、最近的战报都是家的。另一张
//! 大地图（第二期的远征）放在 `GameState::away` 里，是一个 `World`。规则只认 `GameState`，所以
//! 推进远征的做法是把它换进来（`swap`）、照常推进、再换回去：所有规则原样复用，不用分两套。
//!
//! 两张图之间只有出发和信箱两条路（方案页“家与远征最小骨架”），推进时互不读写，所以
//! “同时推进 = 各自单独推进”。例外：`org`（家的永久记录：规章开关、用药线、图鉴等）现在
//! 两张图共用一份，换进来的世界也读写它；每张图各自一份规章是第二期的事。
//!
//! 编号：`GameState::next_id` 两张图共用，人、事件、战报的编号在两张图之间不会撞（以后人在两张图
//! 之间走要用到）。所以另一张图换进来推进，和单独推进相比只差在拿到了哪些编号。
//!
//! 时间：`World::time` 是这张图推进到的墙钟时刻；图内时间 = 墙钟 − `cycle.paused_secs`，
//! 每张图各自暂停（时间模型原型，#273）。

use serde::{Deserialize, Serialize};

use crate::data::Resources;
use crate::kernel::rng::Rng;
use crate::mech::battle::report::BattleReport;
use crate::mech::state::{Cycle, Event, GameState};

/// 一张大地图和它自己的推进状态（不含 `GameState` 里两张图共用的部分：存档版本、修订号、
/// 设备、编号计数器、家的永久记录、调试标记、评估钩子）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    /// 推进到的墙钟时刻。
    pub time: i64,
    pub rng: Rng,
    pub cycle: Cycle,
    #[serde(default)]
    pub events: Vec<Event>,
    /// 最近的战报（不存档，和 `GameState::reports` 一样）。
    #[serde(skip)]
    pub reports: Vec<(u32, BattleReport)>,
    #[serde(skip)]
    pub(crate) command_shortfall: Option<Resources>,
}

impl World {
    /// 把一局单独的游戏拿来当一张图（它的永久记录 `org` 不要，用家的）。
    pub fn from_game(s: GameState) -> World {
        World {
            time: s.time,
            rng: s.rng,
            cycle: s.cycle,
            events: s.events,
            reports: s.reports,
            command_shortfall: s.command_shortfall,
        }
    }
}

/// 交换 `state` 里正在推进的那张图和 `w`。换两次等于没换。
pub fn swap(state: &mut GameState, w: &mut World) {
    std::mem::swap(&mut state.time, &mut w.time);
    std::mem::swap(&mut state.rng, &mut w.rng);
    std::mem::swap(&mut state.cycle, &mut w.cycle);
    std::mem::swap(&mut state.events, &mut w.events);
    std::mem::swap(&mut state.reports, &mut w.reports);
    std::mem::swap(&mut state.command_shortfall, &mut w.command_shortfall);
}

/// 把另一张图换进来做 `f`，做完换回去。没有另一张图时返回 `None`，`state` 不动。
pub fn with_away<T>(state: &mut GameState, f: impl FnOnce(&mut GameState) -> T) -> Option<T> {
    let mut w = state.away.take()?;
    swap(state, &mut w);
    let out = f(state);
    swap(state, &mut w);
    state.away = Some(w);
    Some(out)
}
