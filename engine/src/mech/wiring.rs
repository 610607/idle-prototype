//! 各系统共用的类型，只有类型、没有规则（docs/design-v2-decouple.md“登记用的类型”）。放在局面组，
//! 谁都能用。

/// What a player action returns: done, or why not (the refusal text).
pub type ActResult = Result<(), String>;

/// 一个系统处理命令的函数（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，并且返回
/// None 之前不碰局面。
pub type CommandFn =
    fn(&mut crate::mech::state::GameState, &crate::mech::intent::Command) -> Option<ActResult>;
