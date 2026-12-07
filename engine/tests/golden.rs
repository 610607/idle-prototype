//! Battle golden (docs/design-v2-refactor.md §对照物): a fixed matrix of battles, each compared
//! byte for byte through a digest of its full recorded report (`record = true`, serialized the way
//! the web gets it). The engine refactor must not move any of them.
//!
//! `tests/golden/battles.json` holds one line per case: its name, a few plain numbers (so a diff
//! reads without the digests) and the digest (`kernel::hash::fnv64` of the report JSON). After an
//! intended change to combat or to the content, re-record with
//! `GOLDEN_BLESS=1 cargo test --test golden` and commit the file.
//!
//! The inputs are frozen in `tests/golden/inputs.json` (one line per case: name, the battle input,
//! and each unit's entity and definition id, which the input's JSON leaves out). They were built
//! once by the old big-map game's own builders (路线、守城、民兵、军械、条令、设施); keeping them as
//! data lets those systems go without losing the battle golden (重构第 0 步). A case is a battle
//! input like any other: add one by appending a line.
use idle_engine::kernel::entity::EntityId;
use idle_engine::kernel::hash::fnv64;
use idle_engine::mech::battle;
use idle_engine::mech::battle::report::{BattleInput, BattleReport, Outcome};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One frozen case.
#[derive(Deserialize)]
struct Frozen {
    name: String,
    /// Each unit's entity and definition id, allies first, then the waves in order.
    ids: Vec<(Option<u32>, String)>,
    input: BattleInput,
}

/// The frozen battles, in file order.
fn matrix() -> Vec<(String, BattleInput)> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/inputs.json");
    let text = std::fs::read_to_string(p).expect("tests/golden/inputs.json");
    let cases: Vec<Frozen> = serde_json::from_str(&text).expect("inputs.json parses");
    cases
        .into_iter()
        .map(|mut c| {
            let units = c
                .input
                .allies
                .iter_mut()
                .chain(c.input.waves.iter_mut().flatten());
            let mut n = 0;
            for (u, (entity, def)) in units.zip(&c.ids) {
                u.entity = entity.map(EntityId);
                u.def_id = def.clone();
                n += 1;
            }
            assert_eq!(n, c.ids.len(), "{}: ids and units differ in number", c.name);
            (c.name, c.input)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Case {
    name: String,
    outcome: Outcome,
    rounds: u32,
    waves_cleared: u8,
    total_waves: u8,
    /// Log entries in the report.
    log: usize,
    digest: String,
}

fn case(name: &str, r: &BattleReport) -> Case {
    Case {
        name: name.into(),
        outcome: r.outcome,
        rounds: r.rounds,
        waves_cleared: r.waves_cleared,
        total_waves: r.total_waves,
        log: r.log.len(),
        // Mentions in the log (docs/ref-contract.md) are not part of what a battle does.
        digest: fnv64(idle_engine::l10n::plain(&serde_json::to_string(r).unwrap()).as_bytes()),
    }
}

fn path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/battles.json")
}

fn line(c: &Case) -> String {
    serde_json::to_string(c).unwrap()
}

#[test]
fn battles_match_the_golden_file() {
    assert_eq!(
        idle_engine::l10n::locale(),
        idle_engine::l10n::DEFAULT,
        "the reports carry text: record and compare in the default language"
    );
    // 足迹核对开着跑（#215）：核对只看不改，结果和关着一样。
    let (now, audit) = battle::audit_footprints(|| {
        matrix()
            .iter()
            .map(|(name, input)| case(name, &battle::simulate(input)))
            .collect::<Vec<Case>>()
    });
    assert!(
        audit.misses.is_empty(),
        "steps wrote what their footprint (data/footprint.rs) does not declare:\n{}",
        audit.misses.join("\n")
    );
    for (verb, steps, wrote) in &audit.seen {
        eprintln!("footprint: {verb} ran {steps} steps, wrote {wrote:?}");
    }
    let mut names: Vec<&str> = now.iter().map(|c| c.name.as_str()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), now.len(), "case names repeat");
    // The matrix promises these endings whatever else changes.
    let outcome = |name: &str| now.iter().find(|c| c.name == name).unwrap().outcome;
    assert_eq!(outcome("wipe"), Outcome::Wipe);
    assert_eq!(outcome("retreat/emergency"), Outcome::Emergency);
    assert_eq!(outcome("retreat/planned"), Outcome::Planned);

    if std::env::var("GOLDEN_BLESS").is_ok() {
        let rows: Vec<String> = now.iter().map(|c| format!("  {}", line(c))).collect();
        std::fs::create_dir_all(path().parent().unwrap()).unwrap();
        std::fs::write(path(), format!("[\n{}\n]\n", rows.join(",\n"))).unwrap();
        return;
    }
    let text = std::fs::read_to_string(path()).expect("tests/golden/battles.json");
    let want: Vec<Case> = serde_json::from_str(&text).unwrap();
    let mut bad = Vec::new();
    for c in &now {
        match want.iter().find(|w| w.name == c.name) {
            None => bad.push(format!("{}: not in the golden file", c.name)),
            Some(w) if w != c => bad.push(format!(
                "{}:\n    golden {}\n    now    {}",
                c.name,
                line(w),
                line(c)
            )),
            Some(_) => {}
        }
    }
    for w in &want {
        if !now.iter().any(|c| c.name == w.name) {
            bad.push(format!(
                "{}: in the golden file, no longer in the matrix",
                w.name
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} battles differ from tests/golden/battles.json (if the change is intended: \
         `GOLDEN_BLESS=1 cargo test --test golden`):\n{}",
        bad.len(),
        now.len(),
        bad.join("\n")
    );
}

/// 两种推进对得上（docs/architecture.md“战斗层”，#206）：逐步推进时每一问都喂指令优先表的
/// 选择，打完的战报必须和自动战斗逐字节相同。每一步都从头带着已做的选择重放，所以这也查了
/// “停下、再接着打”。
#[test]
fn stepping_with_the_orders_matches_the_auto_battle() {
    let mut asked = 0usize;
    for (name, input) in matrix() {
        let auto = serde_json::to_string(&battle::simulate(&input)).unwrap();
        let mut picks: Vec<battle::Pick> = Vec::new();
        let report = loop {
            match battle::step(&input, &picks) {
                battle::Progress::Asking(ask) => {
                    assert!(
                        ask.options.iter().any(|o| o.same(&ask.preset)),
                        "{name}: the orders' pick {:?} is not among the options",
                        ask.preset
                    );
                    picks.push(ask.preset);
                }
                battle::Progress::Done(r) => break r,
            }
        };
        asked += picks.len();
        assert_eq!(
            serde_json::to_string(&report).unwrap(),
            auto,
            "{name}: stepping with the orders' picks gave another report"
        );
    }
    assert!(asked > 0, "nobody was asked anything");
}

/// 选择者真的在选：同一场仗里，换一个优先表不会挑的选择，战报跟着变；不在可选项里的选择当作
/// 优先表的选择。
#[test]
fn a_different_pick_changes_the_fight() {
    let (_, input) = matrix()
        .into_iter()
        .find(|(_, i)| i.waves.len() == 1)
        .expect("a one-wave battle");
    let auto = serde_json::to_string(&battle::simulate(&input)).unwrap();
    let battle::Progress::Asking(first) = battle::step(&input, &[]) else {
        panic!("the battle asked nothing");
    };
    // 不在可选项里：当作优先表的选择，结果不变。
    let bogus = battle::Pick::Skill {
        skill: "no_such_skill".into(),
        target: 0,
        order: None,
    };
    let mut picks = vec![bogus];
    let same = loop {
        match battle::step(&input, &picks) {
            battle::Progress::Asking(a) => picks.push(a.preset),
            battle::Progress::Done(r) => break r,
        }
    };
    assert_eq!(serde_json::to_string(&same).unwrap(), auto);
    // 第一问就不再行动（或者换个目标）：战报不同。
    let other = first
        .options
        .iter()
        .find(|o| !matches!(o, battle::Pick::Retreat) && !o.same(&first.preset))
        .cloned()
        .expect("another option");
    let mut picks = vec![other];
    let changed = loop {
        match battle::step(&input, &picks) {
            battle::Progress::Asking(a) => picks.push(a.preset),
            battle::Progress::Done(r) => break r,
        }
    };
    assert_ne!(serde_json::to_string(&changed).unwrap(), auto);
}
