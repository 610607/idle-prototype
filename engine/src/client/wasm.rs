//! wasm-bindgen surface for the web client. Thin: every method forwards to [`crate::client::api::Engine`]
//! and speaks JSON strings. Times cross the boundary as `f64` seconds (JS numbers), not BigInt.

use crate::client::api::Engine;
use crate::mech::intent::Command;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct WasmEngine {
    inner: Engine,
}

#[wasm_bindgen]
impl WasmEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(seed: f64, now: f64, device: &str) -> WasmEngine {
        WasmEngine {
            inner: Engine::new(seed as u64, now as i64, device),
        }
    }

    /// A new game on a fixed map (`maps.json` id, e.g. `tutorial`).
    pub fn new_map(seed: f64, now: f64, device: &str, map: &str) -> Result<WasmEngine, JsError> {
        Engine::new_map(seed as u64, now as i64, device, map)
            .map(|inner| WasmEngine { inner })
            .map_err(|e| JsError::new(&e))
    }

    /// Debug: a built-in scene (`engine/scenes/<name>.json`, docs/debug.md) at `now`.
    pub fn scene(name: &str, now: f64, device: &str) -> Result<WasmEngine, JsError> {
        Engine::scene(name, now as i64, device)
            .map(|inner| WasmEngine { inner })
            .map_err(|e| JsError::new(&e))
    }

    /// Debug: a scene from its JSON (an exported or hand-written scene file).
    pub fn scene_json(json: &str, now: f64, device: &str) -> Result<WasmEngine, JsError> {
        Engine::scene_from_json(json, now as i64, device)
            .map(|inner| WasmEngine { inner })
            .map_err(|e| JsError::new(&e))
    }

    /// Debug: the built-in scene names, as a JSON array.
    pub fn scenes() -> String {
        serde_json::to_string(&Engine::scene_names()).unwrap()
    }

    /// Debug: run a debug command (`mech::scene::DebugCmd` as JSON); returns the ack JSON.
    pub fn debug(&mut self, json: &str) -> String {
        self.inner.debug_json(json)
    }

    /// Debug: this game written as a scene file.
    pub fn export_scene(&self) -> String {
        self.inner.export_scene()
    }

    pub fn load(save: &str) -> Result<WasmEngine, JsError> {
        Engine::load(save)
            .map(|inner| WasmEngine { inner })
            .map_err(|e| JsError::new(&e))
    }

    pub fn save(&self) -> String {
        self.inner.save()
    }

    pub fn time(&self) -> f64 {
        self.inner.state.time as f64
    }

    pub fn revision(&self) -> f64 {
        self.inner.state.revision as f64
    }

    /// Catch up to `now`; returns how many new events happened.
    pub fn advance(&mut self, now: f64) -> u32 {
        self.inner.advance(now as i64) as u32
    }

    pub fn command(&mut self, json: &str) -> String {
        self.inner.command_json(json)
    }

    pub fn dry_run(&mut self, json: &str) -> String {
        self.inner.dry_run_json(json)
    }

    pub fn view(&mut self) -> String {
        self.inner.view_json()
    }

    pub fn report(&self, id: u32) -> String {
        serde_json::to_string(&self.inner.report(id)).unwrap()
    }

    pub fn trip_battle(&self, squad: u32, tile: u16) -> String {
        serde_json::to_string(&self.inner.trip_battle(squad, tile)).unwrap()
    }

    pub fn garrison_options(&self, tile: u16) -> String {
        serde_json::to_string(&self.inner.garrison_options(tile)).unwrap()
    }

    /// `op`: -1 = current setup, 0 = nobody, otherwise an operative id.
    pub fn preview_surge(&self, tile: u16, op: i32) -> String {
        let choice = match op {
            -1 => None,
            0 => Some(None),
            id => Some(Some(id as u32)),
        };
        serde_json::to_string(&self.inner.preview_surge(tile, choice)).unwrap()
    }

    pub fn preview_route(&self, squad: u32, route_json: &str) -> String {
        let route: Vec<u16> = serde_json::from_str(route_json).unwrap_or_default();
        serde_json::to_string(&self.inner.preview_route(squad, &route)).unwrap()
    }

    /// A standing route run several laps ahead (`Engine::preview_laps`), as JSON (`null` when
    /// the squad has none). `route_json` is the route being drawn, or `""` for the squad's own.
    pub fn preview_laps(&self, squad: u32, route_json: &str) -> String {
        let route: Option<Vec<u16>> = serde_json::from_str(route_json).ok();
        serde_json::to_string(&self.inner.preview_laps(squad, route.as_deref())).unwrap()
    }

    /// What an advance order on `tile` would do now (`Engine::preview_advance`), as JSON.
    pub fn preview_advance(&self, squad: u32, tile: u16) -> String {
        serde_json::to_string(&self.inner.preview_advance(squad, tile)).unwrap()
    }

    /// 本局套路（`Engine::routine`），JSON。
    pub fn routine(&self) -> String {
        serde_json::to_string(&self.inner.routine()).unwrap()
    }

    /// 词条（`Engine::glossary`），JSON。
    pub fn glossary(&self) -> String {
        serde_json::to_string(&self.inner.glossary()).unwrap()
    }

    /// 研究三选一每张牌对现在的队伍有什么影响（`Engine::research_impact`），JSON。
    pub fn research_impact(&self) -> String {
        serde_json::to_string(&self.inner.research_impact()).unwrap()
    }

    pub fn content() -> String {
        Engine::content_json()
    }

    pub fn balance() -> String {
        Engine::balance_json()
    }

    /// The resource table, as JSON (`Engine::resources_json`).
    pub fn resources() -> String {
        Engine::resources_json()
    }

    /// Parse-check a command without running it (lets the client validate saved macros).
    pub fn parse_command(json: &str) -> bool {
        serde_json::from_str::<Command>(json).is_ok()
    }
}
