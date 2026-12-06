//! 网页用的入口（`--features wasm`，wasm-bindgen 导出）。网页在后台线程里建一个 `Artist`，按配方出图。

use crate::{build_parts, parse_palette, render_rgba, Parts, Ramps};
use serde_json::Value;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Artist {
    ramps: Ramps,
    parts: Parts,
}

#[wasm_bindgen]
impl Artist {
    /// `palette`：palette.txt 的原文；`parts`：`{ "套/部件名": 部件 JSON, … }` 的 JSON 文本。
    #[wasm_bindgen(constructor)]
    pub fn new(palette: &str, parts: &str) -> Result<Artist, JsError> {
        let ramps = parse_palette(palette).map_err(|e| JsError::new(&e))?;
        let files: serde_json::Map<String, Value> =
            serde_json::from_str(parts).map_err(|e| JsError::new(&e.to_string()))?;
        let parts = build_parts(&ramps, &files).map_err(|e| JsError::new(&e))?;
        Ok(Artist { ramps, parts })
    }

    /// 出一张图。`recipe` 是并好默认值的配方 JSON。返回前 8 字节是宽、高（u32 小端），后面是 RGBA。
    pub fn render(&self, recipe: &str) -> Result<Vec<u8>, JsError> {
        let recipe: Value =
            serde_json::from_str(recipe).map_err(|e| JsError::new(&e.to_string()))?;
        let (w, h, rgba) =
            render_rgba(&recipe, &self.parts, &self.ramps).map_err(|e| JsError::new(&e))?;
        let mut out = Vec::with_capacity(8 + rgba.len());
        out.extend_from_slice(&(w as u32).to_le_bytes());
        out.extend_from_slice(&(h as u32).to_le_bytes());
        out.extend_from_slice(&rgba);
        Ok(out)
    }
}
