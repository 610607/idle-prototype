//! 各系统共用的类型，只有类型、没有规则（docs/design-v2-decouple.md“登记用的类型”）。放在局面组，
//! 谁都能用。

/// What a player action returns: done, or why not (the refusal text).
pub type ActResult = Result<(), String>;
