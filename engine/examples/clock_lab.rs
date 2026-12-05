//! 实验（M9 家与远征，关联 #245、#257）：一个时钟同时驱动“家”和“远征”两张大地图，
//! 两张图各自暂停、远征的大事按玩家选的提前量自动暂停、小地图按步推进而它的父图跟着走。
//!
//! 只用可复用层：`kernel::clock` 的 `Timeline`（墙钟）、`kernel::rng`、`kernel::save`（存档信封）、
//! `rules::timed`（“每隔多久”）。不碰游戏层和内容。
//!
//! 时间模型：
//! - 世界只有一个墙钟（现实时间）。每张大地图有自己的“图内时间”，只在这张图运行时跟着墙钟走。
//! - 每张图有三种状态：运行（图内时间跟墙钟 1:1）、暂停（玩家暂停或大事自动暂停，图内时间不动）、
//!   逐步（玩家在这张图的某个小地图里，图内时间只随小地图的步数走，每步 `STEP_SECS` 秒）。
//! - 图里的一切（小队来回、产出升级、敌军出发和到达、来潮）都按图内时间排；玩家的命令也排在图内
//!   时间上（“到图内某时刻执行”，立即执行就是“下一秒”）。所以一张图在图内时间上的经过只取决于它
//!   自己的命令，和墙钟上什么时候暂停、暂停多久无关（暂停不变性，`check` 的第五项）。
//! - 两张图只在两处交汇：出发（家里的队员和补给在家的某个图内时刻离开）和回家（远征在它的图内时刻
//!   结束，人和战利品在那一刻的墙钟对应的家图内时刻落地）。回家是唯一按墙钟落到另一张图上的事。
//! - 资源走单向账本（每张图一本）：图里的规则只往账本追加带图内时刻的“速率变化”和“一次性入账”，
//!   从不读余额；余额 = 记录按时间闭式折算（有上限、不低于零）。只有玩家命令（建造）读余额。
//! - 大事（远征的敌军攻城、家的来潮）提前 `lead` 秒自动暂停这张图（玩家给每类大事选提前量，
//!   或选“自动打”不暂停）。最短提前 1 秒：暂停发生在那一刻的事都做完以后。玩家在这张图的小地图里
//!   时（逐步），自动暂停只发一条提醒，不停（玩家本来就在一步步操作）。
//!
//! 同一刻里的先后（墙钟一刻）：先家后远征；一张图里先大事（来潮、敌军到达），再小队到达目标、
//! 小队回到据点、小队出发、产出升级、敌军出发、玩家命令、回家的人落地，同类按实体编号；
//! 这一刻的事做完后再查自动暂停。小地图一步：小队先走，敌人按编号走，再按编号结算相邻的战斗，
//! 然后父图推进一步的时间。
//!
//! 用法（在 `engine/`）：
//! `cargo run --profile fast --example clock_lab -- check --size m --seeds 5`
//! `cargo run --profile fast --example clock_lab -- cost --size l`
//! `check` 逐项对照，每项打一行 JSON；`cost` 打一行耗时 JSON。`--naive` 让同一刻里的事按实体在
//! 存放表里的位置处理（不按编号），用来确认“与存放顺序无关”这一项真能抓到问题。
//! `--trace` 时第一处不同的那两行记录也打出来。
use idle_engine::kernel::clock::{self, Timeline};
use idle_engine::kernel::rng::Rng;
use idle_engine::kernel::save::{self, Saved};
use idle_engine::rules::timed;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::time::Instant;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const HOUR: i64 = 3600;
/// 大地图上走一格的图内秒数（移动极便宜）。
const TILE_SECS: i64 = 6;
/// 敌军走一格的图内秒数。
const ARMY_TILE_SECS: i64 = 60;
const REST: i64 = 1200;
const HURT_REST: i64 = 3600;
const WAVE_EVERY: i64 = 6 * HOUR;
const ARMY_EVERY: i64 = 4 * HOUR;
/// 小地图一步对应的父图图内秒数。
const STEP_SECS: i64 = 30;
const SMALL: i32 = 15;
/// 账本记录超过这么多条就折进检查点。
const FOLD_AT: usize = 256;
const GOLD: usize = 0;
const SUPPLY: usize = 1;
const NRES: usize = 2;
const HOME: usize = 0;
const EXP: usize = 1;
/// 大事的种类：0 来潮（家），1 敌军攻城（远征）。
const WAVE: usize = 0;
const ASSAULT: usize = 1;

// ---------------------------------------------------------------- 记录

/// 一条记录流：条数、FNV 指纹；`--trace` 时另存原文（不进存档）。
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Log {
    n: u64,
    h: u64,
    #[serde(skip)]
    lines: Option<Vec<String>>,
}

impl Log {
    fn new(trace: bool) -> Log {
        Log {
            n: 0,
            h: 0xcbf2_9ce4_8422_2325,
            lines: trace.then(Vec::new),
        }
    }
    fn put(&mut self, s: String) {
        for b in s.as_bytes().iter().chain(b"\n") {
            self.h ^= *b as u64;
            self.h = self.h.wrapping_mul(0x0100_0000_01b3);
        }
        self.n += 1;
        if let Some(v) = &mut self.lines {
            v.push(s);
        }
    }
    fn key(&self) -> (u64, u64) {
        (self.n, self.h)
    }
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 按键取随机数：结果只取决于键（种子、实体编号、第几次），和谁先处理无关。
fn keyed(seed: u64, parts: &[u64]) -> Rng {
    let mut z = seed;
    for p in parts {
        z = mix(z ^ p.wrapping_add(0x9E37_79B9_7F4A_7C15));
    }
    Rng::new(z)
}

// ---------------------------------------------------------------- 单向账本

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
enum RecK {
    /// 每秒产出变化（千分单位）。
    Rate(i64),
    /// 一次性入账（千分单位，可负）。
    Lump(i64),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
struct Rec {
    t: i64,
    res: u8,
    k: RecK,
}

/// 单向账本：规则只 `append`，余额只由玩家命令用 `balance` 读。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Ledger {
    cap: [i64; NRES],
    /// 检查点：这一刻的余额和速率，之前的记录都已折进来。
    base_t: i64,
    bal: [i64; NRES],
    rate: [i64; NRES],
    recs: Vec<Rec>,
    /// 全部记录（只在对照时留，不进存档），给逐秒积分对照用。
    #[serde(skip)]
    audit: Option<Vec<Rec>>,
}

fn clampi(v: i64, cap: i64) -> i64 {
    v.max(0).min(cap)
}

impl Ledger {
    fn new(audit: bool) -> Ledger {
        Ledger {
            cap: [20_000_000_000, 500_000_000],
            base_t: 0,
            bal: [50_000_000, 100_000_000],
            rate: [0; NRES],
            recs: Vec::new(),
            audit: audit.then(Vec::new),
        }
    }
    fn append(&mut self, t: i64, res: usize, k: RecK) {
        debug_assert!(self.recs.last().map_or(t >= self.base_t, |r| r.t <= t));
        let r = Rec {
            t,
            res: res as u8,
            k,
        };
        self.recs.push(r);
        if let Some(a) = &mut self.audit {
            a.push(r);
        }
        if self.recs.len() >= FOLD_AT {
            let (bal, rate) = self.fold_to(t);
            self.bal = bal;
            self.rate = rate;
            self.base_t = t;
            self.recs.clear();
        }
    }
    fn fold_to(&self, t: i64) -> ([i64; NRES], [i64; NRES]) {
        let (mut bal, mut rate, mut at) = (self.bal, self.rate, self.base_t);
        for r in self.recs.iter().filter(|r| r.t <= t) {
            for i in 0..NRES {
                bal[i] = clampi(bal[i] + rate[i] * (r.t - at), self.cap[i]);
            }
            at = r.t;
            let i = r.res as usize;
            match r.k {
                RecK::Rate(d) => rate[i] += d,
                RecK::Lump(x) => bal[i] = clampi(bal[i] + x, self.cap[i]),
            }
        }
        for i in 0..NRES {
            bal[i] = clampi(bal[i] + rate[i] * (t - at), self.cap[i]);
        }
        (bal, rate)
    }
    /// 闭式余额（只给玩家命令和对照用）。
    fn balance(&self, t: i64) -> [i64; NRES] {
        assert!(t >= self.base_t);
        self.fold_to(t).0
    }
}

/// 对照：按全部记录逐秒积分，和闭式余额比。
fn integrate(cap: [i64; NRES], start: [i64; NRES], recs: &[Rec], t: i64) -> [i64; NRES] {
    let (mut bal, mut rate) = (start, [0i64; NRES]);
    let mut k = 0;
    let mut now = 0;
    loop {
        while k < recs.len() && recs[k].t == now {
            let r = recs[k];
            let i = r.res as usize;
            match r.k {
                RecK::Rate(d) => rate[i] += d,
                RecK::Lump(x) => bal[i] = clampi(bal[i] + x, cap[i]),
            }
            k += 1;
        }
        if now == t {
            return bal;
        }
        for i in 0..NRES {
            bal[i] = clampi(bal[i] + rate[i], cap[i]);
        }
        now += 1;
    }
}

// ---------------------------------------------------------------- 大地图

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum EKind {
    Squad,
    Producer,
    Army,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct Ent {
    id: u32,
    kind: EKind,
    at: u32,
    target: u32,
    ver: u32,
    trips: u32,
    walking: bool,
    hurt: bool,
    level: u32,
    /// 敌军到达的图内时刻。
    arrive: i64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Assault,
    Reach,
    Back,
    Depart,
    Upgrade,
    Order(u32),
    Land(u32),
}

impl What {
    fn phase(self) -> u8 {
        match self {
            What::Assault => 1,
            What::Reach => 2,
            What::Back => 3,
            What::Depart => 4,
            What::Upgrade => 5,
            What::Order(_) => 7,
            What::Land(_) => 8,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Ev {
    t: i64,
    phase: u8,
    id: u32,
    ver: u32,
    what: What,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
enum Order {
    /// 花金子建一座产出（读余额：只有玩家命令可以）。
    Build { cost: i64, tile: u32 },
    /// 结束远征，人和战利品回家。
    End,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Running,
    /// 玩家暂停；`auto` 为自动暂停（大事的键）。
    Paused {
        auto: bool,
    },
    Stepped,
}

/// 回家的东西：人（带着编号）和战利品。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Haul {
    crew: Vec<u32>,
    gold: i64,
    supply: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Map {
    which: usize,
    seed: u64,
    now: i64,
    mode: Mode,
    side: i32,
    base: u32,
    /// 实体按存放顺序（可以被打乱，结果不该变）。
    ents: Vec<Ent>,
    #[serde(skip)]
    idx: BTreeMap<u32, usize>,
    queue: BinaryHeap<Reverse<Ev>>,
    orders: Vec<Order>,
    hauls: Vec<Haul>,
    ledger: Ledger,
    /// 每类大事的提前量；None = 自动打，不暂停。
    lead: [Option<i64>; 2],
    /// 已经为它自动暂停过（或提醒过）的大事：(种类, 编号, 图内时刻)。
    warned: BTreeSet<(usize, u32, i64)>,
    next_id: u32,
    /// 一次自动暂停顺带覆盖之后这么多秒里的大事（0 = 每件大事各停一次）。
    merge: i64,
    autos: u64,
    notices: u64,
    /// 墙钟上各状态的秒数：运行、玩家暂停、自动暂停、逐步。
    mode_secs: [i64; 4],
    looted: i64,
    ended: bool,
    /// 这张图结束时要送回家的东西。
    outbox: Option<Haul>,
    log: Log,
    instants: u64,
    events: u64,
}

fn tile(side: i32, x: i32, y: i32) -> u32 {
    (y * side + x) as u32
}

fn xy(side: i32, t: u32) -> (i32, i32) {
    (t as i32 % side, t as i32 / side)
}

fn dist(side: i32, a: u32, b: u32) -> i64 {
    let (ax, ay) = xy(side, a);
    let (bx, by) = xy(side, b);
    ((ax - bx).abs() + (ay - by).abs()) as i64
}

struct Ctx<'a> {
    naive: bool,
    ctl: &'a mut Log,
    wall: i64,
}

impl Map {
    fn new(which: usize, seed: u64, side: i32, trace: bool, audit: bool) -> Map {
        let mut m = Map {
            which,
            seed: mix(seed ^ (which as u64 + 1)),
            now: 0,
            mode: Mode::Running,
            side,
            base: tile(side, side / 2, side / 2),
            ents: Vec::new(),
            idx: BTreeMap::new(),
            queue: BinaryHeap::new(),
            orders: Vec::new(),
            hauls: Vec::new(),
            ledger: Ledger::new(audit),
            lead: [Some(600), Some(600)],
            warned: BTreeSet::new(),
            next_id: ((which as u32) + 1) << 24,
            merge: 0,
            autos: 0,
            notices: 0,
            mode_secs: [0; 4],
            looted: 0,
            ended: false,
            outbox: None,
            log: Log::new(trace),
            instants: 0,
            events: 0,
        };
        m.reindex();
        m
    }

    fn reindex(&mut self) {
        self.idx = self
            .ents
            .iter()
            .enumerate()
            .map(|(k, e)| (e.id, k))
            .collect();
    }

    fn alloc(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn push(&mut self, t: i64, id: u32, ver: u32, what: What) {
        assert!(t > self.now, "map event must be in the future");
        self.queue.push(Reverse(Ev {
            t,
            phase: what.phase(),
            id,
            ver,
            what,
        }));
    }

    fn insert(&mut self, e: Ent) {
        self.idx.insert(e.id, self.ents.len());
        self.ents.push(e);
    }

    fn remove(&mut self, id: u32) -> Option<Ent> {
        let k = self.idx.remove(&id)?;
        let e = self.ents.swap_remove(k);
        if k < self.ents.len() {
            let moved = self.ents[k].id;
            self.idx.insert(moved, k);
        }
        Some(e)
    }

    fn ent(&mut self, id: u32) -> Option<&mut Ent> {
        let k = *self.idx.get(&id)?;
        Some(&mut self.ents[k])
    }

    fn add_squad(&mut self, id: u32, ver: u32) {
        let base = self.base;
        self.insert(Ent {
            id,
            kind: EKind::Squad,
            at: base,
            target: base,
            ver,
            trips: 0,
            walking: false,
            hurt: false,
            level: 0,
            arrive: 0,
        });
        self.push(self.now + 1 + (id as i64 % 60), id, ver, What::Depart);
    }

    fn add_producer(&mut self, at: u32) {
        let id = self.alloc();
        self.insert(Ent {
            id,
            kind: EKind::Producer,
            at,
            target: at,
            ver: 0,
            trips: 0,
            walking: false,
            hurt: false,
            level: 1,
            arrive: 0,
        });
        self.ledger
            .append(self.now, GOLD, RecK::Rate(1000 + (id as i64 % 7) * 100));
        let mut r = keyed(self.seed, &[id as u64, 0]);
        self.push(
            self.now + 2 * HOUR + r.below(4 * HOUR as u32) as i64,
            id,
            0,
            What::Upgrade,
        );
    }

    /// 还没提醒过的大事：(种类, 编号, 图内时刻)。
    fn big(&self) -> Vec<(usize, u32, i64)> {
        let mut v = Vec::new();
        if self.which == HOME {
            let t = timed::next_after([WAVE_EVERY].into_iter(), self.now).unwrap();
            v.push((WAVE, 0, t));
        } else {
            for e in &self.ents {
                if e.kind == EKind::Army && e.arrive > self.now {
                    v.push((ASSAULT, e.id, e.arrive));
                }
            }
        }
        v
    }

    /// 下一次自动暂停（或提醒）的图内时刻（严格晚于现在）。
    fn next_trigger(&self) -> i64 {
        let mut best = i64::MAX;
        for (k, id, t) in self.big() {
            if let Some(l) = self.lead[k] {
                let tt = t - l;
                if tt > self.now && !self.warned.contains(&(k, id, t)) {
                    best = best.min(tt);
                }
            }
        }
        best
    }

    fn timers(&self) -> i64 {
        let mut p = Vec::new();
        if self.which == HOME {
            p.push(WAVE_EVERY);
        } else if !self.ended {
            p.push(ARMY_EVERY);
        }
        timed::next_after(p.into_iter(), self.now).unwrap_or(i64::MAX)
    }

    fn next(&self) -> i64 {
        let q = self.queue.peek().map_or(i64::MAX, |r| r.0.t);
        q.min(self.timers()).min(self.next_trigger())
    }

    fn due(&self) -> bool {
        let m = self.now;
        self.queue.peek().is_some_and(|r| r.0.t == m)
            || (self.which == HOME && timed::due(WAVE_EVERY, m))
            || (self.which == EXP && !self.ended && timed::due(ARMY_EVERY, m))
            || self.big().iter().any(|&(k, id, t)| {
                self.lead[k].is_some_and(|l| t - l <= m) && !self.warned.contains(&(k, id, t))
            })
    }

    fn defenders(&self) -> i64 {
        self.ents
            .iter()
            .filter(|e| e.kind == EKind::Squad && !e.walking && !e.hurt)
            .count() as i64
    }

    /// 图内一刻：做完这一刻的事，再查自动暂停。
    fn instant(&mut self, cx: &mut Ctx) {
        let m = self.now;
        self.instants += 1;
        let mut due: Vec<Ev> = Vec::new();
        while self.queue.peek().is_some_and(|r| r.0.t == m) {
            due.push(self.queue.pop().unwrap().0);
        }
        // 定时的事（来潮、敌军出发）按“每隔多久”放进同一张表。
        if self.which == HOME && timed::due(WAVE_EVERY, m) {
            due.push(Ev {
                t: m,
                phase: 0,
                id: 0,
                ver: 0,
                what: What::Assault,
            });
        }
        let spawn = self.which == EXP && !self.ended && timed::due(ARMY_EVERY, m);
        if cx.naive {
            let pos = |e: &Ev| self.idx.get(&e.id).copied().unwrap_or(usize::MAX);
            due.sort_by_key(|e| (e.phase, pos(e), e.what));
        } else {
            due.sort();
        }
        for e in due {
            self.events += 1;
            self.handle(e, cx);
        }
        if spawn {
            self.spawn_armies();
        }
        self.check_triggers(cx);
    }

    fn check_triggers(&mut self, cx: &mut Ctx) {
        let m = self.now;
        let mut hit: Vec<(usize, u32, i64)> = self
            .big()
            .into_iter()
            .filter(|&(k, id, t)| {
                self.lead[k].is_some_and(|l| t - l <= m) && !self.warned.contains(&(k, id, t))
            })
            .collect();
        hit.sort();
        if !hit.is_empty() && self.merge > 0 {
            // 合并：这一次暂停也算作对之后 `merge` 秒内要提醒的大事的提醒。
            let more: Vec<(usize, u32, i64)> = self
                .big()
                .into_iter()
                .filter(|&(k, id, t)| {
                    self.lead[k].is_some_and(|l| t - l <= m + self.merge)
                        && !self.warned.contains(&(k, id, t))
                        && !hit.contains(&(k, id, t))
                })
                .collect();
            for key in more {
                self.warned.insert(key);
            }
        }
        for key in hit {
            self.warned.insert(key);
            match self.mode {
                Mode::Running => {
                    self.autos += 1;
                    self.mode = Mode::Paused { auto: true };
                    cx.ctl.put(format!(
                        "{} auto-pause map{} kind{} id{} at{} m{}",
                        cx.wall, self.which, key.0, key.1, key.2, m
                    ));
                }
                Mode::Paused { .. } => cx.ctl.put(format!(
                    "{} notice map{} kind{} id{} at{} m{}",
                    cx.wall, self.which, key.0, key.1, key.2, m
                )),
                Mode::Stepped => {
                    self.notices += 1;
                    cx.ctl.put(format!(
                        "{} notice map{} kind{} id{} at{} m{}",
                        cx.wall, self.which, key.0, key.1, key.2, m
                    ))
                }
            }
        }
        self.warned.retain(|&(_, _, t)| t > m);
    }

    fn spawn_armies(&mut self) {
        let m = self.now;
        let n = 1 + self.ents.len() as u32 / 60;
        let mut r = keyed(self.seed, &[m as u64, 1]);
        for _ in 0..n {
            let id = self.alloc();
            let edge = match r.below(4) {
                0 => tile(self.side, r.below(self.side as u32) as i32, 0),
                1 => tile(self.side, r.below(self.side as u32) as i32, self.side - 1),
                2 => tile(self.side, 0, r.below(self.side as u32) as i32),
                _ => tile(self.side, self.side - 1, r.below(self.side as u32) as i32),
            };
            let arrive =
                m + dist(self.side, edge, self.base) * ARMY_TILE_SECS + r.below(900) as i64;
            self.insert(Ent {
                id,
                kind: EKind::Army,
                at: edge,
                target: self.base,
                ver: 0,
                trips: 0,
                walking: true,
                hurt: false,
                level: 1 + (m / (12 * HOUR)) as u32,
                arrive,
            });
            self.push(arrive, id, 0, What::Assault);
            self.log
                .put(format!("{m} army {id} from {edge} eta {arrive}"));
        }
    }

    fn handle(&mut self, e: Ev, _cx: &mut Ctx) {
        let m = self.now;
        let seed = self.seed;
        let side = self.side;
        match e.what {
            What::Assault if self.which == HOME => {
                // 来潮：守在据点的小队越多越稳；输了只打产出。
                let d = self.defenders();
                let mut r = keyed(seed, &[m as u64, 2]);
                let win = r.chance_bp((5000 + d as i32 * 400).min(9500));
                if !win {
                    self.ledger.append(m, GOLD, RecK::Lump(-5_000_000));
                }
                self.log.put(format!("{m} wave def{d} win{}", win as u8));
            }
            What::Assault => {
                let Some(a) = self.remove(e.id) else { return };
                let d = self.defenders();
                let mut r = keyed(seed, &[a.id as u64, 3]);
                let win =
                    r.chance_bp((3000 + d as i32 * 600 - a.level as i32 * 500).clamp(500, 9500));
                if win {
                    self.ledger
                        .append(m, GOLD, RecK::Lump(2_000_000 * a.level as i64));
                } else {
                    self.ledger.append(m, SUPPLY, RecK::Lump(-8_000_000));
                }
                self.log.put(format!(
                    "{m} assault {} lv{} def{d} win{}",
                    a.id, a.level, win as u8
                ));
            }
            What::Depart => {
                let Some(s) = self.ent(e.id) else { return };
                if s.ver != e.ver {
                    return;
                }
                s.trips += 1;
                s.ver += 1;
                s.walking = true;
                s.hurt = false;
                let (id, trips, ver) = (s.id, s.trips, s.ver);
                let mut r = keyed(seed, &[id as u64, trips as u64, 4]);
                let reach = 3 + r.below(6) as i32;
                let (bx, by) = xy(side, self.base);
                let tx = (bx + r.range(-reach, reach)).clamp(0, side - 1);
                let ty = (by + r.range(-reach, reach)).clamp(0, side - 1);
                let target = tile(side, tx, ty);
                let d = dist(side, self.base, target).max(1);
                self.ent(id).unwrap().target = target;
                self.push(m + d * TILE_SECS, id, ver, What::Reach);
            }
            What::Reach => {
                let Some(s) = self.ent(e.id) else { return };
                if s.ver != e.ver {
                    return;
                }
                s.at = s.target;
                let (id, trips, ver, at) = (s.id, s.trips, s.ver, s.at);
                let mut r = keyed(seed, &[id as u64, trips as u64, 5]);
                let win = r.chance_bp(8000);
                if win {
                    // 远征：拿得越多后面越少（按累计搜刮量衰减）；家里不衰减。
                    let base = 400_000 + r.below(400_000) as i64;
                    let loot = if self.which == EXP {
                        base * 1000 / (1000 + self.looted / 1_000_000)
                    } else {
                        base
                    };
                    self.looted += loot;
                    self.ledger.append(m, GOLD, RecK::Lump(loot));
                    self.log.put(format!("{m} loot {id} @{at} {loot}"));
                } else {
                    self.ent(id).unwrap().hurt = true;
                    self.log.put(format!("{m} hurt {id} @{at}"));
                }
                let d = dist(side, at, self.base).max(1);
                self.push(m + d * TILE_SECS, id, ver, What::Back);
            }
            What::Back => {
                let base = self.base;
                let Some(s) = self.ent(e.id) else { return };
                if s.ver != e.ver {
                    return;
                }
                s.at = base;
                s.walking = false;
                let rest = if s.hurt { HURT_REST } else { REST };
                let (id, ver) = (s.id, s.ver);
                if self.which == EXP {
                    self.ledger.append(m, SUPPLY, RecK::Lump(-50_000));
                }
                self.push(m + rest, id, ver, What::Depart);
            }
            What::Upgrade => {
                let Some(p) = self.ent(e.id) else { return };
                p.level += 1;
                let (id, level) = (p.id, p.level);
                self.ledger.append(m, GOLD, RecK::Rate(300));
                let mut r = keyed(seed, &[id as u64, level as u64]);
                self.push(
                    m + 2 * HOUR + r.below(4 * HOUR as u32) as i64,
                    id,
                    0,
                    What::Upgrade,
                );
                self.log.put(format!("{m} upgrade {id} lv{level}"));
            }
            What::Order(k) => {
                let o = self.orders[k as usize].clone();
                match o {
                    Order::Build { cost, tile } => {
                        let bal = self.ledger.balance(m);
                        if bal[GOLD] >= cost {
                            self.ledger.append(m, GOLD, RecK::Lump(-cost));
                            self.add_producer(tile);
                            self.log.put(format!("{m} build {tile} ok"));
                        } else {
                            self.log
                                .put(format!("{m} build {tile} short {}", bal[GOLD]));
                        }
                    }
                    Order::End => {
                        if self.ended {
                            return;
                        }
                        self.ended = true;
                        let mut crew: Vec<u32> = self
                            .ents
                            .iter()
                            .filter(|e| e.kind == EKind::Squad)
                            .map(|e| e.id)
                            .collect();
                        crew.sort();
                        let bal = self.ledger.balance(m);
                        let haul = Haul {
                            crew,
                            gold: bal[GOLD] / 2,
                            supply: bal[SUPPLY],
                        };
                        self.log.put(format!(
                            "{m} end crew{} gold{} supply{}",
                            haul.crew.len(),
                            haul.gold,
                            haul.supply
                        ));
                        for id in &haul.crew {
                            self.remove(*id);
                        }
                        self.outbox = Some(haul);
                    }
                }
            }
            What::Land(k) => {
                let h = self.hauls[k as usize].clone();
                for id in &h.crew {
                    // 回来的队员版本号加一，家里留着的旧事件作废。
                    self.add_squad(*id, 1000 + k);
                }
                self.ledger.append(m, GOLD, RecK::Lump(h.gold));
                self.ledger.append(m, SUPPLY, RecK::Lump(h.supply));
                self.log
                    .put(format!("{m} land crew{} gold{}", h.crew.len(), h.gold));
            }
        }
    }

    /// 逐步时父图推进 `secs` 秒（自己按图内时间走，不经墙钟）。
    fn run_for(&mut self, secs: i64, cx: &mut Ctx) {
        let target = self.now + secs;
        loop {
            let n = self.next();
            if n > target {
                break;
            }
            self.now = n;
            if self.due() {
                self.instant(cx);
            }
        }
        self.now = target;
    }

    /// 规范形：实体按编号、队列排好序（和存放顺序无关）。
    fn canon(&self) -> String {
        let mut c = self.clone();
        c.ents.sort_by_key(|e| e.id);
        let mut q: Vec<Ev> = self.queue.iter().map(|r| r.0).collect();
        q.sort();
        c.queue = BinaryHeap::new();
        let mut v = serde_json::to_value(&c).unwrap();
        v["queue"] = serde_json::to_value(&q).unwrap();
        v["instants"] = 0.into();
        v["events"] = 0.into();
        v.to_string()
    }
}

// ---------------------------------------------------------------- 小地图

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Foe {
    id: u32,
    x: i32,
    y: i32,
    hp: i32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Small {
    parent: usize,
    entry: u32,
    steps: u32,
    px: i32,
    py: i32,
    hp: i32,
    foes: Vec<Foe>,
}

impl Small {
    fn new(parent: usize, entry: u32, seed: u64) -> Small {
        let mut r = keyed(seed, &[entry as u64, 7]);
        let mut foes = Vec::new();
        for k in 0..8u32 {
            foes.push(Foe {
                id: k,
                x: 4 + r.below(10) as i32,
                y: r.below(SMALL as u32) as i32,
                hp: 2,
            });
        }
        Small {
            parent,
            entry,
            steps: 0,
            px: 0,
            py: SMALL / 2,
            hp: 6,
            foes,
        }
    }

    /// 一步：小队走，敌人按编号（`naive` 时按存放位置）走，再结算相邻的战斗。
    fn step(&mut self, dir: u8, seed: u64, naive: bool, log: &mut Log) -> i64 {
        self.steps += 1;
        let (dx, dy) = [(1, 0), (0, 1), (0, -1), (-1, 0)][dir as usize % 4];
        self.px = (self.px + dx).clamp(0, SMALL - 1);
        self.py = (self.py + dy).clamp(0, SMALL - 1);
        let mut order: Vec<usize> = (0..self.foes.len()).collect();
        if !naive {
            order.sort_by_key(|&k| self.foes[k].id);
        }
        for &k in &order {
            let f = &self.foes[k];
            let d = (f.x - self.px).abs() + (f.y - self.py).abs();
            if d > 5 || d <= 1 {
                continue;
            }
            let (nx, ny) = if (f.x - self.px).abs() >= (f.y - self.py).abs() {
                (f.x - (f.x - self.px).signum(), f.y)
            } else {
                (f.x, f.y - (f.y - self.py).signum())
            };
            let blocked = self.foes.iter().any(|o| o.x == nx && o.y == ny)
                || (nx == self.px && ny == self.py);
            if !blocked {
                self.foes[k].x = nx;
                self.foes[k].y = ny;
            }
        }
        let mut gold = 0;
        for &k in &order {
            let f = &self.foes[k];
            if f.hp <= 0 || (f.x - self.px).abs() + (f.y - self.py).abs() > 1 {
                continue;
            }
            let mut r = keyed(
                seed,
                &[self.entry as u64, self.steps as u64, f.id as u64, 8],
            );
            if r.chance_bp(6500) {
                self.foes[k].hp -= 1;
                if self.foes[k].hp == 0 {
                    gold += 300_000;
                }
            } else {
                self.hp -= 1;
            }
            log.put(format!(
                "s{} step{} foe{} hp{} party{}",
                self.entry, self.steps, self.foes[k].id, self.foes[k].hp, self.hp
            ));
        }
        self.foes.retain(|f| f.hp > 0);
        gold
    }
}

// ---------------------------------------------------------------- 世界（墙钟）

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
enum Input {
    Pause(usize),
    Resume(usize),
    /// 从家带 `crew` 支小队出发（编号最小的几支）。
    Start {
        crew: u32,
        side: i32,
    },
    /// 下命令：在图内时刻 `at` 执行（None = 下一秒）。
    Order {
        map: usize,
        at: Option<i64>,
        order: Order,
    },
    Lead {
        map: usize,
        kind: usize,
        lead: Option<i64>,
    },
    Enter(usize),
    Step(u8),
    Exit,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct World {
    seed: u64,
    now: i64,
    rev: u64,
    maps: Vec<Option<Map>>,
    small: Option<Small>,
    entries: u32,
    /// 自动暂停合并窗口（给新开的远征）。
    merge: i64,
    ctl: Log,
    small_log: Log,
    /// 已结束的远征的图内记录（结束时从图上摘下）。
    past: Vec<(u64, u64)>,
    /// 已结束远征的记录原文（`--trace` 或对照时）。
    #[serde(skip)]
    past_lines: Option<Vec<String>>,
    #[serde(skip)]
    past_now: i64,
    #[serde(skip)]
    past_stats: (u64, u64, [i64; 4]),
    #[serde(skip)]
    naive: bool,
    #[serde(skip)]
    trace: bool,
    #[serde(skip)]
    audit: bool,
    #[serde(skip)]
    autopaused: bool,
    #[serde(skip)]
    wall_instants: u64,
}

impl Saved for World {
    const VERSION: u32 = 1;
    fn revision(&self) -> u64 {
        self.rev
    }
    fn device(&self) -> &str {
        "lab"
    }
    fn saved_at(&self) -> i64 {
        self.now
    }
}

impl Timeline for World {
    type Frame = ();
    fn now(&self) -> i64 {
        self.now
    }
    fn set_now(&mut self, t: i64) {
        let d = t - self.now;
        for m in self.maps.iter_mut().flatten() {
            let k = match m.mode {
                Mode::Running => 0,
                Mode::Paused { auto: false } => 1,
                Mode::Paused { auto: true } => 2,
                Mode::Stepped => 3,
            };
            m.mode_secs[k] += d;
            if m.mode == Mode::Running {
                m.now += d;
            }
        }
        self.now = t;
    }
    fn running(&self) -> bool {
        true
    }
    fn begin(&mut self) {}
    fn frame(&self) {}
    fn next_event(&self, _: &()) -> i64 {
        let mut best = i64::MAX;
        for m in self.maps.iter().flatten() {
            if m.mode == Mode::Running {
                let n = m.next();
                if n != i64::MAX {
                    best = best.min(self.now + (n - m.now));
                }
            }
        }
        best
    }
    fn due(&self, _: &(), _: i64) -> bool {
        self.maps
            .iter()
            .flatten()
            .any(|m| m.mode == Mode::Running && m.due())
    }
    fn instant(&mut self, _: &(), t: i64) {
        self.wall_instants += 1;
        for k in 0..self.maps.len() {
            let Some(m) = self.maps[k].as_mut() else {
                continue;
            };
            if m.mode == Mode::Running && m.due() {
                let mut cx = Ctx {
                    naive: self.naive,
                    ctl: &mut self.ctl,
                    wall: t,
                };
                m.instant(&mut cx);
                if matches!(m.mode, Mode::Paused { auto: true }) {
                    self.autopaused = true;
                }
            }
        }
        self.deliver();
    }
}

impl World {
    fn new(seed: u64, size: u32, trace: bool, audit: bool) -> World {
        let side = 16 + (size as f64).sqrt() as i32 * 2;
        let mut home = Map::new(HOME, seed, side, trace, audit);
        for k in 0..size {
            let id = home.alloc();
            home.add_squad(id, 0);
            if k % 2 == 0 {
                let mut r = keyed(home.seed, &[k as u64, 9]);
                let t = r.below((side * side) as u32);
                home.add_producer(t);
            }
        }
        World {
            seed,
            now: 0,
            rev: 0,
            maps: vec![Some(home), None],
            small: None,
            entries: 0,
            merge: 0,
            ctl: Log::new(trace),
            small_log: Log::new(trace),
            past: Vec::new(),
            past_lines: None,
            past_now: 0,
            past_stats: (0, 0, [0; 4]),
            naive: false,
            trace,
            audit,
            autopaused: false,
            wall_instants: 0,
        }
    }

    fn map(&mut self, k: usize) -> Option<&mut Map> {
        self.maps[k].as_mut()
    }

    /// 远征结束：把人和战利品交给家（家在它这一刻的图内时间的下一秒落地）。
    fn deliver(&mut self) {
        let Some(h) = self.maps[EXP].as_mut().and_then(|m| m.outbox.take()) else {
            return;
        };
        let exp = self.maps[EXP].take().unwrap();
        self.past.push(exp.log.key());
        self.past_lines = exp.log.lines.clone();
        self.past_now = exp.now;
        self.past_stats = (exp.autos, exp.notices, exp.mode_secs);
        if self.small.as_ref().is_some_and(|s| s.parent == EXP) {
            self.small = None;
            self.ctl.put(format!("{} small closed by end", self.now));
        }
        let home = self.maps[HOME].as_mut().unwrap();
        home.hauls.push(h);
        let k = home.hauls.len() as u32 - 1;
        let t = home.now + 1;
        home.push(t, k, 0, What::Land(k));
        self.ctl.put(format!("{} return home m{}", self.now, t));
    }

    fn apply(&mut self, i: &Input) {
        self.rev += 1;
        self.ctl.put(format!("{} input {:?}", self.now, i));
        let naive = self.naive;
        let wall = self.now;
        match i {
            Input::Pause(k) => {
                if let Some(m) = self.map(*k) {
                    if m.mode == Mode::Running {
                        m.mode = Mode::Paused { auto: false };
                    }
                }
            }
            Input::Resume(k) => {
                if let Some(m) = self.map(*k) {
                    if matches!(m.mode, Mode::Paused { .. }) {
                        m.mode = Mode::Running;
                    }
                }
            }
            Input::Start { crew, side } => {
                if self.maps[EXP].is_some() {
                    return;
                }
                let home = self.maps[HOME].as_mut().unwrap();
                let mut ids: Vec<u32> = home
                    .ents
                    .iter()
                    .filter(|e| e.kind == EKind::Squad)
                    .map(|e| e.id)
                    .collect();
                ids.sort();
                ids.truncate(*crew as usize);
                for id in &ids {
                    home.remove(*id);
                }
                home.ledger
                    .append(home.now, SUPPLY, RecK::Lump(-20_000_000));
                home.log
                    .put(format!("{} depart crew{}", home.now, ids.len()));
                let mut exp = Map::new(
                    EXP,
                    self.seed ^ (0x5151 + self.past.len() as u64),
                    *side,
                    self.trace,
                    self.audit,
                );
                exp.merge = self.merge;
                for id in ids {
                    exp.add_squad(id, 0);
                }
                for k in 0..4 {
                    let t = tile(*side, *side / 2 + k - 2, *side / 2 + 2);
                    exp.add_producer(t);
                }
                self.maps[EXP] = Some(exp);
            }
            Input::Order { map, at, order } => {
                if let Some(m) = self.map(*map) {
                    let t = at.unwrap_or(m.now + 1).max(m.now + 1);
                    m.orders.push(order.clone());
                    let k = m.orders.len() as u32 - 1;
                    m.push(t, k, 0, What::Order(k));
                }
            }
            Input::Lead { map, kind, lead } => {
                let ctl = &mut self.ctl;
                if let Some(m) = self.maps[*map].as_mut() {
                    m.lead[*kind] = lead.map(|l| l.max(1));
                    let mut cx = Ctx { naive, ctl, wall };
                    m.check_triggers(&mut cx);
                }
            }
            Input::Enter(k) => {
                if self.small.is_some() {
                    return;
                }
                let seed = self.seed;
                let entries = self.entries;
                if let Some(m) = self.map(*k) {
                    m.mode = Mode::Stepped;
                    self.small = Some(Small::new(*k, entries, seed));
                    self.entries += 1;
                }
            }
            Input::Step(dir) => {
                let Some(s) = self.small.as_mut() else { return };
                let p = s.parent;
                let gold = s.step(*dir, self.seed, naive, &mut self.small_log);
                let ctl = &mut self.ctl;
                if let Some(m) = self.maps[p].as_mut() {
                    if gold > 0 {
                        m.ledger.append(m.now, GOLD, RecK::Lump(gold));
                    }
                    let mut cx = Ctx { naive, ctl, wall };
                    m.run_for(STEP_SECS, &mut cx);
                }
                self.deliver();
            }
            Input::Exit => {
                if let Some(s) = self.small.take() {
                    if let Some(m) = self.map(s.parent) {
                        m.mode = Mode::Running;
                    }
                }
            }
        }
    }

    /// 打乱每张图实体的存放顺序（编号不变）。
    fn shuffle(&mut self, seed: u64) {
        for m in self.maps.iter_mut().flatten() {
            let mut r = keyed(seed, &[m.which as u64, 11]);
            r.shuffle(&mut m.ents);
            m.reindex();
        }
        if let Some(s) = &mut self.small {
            keyed(seed, &[12]).shuffle(&mut s.foes);
        }
    }

    fn canon(&self) -> String {
        let mut v = serde_json::to_value(self).unwrap();
        for (k, m) in self.maps.iter().enumerate() {
            if let Some(m) = m {
                v["maps"][k] = serde_json::from_str(&m.canon()).unwrap();
            }
        }
        if let Some(s) = &self.small {
            let mut s = s.clone();
            s.foes.sort_by_key(|f| f.id);
            v["small"] = serde_json::to_value(&s).unwrap();
        }
        v.to_string()
    }

    fn logs(&self) -> Logs {
        Logs {
            home: self.maps[HOME].as_ref().unwrap().log.key(),
            exp: self.maps[EXP]
                .as_ref()
                .map(|m| m.log.key())
                .or(self.past.last().copied()),
            small: self.small_log.key(),
            ctl: self.ctl.key(),
        }
    }

    fn restore(json: &str, like: &World) -> World {
        let mut w: World = save::decode(json).expect("decode");
        w.naive = like.naive;
        w.trace = like.trace;
        w.audit = like.audit;
        w.wall_instants = like.wall_instants;
        for m in w.maps.iter_mut().flatten() {
            m.reindex();
        }
        w
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
struct Logs {
    home: (u64, u64),
    exp: Option<(u64, u64)>,
    small: (u64, u64),
    ctl: (u64, u64),
}

// ---------------------------------------------------------------- 玩家脚本

/// 玩家的计划：按图内时间排的动作（不随暂停变），和按墙钟排的习惯（随方案变）。
#[derive(Clone)]
struct Plan {
    size: u32,
    /// 家图内时刻出发。
    start_at: i64,
    exp_side: i32,
    exp_end: i64,
    home_builds: Vec<(i64, u32)>,
    exp_builds: Vec<(i64, u32)>,
    /// 远征图内时刻进小地图、走几步。
    sessions: Vec<(i64, u32)>,
}

/// 墙钟上的习惯：手动暂停（每张图的墙钟区间）、自动暂停后多久回来、小地图每步想多久。
#[derive(Clone)]
struct Habit {
    pauses: [Vec<(i64, i64)>; 2],
    react: Vec<i64>,
    think: i64,
    /// 额外的“立刻执行”命令（墙钟时刻），只在回放对照里用。
    rush: Vec<(i64, usize)>,
}

fn plan(seed: u64, size: u32, hours: i64) -> Plan {
    let mut r = keyed(seed, &[100]);
    let side = 16 + (size as f64).sqrt() as i32 * 2;
    let exp_side = 20 + (size as f64).sqrt() as i32 * 2;
    let mut home_builds = Vec::new();
    let mut t = 2 * HOUR;
    while t < hours * HOUR {
        home_builds.push((t, r.below((side * side) as u32)));
        t += 2 * HOUR + r.below(3 * HOUR as u32) as i64;
    }
    let mut exp_builds = Vec::new();
    let mut t = HOUR;
    while t < hours * HOUR {
        exp_builds.push((t, r.below((exp_side * exp_side) as u32)));
        t += 3 * HOUR + r.below(3 * HOUR as u32) as i64;
    }
    let mut sessions = Vec::new();
    let mut t = 3 * HOUR + r.below(HOUR as u32) as i64;
    while t < hours * HOUR / 2 {
        sessions.push((t, 20 + r.below(40)));
        t += 5 * HOUR + r.below(5 * HOUR as u32) as i64;
    }
    Plan {
        size,
        start_at: HOUR,
        exp_side,
        exp_end: (hours * HOUR * 2) / 3,
        home_builds,
        exp_builds,
        sessions,
    }
}

fn habit(seed: u64, hours: i64, pause_home: bool, pause_exp: bool) -> Habit {
    let mut r = keyed(seed, &[200]);
    let mut pauses = [Vec::new(), Vec::new()];
    for (k, on) in [pause_home, pause_exp].into_iter().enumerate() {
        if !on {
            continue;
        }
        let mut t = r.below(3 * HOUR as u32) as i64;
        while t < hours * HOUR {
            let len = 60 + r.below(4 * HOUR as u32) as i64;
            pauses[k].push((t, len));
            t += len + HOUR + r.below(8 * HOUR as u32) as i64;
        }
    }
    let react = (0..400)
        .map(|_| {
            if r.chance_bp(3000) {
                HOUR + r.below(8 * HOUR as u32) as i64 // 离线很久才回来
            } else {
                10 + r.below(600) as i64
            }
        })
        .collect();
    let rush = (0..20)
        .map(|_| (r.below((hours * HOUR) as u32) as i64, r.below(2) as usize))
        .collect();
    Habit {
        pauses,
        react,
        think: 3 + r.below(20) as i64,
        rush,
    }
}

/// 照计划和习惯玩一遍，返回实际下过的输入（墙钟时刻 + 输入），也就是回放。
fn play(w: &mut World, p: &Plan, h: &Habit, hours: i64, rush: bool) -> Vec<(i64, Input)> {
    let horizon = hours * HOUR;
    let mut tape: Vec<(i64, Input)> = Vec::new();
    let give = |w: &mut World, i: Input, tape: &mut Vec<(i64, Input)>| {
        w.apply(&i);
        tape.push((w.now, i));
    };
    // 一开局就下的命令（按家图内时刻排好）。
    for &(t, tile) in &p.home_builds {
        give(
            w,
            Input::Order {
                map: HOME,
                at: Some(t),
                order: Order::Build {
                    cost: 30_000_000,
                    tile,
                },
            },
            &mut tape,
        );
    }
    let mut started = false;
    let mut session = 0usize;
    let mut steps_left = 0u32;
    let mut next_step = i64::MAX;
    let mut auto_back: [Option<i64>; 2] = [None, None];
    let mut react_k = 0usize;
    let mut pause_k = [0usize; 2];
    let mut paused_until: [Option<i64>; 2] = [None, None];
    let mut rush_k = 0usize;
    let mut rushes: Vec<(i64, usize)> = if rush { h.rush.clone() } else { Vec::new() };
    rushes.sort();
    loop {
        let now = w.now;
        // 候选的下一件事（墙钟时刻）。
        let mut cand: Vec<(i64, u8, usize)> = Vec::new();
        let wall_at = |w: &World, k: usize, x: i64| -> Option<i64> {
            let m = w.maps[k].as_ref()?;
            if x < m.now {
                return None;
            }
            if x == m.now {
                return Some(w.now);
            }
            (m.mode == Mode::Running).then(|| w.now + (x - m.now))
        };
        if !started {
            if let Some(t) = wall_at(w, HOME, p.start_at) {
                cand.push((t, 0, 0));
            }
        }
        if started && w.small.is_none() && session < p.sessions.len() && w.maps[EXP].is_some() {
            let x = p.sessions[session].0;
            if w.maps[EXP].as_ref().unwrap().now > x {
                session += 1; // 错过了（比如图已经结束），跳过这一次
                continue;
            }
            if let Some(t) = wall_at(w, EXP, x) {
                cand.push((t, 1, 0));
            }
        }
        if w.small.is_some() {
            cand.push((next_step.max(now), 2, 0));
        }
        for k in 0..2 {
            if let Some(t) = auto_back[k] {
                cand.push((t.max(now), 3, k));
            }
            if let Some(t) = paused_until[k] {
                cand.push((t.max(now), 4, k));
            } else if pause_k[k] < h.pauses[k].len() {
                cand.push((h.pauses[k][pause_k[k]].0.max(now), 5, k));
            }
        }
        if rush_k < rushes.len() {
            cand.push((rushes[rush_k].0.max(now), 6, rushes[rush_k].1));
        }
        cand.sort();
        let (t, what, k) = cand.first().copied().unwrap_or((horizon, 9, 0));
        let t = t.min(horizon);
        w.autopaused = false;
        let stopped = clock::advance_until(w, t, |s| s.autopaused);
        if stopped {
            for k in 0..2 {
                if let Some(m) = w.maps[k].as_ref() {
                    if m.mode == (Mode::Paused { auto: true }) && auto_back[k].is_none() {
                        auto_back[k] = Some(w.now + h.react[react_k % h.react.len()]);
                        react_k += 1;
                    }
                }
            }
            continue;
        }
        if w.now >= horizon && t == horizon && (what == 9 || cand[0].0 > horizon) {
            break;
        }
        match what {
            0 => {
                give(
                    w,
                    Input::Start {
                        crew: (p.size / 2).max(1),
                        side: p.exp_side,
                    },
                    &mut tape,
                );
                for &(x, tile) in &p.exp_builds {
                    give(
                        w,
                        Input::Order {
                            map: EXP,
                            at: Some(x),
                            order: Order::Build {
                                cost: 10_000_000,
                                tile,
                            },
                        },
                        &mut tape,
                    );
                }
                give(
                    w,
                    Input::Order {
                        map: EXP,
                        at: Some(p.exp_end),
                        order: Order::End,
                    },
                    &mut tape,
                );
                started = true;
            }
            1 => {
                give(w, Input::Enter(EXP), &mut tape);
                steps_left = p.sessions[session].1;
                next_step = w.now + h.think;
                session += 1;
            }
            2 => {
                if steps_left == 0 {
                    give(w, Input::Exit, &mut tape);
                    next_step = i64::MAX;
                } else {
                    let dir = (steps_left % 5 == 0) as u8 * (1 + (steps_left % 2) as u8);
                    give(w, Input::Step(dir), &mut tape);
                    steps_left -= 1;
                    next_step = w.now + h.think;
                }
                if w.small.is_none() {
                    next_step = i64::MAX;
                }
            }
            3 => {
                auto_back[k] = None;
                if w.maps[k]
                    .as_ref()
                    .is_some_and(|m| m.mode == Mode::Paused { auto: true })
                {
                    give(w, Input::Resume(k), &mut tape);
                }
            }
            4 => {
                paused_until[k] = None;
                if w.maps[k]
                    .as_ref()
                    .is_some_and(|m| m.mode == Mode::Paused { auto: false })
                {
                    give(w, Input::Resume(k), &mut tape);
                }
            }
            5 => {
                let (_, len) = h.pauses[k][pause_k[k]];
                pause_k[k] += 1;
                if w.maps[k].as_ref().is_some_and(|m| m.mode == Mode::Running) {
                    give(w, Input::Pause(k), &mut tape);
                    paused_until[k] = Some(w.now + len);
                }
            }
            6 => {
                rush_k += 1;
                if w.maps[k].is_some() {
                    give(
                        w,
                        Input::Order {
                            map: k,
                            at: None,
                            order: Order::Build {
                                cost: 5_000_000,
                                tile: 0,
                            },
                        },
                        &mut tape,
                    );
                }
            }
            _ => {}
        }
        if w.now >= horizon && what == 9 {
            break;
        }
    }
    tape
}

/// 照回放重来。`chunk`：0 = 直接跳到下一个输入；1 = 每次推进 1 秒；其他 = 按种子随机切段。
/// `saves`：在这些输入序号之后存档再读档；`shuffle`：读档后（和开局时）打乱存放顺序。
struct Replay {
    chunk: u32,
    saves: BTreeSet<usize>,
    shuffle: Option<u64>,
    mid_saves: u32,
}

fn replay(w: &mut World, tape: &[(i64, Input)], end: i64, how: &Replay) -> BTreeMap<String, u32> {
    let mut modes: BTreeMap<String, u32> = BTreeMap::new();
    if let Some(s) = how.shuffle {
        w.shuffle(s);
    }
    let mut r = keyed(7, &[how.chunk as u64]);
    let mut mid = 0u32;
    let go =
        |w: &mut World, t: i64, r: &mut Rng, mid: &mut u32, modes: &mut BTreeMap<String, u32>| {
            match how.chunk {
                0 => clock::advance(w, t),
                1 => {
                    while w.now < t {
                        let n = w.now + 1;
                        clock::advance(w, n);
                    }
                }
                _ => {
                    while w.now < t {
                        let n = (w.now + 1 + r.below(7200) as i64).min(t);
                        clock::advance(w, n);
                        // 推进途中存档：落在暂停中、逐步中、两图都在跑的各种时候。
                        if *mid < how.mid_saves && r.chance_bp(300) && n < t {
                            *mid += 1;
                            let key = mode_key(w);
                            *modes.entry(key).or_default() += 1;
                            let j = save::encode(&*w);
                            *w = World::restore(&j, w);
                            if let Some(s) = how.shuffle {
                                w.shuffle(s ^ *mid as u64);
                            }
                        }
                    }
                }
            }
        };
    for (k, (t, i)) in tape.iter().enumerate() {
        go(w, *t, &mut r, &mut mid, &mut modes);
        w.apply(i);
        if how.saves.contains(&k) {
            let key = mode_key(w);
            *modes.entry(key).or_default() += 1;
            let j = save::encode(&*w);
            *w = World::restore(&j, w);
            if let Some(s) = how.shuffle {
                w.shuffle(s ^ (k as u64 + 1000));
            }
        }
    }
    go(w, end, &mut r, &mut mid, &mut modes);
    modes
}

fn mode_key(w: &World) -> String {
    let f = |m: &Option<Map>| match m {
        None => "-".to_string(),
        Some(m) => match m.mode {
            Mode::Running => "run".into(),
            Mode::Paused { auto: false } => "pause".into(),
            Mode::Paused { auto: true } => "auto".into(),
            Mode::Stepped => "step".into(),
        },
    };
    format!("home={} exp={}", f(&w.maps[HOME]), f(&w.maps[EXP]))
}

// ---------------------------------------------------------------- 对照和读数

struct Args {
    cmd: String,
    size: u32,
    seeds: u64,
    hours: i64,
    naive: bool,
    trace: bool,
    seed0: u64,
    merge: i64,
}

fn size_of(s: &str) -> u32 {
    match s {
        "s" => 10,
        "m" => 100,
        "l" => 1000,
        "xl" => 10000,
        x => x.parse().unwrap(),
    }
}

fn args() -> Args {
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut a = Args {
        cmd: v.first().cloned().unwrap_or_else(|| "check".into()),
        size: 100,
        seeds: 3,
        hours: 72,
        naive: false,
        trace: false,
        seed0: 1,
        merge: 0,
    };
    let mut k = 1;
    while k < v.len() {
        match v[k].as_str() {
            "--size" => {
                a.size = size_of(&v[k + 1]);
                k += 1;
            }
            "--seeds" => {
                a.seeds = v[k + 1].parse().unwrap();
                k += 1;
            }
            "--seed" => {
                a.seed0 = v[k + 1].parse().unwrap();
                k += 1;
            }
            "--hours" => {
                a.hours = v[k + 1].parse().unwrap();
                k += 1;
            }
            "--merge" => {
                a.merge = v[k + 1].parse().unwrap();
                k += 1;
            }
            "--naive" => a.naive = true,
            "--trace" => a.trace = true,
            x => panic!("unknown arg {x}"),
        }
        k += 1;
    }
    a
}

fn first_diff(a: &Option<Vec<String>>, b: &Option<Vec<String>>) -> String {
    match (a, b) {
        (Some(a), Some(b)) => {
            for (k, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                if x != y {
                    return format!("#{k}: {x} | {y}");
                }
            }
            format!("lengths {} vs {}", a.len(), b.len())
        }
        _ => String::new(),
    }
}

fn fresh(a: &Args, seed: u64) -> World {
    let mut w = World::new(seed, a.size, a.trace, false);
    w.naive = a.naive;
    w
}

fn check(a: &Args) {
    let hours = a.hours;
    let end = hours * HOUR;
    for seed in a.seed0..a.seed0 + a.seeds {
        let p = plan(seed, a.size, hours);
        let h = habit(seed, hours, true, true);
        // 原始一局（带立即命令）。
        let mut w0 = fresh(a, seed);
        let t0 = Instant::now();
        let tape = play(&mut w0, &p, &h, hours, true);
        let ms_play = t0.elapsed().as_secs_f64() * 1e3;
        let want = w0.canon();
        let want_save = save::encode(&w0);
        let want_logs = w0.logs();
        let autos = w0.ctl.lines.as_ref().map_or(0, |v| v.len());
        let mut out = vec![format!(
            "\"seed\":{seed},\"size\":{},\"inputs\":{},\"ms_play\":{ms_play:.1}",
            a.size,
            tape.len()
        )];
        let _ = autos;

        // 1. 回放逐字节（直接跳到每个输入）。
        let mut w1 = fresh(a, seed);
        replay(
            &mut w1,
            &tape,
            end,
            &Replay {
                chunk: 0,
                saves: BTreeSet::new(),
                shuffle: None,
                mid_saves: 0,
            },
        );
        let ok1 = save::encode(&w1) == want_save && w1.logs() == want_logs;
        out.push(format!("\"replay\":{ok1}"));

        // 2. 推进粒度：每秒推进、随机切段。
        let mut w2 = fresh(a, seed);
        replay(
            &mut w2,
            &tape,
            end,
            &Replay {
                chunk: 1,
                saves: BTreeSet::new(),
                shuffle: None,
                mid_saves: 0,
            },
        );
        let ok2a = save::encode(&w2) == want_save;
        let mut w2b = fresh(a, seed);
        replay(
            &mut w2b,
            &tape,
            end,
            &Replay {
                chunk: 2,
                saves: BTreeSet::new(),
                shuffle: None,
                mid_saves: 0,
            },
        );
        let ok2b = save::encode(&w2b) == want_save;
        out.push(format!("\"per_second\":{ok2a},\"random_chunks\":{ok2b}"));

        // 3. 存放顺序：开局和每次读档后打乱；比规范形和全部记录。
        let mut w3 = fresh(a, seed);
        replay(
            &mut w3,
            &tape,
            end,
            &Replay {
                chunk: 0,
                saves: BTreeSet::new(),
                shuffle: Some(seed * 31 + 5),
                mid_saves: 0,
            },
        );
        let ok3 = w3.canon() == want && w3.logs() == want_logs;
        let mut diff3 = String::new();
        if !ok3 {
            let (x, y) = (
                &w0.maps[HOME].as_ref().unwrap().log.lines,
                &w3.maps[HOME].as_ref().unwrap().log.lines,
            );
            diff3 = first_diff(x, y);
            if diff3.starts_with("lengths 0") || diff3.is_empty() {
                diff3 = first_diff(&w0.small_log.lines, &w3.small_log.lines);
            }
        }
        out.push(format!("\"shuffled\":{ok3}"));
        if !diff3.is_empty() && a.trace {
            out.push(format!("\"shuffle_diff\":{:?}", diff3));
        }

        // 4. 存读档：输入之间每隔几条、推进途中随机，读档后接着走（同时打乱存放顺序）。
        let saves: BTreeSet<usize> = (0..tape.len()).filter(|k| k % 7 == 3).collect();
        let nsaves = saves.len();
        let mut w4 = fresh(a, seed);
        let modes = replay(
            &mut w4,
            &tape,
            end,
            &Replay {
                chunk: 2,
                saves,
                shuffle: None,
                mid_saves: 200,
            },
        );
        let ok4 = save::encode(&w4) == want_save && w4.logs() == want_logs;
        let mut w4b = fresh(a, seed);
        let saves_b: BTreeSet<usize> = (0..tape.len()).filter(|k| k % 5 == 1).collect();
        replay(
            &mut w4b,
            &tape,
            end,
            &Replay {
                chunk: 2,
                saves: saves_b,
                shuffle: Some(seed),
                mid_saves: 200,
            },
        );
        let ok4b = w4b.canon() == want;
        let total: u32 = modes.values().sum();
        out.push(format!(
            "\"save_load\":{ok4},\"save_load_shuffled\":{ok4b},\"saves\":{},\"saves_by_mode\":{}",
            total.max(nsaves as u32),
            serde_json::to_string(&modes).unwrap()
        ));

        // 5. 暂停不变性：同一份计划，换三种墙钟习惯（不暂停 / 只停远征 / 两边都停、回来得慢），
        //    每张图按图内时间的记录应当相同。家的记录比到回家那一刻之前。
        let mut res = Vec::new();
        let variants = [(false, false), (false, true), (true, true), (true, false)];
        // 每种习惯玩到同样长的墙钟（三倍时长，好让暂停多的那种也能走完），再按图内时间比：
        // 远征比到各方案都走到的图内时刻为止；家比到最早一次回家落地之前（落地时刻按墙钟，本来就该不同）。
        struct Run {
            home: Vec<String>,
            exp: Vec<String>,
            small: Vec<String>,
            land: String,
            home_now: i64,
            exp_now: i64,
        }
        let mut runs: Vec<Run> = Vec::new();
        for (k, (ph, pe)) in variants.iter().enumerate() {
            let hb = habit(seed * 1000 + k as u64 + 1, hours * 3, *ph, *pe);
            let mut w = World::new(seed, a.size, true, false);
            w.naive = a.naive;
            play(&mut w, &p, &hb, hours * 3, false);
            let hm = w.maps[HOME].as_ref().unwrap();
            let home = hm.log.lines.clone().unwrap();
            let land = home
                .iter()
                .find(|l| l.contains(" land "))
                .cloned()
                .unwrap_or_default();
            let (exp, exp_now) = match w.maps[EXP].as_ref() {
                Some(m) => (m.log.lines.clone().unwrap(), m.now),
                None => (w.past_lines.clone().unwrap_or_default(), w.past_now),
            };
            runs.push(Run {
                home,
                exp,
                small: w.small_log.lines.clone().unwrap(),
                land,
                home_now: hm.now,
                exp_now,
            });
        }
        let stamp = |s: &String| s.split(' ').next().unwrap().parse::<i64>().unwrap();
        let home_cut = runs
            .iter()
            .map(|r| {
                if r.land.is_empty() {
                    r.home_now
                } else {
                    stamp(&r.land)
                }
            })
            .min()
            .unwrap();
        let exp_cut = runs.iter().map(|r| r.exp_now).min().unwrap();
        let small_n = runs.iter().map(|r| r.small.len()).min().unwrap();
        let upto = |v: &Vec<String>, cut: i64| -> Vec<String> {
            v.iter().filter(|s| stamp(s) < cut).cloned().collect()
        };
        let base_home = upto(&runs[0].home, home_cut);
        let base_exp = upto(&runs[0].exp, exp_cut);
        for (k, r) in runs.iter().enumerate().skip(1) {
            let h = upto(&r.home, home_cut);
            let e = upto(&r.exp, exp_cut);
            if a.trace && h != base_home {
                eprintln!(
                    "home diff {}",
                    first_diff(&Some(base_home.clone()), &Some(h.clone()))
                );
            }
            if a.trace && e != base_exp {
                eprintln!(
                    "exp diff {}",
                    first_diff(&Some(base_exp.clone()), &Some(e.clone()))
                );
            }
            res.push(format!(
                "{{\"habit\":\"{}\",\"exp_same\":{},\"home_before_return_same\":{},\"small_same\":{},\"land\":{:?},\"exp_reached_h\":{:.1}}}",
                ["none", "exp", "both", "home"][k],
                e == base_exp && !e.is_empty(),
                h == base_home && !h.is_empty(),
                r.small[..small_n] == runs[0].small[..small_n],
                r.land,
                r.exp_now as f64 / 3600.0
            ));
        }
        out.push(format!(
            "\"pause_invariance\":[{}],\"land_base\":{:?},\"home_lines_compared\":{},\"exp_lines_compared\":{},\"small_lines_compared\":{small_n},\"exp_cut_h\":{:.1},\"home_cut_h\":{:.1}",
            res.join(","),
            runs[0].land,
            base_home.len(),
            base_exp.len(),
            exp_cut as f64 / 3600.0,
            home_cut as f64 / 3600.0
        ));

        // 6. 账本：闭式余额和逐秒积分（全部记录）一致。
        let mut w6 = World::new(seed, a.size.min(100), false, true);
        let p6 = plan(seed, a.size.min(100), 24);
        let h6 = habit(seed, 24, true, true);
        play(&mut w6, &p6, &h6, 24, true);
        let mut ok6 = true;
        let mut nrec = 0;
        for m in w6.maps.iter().flatten() {
            let audit = m.ledger.audit.as_ref().unwrap();
            nrec += audit.len();
            let mut r = keyed(seed, &[m.which as u64, 13]);
            for _ in 0..5 {
                let t = m.ledger.base_t + r.below((m.now - m.ledger.base_t + 1) as u32) as i64;
                let closed = m.ledger.balance(t);
                let fresh_l = Ledger::new(false);
                let int = integrate(fresh_l.cap, fresh_l.bal, audit, t);
                ok6 &= closed == int;
            }
        }
        out.push(format!(
            "\"ledger_closed_form\":{ok6},\"ledger_records\":{nrec}"
        ));
        println!("{{{}}}", out.join(","));
    }
}

fn cost(a: &Args) {
    let hours = a.hours;
    let seed = a.seed0;
    let p = plan(seed, a.size, hours);
    let h = habit(seed, hours, true, true);
    let mut w = World::new(seed, a.size, false, false);
    w.merge = a.merge;
    let t0 = Instant::now();
    let tape = play(&mut w, &p, &h, hours, false);
    let em = w.maps[EXP].as_ref();
    let exp_stats = format!(
        "{{\"ended\":{},\"map_h\":{:.1},\"autos\":{},\"notices\":{},\"wall_h_run_pause_auto_step\":{:?}}}",
        em.is_none(),
        em.map_or(w.past_now, |m| m.now) as f64 / 3600.0,
        em.map_or(w.past_stats.0, |m| m.autos),
        em.map_or(w.past_stats.1, |m| m.notices),
        em.map_or(w.past_stats.2, |m| m.mode_secs)
            .map(|x| (x as f64 / 360.0).round() / 10.0)
    );
    let ms_play = t0.elapsed().as_secs_f64() * 1e3;
    let home = w.maps[HOME].as_ref().unwrap();
    let (hi, he) = (home.instants, home.events);

    // 同一盘回放：直接跳 vs 每秒推进（结果相同，比耗时）。
    let mut w1 = World::new(seed, a.size, false, false);
    w1.merge = a.merge;
    let t1 = Instant::now();
    replay(
        &mut w1,
        &tape,
        hours * HOUR,
        &Replay {
            chunk: 0,
            saves: BTreeSet::new(),
            shuffle: None,
            mid_saves: 0,
        },
    );
    let ms_jump = t1.elapsed().as_secs_f64() * 1e3;
    let ms_sec = if a.size <= 1000 {
        let mut w2 = World::new(seed, a.size, false, false);
        w2.merge = a.merge;
        let t2 = Instant::now();
        replay(
            &mut w2,
            &tape,
            hours * HOUR,
            &Replay {
                chunk: 1,
                saves: BTreeSet::new(),
                shuffle: None,
                mid_saves: 0,
            },
        );
        t2.elapsed().as_secs_f64() * 1e3
    } else {
        -1.0
    };
    let j = save::encode(&w1);
    let ts = Instant::now();
    let j2 = save::encode(&w1);
    let ms_enc = ts.elapsed().as_secs_f64() * 1e3;
    let td = Instant::now();
    let w3 = World::restore(&j2, &w1);
    let ms_dec = td.elapsed().as_secs_f64() * 1e3;
    drop(w3);

    // 离线补算：开局玩 6 小时（远征已出发），离线 72 小时一次推进。家的来潮都设成自动打；
    // 远征两种：攻城自动暂停（玩家不在，远征停在第一次大事前）/ 也设成自动打（两张图都跑满）。
    let mut off = Vec::new();
    for auto_fight in [false, true] {
        let mut w = World::new(seed, a.size, false, false);
        w.merge = a.merge;
        let h6 = habit(seed, 6, false, false);
        play(&mut w, &p, &h6, 6, false);
        w.apply(&Input::Lead {
            map: HOME,
            kind: WAVE,
            lead: None,
        });
        if auto_fight {
            w.apply(&Input::Lead {
                map: EXP,
                kind: ASSAULT,
                lead: None,
            });
        }
        for k in 0..2 {
            if w.maps[k]
                .as_ref()
                .is_some_and(|m| matches!(m.mode, Mode::Paused { .. }))
            {
                w.apply(&Input::Resume(k));
            }
        }
        if w.small.is_some() {
            w.apply(&Input::Exit);
        }
        let (i0, e0) = (
            w.wall_instants,
            w.maps.iter().flatten().map(|m| m.events).sum::<u64>(),
        );
        let t = Instant::now();
        let target = w.now + 72 * HOUR;
        clock::advance(&mut w, target);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let e1: u64 = w.maps.iter().flatten().map(|m| m.events).sum();
        off.push(format!(
            "{{\"auto_fight\":{auto_fight},\"ms\":{ms:.2},\"wall_instants\":{},\"events\":{},\"exp_map_hours\":{:.2},\"home_map_hours\":{:.2}}}",
            w.wall_instants - i0,
            e1 - e0,
            w.maps[EXP].as_ref().map_or(-1.0, |m| m.now as f64 / 3600.0),
            w.maps[HOME].as_ref().unwrap().now as f64 / 3600.0
        ));
    }

    // 小地图一步的耗时（含父图推进 30 秒）。
    let mut ws = World::new(seed, a.size, false, false);
    let h6 = habit(seed, 6, false, false);
    play(&mut ws, &p, &h6, 6, false);
    if ws.small.is_some() {
        ws.apply(&Input::Exit);
    }
    if ws.maps[EXP].is_none() {
        ws.apply(&Input::Start {
            crew: (a.size / 2).max(1),
            side: p.exp_side,
        });
    }
    if let Some(m) = ws.maps[EXP].as_mut() {
        m.mode = Mode::Running;
    }
    ws.apply(&Input::Enter(EXP));
    let mut step_us = Vec::new();
    for k in 0..200u32 {
        let t = Instant::now();
        ws.apply(&Input::Step((k % 3) as u8));
        step_us.push(t.elapsed().as_secs_f64() * 1e6);
        if ws.small.is_none() {
            ws.apply(&Input::Enter(EXP));
        }
    }
    step_us.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let ents: usize = w1.maps.iter().flatten().map(|m| m.ents.len()).sum();
    println!(
        "{{\"size\":{},\"merge\":{},\"exp\":{exp_stats},\"hours\":{hours},\"inputs\":{},\"ents_end\":{ents},\"wall_instants\":{},\"home_instants\":{hi},\"home_events\":{he},\"ms_play\":{ms_play:.1},\"ms_replay_jump\":{ms_jump:.1},\"ms_replay_per_second\":{ms_sec:.1},\"save_bytes\":{},\"ms_encode\":{ms_enc:.2},\"ms_decode\":{ms_dec:.2},\"offline72h\":[{}],\"step_us_p50\":{:.1},\"step_us_p99\":{:.1},\"step_us_max\":{:.1}}}",
        a.size,
        a.merge,
        tape.len(),
        w1.wall_instants,
        j.len(),
        off.join(","),
        step_us[step_us.len() / 2],
        step_us[step_us.len() * 99 / 100],
        step_us[step_us.len() - 1]
    );
}

/// 墙钟每 5 分钟打一行：两张图的图内时间和状态（画时间线用）。
fn timeline(a: &Args) {
    let hours = a.hours;
    let seed = a.seed0;
    let p = plan(seed, a.size, hours);
    let h = habit(seed, hours, true, true);
    let mut w = World::new(seed, a.size, false, false);
    w.merge = a.merge;
    let tape = play(&mut w, &p, &h, hours, false);
    let mut w = World::new(seed, a.size, false, false);
    w.merge = a.merge;
    let show = |w: &World| {
        let f = |k: usize| match w.maps[k].as_ref() {
            None => "null,\"-\"".to_string(),
            Some(m) => format!(
                "{},\"{}\"",
                m.now,
                match m.mode {
                    Mode::Running => "run",
                    Mode::Paused { auto: false } => "pause",
                    Mode::Paused { auto: true } => "auto",
                    Mode::Stepped => "step",
                }
            ),
        };
        println!("[{},{},{}]", w.now, f(HOME), f(EXP));
    };
    let mut next = 0;
    for (t, i) in &tape {
        while next < *t {
            clock::advance(&mut w, next);
            show(&w);
            next += 300;
        }
        clock::advance(&mut w, *t);
        w.apply(i);
        show(&w);
    }
    while next <= hours * HOUR {
        clock::advance(&mut w, next);
        show(&w);
        next += 300;
    }
}

fn main() {
    let a = args();
    match a.cmd.as_str() {
        "check" => check(&a),
        "cost" => cost(&a),
        "timeline" => timeline(&a),
        x => panic!("unknown command {x}"),
    }
}
