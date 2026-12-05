//! 实验（单向记账预研）：把资源从“每次结算逐刻加”换成“账本闭式算”，看参考玩家的 24 小时轨迹
//! 还是不是逐字节一样，以及哪里会坏。
//!
//! 账本只收三种记录，全部带位置（时刻 + 这一刻里的第几步）：
//! - 速率记录：标签侧（局面）变了以后，经济数的每小时产出、结算间隔、仓库上限、是否在跑。
//! - 一次性入账：所有走 `GameState::gain` 的进账（毛额 + 当时的上限），账本自己按上限截。
//! - 花费：两次进账之间余额的变化（命令、规章、战斗里扣的），原样记下。
//! 两条记录之间的结算由账本按“格点数 × 速率 + 余数”闭式算出，不逐次走。
//!
//! 每一步（时钟的每个步骤、每条规章、机器人每回合、每次 advance 开头）前后都拿账本和局面里的
//! 余额、余数对一遍。`--replace` 时局面自己的结算付款作废，余额和余数一律用账本的值覆盖，再和
//! `eval/golden/trace-greedy.json` 对照每小时的界面和事件摘要。
//!
//! 用法（在 `engine/`）：
//! `cargo run --profile fast -p evalkit --example ledger_lab -- [--persona greedy] [--hours 24]
//!   [--replace] [--patch '{"econ_interval":10}'] [--out DIR]`
//! `--out` 时写出 `rates.jsonl`（速率记录）、`settles.jsonl`（每次结算）、`segs.jsonl`（有资金
//! 变动的步骤）、`surges.jsonl`（来潮时威胁里库存那一项的影响）、`summary.json`。
use evalkit::golden;
use evalkit::run::{self, Persona, T0};
use idle_engine::client::api::Engine;
use idle_engine::client::view::event_view;
use idle_engine::data::{Res, Resources};
use idle_engine::kernel::clock::{self, Timeline};
use idle_engine::kernel::hash::fnv64;
use idle_engine::mech::registry::{BEATS, RULES};
use idle_engine::mech::state::{ledger_probe, GameState};
use idle_engine::mech::wiring::Frame;
use idle_engine::mech::{economy, pace, pressure, score};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const STEP: i64 = 300;
/// 命令、advance 开头：排在这一刻所有时钟步骤之后。
const AFTER: u8 = 50;

fn v(r: &Resources) -> Vec<i64> {
    Res::all().map(|k| r[k]).collect()
}

#[derive(Default)]
struct Ledger {
    bal: Vec<i64>,
    carry: Vec<i64>,
    pos: (i64, u8),
    rate: Vec<i64>,
    per_hour: i64,
    interval: i64,
    paused: i64,
    cap: Vec<i64>,
    running: bool,
    settle_phase: u8,
    // 读数
    jumps: u64,
    settles: u64,
    capped_settles: u64,
    fallback: u64,
    settle_log: Vec<serde_json::Value>,
}

impl Ledger {
    /// 闭式推进到位置 `p`：`(t, settle_phase)` 落在 (pos, p] 里、且在结算格点上的每个 t 结算一次。
    fn advance_to(&mut self, p: (i64, u8)) {
        if p <= self.pos {
            return;
        }
        if self.running {
            let sp = self.settle_phase;
            let first = if self.pos.1 < sp {
                self.pos.0
            } else {
                self.pos.0 + 1
            };
            let last = if p.1 >= sp { p.0 } else { p.0 - 1 };
            if last >= first {
                let iv = self.interval.max(1);
                let k =
                    (last - self.paused).div_euclid(iv) - (first - 1 - self.paused).div_euclid(iv);
                if k > 0 {
                    self.jumps += 1;
                    self.settles += k as u64;
                    self.pay(k, last);
                }
            }
        }
        self.pos = p;
    }

    fn pay(&mut self, k: i64, last: i64) {
        let unit = 10_000 * self.per_hour.max(1);
        let mut hit = false;
        for i in 0..self.bal.len() {
            let (inc, c) = (self.rate[i], self.carry[i]);
            if inc >= 0 && c >= 0 {
                let total = c + k * inc;
                let paid = total / unit;
                self.carry[i] = total % unit;
                let b = self.bal[i];
                if paid > 0 && b <= self.cap[i] {
                    if b + paid > self.cap[i] {
                        hit = true;
                    }
                    self.bal[i] = (b + paid).min(self.cap[i]);
                } else if paid > 0 {
                    hit = true;
                }
            } else {
                // 负速率或负余数：Rust 的整除向零截，闭式和逐次不等价，逐次走。
                self.fallback += 1;
                for _ in 0..k {
                    let total = self.carry[i] + inc;
                    let paid = total / unit;
                    self.carry[i] = total % unit;
                    self.gain_one(i, paid, self.cap[i]);
                }
            }
        }
        if hit {
            self.capped_settles += 1;
        }
        self.settle_log
            .push(json!({"t": last - T0, "k": k, "bal": self.bal, "capped": hit}));
    }

    fn gain_one(&mut self, i: usize, g: i64, cap: i64) {
        let was = self.bal[i];
        let now = was + g;
        self.bal[i] = if now > cap { was.max(cap) } else { now };
    }
}

#[derive(Default)]
struct Stats {
    segs: u64,
    checks: u64,
    mismatches: u64,
    first_mismatch: Option<String>,
    rate_records: u64,
    cap_records: u64,
    gains: u64,
    capped_gains: u64,
    spends: u64,
    bypass: u64,
    by_source: BTreeMap<String, (u64, u64)>, // (进账次数, 花费次数)
    rule_fires: BTreeMap<String, (u64, u64)>, // (次数, 其中落在结算那一刻的)
    surges: u64,
    surges_stock_matters: u64,
    surge_log: Vec<serde_json::Value>,
    seg_log: Vec<serde_json::Value>,
    mismatch_log: Vec<serde_json::Value>,
    records: Vec<serde_json::Value>,
    lazy: bool,
    pending: (i64, u8),
    instants: Vec<u64>,
    busy: Vec<u64>,
    rate_log: Vec<serde_json::Value>,
    replace: bool,
}

struct W<'a> {
    s: &'a mut GameState,
    led: &'a mut Ledger,
    st: &'a mut Stats,
}

fn check(s: &mut GameState, led: &mut Ledger, st: &mut Stats, at: &str) {
    st.checks += 1;
    let (b, c) = (v(&s.cycle.resources), s.cycle.carry.clone());
    if b != led.bal || c != led.carry {
        st.mismatches += 1;
        if st.first_mismatch.is_none() {
            st.first_mismatch = Some(format!(
                "{at} t={} engine bal {b:?} carry {c:?} / ledger bal {:?} carry {:?}",
                s.time - T0,
                led.bal,
                led.carry
            ));
        }
        st.mismatch_log.push(json!({"t": s.time - T0, "at": at, "engine": b, "ledger": led.bal, "ecarry": c, "lcarry": led.carry, "rate": led.rate, "cap": led.cap, "per_hour": led.per_hour}));
        if !st.replace {
            // 对不上时按局面重新对齐，下一处对不上另算一次。
            led.bal = b;
            led.carry = c;
        }
    }
    if st.replace {
        for (i, r) in Res::all().enumerate() {
            s.cycle.resources[r] = led.bal[i];
        }
        s.cycle.carry = led.carry.clone();
    }
}

/// 标签侧写速率记录：这一步之后经济数、上限、结算间隔变了没有。
fn record(s: &GameState, led: &mut Ledger, st: &mut Stats) {
    let p = pace::of(&s.cycle);
    let rate = economy::calc(s).income.clone();
    let cap = v(&s.cycle.storage_cap());
    let running = s.running();
    let changed = rate != led.rate
        || p.settles_per_hour() != led.per_hour
        || p.econ_interval != led.interval
        || s.cycle.paused_secs != led.paused
        || running != led.running;
    if changed || cap != led.cap {
        st.records.push(
            json!({"t": s.time - T0, "k": "rate", "rate": rate, "cap": cap, "running": running}),
        );
    }
    if changed {
        st.rate_records += 1;
        st.rate_log.push(json!({"t": s.time - T0, "ph": led.pos.1, "rate": rate, "per_hour": p.settles_per_hour(), "interval": p.econ_interval}));
    }
    if cap != led.cap {
        st.cap_records += 1;
    }
    led.rate = rate;
    led.per_hour = p.settles_per_hour();
    led.interval = p.econ_interval;
    led.paused = s.cycle.paused_secs;
    led.cap = cap;
    led.running = running;
}

/// 一步的前半：账本闭式推进到这一步的位置，和局面对一遍。
fn pre(s: &mut GameState, led: &mut Ledger, st: &mut Stats, p: (i64, u8), at: &str) -> Vec<i64> {
    // 结算这一步：账本在这一步之后才付（`post` 里推进到这个位置），这里只推进到它前面。
    // `--lazy`：账本只在有记录（进账、花费、速率变化）时和小时末推进、对照，中间的结算一次跳过去。
    st.pending = p;
    if !st.lazy {
        led.advance_to(if at == "settle" { (p.0, p.1 - 1) } else { p });
        check(s, led, st, at);
    }
    ledger_probe::start(s);
    v(&s.cycle.resources)
}

/// 一步的后半：把这一步里的进账（毛额）和花费记进账本，再对一遍，然后写速率记录。
fn post(
    s: &mut GameState,
    led: &mut Ledger,
    st: &mut Stats,
    s0: Vec<i64>,
    src: &str,
    settle: bool,
) {
    let notes = ledger_probe::take();
    let t = s.time;
    if settle {
        if st.lazy {
            st.segs += 1;
            return;
        }
        led.advance_to((t, led.settle_phase));
    }
    if st.lazy && !settle {
        let p = st.pending;
        let moved = !notes.is_empty() || s0 != v(&s.cycle.resources);
        if !moved {
            // 没动钱：只看速率变没变，变了就先把账本推到这一步再记。
            let p_rate = pace::of(&s.cycle);
            let rate = economy::calc(s).income.clone();
            let cap = v(&s.cycle.storage_cap());
            if rate != led.rate
                || cap != led.cap
                || p_rate.econ_interval != led.interval
                || s.running() != led.running
            {
                led.advance_to(p);
                record(s, led, st);
            }
            st.segs += 1;
            return;
        }
        led.advance_to(p);
    }
    if !settle {
        let mut cur = s0;
        let mut gains = 0;
        let mut spends = 0;
        let spend = |led: &mut Ledger, st: &mut Stats, from: &[i64], to: &[i64]| -> u64 {
            let d: Vec<i64> = from.iter().zip(to).map(|(a, b)| b - a).collect();
            if d.iter().any(|x| *x != 0) {
                st.records
                    .push(json!({"t": t - T0, "k": "spend", "v": d, "src": src}));
            }
            let mut any = false;
            for i in 0..from.len() {
                let d = to[i] - from[i];
                if d != 0 {
                    any = true;
                    if d > 0 {
                        st.bypass += 1;
                    }
                    led.bal[i] += d;
                }
            }
            any as u64
        };
        for (before, gross, cap, after) in &notes {
            spends += spend(led, st, &cur, &v(before));
            let (g, c) = (v(gross), v(cap));
            st.records
                .push(json!({"t": t - T0, "k": "gain", "v": g, "cap": c, "src": src}));
            let mut clipped = false;
            for i in 0..g.len() {
                let want = led.bal[i] + g[i];
                led.gain_one(i, g[i], c[i]);
                clipped |= led.bal[i] != want;
            }
            gains += 1;
            st.capped_gains += clipped as u64;
            cur = v(after);
        }
        spends += spend(led, st, &cur, &v(&s.cycle.resources));
        st.gains += gains;
        st.spends += spends;
        if gains + spends > 0 {
            let e = st.by_source.entry(src.to_string()).or_default();
            e.0 += gains;
            e.1 += spends;
            st.seg_log
                .push(json!({"t": t - T0, "src": src, "gains": gains, "spends": spends}));
        }
    }
    check(s, led, st, src);
    record(s, led, st);
    st.segs += 1;
}

impl Timeline for W<'_> {
    type Frame = Frame;
    fn now(&self) -> i64 {
        self.s.now()
    }
    fn set_now(&mut self, t: i64) {
        self.s.set_now(t)
    }
    fn running(&self) -> bool {
        self.s.running()
    }
    fn begin(&mut self) {
        let p = (self.s.time, AFTER);
        let s0 = pre(self.s, self.led, self.st, p, "begin");
        self.s.begin();
        post(self.s, self.led, self.st, s0, "begin", false);
    }
    fn frame(&self) -> Frame {
        self.s.frame()
    }
    fn next_event(&self, f: &Frame) -> i64 {
        self.s.next_event(f)
    }
    fn due(&self, f: &Frame, t: i64) -> bool {
        self.s.due(f, t)
    }
    fn instant(&mut self, f: &Frame, t: i64) {
        let h = ((t - T0 - 1).max(0) / 3600) as usize;
        if self.st.instants.len() <= h {
            self.st.instants.resize(h + 1, 0);
            self.st.busy.resize(h + 1, 0);
        }
        self.st.instants[h] += 1;
        self.st.busy[h] += self.s.due(f, t) as u64;
        let settle_time = (t - f.paused_secs).rem_euclid(f.pace.econ_interval.max(1)) == 0;
        for (i, b) in BEATS.iter().enumerate() {
            let p = (t, i as u8);
            if b.name == "standing_rules" {
                let on = self.s.org.rules.clone();
                for r in RULES {
                    if !on.get(r.id).copied().unwrap_or(false) {
                        continue;
                    }
                    let s0 = pre(self.s, self.led, self.st, p, r.id);
                    let before = v(&self.s.cycle.resources);
                    (r.run)(self.s);
                    let fired = v(&self.s.cycle.resources) != before;
                    post(
                        self.s,
                        self.led,
                        self.st,
                        s0,
                        &format!("rule:{}", r.id),
                        false,
                    );
                    if fired {
                        let e = self.st.rule_fires.entry(r.id.to_string()).or_default();
                        e.0 += 1;
                        e.1 += settle_time as u64;
                    }
                }
                continue;
            }
            if b.name == "surge" && (b.due)(self.s, f, t) {
                surge_probe(self.s, self.st);
            }
            let s0 = pre(self.s, self.led, self.st, p, b.name);
            (b.step)(self.s, f, t);
            post(self.s, self.led, self.st, s0, b.name, b.name == "settle");
        }
    }
}

/// 来潮时：威胁里“库存”那一项（统计分数的 stock）去掉后，来潮强度变不变。
fn surge_probe(s: &GameState, st: &mut Stats) {
    st.surges += 1;
    let stock = score::breakdown(s)
        .iter()
        .find(|i| i.id == "stock")
        .map_or(0, |i| i.value);
    let th = pressure::threat(s);
    let with = pressure::surge_strength_bp(pressure::threat_level_bp(th));
    let without = pressure::surge_strength_bp(pressure::threat_level_bp((th - stock).max(0)));
    if with != without {
        st.surges_stock_matters += 1;
    }
    st.surge_log.push(json!({"t": s.time - T0, "threat": th, "stock": stock, "with_bp": with, "without_bp": without}));
}

fn drain(e: &Engine, seen: &mut u32, text: &mut String) -> usize {
    let mut n = 0;
    for ev in e.state.events.iter().filter(|ev| ev.id > *seen) {
        text.push_str(&event_view(ev).text);
        text.push('\n');
        n += 1;
    }
    *seen = e.state.events.last().map_or(*seen, |ev| ev.id.max(*seen));
    n
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let flag = |k: &str| args.iter().any(|a| a == k);
    if let Some(p) = opt("--patch") {
        idle_engine::data::patch_balance(&p).unwrap();
    }
    let persona = Persona::parse(&opt("--persona").unwrap_or("greedy".into())).unwrap();
    let hours: i64 = opt("--hours").map_or(24, |h| h.parse().unwrap());
    let out = opt("--out");
    let mut st = Stats {
        replace: flag("--replace"),
        lazy: flag("--lazy"),
        ..Default::default()
    };
    let golden_file = golden::read(&persona.name()).ok();

    let started = std::time::Instant::now();
    let (mut e, mut bot) = run::new_game(golden::SEED, persona);
    let mut led = Ledger {
        bal: v(&e.state.cycle.resources),
        carry: e.state.cycle.carry.clone(),
        pos: (e.state.time, AFTER),
        settle_phase: BEATS.iter().position(|b| b.name == "settle").unwrap() as u8,
        ..Default::default()
    };
    record(&e.state, &mut led, &mut st);
    let mut seen = 0;
    let mut text = String::new();
    let n0 = drain(&e, &mut seen, &mut text);
    let mut hour_bal = vec![v(&e.state.cycle.resources)];
    let mut rows = vec![(
        0,
        fnv64(e.view_json().as_bytes()),
        fnv64(text.as_bytes()),
        n0,
    )];
    for h in 1..=hours {
        let mut text = String::new();
        let mut n = 0;
        if (h - 1) % persona.every == 0 {
            let p = (e.state.time, AFTER);
            let s0 = pre(&mut e.state, &mut led, &mut st, p, "bot");
            bot.step(&mut e);
            post(&mut e.state, &mut led, &mut st, s0, "bot", false);
            n += drain(&e, &mut seen, &mut text);
        }
        let t0 = T0 + (h - 1) * 3600;
        for k in 1..=3600 / STEP {
            let mut w = W {
                s: &mut e.state,
                led: &mut led,
                st: &mut st,
            };
            clock::advance(&mut w, t0 + k * STEP);
            n += drain(&e, &mut seen, &mut text);
        }
        // 小时末：账本推进到这一刻（之后的步骤里会再对）。
        led.advance_to((e.state.time, AFTER));
        check(&mut e.state, &mut led, &mut st, "hour_end");
        hour_bal.push(v(&e.state.cycle.resources));
        rows.push((
            h,
            fnv64(e.view_json().as_bytes()),
            fnv64(text.as_bytes()),
            n,
        ));
    }
    let secs = started.elapsed().as_secs_f64();

    let mut golden_diff = None;
    let mut golden_rows = 0;
    if let Some(g) = &golden_file {
        for (h, view, events, n) in &rows {
            if let Some(w) = g.trace.iter().find(|x| x.h == *h) {
                golden_rows += 1;
                if (&w.view, &w.events, w.n) != (view, events, *n) && golden_diff.is_none() {
                    golden_diff = Some(*h);
                }
            }
        }
    }
    let summary = json!({
        "persona": persona.name(),
        "hours": hours,
        "replace": st.replace,
        "patch": opt("--patch"),
        "secs": secs,
        "segments": st.segs,
        "checks": st.checks,
        "mismatches": st.mismatches,
        "first_mismatch": st.first_mismatch,
        "golden_rows_compared": golden_rows,
        "golden_first_diff_hour": golden_diff,
        "ledger_jumps": led.jumps,
        "settlements": led.settles,
        "settles_per_jump": led.settles as f64 / led.jumps.max(1) as f64,
        "capped_settles": led.capped_settles,
        "fallback_components": led.fallback,
        "rate_records": st.rate_records,
        "cap_records": st.cap_records,
        "gains": st.gains,
        "capped_gains": st.capped_gains,
        "spends": st.spends,
        "bypass": st.bypass,
        "by_source": st.by_source,
        "rule_fires": st.rule_fires,
        "lazy": st.lazy,
        "instants_per_hour": st.instants,
        "due_instants_per_hour": st.busy,
        "surges": st.surges,
        "surges_stock_matters": st.surges_stock_matters,
        "final_balance": led.bal,
        "hour_bal": hour_bal,
        "resources": Res::all().map(|r| r.id().to_string()).collect::<Vec<_>>(),
    });
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    if let Some(dir) = out {
        std::fs::create_dir_all(&dir).unwrap();
        let dump = |name: &str, rows: &[serde_json::Value]| {
            let mut f = std::fs::File::create(format!("{dir}/{name}")).unwrap();
            for r in rows {
                writeln!(f, "{r}").unwrap();
            }
        };
        dump("rates.jsonl", &st.rate_log);
        dump("settles.jsonl", &led.settle_log);
        dump("segs.jsonl", &st.seg_log);
        dump("surges.jsonl", &st.surge_log);
        dump("mismatch.jsonl", &st.mismatch_log);
        dump("records.jsonl", &st.records);
        std::fs::write(
            format!("{dir}/summary.json"),
            serde_json::to_string_pretty(&summary).unwrap(),
        )
        .unwrap();
    }
}
