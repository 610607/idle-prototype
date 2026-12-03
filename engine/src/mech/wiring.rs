//! 各系统共用的类型，只有类型、没有规则（docs/design-v2-decouple.md“登记用的类型”）。放在局面组，
//! 谁都能用。

/// What a player action returns: done, or why not (the refusal text).
pub type ActResult = Result<(), String>;

/// 这一刻固定不变的东西：边境（这一刻开始时的）和这一局的节奏。
pub struct Frame {
    pub border: Vec<u16>,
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

/// 一条规章：开着时每一刻跑一次（登记在 `registry::RULES`）。`id` 是 `data::hooks` 里的名字。
pub struct Rule {
    pub id: &'static str,
    pub run: fn(&mut crate::mech::state::GameState),
}

/// 一个系统处理命令的函数（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，并且返回
/// None 之前不碰局面。
pub type CommandFn =
    fn(&mut crate::mech::state::GameState, &crate::mech::intent::Command) -> Option<ActResult>;
