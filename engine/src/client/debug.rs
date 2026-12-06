//! 调试入口（docs/debug.md）：搭场景、调试命令、导出场景、战斗沙盘。规则在 `mech/scene.rs`，
//! 这里只是 `Engine` 上的薄入口，网页（`wasm.rs`）、文字版（`agent_cli`）和测试共用。
//!
//! 调试命令不是玩家命令：不走 `Engine::command`，不进命令记录（`Trace::Command`），所以会话
//! 协议和评估机器人碰不到它们。

use crate::client::api::Engine;
use crate::mech::debug::{DebugCmd, DebugOut};
use crate::mech::scene;
use crate::t;
use serde::Serialize;

#[derive(Serialize)]
struct DebugAck {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(flatten)]
    out: DebugOut,
}

impl Engine {
    /// 内置场景的名字（`engine/scenes/`）。
    pub fn scene_names() -> Vec<&'static str> {
        crate::data::scene::names().collect()
    }

    /// 按名字搭一个内置场景，时间是 `now`。
    pub fn scene(name: &str, now: i64, device: &str) -> Result<Engine, String> {
        Ok(Engine::from_state(scene::build_named(name, now, device)?))
    }

    /// 从场景文件的 JSON 搭（导出的场景、手写的场景）。
    pub fn scene_from_json(json: &str, now: i64, device: &str) -> Result<Engine, String> {
        let def = crate::data::scene::parse(json).map_err(|e| t!("err.scene.bad", err = e))?;
        Ok(Engine::from_state(scene::build(&def, now, device)?))
    }

    /// 执行一条调试命令。局面从此标成调试局（直接打一仗除外：它不动局面）；没做成时局面不动。
    pub fn debug(&mut self, cmd: &DebugCmd) -> Result<DebugOut, String> {
        let _here = self.state.here();
        let (next, out) = crate::mech::debug::debugged(&self.state, cmd)?;
        if let Some(s) = next {
            self.state = s;
        }
        Ok(out)
    }

    /// 调试命令的 JSON 入口：`{"ok": true, "report": …}` 或 `{"ok": false, "error": "…"}`。
    pub fn debug_json(&mut self, json: &str) -> String {
        let _here = self.state.here();
        let r = serde_json::from_str::<DebugCmd>(json)
            .map_err(|e| t!("err.debug.bad", err = e))
            .and_then(|c| self.debug(&c));
        let ack = match r {
            Ok(out) => DebugAck {
                ok: true,
                error: None,
                out,
            },
            Err(e) => DebugAck {
                ok: false,
                error: Some(e),
                out: DebugOut::default(),
            },
        };
        crate::client::refs::finish(&self.state, &ack)
    }

    /// 现在的局面写成场景文件（尽量还原，见 `mech::scene::export`）。
    pub fn export_scene(&self) -> String {
        let _here = self.state.here();
        scene::export(&self.state).to_json()
    }

    /// 是不是调试局（从场景搭的，或用过调试命令）。
    pub fn is_debug(&self) -> bool {
        let _here = self.state.here();
        self.state.debug
    }
}
