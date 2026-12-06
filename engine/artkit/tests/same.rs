//! 出图和预出的图逐像素一样：每个配方现算一遍，和 `art/out/` 里提交的 PNG 对照。
//! 有意改了部件、色板或画法，就重出图（`node art/tools/render.mjs`）并提交，这里跟着过。

use artkit::files::{art_dir, groups, palette_text, part_files, recipes};
use artkit::{build_parts, parse_palette, render_rgba};
use std::path::PathBuf;

/// 读 `art/tools/render.mjs` 写的 PNG（RGBA、不分行滤波）。
fn read_png(path: &PathBuf) -> (usize, usize, Vec<u8>) {
    let b = std::fs::read(path).unwrap();
    let (mut w, mut h, mut idat) = (0, 0, Vec::new());
    let mut i = 8;
    while i + 8 <= b.len() {
        let len = u32::from_be_bytes(b[i..i + 4].try_into().unwrap()) as usize;
        let kind = &b[i + 4..i + 8];
        let data = &b[i + 8..i + 8 + len];
        match kind {
            b"IHDR" => {
                w = u32::from_be_bytes(data[0..4].try_into().unwrap()) as usize;
                h = u32::from_be_bytes(data[4..8].try_into().unwrap()) as usize;
                assert_eq!(&data[8..10], &[8, 6], "{}: 要 8 位 RGBA", path.display());
            }
            b"IDAT" => idat.extend_from_slice(data),
            _ => {}
        }
        i += 12 + len;
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat).unwrap();
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = &raw[y * (w * 4 + 1)..(y + 1) * (w * 4 + 1)];
        assert_eq!(row[0], 0, "{}: 不认识的行滤波", path.display());
        px.extend_from_slice(&row[1..]);
    }
    (w, h, px)
}

#[test]
fn every_committed_image_matches() {
    let ramps = parse_palette(&palette_text()).unwrap();
    let parts = build_parts(&ramps, &part_files()).unwrap();
    let out = art_dir().join("out");
    let (mut n, mut bad) = (0, Vec::new());
    for g in groups() {
        for r in recipes(&g) {
            let id = r["id"].as_str().unwrap();
            // 详情页大头像出到 portraits/ 下（art/README.md）
            let file = [
                out.join(&g).join(format!("{id}.png")),
                out.join("portraits").join(format!("{id}.png")),
            ]
            .into_iter()
            .find(|p| p.exists());
            let Some(file) = file else { continue };
            let (w, h, want) = read_png(&file);
            let (gw, gh, got) = render_rgba(&r, &parts, &ramps).unwrap();
            assert_eq!((gw, gh), (w, h), "{id}: 尺寸不对");
            let diff = (0..w * h)
                .filter(|k| got[k * 4..k * 4 + 4] != want[k * 4..k * 4 + 4])
                .count();
            if diff > 0 {
                bad.push(format!("{g}/{id}: {diff} 格不同"));
            }
            n += 1;
        }
    }
    assert!(n > 100, "只对照了 {n} 张，art/out 不全？");
    assert!(
        bad.is_empty(),
        "{} 张和预出的图不一样：\n{}",
        bad.len(),
        bad.join("\n")
    );
    eprintln!("{n} 张逐像素一致");
}
