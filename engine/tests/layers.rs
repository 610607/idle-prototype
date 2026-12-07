//! The engine's layers only reach downwards (src/lib.rs, docs/architecture.md):
//! l10n → kernel → data → rules → mech → client (the battle, `mech/battle/`, uses only itself and
//! the layers before the game layer). A file may use its own layer and the layers listed before
//! it; test modules (`#[cfg(test)]` to the end of the file) are exempt, since they set up whole
//! games.
//!
//! The engine layer, the data layer's generic part (`src/data/grammar/`) and the rules layer
//! (`src/rules/`) are what another game reuses (docs/design-v2-decouple.md “R8 记录”): they may not
//! use the rest of the data layer, nor name this game's content, resources, attributes, tags or
//! types (`reusable_layers_know_no_game`), and the small second game (`tests/minigame.rs`) uses
//! nothing else (`small_games_use_only_the_reusable_layers`).

use std::path::{Path, PathBuf};

const ORDER: [&str; 6] = ["l10n", "kernel", "data", "rules", "mech", "client"];

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The non-test part of a source file: everything before its test module (`#[cfg(test)]`
/// followed by a `mod`). A `#[cfg(test)]` on a single import or statement (`mech/cost.rs` has
/// one near the top) does not end the file's real code.
fn body(text: &str) -> &str {
    let mut from = 0;
    while let Some(k) = text[from..].find("#[cfg(test)]") {
        let at = from + k;
        let rest = text[at + "#[cfg(test)]".len()..].trim_start();
        if rest.starts_with("mod ") || rest.starts_with("pub mod ") {
            return &text[..at];
        }
        from = at + 1;
    }
    text
}

/// Layers a source text refers to through `crate::<layer>`, including grouped imports
/// (`use crate::{data::x, mech::y}`).
fn used(text: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("crate::") {
        let after = &rest[i + "crate::".len()..];
        let segment: &str = if let Some(group) = after.strip_prefix('{') {
            // Every top-level item of the group.
            let mut depth = 1;
            let mut end = 0;
            for (k, c) in group.char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = k;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            for item in group[..end].split(',') {
                let name = item.trim().split("::").next().unwrap_or("");
                if let Some(l) = ORDER.iter().find(|l| **l == name) {
                    out.push(*l);
                }
            }
            ""
        } else {
            after
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .next()
                .unwrap_or("")
        };
        if let Some(l) = ORDER.iter().find(|l| **l == segment) {
            out.push(*l);
        }
        rest = after;
    }
    out
}

#[test]
fn layers_only_reach_down() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut bad = Vec::new();
    for (rank, layer) in ORDER.iter().enumerate() {
        let dir = src.join(layer);
        assert!(dir.is_dir(), "missing layer directory src/{layer}");
        let mut fs = Vec::new();
        files(&dir, &mut fs);
        for f in fs {
            let text = std::fs::read_to_string(&f).unwrap();
            for u in used(body(&text)) {
                let r = ORDER.iter().position(|l| *l == u).unwrap();
                if r > rank {
                    bad.push(format!(
                        "{} uses crate::{u}",
                        f.strip_prefix(&src).unwrap().display()
                    ));
                }
            }
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "a layer reaches up (order: {}):\n{}",
        ORDER.join(" → "),
        bad.join("\n")
    );
}

/// The battle (`mech/battle/`) sits in the game layer but stays a block of its own: one input
/// and a rule book in, a report out. Outside its tests it uses the layers below the game layer
/// and itself, never the rest of the game layer (state, map, tiles) or the clients.
#[test]
fn battle_uses_only_itself_and_lower_layers() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut fs = Vec::new();
    files(&src.join("mech/battle"), &mut fs);
    let mut bad = Vec::new();
    for f in fs {
        let text = std::fs::read_to_string(&f).unwrap();
        let body: String = body(&text)
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .map(code)
            .collect::<Vec<_>>()
            .join("\n");
        let name = f.strip_prefix(&src).unwrap().display().to_string();
        if used(&body).contains(&"client") {
            bad.push(format!("{name} uses crate::client"));
        }
        let mut rest = body.as_str();
        while let Some(i) = rest.find("mech::") {
            let after = &rest[i + "mech::".len()..];
            if !after.starts_with("battle") {
                let to = after
                    .find(|c: char| !c.is_alphanumeric() && c != '_')
                    .unwrap_or(0);
                bad.push(format!("{name} uses mech::{}", &after[..to]));
            }
            rest = after;
        }
    }
    bad.sort();
    bad.dedup();
    assert!(
        bad.is_empty(),
        "the battle reaches into the game:\n{}",
        bad.join("\n")
    );
}

#[test]
fn every_source_file_is_in_a_layer() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let loose: Vec<String> = std::fs::read_dir(&src)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file() && p.file_name().unwrap() != "lib.rs")
        .map(|p| p.display().to_string())
        .collect();
    assert!(loose.is_empty(), "source files outside a layer: {loose:?}");
}

/// The engine layer does not know the board (docs/architecture.md): its size and where the HQ
/// sits are game data (`balance.json` `board`, `data::board`). Outside test modules, comments and
/// string literals, `src/kernel/` may not hold a number equal to the board's width, height, tile
/// count or HQ index, nor a constant named like one.
#[test]
fn kernel_does_not_know_the_board() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let balance: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("content/balance.json")).unwrap())
            .unwrap();
    let b = &balance["board"];
    let n = |v: &serde_json::Value| v.as_i64().expect("balance.json board: a number");
    let (w, h) = (n(&b["w"]), n(&b["h"]));
    let hq = n(&b["hq"][1]) * w + n(&b["hq"][0]);
    let banned = [w, h, w * h, hq];
    const NAMES: [&str; 6] = ["SIZE", "TILES", "HQ", "CENTER", "CENTRE", "MAX_RING"];
    let mut fs = Vec::new();
    files(&root.join("src/kernel"), &mut fs);
    let mut bad = Vec::new();
    for f in fs {
        let text = std::fs::read_to_string(&f).unwrap();
        for (k, line) in body(&text).lines().enumerate() {
            let c = code(line);
            let at = format!("{}:{}", f.strip_prefix(root).unwrap().display(), k + 1);
            // Numeric literals (`15`, `225u16`, `1_5`); not digits inside identifiers.
            let chars: Vec<char> = c.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let starts = chars[i].is_ascii_digit() && (i == 0 || !ident(chars[i - 1]));
                if !starts {
                    i += 1;
                    continue;
                }
                let mut j = i;
                while j < chars.len() && ident(chars[j]) {
                    j += 1;
                }
                let lit: String = chars[i..j].iter().filter(|c| **c != '_').collect();
                let digits: String = lit.chars().take_while(|c| c.is_ascii_digit()).collect();
                let hex = lit.starts_with("0x") || lit.starts_with("0b") || lit.starts_with("0o");
                let float = chars.get(j) == Some(&'.')
                    && chars.get(j + 1).is_some_and(|c| c.is_ascii_digit());
                if !hex && !float {
                    if let Ok(v) = digits.parse::<i64>() {
                        if banned.contains(&v) {
                            bad.push(format!("{at}: {}", line.trim()));
                        }
                    }
                }
                i = j;
            }
            for name in NAMES {
                let words = c.split(|ch: char| !ident(ch));
                if words.clone().any(|x| x == name) {
                    bad.push(format!("{at}: {}", line.trim()));
                }
            }
        }
    }
    bad.dedup();
    assert!(
        bad.is_empty(),
        "board size in the engine layer (keep it in balance.json `board`, read it through \
         data::board):\n{}",
        bad.join("\n")
    );
}

/// Every content id in the content files except the apprentice tasks (their `check` names are a
/// vocabulary of conditions that happens to share words with task ids).
fn content_ids() -> std::collections::BTreeSet<String> {
    fn walk(v: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
        match v {
            serde_json::Value::Object(m) => {
                if let Some(serde_json::Value::String(id)) = m.get("id") {
                    out.insert(id.clone());
                }
                m.values().for_each(|x| walk(x, out));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("content");
    let mut out = std::collections::BTreeSet::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.file_name().unwrap() == "tasks.json" {
            continue;
        }
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        walk(&v, &mut out);
    }
    out
}

/// New entries live in the data layer: the mechanics layer names a content id only through
/// `data::hooks`, so adding or renaming an entry never needs a rule change unless it is a hook.
#[test]
fn mechanics_name_content_only_through_hooks() {
    let ids = content_ids();
    let hooks: Vec<&str> = idle_engine::data::hooks::all();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut fs = Vec::new();
    files(&root.join("mech"), &mut fs);
    let mut bad = Vec::new();
    for f in fs {
        // The apprentice task checks are a vocabulary of conditions ("archive" = something is in
        // the archive), not content ids, even where the words coincide.
        if f.file_name().unwrap() == "tasks.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, line) in body(&text).lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for lit in line.split('"').skip(1).step_by(2) {
                if ids.contains(lit) && !hooks.contains(&lit) {
                    bad.push(format!(
                        "{}:{}: \"{lit}\"",
                        f.file_name().unwrap().to_string_lossy(),
                        n + 1
                    ));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "content ids written into the mechanics layer (put them in data/hooks.rs, or move the \
         behaviour into the data):\n{}",
        bad.join("\n")
    );
}

/// The line without its `//` comment and with string literals emptied.
fn code(line: &str) -> String {
    let mut out = String::new();
    let mut in_str = false;
    let mut escaped = false;
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
                out.push('"');
            }
            continue;
        }
        if c == '/' && it.peek() == Some(&'/') {
            break;
        }
        if c == '"' {
            in_str = true;
        }
        out.push(c);
    }
    out
}

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The text before every `.name` in `text` that is a field access (a whole word, not a call).
fn accesses<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let pat = format!(".{name}");
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(k) = text[from..].find(&pat) {
        let at = from + k;
        let rest = &text[at + pat.len()..];
        // `0..members` is a range, not a field.
        let whole = !rest.starts_with(ident) && !text[..at].ends_with('.');
        let call = rest.trim_start().starts_with('(') || rest.starts_with("::");
        if whole && !call {
            out.push(&text[..at]);
        }
        from = at + pat.len();
    }
    out
}

/// Code outside the mechanics layer reads the state through `mech::query`
/// (docs/design-v2-refactor.md, A2): the relations stored twice today and the cycle's lists are
/// about to move into an entity store and containers, and only the query bodies should have to
/// follow. Scans the clients (`src/client`), the evaluation kit and the example programs, outside
/// test modules, comments and string literals. A line marked `// state-write:` is a deliberate
/// direct write (a scratch copy or test setup) and is skipped.
#[test]
fn clients_read_state_through_queries() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Types that only exist in the saved state's current shape.
    const TYPES: [&str; 2] = ["TileUse", "Cycle"];
    // The cycle's lists, read as `<cycle>.<list>` rather than through a query call.
    const LISTS: [&str; 9] = [
        "tiles",
        "districts",
        "operatives",
        "entities",
        "roster",
        "squads",
        "candidates",
        "inventory",
        "doctrines",
    ];
    const CYCLE: [&str; 3] = [".cycle", "cy", "cycle"];
    // Relation fields of the state's structs. The view models have fields of the same names, which
    // some files read: those files are listed with the field and what it belongs to there.
    const FIELDS: [&str; 5] = ["members", "assignment", "equipment", "usage", "frozen"];
    const ELSEWHERE: [(&str, &str, &str); 18] = [
        (
            "src/client/glossary.rs",
            "equipment",
            "content().equipment, the item list",
        ),
        ("src/client/textui.rs", "members", "SquadView"),
        ("src/client/textui.rs", "equipment", "OpView"),
        ("src/client/textui.rs", "usage", "TileView"),
        ("src/client/textui.rs", "assignment", "OpView"),
        ("evalkit/src/bot/mod.rs", "members", "SquadView"),
        ("evalkit/src/bot/errands.rs", "members", "SquadView"),
        ("evalkit/src/bot/mod.rs", "assignment", "OpView"),
        ("evalkit/src/bot/mod.rs", "usage", "TileView"),
        ("evalkit/src/scorer.rs", "members", "SquadView"),
        ("evalkit/src/scorer.rs", "assignment", "OpView"),
        ("evalkit/src/bot/districts.rs", "usage", "TileView"),
        ("evalkit/examples/bot.rs", "members", "SquadView"),
        ("evalkit/src/opening.rs", "members", "SquadView"),
        ("evalkit/src/opening.rs", "usage", "TileView"),
        ("evalkit/src/opening.rs", "equipment", "OpView"),
        (
            "evalkit/src/price.rs",
            "equipment",
            "content().equipment, the item list",
        ),
        (
            "evalkit/examples/synergy.rs",
            "equipment",
            "content().equipment",
        ),
    ];

    let mut fs = Vec::new();
    for dir in ["src/client", "evalkit/src", "evalkit/examples", "examples"] {
        files(&root.join(dir), &mut fs);
    }
    fs.sort();
    let mut bad = Vec::new();
    for f in fs {
        let rel = f.strip_prefix(root).unwrap().display().to_string();
        let text = std::fs::read_to_string(&f).unwrap();
        // The code joined into one line, so that a chain split over lines reads as one.
        let mut joined = String::new();
        for (n, line) in body(&text).lines().enumerate() {
            if line.contains("// state-write:") {
                continue;
            }
            let c = code(line);
            for ty in TYPES {
                let word = c.match_indices(ty).any(|(k, _)| {
                    !c[..k].ends_with(ident) && !c[k + ty.len()..].starts_with(ident)
                });
                if word {
                    bad.push(format!("{rel}:{}: type {ty}", n + 1));
                }
            }
            for field in FIELDS {
                let listed = ELSEWHERE.iter().any(|(p, x, _)| *p == rel && *x == field);
                if !listed && !accesses(&c, field).is_empty() {
                    bad.push(format!("{rel}:{}: .{field}", n + 1));
                }
            }
            joined.push_str(c.trim());
        }
        for list in LISTS {
            for before in accesses(&joined, list) {
                let recv = CYCLE.iter().find(|r| {
                    before.ends_with(**r)
                        && (r.starts_with('.')
                            || !before[..before.len() - r.len()].ends_with(ident))
                });
                if let Some(r) = recv {
                    bad.push(format!("{rel}: {r}.{list}"));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "state read past mech::query (docs/design-v2-refactor.md A2: add a query, or mark a \
         deliberate scratch write with `// state-write:`):\n{}",
        bad.join("\n")
    );
}

/// The non-test, non-comment lines of every mechanics source file (the battle in `mech/battle/`
/// included), as (file, line number, raw line, line with comments and string contents removed).
/// The battle's `mod.rs` goes by `battle.rs`, the name it had before it was a folder.
fn mech_lines() -> Vec<(String, usize, String, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut fs = Vec::new();
    files(&src.join("mech"), &mut fs);
    fs.sort();
    let mut out = Vec::new();
    for f in fs {
        let text = std::fs::read_to_string(&f).unwrap();
        let mut name = f.file_name().unwrap().to_string_lossy().to_string();
        if name == "mod.rs" && f.parent().is_some_and(|d| d.ends_with("battle")) {
            name = "battle.rs".into();
        }
        for (n, line) in body(&text).lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            out.push((name.clone(), n + 1, line.to_string(), code(line)));
        }
    }
    out
}

fn report(what: &str, bad: Vec<String>) {
    assert!(bad.is_empty(), "{what}:\n{}", bad.join("\n"));
}

/// No special cases (docs/design-v2-refactor.md, “没有特例”怎么查): the mechanics tell what a
/// thing is by the interface blocks and category tags of its definition, never by how its key
/// is spelled.
#[test]
fn mechanics_do_not_tell_identity_by_prefix() {
    let mut bad = Vec::new();
    for (f, n, raw, _) in mech_lines() {
        for call in ["starts_with(\"", "strip_prefix(\"", "split_once(\""] {
            let mut rest = raw.as_str();
            while let Some(i) = rest.find(call) {
                rest = &rest[i + call.len()..];
                let lit = rest.split('"').next().unwrap_or("");
                if lit.ends_with(':') {
                    bad.push(format!("{f}:{n}: {call}{lit}\")"));
                }
            }
        }
    }
    report(
        "identity read off a key's prefix in the mechanics layer",
        bad,
    );
}

/// A unit that only supports (a building standing with the defenders) is said by its
/// definition's deploy mode, not by a flag on the unit.
#[test]
fn mechanics_have_no_fixture_flag() {
    let mut bad = Vec::new();
    for (f, n, _, c) in mech_lines() {
        let c: String = c.split_whitespace().collect();
        if c.contains("fixture:bool") {
            bad.push(format!("{f}:{n}"));
        }
    }
    report("a `fixture: bool` field in the mechanics layer", bad);
}

/// Per-tag numbers live in `data::Stacks`, which is as long as the tag table: no array in the
/// mechanics is written with the number of tags as its length.
#[test]
fn mechanics_have_no_array_as_long_as_the_tag_table() {
    let tags: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("content/tags.json"))
            .unwrap(),
    )
    .unwrap();
    let n_tags = tags.as_array().unwrap().len();
    let pat = format!(";{n_tags}]");
    let mut bad = Vec::new();
    for (f, n, _, c) in mech_lines() {
        let c: String = c.split_whitespace().collect();
        if c.contains(&pat) {
            bad.push(format!("{f}:{n}"));
        }
    }
    report(
        "an array as long as the tag table in the mechanics layer (use data::Stacks)",
        bad,
    );
}

/// What kind of thing an entity is is asked of its definition (an interface block, a category
/// tag), not by comparing its definition id with a name: no `def == hooks::…`, `.def_id == …`.
#[test]
fn mechanics_do_not_branch_on_definition_ids() {
    let mut bad = Vec::new();
    for (f, n, _, c) in mech_lines() {
        // Spaces around the comparison removed, word boundaries kept.
        let c = c
            .replace(" ==", "==")
            .replace("== ", "==")
            .replace(" !=", "!=")
            .replace("!= ", "!=");
        for field in ["def", ".def", ".def_id", ".id"] {
            for op in ["==", "!="] {
                for rhs in ["hooks::", "\""] {
                    let pat = format!("{field}{op}{rhs}");
                    let hit = c.match_indices(&pat).any(|(i, _)| {
                        // A whole word before the operator: `def`, not `undef`.
                        field.starts_with('.') || !c[..i].ends_with(ident)
                    });
                    if hit {
                        bad.push(format!("{f}:{n}: {field} {op} {rhs}…"));
                    }
                }
            }
        }
    }
    bad.dedup();
    report(
        "a definition id compared with a name in the mechanics layer (ask the definition for \
         an interface block or a category tag)",
        bad,
    );
}

/// The ids of one table file (`content/<file>`), in file order.
fn table_ids(file: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("content")
        .join(file);
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap().to_string())
        .collect()
}

/// Resources and attributes are data (`resources.json`, `stats.json`, docs/design-v2-decouple.md
/// R3): the mechanics name neither by id. A rule that needs one particular resource asks for the
/// one with a role (`Res::with(ResRole::…)`), a fixed reward is a resource list in
/// `balance.json`, and an attribute counts through what it feeds (`Stat::feeding`). Looks for the
/// ids as string literals, as field names (`.scrap`), as enum variants (`Stat::Con`), and for
/// arrays as long as either table.
#[test]
fn mechanics_name_no_resource_or_attribute() {
    let res = table_ids("resources.json");
    let stats = table_ids("stats.json");
    let ids: Vec<&String> = res.iter().chain(&stats).collect();
    let lens = [format!(";{}]", res.len()), format!(";{}]", stats.len())];
    let mut bad = Vec::new();
    for (f, n, raw, c) in mech_lines() {
        let at = format!("{f}:{n}: {}", raw.trim());
        for lit in raw.split('"').skip(1).step_by(2) {
            if ids.iter().any(|id| *id == lit) {
                bad.push(at.clone());
            }
        }
        let words: Vec<&str> = c.split(|ch: char| !ident(ch) && ch != ':').collect();
        for id in &ids {
            if !accesses(&c, id).is_empty() {
                bad.push(at.clone());
            }
            let mut variant = id.to_string();
            variant[..1].make_ascii_uppercase();
            if words.iter().any(|w| *w == format!("Stat::{variant}")) {
                bad.push(at.clone());
            }
        }
        let flat: String = c.split_whitespace().collect();
        if lens.iter().any(|p| flat.contains(p.as_str())) {
            bad.push(at.clone());
        }
    }
    bad.dedup();
    report(
        "a resource or attribute named in the mechanics layer (give the table a role, put the \
         amounts in balance.json, or count through `feeds`)",
        bad,
    );
}

/// Type names (`struct`, `enum`, `type`, `trait`) declared in the non-test code of these
/// directories (files under `skip` left out). `top` keeps only items at the top of a file (not an
/// associated type of a trait, nor a type local to a function). One-letter names (generic
/// parameters) are left out.
fn declared(dirs: &[PathBuf], skip: &[PathBuf], top: bool) -> std::collections::BTreeSet<String> {
    let mut fs = Vec::new();
    for d in dirs {
        files(d, &mut fs);
    }
    let mut out = std::collections::BTreeSet::new();
    for f in fs {
        if skip.iter().any(|s| f.starts_with(s)) {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        for line in body(&text).lines() {
            if top && line.starts_with(char::is_whitespace) {
                continue;
            }
            let c = code(line);
            let words: Vec<&str> = c.split(|ch: char| !ident(ch)).collect();
            for (k, w) in words.iter().enumerate() {
                // An indented `type` is an associated type (`type Item = …` in an `impl`).
                let assoc = *w == "type" && line.starts_with(char::is_whitespace);
                if matches!(*w, "struct" | "enum" | "type" | "trait") && !assoc {
                    if let Some(name) = words[k + 1..].iter().find(|x| !x.is_empty()) {
                        if name.len() > 1 {
                            out.insert(name.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

/// The parts another game reuses (docs/design-v2-decouple.md “R8 记录”): the rules layer
/// (`src/rules/`) and the data layer's generic part (`src/data/grammar/`). Outside test modules,
/// comments and string contents they may not:
///
/// - use the rest of the data layer (`crate::data::…` other than `data::grammar`; from
///   `data/grammar/mod.rs` no `super::`, from the other grammar files no `super::super`);
/// - name a type this game declares in the game layer, the clients or the data layer's game part
///   (`GameState`, `Battle`, `Qty`, `EventKind`, `Outcome`, `Tag`…), unless the reusable layers,
///   the engine layer or the l10n layer declare a type of that name themselves;
/// - write a content id, resource, attribute or tag id as a string, a resource or tag id as a
///   word, or an attribute as a field (`.con`).
#[test]
fn reusable_layers_know_no_game() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let src = root.join("src");
    let grammar = src.join("data/grammar");
    let game = declared(
        &[src.join("mech"), src.join("client"), src.join("data")],
        std::slice::from_ref(&grammar),
        false,
    );
    let reusable = declared(
        &[
            src.join("rules"),
            grammar.clone(),
            src.join("kernel"),
            src.join("l10n"),
        ],
        &[],
        true,
    );
    let banned: Vec<&String> = game.difference(&reusable).collect();
    assert!(
        ["GameState", "Battle", "Qty", "EventKind", "Outcome", "Tag"]
            .iter()
            .all(|t| banned.iter().any(|b| b == t)),
        "the game's type names were not found: {banned:?}"
    );
    let res = table_ids("resources.json");
    let stats = table_ids("stats.json");
    let tags = table_ids("tags.json");
    let mut lits = content_ids();
    lits.extend(res.iter().chain(&stats).chain(&tags).cloned());
    let words: Vec<&String> = res.iter().chain(&tags).collect();

    let mut fs = Vec::new();
    files(&src.join("rules"), &mut fs);
    files(&grammar, &mut fs);
    fs.sort();
    assert!(fs.len() > 4, "the reusable layers are missing: {fs:?}");
    let mut bad = Vec::new();
    for f in fs {
        let rel = f.strip_prefix(root).unwrap().display().to_string();
        let top_of_grammar = f == grammar.join("mod.rs");
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, line) in body(&text).lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let at = format!("{rel}:{}: {}", n + 1, line.trim());
            let c = code(line);
            let mut from = 0;
            while let Some(k) = c[from..].find("data::") {
                if !c[from + k + "data::".len()..].starts_with("grammar") {
                    bad.push(format!("{at}  (the data layer's game part)"));
                }
                from += k + 1;
            }
            if c.contains("super::super") || (top_of_grammar && c.contains("super::")) {
                bad.push(format!("{at}  (out of data/grammar)"));
            }
            for (k, w) in c.match_indices(|ch: char| ident(ch)).fold(
                Vec::<(usize, String)>::new(),
                |mut acc, (i, s)| {
                    match acc.last_mut() {
                        Some((at, word)) if *at + word.len() == i => word.push_str(s),
                        _ => acc.push((i, s.to_string())),
                    }
                    acc
                },
            ) {
                let w = w.as_str();
                // A qualified name (`V::Qty`, `Self::Scope`, `serde_json::Value`) is not this
                // game's: a path into the game would go through `crate::mech` or `crate::data::…`,
                // which the checks above catch. Nor is the name an associated type declares
                // (`type Qty: …` in a trait).
                // Nor is the left side of an associated type binding (`Iterator<Item = …>`).
                let before = c[..k].trim_end();
                let after = c[k + w.len()..].trim_start();
                let binding = after.starts_with('=') && !after.starts_with("==");
                let qualified = before.ends_with("::") || before.ends_with("type") || binding;
                if !qualified && banned.iter().any(|b| *b == w) {
                    bad.push(format!("{at}  (this game's type {w})"));
                }
                if words.iter().any(|x| *x == w) {
                    bad.push(format!("{at}  (this game's resource or tag {w})"));
                }
            }
            for s in &stats {
                if !accesses(&c, s).is_empty() {
                    bad.push(format!("{at}  (this game's attribute .{s})"));
                }
            }
            for lit in line.split('"').skip(1).step_by(2) {
                if lits.contains(lit) {
                    bad.push(format!("{at}  (this game's id \"{lit}\")"));
                }
            }
        }
    }
    bad.dedup();
    report(
        "the reusable layers (src/rules, src/data/grammar) know this game (give the game a trait \
         to implement, or keep the code in the game layer)",
        bad,
    );
}

/// The small second games (`tests/minigame.rs`, the farm; `tests/tactics.rs`, the war-chess
/// board of #205) are built only from the reusable layers: every path into the engine is
/// `idle_engine::l10n`, `kernel`, `data::grammar` or `rules`, and they read no file (their content
/// is their own, written in the test).
#[test]
fn small_games_use_only_the_reusable_layers() {
    for file in [
        "tests/minigame.rs",
        "tests/tactics.rs",
        "tests/plots.rs",
        "tests/bridge_letter.rs",
        "tests/npc_town.rs",
        "tests/market.rs",
        "tests/rules_parts.rs",
    ] {
        only_reusable(file);
    }
}

fn only_reusable(file: &str) {
    const ALLOWED: [&str; 4] = ["l10n", "kernel", "data::grammar", "rules"];
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(root.join(file)).unwrap();
    let mut bad = Vec::new();
    let mut paths = 0;
    for (n, line) in text.lines().enumerate() {
        let c = code(line);
        let at = format!("{file}:{}: {}", n + 1, line.trim());
        let mut from = 0;
        while let Some(k) = c[from..].find("idle_engine") {
            let after = &c[from + k + "idle_engine".len()..];
            paths += 1;
            let ok = after.strip_prefix("::").is_some_and(|p| {
                ALLOWED
                    .iter()
                    .any(|a| p.starts_with(a) && !p[a.len()..].starts_with(ident))
            });
            if !ok {
                bad.push(at.clone());
            }
            from += k + 1;
        }
        for reads in [
            "include_str!",
            "include_bytes!",
            "read_to_string",
            "fs::",
            "env!",
        ] {
            if c.contains(reads) {
                bad.push(at.clone());
            }
        }
    }
    assert!(
        paths > 2,
        "{file} uses the engine through `idle_engine::…` paths"
    );
    report(
        "the mini game reaches past the reusable layers (l10n, kernel, data::grammar, rules) or \
         reads a file",
        bad,
    );
}

/// Integer literals in one mechanics line that are not 0, 1, 2 or a power of ten (units and
/// basis points): what a balance number written into the code looks like.
fn tuning_numbers(c: &str) -> usize {
    let b = c.as_bytes();
    let mut n = 0;
    let mut i = 0;
    while i < b.len() {
        let starts = b[i].is_ascii_digit()
            && (i == 0 || !(ident(b[i - 1] as char) || b[i - 1] == b'.' || b[i - 1] == b'\''));
        if !starts {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
            j += 1;
        }
        // A float (`0.5`) is not an integer literal; skip it whole.
        if j < b.len() && b[j] == b'.' && b.get(j + 1).is_some_and(|d| d.is_ascii_digit()) {
            j += 1;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                j += 1;
            }
            i = j;
            continue;
        }
        let digits: String = c[i..j]
            .chars()
            .take_while(|ch| ch.is_ascii_digit() || *ch == '_')
            .filter(|ch| *ch != '_')
            .collect();
        if let Ok(v) = digits.parse::<u128>() {
            let pow10 = v >= 10
                && digits.trim_start_matches('1').chars().all(|ch| ch == '0')
                && digits.starts_with('1');
            if v > 2 && !pow10 {
                n += 1;
            }
        }
        i = j;
    }
    n
}

/// Balance numbers live in `content/balance.json` (AGENTS.md “文字和图像资源”: 代码里的这类常数也
/// 放进 balance.json). A ratchet like the text one (`tests/i18n.rs`): the count of integer
/// literals other than 0, 1, 2 and powers of ten in each mechanics file may only go down. Some of
/// the counted ones are not balance (container numbers, grid sizes, map generation); they are in
/// the baseline. When a count drops, record it with
/// `MECH_NUMBERS_BLESS=1 cargo test --profile fast --test layers`.
#[test]
#[ignore = "快慢分区（#389）：游戏层是快速区，先不设机制数字棘轮"]
fn mechanics_numbers_only_go_down() {
    let mut now: std::collections::BTreeMap<String, usize> = Default::default();
    for (f, _, _, c) in mech_lines() {
        let k = tuning_numbers(&c);
        if k > 0 {
            *now.entry(f).or_default() += k;
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mech-numbers-baseline.json");
    if std::env::var("MECH_NUMBERS_BLESS").is_ok() {
        let mut s = String::from("{\n");
        let last = now.len().saturating_sub(1);
        for (i, (k, n)) in now.iter().enumerate() {
            s += &format!("  \"{k}\": {n}{}\n", if i < last { "," } else { "" });
        }
        s += "}\n";
        std::fs::write(&path, s).unwrap();
        return;
    }
    let base: std::collections::BTreeMap<String, usize> = serde_json::from_str(
        &std::fs::read_to_string(&path).expect("tests/mech-numbers-baseline.json"),
    )
    .unwrap();
    let mut bad = vec![];
    for (f, n) in &now {
        let b = base.get(f).copied().unwrap_or(0);
        if *n > b {
            bad.push(format!("{f}: {n} numbers (baseline {b})"));
        }
    }
    let lower: Vec<String> = base
        .iter()
        .filter_map(|(f, b)| {
            let n = now.get(f).copied().unwrap_or(0);
            (n < *b).then(|| format!("{f}: {b} → {n}"))
        })
        .collect();
    assert!(
        bad.is_empty(),
        "numbers written into the mechanics layer (put balance numbers in content/balance.json):\n{}",
        bad.join("\n")
    );
    assert!(
        lower.is_empty(),
        "fewer numbers in the mechanics layer, nice — record it with \
         `MECH_NUMBERS_BLESS=1 cargo test --profile fast --test layers`:\n{}",
        lower.join("\n")
    );
}

/// 单向记账（#273 第二节，#275）：资源余额和余数只在账本里读写（`src/mech/ledger.rs`）。别处
/// 读用 `ledger::balance` / `read` / `covers`，写用 `credit`、`try_debit`、`open` 这些，所以以后
/// 换结算方式（#275 第 4 步）只动账本一个文件。查 `src/` 下所有非测试代码里以局面为接收者的
/// `.resources`、`.carry`（`MapDef::resources` 这类别的结构的同名字段不算）。
#[test]
fn resources_go_through_the_ledger() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    const CYCLE: [&str; 3] = [".cycle", "cy", "cycle"];
    let mut fs = Vec::new();
    files(&root.join("src"), &mut fs);
    fs.sort();
    let mut bad = Vec::new();
    for f in fs {
        let rel = f.strip_prefix(root).unwrap().display().to_string();
        if rel == "src/mech/ledger.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&f).unwrap();
        let mut joined = String::new();
        for line in body(&text).lines() {
            joined.push_str(code(line).trim());
        }
        for field in ["resources", "carry"] {
            for before in accesses(&joined, field) {
                let on_cycle = CYCLE.iter().any(|r| {
                    before.ends_with(*r)
                        && (r.starts_with('.')
                            || !before[..before.len() - r.len()].ends_with(ident))
                });
                if on_cycle {
                    let tail: String = before
                        .chars()
                        .rev()
                        .take(40)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    bad.push(format!("{rel}: …{tail}.{field}"));
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "资源余额只能经账本（mech::ledger）读写:\n{}",
        bad.join("\n")
    );
}
