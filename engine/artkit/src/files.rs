//! 本机读 `art/` 下的文件（出图工具和测试用；网页不用这个）。

use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// 仓库里的 `art/`。
/// 美术目录：默认是仓库的 `art/`；环境变量 `ART_DIR` 可以指到别处（试新部件、对照别的出图）。
pub fn art_dir() -> PathBuf {
    match std::env::var_os("ART_DIR") {
        Some(d) => PathBuf::from(d),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../art"),
    }
}

pub fn palette_text() -> String {
    fs::read_to_string(art_dir().join("palette.txt")).expect("读不到 art/palette.txt")
}

/// `art/parts/<套>/<部件>.json`，键是“套/部件”。
pub fn part_files() -> Map<String, Value> {
    let mut files = Map::new();
    let dir = art_dir().join("parts");
    let mut rigs: Vec<_> = fs::read_dir(&dir)
        .expect("读不到 art/parts")
        .flatten()
        .filter(|e| e.path().is_dir())
        .collect();
    rigs.sort_by_key(|e| e.file_name());
    for rig in rigs {
        let mut names: Vec<_> = fs::read_dir(rig.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".json"))
            .collect();
        names.sort();
        for n in names {
            let text = fs::read_to_string(rig.path().join(&n)).unwrap();
            let v: Value = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("{}/{n}: {e}", rig.file_name().to_string_lossy()));
            files.insert(
                format!(
                    "{}/{}",
                    rig.file_name().to_string_lossy(),
                    &n[..n.len() - 5]
                ),
                v,
            );
        }
    }
    files
}

/// 一组配方（`art/recipes/<组>.json`），组的默认值已经并进每个配方。
pub fn recipes(group: &str) -> Vec<Value> {
    let text = fs::read_to_string(art_dir().join("recipes").join(format!("{group}.json"))).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let defaults = v
        .get("defaults")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| merge(&defaults, r))
        .collect()
}

/// 组名（`art/recipes/*.json` 去掉扩展名），按字母排。
pub fn groups() -> Vec<String> {
    let mut g: Vec<String> = fs::read_dir(art_dir().join("recipes"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".json"))
        .map(|n| n[..n.len() - 5].to_string())
        .collect();
    g.sort();
    g
}

pub fn merge(defaults: &Map<String, Value>, r: &Value) -> Value {
    let mut m = defaults.clone();
    for (k, v) in r.as_object().unwrap() {
        m.insert(k.clone(), v.clone());
    }
    Value::Object(m)
}
