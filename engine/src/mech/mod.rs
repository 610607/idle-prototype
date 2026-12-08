//! 机制层：游戏状态和全部规则。每个文件是一块机制；它们读数据层的定义（`crate::data`），按
//! 引擎层的时钟推进（`crate::kernel::clock`，接入点在 [`sim`]），玩家操作从 [`commands`] 进来。

pub mod armory;
pub mod attrs;
pub mod battle;
pub mod bus;
pub mod carry;
pub mod commands;
pub mod cost;
pub mod debug;
pub mod defense;
pub mod doctrine;
pub mod economy;
pub mod errand;
pub mod field;
pub mod impact;
pub mod intent;
pub mod layout;
pub mod ledger;
pub mod mapgen;
pub mod measure;
pub mod medic;
pub mod missions;
pub mod operative;
pub mod outlook;
pub mod pace;
pub mod pressure;
pub mod preview;
pub mod promise;
pub mod query;
pub mod reactions;
pub mod registry;
pub mod roster;
pub mod routes;
pub mod routine;
pub mod sandbox;
pub mod scene;
pub mod score;
pub mod script;
pub mod sides;
pub mod sim;
pub mod skirmish;
pub mod specials;
pub mod squads;
pub mod stash;
pub mod state;
pub mod tasks;
pub mod territory;
pub mod timed;
pub mod travel;
pub mod unit;
pub mod unlocks;
pub mod wiring;
pub mod world;
pub mod worlds;
pub mod zoning;

/// Game version fingerprint (docs/eval-interface.md, manifest `build`): content, balance patch and
/// the state's save version.
pub fn fingerprint() -> String {
    crate::data::fingerprint(state::SAVE_VERSION)
}
