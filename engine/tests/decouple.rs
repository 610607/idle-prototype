//! 机制层内部解耦的护栏（docs/design-v2-decouple.md）。
//!
//! 两条棘轮，都是“现有的违规逐条列在清单里，清单只许变短”：
//!
//! 1. `mech_groups_only_reach_down`：机制层的文件分成几组（[`GROUPS`]，从下往上），一个文件只能
//!    引用同组或更低组的文件。现在往上引用的地方逐条列在 [`UPWARD`] 里（文件 → 被引用的文件）。
//!    多出一条没列的就失败；清单里有一条已经不存在了也失败，提示把它删掉。
//! 2. `client_runs_no_rules`：客户端（`src/client/`）里直接跑规则的地方——调用会改局面的机制层
//!    函数（参数里有 `&mut GameState` / `&mut Cycle`）、战斗模拟和预演内核（[`RUNS`]），或者把
//!    整份局面复制一份来试（`state.clone()`）——逐条列在 [`CLIENT_RUNS`] 里（文件、所在函数、
//!    调了什么）。客户端的入口本来就要调的几处在 [`CLIENT_ENTRY`]，不算违规。
//!
//! 只扫非测试代码（`#[cfg(test)] mod …` 之后的部分不算），注释和字符串里的字不算。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// 机制层的分组，从下往上。一个文件只能引用同组或排在前面的组。新加的机制层文件要在这里归组
/// （不归组测试不过），归到哪组见 docs/design-v2-decouple.md“分组”。
const GROUPS: &[(&str, &[&str])] = &[
    // 存档里的东西、读写入口、这一局的节奏。
    ("局面", &["state", "query", "pace"]),
    // 不认识任何“系统”的规则件：属性、战斗、队员、价格、难度、领地查询、计分、地图生成、定时句式。
    (
        "规则件",
        &[
            "attrs",
            "battle",
            "effects",
            "operative",
            "armory",
            "cost",
            "pressure",
            "score",
            "world",
            "specialty",
            "mapgen",
            "timed",
        ],
    ),
    // 城市经营。
    ("城市", &["economy", "layout", "zoning"]),
    // 战斗前后由系统交给战斗的东西：血量和医疗、学说。
    ("战斗支撑", &["medic", "doctrine"]),
    // 一场战斗的输入怎么拼、守城。
    ("战场", &["field", "defense"]),
    // 出征：路线、推进。
    ("出征", &["routes", "advance"]),
    // 一局的进度：解锁、见习任务、固定地图的编排。
    ("进度", &["unlocks", "tasks", "script"]),
    // 跨系统的玩家操作（要按系统拆开）。
    ("操作", &["actions"]),
    // 在局面副本上试一遍（`mech/preview.rs` 落地时放这里）。
    ("预演", &[]),
    // 时钟、命令分发。
    ("编排", &["sim", "commands"]),
];

/// 现有的往上引用（文件 → 被引用的文件），只许删不许加。每一条后面写的是这次被引用的东西和
/// 方案里消掉它的那一步。
const UPWARD: &[(&str, &str)] = &[
    // 存档里的类型下沉（第 1 步）：BattleInput/BattleReport/Outcome、Track、RES_N、Script、
    // Unlocks、Command 挪到“局面”组。
    ("state", "armory"),
    ("state", "battle"),
    ("state", "commands"),
    ("state", "economy"),
    ("state", "script"),
    ("state", "unlocks"),
    ("query", "battle"),
    ("unlocks", "commands"),
    // 编排里的规则件下沉（第 2 步）：org_level、bump_counter、apply_battle_counters、
    // Cycle::fielded。
    ("query", "operative"),
    ("actions", "sim"),
    ("defense", "sim"),
    ("doctrine", "sim"),
    ("economy", "sim"),
    ("routes", "sim"),
    // 操作里的通用件下沉（第 3 步）：ActResult、spend、receive_item。
    ("armory", "actions"),
    ("doctrine", "actions"),
    ("medic", "actions"),
    ("tasks", "actions"),
    ("routes", "actions"),
    // 预演并成一处（第 4 步）：field::preview 的“试走路线”“占格以后”两种。
    ("field", "actions"),
    ("field", "routes"),
];

/// 客户端调了不算违规的地方：`Engine` 的入口本来就是“执行命令”“推进时钟”“取潮汐表”。
const CLIENT_ENTRY: &[(&str, &str, &str)] = &[
    ("src/client/api.rs", "command", "commands::apply"),
    ("src/client/api.rs", "advance", "sim::advance"),
    ("src/client/api.rs", "tide", "sim::forecast"),
];

/// 不改局面、但等于把规则跑一遍的机制层函数：战斗模拟、拼战斗、预演、往后推演潮汐。
const RUNS: &[&str] = &[
    "battle::simulate",
    "field::preview",
    "field::stage",
    "sim::forecast",
];

/// 客户端里直接跑规则的地方（文件、所在函数、调了什么），只许删不许加。后面写的是方案里搬走它
/// 的那一步。
const CLIENT_RUNS: &[(&str, &str, &str)] = &[
    // 整圈连算（第 4 步，搬到 mech/preview.rs）。
    ("src/client/api.rs", "laps_ahead", "actions::set_route"),
    ("src/client/api.rs", "laps_ahead", "medic::med_line"),
    ("src/client/api.rs", "laps_ahead", "medic::stand_up"),
    ("src/client/api.rs", "laps_ahead", "routes::commit_trip"),
    ("src/client/api.rs", "laps_ahead", "routes::try_start"),
    ("src/client/api.rs", "laps_ahead", "state.clone()"),
    // 守军候选、预演来潮、试走路线、重放一场、待办里的占格预判（第 4 步）。
    ("src/client/api.rs", "garrison_options", "field::preview"),
    ("src/client/api.rs", "preview_surge", "field::preview"),
    ("src/client/api.rs", "preview_route", "field::preview"),
    ("src/client/api.rs", "trip_battle", "battle::simulate"),
    ("src/client/view.rs", "build", "field::preview"),
    // 试运行的读数和对比（第 5 步，搬到 mech/outlook.rs）。
    ("src/client/api.rs", "dry_run", "commands::apply"),
    ("src/client/api.rs", "dry_run", "sim::forecast"),
    ("src/client/api.rs", "dry_run", "state.clone()"),
    // 文字版菜单里“反击能不能解除告急”的试跑（第 7 步，改用 Engine::dry_run 或机制层的判断）。
    ("src/client/textui.rs", "menu", "state.clone()"),
];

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

/// The source before its test module (`#[cfg(test)]` followed by a `mod`). A `#[cfg(test)]` on a
/// single item (an import, a statement) does not end the file's real code.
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

/// The code of a file: test module dropped, comments and string contents removed, lines kept.
fn code_of(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap();
    body(&text).lines().map(code).collect::<Vec<_>>().join("\n")
}

/// The first path segment of every item a path continues with: `x::…` gives `x`, a group
/// `{a, b::c, d::{…}}` gives `a`, `b`, `d`.
fn heads(after: &str) -> Vec<String> {
    let Some(group) = after.strip_prefix('{') else {
        let w: String = after.chars().take_while(|c| ident(*c)).collect();
        return vec![w];
    };
    let mut out = Vec::new();
    let mut depth = 0;
    let mut item = String::new();
    for c in group.chars() {
        match c {
            '{' => {
                depth += 1;
                item.push(c);
            }
            '}' if depth == 0 => break,
            '}' => {
                depth -= 1;
                item.push(c);
            }
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut item));
            }
            _ => item.push(c),
        }
    }
    out.push(item);
    out.iter()
        .map(|i| {
            i.trim()
                .chars()
                .take_while(|c| ident(*c))
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// Mechanics modules a file's code names through `crate::mech::<module>` (single paths, grouped
/// imports, and `crate::{mech::…}`).
fn mech_refs(code: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = code;
    while let Some(i) = rest.find("crate::") {
        let after = &rest[i + "crate::".len()..];
        if let Some(m) = after.strip_prefix("mech::") {
            out.extend(heads(m));
        } else if after.starts_with('{') {
            // `crate::{mech::x, data::y}`: the items that go through `mech`.
            let mut depth = 0;
            let mut end = after.len();
            for (k, c) in after.char_indices() {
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
            let inner = &after[1..end];
            let mut from = 0;
            while let Some(k) = inner[from..].find("mech::") {
                let at = from + k;
                if !inner[..at].ends_with(ident) && !inner[..at].ends_with(':') {
                    out.extend(heads(&inner[at + "mech::".len()..]));
                }
                from = at + 1;
            }
        }
        rest = after;
    }
    out
}

fn mech_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/mech")
}

/// Every mechanics module (file name without `.rs`; `mod.rs` is the layer itself) with its code.
fn mech_modules() -> BTreeMap<String, String> {
    let mut fs = Vec::new();
    files(&mech_dir(), &mut fs);
    fs.into_iter()
        .filter(|p| p.file_name().unwrap() != "mod.rs")
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().to_string();
            (name, code_of(&p))
        })
        .collect()
}

/// File → mechanics files it refers to (itself left out). `effects.rs` is a child module of
/// `battle.rs` and reaches it through `super::`; that edge stays inside one group.
fn mech_edges() -> BTreeMap<String, BTreeSet<String>> {
    let mods = mech_modules();
    mods.iter()
        .map(|(name, code)| {
            let refs: BTreeSet<String> = mech_refs(code)
                .into_iter()
                .filter(|r| r != name && mods.contains_key(r))
                .collect();
            (name.clone(), refs)
        })
        .collect()
}

fn group_of(module: &str) -> Option<usize> {
    GROUPS.iter().position(|(_, fs)| fs.contains(&module))
}

#[test]
fn every_mech_file_is_in_a_group() {
    let mods = mech_modules();
    let loose: Vec<&String> = mods.keys().filter(|m| group_of(m).is_none()).collect();
    assert!(
        loose.is_empty(),
        "机制层文件没有归组：{loose:?}。在 tests/decouple.rs 的 GROUPS 里给它归一组（归到哪组见 \
         docs/design-v2-decouple.md“分组”）"
    );
    let mut stale = Vec::new();
    let mut seen = BTreeSet::new();
    for (_, fs) in GROUPS {
        for f in *fs {
            if !mods.contains_key(*f) {
                stale.push(*f);
            }
            assert!(seen.insert(*f), "{f} 在 GROUPS 里出现了两次");
        }
    }
    assert!(
        stale.is_empty(),
        "GROUPS 里有已经不存在的文件：{stale:?}，把它们删掉"
    );
}

#[test]
fn mech_groups_only_reach_down() {
    let edges = mech_edges();
    let mut actual = BTreeSet::new();
    for (from, tos) in &edges {
        let Some(gf) = group_of(from) else { continue };
        for to in tos {
            let Some(gt) = group_of(to) else { continue };
            if gt > gf {
                actual.insert((from.clone(), to.clone()));
            }
        }
    }
    let listed: BTreeSet<(String, String)> = UPWARD
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    assert_eq!(listed.len(), UPWARD.len(), "UPWARD 里有重复的行");
    let name = |m: &str| GROUPS[group_of(m).unwrap()].0;
    let new: Vec<String> = actual
        .difference(&listed)
        .map(|(a, b)| format!("{a}（{}）→ {b}（{}）", name(a), name(b)))
        .collect();
    let gone: Vec<String> = listed
        .difference(&actual)
        .map(|(a, b)| format!("(\"{a}\", \"{b}\")"))
        .collect();
    assert!(
        new.is_empty(),
        "机制层里多了往上引用的地方（组从下往上：{}）。把要用的东西放到更低的组，或者改成登记\
         （docs/design-v2-decouple.md），不要加进 UPWARD：\n{}",
        GROUPS.iter().map(|g| g.0).collect::<Vec<_>>().join(" → "),
        new.join("\n")
    );
    assert!(
        gone.is_empty(),
        "这些往上引用已经没有了，把它们从 tests/decouple.rs 的 UPWARD 里删掉：\n{}",
        gone.join("\n")
    );
}

/// Mechanics functions (`module::name`) whose parameters take the game state to change it.
fn mutators() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (module, code) in mech_modules() {
        let mut from = 0;
        while let Some(k) = code[from..].find("fn ") {
            let at = from + k;
            from = at + 3;
            let line_start = code[..at].rfind('\n').map_or(0, |i| i + 1);
            let lead = code[line_start..at].trim();
            // Free functions only (an `impl` method is called on a value, not through the path).
            let indented = code[line_start..at].starts_with(' ');
            if indented || !(lead == "pub" || lead == "pub(crate)") {
                continue;
            }
            let name: String = code[at + 3..].chars().take_while(|c| ident(*c)).collect();
            let sig_end = code[at..].find(['{', ';']).map_or(code.len(), |e| at + e);
            let sig: String = code[at..sig_end].split_whitespace().collect();
            if sig.contains("&mutGameState") || sig.contains("&mutCycle") {
                out.insert(format!("{module}::{name}"));
            }
        }
    }
    out
}

/// The name of the function a line is in (the last `fn` line seen above it).
fn fn_name(line: &str) -> Option<String> {
    let t = line.trim_start();
    let t = t
        .strip_prefix("pub(crate) ")
        .or_else(|| t.strip_prefix("pub "))
        .unwrap_or(t);
    let t = t.strip_prefix("fn ")?;
    Some(t.chars().take_while(|c| ident(*c)).collect())
}

#[test]
fn client_runs_no_rules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut watched = mutators();
    watched.extend(RUNS.iter().map(|s| s.to_string()));
    let mut fs = Vec::new();
    files(&root.join("src/client"), &mut fs);
    fs.sort();
    let mut actual = BTreeSet::new();
    for f in fs {
        let rel = f.strip_prefix(root).unwrap().display().to_string();
        let mut func = String::from("?");
        for line in code_of(&f).lines() {
            if let Some(n) = fn_name(line) {
                func = n;
            }
            for w in &watched {
                let pat = format!("{w}(");
                let hit = line
                    .match_indices(&pat)
                    .any(|(i, _)| !line[..i].ends_with(ident));
                if hit {
                    actual.insert((rel.clone(), func.clone(), w.clone()));
                }
            }
            let copies = line
                .match_indices("state.clone()")
                .any(|(i, _)| !line[..i].ends_with(ident));
            if copies {
                actual.insert((rel.clone(), func.clone(), "state.clone()".to_string()));
            }
        }
    }
    for (f, func, what) in CLIENT_ENTRY {
        actual.remove(&(f.to_string(), func.to_string(), what.to_string()));
    }
    let listed: BTreeSet<(String, String, String)> = CLIENT_RUNS
        .iter()
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()))
        .collect();
    assert_eq!(listed.len(), CLIENT_RUNS.len(), "CLIENT_RUNS 里有重复的行");
    let fmt = |(a, b, c): &(String, String, String)| format!("(\"{a}\", \"{b}\", \"{c}\")");
    let new: Vec<String> = actual.difference(&listed).map(fmt).collect();
    let gone: Vec<String> = listed.difference(&actual).map(fmt).collect();
    assert!(
        new.is_empty(),
        "客户端里多了直接跑规则的地方（改局面的机制层函数、战斗模拟、预演内核、复制整份局面）。\
         把计算放进机制层（mech/preview.rs 一类），客户端只取结果翻译成文字和视图，不要加进 \
         CLIENT_RUNS：\n{}",
        new.join("\n")
    );
    assert!(
        gone.is_empty(),
        "这些地方已经不在客户端里跑规则了，把它们从 tests/decouple.rs 的 CLIENT_RUNS 里删掉：\n{}",
        gone.join("\n")
    );
}

/// 量出来的数（docs/design-v2-decouple.md“现状”）：`cargo test --test decouple -- --ignored
/// --nocapture census` 打印每个文件引用谁、被谁引用、互相引用的对和强连通块。
#[test]
#[ignore]
fn census() {
    let edges = mech_edges();
    let n: usize = edges.values().map(|s| s.len()).sum();
    println!("files {} edges {n}", edges.len());
    let mut fan_in: BTreeMap<&str, usize> = BTreeMap::new();
    for tos in edges.values() {
        for t in tos {
            *fan_in.entry(t).or_default() += 1;
        }
    }
    for (f, tos) in &edges {
        println!(
            "{f:10} out {:2} in {:2}: {}",
            tos.len(),
            fan_in.get(f.as_str()).copied().unwrap_or(0),
            tos.iter().cloned().collect::<Vec<_>>().join(" ")
        );
    }
    let mut mutual = Vec::new();
    for (a, tos) in &edges {
        for b in tos {
            if a < b && edges.get(b).is_some_and(|s| s.contains(a)) {
                mutual.push(format!("{a}↔{b}"));
            }
        }
    }
    println!("mutual {}: {}", mutual.len(), mutual.join(" "));
    // Strongly connected components (reachability both ways).
    let reach = |from: &str| {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from.to_string()];
        while let Some(x) = stack.pop() {
            for y in edges.get(&x).into_iter().flatten() {
                if seen.insert(y.clone()) {
                    stack.push(y.clone());
                }
            }
        }
        seen
    };
    let all: BTreeMap<&String, BTreeSet<String>> = edges.keys().map(|k| (k, reach(k))).collect();
    let mut done = BTreeSet::new();
    for k in edges.keys() {
        if done.contains(k) {
            continue;
        }
        let comp: Vec<&String> = edges
            .keys()
            .filter(|j| *j == k || (all[k].contains(*j) && all[j].contains(k)))
            .collect();
        for c in &comp {
            done.insert((*c).clone());
        }
        if comp.len() > 1 {
            println!(
                "cycle block {}: {}",
                comp.len(),
                comp.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
    println!("mutators {:?}", mutators());
}
