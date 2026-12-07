//! wasm-bindgen surface for the web client. Thin: every method forwards to [`crate::client::api::Engine`]
//! and speaks JSON strings. Times cross the boundary as `f64` seconds (JS numbers), not BigInt.

use crate::client::api::Engine;
use crate::kernel::geom::Cell;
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

    /// The view without waiting for a new forecast (#354, `Engine::view_json_quick`): it may carry
    /// the last forecast and `tide_pending`; then call `tide_work` from frame to frame.
    pub fn view_quick(&mut self) -> String {
        self.inner.view_json_quick()
    }

    /// Play the pending forecast on by at most `secs` game seconds; true once it is done
    /// (`Engine::tide_work`).
    pub fn tide_work(&mut self, secs: f64) -> bool {
        self.inner.tide_work(secs as i64)
    }

    pub fn report(&self, id: u32) -> String {
        self.inner.report_json(id)
    }

    /// The diagnosis behind report `id`, kept with its event after the replay is gone.
    pub fn report_diagnosis(&self, id: u32) -> String {
        self.inner.report_diagnosis_json(id)
    }

    pub fn trip_battle(&self, squad: u32, tile: Cell) -> String {
        self.inner.json(|e| e.trip_battle(squad, tile))
    }

    pub fn garrison_options(&self, tile: Cell) -> String {
        self.inner.json(|e| e.garrison_options(tile))
    }

    /// `op`: -1 = current setup, 0 = nobody, otherwise an operative id.
    pub fn preview_surge(&self, tile: Cell, op: i32) -> String {
        let choice = match op {
            -1 => None,
            0 => Some(None),
            id => Some(Some(id as u32)),
        };
        self.inner.json(|e| e.preview_surge(tile, choice))
    }

    /// 出击预演 (`Engine::preview_sortie`), as JSON. `anchors_json` is the anchors as a JSON
    /// array of tile indices.
    pub fn preview_sortie(&self, squad: u32, anchors_json: &str, repeat: bool) -> String {
        let anchors: Vec<Cell> = serde_json::from_str(anchors_json).unwrap_or_default();
        self.inner
            .json(|e| e.preview_sortie(squad, &anchors, repeat))
    }

    /// 小地图走路预演 (`Engine::preview_walk`), as JSON.
    pub fn preview_walk(&self, cell: Cell) -> String {
        self.inner.json(|e| e.preview_walk(cell))
    }

    /// 小地图原地等一回合会打的仗的战报 (`Engine::wait_fights`), as JSON.
    pub fn wait_fights(&self) -> String {
        self.inner.json(|e| e.wait_fights())
    }

    /// 小地图走一趟路上每一仗的战报 (`Engine::walk_fights`), as JSON.
    pub fn walk_fights(&self, cell: Cell) -> String {
        self.inner.json(|e| e.walk_fights(cell))
    }

    /// 小地图走一趟以后的样子 (`Engine::walk_after`), as JSON (`null` when it cannot go).
    pub fn walk_after(&self, cell: Cell) -> String {
        self.inner.json(|e| e.walk_after(cell))
    }

    /// 本局套路（`Engine::routine`），JSON。
    pub fn routine(&self) -> String {
        self.inner.json(|e| e.routine())
    }

    /// 词条（`Engine::glossary`），JSON。
    pub fn glossary(&self) -> String {
        self.inner.glossary_json()
    }

    /// 研究三选一每张牌对现在的队伍有什么影响（`Engine::research_impact`），JSON。
    pub fn research_impact(&self) -> String {
        self.inner.json(|e| e.research_impact())
    }

    /// 角色定义的人物页（`Engine::character_json`）。
    pub fn character(def: &str) -> String {
        Engine::character_json(def)
    }

    pub fn content() -> String {
        Engine::content_json()
    }

    /// The map a new game's home starts on (`start.json` `home_map`).
    pub fn home_map() -> String {
        crate::data::start::start().home_map.clone()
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
