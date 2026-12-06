//! 出图工具的计算部分：`node art/tools/render.mjs` 调它。
//! 标准输入：并好默认值的配方数组（JSON）；标准输出：每张图依次是宽、高（u32 小端）和 RGBA。

use artkit::files::{palette_text, part_files};
use artkit::{build_parts, parse_palette, render_rgba};
use std::io::{Read, Write};

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let recipes: Vec<serde_json::Value> =
        serde_json::from_str(&input).expect("标准输入要是配方数组");
    let ramps = parse_palette(&palette_text()).unwrap_or_else(|e| fail(&e));
    let parts = build_parts(&ramps, &part_files()).unwrap_or_else(|e| fail(&e));
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for r in &recipes {
        let (w, h, rgba) = render_rgba(r, &parts, &ramps).unwrap_or_else(|e| fail(&e));
        out.write_all(&(w as u32).to_le_bytes()).unwrap();
        out.write_all(&(h as u32).to_le_bytes()).unwrap();
        out.write_all(&rgba).unwrap();
    }
}

fn fail(e: &str) -> ! {
    eprintln!("{e}");
    std::process::exit(1);
}
