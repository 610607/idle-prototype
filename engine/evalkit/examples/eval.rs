//! Numbers evaluation (docs/balance-eval.md). Output is metric ids and numbers only, so it diffs
//! cleanly and reads the same for people and LLMs.
//!
//! ```text
//! cargo run --release --example eval -- run [persona] [--start fresh|tutorial|home [--think S]] [--seeds N] [--hours H] [--until hours|plateau[:W[:tol]]] [--cycles N] [--patch JSON] [--out FILE] [--sessions OUTDIR]
//! cargo run --release --example eval -- session DIR… [--out FILE]   # replay play sessions (docs/eval-interface.md)
//! cargo run --release --example eval -- session DIR… --bless        # add a missing view_sha / re-record save_sha
//! cargo run --release --example eval -- check FILE [GOALS]       # goal checks (eval/goals.json)
//! cargo run --release --example eval -- review RUN… [--base FILE] [--out REPORT.md] [--bless]   # the evaluator
//! cargo run --release --example eval -- compare A B              # paired by seed, 90% bootstrap CI
//! cargo run --release --example eval -- compare A B --exact      # every metric and command count equal, or exit 1
//! cargo run --release --example eval -- golden [--bless]         # byte-exact hourly traces (eval/golden/)
//! cargo run --release --example eval -- numbers                  # L0: encounter curve D(r)
//! cargo run --release --example eval -- calibrate [lab|field] [persona] [--seeds N]   # L1
//! cargo run --release --example eval -- model [--seeds N]        # combat model vs simulation
//! cargo run --release --example eval -- pace [--vs RUN] [--squads N] [--patch JSON]  # pacing model
//! cargo run --release --example eval -- price [--bless]          # 词条 price card (eval/prices.json)
//! cargo run --release --example eval -- timeline SEED [persona] [--hours H] [--patch JSON]
//! cargo run --release --example eval -- payoff SEED [persona] [--hours H] [--patch JSON]   # 爽点时间轴
//! cargo run --release --example eval -- metrics [RUN.json]      # metric registry (eval/metrics.json)
//! cargo run --release --example eval -- tutorial [--think S] [--seeds N]   # chapter-one walkthrough, seconds to each milestone
//! cargo run --release --example eval -- tutorial --check                   # replay the standard walkthrough (eval/tutorial_walk.json)
//! cargo run --release --example eval -- tutorial --record [--seed N] [--think S]   # re-record it (keeps its windows)
//! ```
//!
//! Personas: `greedy` (the reference bot: nearest ring first), `explorer` (deepest winnable target
//! first), `builder` (economy first), `turtle` (defense first), `scholar` (research first),
//! `tactician` (greedy plus squad care); `@N` acts only every N hours (`greedy@4`).
//! `--patch` overrides balance.json fields for this process (`data::patch_balance`).

/// mimalloc 比系统的分配器快：一局对局里分配和释放占三成左右（callgrind），结果不受影响。
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use evalkit::run::{self, Persona, RunFile};
use evalkit::{
    calib, fmt, golden, model, payoff, price, read_run, registry, review, session, stats, synergy,
};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn print_summary(f: &RunFile) {
    println!(
        "# persona {} · {} seeds · {} h{}",
        f.persona,
        f.seeds.len(),
        f.hours,
        f.patch
            .as_ref()
            .map(|p| format!(" · patch {p}"))
            .unwrap_or_default()
    );
    println!(
        "{:<28} {:>7} {:>8} {:>8} {:>8}",
        "metric", "reached", "p10", "p50", "p90"
    );
    for (id, v) in &f.metrics {
        let s = registry::summary(id, v);
        println!(
            "{:<28} {:>3}/{:<3} {:>8} {:>8} {:>8}",
            id,
            s.reached,
            s.n,
            fmt(s.p10),
            fmt(s.p50),
            fmt(s.p90)
        );
    }
    let cosmetic = evalkit::review::cosmetic_commands();
    let all: Vec<String> = idle_engine::client::textui::samples()
        .iter()
        .map(idle_engine::client::textui::cmd_name)
        .filter(|c| !cosmetic.contains(c))
        .collect();
    let unused: Vec<&String> = all
        .iter()
        .filter(|c| !f.commands.contains_key(*c))
        .collect();
    println!("commands.used {:?}", f.commands);
    println!("commands.never {unused:?}");
}

/// Seed-by-seed differences B − A for every metric both runs have on both sides.
fn compare(a: &RunFile, b: &RunFile) {
    println!(
        "# compare {} ({}) → {} ({})",
        a.persona,
        a.patch.as_deref().unwrap_or("base"),
        b.persona,
        b.patch.as_deref().unwrap_or("base")
    );
    println!(
        "{:<28} {:>8} {:>8} {:>9} {:>17}  {:>5} {:>7} {:>7}",
        "metric", "A p50", "B p50", "Δ p50", "90% CI", "pairs", "A has", "B has"
    );
    for (id, va) in &a.metrics {
        let Some(vb) = b.metrics.get(id) else {
            continue;
        };
        let (sa, sb) = (registry::summary(id, va), registry::summary(id, vb));
        // Seeds with a value on each side: a change in how often something happens at all (first
        // reach of a ring) shows here even though those seeds cannot be paired.
        let has = |s: &stats::Summary| format!("{}/{}", s.reached, s.n);
        let d = review::delta(a, b, id);
        let (med, ci, pairs) = match &d {
            None => ("-".to_string(), "-".to_string(), 0),
            Some(d) => (
                fmt(d.med),
                format!("[{}, {}]", fmt(d.lo), fmt(d.hi)),
                d.pairs,
            ),
        };
        let moved = d.as_ref().is_some_and(review::Delta::moved);
        println!(
            "{:<28} {:>8} {:>8} {:>9} {:>17}  {:>5} {:>7} {:>7}{}",
            id,
            fmt(sa.p50),
            fmt(sb.p50),
            med,
            ci,
            pairs,
            has(&sa),
            has(&sb),
            if moved || sa.reached != sb.reached {
                "  *"
            } else {
                ""
            }
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => {
            let persona = args
                .get(1)
                .filter(|a| !a.starts_with("--"))
                .map(|p| Persona::parse(p).unwrap_or_else(|| panic!("unknown persona {p}")))
                .unwrap_or(Persona::REFERENCE);
            let n: u64 = arg(&args, "--seeds").map_or(20, |s| s.parse().unwrap());
            let until = arg(&args, "--until").unwrap_or_else(|| "hours".into());
            // A plateau run plays until the score is flat, at most `--hours` (default two weeks).
            let default_h = if until.starts_with("plateau") {
                336
            } else {
                72
            };
            let hours: i64 = arg(&args, "--hours").map_or(default_h, |s| s.parse().unwrap());
            let stop = run::Stop::parse(&until, hours)
                .unwrap_or_else(|| panic!("--until: hours or plateau[:W[:tol]], not {until}"));
            let patch = arg(&args, "--patch");
            if let Some(p) = &patch {
                idle_engine::data::patch_balance(p).unwrap();
            }
            let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
            let seeds: Vec<u64> = (0..n).collect();
            let sessions = arg(&args, "--sessions").map(std::path::PathBuf::from);
            let think: i64 = arg(&args, "--think").map_or(1, |s| s.parse().unwrap());
            let from = arg(&args, "--start").unwrap_or_else(|| "fresh".into());
            let start = run::Start::parse(&from, think)
                .unwrap_or_else(|| panic!("--start: fresh, tutorial or home, not {from}"));
            // `--cycles N`: every seed plays N cycles back to back, each until `--until`.
            let cycles: u32 = arg(&args, "--cycles").map_or(1, |s| s.parse().unwrap());
            let mut f = if cycles > 1 {
                assert!(
                    start == run::Start::Fresh && sessions.is_none(),
                    "--cycles: only from a fresh start, without --sessions"
                );
                run::run_cycles(persona, &seeds, stop, threads, cycles)
            } else {
                run::run_from(persona, &seeds, stop, threads, sessions.as_deref(), start)
            };
            f.patch = patch;
            f.build = Some(idle_engine::mech::fingerprint());
            print_summary(&f);
            if let Some(out) = arg(&args, "--out") {
                std::fs::write(&out, serde_json::to_string_pretty(&f).unwrap()).unwrap();
                println!("→ {out}");
            }
            if let Some(dir) = &sessions {
                println!("→ sessions in {}", dir.display());
            }
        }
        Some("session") => {
            // Every argument but `--out FILE` and `--bless` is a session directory.
            let mut dirs = Vec::new();
            let mut rest = args.iter().skip(1);
            while let Some(a) = rest.next() {
                if a == "--out" {
                    rest.next();
                } else if a != "--bless" {
                    dirs.push(std::path::PathBuf::from(a));
                }
            }
            let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
            if args.iter().any(|a| a == "--bless") {
                let mut refused = 0;
                for (dir, r) in session::bless_dirs(&dirs, threads) {
                    let what = match r {
                        Ok(session::Blessed::Unchanged) => "unchanged".to_string(),
                        Ok(session::Blessed::ViewAdded) => "view_sha added".to_string(),
                        Ok(session::Blessed::SaveRerecorded) => "save_sha re-recorded".to_string(),
                        Ok(session::Blessed::Refused(why)) | Err(why) => {
                            refused += 1;
                            format!("left untouched: {why}")
                        }
                    };
                    println!("# session {} · {what}", dir.display());
                }
                if refused > 0 {
                    println!("{refused} session(s) left untouched");
                    std::process::exit(1);
                }
                return;
            }
            let (f, outcomes) = session::replay_dirs(&dirs, threads).unwrap_or_else(|e| {
                eprintln!("error: {e}");
                std::process::exit(1);
            });
            for o in &outcomes {
                println!(
                    "# session {} · seed {} · {} · save {} · view {}",
                    o.dir.display(),
                    o.seed,
                    if o.stale.is_some() {
                        "stale"
                    } else {
                        "replayed"
                    },
                    o.digest,
                    o.view
                );
            }
            print_summary(&f);
            if let Some(out) = arg(&args, "--out") {
                std::fs::write(&out, serde_json::to_string_pretty(&f).unwrap()).unwrap();
                println!("→ {out}");
            }
        }
        Some("check") => {
            let f = read_run(args.get(1).expect("run file"));
            let goals = args.get(2).cloned().unwrap_or(review::goals_path());
            if !review::check(&f, &goals) {
                std::process::exit(1);
            }
        }
        Some("review") => {
            let files: Vec<RunFile> = args[1..]
                .iter()
                .take_while(|a| !a.starts_with("--"))
                .map(|p| read_run(p))
                .collect();
            assert!(!files.is_empty(), "review: give one or more run files");
            if args.iter().any(|a| a == "--bless") {
                std::fs::create_dir_all(review::baseline_dir()).unwrap();
                for f in &files {
                    let p = review::baseline_path(&f.persona);
                    std::fs::write(&p, serde_json::to_string_pretty(f).unwrap()).unwrap();
                    println!("baseline {} → {p}", f.persona);
                }
                return;
            }
            let base = arg(&args, "--base");
            let (report, ok) = review::review(&files, base.as_deref(), &review::goals_path());
            match arg(&args, "--out") {
                Some(out) => {
                    std::fs::write(&out, &report).unwrap();
                    println!("→ {out}");
                }
                None => print!("{report}"),
            }
            if !ok {
                std::process::exit(1);
            }
        }
        Some("compare") => {
            let files: Vec<&String> = args[1..].iter().filter(|a| !a.starts_with("--")).collect();
            let a = read_run(files.first().expect("run file A"));
            let b = read_run(files.get(1).expect("run file B"));
            if args.iter().any(|a| a == "--exact") {
                // The same games, key for key (refactors): no statistics.
                let diff = a.exact_diff(&b);
                println!(
                    "# compare --exact {} → {} · {} metrics · {} commands",
                    files[0],
                    files[1],
                    a.metrics.len(),
                    a.commands.len()
                );
                for d in &diff {
                    println!("{d}");
                }
                if diff.is_empty() {
                    println!("exact: equal");
                } else {
                    println!("exact: {} keys differ", diff.len());
                    std::process::exit(1);
                }
                return;
            }
            compare(&a, &b);
        }
        Some("golden") => {
            idle_engine::mech::economy::verify_memo();
            if !golden::check(args.iter().any(|a| a == "--bless")) {
                std::process::exit(1);
            }
        }
        Some("tutorial") => {
            use evalkit::tutorial;
            if args.iter().any(|a| a == "--record") {
                let s = tutorial::load_standard_or_default();
                let seed: u64 = arg(&args, "--seed").map_or(s.0, |x| x.parse().unwrap());
                let think: i64 = arg(&args, "--think").map_or(s.1, |x| x.parse().unwrap());
                let outside = tutorial::record(seed, think);
                println!("→ {}", tutorial::standard_path());
                for o in &outside {
                    println!("outside its window: {o}");
                }
                if !outside.is_empty() {
                    std::process::exit(1);
                }
                return;
            }
            if args.iter().any(|a| a == "--check") {
                idle_engine::mech::economy::verify_memo();
                let s = tutorial::load_standard();
                let bad = tutorial::check_standard(&s);
                let r = tutorial::replay_standard(&s).ok();
                println!(
                    "standard walkthrough {} · seed {} · think {} s · {} commands",
                    tutorial::standard_path(),
                    s.seed,
                    s.think,
                    s.commands.len()
                );
                for (k, [lo, hi]) in &s.windows {
                    let now = r.as_ref().and_then(|r| r.at.get(k));
                    println!(
                        "  {k:<16} {:>5}  window {lo}..{hi}  recorded {}",
                        now.map_or("-".into(), |t| t.to_string()),
                        s.recorded.get(k).map_or("-".into(), |t| t.to_string())
                    );
                }
                for (ch, max) in tutorial::idle_limits() {
                    let now = r.as_ref().and_then(|r| r.idle.get(ch));
                    println!(
                        "  idle {ch:<11} {:>5}  limit {max}",
                        now.map_or("-".into(), |t| t.to_string())
                    );
                }
                for id in tutorial::promising_hints() {
                    let kept = r.as_ref().is_some_and(|r| {
                        r.promised.contains(&id)
                            && !r
                                .broken
                                .iter()
                                .any(|b| b.starts_with(&format!("hint {id} ")))
                    });
                    println!(
                        "  promise {id:<16} {}",
                        if kept { "kept" } else { "BROKEN" }
                    );
                }
                for b in &bad {
                    println!("FAIL {b}");
                }
                if !bad.is_empty() {
                    std::process::exit(1);
                }
                return;
            }
            let think: i64 = arg(&args, "--think").map_or(1, |s| s.parse().unwrap());
            let seeds: u64 = arg(&args, "--seeds").map_or(4, |s| s.parse().unwrap());
            tutorial::print(think, seeds);
        }
        Some("scorer") => {
            // 打分式打法（evalkit/src/scorer.rs）：`--theta` 是 JSON 或装着 JSON 的文件。
            let theta = arg(&args, "--theta").map_or_else(evalkit::scorer::Theta::default, |t| {
                let s = std::fs::read_to_string(&t).unwrap_or(t);
                evalkit::scorer::Theta::from_json(&s).unwrap()
            });
            let n: u64 = arg(&args, "--seeds").map_or(8, |s| s.parse().unwrap());
            let hours: i64 = arg(&args, "--hours").map_or(96, |s| s.parse().unwrap());
            let every: i64 = arg(&args, "--every").map_or(1, |s| s.parse().unwrap());
            let seeds: Vec<u64> = (0..n).collect();
            evalkit::scorer::print(&theta, &seeds, hours, every);
        }
        Some(cmd @ ("search" | "sample")) => {
            // 参数搜索（evalkit/src/search.rs）：sep-CMA-ES，存档写到 `--out`；`sample` 是在参数
            // 盒子里均匀抽 `--n` 组（默认 280），给分布报告补“一般玩家”那头。
            let mut o = evalkit::search::Options::default();
            let num = |k: &str| arg(&args, k).map(|s| s.parse::<f64>().unwrap());
            if let Some(x) = num("--pop") {
                o.pop = x as usize;
            }
            if let Some(x) = num("--gens") {
                o.gens = x as usize;
            }
            if let Some(x) = num("--seeds") {
                o.seeds = x as usize;
            }
            if let Some(x) = num("--hours") {
                o.hours = x as i64;
            }
            if let Some(x) = num("--every") {
                o.every = x as i64;
            }
            if let Some(x) = num("--sigma") {
                o.sigma = x;
            }
            if let Some(x) = num("--rng") {
                o.rng = x as u64;
            }
            if let Some(x) = num("--lambda") {
                o.lambda = x;
            }
            if let Some(x) = arg(&args, "--out") {
                o.out = x;
            }
            // `--variant base|damage20|no_carriage`：对照组（#209，evalkit/src/variant.rs）。
            if let Some(x) = arg(&args, "--variant") {
                o.variant = evalkit::variant::Variant::parse(&x)
                    .unwrap_or_else(|| panic!("--variant: base, damage20 or no_carriage, not {x}"));
            }
            o.variant.install().unwrap();
            if cmd == "search" {
                evalkit::search::run(&o);
            } else {
                evalkit::search::sample(&o, num("--n").map_or(280, |x| x as usize));
            }
        }
        Some("dist") => {
            // 分布报告（evalkit/src/dist.rs）：读 `eval search` 的目录，不重跑。
            // 可以给几个目录（搜索的和 `eval sample` 的），合在一起算。
            let mut dirs: Vec<String> = Vec::new();
            let mut i = 1;
            while i < args.len() {
                if args[i].starts_with("--") {
                    i += 2;
                } else {
                    dirs.push(args[i].clone());
                    i += 1;
                }
            }
            if dirs.is_empty() {
                dirs.push("target/search".into());
            }
            let hours: f64 = arg(&args, "--hours").map_or(72.0, |s| s.parse().unwrap());
            evalkit::dist::print(&dirs, hours);
        }
        Some("numbers") => calib::numbers(),
        Some("pace") => {
            if let Some(p) = arg(&args, "--patch") {
                idle_engine::data::patch_balance(&p).unwrap();
            }
            let bot = arg(&args, "--vs").map(|f| read_run(&f));
            let every = bot
                .as_ref()
                .and_then(|f| Persona::parse(&f.persona))
                .map_or(1, |p| p.every);
            let squads: f64 = arg(&args, "--squads").map_or(1.0, |s| s.parse().unwrap());
            let seeds: Vec<u64> = (0..8).collect();
            model::pace(&model::profile(), &seeds, every, squads, bot.as_ref());
        }
        Some("price") => {
            // `--variant damage20`：只量对照组开局修正的强度（#209），不出整张价目表。
            if let Some(v) = arg(&args, "--variant") {
                let v = evalkit::variant::Variant::parse(&v)
                    .unwrap_or_else(|| panic!("--variant: base, damage20 or no_carriage, not {v}"));
                println!("{}: {} 环当量", v.name(), price::variant(v));
                return;
            }
            let card = price::card();
            price::print(&card, &price::load());
            if args.iter().any(|a| a == "--bless") {
                price::bless(&card);
            }
        }
        Some("timeline") => {
            let seed: u64 = args.get(1).map_or(0, |s| s.parse().unwrap());
            let persona = args
                .get(2)
                .filter(|a| !a.starts_with("--"))
                .map(|p| Persona::parse(p).unwrap_or_else(|| panic!("unknown persona {p}")))
                .unwrap_or(Persona::REFERENCE);
            let hours: i64 = arg(&args, "--hours").map_or(72, |s| s.parse().unwrap());
            if let Some(p) = arg(&args, "--patch") {
                idle_engine::data::patch_balance(&p).unwrap();
            }
            run::timeline(seed, persona, hours);
        }
        Some("metrics") => registry::print(args.get(1).map(|f| read_run(f)).as_ref()),
        Some("payoff") => {
            let seed: u64 = args.get(1).map_or(0, |s| s.parse().unwrap());
            let persona = args
                .get(2)
                .filter(|a| !a.starts_with("--"))
                .map(|p| Persona::parse(p).unwrap_or_else(|| panic!("unknown persona {p}")))
                .unwrap_or(Persona::REFERENCE);
            let hours: i64 = arg(&args, "--hours").map_or(168, |s| s.parse().unwrap());
            if let Some(p) = arg(&args, "--patch") {
                idle_engine::data::patch_balance(&p).unwrap();
            }
            payoff::print(seed, persona, hours);
        }
        Some("model") => {
            let p = model::profile();
            model::print_profile(&p);
            model::report_model("lab.traits", &model::lab_rows(&p));
            let n: u64 = arg(&args, "--seeds").map_or(8, |s| s.parse().unwrap());
            let seeds: Vec<u64> = (0..n).collect();
            model::report_model(
                "field.greedy",
                &calib::field_model(Persona::REFERENCE, &seeds, &p),
            );
        }
        Some("calibrate") => {
            let which = args.get(1).map(String::as_str).unwrap_or("all");
            if which == "lab" || which == "all" {
                for (label, traits) in [
                    ("lab.bare", synergy::Traits::Bare),
                    ("lab.traits", synergy::Traits::Random),
                ] {
                    let xs = calib::lab(traits);
                    let samples: Vec<_> = xs.iter().map(|x| x.1.clone()).collect();
                    calib::report(label, &samples);
                    calib::lab_by_rung(&xs);
                    calib::class_residuals(&xs);
                    println!();
                }
            }
            if which == "field" || which == "all" {
                let persona = args
                    .get(2)
                    .filter(|a| !a.starts_with("--"))
                    .map(|p| Persona::parse(p).unwrap_or_else(|| panic!("unknown persona {p}")))
                    .unwrap_or(Persona::REFERENCE);
                let n: u64 = arg(&args, "--seeds").map_or(8, |s| s.parse().unwrap());
                let seeds: Vec<u64> = (0..n).collect();
                let xs = calib::field(persona, &seeds);
                let samples: Vec<_> = xs
                    .iter()
                    .filter(|x| x.1 == "full")
                    .map(|x| x.2.clone())
                    .collect();
                calib::report(&format!("field.{}", persona.name()), &samples);
                calib::field_by_hour(&xs);
            }
        }
        _ => {
            eprintln!(
                "usage: eval run|session|check|review|compare|golden|numbers|calibrate … (see the top of engine/evalkit/examples/eval.rs)"
            );
            std::process::exit(2);
        }
    }
}
