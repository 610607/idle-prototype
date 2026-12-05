//! 实验（远征图预研第 5 项）：移动触发、带现实时间冷却的数值反应，离线推进时连锁会不会停；
//! 以及“单向账本”前提下，标签侧按事件跳和逐秒推进是否逐字节一致、和实体存放顺序无关。
//!
//! 只用 `kernel::rng`，不碰游戏层。一张方格地图上有 N 个实体（镇民、匪徒、野兽），成群放置；
//! 七成在两个点之间巡逻，三成不动。一秒一步。标签和反应（都是“规则书”里的一行）：
//! - 警戒（走进触发，冷却 `cd_sentry`）：敌对的走进警戒者 2 格内，过警戒者的反射延迟后，若还在 2 格内
//!   且冷却好了，给对方挂一层“标记”。
//! - 引爆（数值过线）：标记到 3 层，当场消耗 3 层，1 格内所有实体（含自己）掉血并被推开 1 格。被推也算
//!   移动，会触发别人的“走进”。
//! - 引燃（走进触发 + 状态变化触发）：带“油”的实体和燃烧的实体到了 1 格内（谁走过来、或谁刚烧起来），
//!   过油者的反射延迟后烧起来：油用掉，烧 `BURN` 秒、每秒掉血，烧起来的瞬间再去点它旁边的油。
//! - 切磋（持续条件 + 冷却 `cd_spar`）：两个带“切磋”的实体在 1 格内，冷却好了就出手：敌对的掉血，友方加经验。
//!   这是“只要条件成立就按冷却反复触发”的一类，也是最可能停不下来的一类。
//! - 逃跑 / 恢复（血量过线）：血量低于四成逃回家，回到七成恢复巡逻。死了 `respawn` 秒后在家复活，标签复原。
//!
//! 单向账本：实体只往账本追加带时刻的记录（干活的实体活着、没在逃时有产出速率；击杀给对方一笔赏金），
//! 从不读账本。账本在结尾和每小时按记录闭式算，和逐秒累加比对。
//!
//! 同一秒里的先后（两个实现都照这个来，所有遍历按实体编号，不按存放位置）：
//! 0. 结算：燃烧的掉血、不烧的回血（到上限为止）；账本逐秒累加（只 r0）。
//! 1. 移动：到点的实体走一格（巡逻、逃跑）。移动当场按新旧位置算出“谁走进了谁的范围”，排下反应。
//! 2. 延迟反应：到点的警戒、引燃（按 警戒者/油者、行、对象 排序）。
//! 3. a 引爆：标记 ≥3 的；b 切磋：冷却好了且身边有切磋对象的。
//! 4. 过线：死亡、逃跑、恢复。
//! 5. 到期：燃烧结束、复活。
//!
//! 实现：
//! - `r0` 参照：每秒把所有实体看一遍（结算、谁到点走、谁的条件成立）。
//! - `r1` 按事件跳：只在有事的秒醒来；移动、延迟反应、冷却到期后的切磋检查、血量过线（燃烧和回血是直线，
//!   过线时刻直接算出）、燃烧结束、复活都排进日程堆。
//!
//! 用法（在 `engine/`）：
//! `cargo run --profile fast --example react_lab -- check [--n 12 --hours 8]`  r0 / r1 / 打乱存放顺序的 r1 三方对照
//! `cargo run --profile fast --example react_lab -- run --variant r1 --n 1000 --hours 72 [--still] [--cd-spar 30]`
//! 其他开关：`--cd-sentry N`、`--cd-spar N`（秒）、`--no-spar`、`--no-respawn`、`--still`（谁都不巡逻）、
//! `--shuffle SEED`（打乱存放顺序）、`--naive`（r1 按存放顺序处理同一秒的事，用来演示顺序依赖）、
//! `--hourly 文件`（每小时的非空秒数和各类反应次数，CSV）。
use idle_engine::kernel::rng::Rng;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fmt::Write as _;
use std::time::Instant;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const HOUR: i64 = 3600;
const NEVER: i64 = i64::MAX / 4;
const BURN: i64 = 60;
const BURN_DPS: i64 = 15;
const BLAST: i64 = 300;
const SPAR_DMG: i64 = 40;
const BOUNTY: i64 = 50;
const AREA: i64 = 12;

const SENTRY: u8 = 0;
const IGNITE: u8 = 1;

const P_MOVE: u8 = 1;
const P_REACT: u8 = 2;
const P_BLAST: u8 = 3;
const P_SPAR: u8 = 4;
const P_LINE: u8 = 5;
const P_EXPIRE: u8 = 6;

#[derive(Clone)]
struct Opts {
    n: usize,
    hours: i64,
    seed: u64,
    cd_sentry: i64,
    cd_spar: i64,
    spar: bool,
    respawn: i64,
    still: bool,
    shuffle: Option<u64>,
    naive: bool,
    /// 每群只有一个派系（敌对的只在巡逻交错时碰面）；默认各群混居。
    sep: bool,
}

#[derive(Clone)]
struct Ent {
    id: u32,
    fac: u8,
    alive: bool,
    pos: u32,
    home: u32,
    way: [u32; 2],
    leg: usize,
    speed: i64,
    next_move: i64,
    mver: u32,
    fleeing: bool,
    sentry: bool,
    oil0: bool,
    oil: bool,
    spar: bool,
    burn_end: i64,
    marks: u8,
    xp: u32,
    reflex: i64,
    cd_sentry: i64,
    cd_spar: i64,
    // 血量：hb 是 tb 时刻的值；之后按燃烧（掉）或回血（涨到上限）走直线。
    hb: i64,
    tb: i64,
    maxhp: i64,
    regen: i64,
    rate: i64,
    respawn_at: i64,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Rec {
    Rate(i64),
    Once(i64),
}

#[derive(Default, Clone)]
struct Hourly {
    nonempty: u64,
    /// 有反应、过线或到期（不只是走路）的秒数。
    busy: u64,
    acts: u64,
    reacts: u64,
    moves: u64,
    marks: u64,
    blasts: u64,
    ignites: u64,
    spars: u64,
    lines: u64,
    deaths: u64,
}

struct World {
    o: Opts,
    side: i32,
    ents: Vec<Ent>,
    slot: Vec<usize>,
    bucket: Vec<Vec<u32>>,
    stepwise: bool,
    // r0 的待发反应（每秒全扫）；r1 用日程堆
    pending: Vec<(i64, u32, u8, u32)>,
    heap: BinaryHeap<Reverse<(i64, u8, u32, u8, u32, u32)>>,
    now: i64,
    ph: u8,
    ledger: Vec<(i64, u8, Rec)>,
    log: String,
    hourly: Vec<Hourly>,
    cur: Hourly,
    busy: bool,
}

fn hostile(a: u8, b: u8) -> bool {
    a != b
}

impl World {
    fn new(o: &Opts, stepwise: bool) -> World {
        let mut rng = Rng::new(o.seed);
        let side = ((o.n as i64 * AREA) as f64).sqrt().ceil() as i32;
        let side = side.max(8);
        let cell = |x: i32, y: i32| (y.clamp(0, side - 1) * side + x.clamp(0, side - 1)) as u32;
        let groups = (o.n / 12).max(1);
        let centers: Vec<(i32, i32)> = (0..groups)
            .map(|_| (rng.range(0, side - 1), rng.range(0, side - 1)))
            .collect();
        let mut ents = Vec::with_capacity(o.n);
        for i in 0..o.n {
            let (cx, cy) = centers[i % groups];
            let (x, y) = (cx + rng.range(-3, 3), cy + rng.range(-3, 3));
            let r = if o.sep {
                ((i % groups) * 37 % 100) as u32
            } else {
                rng.below(100)
            };
            let fac = if r < 50 {
                0
            } else if r < 80 {
                1
            } else {
                2
            };
            let patrol = !o.still && rng.below(100) < 70;
            let w = cell(x + rng.range(-8, 8), y + rng.range(-8, 8));
            let home = cell(x, y);
            let maxhp = rng.range(1000, 2000) as i64;
            let sentry = fac != 2 && rng.below(100) < 30;
            let oil = rng.below(100) < 25;
            let spar = o.spar && rng.below(100) < 20;
            let rate = if fac != 2 && rng.below(100) < 40 {
                rng.range(1, 3) as i64
            } else {
                0
            };
            let speed = rng.range(2, 5) as i64;
            ents.push(Ent {
                id: i as u32,
                fac,
                alive: true,
                pos: home,
                home,
                way: [home, w],
                leg: 1,
                speed,
                next_move: if patrol {
                    1 + rng.below(speed as u32) as i64
                } else {
                    NEVER
                },
                mver: 0,
                fleeing: false,
                sentry,
                oil0: oil,
                oil,
                spar,
                burn_end: 0,
                marks: 0,
                xp: 0,
                reflex: rng.range(1, 5) as i64,
                cd_sentry: 0,
                cd_spar: 0,
                hb: maxhp,
                tb: 0,
                maxhp,
                regen: rng.range(1, 3) as i64,
                rate,
                respawn_at: NEVER,
            });
            if !patrol {
                ents[i].way = [home, home];
            }
        }
        // 一开始有几个在烧（火种）。
        for i in 0..(o.n / 40).max(1) {
            let k = (i * 37) % o.n;
            ents[k].burn_end = BURN;
            ents[k].oil = false;
        }
        let mut slot: Vec<usize> = (0..o.n).collect();
        if let Some(s) = o.shuffle {
            let mut r = Rng::new(s);
            r.shuffle(&mut slot);
            // slot[k] 原来是“存放位置 k 放第几号”；反过来存“第几号放在哪个位置”。
            let mut stored: Vec<Ent> = slot.iter().map(|&id| ents[id].clone()).collect();
            std::mem::swap(&mut ents, &mut stored);
            let mut inv = vec![0usize; o.n];
            for (k, e) in ents.iter().enumerate() {
                inv[e.id as usize] = k;
            }
            slot = inv;
        }
        let mut bucket = vec![Vec::new(); (side * side) as usize];
        for e in &ents {
            bucket[e.pos as usize].push(e.id);
        }
        let mut w = World {
            o: o.clone(),
            side,
            ents,
            slot,
            bucket,
            stepwise,
            pending: Vec::new(),
            heap: BinaryHeap::new(),
            now: 0,
            ph: P_EXPIRE,
            ledger: Vec::new(),
            log: String::new(),
            hourly: Vec::new(),
            cur: Hourly::default(),
            busy: false,
        };
        // 开局：账本的起始速率；每个实体当作在 0 秒“出现”，排下走进和引燃。
        for id in 0..o.n as u32 {
            let (rate, fac) = (w.e(id).rate, w.e(id).fac);
            if rate > 0 {
                w.ledger.push((0, fac, Rec::Rate(rate)));
            }
        }
        for id in 0..o.n as u32 {
            let p = w.e(id).pos;
            w.entered(id, u32::MAX, p, 0);
            if w.burning(id, 0) {
                w.lit(id, 0);
            }
            let nm = w.e(id).next_move;
            w.sched(nm, P_MOVE, id, 0, 0, w.e(id).mver);
            let be = w.e(id).burn_end;
            w.sched(be, P_EXPIRE, id, 0, 0, 0);
            w.sched_line(id, 0);
        }
        w
    }

    fn e(&self, id: u32) -> &Ent {
        &self.ents[self.slot[id as usize]]
    }
    fn m(&mut self, id: u32) -> &mut Ent {
        let s = self.slot[id as usize];
        &mut self.ents[s]
    }
    /// 同一秒里处理一批实体的顺序：按编号（`--naive` 时按存放位置，用来演示顺序依赖）。
    fn order(&self, ids: &mut Vec<u32>) {
        if self.o.naive {
            ids.sort_by_key(|&i| self.slot[i as usize]);
        } else {
            ids.sort();
        }
        ids.dedup();
    }

    fn xy(&self, c: u32) -> (i32, i32) {
        (c as i32 % self.side, c as i32 / self.side)
    }
    fn dist(&self, a: u32, b: u32) -> i32 {
        if a == u32::MAX || b == u32::MAX {
            return i32::MAX;
        }
        let (ax, ay) = self.xy(a);
        let (bx, by) = self.xy(b);
        (ax - bx).abs() + (ay - by).abs()
    }
    /// `c` 周围 r 格（曼哈顿）里活着的实体，按处理顺序。
    fn around(&self, c: u32, r: i32) -> Vec<u32> {
        let (x, y) = self.xy(c);
        let mut out = Vec::new();
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs() + dy.abs() > r {
                    continue;
                }
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= self.side || ny >= self.side {
                    continue;
                }
                out.extend(&self.bucket[(ny * self.side + nx) as usize]);
            }
        }
        self.order(&mut out);
        out
    }

    fn burning(&self, id: u32, t: i64) -> bool {
        let e = self.e(id);
        e.alive && e.burn_end > 0 && t <= e.burn_end
    }
    fn hp(&self, id: u32, t: i64) -> i64 {
        let e = self.e(id);
        if e.burn_end > 0 {
            e.hb - BURN_DPS * (t.min(e.burn_end) - e.tb).max(0)
        } else {
            (e.hb + e.regen * (t - e.tb)).min(e.maxhp)
        }
    }
    fn settle(&mut self, id: u32, t: i64) {
        let h = self.hp(id, t);
        let e = self.m(id);
        e.hb = h;
        e.tb = t;
    }

    // ------------------------------------------------ 日程（r0 不用堆，自己每秒全扫）

    fn sched(&mut self, t: i64, ph: u8, id: u32, row: u8, other: u32, ver: u32) {
        if self.stepwise || t >= NEVER || t == 0 && ph == P_EXPIRE {
            return;
        }
        assert!(
            (t, ph) > (self.now, self.ph),
            "past: {t}/{ph} at {}/{}",
            self.now,
            self.ph
        );
        self.heap.push(Reverse((t, ph, id, row, other, ver)));
    }
    /// 现在这一秒里还没到 `ph` 就排在这一秒，否则排到下一秒。
    fn soonest(&self, ph: u8) -> i64 {
        if self.ph < ph {
            self.now
        } else {
            self.now + 1
        }
    }
    /// 按现在的血量走向，下一次“过线”最早在哪一秒（这一秒刚受伤的话就是这一秒）。
    fn sched_line(&mut self, id: u32, t: i64) {
        if self.stepwise || !self.e(id).alive {
            return;
        }
        let e = self.e(id).clone();
        let mut when = NEVER;
        let first = self.soonest(P_LINE);
        // 这一秒（或下一秒）已经满足就在那时查。
        let hit = |h: i64, fleeing: bool| {
            h <= 0 || (!fleeing && h * 10 < e.maxhp * 4) || (fleeing && h * 10 >= e.maxhp * 7)
        };
        if hit(self.hp(id, first), e.fleeing) {
            when = first;
        } else if e.burn_end > 0 {
            // 掉血：死亡或逃跑，最早在 (tb, burn_end] 里
            let h0 = e.hb;
            let k_dead = (h0 + BURN_DPS - 1) / BURN_DPS; // h0 - k·dps ≤ 0
            let mut k = k_dead;
            if !e.fleeing {
                // (h0 − k·dps)·10 < max·4
                let lim = h0 * 10 - e.maxhp * 4;
                let kf = if lim < 0 {
                    0
                } else {
                    lim / (BURN_DPS * 10) + 1
                };
                k = k.min(kf);
            }
            let t1 = e.tb + k;
            if t1 <= e.burn_end {
                when = t1.max(first);
            }
        } else if e.fleeing && e.regen > 0 {
            let need = e.maxhp * 7 - e.hb * 10;
            let k = if need <= 0 {
                0
            } else {
                (need + e.regen * 10 - 1) / (e.regen * 10)
            };
            when = (e.tb + k).max(first);
        }
        let _ = t;
        self.sched(when, P_LINE, id, 0, 0, 0);
    }

    fn react_later(&mut self, t: i64, w: u32, row: u8, x: u32) {
        if self.stepwise {
            self.pending.push((t, w, row, x));
        } else {
            self.sched(t, P_REACT, w, row, x, 0);
        }
    }

    // ------------------------------------------------ 规则

    /// `id` 从 `from` 到了 `to`（`from` 为 MAX 是刚出现）：谁进了谁的范围。
    fn entered(&mut self, id: u32, from: u32, to: u32, t: i64) {
        let near = self.around(to, 2);
        for o in near {
            if o == id {
                continue;
            }
            let op = self.e(o).pos;
            let (dn, d0) = (self.dist(op, to), self.dist(op, from));
            let (a, b) = (self.e(id).clone(), self.e(o).clone());
            if dn <= 2 && d0 > 2 && hostile(a.fac, b.fac) {
                if b.sentry {
                    self.react_later(t + b.reflex, o, SENTRY, id);
                }
                if a.sentry {
                    self.react_later(t + a.reflex, id, SENTRY, o);
                }
            }
            if dn <= 1 && d0 > 1 {
                if self.burning(o, t) && a.oil {
                    self.react_later(t + a.reflex, id, IGNITE, o);
                }
                if self.burning(id, t) && b.oil {
                    self.react_later(t + b.reflex, o, IGNITE, id);
                }
                if a.spar && b.spar && !self.stepwise {
                    let s = self.soonest(P_SPAR);
                    self.sched(s.max(a.cd_spar), P_SPAR, id, 0, 0, 0);
                    self.sched(s.max(b.cd_spar), P_SPAR, o, 0, 0, 0);
                }
            }
        }
    }

    /// `id` 刚烧起来：去点 1 格内的油。
    fn lit(&mut self, id: u32, t: i64) {
        let p = self.e(id).pos;
        for o in self.around(p, 1) {
            if o != id && self.e(o).oil {
                let r = self.e(o).reflex;
                self.react_later(t + r, o, IGNITE, id);
            }
        }
    }

    fn relocate(&mut self, id: u32, to: u32, t: i64) {
        let from = self.e(id).pos;
        if from == to {
            return;
        }
        let b = &mut self.bucket[from as usize];
        let k = b.iter().position(|&x| x == id).unwrap();
        b.swap_remove(k);
        self.bucket[to as usize].push(id);
        self.m(id).pos = to;
        self.entered(id, from, to, t);
    }

    fn set_move(&mut self, id: u32, at: i64) {
        let e = self.m(id);
        e.next_move = at;
        e.mver += 1;
        let v = e.mver;
        self.sched(at, P_MOVE, id, 0, 0, v);
    }

    fn step_toward(&self, from: u32, to: u32) -> u32 {
        let (x, y) = self.xy(from);
        let (tx, ty) = self.xy(to);
        let (nx, ny) = if x != tx {
            (x + (tx - x).signum(), y)
        } else {
            (x, y + (ty - y).signum())
        };
        (ny * self.side + nx) as u32
    }

    fn do_move(&mut self, id: u32, t: i64) {
        self.cur.moves += 1;
        self.cur.acts += 1;
        let e = self.e(id).clone();
        if e.fleeing {
            if e.pos == e.home {
                self.m(id).next_move = NEVER;
                return;
            }
            let to = self.step_toward(e.pos, e.home);
            self.relocate(id, to, t);
            self.set_move(id, t + (e.speed / 2).max(1));
            return;
        }
        let mut leg = e.leg;
        if e.pos == e.way[leg] {
            leg = 1 - leg;
            self.m(id).leg = leg;
        }
        let target = e.way[leg];
        if target != e.pos {
            let to = self.step_toward(e.pos, target);
            self.relocate(id, to, t);
        }
        self.set_move(id, t + e.speed);
    }

    fn fire(&mut self, w: u32, row: u8, x: u32, t: i64) {
        let (we, xe) = (self.e(w).clone(), self.e(x).clone());
        if !we.alive || !xe.alive {
            return;
        }
        let d = self.dist(we.pos, xe.pos);
        match row {
            SENTRY => {
                if d <= 2 && we.cd_sentry <= t {
                    self.cur.marks += 1;
                    self.cur.reacts += 1;
                    self.cur.acts += 1;
                    self.m(w).cd_sentry = t + self.o.cd_sentry;
                    let m = {
                        let e = self.m(x);
                        e.marks += 1;
                        e.marks
                    };
                    let _ = writeln!(self.log, "{t} mark {w}->{x} {m}");
                    if m >= 3 {
                        self.sched(t, P_BLAST, x, 0, 0, 0);
                    }
                }
            }
            _ => {
                if we.oil && d <= 1 && self.burning(x, t) {
                    self.cur.ignites += 1;
                    self.cur.reacts += 1;
                    self.cur.acts += 1;
                    self.settle(w, t);
                    let e = self.m(w);
                    e.oil = false;
                    e.burn_end = t + BURN;
                    let _ = writeln!(self.log, "{t} ignite {w} by {x}");
                    self.sched(t + BURN, P_EXPIRE, w, 0, 0, 0);
                    self.sched_line(w, t);
                    self.lit(w, t);
                }
            }
        }
    }

    fn blast(&mut self, x: u32, t: i64) {
        if !self.e(x).alive || self.e(x).marks < 3 {
            return;
        }
        self.cur.blasts += 1;
        self.cur.reacts += 1;
        self.cur.acts += 1;
        self.m(x).marks -= 3;
        // 消耗后还够 3 层：条件仍成立，下一秒再炸（r0 每秒都查；r1 要自己重新排上）。
        if self.e(x).marks >= 3 {
            self.sched(t + 1, P_BLAST, x, 0, 0, 0);
        }
        let c = self.e(x).pos;
        let victims = self.around(c, 1);
        let _ = writeln!(self.log, "{t} blast {x} at {c} hits {}", victims.len());
        let (cx, cy) = self.xy(c);
        for v in victims {
            self.hurt(v, BLAST, t);
            let p = self.e(v).pos;
            if p == c {
                continue;
            }
            let (px, py) = self.xy(p);
            let (nx, ny) = (
                (px + (px - cx).signum()).clamp(0, self.side - 1),
                (py + (py - cy).signum()).clamp(0, self.side - 1),
            );
            let to = (ny * self.side + nx) as u32;
            self.relocate(v, to, t);
            if self.e(v).next_move < NEVER {
                let s = self.e(v).speed;
                self.set_move(v, t + s);
            }
        }
    }

    fn hurt(&mut self, id: u32, dmg: i64, t: i64) {
        self.settle(id, t);
        self.m(id).hb -= dmg;
        self.sched_line(id, t);
    }

    fn spar(&mut self, a: u32, t: i64) {
        let e = self.e(a).clone();
        if !e.alive || !e.spar || e.cd_spar > t {
            return;
        }
        let partners: Vec<u32> = self
            .around(e.pos, 1)
            .into_iter()
            .filter(|&b| b != a && self.e(b).spar)
            .collect();
        if partners.is_empty() {
            return;
        }
        self.cur.spars += 1;
        self.cur.reacts += 1;
        self.cur.acts += 1;
        let _ = writeln!(self.log, "{t} spar {a} with {}", partners.len());
        for b in partners {
            if hostile(e.fac, self.e(b).fac) {
                self.hurt(b, SPAR_DMG, t);
            } else {
                self.m(b).xp += 1;
            }
        }
        let cd = t + self.o.cd_spar;
        self.m(a).cd_spar = cd;
        self.sched(cd, P_SPAR, a, 0, 0, 0);
    }

    fn line(&mut self, id: u32, t: i64) {
        let e = self.e(id).clone();
        if !e.alive {
            return;
        }
        let h = self.hp(id, t);
        if h <= 0 {
            self.cur.deaths += 1;
            self.cur.lines += 1;
            self.cur.acts += 1;
            let _ = writeln!(self.log, "{t} die {id}");
            if e.rate > 0 && !e.fleeing {
                self.ledger.push((t, e.fac, Rec::Rate(-e.rate)));
            }
            let foe = if e.fac == 0 { 1 } else { 0 };
            self.ledger.push((t, foe, Rec::Once(BOUNTY)));
            let b = &mut self.bucket[e.pos as usize];
            let k = b.iter().position(|&x| x == id).unwrap();
            b.swap_remove(k);
            let rs = if self.o.respawn > 0 {
                t + self.o.respawn
            } else {
                NEVER
            };
            let m = self.m(id);
            m.alive = false;
            m.marks = 0;
            m.burn_end = 0;
            m.next_move = NEVER;
            m.mver += 1;
            m.respawn_at = rs;
            self.sched(rs, P_EXPIRE, id, 1, 0, 0);
        } else if !e.fleeing && h * 10 < e.maxhp * 4 {
            self.cur.lines += 1;
            self.cur.acts += 1;
            let _ = writeln!(self.log, "{t} flee {id}");
            if e.rate > 0 {
                self.ledger.push((t, e.fac, Rec::Rate(-e.rate)));
            }
            self.m(id).fleeing = true;
            if e.pos != e.home {
                self.set_move(id, t + (e.speed / 2).max(1));
            } else {
                self.set_move(id, NEVER);
            }
            self.sched_line(id, t);
        } else if e.fleeing && h * 10 >= e.maxhp * 7 {
            self.cur.lines += 1;
            self.cur.acts += 1;
            let _ = writeln!(self.log, "{t} recover {id}");
            if e.rate > 0 {
                self.ledger.push((t, e.fac, Rec::Rate(e.rate)));
            }
            self.m(id).fleeing = false;
            if e.way[0] != e.way[1] {
                self.set_move(id, t + e.speed);
            } else {
                self.set_move(id, NEVER);
            }
            self.sched_line(id, t);
        }
    }

    fn expire(&mut self, id: u32, t: i64) {
        let e = self.e(id).clone();
        if e.alive && e.burn_end == t {
            self.settle(id, t);
            self.m(id).burn_end = 0;
            self.cur.acts += 1;
            let _ = writeln!(self.log, "{t} burnt {id}");
            self.sched_line(id, t);
        } else if !e.alive && e.respawn_at == t {
            self.cur.acts += 1;
            let _ = writeln!(self.log, "{t} respawn {id}");
            let m = self.m(id);
            m.alive = true;
            m.hb = m.maxhp;
            m.tb = t;
            m.fleeing = false;
            m.oil = m.oil0;
            m.cd_sentry = 0;
            m.cd_spar = 0;
            m.respawn_at = NEVER;
            m.pos = m.home;
            m.leg = 1;
            let (home, rate, fac, patrol, speed) =
                (m.home, m.rate, m.fac, m.way[0] != m.way[1], m.speed);
            self.bucket[home as usize].push(id);
            if rate > 0 {
                self.ledger.push((t, fac, Rec::Rate(rate)));
            }
            self.entered(id, u32::MAX, home, t);
            if patrol {
                self.set_move(id, t + speed);
            }
        }
    }

    // ------------------------------------------------ 账本

    fn ledger_at(&self, t: i64) -> [i64; 3] {
        let mut b = [0i64; 3];
        for &(t0, f, r) in &self.ledger {
            if t0 > t {
                continue;
            }
            match r {
                Rec::Rate(d) => b[f as usize] += d * (t - t0),
                Rec::Once(a) => b[f as usize] += a,
            }
        }
        b
    }

    fn fingerprint(&self, t: i64) -> u64 {
        let mut s = String::new();
        for id in 0..self.o.n as u32 {
            let e = self.e(id);
            let _ = write!(
                s,
                "{id}:{}:{}:{}:{}:{}:{}:{}:{};",
                e.alive,
                e.pos,
                if e.alive { self.hp(id, t) } else { 0 },
                e.marks,
                e.xp,
                e.fleeing,
                e.oil,
                e.burn_end
            );
        }
        let b = self.ledger_at(t);
        let _ = write!(s, "{:?}", b);
        fnv(s.as_bytes())
    }

    fn close_hour(&mut self) {
        let h = std::mem::take(&mut self.cur);
        self.hourly.push(h);
    }
}

fn fnv(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

struct Out {
    log: String,
    fps: Vec<u64>,
    ms: f64,
    instants: u64,
    max_us: f64,
    hourly: Vec<Hourly>,
    ledger_ok: bool,
    ledger_recs: usize,
}

fn run_r0(o: &Opts) -> Out {
    let mut w = World::new(o, true);
    let end = o.hours * HOUR;
    let mut fps = Vec::new();
    let mut acc = w.ledger_at(0);
    let mut rate = [0i64; 3];
    for &(_, f, r) in &w.ledger {
        if let Rec::Rate(d) = r {
            rate[f as usize] += d;
        }
    }
    let mut seen = w.ledger.len();
    let mut ledger_ok = true;
    let mut fp_s = 0.0;
    let mut max_us: f64 = 0.0;
    let t_all = Instant::now();
    let mut ids: Vec<u32> = (0..o.n as u32).collect();
    w.order(&mut ids);
    for t in 1..=end {
        let t0 = Instant::now();
        w.now = t;
        w.busy = false;
        let before = w.cur.acts;
        let before_nm = w.cur.acts - w.cur.moves;
        // 0. 结算
        for &id in &ids {
            let e = w.m(id);
            if !e.alive {
                continue;
            }
            if e.burn_end > 0 && t <= e.burn_end {
                e.hb -= BURN_DPS;
            } else if e.burn_end == 0 {
                e.hb = (e.hb + e.regen).min(e.maxhp);
            }
            e.tb = t;
        }
        for f in 0..3 {
            acc[f] += rate[f];
        }
        // 1. 移动
        w.ph = P_MOVE;
        for &id in &ids {
            if w.e(id).alive && w.e(id).next_move == t {
                w.do_move(id, t);
            }
        }
        // 2. 延迟反应
        w.ph = P_REACT;
        let mut due: Vec<(u32, u8, u32, usize)> = Vec::new();
        for (k, &(tt, a, r, x)) in w.pending.iter().enumerate() {
            if tt == t {
                due.push((a, r, x, k));
            }
        }
        if o.naive {
            due.sort_by_key(|&(a, r, x, _)| (w.slot[a as usize], r, w.slot[x as usize]));
        } else {
            due.sort();
        }
        w.pending.retain(|p| p.0 != t);
        for (a, r, x, _) in due {
            w.fire(a, r, x, t);
        }
        // 3. 引爆、切磋
        w.ph = P_BLAST;
        for &id in &ids {
            w.blast(id, t);
        }
        w.ph = P_SPAR;
        for &id in &ids {
            w.spar(id, t);
        }
        // 4. 过线
        w.ph = P_LINE;
        for &id in &ids {
            w.line(id, t);
        }
        // 5. 到期
        w.ph = P_EXPIRE;
        for &id in &ids {
            w.expire(id, t);
        }
        // 账本：新记录进逐秒累加
        for &(t1, f, r) in &w.ledger[seen..] {
            debug_assert_eq!(t1, t);
            match r {
                Rec::Rate(d) => rate[f as usize] += d,
                Rec::Once(a) => acc[f as usize] += a,
            }
        }
        seen = w.ledger.len();
        if w.cur.acts > before {
            w.cur.nonempty += 1;
        }
        if w.cur.acts - w.cur.moves > before_nm {
            w.cur.busy += 1;
        }
        max_us = max_us.max(t0.elapsed().as_secs_f64() * 1e6);
        if t % HOUR == 0 {
            let f0 = Instant::now();
            fps.push(w.fingerprint(t));
            if w.ledger_at(t) != acc {
                ledger_ok = false;
            }
            w.close_hour();
            fp_s += f0.elapsed().as_secs_f64();
        }
    }
    Out {
        ms: (t_all.elapsed().as_secs_f64() - fp_s) * 1e3,
        instants: end as u64,
        max_us,
        log: w.log,
        fps,
        hourly: w.hourly,
        ledger_ok,
        ledger_recs: w.ledger.len(),
    }
}

fn run_r1(o: &Opts) -> Out {
    let mut w = World::new(o, false);
    let end = o.hours * HOUR;
    let mut fps = Vec::new();
    let mut fp_s = 0.0;
    let mut instants = 0u64;
    let mut max_us: f64 = 0.0;
    let t_all = Instant::now();
    let mut hour_mark = HOUR;
    loop {
        let t = w.heap.peek().map_or(NEVER, |r| r.0 .0).min(hour_mark);
        if t > end {
            break;
        }
        let t0 = Instant::now();
        w.now = t;
        let before = w.cur.acts;
        let before_nm = w.cur.acts - w.cur.moves;
        let mut any = false;
        for ph in [P_MOVE, P_REACT, P_BLAST, P_SPAR, P_LINE, P_EXPIRE] {
            w.ph = ph;
            let mut batch: Vec<(u32, u8, u32, u32)> = Vec::new();
            while let Some(Reverse((tt, p, id, row, other, ver))) = w.heap.peek().copied() {
                if tt != t || p != ph {
                    break;
                }
                w.heap.pop();
                batch.push((id, row, other, ver));
            }
            if batch.is_empty() {
                continue;
            }
            any = true;
            match ph {
                P_MOVE => {
                    let mut ids: Vec<u32> = batch
                        .iter()
                        .filter(|b| {
                            let e = w.e(b.0);
                            e.alive && e.mver == b.3 && e.next_move == t
                        })
                        .map(|b| b.0)
                        .collect();
                    w.order(&mut ids);
                    for id in ids {
                        w.do_move(id, t);
                    }
                }
                P_REACT => {
                    if o.naive {
                        batch.sort_by_key(|&(a, r, x, _)| {
                            (w.slot[a as usize], r, w.slot[x as usize])
                        });
                    } else {
                        batch.sort();
                    }
                    for (a, r, x, _) in batch {
                        w.fire(a, r, x, t);
                    }
                }
                P_BLAST | P_SPAR | P_LINE | P_EXPIRE => {
                    // 引爆可能在这一批之后又排进同一步（同一秒的标记），所以循环到这一步空为止。
                    let mut ids: Vec<u32> = batch.iter().map(|b| b.0).collect();
                    loop {
                        w.order(&mut ids);
                        let mut done = std::mem::take(&mut ids);
                        for id in done.drain(..) {
                            match ph {
                                P_BLAST => w.blast(id, t),
                                P_SPAR => w.spar(id, t),
                                P_LINE => w.line(id, t),
                                _ => w.expire(id, t),
                            }
                        }
                        while let Some(Reverse((tt, p, id, ..))) = w.heap.peek().copied() {
                            if tt != t || p != ph {
                                break;
                            }
                            w.heap.pop();
                            ids.push(id);
                        }
                        if ids.is_empty() {
                            break;
                        }
                    }
                }
                _ => unreachable!(),
            }
        }
        if any {
            instants += 1;
        }
        if w.cur.acts > before {
            w.cur.nonempty += 1;
        }
        if w.cur.acts - w.cur.moves > before_nm {
            w.cur.busy += 1;
        }
        max_us = max_us.max(t0.elapsed().as_secs_f64() * 1e6);
        if t == hour_mark {
            let f0 = Instant::now();
            fps.push(w.fingerprint(t));
            w.close_hour();
            hour_mark += HOUR;
            fp_s += f0.elapsed().as_secs_f64();
        }
    }
    Out {
        ms: (t_all.elapsed().as_secs_f64() - fp_s) * 1e3,
        instants,
        max_us,
        log: w.log,
        fps,
        hourly: w.hourly,
        ledger_ok: true,
        ledger_recs: w.ledger.len(),
    }
}

fn report(v: &str, o: &Opts, r: &Out) -> String {
    let h = &r.hourly;
    let sum = |f: &dyn Fn(&Hourly) -> u64| h.iter().map(f).sum::<u64>();
    let last = h.last().cloned().unwrap_or_default();
    let first = h.first().cloned().unwrap_or_default();
    format!(
        concat!(
            "{{\"variant\":\"{}\",\"n\":{},\"hours\":{},\"seed\":{},\"cd_sentry\":{},\"cd_spar\":{},\"spar\":{},",
            "\"respawn\":{},\"still\":{},\"shuffle\":{},\"naive\":{},\"sep\":{},\"ms\":{:.2},\"instants\":{},\"max_us\":{:.1},",
            "\"busy\":{},\"busy_first_h\":{},\"busy_last_h\":{},\"nonempty\":{},\"nonempty_first_h\":{},\"nonempty_last_h\":{},\"reacts\":{},\"reacts_last_h\":{},",
            "\"moves\":{},\"marks\":{},\"blasts\":{},\"ignites\":{},\"spars\":{},\"spars_last_h\":{},\"lines\":{},\"deaths\":{},",
            "\"ledger_ok\":{},\"ledger_recs\":{},\"log_lines\":{},\"log_hash\":\"{:016x}\",\"fp_hash\":\"{:016x}\"}}"
        ),
        v, o.n, o.hours, o.seed, o.cd_sentry, o.cd_spar, o.spar, o.respawn, o.still,
        o.shuffle.map_or(-1, |s| s as i64), o.naive, o.sep, r.ms, r.instants, r.max_us,
        sum(&|x| x.busy), first.busy, last.busy, sum(&|x| x.nonempty), first.nonempty, last.nonempty, sum(&|x| x.reacts), last.reacts,
        sum(&|x| x.moves), sum(&|x| x.marks), sum(&|x| x.blasts), sum(&|x| x.ignites), sum(&|x| x.spars), last.spars,
        sum(&|x| x.lines), sum(&|x| x.deaths),
        r.ledger_ok, r.ledger_recs, r.log.lines().count(), fnv(r.log.as_bytes()),
        fnv(&r.fps.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>())
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "check".into());
    let mut o = Opts {
        n: 12,
        hours: 8,
        seed: 1,
        cd_sentry: 10,
        cd_spar: 30,
        spar: true,
        respawn: 600,
        still: false,
        shuffle: None,
        naive: false,
        sep: false,
    };
    let mut variant = "r1".to_string();
    let mut hourly_out: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        let flag = |b: &mut bool| {
            *b = true;
            1
        };
        let step = match args[i].as_str() {
            "--n" => {
                o.n = v.parse().unwrap();
                2
            }
            "--hours" => {
                o.hours = v.parse().unwrap();
                2
            }
            "--seed" => {
                o.seed = v.parse().unwrap();
                2
            }
            "--cd-sentry" => {
                o.cd_sentry = v.parse().unwrap();
                2
            }
            "--cd-spar" => {
                o.cd_spar = v.parse().unwrap();
                2
            }
            "--respawn" => {
                o.respawn = v.parse().unwrap();
                2
            }
            "--shuffle" => {
                o.shuffle = Some(v.parse().unwrap());
                2
            }
            "--variant" => {
                variant = v;
                2
            }
            "--hourly" => {
                hourly_out = Some(v);
                2
            }
            "--no-spar" => {
                o.spar = false;
                1
            }
            "--no-respawn" => {
                o.respawn = 0;
                1
            }
            "--still" => flag(&mut o.still),
            "--naive" => flag(&mut o.naive),
            "--sep" => flag(&mut o.sep),
            x => panic!("unknown flag {x}"),
        };
        i += step;
    }
    match cmd.as_str() {
        "check" => {
            let a = run_r0(&o);
            let b = run_r1(&o);
            let mut os = o.clone();
            os.shuffle = Some(o.shuffle.unwrap_or(0) + 99);
            let c = run_r1(&os);
            let same = a.log == b.log && a.fps == b.fps;
            let order_free = b.log == c.log && b.fps == c.fps;
            if a.log != b.log {
                for (k, (x, y)) in a.log.lines().zip(b.log.lines()).enumerate() {
                    if x != y {
                        eprintln!("first diff line {k}:\n r0: {x}\n r1: {y}");
                        break;
                    }
                }
                eprintln!(
                    "lines {} vs {}",
                    a.log.lines().count(),
                    b.log.lines().count()
                );
            }
            if a.fps != b.fps {
                eprintln!(
                    "fingerprint differs at hour {:?}",
                    a.fps.iter().zip(&b.fps).position(|(x, y)| x != y)
                );
            }
            println!("{}", report("r0", &o, &a));
            println!("{}", report("r1", &o, &b));
            println!("{}", report("r1-shuffled", &os, &c));
            println!(
                "{{\"same\":{same},\"order_free\":{order_free},\"ledger_ok\":{},\"speedup\":{:.1}}}",
                a.ledger_ok,
                a.ms / b.ms.max(1e-6)
            );
            if !(same && order_free && a.ledger_ok) {
                std::process::exit(1);
            }
        }
        "run" => {
            let r = if variant == "r0" {
                run_r0(&o)
            } else {
                run_r1(&o)
            };
            println!("{}", report(&variant, &o, &r));
            if let Ok(p) = std::env::var("REACT_LOG") {
                std::fs::write(p, &r.log).unwrap();
            }
            if let Some(p) = hourly_out {
                let mut s = String::from(
                    "hour,busy,nonempty,reacts,moves,marks,blasts,ignites,spars,lines,deaths\n",
                );
                for (k, h) in r.hourly.iter().enumerate() {
                    let _ = writeln!(
                        s,
                        "{},{},{},{},{},{},{},{},{},{},{}",
                        k + 1,
                        h.busy,
                        h.nonempty,
                        h.reacts,
                        h.moves,
                        h.marks,
                        h.blasts,
                        h.ignites,
                        h.spars,
                        h.lines,
                        h.deaths
                    );
                }
                std::fs::write(p, s).unwrap();
            }
        }
        _ => panic!("check | run"),
    }
}
