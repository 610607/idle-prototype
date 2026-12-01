//! 登记表（`mech::registry`，docs/design-v2-decouple.md“系统怎么登记自己”）。

use idle_engine::client::api::Engine;
use idle_engine::client::textui;
use idle_engine::mech::commands::Command;
use idle_engine::mech::registry::COMMANDS;

const T0: i64 = 1_000_000_000 - 1_000_000_000 % 3600;

/// 每条命令恰好一个系统处理：在局面副本上逐个问 `COMMANDS` 里的函数，恰好一个返回 `Some`。
/// 返回 `None` 的不许碰局面。`textui::samples` 由文字版的测试要求覆盖全部命令。
#[test]
fn every_command_has_exactly_one_handler() {
    let mut e = Engine::new(7, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let before = serde_json::to_string(&e.state).unwrap();
    for cmd in textui::samples() {
        let mut takers = 0;
        for (i, h) in COMMANDS.iter().enumerate() {
            let mut copy = e.state.clone();
            match h(&mut copy, &cmd) {
                Some(_) => takers += 1,
                None => assert_eq!(
                    serde_json::to_string(&copy).unwrap(),
                    before,
                    "COMMANDS[{i}] 不处理 {cmd:?}，却改了局面"
                ),
            }
        }
        assert_eq!(takers, 1, "{cmd:?} 有 {takers} 个系统处理，应该恰好一个");
    }
}
