//! 网页类型的漂移检查（#171）：引擎导出的视图 JSON 里出现的每个字段，`web/src/types.ts` 里对应的
//! 接口都要声明过。拿每个调试场景和一局普通开局的视图，从 `View` 开始顺着 TS 声明往下走：碰到
//! 声明过的接口就比字段、再往里走；数组、`Record<…, X>`、可空的 `X | null` 拆开看里面；联合、
//! 字面量、内联对象这类不好对的就不往里查。网页自己多声明的字段（比如 `*_segs`）不算错。
//!
//! 只查“引擎多出来、网页不知道”的方向：这是会让网页悄悄丢信息的那种漂移。
use idle_engine::client::api::Engine;
use idle_engine::data::scene;
use idle_engine::mech::intent::Command;
use idle_engine::mech::scene::build_named;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const T0: i64 = 1_700_000_000;

/// `types.ts` 里每个接口：字段名 → 类型写法（多行的内联对象记成 `{`）。
type Decls = BTreeMap<String, BTreeMap<String, String>>;

fn decls() -> Decls {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/src/types.ts");
    let text = std::fs::read_to_string(&path).unwrap();
    let mut out = Decls::new();
    let mut current: Option<String> = None;
    let mut depth = 0i32;
    let mut in_doc = false;
    for raw in text.lines() {
        let line = raw.trim();
        if in_doc {
            in_doc = !line.contains("*/");
            continue;
        }
        if line.starts_with("/*") {
            in_doc = !line.contains("*/");
            continue;
        }
        let line = line.split(" //").next().unwrap().trim();
        if current.is_none() {
            if let Some(rest) = line.strip_prefix("export interface ") {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                assert!(
                    !rest.contains(" extends "),
                    "{name}: `extends` is not read by this test yet"
                );
                out.insert(name.clone(), BTreeMap::new());
                current = Some(name);
                depth = 1;
            }
            continue;
        }
        if depth == 1 {
            if let Some((field, ty)) = field_line(line) {
                out.get_mut(current.as_ref().unwrap())
                    .unwrap()
                    .insert(field, ty);
            }
        }
        depth += line.matches('{').count() as i32 - line.matches('}').count() as i32;
        if depth <= 0 {
            current = None;
        }
    }
    out
}

/// `name?: Type;` → (name, Type)。
fn field_line(line: &str) -> Option<(String, String)> {
    let (head, ty) = line.split_once(':')?;
    let name = head.trim_end_matches('?');
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    Some((
        name.to_string(),
        ty.trim().trim_end_matches(';').trim().to_string(),
    ))
}

/// 一个类型写法里顶层的 `|` 拆开（尖括号、花括号、圆括号里的不算）。
fn top_union(ty: &str) -> Vec<&str> {
    let (mut parts, mut depth, mut start) = (vec![], 0i32, 0);
    for (i, c) in ty.char_indices() {
        match c {
            '<' | '{' | '(' | '[' => depth += 1,
            '>' | '}' | ')' | ']' => depth -= 1,
            '|' if depth == 0 => {
                parts.push(ty[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(ty[start..].trim());
    parts.into_iter().filter(|p| !p.is_empty()).collect()
}

struct Walk<'a> {
    decls: &'a Decls,
    /// "接口.字段" → 第一次看到它的路径。
    missing: BTreeMap<String, String>,
    /// 实际对上过的接口。
    seen: BTreeSet<String>,
}

impl Walk<'_> {
    fn value(&mut self, v: &Value, ty: &str, path: &str) {
        let parts: Vec<&str> = top_union(ty)
            .into_iter()
            .filter(|p| *p != "null" && *p != "undefined")
            .collect();
        let [ty] = parts[..] else { return };
        if let Some(inner) = ty.strip_suffix("[]") {
            if let Value::Array(items) = v {
                for (i, item) in items.iter().enumerate() {
                    self.value(item, inner, &format!("{path}[{i}]"));
                }
            }
        } else if let Some(inner) = ty.strip_prefix("Array<").and_then(|t| t.strip_suffix('>')) {
            self.value(v, &format!("{inner}[]"), path);
        } else if let Some(inner) = ty.strip_prefix("Record<").and_then(|t| t.strip_suffix('>')) {
            let Some((_, val)) = inner.split_once(',') else {
                return;
            };
            if let Value::Object(map) = v {
                for (k, item) in map {
                    self.value(item, val.trim(), &format!("{path}.{k}"));
                }
            }
        } else if let Some(fields) = self.decls.get(ty) {
            let Value::Object(map) = v else { return };
            self.seen.insert(ty.to_string());
            for (k, item) in map {
                match fields.get(k) {
                    Some(fty) => {
                        let fty = fty.clone();
                        self.value(item, &fty, &format!("{path}.{k}"));
                    }
                    None => {
                        self.missing
                            .entry(format!("{ty}.{k}"))
                            .or_insert_with(|| path.to_string());
                    }
                }
            }
        }
    }
}

fn views() -> Vec<(String, Value)> {
    let mut out = vec![];
    for name in scene::names() {
        let state = build_named(name, T0, "test").unwrap_or_else(|e| panic!("scene {name}: {e}"));
        let mut e = Engine::from_state(state);
        out.push((
            name.to_string(),
            serde_json::from_str(&e.view_json()).unwrap(),
        ));
    }
    // 一局普通开局：选图前、选图后推几个小时（`examples/dump_view.rs` 的那一局）。
    let mut e = Engine::new(42, T0, "test");
    out.push((
        "choosing_map".into(),
        serde_json::from_str(&e.view_json()).unwrap(),
    ));
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    e.advance(T0 + 3 * 3600);
    out.push((
        "opening".into(),
        serde_json::from_str(&e.view_json()).unwrap(),
    ));
    out
}

#[test]
fn every_view_field_the_engine_sends_is_declared_on_the_web() {
    let decls = decls();
    assert!(
        decls.contains_key("View")
            && decls.contains_key("TileView")
            && decls.contains_key("SquadView")
    );
    let mut walk = Walk {
        decls: &decls,
        missing: BTreeMap::new(),
        seen: BTreeSet::new(),
    };
    for (name, v) in views() {
        walk.value(&v, "View", &name);
    }
    // 走得到才有意义：这几个接口必须真的对上过。
    for must in [
        "View",
        "TileView",
        "SquadView",
        "OpView",
        "TripView",
        "DistrictView",
    ] {
        assert!(
            walk.seen.contains(must),
            "{must} was never reached; the walk lost its way"
        );
    }
    let lines: Vec<String> = walk
        .missing
        .iter()
        .map(|(field, at)| format!("  {field}（例如 {at}）"))
        .collect();
    assert!(
        lines.is_empty(),
        "引擎视图里有 web/src/types.ts 没声明的字段，在对应接口里补上：\n{}",
        lines.join("\n")
    );
}
