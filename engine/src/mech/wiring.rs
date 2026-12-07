//! 各系统共用的类型，只有类型、没有规则（docs/design-v2-decouple.md“登记用的类型”）。放在局面组，
//! 谁都能用。

use crate::kernel::geom::Cell;

/// What a player action returns: done, or why not (the refusal text).
pub type ActResult = Result<(), String>;

/// 这一刻固定不变的东西：边境（这一刻开始时的）和这一局的节奏。
pub struct Frame {
    pub border: Vec<Cell>,
    pub pace: crate::data::maps::Pace,
    pub paused_secs: i64,
}

impl Frame {
    /// 整点按实际推进的时间走。
    pub fn hour_due(&self, wall_time: i64) -> bool {
        (wall_time - self.paused_secs) % self.pace.hour_secs() == 0
    }
}

/// 一个定时步骤（登记在 `registry::BEATS`，同一瞬间的先后就是那张表的顺序）。
pub struct Beat {
    pub name: &'static str,
    /// 严格晚于 `t` 的下一次；没有就 None（“每一刻都做一下”的步骤也是 None）。这是约定，不是
    /// 建议：时钟（`kernel::clock::advance_until`）拿各步骤里最早的一个往前走，返回 `t` 或更早的
    /// 时刻，时间线不前进，引擎直接 panic（正式版的 WebAssembly 里也一样）。
    pub next: fn(&crate::mech::state::GameState, &Frame, i64) -> Option<i64>,
    /// 这一刻 `t` 有没有它的事（各自照写，不从 `next` 推）。
    pub due: fn(&crate::mech::state::GameState, &Frame, i64) -> bool,
    /// 离线暂停时平移仍待触发的截止时间；按时钟格子触发的步骤没有截止时间。
    pub pause: Option<fn(&mut crate::mech::state::GameState, i64)>,
    /// 这一刻要做的事；“是不是我的时间”在函数里自己判断。
    pub step: fn(&mut crate::mech::state::GameState, &Frame, i64),
}

impl Beat {
    /// 每一刻都跑一下、自己不让时钟停下来的步骤（`next` 是 None，`due` 是 false）。
    pub const fn each_instant(
        name: &'static str,
        step: fn(&mut crate::mech::state::GameState, &Frame, i64),
    ) -> Beat {
        Beat {
            name,
            next: no_next,
            due: not_due,
            pause: None,
            step,
        }
    }
}

fn no_next(_: &crate::mech::state::GameState, _: &Frame, _: i64) -> Option<i64> {
    None
}

fn not_due(_: &crate::mech::state::GameState, _: &Frame, _: i64) -> bool {
    false
}

/// 一条规章（登记在 `registry::RULES`）。`id` 是 `data::hooks` 里的名字。
///
/// 读余额的规章不再“每一刻都看钱够不够”，而是向账本订阅（#273 第 2.5 节，#275 第 3 步）：
/// `wake` 说它现在要等什么，开着、醒了的才在同一刻的交易阶段按表里的顺序跑 `run`。
pub struct Rule {
    pub id: &'static str,
    pub wake: fn(&crate::mech::state::GameState) -> Wake,
    /// 排日程用的订阅：和 `wake` 一样，但可以省掉付得起时才要查的贵的前提（时钟每一步都问，
    /// 付得起的订阅本来就不用排）。
    pub schedule: fn(&crate::mech::state::GameState) -> Wake,
    pub run: fn(&mut crate::mech::state::GameState),
}

/// 一条规章现在等什么。
pub enum Wake {
    /// 标签层的前提不成立（没有空研究位、没有可占的格、没有候选、没人在线以下）：钱再多也
    /// 不用醒，等前提变了再看。
    Never,
    /// 不读余额的规章（自动反击）：照旧每一刻跑。
    Always,
    /// 订阅“余额 ≥ X”：这几笔里有一笔付得起就醒（`ledger::due`）。
    Covers(Vec<crate::data::Resources>),
}

/// 一个系统处理命令的函数（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，并且返回
/// None 之前不碰局面。
pub type CommandFn =
    fn(&mut crate::mech::state::GameState, &crate::mech::intent::Command) -> Option<ActResult>;
