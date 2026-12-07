//! 引用契约（docs/ref-contract.md）：视图里凡是指向一样东西的地方，都给同一种结构 [`Ref`]；
//! 引擎写好的句子在 JSON 出口按提及切成段（[`json`]），客户端照段画元件。
//!
//! - 种类是数据层的封闭枚举 [`RefKind`]，每种有自己的打开方式（卡片 / 面板 / 镜头飞到格子）。
//! - [`get`] 按“种类 + 编号”拼一个引用：名字、图标、该种类要的最少附加信息（标签的族、街区的
//!   颜色、格子的坐标）。词条表（`client::glossary`）按同一个“种类 + 编号”查得到它的卡。
//! - 句子：`l10n::with_refs` 里渲染的文字带着提及的标记；[`json`] 把每个带标记的字符串换回
//!   纯文字，旁边加一个 `<字段>_segs`（分段表）。把各段的 `text` 拼起来就是原来的纯文字。

use crate::kernel::geom::Cell;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::data::refs::{Open, RefKind};
use crate::data::{board, content, Occasion, Res, Tag, TagFamily};
use crate::mech::state::GameState;
use crate::t;

/// 一个引用：指向一样东西。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ref {
    pub kind: RefKind,
    /// 种类里的编号（字符串；队员、街区、格子是数字的十进制写法）。
    pub id: String,
    /// 词条 id（`<种类>.<编号>`）：词条表的键，网页元件的 `data-term`。
    pub term: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    pub open: Open,
    /// 标签：族（牌子的颜色类别）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<TagFamily>,
    /// 街区：色板编号（`content.district_colors`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u16>,
    /// 格子：列、行（地图坐标，0 起）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xy: Option<(i32, i32)>,
    /// 反应：场合。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Occasion>,
}

impl Ref {
    fn bare(kind: RefKind, id: &str, name: String, icon: String) -> Ref {
        Ref {
            kind,
            id: id.to_string(),
            term: kind.term(id),
            name,
            icon,
            open: kind.open(),
            family: None,
            color: None,
            xy: None,
            at: None,
        }
    }
}

/// 反应的名字：战斗里的行没碰出过之前写“？？？”。
pub(crate) fn reaction_known(state: &GameState, r: &crate::data::ReactionDef) -> bool {
    r.row.occasion() != Occasion::Target || state.org.codex.get(&r.id).copied().unwrap_or(0) > 0
}

/// 标签的名字：反应牌跟着它的反应，没碰出过之前不露。
pub(crate) fn tag_name(state: &GameState, t: Tag) -> String {
    if let Some(p) = crate::l10n::hidden_plain("tag", t.id()) {
        p
    } else if t.is_card() && state.org.codex.get(t.id()).copied().unwrap_or(0) == 0 {
        t!("view.codex.unseen")
    } else {
        t.name()
    }
}

pub(crate) fn at_icon(at: Occasion) -> &'static str {
    match at {
        Occasion::Target => "trait-resonance",
        Occasion::Tile => "tile-city",
        Occasion::Adjacent => "map",
        Occasion::Stacked => "star",
        Occasion::Pass => "route",
        Occasion::Defend => "surge",
        Occasion::District => "map",
    }
}

fn l10n_name(kind: RefKind, id: &str) -> String {
    t!(&format!("{}.{id}.name", kind.id()))
}

/// 按“种类 + 编号”拼一个引用；这一局里没有这样东西时为 `None`。
pub fn resolve(state: &GameState, kind: RefKind, id: &str) -> Option<Ref> {
    find(Some(state), kind, id)
}

/// 内容里的东西，不看局面（标签、反应写本名）：视图里只拿得到定义的地方用。局面里的东西
/// （队员、小队、街区……）查不到，名字写编号。
pub fn of(kind: RefKind, id: impl std::fmt::Display) -> Ref {
    let id = id.to_string();
    find(None, kind, &id).unwrap_or_else(|| Ref::bare(kind, &id, id.clone(), String::new()))
}

fn find(state: Option<&GameState>, kind: RefKind, id: &str) -> Option<Ref> {
    let c = content();
    let num = || id.parse::<u32>().ok();
    let r = match kind {
        RefKind::Tag => {
            let t = Tag::named(id)?;
            let name = match state {
                Some(s) => tag_name(s, t),
                None => crate::l10n::hidden_plain("tag", id).unwrap_or_else(|| t.name()),
            };
            let mut r = Ref::bare(kind, id, name, t.def().icon.clone());
            r.family = Some(t.family());
            r
        }
        RefKind::Reaction => {
            let x = c.reaction(id)?;
            let at = x.row.occasion();
            let name = if let Some(p) = crate::l10n::hidden_plain("reaction", id) {
                p
            } else if state.is_none_or(|s| reaction_known(s, x)) {
                x.name.clone()
            } else {
                t!("view.codex.unseen")
            };
            let mut r = Ref::bare(kind, id, name, at_icon(at).to_string());
            r.at = Some(at);
            r
        }
        RefKind::Facility => {
            let f = c.facility(id)?;
            Ref::bare(kind, id, f.name.clone(), f.icon.clone())
        }
        RefKind::Kin => {
            let k = c.kin(id)?;
            Ref::bare(kind, id, k.name.clone(), k.icon.clone())
        }
        RefKind::Enemy => {
            let e = c.enemies.get(id)?;
            Ref::bare(kind, id, e.name.clone(), e.icon.clone())
        }
        RefKind::Doctrine => {
            let d = c.doctrine(id)?;
            Ref::bare(kind, id, d.name.clone(), d.icon.clone())
        }
        RefKind::Res => {
            let x = Res::named(id)?;
            Ref::bare(kind, id, x.name(), x.def().icon.clone())
        }
        RefKind::Op => {
            let (st, n) = (state?, num()?);
            // 出门做任务的人放在一边，不在名册上，名字也要认得（小地图上点队员看详情）。
            let op = st.op(n).or_else(|| {
                let e = st.cycle.errand.as_ref()?;
                let aside = st.cycle.aside(e.holds, &e.party).0;
                aside.into_iter().find(|o| o.id.0 == n)
            })?;
            let icon = c
                .classes
                .get(op.class())
                .map(|x| x.icon.clone())
                .unwrap_or_default();
            Ref::bare(kind, id, op.persona().name.render(), icon)
        }
        RefKind::Candidate => {
            let cy = &state?.cycle;
            let cand = cy.candidate(num()?)?;
            let op = cy.candidate_op(cand);
            let icon = c
                .classes
                .get(op.class())
                .map(|x| x.icon.clone())
                .unwrap_or_default();
            Ref::bare(kind, id, op.persona().name.render(), icon)
        }
        RefKind::Squad => {
            let s = state?.cycle.squad(num()?)?;
            Ref::bare(kind, id, s.name.render(), "squad".to_string())
        }
        RefKind::District => {
            let d = state?.cycle.district_opt(id.parse::<u16>().ok()?)?;
            let mut r = Ref::bare(kind, id, d.name.render(), String::new());
            r.color = Some(d.color);
            r
        }
        RefKind::Tile => {
            let i = id.parse::<Cell>().ok()?;
            if i as usize >= board::tiles() {
                return None;
            }
            let mut r = Ref::bare(kind, id, board::label(i), String::new());
            r.xy = Some(board::xy(i));
            r
        }
        RefKind::Equip => {
            let e = c.equip(id)?;
            Ref::bare(kind, id, e.name.clone(), e.icon.clone())
        }
        RefKind::Trait => {
            let x = c.traits.get(id)?;
            Ref::bare(kind, id, x.name.clone(), x.icon.clone())
        }
        RefKind::Skill => {
            let x = c.skills.get(id)?;
            Ref::bare(kind, id, x.name.clone(), x.icon.clone())
        }
        RefKind::Class => {
            let x = c.classes.get(id)?;
            Ref::bare(kind, id, x.name.clone(), x.icon.clone())
        }
        RefKind::Profession => {
            let x = c.profession(id)?;
            Ref::bare(kind, id, x.name.clone(), x.icon.clone())
        }
        RefKind::Policy => {
            let x = c.policy(id)?;
            Ref::bare(kind, id, x.name.clone(), "policy".to_string())
        }
        RefKind::Special => {
            let x = c.special(id)?;
            let icon = c
                .classes
                .get(&x.class)
                .map(|k| k.icon.clone())
                .unwrap_or_default();
            Ref::bare(kind, id, x.name.clone(), icon)
        }
        RefKind::Rule => {
            let x = c.rule(id)?;
            Ref::bare(kind, id, x.name.clone(), x.icon.clone())
        }
        RefKind::Task => {
            let x = c.tasks.iter().find(|x| x.id == id)?;
            Ref::bare(kind, id, x.name.clone(), String::new())
        }
        RefKind::Armory => {
            let x = c.armory_track(id)?;
            Ref::bare(kind, id, x.name.clone(), x.icon.clone())
        }
        RefKind::Modifier => {
            let x = c.modifier(id)?;
            Ref::bare(kind, id, x.name.clone(), String::new())
        }
        RefKind::Department => {
            let x = c.departments.get(id)?;
            Ref::bare(kind, id, x.name.clone(), String::new())
        }
        RefKind::Unlock => {
            let x = c.unlocks.get(id)?;
            Ref::bare(kind, id, x.name.clone(), String::new())
        }
        RefKind::Map => {
            c.maps.iter().find(|m| m.id == id)?;
            Ref::bare(kind, id, l10n_name(kind, id), "map".to_string())
        }
        RefKind::Mission => {
            let x = c.mission(id)?;
            Ref::bare(kind, id, x.name.clone(), "route".to_string())
        }
        RefKind::Rift => {
            let x = c.rift_kind(id)?;
            Ref::bare(kind, id, x.name.clone(), x.icon.clone())
        }
        RefKind::Word => {
            let icon = crate::client::glossary::word_icon(id)?;
            Ref::bare(
                kind,
                id,
                t!(&format!("glossary.word.{id}.name")),
                icon.to_string(),
            )
        }
        RefKind::At => {
            let at = Occasion::ALL
                .into_iter()
                .find(|a| crate::client::glossary::at_id(*a) == id)?;
            Ref::bare(
                kind,
                id,
                crate::client::glossary::at_name(at),
                at_icon(at).to_string(),
            )
        }
        RefKind::Family => {
            let f = [TagFamily::State, TagFamily::Reaction, TagFamily::Origin]
                .into_iter()
                .find(|f| crate::client::glossary::family_id(*f) == id)?;
            let mut r = Ref::bare(
                kind,
                id,
                t!(&format!("glossary.family.{id}.name")),
                String::new(),
            );
            r.family = Some(f);
            r
        }
    };
    Some(r)
}

/// 一种定义的引用，种类按它的类别标签认（装备、职业、敌人、设施、条令）；不是这几类的为 `None`。
pub fn of_def(def: &str) -> Option<Ref> {
    use crate::data::defs::cat;
    let d = content().def(def)?;
    let kind = [
        (cat::EQUIPMENT, RefKind::Equip),
        (cat::OPERATIVE, RefKind::Class),
        (cat::ENEMY, RefKind::Enemy),
        (cat::FACILITY, RefKind::Facility),
        (cat::DOCTRINE, RefKind::Doctrine),
    ]
    .into_iter()
    .find(|(tag, _)| d.has_tag(tag))?
    .1;
    Some(of(kind, def))
}

/// 视图里的引用：一定在的东西。万一查不到（内容和局面对不上），名字写编号，测试会拦。
pub fn get(state: &GameState, kind: RefKind, id: impl std::fmt::Display) -> Ref {
    let id = id.to_string();
    resolve(state, kind, &id).unwrap_or_else(|| Ref::bare(kind, &id, id.clone(), String::new()))
}

pub fn tag(state: &GameState, t: Tag) -> Ref {
    get(state, RefKind::Tag, t.id())
}

pub fn tile(state: &GameState, i: Cell) -> Ref {
    get(state, RefKind::Tile, i)
}

// ---------------------------------------------------------------- 句子的分段

/// 一段：纯文字，或提到了一样东西（`ref`）。一个句子的各段 `text` 拼起来就是它的纯文字。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Seg {
    pub text: String,
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    pub r: Option<Ref>,
}

/// 带标记的字符串切成段。查不到的提及当纯文字（`unresolved` 记下来，测试用）。
pub fn segs(state: &GameState, s: &str, unresolved: &mut Vec<String>) -> Vec<Seg> {
    crate::l10n::pieces(s)
        .into_iter()
        .map(|p| {
            let r = p.mention.as_ref().and_then(|(k, id)| {
                let r = RefKind::named(k).and_then(|k| resolve(state, k, id));
                if r.is_none() {
                    unresolved.push(format!("{k}.{id}"));
                }
                r
            });
            Seg { text: p.text, r }
        })
        .collect()
}

fn attach_member(state: &GameState, v: &mut Value, unresolved: &mut Vec<String>) -> Value {
    match v {
        Value::String(s) if crate::l10n::has_marks(s) => {
            let sg = segs(state, s, unresolved);
            *s = crate::l10n::plain(s);
            serde_json::to_value(sg).unwrap()
        }
        Value::Array(a) => {
            let out: Vec<_> = a
                .iter_mut()
                .map(|x| attach_member(state, x, unresolved))
                .collect();
            if out.iter().any(|x| !x.is_null()) {
                Value::Array(out)
            } else {
                Value::Null
            }
        }
        x => {
            attach(state, x, unresolved);
            Value::Null
        }
    }
}

/// JSON 里每个带标记的字符串换回纯文字，旁边加 `<键>_segs`：字符串字段给一份分段表，
/// 数组和元组给对齐的数组（没提到东西的那一项为 `null`）。
pub fn attach(state: &GameState, v: &mut Value, unresolved: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            let mut extra: Vec<(String, Value)> = Vec::new();
            for (k, x) in m.iter_mut() {
                let sg = attach_member(state, x, unresolved);
                if !sg.is_null() {
                    extra.push((format!("{k}_segs"), sg));
                }
            }
            for (k, x) in extra {
                m.insert(k, x);
            }
            if m.keys().any(|k| crate::l10n::has_marks(k)) {
                let old = std::mem::take(m);
                *m = old
                    .into_iter()
                    .map(|(k, x)| (crate::l10n::plain(&k), x))
                    .collect::<Map<String, Value>>();
            }
        }
        Value::Array(a) => {
            for y in a.iter_mut() {
                if let Value::String(s) = y {
                    if crate::l10n::has_marks(s) {
                        *s = crate::l10n::plain(s);
                    }
                } else {
                    attach(state, y, unresolved);
                }
            }
        }
        Value::String(s) => {
            if crate::l10n::has_marks(s) {
                *s = crate::l10n::plain(s);
            }
        }
        _ => {}
    }
}

/// JSON 出口：`f` 在 `with_refs` 里算（句子带提及的标记），再按 [`attach`] 换成纯文字 + 分段表。
pub fn json<T: Serialize>(state: &GameState, f: impl FnOnce() -> T) -> String {
    finish(state, &crate::l10n::with_refs(f))
}

/// 在 `with_refs` 里算好的值写成 JSON（见 [`json`]）。没有提及时原样写出。
pub fn finish<T: Serialize>(state: &GameState, v: &T) -> String {
    let s = crate::l10n::unhide(serde_json::to_string(v).unwrap());
    if !crate::l10n::has_marks(&s) {
        return s;
    }
    let mut val: Value = serde_json::from_str(&s).unwrap();
    attach(state, &mut val, &mut Vec::new());
    serde_json::to_string(&val).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::api::Engine;
    use crate::mech::intent::Command;
    use std::collections::{BTreeMap, BTreeSet};

    /// Every engine to check: each built-in scene, and a few random maps a few hours in.
    fn engines() -> Vec<(String, Engine)> {
        let now = 1_700_000_000;
        let mut v: Vec<(String, Engine)> = Engine::scene_names()
            .into_iter()
            .map(|n| (n.to_string(), Engine::scene(n, now, "test").unwrap()))
            .collect();
        for seed in [3u64, 11, 29] {
            let mut e = Engine::new(seed, now, "test");
            e.command(&Command::ChooseMap { index: 0 }).unwrap();
            e.advance(now + 6 * 3600);
            v.push((format!("random {seed}"), e));
        }
        v
    }

    #[test]
    fn entity_display_fields_use_refs_in_the_struct_and_json() {
        let mut engine = Engine::scene("chapter3_eve", 1_700_000_000, "test").unwrap();
        let j = engine.view_json();
        let plain = engine.view();
        let modern = checked_output(&engine, &j, plain);
        for group in ["operatives", "facilities"] {
            for entity in modern[group].as_array().unwrap() {
                for key in ["name", "icon"] {
                    assert!(entity.get(key).is_none(), "{group}.{key}");
                    assert!(entity["ref"][key].is_string(), "{group}.ref.{key}");
                }
            }
        }
        for op in modern["operatives"].as_array().unwrap() {
            assert!(op.get("class_name").is_none());
            assert!(op["class_ref"]["name"].is_string());
            for group in ["traits", "skills"] {
                for entity in op[group].as_array().into_iter().flatten() {
                    assert!(entity.get("name").is_none());
                    assert!(entity.get("icon").is_none());
                    assert!(entity["ref"]["name"].is_string());
                }
            }
        }
    }

    #[test]
    fn tile_usage_and_former_plot_keep_non_entity_states() {
        let tile = |scene, label| {
            let mut engine = Engine::scene(scene, 1_700_000_000, "test").unwrap();
            let view: Value = serde_json::from_str(&engine.view_json()).unwrap();
            let tile = view["tiles"]
                .as_array()
                .unwrap()
                .iter()
                .find(|tile| tile["ref"]["name"] == label)
                .unwrap();
            assert!(tile.get("usage").is_none());
            assert!(tile.get("former").is_none());
            assert!(tile.get("label").is_none());
            tile.clone()
        };
        let former_home = tile("chapter3_eve", "F8");
        assert_eq!(former_home["former_housing"], true);
        assert!(former_home.get("former_ref").is_none());
        let workshop = tile("chapter3_eve", "F9");
        assert_eq!(workshop["usage_ref"]["id"], "workshop");
        assert!(workshop.get("usage_state").is_none());

        let mut engine = Engine::scene("tide_entry", 1_700_000_000, "test").unwrap();
        let view: Value = serde_json::from_str(&engine.view_json()).unwrap();
        for state in ["housing", "none"] {
            assert!(view["tiles"]
                .as_array()
                .unwrap()
                .iter()
                .any(|tile| tile["usage_state"] == state && tile.get("usage_ref").is_none()));
        }
    }

    fn join(s: &Value) -> String {
        s.as_array()
            .unwrap()
            .iter()
            .map(|p| p["text"].as_str().unwrap().to_string())
            .collect()
    }

    fn check_segs(text: &Value, parts: &Value, at: &str, bad: &mut Vec<String>, n: &mut usize) {
        match (text, parts) {
            (_, Value::Null) => {}
            (Value::String(s), p) => {
                *n += 1;
                if join(p) != *s {
                    bad.push(format!("{at}: {} != {s}", join(p)));
                }
            }
            (Value::Array(a), Value::Array(b)) => {
                assert_eq!(a.len(), b.len(), "{at}");
                for (s, p) in a.iter().zip(b) {
                    check_segs(s, p, at, bad, n);
                }
            }
            _ => bad.push(format!("{at}: segments beside no text")),
        }
    }

    /// Walks a JSON read-out: every reference (an object with `kind`, `term` and `open`), and
    /// every `<key>_segs` next to the plain text it cuts.
    fn walk(
        v: &Value,
        at: &str,
        refs: &mut BTreeSet<String>,
        bad: &mut Vec<String>,
        segs: &mut usize,
    ) {
        match v {
            Value::Object(m) => {
                if m.contains_key("kind") && m.contains_key("term") && m.contains_key("open") {
                    refs.insert(m["term"].as_str().unwrap().to_string());
                }
                for (k, x) in m {
                    if let Some(base) = k.strip_suffix("_segs") {
                        check_segs(&m[base], x, &format!("{at}.{k}"), bad, segs);
                    }
                    walk(x, &format!("{at}.{k}"), refs, bad, segs);
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, &format!("{at}[{i}]"), refs, bad, segs);
                }
            }
            Value::String(s) => assert!(!crate::l10n::has_marks(s), "{at}: a mark left in {s:?}"),
            _ => {}
        }
    }

    /// The texts of a read-out, leaving out the reference and segment fields.
    fn texts(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    let extra = k == "ref"
                        || k.ends_with("_segs")
                        || k.ends_with("_ref")
                        || k.ends_with("_refs");
                    if !extra {
                        texts(x, out);
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|x| texts(x, out)),
            Value::String(s) => out.push(s.clone()),
            _ => {}
        }
    }

    fn checked_output<T: Serialize>(e: &Engine, json: &str, plain: T) -> Value {
        let mut out: Value = serde_json::from_str(json).unwrap();
        let mut terms = BTreeSet::new();
        let mut bad = Vec::new();
        walk(&out, "", &mut terms, &mut bad, &mut 0);
        assert!(bad.is_empty(), "{bad:#?}");
        let glossary = e.glossary();
        for term in terms {
            assert!(glossary.get(&term).is_some(), "{term}");
        }
        fn strip(v: &mut Value) {
            match v {
                Value::Object(m) => {
                    m.retain(|k, _| !k.ends_with("_segs"));
                    m.values_mut().for_each(strip);
                }
                Value::Array(a) => a.iter_mut().for_each(strip),
                _ => {}
            }
        }
        let with_segs = out.clone();
        strip(&mut out);
        assert_eq!(out, serde_json::to_value(plain).unwrap());
        with_segs
    }

    fn has_segments(v: &Value, field: &str) -> bool {
        match v {
            Value::Object(m) => m.contains_key(field) || m.values().any(|v| has_segments(v, field)),
            Value::Array(a) => a.iter().any(|v| has_segments(v, field)),
            _ => false,
        }
    }

    #[test]
    fn tutorial_glossary_and_routine_sentences_have_segments() {
        // 家开局第四章（家没有收束，章末对话框跟旧教学关一起退役，#287）。
        let mut e = Engine::scene("chapter4_heart", 1_700_000_000, "test").unwrap();
        let j = e.view_json();
        let plain = e.view();
        let v = checked_output(&e, &j, plain);
        assert!(v["hint"]["text_segs"].is_array());
        let g = checked_output(&e, &e.glossary_json(), e.glossary());
        // 联动的“还缺：带某标签的”带引用；第四章时教学的反应都凑得出了，拿开局的看。
        // 用不藏名字的旧四章：藏名字的家开局（#267）在 JSON 出口才把描述里的名字换成白话，
        // 和不过出口的 `glossary()` 对不上是有意的。
        let early = Engine::new_map(0, 1_700_000_000, "test", "home").unwrap();
        let ge = checked_output(&early, &early.glossary_json(), early.glossary());
        assert!(has_segments(&ge["terms"], "verdict_segs"));
        assert!(has_segments(&g["terms"], "line_segs"));
        assert!(has_segments(&g["tiles"], "line_segs"));
        let r = checked_output(&e, &e.json(Engine::routine), e.routine());
        assert!(has_segments(&r, "grouped_segs"));
        assert!(has_segments(&r, "label_segs"));
    }

    #[test]
    fn previews_command_errors_and_trust_tuples_have_segments() {
        let mut e = Engine::scene("research_pick", 1_700_000_000, "test").unwrap();
        let impact = checked_output(&e, &e.json(Engine::research_impact), e.research_impact());
        assert!(has_segments(&impact["offers"], "text_segs"));

        let tile = board::all().find(|i| board::label(*i) == "H9").unwrap();
        e.state.cycle.tile_mut(tile).warden = 0;
        let j = e.view_json();
        let plain = e.view();
        let view = checked_output(&e, &j, plain);
        assert!(has_segments(&view["districts"], "trust_factors_segs"));
        let cmd = Command::StoreBuilding { tile };
        let err = e.command(&cmd).unwrap_err();
        let input = serde_json::to_string(&cmd).unwrap();
        let j = e.command_json(&input);
        let ack = checked_output(&e, &j, serde_json::json!({"ok": false, "error": err}));
        assert_eq!(ack["error_segs"][0]["ref"]["term"], format!("tile.{tile}"));

        let tile = board::all().find(|i| board::label(*i) == "G8").unwrap();
        let cmd = Command::Build {
            tile,
            facility: Some("scrapyard".into()),
        };
        let input = serde_json::to_string(&cmd).unwrap();
        let j = e.dry_run_json(&input);
        let plain = e.dry_run(&cmd);
        let dry = checked_output(&e, &j, plain);
        assert!(has_segments(&dry["deltas"], "label_segs"));
        let mut plain = Engine::from_state(e.state.clone());
        plain.command(&cmd).unwrap();
        let ack: Value = serde_json::from_str(&e.command_json(&input)).unwrap();
        assert_eq!(ack, serde_json::json!({"ok": true}));
        assert_eq!(e.save(), plain.save());
    }

    /// The kinds of the references in a refused command's `error_segs`, in order.
    fn refused_refs(e: &mut Engine, cmd: &Command) -> Vec<String> {
        let err = e.command(cmd).unwrap_err();
        let j = e.command_json(&serde_json::to_string(cmd).unwrap());
        let ack = checked_output(e, &j, serde_json::json!({"ok": false, "error": err}));
        ack["error_segs"]
            .as_array()
            .map(|a| {
                let kinds = a.iter().filter_map(|s| s["ref"]["kind"].as_str());
                kinds.map(str::to_string).collect()
            })
            .unwrap_or_default()
    }

    /// 被拒的理由里提到的队员、小队、职业都带引用（issue 23）：在外的人不能驻守，街区的某个职业
    /// 在岗不够带不出新人。
    #[test]
    fn refusals_name_people_squads_and_professions_with_references() {
        let mut e = Engine::scene("squad_swap", 1_700_000_000, "test").unwrap();
        let squad = e.state.cycle.squad_at(0).id;
        let op = e.state.cycle.members(squad).next().unwrap();
        let tile = board::all().find(|i| e.state.cycle.is_owned(*i)).unwrap();
        let garrison = Command::Garrison {
            op,
            tile: Some(tile),
        };
        assert_eq!(refused_refs(&mut e, &garrison), ["op", "squad"]);

        let mut e = Engine::scene("midgame", 1_700_000_000, "test").unwrap();
        e.state.org.cycles = 1;
        let calc = crate::mech::economy::calc(&e.state);
        let (district, profession) = calc
            .districts
            .iter()
            .filter(|d| d.owned > 0)
            .find_map(|d| {
                let short = crate::data::content()
                    .professions
                    .iter()
                    .find(|p| !crate::mech::economy::customize_enough(d, &p.id))?;
                Some((d.id, short.id.clone()))
            })
            .expect("a profession short of workers somewhere");
        let customize = Command::Customize {
            district,
            profession,
            class: None,
            lock: None,
            rarity: None,
        };
        assert_eq!(refused_refs(&mut e, &customize), ["profession"]);
    }

    #[test]
    fn session_observation_has_segments_but_plain_board_is_unchanged() {
        use crate::client::textui::{self, session};

        let dir = std::env::temp_dir().join(format!("idle-ref-session-{}", std::process::id()));
        let opts = textui::Options::default();
        let setup = session::Setup {
            hours: opts.hours,
            ..session::Setup::default()
        };
        let obs = session::create(&dir, &setup).unwrap();
        let save = std::fs::read_to_string(dir.join(session::SAVE)).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        let mut e = Engine::load(save.trim()).unwrap();
        let plain_board = textui::board(&mut e, textui::T0 - 1, &opts);
        assert!(obs.text.starts_with(&plain_board));
        let json = serde_json::to_string(&obs).unwrap();
        let decoded: session::Observation = serde_json::from_str(&json).unwrap();
        assert_eq!(obs.text_segs, decoded.text_segs);
        let mut plain = obs;
        plain.text_segs = None;
        let out = checked_output(&e, &json, plain);
        assert!(out["text_segs"].is_array());
    }

    #[test]
    fn board_depot_mentions_the_stored_facility() {
        use crate::client::textui;

        // Chapter three's west with a market and the planning the tutorial no longer opens.
        let mut scene: serde_json::Value =
            serde_json::from_str(include_str!("../../scenes/chapter3_eve.json")).unwrap();
        scene["build"]["G9"] = "market".into();
        scene["unlock"] = serde_json::json!(["layout"]);
        let mut e = Engine::scene_from_json(&scene.to_string(), textui::T0, "test").unwrap();
        let tile = board::all().find(|i| board::label(*i) == "G9").unwrap();
        e.command(&Command::StoreBuilding { tile }).unwrap();
        let opts = textui::Options::default();
        let plain = textui::board(&mut e, textui::T0 - 1, &opts);
        let marked = crate::l10n::with_refs(|| textui::board(&mut e, textui::T0 - 1, &opts));
        assert_eq!(crate::l10n::plain(&marked), plain);
        let depot = t!(
            "cli.board.depot",
            list = crate::l10n::name("facility", "market").render()
        );
        let row = marked
            .lines()
            .find(|line| crate::l10n::plain(line) == depot)
            .unwrap();
        assert!(segs(&e.state, row, &mut Vec::new()).iter().any(|seg| seg
            .r
            .as_ref()
            .is_some_and(|r| r.term == RefKind::Facility.term("market"))));
    }

    /// (a) Every reference in the view, the glossary and the kept battle reports is a card of
    /// the glossary; every mention in a sentence resolves. (c) A sentence's segments join back
    /// into its plain text, and the JSON read-out's texts are the plain view's word for word.
    #[test]
    fn every_reference_has_a_card_and_segments_join_back() {
        let mut total_refs = 0;
        let mut total_segs = 0;
        for (name, mut e) in engines() {
            let plain = serde_json::to_value(e.view()).unwrap();
            let val: Value = serde_json::from_str(&e.view_json()).unwrap();
            let mut refs = BTreeSet::new();
            let mut bad = Vec::new();
            let mut segs = 0;
            walk(&val, "view", &mut refs, &mut bad, &mut segs);
            let (mut a, mut b) = (Vec::new(), Vec::new());
            texts(&plain, &mut a);
            texts(&val, &mut b);
            a.sort();
            b.sort();
            assert_eq!(
                a, b,
                "{name}: the JSON view's texts differ from the plain view's"
            );
            let g = crate::client::glossary::glossary(&e.state);
            let gj: Value = serde_json::from_str(&e.glossary_json()).unwrap();
            walk(&gj, "glossary", &mut refs, &mut bad, &mut segs);
            let ids: Vec<u32> = e.state.reports.iter().map(|(i, _)| *i).collect();
            for id in ids {
                let r: Value = serde_json::from_str(&e.report_json(id)).unwrap();
                walk(&r, &format!("report {id}"), &mut refs, &mut bad, &mut segs);
            }
            let mut unresolved = Vec::new();
            let marked = crate::l10n::with_refs(|| e.view());
            let s = serde_json::to_string(&marked).unwrap();
            for p in crate::l10n::pieces(&s) {
                if let Some((k, id)) = p.mention {
                    if RefKind::named(&k)
                        .and_then(|k| resolve(&e.state, k, &id))
                        .is_none()
                    {
                        unresolved.push(format!("{k}.{id}"));
                    }
                }
            }
            assert!(
                unresolved.is_empty(),
                "{name}: mentions with no thing: {unresolved:?}"
            );
            assert!(bad.is_empty(), "{name}: {bad:#?}");
            let missing: Vec<&String> = refs.iter().filter(|t| g.get(t).is_none()).collect();
            assert!(
                missing.is_empty(),
                "{name}: references with no card: {missing:?}"
            );
            total_refs += refs.len();
            total_segs += segs;
        }
        assert!(total_refs > 100, "{total_refs}");
        assert!(total_segs > 20, "{total_segs}");
    }

    /// (b) Within a kind of content, no two cards share a name (cards not yet found read
    /// “？？？” and do not count). Names shared across kinds are listed (run with
    /// `--nocapture`): whether to rename them is the designer's call (docs/ref-contract.md).
    #[test]
    fn names_are_unique_within_a_kind() {
        let e = Engine::scene("midgame", 1_700_000_000, "test").unwrap();
        let g = crate::client::glossary::glossary(&e.state);
        let unseen = t!("view.codex.unseen");
        let mut by_kind: BTreeMap<(RefKind, &str), Vec<&str>> = BTreeMap::new();
        let mut by_name: BTreeMap<&str, BTreeSet<RefKind>> = BTreeMap::new();
        for x in g.all() {
            // Things of the game itself (operatives, squads, tiles…) may share a name; their
            // id tells them apart.
            if x.open != Open::Card || x.name == unseen {
                continue;
            }
            by_kind.entry((x.kind, &x.name)).or_default().push(&x.id);
            by_name.entry(&x.name).or_default().insert(x.kind);
        }
        let twice: Vec<String> = by_kind
            .iter()
            .filter(|(_, ids)| ids.len() > 1)
            .map(|((k, n), ids)| format!("{}「{n}」: {ids:?}", k.id()))
            .collect();
        assert!(
            twice.is_empty(),
            "names repeat within a kind:\n{}",
            twice.join("\n")
        );
        let across: Vec<String> = by_name
            .iter()
            .filter(|(_, ks)| ks.len() > 1)
            .map(|(n, ks)| {
                format!(
                    "「{n}」: {}",
                    ks.iter().map(|k| k.id()).collect::<Vec<_>>().join(", ")
                )
            })
            .collect();
        eprintln!(
            "names shared across kinds ({}):\n{}",
            across.len(),
            across.join("\n")
        );
    }

    /// The text client asks by kind and id; a name shared across kinds lists every kind.
    #[test]
    fn the_text_client_looks_up_by_kind_and_id() {
        let mut e = Engine::scene("midgame", 1_700_000_000, "test").unwrap();
        let g = crate::client::glossary::glossary(&e.state);
        for k in RefKind::ALL {
            let Some(x) = g.all().find(|x| x.kind == k) else {
                continue;
            };
            let id = x.id.split_once('.').unwrap().1;
            let out = crate::client::textui::term(&mut e, &format!("{} {id}", k.id()));
            assert!(out.contains(&x.name), "{k:?} {id}: {out}");
            let j: Value = serde_json::from_str(&crate::client::textui::term_json(
                &mut e,
                &format!("{}.{id}", k.id()),
            ))
            .unwrap();
            assert_eq!(j[0]["ref"]["term"], x.id.as_str(), "{k:?}");
        }
        // A name two kinds share answers with both.
        let mut seen: BTreeMap<&str, BTreeSet<RefKind>> = BTreeMap::new();
        for x in g.all().filter(|x| x.open == Open::Card) {
            seen.entry(&x.name).or_default().insert(x.kind);
        }
        if let Some((name, kinds)) = seen.iter().find(|(_, k)| k.len() > 1) {
            let out = crate::client::textui::term(&mut e, name);
            for k in kinds {
                assert!(out.contains(&format!("{}.", k.id())), "{name}: {out}");
            }
        }
    }

    /// Marks survive nesting and joining, and leave the text as it was.
    #[test]
    fn pieces_join_back_into_the_plain_text() {
        let s = crate::l10n::with_refs(|| {
            let a = RefKind::Tile.mark(7, "A8");
            let b = RefKind::Tag.mark("shock", "X");
            format!("{a}+〔{b}〕+[{b}]")
        });
        assert!(crate::l10n::has_marks(&s));
        let p = crate::l10n::pieces(&s);
        let joined: String = p.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(joined, crate::l10n::plain(&s));
        assert_eq!(joined, "A8+〔X〕+[X]");
        assert_eq!(p[0].mention, Some(("tile".into(), "7".into())));
        assert_eq!(p[2].text, "〔X〕");
        // Outside `with_refs` nothing is marked.
        assert_eq!(RefKind::Tile.mark(7, "A8"), "A8");
    }
}
