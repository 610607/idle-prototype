//! 战斗的旧入口：调度在 `battle.rs`，句式的执行在 `effects.rs`。外面仍然从这里取类型和
//! `simulate`，等重构收尾时（D8）再把引用改过去。

pub use super::battle::*;
