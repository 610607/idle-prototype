//! 事件总线的护栏（docs/design-v2-decouple.md“R4 记录”）。
//!
//! 1. `every_event_has_its_emitters`：`data::event::EventKind` 的每一种都在游戏层有发出点
//!    （`Event::new(EventKind::…)`，种类写明），发出点逐条列在 [`EMITTERS`] 里（种类 → 文件和
//!    函数）。多一处、少一处、挪了地方都失败：同一件事从哪里发、发几处，在 diff 里看得见；没有
//!    发出点的种类等于写了句式却永远不触发。
//! 2. `only_the_bus_picks_sentences_by_time`：机制层里认时机枚举（`When`）的只有订阅表和分发
//!    （[`WHEN_ALLOWED`]），别处不许自己按时机挑句式、绕过分发。
//!
//! 只扫非测试代码（`#[cfg(test)] mod …` 之后的部分不算），注释和字符串里的字不算。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 每种事件从哪里发（机制层文件名、所在函数），同一个函数里发几次就写几次。
const EMITTERS: &[(&str, &[&str])] = &[
    ("Enter", &["battle::spawn_one", "effects::muster_skills"]),
    ("RoundStart", &["effects::dots", "effects::round_rules"]),
    // 反应技能。
    ("AllyTargeted", &["effects::act", "verbs::emit"]),
    ("AllyHit", &["effects::after_hit", "verbs::emit"]),
    ("AllyLowHp", &["effects::after_hit", "verbs::emit"]),
    // 反应表（每个新落下的标签一次，每张留下的反应牌一次）、攻击者的“推到几层”、本方的规则
    // 改变、反应技能。
    (
        "TagLanded",
        &[
            "effects::tag_reactions",
            "effects::tag_reactions",
            "effects::act",
            "effects::settle",
            "effects::after_hit",
            "verbs::emit",
        ],
    ),
    // 攻击者的爆发（算这一击的伤害时）、消耗者的回血、本方的规则改变（这一击消耗的、标签反应
    // 消耗的各一次）、反应技能；场合的句式（接地，每种被消耗的标签一次，R6）；动词 `emit`。
    (
        "TagConsumed",
        &[
            "effects::note_consumed",
            "effects::note_consumed",
            "effects::hit",
            "effects::settle",
            "effects::settle",
            "effects::after_hit",
            "verbs::emit",
        ],
    ),
    ("TagTick", &["effects::dots"]),
    ("OwnHit", &["effects::act"]),
    ("Tagged", &["effects::add_tag"]),
    ("ShieldBroken", &["effects::take_damage"]),
    // 加标签放不下时（溢出这类句式听它）。
    ("TagOverflow", &["effects::add_tag"]),
    ("Clock", &["timed::clock"]),
    ("TagReceived", &["operative::battle_events"]),
    ("TagsConsumed", &["operative::battle_events"]),
    ("SurvivedLowHp", &["operative::battle_events"]),
    ("RouteFightWon", &["routes::enter"]),
    ("SurgeHeld", &["defense::resolve_surge"]),
    ("TilesRevealed", &["routes::commit_trip"]),
    ("RiftGarrisonHour", &["economy::hour_step"]),
    // 玩家亲手做的事（R5）：命令被接受以后，按命令认出来。
    ("Dispatched", &["unlocks::played"]),
    ("RouteSet", &["unlocks::played"]),
    ("Claimed", &["unlocks::played"]),
    ("Built", &["unlocks::played"]),
    ("Hired", &["unlocks::played"]),
    ("Healed", &["medic::heal_all", "unlocks::played"]),
    ("Equipped", &["unlocks::played"]),
    ("Rearranged", &["unlocks::played"]),
    ("AutoLaidOut", &["unlocks::played"]),
    ("Departed", &["missions::start"]),
    ("MissionDone", &["missions::conclude"]),
    ("ParcelClaimed", &["errand::claim"]),
];

/// 机制层里可以认时机枚举（`When`）的文件，和为什么。
const WHEN_ALLOWED: &[(&str, &str)] = &[
    ("bus", "订阅表按时机建；时钟事件找“每隔多久”的句式"),
    (
        "battle",
        "单位入场时建订阅表；主动技能（ordered）由指令挑，不是事件",
    ),
    (
        "routine",
        "只读：按这一局拥有的东西推导能打出的反应，不执行句式",
    ),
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

/// The source before its test module (`#[cfg(test)]` followed by a `mod`).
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

/// The mechanics layer's files, the battle in `mech/battle/` included (the battle sends its own
/// events): (module name, code lines). The battle's `mod.rs` is the module `battle`.
fn mech() -> Vec<(String, Vec<String>)> {
    let mut fs = Vec::new();
    for dir in ["src/mech"] {
        files(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir), &mut fs);
    }
    fs.sort();
    fs.into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            let mut name = p.file_stem().unwrap().to_string_lossy().to_string();
            if name == "mod" {
                name = "battle".into();
            }
            (name, body(&text).lines().map(code).collect())
        })
        .collect()
}

/// The variants of `data::event::EventKind`, in order.
fn kinds() -> Vec<String> {
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/data/event.rs"))
            .unwrap();
    let start = text.find("pub enum EventKind {").expect("EventKind");
    let end = start + text[start..].find("\n}").unwrap();
    text[start..end]
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|l| !l.starts_with("//") && !l.is_empty())
        .map(|l| l.trim_end_matches(',').to_string())
        .collect()
}

#[test]
fn every_event_has_its_emitters() {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut bad = Vec::new();
    for (file, lines) in mech() {
        // `Event::new(` may be split from its argument by rustfmt: look at the code as one text,
        // keeping track of which function each position is in.
        let mut text = String::new();
        let mut fn_at: Vec<(usize, String)> = Vec::new();
        for l in &lines {
            if let Some(k) = l.find("fn ") {
                let before = &l[..k];
                if before.is_empty() || before.ends_with(' ') || before.ends_with('(') {
                    let name: String = l[k + 3..].chars().take_while(|c| ident(*c)).collect();
                    if !name.is_empty() {
                        fn_at.push((text.len(), name));
                    }
                }
            }
            text.push_str(l);
            text.push('\n');
        }
        let fn_of = |pos: usize| {
            fn_at
                .iter()
                .rev()
                .find(|(at, _)| *at <= pos)
                .map(|(_, f)| f.clone())
                .unwrap_or_default()
        };
        let mut from = 0;
        while let Some(k) = text[from..].find("Event::new(") {
            let at = from + k;
            from = at + 1;
            // `Event::new` of another type (a word right before it, like `LogEvent::new`) is not it.
            if text[..at].chars().last().is_some_and(ident) {
                continue;
            }
            let arg: String = text[at + "Event::new(".len()..]
                .chars()
                .take_while(|c| *c != ')')
                .filter(|c| !c.is_whitespace())
                .collect();
            let segs: Vec<&str> = arg.split("::").collect();
            let ok = segs.len() >= 2
                && matches!(segs[segs.len() - 2], "EventKind" | "Happened")
                && segs[segs.len() - 1].chars().all(ident);
            if !ok {
                bad.push(format!(
                    "{file}::{}: Event::new({arg}) — write the kind out (EventKind::…)",
                    fn_of(at)
                ));
                continue;
            }
            found
                .entry(segs[segs.len() - 1].to_string())
                .or_default()
                .push(format!("{file}::{}", fn_of(at)));
        }
    }
    let mut want: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (k, sites) in EMITTERS {
        want.insert(k.to_string(), sites.iter().map(|s| s.to_string()).collect());
    }
    for v in found.values_mut().chain(want.values_mut()) {
        v.sort();
    }
    for k in kinds() {
        if !found.contains_key(&k) {
            bad.push(format!(
                "{k}: no emitter in the mechanics layer (sentences on it never fire)"
            ));
        }
        if !want.contains_key(&k) {
            bad.push(format!("{k}: not listed in EMITTERS"));
        }
    }
    for (k, sites) in &found {
        if want.get(k) != Some(sites) {
            bad.push(format!(
                "{k}: emitted from {sites:?}, EMITTERS says {:?}",
                want.get(k)
            ));
        }
    }
    for k in want.keys() {
        if !kinds().contains(k) {
            bad.push(format!("EMITTERS lists {k}, which is not an EventKind"));
        }
    }
    assert!(
        bad.is_empty(),
        "event emitters (tests/events.rs EMITTERS; docs/design-v2-decouple.md “R4 记录”):\n{}",
        bad.join("\n")
    );
}

#[test]
fn only_the_bus_picks_sentences_by_time() {
    let mut bad = Vec::new();
    for (file, lines) in mech() {
        if WHEN_ALLOWED.iter().any(|(f, _)| *f == file) {
            continue;
        }
        for (n, l) in lines.iter().enumerate() {
            let mut from = 0;
            while let Some(k) = l[from..].find("When") {
                let at = from + k;
                from = at + 4;
                let before = l[..at].chars().last();
                let after = l[at + 4..].chars().next();
                if before.is_some_and(ident) || after.is_some_and(ident) {
                    continue;
                }
                bad.push(format!("{file}.rs:{}: {}", n + 1, l.trim()));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "the mechanics layer picks sentences by their time only through the event bus \
         (mech/bus.rs, mech/battle/listen.rs): send an event instead (tests/events.rs WHEN_ALLOWED):\n{}",
        bad.join("\n")
    );
}
