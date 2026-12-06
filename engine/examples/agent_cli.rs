//! Command line for the text client (`idle_engine::client::textui`): prints the board and a numbered
//! menu, runs menu numbers or JSON commands, and advances time. Same engine and save format as
//! the web client. `agent_cli` with no arguments prints the usage. Every `do` is appended to
//! `<save>.log` as JSONL. Settings: AGENT_HOURS (default 72), AGENT_NORESEARCH=1 (control group),
//! AGENT_LANG (default zh-CN). `agent_cli session …` is the play-session protocol
//! (docs/eval-interface.md, `textui::session`): fixed visit schedule, menu ids, feel and scores.
use idle_engine::client::api::Engine;
use idle_engine::client::textui::session::{
    self, Action, Feel, Observation, Schedule, Score, Setup,
};
use idle_engine::client::textui::{self, Options, MAX_WAIT};
use idle_engine::mech::state::Phase;
use idle_engine::t;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn options() -> Options {
    Options {
        hours: std::env::var("AGENT_HOURS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(72),
        research: std::env::var("AGENT_NORESEARCH").is_err(),
    }
}

fn fail(msg: String) -> ! {
    eprintln!("{msg}");
    std::process::exit(2);
}

fn load(path: &str) -> Engine {
    let s = fs::read_to_string(path).unwrap_or_else(|_| fail(t!("cli.run.no_save", path = path)));
    Engine::load(s.trim()).unwrap_or_else(|e| fail(t!("cli.run.bad_save", err = e)))
}

fn save(e: &Engine, path: &str) {
    fs::write(path, e.save()).unwrap();
}

fn log(path: &str, entry: serde_json::Value) {
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{path}.log"))
        .unwrap();
    writeln!(f, "{entry}").unwrap();
}

fn show(e: &mut Engine, since: i64, opts: &Options) {
    print!("{}", textui::board(e, since, opts));
    let m = textui::menu(e, opts);
    print!("{}", textui::menu_text(e, &m));
}

/// `agent_cli session new|obs|act|serve DIR …` (docs/eval-interface.md); the logic is
/// `textui::session`, this only reads flags and prints.
fn session_cli(a: &[String]) {
    let sub = a.get(2).map(String::as_str).unwrap_or("");
    let dir = PathBuf::from(a.get(3).cloned().unwrap_or_default());
    if dir.as_os_str().is_empty() {
        fail(t!("cli.run.usage"));
    }
    let rest: Vec<String> = a.iter().skip(4).cloned().collect();
    let json = rest.iter().any(|x| x == "--json");
    let print = |o: &Observation| {
        if json {
            println!("{}", serde_json::to_string(o).unwrap());
        } else {
            print!("{}", session::render(o));
        }
    };
    // A refused action changes nothing: show the same visit with the reason.
    let refused = |err: String| -> ! {
        match session::observe(&dir) {
            Ok(mut o) => {
                o.results = vec![err];
                print(&o);
                std::process::exit(1);
            }
            Err(_) => fail(err),
        }
    };
    let mut i = 0;
    let next = |i: &mut usize| -> String {
        *i += 1;
        rest.get(*i)
            .cloned()
            .unwrap_or_else(|| fail(t!("cli.session.err.arg", arg = rest[*i - 1])))
    };
    match sub {
        "new" => {
            let mut s = Setup {
                lang: std::env::var("AGENT_LANG")
                    .unwrap_or_else(|_| idle_engine::l10n::DEFAULT.into()),
                ..Setup::default()
            };
            while i < rest.len() {
                match rest[i].as_str() {
                    "--seed" => {
                        let v = next(&mut i);
                        s.seed = v
                            .parse()
                            .unwrap_or_else(|_| fail(t!("cli.session.err.arg", arg = v)));
                    }
                    "--schedule" => {
                        s.schedule = Schedule::parse(&next(&mut i)).unwrap_or_else(|e| fail(e))
                    }
                    "--hours" => {
                        let v = next(&mut i);
                        s.hours = v
                            .parse()
                            .unwrap_or_else(|_| fail(t!("cli.session.err.hours", s = v)));
                    }
                    "--player" => s.player = next(&mut i),
                    "--no-research" => s.research = false,
                    "--json" => {}
                    x => fail(t!("cli.session.err.arg", arg = x)),
                }
                i += 1;
            }
            print(&session::create(&dir, &s).unwrap_or_else(|e| fail(e)));
        }
        "obs" => print(&session::observe(&dir).unwrap_or_else(|e| fail(e))),
        "act" => {
            let mut act = Action::default();
            let (mut feel, mut why) = (None::<String>, None::<String>);
            while i < rest.len() {
                match rest[i].as_str() {
                    "--action" => {
                        let v = next(&mut i);
                        let base: Action = serde_json::from_str(&v)
                            .unwrap_or_else(|e| refused(t!("cli.session.err.bad_action", err = e)));
                        act.pick.extend(base.pick);
                        act.commands.extend(base.commands);
                        act.feel = base.feel.or(act.feel);
                        act.scores = base.scores.or(act.scores);
                    }
                    "--pick" => act.pick.extend(
                        next(&mut i)
                            .split(',')
                            .map(str::trim)
                            .filter(|x| !x.is_empty())
                            .map(String::from),
                    ),
                    // Not JSON: kept as text, so it fails as an item of the visit.
                    "--cmd" => {
                        let v = next(&mut i);
                        act.commands
                            .push(serde_json::from_str(&v).unwrap_or(serde_json::Value::String(v)));
                    }
                    "--feel" => feel = Some(next(&mut i)),
                    "--why" => why = Some(next(&mut i)),
                    "--score" => {
                        let v = next(&mut i);
                        let (dim, rest) = v
                            .split_once('=')
                            .unwrap_or_else(|| fail(t!("cli.session.err.score_arg", s = v)));
                        let (n, why) = rest.split_once(':').unwrap_or((rest, ""));
                        let score = n
                            .trim()
                            .parse()
                            .unwrap_or_else(|_| fail(t!("cli.session.err.score_arg", s = v)));
                        act.scores.get_or_insert_with(Default::default).insert(
                            dim.trim().to_string(),
                            Score {
                                score,
                                why: why.to_string(),
                            },
                        );
                    }
                    "--json" => {}
                    x => fail(t!("cli.session.err.arg", arg = x)),
                }
                i += 1;
            }
            if feel.is_some() || why.is_some() {
                let old = act.feel.take().unwrap_or(Feel {
                    label: String::new(),
                    text: String::new(),
                });
                act.feel = Some(Feel {
                    label: feel.unwrap_or(old.label),
                    text: why.unwrap_or(old.text),
                });
            }
            match session::act(&dir, &act) {
                Ok(o) => print(&o),
                Err(err) => refused(err),
            }
        }
        "serve" => {
            let stdin = std::io::stdin();
            session::serve(&dir, stdin.lock(), std::io::stdout().lock())
                .unwrap_or_else(|e| fail(e));
        }
        _ => fail(t!("cli.run.usage")),
    }
}

fn main() {
    if let Ok(lang) = std::env::var("AGENT_LANG") {
        idle_engine::l10n::set_locale(&lang).unwrap_or_else(|e| fail(e));
    }
    let opts = options();
    let a: Vec<String> = std::env::args().collect();
    let cmd = a.get(1).map(String::as_str).unwrap_or("");
    let path = a.get(2).cloned().unwrap_or_default();
    let num = |i: usize, d: i64| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    match cmd {
        "session" => session_cli(&a),
        "new" => {
            let seed = num(3, 0) as u64;
            let map = a
                .iter()
                .position(|x| x == "--map")
                .map(|k| a.get(k + 1).cloned().unwrap_or_default());
            let mut e = match map {
                Some(m) => textui::new_map_game(seed, &m)
                    .unwrap_or_else(|err| fail(t!("cli.run.bad_map", map = m, err = err))),
                None => textui::new_game(seed),
            };
            textui::claim_tasks(&mut e);
            save(&e, &path);
            let since = e.state.time - 1;
            show(&mut e, since, &opts);
        }
        "show" => {
            let mut e = load(&path);
            if a.iter().any(|x| x == "--json") {
                // The view with its references and sentence segments (docs/ref-contract.md).
                println!("{}", e.view_json());
                return;
            }
            let since = e.state.time - MAX_WAIT * 3600;
            show(&mut e, since, &opts);
        }
        "info" => print!("{}", textui::info(&mut load(&path))),
        "term" => {
            let json = a.iter().any(|x| x == "--json");
            let q: Vec<String> = a
                .get(3..)
                .unwrap_or_default()
                .iter()
                .filter(|x| *x != "--json")
                .cloned()
                .collect();
            let mut e = load(&path);
            if json {
                println!("{}", textui::term_json(&mut e, &q.join(" ")));
            } else {
                print!("{}", textui::term(&mut e, &q.join(" ")));
            }
        }

        "summary" => println!("{}", textui::summary(&mut load(&path))),
        "do" => {
            let mut e = load(&path);
            let start = e.state.time;
            let m = textui::menu(&mut e, &opts);
            let (mut picks, mut json) = (Vec::<usize>::new(), Vec::<String>::new());
            let (mut wait, mut note) = (0i64, String::new());
            let mut secs = 0i64;
            let mut i = 3;
            while i < a.len() {
                let next = a.get(i + 1).cloned().unwrap_or_default();
                match a[i].as_str() {
                    "--json" => {
                        json.push(next);
                        i += 1;
                    }
                    "--wait" => {
                        wait = next.parse().unwrap_or(0);
                        i += 1;
                    }
                    "--wait-secs" | "--secs" => {
                        secs = next.parse().unwrap_or(0);
                        i += 1;
                    }
                    "--note" => {
                        note = next;
                        i += 1;
                    }
                    "--route" => {
                        let route: Vec<serde_json::Value> = a
                            .get(i + 2)
                            .map(|r| r.split(',').map(|x| x.trim().into()).collect())
                            .unwrap_or_default();
                        let squad: serde_json::Value =
                            next.parse::<u32>().map(Into::into).unwrap_or(next.into());
                        json.push(
                            serde_json::json!({"cmd": "sortie", "squad": squad, "anchors": route, "repeat": true})
                                .to_string(),
                        );
                        i += 2;
                    }
                    s => picks.extend(s.split(',').filter_map(|p| p.trim().parse::<usize>().ok())),
                }
                i += 1;
            }
            let mut done = vec![];
            for n in &picks {
                let line = match m.get(n.wrapping_sub(1)) {
                    Some(it) => match textui::run(&mut e, &it.cmd, &opts) {
                        Ok(()) => t!("cli.run.ok", n = n, label = it.label),
                        Err(err) => t!("cli.run.fail", n = n, label = it.label, err = err),
                    },
                    None => t!("cli.run.no_item", n = n),
                };
                println!("{line}");
                done.push(line);
            }
            for j in &json {
                // 格子标签按这一局当前这张图的棋盘读（#245）。
                let c = idle_engine::data::board::on(e.state.cycle.board, || textui::parse_json(j));
                let r = c.and_then(|c| textui::run(&mut e, &c, &opts));
                let line = match r {
                    Ok(()) => t!("cli.run.json_ok", json = j),
                    Err(err) => t!("cli.run.json_fail", json = j, err = err),
                };
                println!("{line}");
                done.push(line);
            }
            // `--wait` counts the map's own unit (hours on a random map, seconds on a fast map
            // such as the tutorial); `--wait-secs` always counts seconds. Together they stop at
            // the longest single wait and at the end of the played hours.
            let v = e.view();
            let unit = textui::wait_unit(&v);
            let left = if v.phase == Phase::Active {
                (opts.hours * 3600 - (e.state.time - v.started_at)).max(0)
            } else {
                0
            };
            let total = (wait.max(0) * unit + secs.max(0))
                .min(textui::max_wait_secs(&v))
                .min(left);
            if total > 0 {
                let now = e.state.time;
                e.advance(now + total);
                println!("{}", textui::waited_text(&v, total));
            }
            // The log keeps the old fields: whole hours in `wait`, the rest in `secs`.
            let (wait, secs) = if unit == 1 {
                (0, total)
            } else {
                (total / 3600, total % 3600)
            };
            let claimed = textui::claim_tasks(&mut e);
            if !claimed.is_empty() {
                let tasks = claimed.join(&t!("cli.sep.list"));
                println!("{}", t!("cli.run.tasks_claimed", tasks = tasks));
            }
            save(&e, &path);
            let sum = textui::summary(&mut e);
            log(
                &path,
                serde_json::json!({"picks": picks, "json": json, "wait": wait, "secs": secs, "note": note,
                    "results": done, "summary": sum}),
            );
            println!();
            let v = e.view();
            if textui::hour(&e, &v) >= opts.hours {
                print!("{}", textui::board(&mut e, start, &opts));
                println!("{}", t!("cli.run.time_up", summary = sum));
            } else {
                show(&mut e, start, &opts);
            }
        }
        "scenes" | "scene" | "debug" | "export" | "fight" => debug_cli(&a, &opts),
        _ => fail(format!(
            "{}\n{}",
            t!("cli.run.usage"),
            t!("cli.debug.usage")
        )),
    }
}

/// The debug entries (docs/debug.md): scenes, debug commands, export, the battle sandbox. Not
/// player commands: they mark the game as a debug game, and play sessions never reach them.
fn debug_cli(a: &[String], opts: &Options) {
    let cmd = a[1].as_str();
    let arg = |i: usize| {
        a.get(i)
            .cloned()
            .unwrap_or_else(|| fail(t!("cli.debug.usage")))
    };
    match cmd {
        "scenes" => {
            for name in Engine::scene_names() {
                let doc = idle_engine::data::scene::get(name)
                    .and_then(|d| d.ok())
                    .and_then(|d| d.head.doc)
                    .unwrap_or_default();
                println!("{}", t!("cli.debug.scene_line", name = name, doc = doc));
            }
        }
        "scene" => {
            let (name, path) = (arg(2), arg(3));
            let built = if name.ends_with(".json") {
                let text = fs::read_to_string(&name)
                    .unwrap_or_else(|_| fail(t!("cli.run.no_save", path = name)));
                Engine::scene_from_json(&text, textui::T0, textui::DEVICE)
            } else {
                Engine::scene(&name, textui::T0, textui::DEVICE)
            };
            let mut e = built.unwrap_or_else(|err| fail(t!("cli.debug.bad_scene", err = err)));
            save(&e, &path);
            let since = e.state.time - MAX_WAIT * 3600;
            show(&mut e, since, opts);
        }
        "debug" => {
            let path = arg(2);
            let mut e = load(&path);
            let start = e.state.time;
            for j in a.iter().skip(3) {
                let ack: serde_json::Value = serde_json::from_str(&e.debug_json(j)).unwrap();
                if ack["ok"].as_bool() == Some(true) {
                    println!("{}", t!("cli.debug.ok", json = j));
                } else {
                    let err = ack["error"].as_str().unwrap_or_default().to_string();
                    println!("{}", t!("cli.debug.fail", json = j, err = err));
                }
                if let Some(r) = ack.get("report") {
                    print_fight(r);
                }
            }
            save(&e, &path);
            println!();
            show(&mut e, start, opts);
        }
        "export" => println!("{}", load(&arg(2)).export_scene()),
        "fight" => {
            let mut e = load(&arg(2));
            let spec = arg(3);
            let body = spec.trim().trim_start_matches('{').trim_start();
            let json = if body.starts_with('}') {
                r#"{"dbg":"fight"}"#.to_string()
            } else {
                format!(r#"{{"dbg":"fight",{body}"#)
            };
            let ack: serde_json::Value = serde_json::from_str(&e.debug_json(&json)).unwrap();
            match ack.get("report") {
                Some(r) => print_fight(r),
                None => fail(t!(
                    "cli.debug.fail",
                    json = spec,
                    err = ack["error"].as_str().unwrap_or_default()
                )),
            }
        }
        _ => fail(t!("cli.debug.usage")),
    }
}

/// A battle report's log, one line per entry, indented by cause depth, then the result.
fn print_fight(r: &serde_json::Value) {
    for e in r["log"].as_array().into_iter().flatten() {
        let pad = "  ".repeat(e["depth"].as_u64().unwrap_or(0) as usize);
        println!(
            "{:>4} {}{}",
            e["id"],
            pad,
            e["text"].as_str().unwrap_or_default()
        );
    }
    let outcome: Option<idle_engine::mech::battle::report::Outcome> =
        serde_json::from_value(r["outcome"].clone()).ok();
    println!(
        "{}",
        t!(
            "cli.debug.fight_result",
            outcome = textui::outcome(outcome),
            cleared = r["waves_cleared"],
            total = r["total_waves"],
            rounds = r["rounds"]
        )
    );
}
