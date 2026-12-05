//! 实验（issue #202，M8 引擎复用）：“谁需要更新”的几种算法，在同一个小世界上对照。
//!
//! 小世界只用可复用层（`kernel::clock` 的 `Timeline`、`kernel::rng`），不碰游戏层和内容。
//! 一张方格地图上有 N 个居民：每人有家、上工的地方、每天的作息（几点出门、几点收工），性格标签
//! （谨慎、守约、贪财，贪财的有的欠人情），会叠层的恐惧，饿了去最近的集市吃饭。地图上按种子冒出
//! 事件（狼、求救），半径内的人看得见；同一刻走进同一格的人互相交换见闻。见闻按性格触发反应：
//! 看见狼恐惧加一层，谨慎的或怕到两层的逃回家；听到求救，守约的（或欠人情的贪财人）绕过去帮忙。
//!
//! 同一刻里的先后（所有实现都照这个来）：
//! 1. 到达：走到下一格的、走完一段的、停留到点的，按人的编号。
//! 2. 事件开始。
//! 3. 看见：事件开始时在半径内的人，和这一刻走进半径内的人（按人、事件编号）。
//! 4. 交换见闻：这一刻有人走进、且不止一人的格子（按格子编号），格子里的人取见闻的并集。
//! 5. 反应：零点（恐惧减半、排当天的作息）→ 新见闻（按事件编号）→ 整点饿了去吃饭，按人的编号。
//!
//! 实现（逐级叠加）：
//! - `r0` 参照：每 10 秒（走一格的时间）把每个人都看一遍，看见和交换见闻都全量扫。
//! - `r1` 日程堆：每人只在自己的下一件事（走到下一格、停留到点、整点）醒来；看见仍全量扫。
//! - `r2` 加按依赖唤醒：饿不饿只读“上次吃饭的时刻”，直接算出哪个整点会饿，不再每小时叫醒所有人。
//! - `r3` 加兴趣区：事件登记到它覆盖的格子，人按格子分桶，看见只查本格。
//! - `r4` 加预约（证书）：走路不再逐格醒来，出发时把一路每格的时段写进格子的预约表；写的时候和
//!   别人的预约、正在发生的事件比对，提前排好“相遇”和“看见”这两种事；改主意时撤掉没走的预约，
//!   排好的事到点再核对一次（惰性作废）。
//! - `r5` 同 `r4`，但按 8×8 区块登记整段路（不逐格写），相遇和看见在登记时按路段算出来。
//! - `r6` 混合粒度：同 `r5`，但只订到出这个区块为止（进下一个区块时再订），而且只给见闻不同的两人排
//!   相遇；谁新知道了消息，谁就把自己订好的路和区块里的人重新比一遍（按依赖唤醒 + 证书）。
//! - `r7` 同 `r6`，但每一刻可选的预约有额度（`WAKE_BUDGET`，默认 1000）：额度用完的人先逐格走、每到一格
//!   自己查，等有额度再把这个区块剩下的路订上。停留的登记是必须的，不占额度。
//!
//! 每个实现的事件记录（看见、得知、逃跑、绕路、吃饭）和每天零点的全体状态都要和 `r0` 逐字节相同。
//!
//! 用法（在 `engine/`）：
//! `cargo run --profile fast --example wake_lab -- check --n 1000 --days 2`
//! `cargo run --profile fast --example wake_lab -- run --variant r4 --n 10000 --days 1 [--dense]`
//! `run` 打一行 JSON：耗时、醒来次数、比对次数、每一刻耗时的分位数、两个指纹。
//! 其他开关：`--no-gossip`（不交换见闻，只剩看见事件）、`--commute N`（上工地点离家多远，默认 25 格）、
//! `--seed N`、`--trace`（`check` 时逐条比对，打出第一处不同）。环境变量 `WAKE_PROFILE=1` 时 `run` 另打
//! 最慢的几刻各段的耗时（指纹只为对照，不算进每一刻的耗时）。读数矩阵和结论见 issue #202。
use idle_engine::kernel::clock::{self, Timeline};
use idle_engine::kernel::rng::Rng;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::time::Instant;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const STEP: i64 = 10;
const HOUR: i64 = 3600;
const DAY: i64 = 86_400;
const RADIUS: i32 = 3;
const INC_DUR: i64 = 1800;
const HUNGER_H: i64 = 6;
const HELP_FOR: i64 = 600;
const EAT_FOR: i64 = 900;
const MARKET_EVERY: i32 = 40;
const AREA_PER_NPC: usize = 25;
const COMMUTE: i32 = 25;
const NEVER: i64 = i64::MAX;
const CHUNK: i32 = 8;

const CAUTIOUS: u8 = 1;
const DUTIFUL: u8 = 2;
const GREEDY: u8 = 4;
const OWES: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Variant {
    R0,
    R1,
    R2,
    R3,
    R4,
    R5,
    R6,
    R7,
}

impl Variant {
    fn parse(s: &str) -> Variant {
        match s {
            "r0" => Variant::R0,
            "r1" => Variant::R1,
            "r2" => Variant::R2,
            "r3" => Variant::R3,
            "r4" => Variant::R4,
            "r5" => Variant::R5,
            "r6" => Variant::R6,
            "r7" => Variant::R7,
            _ => panic!("unknown variant {s}"),
        }
    }
    fn name(self) -> &'static str {
        ["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7"][self as usize]
    }
}

// ---------------------------------------------------------------- 世界（固定的事实）

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Wolf,
    Cry,
}

struct Incident {
    t: i64,
    cell: u32,
    kind: Kind,
}

struct Person {
    home: u32,
    work: u32,
    traits: u8,
    depart: i64,
    leave: i64,
    ate: i64,
}

struct World {
    side: i32,
    gossip: bool,
    people: Vec<Person>,
    incidents: Vec<Incident>,
}

fn cell(side: i32, x: i32, y: i32) -> u32 {
    (y * side + x) as u32
}
fn xy(side: i32, c: u32) -> (i32, i32) {
    (c as i32 % side, c as i32 / side)
}

impl World {
    fn new(n: usize, days: i64, dense: bool, seed: u64, commute: i32, gossip: bool) -> World {
        let side = ((n * AREA_PER_NPC) as f64).sqrt().ceil() as i32;
        let mut rng = Rng::new(seed);
        let mid = side / 2;
        let clamp = |v: i32| v.clamp(0, side - 1);
        let mut people = Vec::with_capacity(n);
        for _ in 0..n {
            let (hx, hy) = (rng.range(0, side - 1), rng.range(0, side - 1));
            let (wx, wy) = if dense {
                (mid + rng.range(-3, 4), mid + rng.range(-3, 4))
            } else {
                (
                    clamp(hx + rng.range(-commute, commute)),
                    clamp(hy + rng.range(-commute, commute)),
                )
            };
            let roll = rng.below(100);
            let mut traits = if roll < 30 {
                CAUTIOUS
            } else if roll < 60 {
                DUTIFUL
            } else {
                GREEDY
            };
            if traits == GREEDY && rng.chance_bp(2500) {
                traits |= OWES;
            }
            people.push(Person {
                home: cell(side, hx, hy),
                work: cell(side, clamp(wx), clamp(wy)),
                traits,
                depart: 6 * HOUR + rng.range(0, 1080) as i64 * STEP,
                leave: 16 * HOUR + rng.range(0, 1080) as i64 * STEP,
                ate: -(rng.range(0, 2160) as i64) * STEP,
            });
        }
        let per_day = (n / 20).max(1);
        let mut incidents = Vec::new();
        for d in 0..days {
            for _ in 0..per_day {
                let t = d * DAY + rng.range(1, 8639) as i64 * STEP;
                let c = if rng.chance_bp(2000) {
                    // 集市附近
                    let (mx, my) = if dense {
                        (mid, mid)
                    } else {
                        nearest_market(side, rng.range(0, side - 1), rng.range(0, side - 1))
                    };
                    cell(
                        side,
                        clamp(mx + rng.range(-3, 3)),
                        clamp(my + rng.range(-3, 3)),
                    )
                } else {
                    cell(side, rng.range(0, side - 1), rng.range(0, side - 1))
                };
                let kind = if rng.below(2) == 0 {
                    Kind::Wolf
                } else {
                    Kind::Cry
                };
                incidents.push(Incident { t, cell: c, kind });
            }
        }
        incidents.sort_by_key(|i| (i.t, i.cell));
        World {
            side,
            gossip,
            people,
            incidents,
        }
    }

    fn near(&self, a: u32, b: u32) -> bool {
        let (ax, ay) = xy(self.side, a);
        let (bx, by) = xy(self.side, b);
        (ax - bx).abs() <= RADIUS && (ay - by).abs() <= RADIUS
    }

    fn market_for(&self, c: u32) -> u32 {
        let (x, y) = xy(self.side, c);
        let (mx, my) = nearest_market(self.side, x, y);
        cell(self.side, mx, my)
    }

    /// 曼哈顿路：先横后竖。第 `k` 步所在的格子（0 是起点）。
    fn path_len(&self, from: u32, to: u32) -> i64 {
        let (ax, ay) = xy(self.side, from);
        let (bx, by) = xy(self.side, to);
        ((ax - bx).abs() + (ay - by).abs()) as i64
    }
    fn path_at(&self, from: u32, to: u32, k: i64) -> u32 {
        let (ax, ay) = xy(self.side, from);
        let (bx, by) = xy(self.side, to);
        let dx = (bx - ax).abs() as i64;
        if k <= dx {
            let x = ax + (bx - ax).signum() * k as i32;
            cell(self.side, x, ay)
        } else {
            let y = ay + (by - ay).signum() * (k - dx) as i32;
            cell(self.side, bx, y)
        }
    }

    fn chunks(&self) -> usize {
        ((self.side + CHUNK - 1) / CHUNK) as usize
    }
    fn chunk_of(&self, c: u32) -> u32 {
        let (x, y) = xy(self.side, c);
        ((y / CHUNK) * self.chunks() as i32 + x / CHUNK) as u32
    }
    fn chunks_near(&self, c: u32) -> Vec<u32> {
        let (x, y) = xy(self.side, c);
        let n = self.chunks() as i32;
        let mut v = Vec::new();
        for cy in ((y - RADIUS).max(0) / CHUNK)..=((y + RADIUS).min(self.side - 1) / CHUNK) {
            for cx in ((x - RADIUS).max(0) / CHUNK)..=((x + RADIUS).min(self.side - 1) / CHUNK) {
                v.push((cy * n + cx) as u32);
            }
        }
        v
    }

    fn cells_near(&self, c: u32) -> Vec<u32> {
        let (x, y) = xy(self.side, c);
        let mut v = Vec::new();
        for yy in (y - RADIUS).max(0)..=(y + RADIUS).min(self.side - 1) {
            for xx in (x - RADIUS).max(0)..=(x + RADIUS).min(self.side - 1) {
                v.push(cell(self.side, xx, yy));
            }
        }
        v
    }
}

fn nearest_market(side: i32, x: i32, y: i32) -> (i32, i32) {
    let snap = |v: i32| {
        let m = (v / MARKET_EVERY) * MARKET_EVERY + MARKET_EVERY / 2;
        m.min(side - 1)
    };
    (snap(x), snap(y))
}

// ---------------------------------------------------------------- 会变的状态

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fx {
    None,
    Ate,
    Helped,
    Fled,
}

#[derive(Clone, Copy, Debug)]
enum Leg {
    Walk(u32),
    StayFor(i64, Fx),
    Stay(i64, Fx),
}

#[derive(Clone, Copy)]
struct Seg {
    from: u32,
    to: u32,
    t0: i64,
    len: i64,
}

#[derive(Clone, Copy)]
struct Res {
    npc: u32,
    rid: u32,
    a: i64,
    l: i64,
    arr: bool,
}

/// r5：一段路在一个区块里的那几格，或一次停留。`cut` 之后不再占格（改主意时截断）。
#[derive(Clone, Copy)]
enum PieceK {
    Move {
        from: u32,
        to: u32,
        t0: i64,
        len: i64,
        j0: i64,
        j1: i64,
    },
    Stay {
        cell: u32,
        a: i64,
        l: i64,
        arr: bool,
    },
}

#[derive(Clone, Copy)]
struct Piece {
    npc: u32,
    rid: u32,
    k: PieceK,
    cut: i64,
}

impl Piece {
    fn start(&self) -> i64 {
        match self.k {
            PieceK::Move { t0, j0, .. } => t0 + j0 * STEP,
            PieceK::Stay { a, .. } => a,
        }
    }
    /// 最后一个还有意义的时刻（占格到它之前，或在它到达）。
    fn last(&self) -> i64 {
        let e = match self.k {
            PieceK::Move { t0, len, j1, .. } => t0 + j1 * STEP + if j1 < len { STEP } else { 0 },
            PieceK::Stay { l, a, .. } => l.max(a),
        };
        e.min(self.cut)
    }
    /// 时刻 `t` 在哪一格、占不占、是不是刚走进来。
    fn at(&self, w: &World, t: i64) -> Option<(u32, bool, bool)> {
        match self.k {
            PieceK::Move {
                from,
                to,
                t0,
                len,
                j0,
                j1,
            } => {
                if t < t0 + j0 * STEP {
                    return None;
                }
                let j = (t - t0) / STEP;
                if j > j1 {
                    return None;
                }
                let on = (t - t0) % STEP == 0;
                let covers = j < len && t < self.cut;
                let arrives = on && j >= 1 && t <= self.cut;
                Some((w.path_at(from, to, j), covers, arrives))
            }
            PieceK::Stay { cell, a, l, arr } => {
                let covers = a <= t && t < l && t < self.cut;
                let arrives = arr && t == a && t <= self.cut;
                (covers || arrives).then_some((cell, covers, arrives))
            }
        }
    }
    /// 它走进格子的时刻（升序）。
    fn arrivals(&self) -> Vec<i64> {
        match self.k {
            PieceK::Move { t0, j0, j1, .. } => (j0.max(1)..=j1)
                .map(|j| t0 + j * STEP)
                .filter(|&t| t <= self.cut)
                .collect(),
            PieceK::Stay { a, arr, .. } => {
                if arr && a <= self.cut {
                    vec![a]
                } else {
                    vec![]
                }
            }
        }
    }
}

struct Npc {
    pos: u32,
    legs: VecDeque<Leg>,
    seg: Option<Seg>,
    fear: i32,
    ate: i64,
    eating: bool,
    fleeing: bool,
    helping: bool,
    knows: Vec<u32>,
    // r1–r3：下一次醒来；r4 另记自己的预约
    wake: i64,
    // 自己的预约：格子或区块、预约号、最后有意义的时刻（过了就可以忘掉）
    mine: Vec<(u32, u32, i64)>,
    next_rid: u32,
    // r6：见闻的指纹（异或），这一段路订到了第几格
    kh: u64,
    booked: i64,
    scell: u32,
    // r7：预约额度用完时改成逐格走（不订路，每到一格自己查）
    stepping: bool,
}

#[derive(Default)]
struct Stats {
    wakes: u64,
    checks: u64,
    instants: u64,
    times_ns: Vec<u64>,
    profile: bool,
    scans: u64,
    prof: Vec<(i64, u64, u64)>,
    // 每一刻：总耗时、时刻、各段结束时的累计耗时（到达、看见、闲话、反应）和反应人数、醒来人数
    slow: Vec<(u64, i64, [u64; 5], u64)>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Due {
    // 人醒来（到达、停留到点、整点）
    Npc(u32),
    // r4：看见（人、事件、格子、预约号）
    See(u32, u32, u32, u32),
    // r4：相遇（格子）
    Meet(u32),
}

struct Sim<'w> {
    w: &'w World,
    v: Variant,
    now: i64,
    end: i64,
    npcs: Vec<Npc>,
    next_inc: usize,
    active: Vec<u32>,
    // 格子 → 里面的人（r0–r3）
    grid: Vec<Vec<u32>>,
    // 格子 → 覆盖它的事件（r3、r4）
    cover: Vec<Vec<u32>>,
    // 格子 → 预约（r4）
    book: Vec<Vec<Res>>,
    // 区块 → 路段和停留（r5）；区块 → 覆盖它的事件（r5）
    chunks: Vec<Vec<Piece>>,
    cinc: Vec<Vec<u32>>,
    // r7：逐格走的人在哪一格、哪一刻走进来的；这一刻还剩多少次可选的预约
    sgrid: Vec<Vec<(u32, i64)>>,
    budget: i64,
    budget_per: i64,
    heap: BinaryHeap<Reverse<(i64, Due)>>,
    log: Fnv,
    state: Fnv,
    st: Stats,
    trace: Option<Vec<String>>,
}

struct Fnv(u64);
impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    fn eat(&mut self, xs: &[i64]) {
        for x in xs {
            for b in x.to_le_bytes() {
                self.0 ^= b as u64;
                self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
}

fn hunger_due(ate: i64) -> i64 {
    let at = ate + HUNGER_H * HOUR;
    at.div_euclid(HOUR) * HOUR + if at.rem_euclid(HOUR) == 0 { 0 } else { HOUR }
}

impl<'w> Sim<'w> {
    fn new(w: &'w World, v: Variant, days: i64, trace: bool) -> Sim<'w> {
        let ncell = (w.side * w.side) as usize;
        let npcs = w
            .people
            .iter()
            .map(|p| Npc {
                pos: p.home,
                legs: VecDeque::new(),
                seg: None,
                fear: 0,
                ate: p.ate,
                eating: false,
                fleeing: false,
                helping: false,
                knows: Vec::new(),
                wake: NEVER,
                mine: Vec::new(),
                next_rid: 0,
                kh: 0,
                booked: 0,
                scell: u32::MAX,
                stepping: false,
            })
            .collect::<Vec<_>>();
        let mut s = Sim {
            w,
            v,
            now: -STEP,
            end: days * DAY,
            npcs,
            next_inc: 0,
            active: Vec::new(),
            grid: if v <= Variant::R3 {
                vec![Vec::new(); ncell]
            } else {
                Vec::new()
            },
            cover: if v == Variant::R3 || v == Variant::R4 {
                vec![Vec::new(); ncell]
            } else {
                Vec::new()
            },
            book: if v == Variant::R4 {
                vec![Vec::new(); ncell]
            } else {
                Vec::new()
            },
            chunks: if v >= Variant::R5 {
                vec![Vec::new(); w.chunks() * w.chunks()]
            } else {
                Vec::new()
            },
            cinc: if v >= Variant::R5 {
                vec![Vec::new(); w.chunks() * w.chunks()]
            } else {
                Vec::new()
            },
            sgrid: if v == Variant::R7 {
                vec![Vec::new(); ncell]
            } else {
                Vec::new()
            },
            budget: 0,
            budget_per: 1000,
            heap: BinaryHeap::new(),
            log: Fnv::new(),
            state: Fnv::new(),
            st: Stats::default(),
            trace: trace.then(Vec::new),
        };
        if v <= Variant::R3 {
            for (i, n) in s.npcs.iter().enumerate() {
                s.grid[n.pos as usize].push(i as u32);
            }
        }
        s
    }

    fn note(&mut self, t: i64, what: i64, npc: u32, x: i64) {
        self.log.eat(&[t, what, npc as i64, x]);
        if let Some(tr) = &mut self.trace {
            tr.push(format!("{t} {what} {npc} {x}"));
        }
    }

    fn pos_at(&self, i: u32, t: i64) -> u32 {
        let n = &self.npcs[i as usize];
        match n.seg {
            Some(s) => {
                let k = ((t - s.t0) / STEP).min(s.len);
                self.w.path_at(s.from, s.to, k)
            }
            None => n.pos,
        }
    }

    fn fingerprint(&mut self, t: i64) {
        for i in 0..self.npcs.len() {
            let p = self.pos_at(i as u32, t);
            let n = &self.npcs[i];
            let mut v = vec![
                p as i64,
                n.fear as i64,
                n.ate,
                n.eating as i64,
                n.fleeing as i64,
                n.helping as i64,
                n.legs.len() as i64,
            ];
            v.extend(n.knows.iter().map(|&k| k as i64));
            self.state.eat(&v);
        }
    }

    // ------------------------------------------------ 腿：走、停

    /// 从 `t` 起把做完的腿弹掉，直到要走路（开一段路）或要停到以后。
    fn advance_legs(&mut self, i: u32, t: i64) {
        loop {
            let pos = self.npcs[i as usize].pos;
            let Some(front) = self.npcs[i as usize].legs.front().copied() else {
                // 没有安排：停到零点
                self.start_stay(i, t, (t / DAY + 1) * DAY);
                return;
            };
            match front {
                Leg::Walk(to) if to == pos => {
                    self.npcs[i as usize].legs.pop_front();
                }
                Leg::Walk(to) => {
                    let len = self.w.path_len(pos, to);
                    let seg = Seg {
                        from: pos,
                        to,
                        t0: t,
                        len,
                    };
                    self.npcs[i as usize].seg = Some(seg);
                    if self.v == Variant::R4 {
                        self.book_seg(i, seg);
                    } else if self.v == Variant::R7 {
                        if self.budget > 0 {
                            self.budget -= 1;
                            self.unstep(i);
                            self.piece_seg(i, seg);
                        } else {
                            // 额度用完：先逐格走（此刻在这一格；不算走进来）
                            self.npcs[i as usize].stepping = true;
                            self.set_sgrid(i, pos, t);
                        }
                    } else if self.v >= Variant::R5 {
                        self.piece_seg(i, seg);
                    }
                    return;
                }
                Leg::StayFor(d, fx) => {
                    self.npcs[i as usize].legs[0] = Leg::Stay(t + d, fx);
                }
                Leg::Stay(until, fx) => {
                    if until <= t {
                        self.npcs[i as usize].legs.pop_front();
                        self.finish(i, fx, until);
                    } else {
                        self.start_stay(i, t, until);
                        return;
                    }
                }
            }
        }
    }

    fn start_stay(&mut self, i: u32, t: i64, until: i64) {
        let c = self.npcs[i as usize].pos;
        if self.v == Variant::R7 {
            self.unstep(i);
        }
        if self.v == Variant::R4 {
            self.book(i, c, t, until, false);
        } else if self.v >= Variant::R5 {
            self.piece(
                i,
                PieceK::Stay {
                    cell: c,
                    a: t,
                    l: until,
                    arr: false,
                },
            );
        }
    }

    fn finish(&mut self, i: u32, fx: Fx, t: i64) {
        let n = &mut self.npcs[i as usize];
        match fx {
            Fx::None => {}
            Fx::Ate => {
                n.ate = t;
                n.eating = false;
            }
            Fx::Helped => n.helping = false,
            Fx::Fled => n.fleeing = false,
        }
    }

    /// 这一刻轮到它的到达或停留到点（第 1 段）。走到的格子记进 `arrived`（r0–r3）。
    fn arrive(&mut self, i: u32, t: i64, arrived: &mut Vec<(u32, u32)>) {
        let iu = i as usize;
        if let Some(s) = self.npcs[iu].seg {
            let k = (t - s.t0) / STEP;
            if k * STEP + s.t0 != t || k == 0 {
                return;
            }
            if self.v == Variant::R7 {
                self.arrive_r7(i, s, k, t, arrived);
                return;
            }
            let booked = self.npcs[iu].booked;
            if self.v == Variant::R6 && k == booked + 1 && k <= s.len {
                // 走进下一个区块：订下一段
                self.piece_run(i, s, k);
            } else if self.v >= Variant::R4 && k != s.len {
                return;
            }
            if self.v == Variant::R6 && k != s.len {
                return;
            }
            let c = self.w.path_at(s.from, s.to, k);
            let old = self.npcs[iu].pos;
            self.npcs[iu].pos = c;
            if self.v <= Variant::R3 {
                let g = &mut self.grid[old as usize];
                let p = g.iter().position(|&x| x == i).unwrap();
                g.swap_remove(p);
                self.grid[c as usize].push(i);
                arrived.push((i, c));
            }
            if k == s.len {
                self.npcs[iu].seg = None;
                self.npcs[iu].legs.pop_front();
                self.advance_legs(i, t);
            }
        } else if let Some(Leg::Stay(until, _)) = self.npcs[iu].legs.front().copied() {
            if until == t {
                self.advance_legs(i, t);
            }
        }
    }

    fn next_wake(&self, i: u32, t: i64) -> i64 {
        let n = &self.npcs[i as usize];
        let mut w = NEVER;
        if let Some(s) = n.seg {
            w = if n.stepping {
                let k = (t - s.t0) / STEP + 1;
                s.t0 + k * STEP
            } else if self.v >= Variant::R6 && n.booked < s.len {
                s.t0 + (n.booked + 1) * STEP
            } else if self.v >= Variant::R4 {
                s.t0 + s.len * STEP
            } else {
                let k = (t - s.t0) / STEP + 1;
                s.t0 + k * STEP
            };
        } else if let Some(Leg::Stay(until, _)) = n.legs.front() {
            w = *until;
        }
        let hour = (t / HOUR + 1) * HOUR;
        let h = match self.v {
            Variant::R0 | Variant::R1 => hour,
            _ if n.eating => NEVER,
            _ => hunger_due(n.ate).max(hour),
        };
        w.min(h)
    }

    fn schedule(&mut self, i: u32, t: i64) {
        if self.v == Variant::R0 {
            return;
        }
        let w = self.next_wake(i, t);
        if w != self.npcs[i as usize].wake {
            self.npcs[i as usize].wake = w;
            if w != NEVER {
                self.heap.push(Reverse((w, Due::Npc(i))));
            }
        }
    }

    // ------------------------------------------------ r4：预约

    fn book_seg(&mut self, i: u32, s: Seg) {
        self.book(i, s.from, s.t0, s.t0 + STEP.min(s.len * STEP), false);
        for k in 1..=s.len {
            let c = self.w.path_at(s.from, s.to, k);
            let a = s.t0 + k * STEP;
            let l = if k == s.len { a } else { a + STEP };
            self.book(i, c, a, l, true);
        }
    }

    fn book(&mut self, i: u32, c: u32, a: i64, l: i64, arr: bool) {
        let now = self.now;
        let rid = {
            let n = &mut self.npcs[i as usize];
            n.next_rid += 1;
            n.mine.push((c, n.next_rid, NEVER));
            n.next_rid
        };
        let list = &mut self.book[c as usize];
        list.retain(|r| r.l > now || r.a >= now);
        let mut meets = Vec::new();
        for r in list.iter().filter(|_| self.w.gossip) {
            self.st.checks += 1;
            if r.npc == i {
                continue;
            }
            if arr && r.a <= a && a < r.l {
                meets.push(a);
            }
            if r.arr && a <= r.a && r.a < l {
                meets.push(r.a);
            }
        }
        list.push(Res {
            npc: i,
            rid,
            a,
            l,
            arr,
        });
        for m in meets {
            self.heap.push(Reverse((m, Due::Meet(c))));
        }
        if arr {
            let w = self.w;
            self.cover[c as usize].retain(|&k| w.incidents[k as usize].t + INC_DUR > now);
            for k in 0..self.cover[c as usize].len() {
                let inc = self.cover[c as usize][k];
                let s = self.w.incidents[inc as usize].t;
                self.st.checks += 1;
                if s <= a && a < s + INC_DUR && a >= now {
                    self.heap.push(Reverse((a, Due::See(i, inc, c, rid))));
                }
            }
        }
    }

    /// 改主意：没走的预约撤掉，正在用的截到 `t`。
    fn unbook(&mut self, i: u32, t: i64) {
        let mine = std::mem::take(&mut self.npcs[i as usize].mine);
        let mut keep = Vec::new();
        for (c, rid, _) in mine {
            let list = &mut self.book[c as usize];
            if let Some(p) = list.iter().position(|r| r.npc == i && r.rid == rid) {
                if list[p].a > t {
                    list.swap_remove(p);
                } else {
                    list[p].l = list[p].l.min(t);
                    if list[p].l > t || list[p].a == t {
                        keep.push((c, rid, NEVER));
                    }
                }
            }
        }
        self.npcs[i as usize].mine = keep;
    }

    fn occupants_r4(&self, c: u32, t: i64) -> Vec<u32> {
        let mut v: Vec<u32> = self.book[c as usize]
            .iter()
            .filter(|r| r.a <= t && t < r.l)
            .map(|r| r.npc)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    // ------------------------------------------------ r7：额度用完时逐格走

    fn set_sgrid(&mut self, i: u32, c: u32, ta: i64) {
        self.del_sgrid(i);
        self.sgrid[c as usize].push((i, ta));
        self.npcs[i as usize].scell = c;
    }

    fn del_sgrid(&mut self, i: u32) {
        let c = self.npcs[i as usize].scell;
        if c != u32::MAX {
            let g = &mut self.sgrid[c as usize];
            let p = g.iter().position(|e| e.0 == i).unwrap();
            g.swap_remove(p);
            self.npcs[i as usize].scell = u32::MAX;
        }
    }

    fn unstep(&mut self, i: u32) {
        self.npcs[i as usize].stepping = false;
        self.del_sgrid(i);
    }

    fn arrive_r7(&mut self, i: u32, s: Seg, k: i64, t: i64, arrived: &mut Vec<(u32, u32)>) {
        let iu = i as usize;
        let c = self.w.path_at(s.from, s.to, k);
        if self.npcs[iu].stepping {
            self.npcs[iu].pos = c;
            self.set_sgrid(i, c, t);
            arrived.push((i, c));
            if k == s.len {
                self.npcs[iu].seg = None;
                self.npcs[iu].legs.pop_front();
                self.advance_legs(i, t);
            } else if self.budget > 0 {
                // 有额度了：把这个区块剩下的路订上，回到按区块走
                self.budget -= 1;
                self.unstep(i);
                self.piece_run(i, s, k);
            }
            return;
        }
        let booked = self.npcs[iu].booked;
        if k == booked + 1 && k < s.len {
            if self.budget > 0 {
                self.budget -= 1;
                self.piece_run(i, s, k);
            } else {
                self.npcs[iu].stepping = true;
                self.npcs[iu].pos = c;
                self.set_sgrid(i, c, t);
                arrived.push((i, c));
            }
            return;
        }
        if k == booked + 1 {
            // 终点自己是一个新区块：这一格必须订（让别人看得见）
            self.piece_run(i, s, k);
        }
        if k != s.len {
            return;
        }
        self.npcs[iu].pos = c;
        self.npcs[iu].seg = None;
        self.npcs[iu].legs.pop_front();
        self.advance_legs(i, t);
    }

    // ------------------------------------------------ r5：按区块登记路段（证书）

    fn piece_seg(&mut self, i: u32, s: Seg) {
        if self.v >= Variant::R6 {
            self.piece_run(i, s, 0);
            return;
        }
        let w = self.w;
        let mut j0 = 0;
        let mut ch = w.chunk_of(s.from);
        for j in 1..=s.len {
            let c = w.chunk_of(w.path_at(s.from, s.to, j));
            if c != ch {
                self.piece_in(i, ch, s, j0, j - 1);
                j0 = j;
                ch = c;
            }
        }
        self.piece_in(i, ch, s, j0, s.len);
    }

    /// r6：从第 `j0` 格起，订到出这个区块为止。
    fn piece_run(&mut self, i: u32, s: Seg, j0: i64) {
        let w = self.w;
        let ch = w.chunk_of(w.path_at(s.from, s.to, j0));
        let mut j1 = j0;
        while j1 < s.len && w.chunk_of(w.path_at(s.from, s.to, j1 + 1)) == ch {
            j1 += 1;
        }
        self.npcs[i as usize].booked = j1;
        self.piece_in(i, ch, s, j0, j1);
    }

    /// r6：两人见闻不同，相遇才有意义。
    fn differ(&self, a: u32, b: u32) -> bool {
        let (x, y) = (&self.npcs[a as usize], &self.npcs[b as usize]);
        x.kh != y.kh || x.knows.len() != y.knows.len()
    }

    /// r6：`i` 刚知道了新消息，把它订好的路（`from` 起）和区块里见闻不同的人重新比一遍。
    /// 这一刻的相遇放进 `now_meets`，以后的进堆。
    fn recheck(&mut self, i: u32, from: i64, now_meets: &mut Vec<u32>) {
        let w = self.w;
        let now = self.now;
        let mut found = Vec::new();
        for &(ch, rid, _) in &self.npcs[i as usize].mine {
            let list = &self.chunks[ch as usize];
            let Some(p) = list.iter().find(|q| q.npc == i && q.rid == rid).copied() else {
                continue;
            };
            if p.last() < from {
                continue;
            }
            let mine_arr: Vec<i64> = p.arrivals().into_iter().filter(|&t| t >= from).collect();
            let (ps, pl) = (p.start().max(from), p.last());
            for q in list {
                if q.npc == i || q.last() < ps || q.start() > pl || !self.differ(i, q.npc) {
                    continue;
                }
                for &t in &mine_arr {
                    self.st.checks += 1;
                    if let (Some(a), Some(b)) = (p.at(w, t), q.at(w, t)) {
                        if a.0 == b.0 && b.1 {
                            found.push((t, a.0));
                        }
                    }
                }
                for t in q.arrivals() {
                    if t < ps || t > pl {
                        continue;
                    }
                    self.st.checks += 1;
                    if let (Some(a), Some(b)) = (p.at(w, t), q.at(w, t)) {
                        if a.0 == b.0 && a.1 {
                            found.push((t, a.0));
                        }
                    }
                }
            }
        }
        for (t, c) in found {
            if t == now {
                now_meets.push(c);
            } else {
                self.heap.push(Reverse((t, Due::Meet(c))));
            }
        }
    }

    fn piece_in(&mut self, i: u32, ch: u32, s: Seg, j0: i64, j1: i64) {
        self.piece_at(
            i,
            ch,
            PieceK::Move {
                from: s.from,
                to: s.to,
                t0: s.t0,
                len: s.len,
                j0,
                j1,
            },
        );
    }

    fn piece(&mut self, i: u32, k: PieceK) {
        let PieceK::Stay { cell, .. } = k else {
            unreachable!()
        };
        let ch = self.w.chunk_of(cell);
        self.piece_at(i, ch, k);
    }

    fn piece_at(&mut self, i: u32, ch: u32, k: PieceK) {
        let w = self.w;
        let now = self.now;
        let mut p = Piece {
            npc: i,
            rid: 0,
            k,
            cut: NEVER,
        };
        let rid = {
            let n = &mut self.npcs[i as usize];
            n.next_rid += 1;
            p.rid = n.next_rid;
            n.mine.retain(|m| m.2 >= now);
            n.mine.push((ch, n.next_rid, p.last()));
            n.next_rid
        };
        let list = &mut self.chunks[ch as usize];
        list.retain(|q| q.last() >= now);
        self.st.scans += list.len() as u64;
        let mine_arr = p.arrivals();
        let (ps, pl) = (p.start(), p.last());
        let mut meets = Vec::new();
        let r6 = self.v >= Variant::R6;
        let (kh, kl) = (self.npcs[i as usize].kh, self.npcs[i as usize].knows.len());
        for q in list.iter().filter(|_| w.gossip) {
            if q.npc == i || q.last() < ps || q.start() > pl {
                continue;
            }
            if r6 {
                let o = &self.npcs[q.npc as usize];
                if o.kh == kh && o.knows.len() == kl {
                    continue;
                }
            }
            // 我走进来时它在；它走进来时我在
            for &t in &mine_arr {
                self.st.checks += 1;
                if let (Some(a), Some(b)) = (p.at(w, t), q.at(w, t)) {
                    if a.0 == b.0 && b.1 {
                        meets.push((t, a.0));
                    }
                }
            }
            for t in q.arrivals() {
                if t < ps || t > pl {
                    continue;
                }
                self.st.checks += 1;
                if let (Some(a), Some(b)) = (p.at(w, t), q.at(w, t)) {
                    if a.0 == b.0 && a.1 {
                        meets.push((t, a.0));
                    }
                }
            }
        }
        list.push(p);
        for (t, c) in meets {
            self.heap.push(Reverse((t, Due::Meet(c))));
        }
        if !mine_arr.is_empty() {
            self.cinc[ch as usize].retain(|&k| w.incidents[k as usize].t + INC_DUR > now);
            for k in 0..self.cinc[ch as usize].len() {
                let inc = self.cinc[ch as usize][k];
                let ic = &w.incidents[inc as usize];
                for &t in &mine_arr {
                    self.st.checks += 1;
                    if t >= now && ic.t <= t && t < ic.t + INC_DUR {
                        let c = p.at(w, t).unwrap().0;
                        if w.near(c, ic.cell) {
                            self.heap.push(Reverse((t, Due::See(i, inc, ch, rid))));
                            break;
                        }
                    }
                }
            }
        }
    }

    fn unpiece(&mut self, i: u32, t: i64) {
        let mine = std::mem::take(&mut self.npcs[i as usize].mine);
        let mut keep = Vec::new();
        for (ch, rid, last) in mine {
            if last < t {
                continue;
            }
            let list = &mut self.chunks[ch as usize];
            if let Some(p) = list.iter().position(|q| q.npc == i && q.rid == rid) {
                if list[p].start() > t {
                    list.swap_remove(p);
                } else {
                    list[p].cut = list[p].cut.min(t);
                    keep.push((ch, rid, list[p].last()));
                }
            }
        }
        self.npcs[i as usize].mine = keep;
    }

    fn start_r5(&mut self, inc: u32, t: i64, seen: &mut Vec<(u32, u32)>) {
        let w = self.w;
        let ic = &w.incidents[inc as usize];
        for ch in w.chunks_near(ic.cell) {
            self.cinc[ch as usize].push(inc);
            for q in &self.chunks[ch as usize] {
                self.st.checks += 1;
                if let Some((c, true, _)) = q.at(w, t) {
                    if w.near(c, ic.cell) {
                        seen.push((q.npc, inc));
                        continue;
                    }
                }
                for a in q.arrivals() {
                    if a <= t || a >= t + INC_DUR {
                        continue;
                    }
                    if w.near(q.at(w, a).unwrap().0, ic.cell) {
                        self.heap
                            .push(Reverse((a, Due::See(q.npc, inc, ch, q.rid))));
                        break;
                    }
                }
            }
        }
    }

    /// 这一格这一刻的人；没人在这一刻走进来就是 `None`。
    fn occupants_r5(&self, c: u32, t: i64, stepped: bool) -> Option<Vec<u32>> {
        let ch = self.w.chunk_of(c);
        let mut v = Vec::new();
        // r7：这一刻有逐格走的人走进这一格
        let mut arrival = stepped;
        if self.v == Variant::R7 {
            for &(i, ta) in &self.sgrid[c as usize] {
                if ta == t {
                    v.push(i);
                }
            }
        }
        for q in &self.chunks[ch as usize] {
            if let Some((cc, covers, arrives)) = q.at(self.w, t) {
                if cc == c {
                    arrival |= arrives;
                    if covers {
                        v.push(q.npc);
                    }
                }
            }
        }
        if !arrival {
            return None;
        }
        v.sort_unstable();
        v.dedup();
        Some(v)
    }

    // ------------------------------------------------ 一刻

    fn learn(&mut self, i: u32, inc: u32) -> bool {
        let k = &mut self.npcs[i as usize].knows;
        match k.binary_search(&inc) {
            Ok(_) => false,
            Err(p) => {
                k.insert(p, inc);
                let mut z = (inc as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                z = (z ^ (z >> 31)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                self.npcs[i as usize].kh ^= z ^ (z >> 29);
                true
            }
        }
    }

    fn step_instant(&mut self, t: i64) {
        // 指纹只为对照，不算进这一刻的耗时
        if t % DAY == 0 {
            self.fingerprint(t);
        }
        let t0 = Instant::now();
        let mut marks = [0u64; 5];
        self.budget = self.budget_per;
        let checks0 = self.st.checks;
        let scans0 = self.st.scans;
        self.st.instants += 1;
        // 这一刻要处理的人和事
        let mut wake: Vec<u32> = Vec::new();
        let mut sees: Vec<(u32, u32, u32, u32)> = Vec::new();
        let mut meets: Vec<u32> = Vec::new();
        if self.v == Variant::R0 {
            wake.extend(0..self.npcs.len() as u32);
        } else {
            while let Some(Reverse((tt, d))) = self.heap.peek().copied() {
                if tt != t {
                    break;
                }
                self.heap.pop();
                match d {
                    Due::Npc(i) => {
                        if self.npcs[i as usize].wake == t {
                            wake.push(i);
                        }
                    }
                    Due::See(i, inc, c, rid) => sees.push((i, inc, c, rid)),
                    Due::Meet(c) => meets.push(c),
                }
            }
            wake.sort_unstable();
            wake.dedup();
        }
        // 1. 到达
        let mut arrived: Vec<(u32, u32)> = Vec::new();
        for &i in &wake {
            self.st.wakes += 1;
            self.arrive(i, t, &mut arrived);
        }
        // r4：走完一段、接着停下时写的预约，可能和这一刻走进来的人相遇
        while let Some(Reverse((tt, d))) = self.heap.peek().copied() {
            if tt != t {
                break;
            }
            self.heap.pop();
            match d {
                Due::Meet(c) => meets.push(c),
                Due::See(i, inc, c, rid) => sees.push((i, inc, c, rid)),
                Due::Npc(_) => {}
            }
        }
        marks[0] = t0.elapsed().as_nanos() as u64;
        // 2. 事件开始
        let mut started = Vec::new();
        while self.next_inc < self.w.incidents.len() && self.w.incidents[self.next_inc].t == t {
            started.push(self.next_inc as u32);
            self.next_inc += 1;
        }
        let w = self.w;
        self.active
            .retain(|&k| w.incidents[k as usize].t + INC_DUR > t);
        self.active.extend(started.iter().copied());
        // 3. 看见
        let mut seen: Vec<(u32, u32)> = Vec::new();
        for &inc in &started {
            let ic = w.incidents[inc as usize].cell;
            match self.v {
                Variant::R0 | Variant::R1 | Variant::R2 => {
                    for i in 0..self.npcs.len() as u32 {
                        self.st.checks += 1;
                        if w.near(self.npcs[i as usize].pos, ic) {
                            seen.push((i, inc));
                        }
                    }
                }
                Variant::R3 => {
                    for c in w.cells_near(ic) {
                        self.cover[c as usize].push(inc);
                        for &i in &self.grid[c as usize] {
                            self.st.checks += 1;
                            seen.push((i, inc));
                        }
                    }
                }
                Variant::R5 | Variant::R6 => self.start_r5(inc, t, &mut seen),
                Variant::R7 => {
                    self.start_r5(inc, t, &mut seen);
                    for c in w.cells_near(ic) {
                        for &(i, ta) in &self.sgrid[c as usize] {
                            self.st.checks += 1;
                            if ta == t {
                                seen.push((i, inc));
                            }
                        }
                    }
                }
                Variant::R4 => {
                    for c in w.cells_near(ic) {
                        self.cover[c as usize].push(inc);
                        for r in &self.book[c as usize] {
                            self.st.checks += 1;
                            if r.a <= t && t < r.l {
                                seen.push((r.npc, inc));
                            } else if r.arr && t < r.a && r.a < t + INC_DUR {
                                self.heap
                                    .push(Reverse((r.a, Due::See(r.npc, inc, c, r.rid))));
                            }
                        }
                    }
                }
            }
        }
        match self.v {
            Variant::R0 | Variant::R1 | Variant::R2 => {
                for &(i, c) in &arrived {
                    for &inc in &self.active {
                        self.st.checks += 1;
                        if w.near(c, w.incidents[inc as usize].cell) {
                            seen.push((i, inc));
                        }
                    }
                }
            }
            Variant::R3 => {
                for &(i, c) in &arrived {
                    self.cover[c as usize].retain(|&k| w.incidents[k as usize].t + INC_DUR > t);
                    for &inc in &self.cover[c as usize] {
                        self.st.checks += 1;
                        let s = w.incidents[inc as usize].t;
                        if s <= t && t < s + INC_DUR {
                            seen.push((i, inc));
                        }
                    }
                }
            }
            Variant::R5 | Variant::R6 | Variant::R7 => {
                for &(i, c) in &arrived {
                    // r7：逐格走的人自己查这一格
                    let ch = w.chunk_of(c);
                    for &inc in &self.cinc[ch as usize] {
                        self.st.checks += 1;
                        let ic = &w.incidents[inc as usize];
                        if ic.t <= t && t < ic.t + INC_DUR && w.near(c, ic.cell) {
                            seen.push((i, inc));
                        }
                    }
                }
                for &(i, inc, ch, rid) in &sees {
                    self.st.checks += 1;
                    if self.chunks[ch as usize]
                        .iter()
                        .any(|p| p.npc == i && p.rid == rid && p.at(w, t).is_some_and(|x| x.2))
                    {
                        seen.push((i, inc));
                    }
                }
            }
            Variant::R4 => {
                for &(i, inc, c, rid) in &sees {
                    self.st.checks += 1;
                    if self.book[c as usize]
                        .iter()
                        .any(|r| r.npc == i && r.rid == rid && r.a == t)
                    {
                        seen.push((i, inc));
                    }
                }
            }
        }
        seen.sort_unstable();
        seen.dedup();
        let mut fresh: Vec<(u32, u32)> = Vec::new();
        for (i, inc) in seen {
            if self.learn(i, inc) {
                self.note(t, 1, i, inc as i64);
                fresh.push((i, inc));
            }
        }
        if self.v >= Variant::R6 && w.gossip {
            let mut who: Vec<u32> = fresh.iter().map(|&(i, _)| i).collect();
            who.dedup();
            for i in who {
                self.recheck(i, t, &mut meets);
            }
        }
        let p3 = fresh.len();
        marks[1] = t0.elapsed().as_nanos() as u64;
        // 4. 交换见闻
        let mut arr_cells: Vec<u32> = arrived.iter().map(|a| a.1).collect();
        arr_cells.sort_unstable();
        let mut cells: Vec<u32> = if self.v == Variant::R7 {
            meets.extend(arrived.iter().map(|&(_, c)| c));
            meets
        } else if self.v >= Variant::R4 {
            meets
        } else {
            arrived.iter().map(|&(_, c)| c).collect()
        };
        cells.sort_unstable();
        cells.dedup();
        if !w.gossip {
            cells.clear();
        }
        for c in cells {
            let occ = if self.v >= Variant::R5 {
                let stepped = self.v == Variant::R7 && arr_cells.binary_search(&c).is_ok();
                match self.occupants_r5(c, t, stepped) {
                    Some(v) => v,
                    None => continue,
                }
            } else if self.v == Variant::R4 {
                let has_arrival = self.book[c as usize].iter().any(|r| r.arr && r.a == t);
                if !has_arrival {
                    continue;
                }
                self.occupants_r4(c, t)
            } else {
                let mut v = self.grid[c as usize].clone();
                v.sort_unstable();
                v
            };
            if occ.len() < 2 {
                continue;
            }
            self.st.checks += occ.len() as u64;
            let mut all: Vec<u32> = occ
                .iter()
                .flat_map(|&i| self.npcs[i as usize].knows.iter().copied())
                .collect();
            all.sort_unstable();
            all.dedup();
            for &i in &occ {
                for &inc in &all {
                    if self.learn(i, inc) {
                        self.note(t, 2, i, inc as i64);
                        fresh.push((i, inc));
                    }
                }
            }
        }
        if self.v >= Variant::R6 && w.gossip {
            let mut who: Vec<u32> = fresh[p3..].iter().map(|&(i, _)| i).collect();
            who.sort_unstable();
            who.dedup();
            let mut none = Vec::new();
            for i in who {
                self.recheck(i, t + STEP, &mut none);
            }
        }
        fresh.sort_unstable();
        marks[2] = t0.elapsed().as_nanos() as u64;
        // 5. 反应
        let midnight = t % DAY == 0 && t < self.end;
        let mut react: Vec<u32> = fresh.iter().map(|&(i, _)| i).collect();
        if midnight || self.v == Variant::R0 {
            react.extend(0..self.npcs.len() as u32);
        } else {
            react.extend(wake.iter().copied());
        }
        react.sort_unstable();
        react.dedup();
        let mut fi = 0;
        for &i in &react {
            let mut news = Vec::new();
            while fi < fresh.len() && fresh[fi].0 == i {
                news.push(fresh[fi].1);
                fi += 1;
            }
            self.react(i, t, midnight, &news);
        }
        for &i in &wake {
            self.schedule(i, t);
        }
        // 第 5 段改主意时写的预约若排到这一刻，这一刻的相遇已经在第 4 段处理过
        while self.heap.peek().is_some_and(|Reverse((tt, _))| *tt <= t) {
            self.heap.pop();
        }
        let total = t0.elapsed().as_nanos() as u64;
        self.st.times_ns.push(total);
        if self.st.profile {
            marks[3] = total;
            marks[4] = react.len() as u64;
            self.st
                .prof
                .push((t, self.st.checks - checks0, self.st.scans - scans0));
            self.st.slow.push((total, t, marks, wake.len() as u64));
        }
    }

    fn react(&mut self, i: u32, t: i64, midnight: bool, news: &[u32]) {
        if self.v != Variant::R0 || !news.is_empty() || midnight || t % HOUR == 0 {
            self.st.wakes += 1;
        }
        let w = self.w;
        let p = &w.people[i as usize];
        let mut replan = false;
        let mut notes: Vec<(i64, i64)> = Vec::new();
        let idle_before = self.npcs[i as usize].seg.is_none();
        if midnight {
            let day = t / DAY;
            let n = &mut self.npcs[i as usize];
            n.fear /= 2;
            if n.fleeing {
                n.fleeing = false;
            }
            n.legs.push_back(Leg::Stay(day * DAY + p.depart, Fx::None));
            n.legs.push_back(Leg::Walk(p.work));
            n.legs.push_back(Leg::Stay(day * DAY + p.leave, Fx::None));
            n.legs.push_back(Leg::Walk(p.home));
            if idle_before {
                replan = true;
            }
        }
        for &inc in news {
            let ic = &w.incidents[inc as usize];
            let n = &mut self.npcs[i as usize];
            match ic.kind {
                Kind::Wolf => {
                    n.fear += 1;
                    if !n.fleeing && (p.traits & CAUTIOUS != 0 || n.fear >= 2) {
                        n.fleeing = true;
                        n.eating = false;
                        n.helping = false;
                        n.legs.clear();
                        n.legs.push_back(Leg::Walk(p.home));
                        n.legs.push_back(Leg::Stay((t / DAY + 1) * DAY, Fx::Fled));
                        replan = true;
                        notes.push((3, inc as i64));
                    }
                }
                Kind::Cry => {
                    let wants =
                        p.traits & DUTIFUL != 0 || p.traits & (GREEDY | OWES) == GREEDY | OWES;
                    if wants && !n.fleeing && !n.helping {
                        n.helping = true;
                        n.legs.push_front(Leg::StayFor(HELP_FOR, Fx::Helped));
                        n.legs.push_front(Leg::Walk(ic.cell));
                        replan = true;
                        notes.push((4, inc as i64));
                    }
                }
            }
        }
        if t % HOUR == 0 {
            let n = &mut self.npcs[i as usize];
            if !n.eating && !n.fleeing && t >= hunger_due(n.ate) {
                n.eating = true;
                n.legs.push_front(Leg::StayFor(EAT_FOR, Fx::Ate));
                let m = w.market_for(n.pos_hint(w, t));
                n.legs.push_front(Leg::Walk(m));
                replan = true;
                notes.push((5, 0));
            }
        }
        for (what, x) in notes {
            self.note(t, what, i, x);
        }
        if replan {
            // 从此刻的位置重新开始
            let pos = self.pos_at(i, t);
            if self.v == Variant::R4 {
                self.unbook(i, t);
            } else if self.v >= Variant::R5 {
                self.unpiece(i, t);
            }
            let n = &mut self.npcs[i as usize];
            n.seg = None;
            n.pos = pos;
            self.advance_legs(i, t);
            if self.v != Variant::R0 {
                // 醒来时间可能变了
                self.npcs[i as usize].wake = NEVER;
                self.schedule(i, t);
            }
        }
    }
}

impl Npc {
    /// 吃饭去哪个集市按“此刻所在的格子”定；r4 里 `pos` 只在一段路走完时更新，要按路算。
    fn pos_hint(&self, w: &World, t: i64) -> u32 {
        match self.seg {
            Some(s) => w.path_at(s.from, s.to, ((t - s.t0) / STEP).min(s.len)),
            None => self.pos,
        }
    }
}

impl Timeline for Sim<'_> {
    type Frame = ();
    fn now(&self) -> i64 {
        self.now
    }
    fn set_now(&mut self, t: i64) {
        self.now = t;
    }
    fn running(&self) -> bool {
        true
    }
    fn begin(&mut self) {}
    fn frame(&self) {}
    fn next_event(&self, _: &()) -> i64 {
        if self.v == Variant::R0 {
            return self.now + STEP;
        }
        let mut t = (self.now.div_euclid(DAY) + 1) * DAY;
        if let Some(Reverse((h, _))) = self.heap.peek() {
            t = t.min(*h);
        }
        if let Some(i) = self.w.incidents.get(self.next_inc) {
            t = t.min(i.t);
        }
        t
    }
    fn due(&self, _: &(), t: i64) -> bool {
        self.v == Variant::R0
            || t % DAY == 0
            || self.heap.peek().is_some_and(|Reverse((h, _))| *h == t)
            || self
                .w
                .incidents
                .get(self.next_inc)
                .is_some_and(|i| i.t == t)
    }
    fn instant(&mut self, _: &(), t: i64) {
        self.step_instant(t);
    }
}

// ---------------------------------------------------------------- 跑

struct Out {
    log: u64,
    state: u64,
    secs: f64,
    st: Stats,
}

fn run(w: &World, v: Variant, days: i64, trace: bool) -> (Out, Option<Vec<String>>) {
    let mut s = Sim::new(w, v, days, trace);
    s.st.profile = std::env::var("WAKE_PROFILE").is_ok();
    if let Some(b) = std::env::var("WAKE_BUDGET")
        .ok()
        .and_then(|b| b.parse().ok())
    {
        s.budget_per = b;
    }
    let t0 = Instant::now();
    clock::advance(&mut s, days * DAY);
    s.fingerprint(days * DAY);
    let secs = t0.elapsed().as_secs_f64();
    let tr = s.trace.take();
    (
        Out {
            log: s.log.0,
            state: s.state.0,
            secs,
            st: s.st,
        },
        tr,
    )
}

fn pct(v: &mut [u64], q: f64) -> u64 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    v[((v.len() - 1) as f64 * q).round() as usize]
}

fn arg<T: std::str::FromStr>(args: &[String], name: &str, def: T) -> T {
    args.iter()
        .position(|a| a == name)
        .and_then(|p| args.get(p + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(def)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("check");
    let n: usize = arg(&args, "--n", 1000);
    let days: i64 = arg(&args, "--days", 1);
    let seed: u64 = arg(&args, "--seed", 1);
    let dense = args.iter().any(|a| a == "--dense");
    let commute: i32 = arg(&args, "--commute", COMMUTE);
    let gossip = !args.iter().any(|a| a == "--no-gossip");
    let w = World::new(n, days, dense, seed, commute, gossip);
    match cmd {
        "check" => {
            let vs: Vec<Variant> = match args.iter().position(|a| a == "--variants") {
                Some(p) => args[p + 1].split(',').map(Variant::parse).collect(),
                None => vec![
                    Variant::R0,
                    Variant::R1,
                    Variant::R2,
                    Variant::R3,
                    Variant::R4,
                    Variant::R5,
                    Variant::R6,
                    Variant::R7,
                ],
            };
            let trace = args.iter().any(|a| a == "--trace");
            let (r0, t0) = run(&w, vs[0], days, trace);
            if let Some(tr) = &t0 {
                let mut by = [0usize; 6];
                for l in tr {
                    let k: usize = l.split(' ').nth(1).unwrap().parse().unwrap();
                    by[k] += 1;
                }
                println!(
                    "events: see {} heard {} flee {} help {} eat {}",
                    by[1], by[2], by[3], by[4], by[5]
                );
            }
            println!(
                "{} log {:016x} state {:016x} {:.2}s",
                vs[0].name(),
                r0.log,
                r0.state,
                r0.secs
            );
            let mut ok = true;
            for &v in &vs[1..] {
                let (o, t) = run(&w, v, days, trace);
                let same = o.log == r0.log && o.state == r0.state;
                ok &= same;
                println!(
                    "{} log {:016x} state {:016x} {:.2}s {}",
                    v.name(),
                    o.log,
                    o.state,
                    o.secs,
                    if same { "ok" } else { "DIFF" }
                );
                if let (false, Some(a), Some(b)) = (same, &t0, &t) {
                    for (k, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                        if x != y {
                            println!("  first diff at #{k}: {x} | {y}");
                            break;
                        }
                    }
                    if a.len() != b.len() {
                        println!("  lengths {} vs {}", a.len(), b.len());
                    }
                }
            }
            std::process::exit(if ok { 0 } else { 1 });
        }
        "run" => {
            let v = Variant::parse(&arg(&args, "--variant", "r4".to_string()));
            let (mut o, _) = run(&w, v, days, false);
            if !o.st.slow.is_empty() {
                o.st.slow.sort_unstable_by(|a, b| b.0.cmp(&a.0));
                for (tot, t, m, woke) in o.st.slow.iter().take(6) {
                    let (_, c, sc) = o.st.prof.iter().find(|p| p.0 == *t).copied().unwrap();
                    eprintln!("  checks {c} piece-list scans {sc}");
                    eprintln!(
                        "t={t} ({}h{:02}) total {:.2}ms | arrive {:.2} see {:.2} gossip {:.2} react {:.2} | woke {woke} react {}",
                        (t % DAY) / HOUR,
                        (t % HOUR) / 60,
                        *tot as f64 / 1e6,
                        m[0] as f64 / 1e6,
                        (m[1] - m[0]) as f64 / 1e6,
                        (m[2] - m[1]) as f64 / 1e6,
                        (m[3] - m[2]) as f64 / 1e6,
                        m[4]
                    );
                }
            }
            let busy: Vec<u64> = o.st.times_ns.clone();
            let p50 = pct(&mut o.st.times_ns, 0.5);
            let p95 = pct(&mut o.st.times_ns, 0.95);
            let p99 = pct(&mut o.st.times_ns, 0.99);
            let max = busy.iter().copied().max().unwrap_or(0);
            println!(
                "{{\"variant\":\"{}\",\"n\":{},\"days\":{},\"dense\":{},\"commute\":{},\"gossip\":{},\"side\":{},\"incidents\":{},\"secs\":{:.4},\"instants\":{},\"wakes\":{},\"checks\":{},\"p50_us\":{:.2},\"p95_us\":{:.2},\"p99_us\":{:.2},\"max_us\":{:.2},\"log\":\"{:016x}\",\"state\":\"{:016x}\"}}",
                v.name(),
                n,
                days,
                dense,
                commute,
                gossip,
                w.side,
                w.incidents.len(),
                o.secs,
                o.st.instants,
                o.st.wakes,
                o.st.checks,
                p50 as f64 / 1000.0,
                p95 as f64 / 1000.0,
                p99 as f64 / 1000.0,
                max as f64 / 1000.0,
                o.log,
                o.state
            );
        }
        _ => panic!("usage: wake_lab check|run [--n N] [--days D] [--dense] [--variant rK]"),
    }
}
