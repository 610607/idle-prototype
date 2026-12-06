//! 实验（远征大地图预研）：分段稳态能不能把“敌方和第三方在大地图上行动”的离线追赶算得和逐步一样。
//!
//! 小世界只用可复用层（`rules::space` 找路、`battle` 战斗层打代表战、`kernel::rng`），代表战的
//! 单位用内容里的敌人定义拼（`mech::unit::enemy_spec`，和 `examples/battle.rs` 一样）。不碰界城的
//! 局面和时钟。
//!
//! 一张远征地图：方格地形（平地、林地、山地走一格的时间不同，水走不进去），几座据点（每座有主人、
//! 产出、城墙、守军）。四个派系：玩家 P、敌方 E、山贼 B、商队 M（M 和 P/E 不敌对，和 B 敌对）。
//! 军队是实体：待在据点里（守城）、在路上（一趟一趟走）、围城（停在据点格上）、死了。
//!
//! 规则（两个实现都照这个来）。时间以“刻”计（10 秒），每刻的先后：
//! 0. 结算：每个派系的金库按产出加一刻，玩家的“掠夺量”也加；围城的进度按围城军的兵力加一刻。
//! 1. 走路：到点的军队走进路上的下一格（按编号）。
//! 2. 相遇：先把这一刻所有“同一格里有敌对军队”的格子和“两支敌对军队对穿同一条边”的对子记下来，
//!    再按格子编号、对子编号解决：同一格里反复挑编号最小的敌对两支打一场代表战（战斗层），输的死，
//!    赢的掉兵、原地停一会儿（`DELAY`）再接着走（重排路线）。
//! 3. 到达：到了目的地的军队（按编号）进友方/中立据点；到了敌方据点，守军为零就占下，否则围城。
//! 4. 破城：围城进度够城墙的（按编号）打一场攻城战，赢了占城，输了死。
//! 5. 掠夺：玩家掠夺量每过一个台阶，敌方在首府加一支增援（敌人强度跟掠夺量走，不跟时间走）。
//! 6. 决策：到了自己节拍（每小时一次，派系错开）或这一刻被事件叫醒的派系做决定（按派系编号）：
//!    花钱招兵、被围的出城突围、派援军、出击/劫掠/跑商；出发排进队列，每刻最多执行 `budget` 个。
//! 7. 预警（自动暂停的位置）：敌对军队预计到达玩家据点前 `LEAD`、玩家据点预计破城前 `LEAD`，各记一次。
//!
//! 实现：
//! - `r0` 参照：一刻一刻走，每刻把所有军队看一遍，相遇全量扫。
//! - `r1` 分段稳态：只在断点醒来。出发时把一趟按格子写进预约表（哪一刻到哪一刻在哪格），写的时候和
//!   别的敌对军队的预约比对，算出最早相遇（同格或对穿）排进日程堆；到达、破城（围城进度是直线）、
//!   掠夺台阶（产出是直线）都直接算出时刻；两次断点之间的经济一口气结算。改了计划的作废旧事件
//!   （版本号，惰性）。
//!
//! 两个实现的事件记录、每小时的全体状态指纹要逐字节相同。
//!
//! 用法（在 `engine/`）：
//! `cargo run --profile fast --example siege_lab -- check [--armies 40 --side 48 --sites 16 --hours 72]`
//! `cargo run --profile fast --example siege_lab -- run --variant r1 [同上] [--sync] [--replan-all]
//!   [--converge] [--budget N] [--path-cache] [--simple-battle] [--seed N]`
//! `run` 打一行 JSON。`--sync` 所有派系同一刻做决定；`--replan-all` 每天第一个节拍所有在路上的军队
//! 重排路线（“零点全体排路”的最坏情况）；`--converge` 玩家和敌方全军只打对方首府。
use idle_engine::kernel::rng::Rng;
use idle_engine::mech::battle::report::{BattleInput, BattleKind, Outcome, Setting};
use idle_engine::mech::battle::simulate;
use idle_engine::mech::unit::enemy_spec;
use idle_engine::rules::space::{self, Graph};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fmt::Write as _;
use std::time::Instant;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const TPH: i64 = 360; // 每小时几刻（一刻 10 秒）
const TPD: i64 = 24 * TPH;
const NEVER: i64 = i64::MAX / 4;
const DELAY: i64 = 30; // 打完原地停 5 分钟
const LEAD: i64 = TPH; // 预警提前 1 小时
const LOOT_STEP: i64 = 20_000;
const ARMY_COST: i64 = 60_000;
const SPAWN_STR: i64 = 40;
const CHAIN_WINDOW: i64 = 60; // 10 分钟内接连触发算一条链

const P: u8 = 0;
const E: u8 = 1;
const B: u8 = 2;
const M: u8 = 3;
const NF: usize = 4;
const FNAME: [&str; 4] = ["P", "E", "B", "M"];

fn hostile(a: u8, b: u8) -> bool {
    a != b && !((a == M && b <= E) || (b == M && a <= E))
}

// ---------------------------------------------------------------- 地图

struct Map {
    side: i32,
    cost: Vec<u8>, // 0 = 水
}

impl Graph for Map {
    type Cost = i64;
    fn size(&self) -> usize {
        self.cost.len()
    }
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        let s = self.side as usize;
        let (x, y) = (u % s, u / s);
        [
            (y > 0).then(|| u - s),
            (x > 0).then(|| u - 1),
            (x + 1 < s).then(|| u + 1),
            (y + 1 < s).then(|| u + s),
        ]
        .into_iter()
        .flatten()
    }
    fn enter(&self, v: usize) -> Option<i64> {
        match self.cost[v] {
            0 => None,
            c => Some(c as i64),
        }
    }
}

impl Map {
    fn dist(&self, a: u32, b: u32) -> i64 {
        let s = self.side as u32;
        ((a % s) as i64 - (b % s) as i64).abs() + ((a / s) as i64 - (b / s) as i64).abs()
    }
}

// ---------------------------------------------------------------- 局面

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum St {
    Inside(u16),
    Moving,
    Sieging(u16),
    Dead,
}

#[derive(Clone)]
struct Plan {
    tiles: Vec<u32>,
    /// 走进每一格的时刻（第 0 格是开始占着它的时刻）。
    enter: Vec<i64>,
    /// 到达处理的时刻（≥ 最后一格的进入时刻），这一刻还在最后一格上。
    arrive: i64,
    goal: u16,
}

#[derive(Clone)]
struct Army {
    fac: u8,
    str: i64,
    st: St,
    plan: Option<Plan>,
    ver: u32,
    alerted: bool,
    salerted: bool,
    // 围城进度：p(t) = pb + str·(t − tb)
    pb: i64,
    tb: i64,
    sver: u32,
    trips: u32,
    idx: usize, // r0 逐步走到第几格
    pending: bool,
}

#[derive(Clone)]
struct Site {
    tile: u32,
    owner: u8,
    rate: i64,
    walls: i64,
    garrison: i64,
    sieges: u16,
}

#[derive(Clone, Default)]
struct Fac {
    gold: i64,
    loot: i64,
    gt: i64,
    inc: i64,
    wake: bool,
}

#[derive(Clone, Copy)]
enum Job {
    Depart(usize, u16),
    Replan(usize),
}

enum Note {
    Replanned(usize),
    Siege(usize),
    Income(u8),
    Captured(u16),
}

#[derive(Clone)]
struct Opts {
    armies: usize,
    side: i32,
    sites: usize,
    hours: i64,
    seed: u64,
    sync: bool,
    replan_all: bool,
    converge: bool,
    budget: usize,
    path_cache: bool,
    route_table: bool,
    simple_battle: bool,
}

#[derive(Default, Clone)]
struct Stats {
    instants: u64,
    plans: u64,
    path_us: f64,
    battles: u64,
    battle_us: f64,
    pair_scans: u64,
    meets_sched: u64,
    stale: u64,
    sieges: u64,
    breaches: u64,
    captures: u64,
    alerts: u64,
    loot_waves: u64,
    spawns: u64,
}

struct World {
    map: Map,
    sites: Vec<Site>,
    armies: Vec<Army>,
    facs: Vec<Fac>,
    off: [i64; NF],
    next_th: i64,
    loot_k: i64,
    queue: Vec<Job>,
    stepwise: bool,
    notes: Vec<Note>,
    log: String,
    o: Opts,
    st: Stats,
    paths: HashMap<(u32, u32), Option<Vec<u32>>>,
    /// 每座据点一张“往这里走的下一格”（地图不变，进图时算一次）。
    table: Vec<Vec<u32>>,
    table_ms: f64,
    /// 这一刻做了几次排路、几场仗（给尖峰拆解用）。
    tick_plans: u64,
    tick_battles: u64,
}

impl World {
    fn new(o: &Opts, stepwise: bool) -> World {
        let mut rng = Rng::new(o.seed);
        let side = o.side;
        let n = (side * side) as usize;
        let mut cost = vec![0u8; n];
        for c in cost.iter_mut() {
            let r = rng.below(100);
            *c = if r < 8 {
                0
            } else if r < 60 {
                6
            } else if r < 85 {
                12
            } else {
                18
            };
        }
        let map = Map { side, cost };
        // 据点：彼此至少隔几格。
        let mut sites: Vec<Site> = Vec::new();
        let gap = ((side * side) as f64 / o.sites as f64).sqrt() as i64 / 2;
        let mut tries = 0;
        while sites.len() < o.sites {
            tries += 1;
            let t = rng.below(n as u32);
            if map.cost[t as usize] == 0 {
                continue;
            }
            if tries < 100_000 && sites.iter().any(|s| map.dist(s.tile, t) < gap) {
                continue;
            }
            sites.push(Site {
                tile: t,
                owner: 0,
                rate: rng.range(1, 4) as i64,
                walls: rng.range(40_000, 120_000) as i64,
                garrison: rng.range(20, 80) as i64,
                sieges: 0,
            });
        }
        // 主人：P 一成、E 四成、B 两成、M 其余（至少各一）。
        let k = o.sites;
        let np = (k / 8).max(1);
        let ne = (k * 4 / 10).max(1);
        let nb = (k * 2 / 10).max(1);
        for (i, s) in sites.iter_mut().enumerate() {
            s.owner = if i < np {
                P
            } else if i < np + ne {
                E
            } else if i < np + ne + nb {
                B
            } else {
                M
            };
        }
        // 首府城墙厚一些。
        sites[np].walls *= 2;
        sites[np].garrison += 60;
        let by_fac: Vec<Vec<u16>> = (0..NF as u8)
            .map(|f| {
                (0..sites.len() as u16)
                    .filter(|&s| sites[s as usize].owner == f)
                    .collect()
            })
            .collect();
        let mut armies = Vec::new();
        let shares = [25, 35, 20, 20];
        for f in 0..NF {
            let cnt = (o.armies * shares[f] / 100).max(1);
            for i in 0..cnt {
                let list = &by_fac[f];
                let s = list[i % list.len()];
                armies.push(Army {
                    fac: f as u8,
                    str: rng.range(20, 90) as i64,
                    st: St::Inside(s),
                    plan: None,
                    ver: 0,
                    alerted: false,
                    salerted: false,
                    pb: 0,
                    tb: 0,
                    sver: 0,
                    trips: 0,
                    idx: 0,
                    pending: false,
                });
            }
        }
        let off = if o.sync { [0; NF] } else { [0, 90, 180, 270] };
        let mut w = World {
            map,
            sites,
            armies,
            facs: vec![Fac::default(); NF],
            off,
            next_th: LOOT_STEP,
            loot_k: 0,
            queue: Vec::new(),
            stepwise,
            notes: Vec::new(),
            log: String::new(),
            o: o.clone(),
            st: Stats::default(),
            paths: HashMap::new(),
            table: Vec::new(),
            table_ms: 0.0,
            tick_plans: 0,
            tick_battles: 0,
        };
        for f in 0..NF as u8 {
            w.set_income(f, 0);
        }
        w.notes.clear();
        if o.route_table {
            let t0 = Instant::now();
            w.table = w.sites.iter().map(|s| toward(&w.map, s.tile)).collect();
            w.table_ms = t0.elapsed().as_secs_f64() * 1e3;
        }
        w
    }

    fn end(&self) -> i64 {
        self.o.hours * TPH
    }

    // ---------------------------------------------- 读

    fn pos(&self, a: usize, t: i64) -> u32 {
        let x = &self.armies[a];
        match x.st {
            St::Inside(s) | St::Sieging(s) => self.sites[s as usize].tile,
            St::Moving => {
                let p = x.plan.as_ref().unwrap();
                if self.stepwise {
                    p.tiles[x.idx]
                } else {
                    let k = p.enter.partition_point(|&e| e <= t);
                    p.tiles[k.saturating_sub(1)]
                }
            }
            St::Dead => u32::MAX,
        }
    }

    fn gold_at(&self, f: u8, t: i64) -> i64 {
        let x = &self.facs[f as usize];
        x.gold + x.inc * (t - x.gt)
    }
    fn loot_at(&self, t: i64) -> i64 {
        let x = &self.facs[P as usize];
        x.loot + x.inc * (t - x.gt)
    }
    fn settle(&mut self, f: u8, t: i64) {
        let g = self.gold_at(f, t);
        let l = self.loot_at(t);
        let x = &mut self.facs[f as usize];
        if f == P {
            x.loot = l;
        }
        x.gold = g;
        x.gt = t;
    }
    fn progress(&self, a: usize, t: i64) -> i64 {
        let x = &self.armies[a];
        x.pb + x.str * (t - x.tb)
    }
    /// 按现在的兵力，第几刻破城（这一刻已经够了就是 `t`）。
    fn breach_eta(&self, a: usize, t: i64) -> i64 {
        let St::Sieging(s) = self.armies[a].st else {
            return NEVER;
        };
        let need = self.sites[s as usize].walls - self.progress(a, t);
        if need <= 0 {
            t
        } else {
            let r = self.armies[a].str;
            t + (need + r - 1) / r
        }
    }
    fn defense(&self, s: u16) -> i64 {
        let site = &self.sites[s as usize];
        site.garrison
            + self
                .armies
                .iter()
                .filter(|x| x.st == St::Inside(s) && x.fac == site.owner)
                .map(|x| x.str)
                .sum::<i64>()
    }
    fn beat(&self, f: usize, t: i64) -> bool {
        t > 0 && (t - self.off[f]).rem_euclid(TPH) == 0
    }
    fn capital(&self, f: u8) -> Option<u16> {
        (0..self.sites.len() as u16).find(|&s| self.sites[s as usize].owner == f)
    }

    // ---------------------------------------------- 写

    fn set_income(&mut self, f: u8, t: i64) {
        self.settle(f, t);
        let inc = self
            .sites
            .iter()
            .filter(|s| s.owner == f)
            .map(|s| if s.sieges > 0 { s.rate / 2 } else { s.rate })
            .sum();
        self.facs[f as usize].inc = inc;
        self.notes.push(Note::Income(f));
    }

    fn settle_siege(&mut self, a: usize, t: i64) {
        let p = self.progress(a, t);
        let x = &mut self.armies[a];
        x.pb = p;
        x.tb = t;
        x.sver += 1;
        self.notes.push(Note::Siege(a));
    }

    fn path(&mut self, from: u32, to: u32) -> Option<Vec<u32>> {
        let t0 = Instant::now();
        let r = if self.o.route_table {
            let s = self.sites.iter().position(|s| s.tile == to).unwrap();
            let next = &self.table[s];
            if from != to && next[from as usize] == u32::MAX {
                None
            } else {
                let mut out = vec![from];
                let mut at = from;
                while at != to {
                    at = next[at as usize];
                    out.push(at);
                }
                Some(out)
            }
        } else if self.o.path_cache {
            if let Some(p) = self.paths.get(&(from, to)) {
                p.clone()
            } else {
                let p = space::shortest(&self.map, &[from as usize], to as usize)
                    .map(|v| v.into_iter().map(|x| x as u32).collect::<Vec<_>>());
                self.paths.insert((from, to), p.clone());
                p
            }
        } else {
            space::shortest(&self.map, &[from as usize], to as usize)
                .map(|v| v.into_iter().map(|x| x as u32).collect())
        };
        self.st.path_us += t0.elapsed().as_secs_f64() * 1e6;
        r
    }

    /// 排一趟路：从 `from` 出发，`t0` 起占着起点，原地先停 `hold` 刻。
    fn plan(&mut self, a: usize, goal: u16, from: u32, t0: i64, hold: i64, t: i64) -> bool {
        self.st.plans += 1;
        self.tick_plans += 1;
        let gt = self.sites[goal as usize].tile;
        let Some(tiles) = self.path(from, gt) else {
            let _ = writeln!(self.log, "{t} stuck a{a}");
            return false;
        };
        let mut enter = Vec::with_capacity(tiles.len());
        enter.push(t0);
        let mut tt = t0 + hold;
        for &c in &tiles[1..] {
            tt += self.map.cost[c as usize] as i64;
            enter.push(tt);
        }
        let arrive = (*enter.last().unwrap()).max(t0 + hold).max(t + 1);
        let x = &mut self.armies[a];
        x.plan = Some(Plan {
            tiles,
            enter,
            arrive,
            goal,
        });
        x.st = St::Moving;
        x.idx = 0;
        x.ver += 1;
        x.alerted = false;
        self.notes.push(Note::Replanned(a));
        true
    }

    fn kill(&mut self, a: usize, t: i64) {
        if let St::Sieging(s) = self.armies[a].st {
            self.end_siege(a, s, t);
        }
        let x = &mut self.armies[a];
        x.st = St::Dead;
        x.ver += 1;
        x.pending = false;
        let f = x.fac;
        self.facs[f as usize].wake = true;
        let _ = writeln!(self.log, "{t} dead a{a}");
    }

    fn end_siege(&mut self, _a: usize, s: u16, t: i64) {
        let site = &mut self.sites[s as usize];
        site.sieges -= 1;
        if site.sieges == 0 {
            let o = site.owner;
            self.set_income(o, t);
        }
    }

    fn battle(&mut self, af: u8, astr: i64, df: u8, dstr: i64) -> (bool, i64, i64) {
        self.st.battles += 1;
        self.tick_battles += 1;
        let t0 = Instant::now();
        let win = if self.o.simple_battle {
            astr * 10 + (af as i64) > dstr * 10 + (df as i64)
        } else {
            const UNITS: [[&str; 2]; 4] = [
                ["brass_guard", "clock_crow"],
                ["rust_drone", "signal_ghost"],
                ["grey_hound", "lamp_ghoul"],
                ["page_golem", "ink_etcher"],
            ];
            let side = |f: u8, s: i64| {
                let n = (s / 30 + 1).clamp(1, 4);
                let mult = ((s * 10_000) / (n * 30)).clamp(2_000, 80_000) as i32;
                (0..n)
                    .map(|i| enemy_spec(UNITS[f as usize][i as usize % 2], 1, mult))
                    .collect::<Vec<_>>()
            };
            let input = BattleInput {
                kind: BattleKind::Route,
                allies: side(af, astr),
                waves: vec![side(df, dstr)],
                ally_tags: vec![],
                enemy_tags: vec![],
                scene: vec![],
                setting: Setting::default(),
                record: false,
            };
            simulate(&input).outcome == Outcome::Victory
        };
        self.st.battle_us += t0.elapsed().as_secs_f64() * 1e6;
        if win {
            (true, (astr - dstr / 2).max(1), 0)
        } else {
            (false, 0, (dstr - astr / 2).max(1))
        }
    }

    /// 两支军队打一场；返回赢的。
    fn fight(&mut self, a: usize, b: usize, t: i64, at: u32) -> usize {
        let (fa, sa, fb, sb) = (
            self.armies[a].fac,
            self.armies[a].str,
            self.armies[b].fac,
            self.armies[b].str,
        );
        let (aw, al, bl) = self.battle(fa, sa, fb, sb);
        let (w, l, left) = if aw { (a, b, al) } else { (b, a, bl) };
        let _ = writeln!(
            self.log,
            "{t} fight c{at} a{a}{}{sa} a{b}{}{sb} -> a{w} {left}",
            FNAME[fa as usize], FNAME[fb as usize]
        );
        self.kill(l, t);
        if matches!(self.armies[w].st, St::Sieging(_)) {
            self.settle_siege(w, t);
        }
        self.armies[w].str = left;
        self.facs[fa as usize].wake = true;
        self.facs[fb as usize].wake = true;
        w
    }

    /// 打完的赢家原地停一会儿再接着走。
    fn resume(&mut self, w: usize, t: i64) {
        if self.armies[w].st == St::Moving {
            let goal = self.armies[w].plan.as_ref().unwrap().goal;
            let at = self.pos(w, t);
            self.plan(w, goal, at, t, DELAY, t);
        }
    }

    fn resolve_tile(&mut self, c: u32, members: &[usize], t: i64) {
        let mut winners = Vec::new();
        loop {
            let alive: Vec<usize> = members
                .iter()
                .copied()
                .filter(|&a| self.armies[a].st != St::Dead)
                .collect();
            let mut pair = None;
            'o: for i in 0..alive.len() {
                for j in i + 1..alive.len() {
                    if hostile(self.armies[alive[i]].fac, self.armies[alive[j]].fac) {
                        pair = Some((alive[i], alive[j]));
                        break 'o;
                    }
                }
            }
            let Some((a, b)) = pair else { break };
            let w = self.fight(a, b, t, c);
            winners.push(w);
        }
        winners.sort();
        winners.dedup();
        for w in winners {
            if self.armies[w].st != St::Dead {
                self.resume(w, t);
            }
        }
    }

    fn resolve_swap(&mut self, a: usize, b: usize, t: i64) {
        if self.armies[a].st == St::Dead || self.armies[b].st == St::Dead {
            return;
        }
        let at = self.pos(a, t);
        let w = self.fight(a, b, t, at);
        self.resume(w, t);
    }

    fn capture(&mut self, s: u16, f: u8, t: i64) {
        self.st.captures += 1;
        let old = self.sites[s as usize].owner;
        self.sites[s as usize].owner = f;
        self.sites[s as usize].garrison = 10;
        let _ = writeln!(
            self.log,
            "{t} capture s{s} {}->{}",
            FNAME[old as usize], FNAME[f as usize]
        );
        for a in 0..self.armies.len() {
            let x = &self.armies[a];
            if x.st == St::Inside(s) && hostile(x.fac, f) {
                self.kill(a, t);
            } else if x.st == St::Sieging(s) && x.fac == f {
                self.sites[s as usize].sieges -= 1;
                let x = &mut self.armies[a];
                x.st = St::Inside(s);
                x.ver += 1;
            }
        }
        self.set_income(old, t);
        self.set_income(f, t);
        self.facs[old as usize].wake = true;
        self.notes.push(Note::Captured(s));
    }

    fn arrive(&mut self, a: usize, t: i64) {
        let s = self.armies[a].plan.as_ref().unwrap().goal;
        let f = self.armies[a].fac;
        let owner = self.sites[s as usize].owner;
        self.armies[a].trips += 1;
        if owner == f || !hostile(f, owner) {
            let x = &mut self.armies[a];
            x.st = St::Inside(s);
            x.ver += 1;
            let _ = writeln!(self.log, "{t} enter a{a} s{s}");
            return;
        }
        if self.defense(s) == 0 {
            let x = &mut self.armies[a];
            x.st = St::Inside(s);
            x.ver += 1;
            self.capture(s, f, t);
            return;
        }
        self.st.sieges += 1;
        let x = &mut self.armies[a];
        x.st = St::Sieging(s);
        x.ver += 1;
        x.pb = 0;
        x.tb = t;
        x.sver += 1;
        x.salerted = false;
        self.sites[s as usize].sieges += 1;
        if self.sites[s as usize].sieges == 1 {
            self.set_income(owner, t);
        }
        self.facs[owner as usize].wake = true;
        self.notes.push(Note::Replanned(a));
        self.notes.push(Note::Siege(a));
        let _ = writeln!(self.log, "{t} siege a{a} s{s}");
    }

    fn breach(&mut self, a: usize, t: i64) {
        self.st.breaches += 1;
        let St::Sieging(s) = self.armies[a].st else {
            unreachable!()
        };
        let owner = self.sites[s as usize].owner;
        let d = self.defense(s);
        let f = self.armies[a].fac;
        let (won, left, dleft) = if d == 0 {
            (true, self.armies[a].str, 0)
        } else {
            self.battle(f, self.armies[a].str, owner, d)
        };
        let _ = writeln!(self.log, "{t} breach a{a} s{s} def{d} -> {won}");
        if won {
            self.end_siege(a, s, t);
            let x = &mut self.armies[a];
            x.str = left;
            x.st = St::Inside(s);
            x.ver += 1;
            self.capture(s, f, t);
        } else {
            self.kill(a, t);
            let mut lost = d - dleft;
            let g = self.sites[s as usize].garrison.min(lost);
            self.sites[s as usize].garrison -= g;
            lost -= g;
            for b in 0..self.armies.len() {
                if lost <= 0 {
                    break;
                }
                if self.armies[b].st == St::Inside(s) && self.armies[b].fac == owner {
                    let take = self.armies[b].str.min(lost);
                    lost -= take;
                    self.armies[b].str -= take;
                    if self.armies[b].str == 0 {
                        self.kill(b, t);
                    }
                }
            }
            self.facs[owner as usize].wake = true;
        }
    }

    fn loot_check(&mut self, t: i64) {
        while self.loot_at(t) >= self.next_th {
            self.next_th += LOOT_STEP;
            self.loot_k += 1;
            self.st.loot_waves += 1;
            if let Some(cap) = self.capital(E) {
                let s = 30 + 10 * self.loot_k;
                self.spawn(E, cap, s, t);
            }
            self.facs[E as usize].wake = true;
            let _ = writeln!(self.log, "{t} loot {}", self.loot_k);
            self.notes.push(Note::Income(P));
        }
    }

    fn spawn(&mut self, f: u8, s: u16, str: i64, t: i64) {
        self.st.spawns += 1;
        let a = self.armies.len();
        self.armies.push(Army {
            fac: f,
            str,
            st: St::Inside(s),
            plan: None,
            ver: 0,
            alerted: false,
            salerted: false,
            pb: 0,
            tb: 0,
            sver: 0,
            trips: 0,
            idx: 0,
            pending: false,
        });
        let _ = writeln!(self.log, "{t} spawn a{a} {} s{s} {str}", FNAME[f as usize]);
    }

    fn enqueue(&mut self, j: Job) {
        let a = match j {
            Job::Depart(a, _) | Job::Replan(a) => a,
        };
        if !self.armies[a].pending {
            self.armies[a].pending = true;
            self.queue.push(j);
        }
    }

    /// 派系 `f` 做决定（只读局面、只出队列；同样的局面同样的决定）。
    fn decide(&mut self, f: u8, t: i64, beat: bool) {
        let ns = self.sites.len();
        let mut def = vec![0i64; ns];
        let mut siege = vec![0i64; ns];
        for (s, site) in self.sites.iter().enumerate() {
            def[s] = site.garrison;
        }
        for x in &self.armies {
            match x.st {
                St::Inside(s) if x.fac == self.sites[s as usize].owner => def[s as usize] += x.str,
                St::Sieging(s) => siege[s as usize] += x.str,
                _ => {}
            }
        }
        let idle = |w: &World, s: u16| -> Vec<usize> {
            (0..w.armies.len())
                .filter(|&a| {
                    let x = &w.armies[a];
                    x.fac == f && x.st == St::Inside(s) && !x.pending
                })
                .collect()
        };
        // 1. 招兵
        if beat {
            if let Some(cap) = self.capital(f) {
                self.settle(f, t);
                while self.facs[f as usize].gold >= ARMY_COST {
                    self.facs[f as usize].gold -= ARMY_COST;
                    self.spawn(f, cap, SPAWN_STR, t);
                }
            }
        }
        let own: Vec<u16> = (0..ns as u16)
            .filter(|&s| self.sites[s as usize].owner == f)
            .collect();
        // 2. 突围；3. 援军
        let mut handled = vec![false; ns];
        for &s in &own {
            if siege[s as usize] == 0 {
                continue;
            }
            let inside = idle(self, s);
            let sum: i64 = inside.iter().map(|&a| self.armies[a].str).sum();
            if sum > siege[s as usize] {
                let _ = writeln!(self.log, "{t} sortie s{s} {}", inside.len());
                for a in inside {
                    self.enqueue(Job::Depart(a, s));
                }
                handled[s as usize] = true;
            }
        }
        for &s in &own {
            if siege[s as usize] == 0 || handled[s as usize] {
                continue;
            }
            let st = self.sites[s as usize].tile;
            let mut cand: Vec<(i64, usize)> = Vec::new();
            for &o in &own {
                if o == s || siege[o as usize] > 0 {
                    continue;
                }
                let d = self.map.dist(self.sites[o as usize].tile, st);
                for a in idle(self, o) {
                    cand.push((d, a));
                }
            }
            cand.sort();
            let mut sum = 0;
            let mut pick = Vec::new();
            for (_, a) in cand {
                if sum * 10 >= siege[s as usize] * 12 {
                    break;
                }
                sum += self.armies[a].str;
                pick.push(a);
            }
            if sum * 10 >= siege[s as usize] * 12 {
                let _ = writeln!(self.log, "{t} relief s{s} {}", pick.len());
                for a in pick {
                    self.enqueue(Job::Depart(a, s));
                }
            }
        }
        if !beat {
            return;
        }
        // 4. 出击 / 劫掠 / 跑商
        for a in 0..self.armies.len() {
            let x = &self.armies[a];
            let St::Inside(here) = x.st else { continue };
            if x.fac != f || x.pending || x.str < 20 || siege[here as usize] > 0 {
                continue;
            }
            let ht = self.sites[here as usize].tile;
            let target = if f == M {
                let list: Vec<u16> = (0..ns as u16)
                    .filter(|&s| s != here && !hostile(M, self.sites[s as usize].owner))
                    .collect();
                if list.is_empty() {
                    None
                } else {
                    Some(list[(a * 7 + x.trips as usize * 3) % list.len()])
                }
            } else if self.o.converge && f <= E {
                let foe = if f == P { E } else { P };
                self.capital(foe)
            } else {
                let mut best: Option<(i64, u16)> = None;
                for s in 0..ns as u16 {
                    let site = &self.sites[s as usize];
                    if !hostile(f, site.owner) {
                        continue;
                    }
                    let d = self.map.dist(ht, site.tile);
                    let ok = if f == B {
                        def[s as usize] * 15 <= x.str * 10 && d <= 24
                    } else {
                        def[s as usize] * 12 <= x.str * 10
                    };
                    if !ok {
                        continue;
                    }
                    let score = site.rate * 1000 / (d + 5);
                    if best.is_none_or(|(b, _)| score > b) {
                        best = Some((score, s));
                    }
                }
                best.map(|(_, s)| s)
            };
            if let Some(s) = target {
                self.enqueue(Job::Depart(a, s));
            }
        }
        // 5. 零点全体重排（最坏情况开关）
        if self.o.replan_all && (t - self.off[f as usize]).rem_euclid(TPD) == 0 {
            for a in 0..self.armies.len() {
                if self.armies[a].fac == f && self.armies[a].st == St::Moving {
                    self.enqueue(Job::Replan(a));
                }
            }
        }
    }

    fn run_queue(&mut self, t: i64) {
        let n = self.queue.len().min(self.o.budget);
        let jobs: Vec<Job> = self.queue.drain(..n).collect();
        for j in jobs {
            match j {
                Job::Depart(a, s) => {
                    self.armies[a].pending = false;
                    if let St::Inside(here) = self.armies[a].st {
                        let from = self.sites[here as usize].tile;
                        if self.plan(a, s, from, t + 1, 0, t) {
                            let _ = writeln!(self.log, "{t} depart a{a} s{here}->s{s}");
                        }
                    }
                }
                Job::Replan(a) => {
                    self.armies[a].pending = false;
                    if self.armies[a].st == St::Moving {
                        let goal = self.armies[a].plan.as_ref().unwrap().goal;
                        let at = self.pos(a, t);
                        if self.plan(a, goal, at, t, 1, t) {
                            let _ = writeln!(self.log, "{t} replan a{a}");
                        }
                    }
                }
            }
        }
    }

    fn decisions(&mut self, t: i64) {
        for f in 0..NF {
            let beat = self.beat(f, t);
            if beat || self.facs[f].wake {
                self.facs[f].wake = false;
                self.decide(f as u8, t, beat);
            }
        }
        self.run_queue(t);
    }

    fn alert_moving(&mut self, a: usize, t: i64) -> bool {
        let x = &self.armies[a];
        if x.st != St::Moving || x.alerted || !hostile(x.fac, P) {
            return false;
        }
        let p = x.plan.as_ref().unwrap();
        if self.sites[p.goal as usize].owner != P || t < p.arrive - LEAD {
            return false;
        }
        self.armies[a].alerted = true;
        self.st.alerts += 1;
        let _ = writeln!(self.log, "{t} alert march a{a}");
        true
    }
    fn alert_siege(&mut self, a: usize, t: i64) -> bool {
        let x = &self.armies[a];
        let St::Sieging(s) = x.st else { return false };
        if x.salerted || self.sites[s as usize].owner != P || t < self.breach_eta(a, t) - LEAD {
            return false;
        }
        self.armies[a].salerted = true;
        self.st.alerts += 1;
        let _ = writeln!(self.log, "{t} alert breach a{a}");
        true
    }

    fn fingerprint(&self, t: i64) -> u64 {
        let mut s = String::new();
        let _ = write!(s, "{t}|");
        for a in 0..self.armies.len() {
            let x = &self.armies[a];
            let p = if x.st == St::Dead { 0 } else { self.pos(a, t) };
            let pr = if matches!(x.st, St::Sieging(_)) {
                self.progress(a, t)
            } else {
                0
            };
            let _ = write!(s, "{a}:{:?}:{}:{}:{pr};", x.st, x.str, p);
        }
        for site in &self.sites {
            let _ = write!(s, "{}:{}:{};", site.owner, site.garrison, site.sieges);
        }
        for f in 0..NF as u8 {
            let _ = write!(s, "{};", self.gold_at(f, t));
        }
        let _ = write!(s, "{}", self.loot_at(t));
        fnv(s.as_bytes())
    }
}

/// 从每一格往 `goal` 走的下一格（反向最短路：从 u 走进 v 花 v 的代价；一样近时取下标小的）。
fn toward(map: &Map, goal: u32) -> Vec<u32> {
    let n = map.cost.len();
    let mut dist = vec![NEVER; n];
    let mut next = vec![u32::MAX; n];
    let mut heap = BinaryHeap::new();
    dist[goal as usize] = 0;
    heap.push(Reverse((0i64, goal as usize)));
    while let Some(Reverse((d, v))) = heap.pop() {
        if d != dist[v] {
            continue;
        }
        let Some(cv) = map.enter(v) else {
            if v != goal as usize {
                continue;
            }
            continue;
        };
        for u in map.neighbors(v) {
            let nd = d + cv;
            if nd < dist[u] || (nd == dist[u] && (v as u32) < next[u]) {
                if nd < dist[u] {
                    dist[u] = nd;
                    if map.cost[u] != 0 {
                        heap.push(Reverse((nd, u)));
                    }
                }
                next[u] = v as u32;
            }
        }
    }
    next
}

fn fnv(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

// ---------------------------------------------------------------- 结果

struct Out {
    table_ms: f64,
    log: String,
    fps: Vec<u64>,
    st: Stats,
    total_ms: f64,
    ticks_us: Vec<(i64, f64, u64, u64)>, // 时刻、耗时、排路、打仗
    depth: Vec<u32>,
    armies_end: usize,
    alive_end: usize,
}

// ---------------------------------------------------------------- r0：逐步

fn run_r0(o: &Opts) -> Out {
    let mut w = World::new(o, true);
    let end = w.end();
    let mut fps = Vec::new();
    let mut ticks = Vec::with_capacity(end as usize);
    let mut fp_time = 0.0;
    let t_all = Instant::now();
    for t in 1..=end {
        let t0 = Instant::now();
        w.tick_plans = 0;
        w.tick_battles = 0;
        w.st.instants += 1;
        // 0. 结算
        for f in 0..NF {
            let x = &mut w.facs[f];
            x.gold += x.inc;
            if f == P as usize {
                x.loot += x.inc;
            }
            x.gt = t;
        }
        for x in w.armies.iter_mut() {
            if matches!(x.st, St::Sieging(_)) {
                x.pb += x.str;
                x.tb = t;
            }
        }
        // 1. 走路
        let mut moved: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for a in 0..w.armies.len() {
            let x = &mut w.armies[a];
            if x.st != St::Moving {
                continue;
            }
            let p = x.plan.as_ref().unwrap();
            if x.idx + 1 < p.tiles.len() && p.enter[x.idx + 1] == t {
                x.idx += 1;
                moved
                    .entry((p.tiles[x.idx - 1], p.tiles[x.idx]))
                    .or_default()
                    .push(a);
            }
        }
        // 2. 相遇（先记下全部，再解决）
        let mut on: Vec<(u32, usize)> = (0..w.armies.len())
            .filter(|&a| matches!(w.armies[a].st, St::Moving | St::Sieging(_)))
            .map(|a| (w.pos(a, t), a))
            .collect();
        on.sort();
        let mut groups: Vec<(u32, Vec<usize>)> = Vec::new();
        let mut i = 0;
        while i < on.len() {
            let mut j = i + 1;
            while j < on.len() && on[j].0 == on[i].0 {
                j += 1;
            }
            if j - i >= 2 {
                let m: Vec<usize> = on[i..j].iter().map(|x| x.1).collect();
                let any = m.iter().enumerate().any(|(k, &a)| {
                    m[k + 1..]
                        .iter()
                        .any(|&b| hostile(w.armies[a].fac, w.armies[b].fac))
                });
                if any {
                    groups.push((on[i].0, m));
                }
            }
            i = j;
        }
        let mut swaps: Vec<(usize, usize)> = Vec::new();
        for (&(x, y), list) in &moved {
            if x < y {
                if let Some(back) = moved.get(&(y, x)) {
                    for &a in list {
                        for &b in back {
                            if hostile(w.armies[a].fac, w.armies[b].fac) {
                                swaps.push((a.min(b), a.max(b)));
                            }
                        }
                    }
                }
            }
        }
        swaps.sort();
        for (c, m) in groups {
            w.resolve_tile(c, &m, t);
        }
        for (a, b) in swaps {
            w.resolve_swap(a, b, t);
        }
        // 3. 到达
        for a in 0..w.armies.len() {
            if w.armies[a].st == St::Moving && w.armies[a].plan.as_ref().unwrap().arrive == t {
                w.arrive(a, t);
            }
        }
        // 4. 破城
        for a in 0..w.armies.len() {
            if let St::Sieging(s) = w.armies[a].st {
                if w.progress(a, t) >= w.sites[s as usize].walls {
                    w.breach(a, t);
                }
            }
        }
        // 5. 掠夺
        w.loot_check(t);
        // 6. 决策
        w.decisions(t);
        // 7. 预警
        for a in 0..w.armies.len() {
            w.alert_moving(a, t);
            w.alert_siege(a, t);
        }
        w.notes.clear();
        let dt = t0.elapsed().as_secs_f64() * 1e6;
        ticks.push((t, dt, w.tick_plans, w.tick_battles));
        if t % TPH == 0 {
            let f0 = Instant::now();
            fps.push(w.fingerprint(t));
            fp_time += f0.elapsed().as_secs_f64();
        }
    }
    let total_ms = (t_all.elapsed().as_secs_f64() - fp_time) * 1e3;
    let alive = w.armies.iter().filter(|x| x.st != St::Dead).count();
    Out {
        table_ms: w.table_ms,
        armies_end: w.armies.len(),
        alive_end: alive,
        log: w.log,
        fps,
        st: w.st,
        total_ms,
        ticks_us: ticks,
        depth: Vec::new(),
    }
}

// ---------------------------------------------------------------- r1：分段稳态

const PH_MEET: u8 = 2;
const PH_ARRIVE: u8 = 3;
const PH_BREACH: u8 = 4;
const PH_LOOT: u8 = 5;
const PH_ALERT: u8 = 7;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Ev {
    /// 同格（swap=false）或对穿（swap=true）的两支军队和各自的版本。
    Meet {
        a: usize,
        b: usize,
        va: u32,
        vb: u32,
        swap: bool,
    },
    Arrive {
        a: usize,
        v: u32,
    },
    Breach {
        a: usize,
        sv: u32,
    },
    Loot {
        v: u32,
    },
    /// 预警：同一刻里按军队编号，同一支先“行军”后“破城”（和 r0 一样）。
    Alert {
        a: usize,
        siege: bool,
        v: u32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Item {
    t: i64,
    ph: u8,
    ev: Ev,
    origin: i64,
    odepth: u32,
}

#[derive(Clone, Copy)]
struct Res {
    a: usize,
    v: u32,
    from: i64,
    to: i64,
    prev: u32, // u32::MAX = 起点（不是走进来的）
}

struct Sched {
    heap: BinaryHeap<Reverse<Item>>,
    index: Vec<Vec<Res>>,
    loot_v: u32,
    now: i64,
    ph: u8,
    depth: u32,
}

impl Sched {
    fn push(&mut self, t: i64, ph: u8, ev: Ev) {
        assert!(
            (t, ph) > (self.now, self.ph),
            "event in the past: {t}/{ph} at {}/{}",
            self.now,
            self.ph
        );
        self.heap.push(Reverse(Item {
            t,
            ph,
            ev,
            origin: self.now,
            odepth: self.depth,
        }));
    }
}

fn valid(w: &World, a: usize, v: u32) -> bool {
    let x = &w.armies[a];
    x.st != St::Dead && x.ver == v
}

/// 把一支军队现在的计划写进预约表，并和别人的预约比出最早相遇。
fn reserve(w: &mut World, s: &mut Sched, a: usize) {
    let now = s.now;
    let x = &w.armies[a];
    let fa = x.fac;
    let va = x.ver;
    let mut segs: Vec<(u32, i64, i64, u32)> = Vec::new();
    match x.st {
        St::Moving => {
            let p = x.plan.as_ref().unwrap();
            let n = p.tiles.len();
            for k in 0..n {
                let to = if k + 1 < n {
                    p.enter[k + 1]
                } else {
                    p.arrive + 1
                };
                let prev = if k == 0 { u32::MAX } else { p.tiles[k - 1] };
                segs.push((p.tiles[k], p.enter[k], to, prev));
            }
        }
        St::Sieging(site) => {
            segs.push((w.sites[site as usize].tile, now, NEVER, u32::MAX));
        }
        _ => return,
    }
    let mut best: HashMap<usize, (i64, bool, u32)> = HashMap::new();
    for &(c, f, to, prev) in &segs {
        if to <= now + 1 {
            continue;
        }
        // 同格
        let list = &mut s.index[c as usize];
        list.retain(|r| r.to > now + 1 && valid(w, r.a, r.v));
        for r in list.iter() {
            w.st.pair_scans += 1;
            if r.a == a || !hostile(fa, w.armies[r.a].fac) {
                continue;
            }
            let lo = f.max(r.from).max(now + 1);
            let hi = to.min(r.to);
            if lo < hi {
                let e = best.entry(r.a).or_insert((NEVER, false, r.v));
                if lo < e.0 {
                    *e = (lo, false, r.v);
                }
            }
        }
        // 对穿：我从 prev 走进 c 的那一刻，有人从 c 走进 prev。
        if prev != u32::MAX && f > now {
            let list = &s.index[prev as usize];
            for r in list.iter() {
                w.st.pair_scans += 1;
                if r.a == a
                    || r.from != f
                    || r.prev != c
                    || !valid(w, r.a, r.v)
                    || !hostile(fa, w.armies[r.a].fac)
                {
                    continue;
                }
                let e = best.entry(r.a).or_insert((NEVER, true, r.v));
                if f < e.0 {
                    *e = (f, true, r.v);
                }
            }
        }
    }
    let mut found: Vec<(usize, (i64, bool, u32))> = best.into_iter().collect();
    found.sort();
    for (b, (t, swap, vb)) in found {
        w.st.meets_sched += 1;
        let (lo, hi, vlo, vhi) = if a < b {
            (a, b, va, vb)
        } else {
            (b, a, vb, va)
        };
        s.push(
            t,
            PH_MEET,
            Ev::Meet {
                a: lo,
                b: hi,
                va: vlo,
                vb: vhi,
                swap,
            },
        );
    }
    for &(c, f, to, prev) in &segs {
        if to <= now + 1 {
            continue;
        }
        s.index[c as usize].push(Res {
            a,
            v: va,
            from: f,
            to,
            prev,
        });
    }
}

fn schedule_alert_march(w: &World, s: &mut Sched, a: usize) {
    let x = &w.armies[a];
    if x.st != St::Moving || x.alerted || !hostile(x.fac, P) {
        return;
    }
    let p = x.plan.as_ref().unwrap();
    if w.sites[p.goal as usize].owner != P {
        return;
    }
    s.push(
        (p.arrive - LEAD).max(s.now),
        PH_ALERT,
        Ev::Alert {
            a,
            siege: false,
            v: x.ver,
        },
    );
}
fn schedule_alert_siege(w: &World, s: &mut Sched, a: usize) {
    let x = &w.armies[a];
    let St::Sieging(site) = x.st else { return };
    if x.salerted || w.sites[site as usize].owner != P {
        return;
    }
    let t = (w.breach_eta(a, s.now) - LEAD).max(s.now);
    s.push(
        t,
        PH_ALERT,
        Ev::Alert {
            a,
            siege: true,
            v: x.sver,
        },
    );
}

fn drain(w: &mut World, s: &mut Sched) {
    let notes = std::mem::take(&mut w.notes);
    for n in notes {
        match n {
            Note::Replanned(a) => {
                let x = &w.armies[a];
                match x.st {
                    St::Moving => {
                        let (arr, v) = (x.plan.as_ref().unwrap().arrive, x.ver);
                        reserve(w, s, a);
                        s.push(arr, PH_ARRIVE, Ev::Arrive { a, v });
                        schedule_alert_march(w, s, a);
                    }
                    St::Sieging(_) => reserve(w, s, a),
                    _ => {}
                }
            }
            Note::Siege(a) => {
                if matches!(w.armies[a].st, St::Sieging(_)) {
                    let t = w.breach_eta(a, s.now);
                    let sv = w.armies[a].sver;
                    // 这一刻已经够了：还没到破城那一步就这一刻破，过了就下一刻（r0 也是下一刻才查到）。
                    let t = if t == s.now && s.ph >= PH_BREACH {
                        t + 1
                    } else {
                        t
                    };
                    s.push(t, PH_BREACH, Ev::Breach { a, sv });
                    schedule_alert_siege(w, s, a);
                }
            }
            Note::Income(f) => {
                if f == P {
                    s.loot_v += 1;
                    let x = &w.facs[P as usize];
                    if x.inc > 0 {
                        let need = w.next_th - w.loot_at(s.now);
                        let mut t = s.now + (need.max(0) + x.inc - 1) / x.inc;
                        if t == s.now && s.ph >= PH_LOOT {
                            t += 1;
                        }
                        s.push(t, PH_LOOT, Ev::Loot { v: s.loot_v });
                    }
                }
            }
            Note::Captured(site) => {
                for a in 0..w.armies.len() {
                    let x = &w.armies[a];
                    let to_here = match x.st {
                        St::Moving => x.plan.as_ref().unwrap().goal == site,
                        St::Sieging(t) => t == site,
                        _ => false,
                    };
                    if to_here {
                        schedule_alert_march(w, s, a);
                        schedule_alert_siege(w, s, a);
                    }
                }
            }
        }
    }
}

fn run_r1(o: &Opts) -> Out {
    let mut w = World::new(o, false);
    let end = w.end();
    let mut s = Sched {
        heap: BinaryHeap::new(),
        index: vec![Vec::new(); (o.side * o.side) as usize],
        loot_v: 0,
        now: 0,
        ph: 0,
        depth: 0,
    };
    w.notes.push(Note::Income(P));
    drain(&mut w, &mut s);
    let mut fps = Vec::new();
    let mut ticks = Vec::new();
    let mut depth = Vec::new();
    let mut fp_time = 0.0;
    let t_all = Instant::now();
    loop {
        // 下一个断点
        let mut t = s.heap.peek().map_or(NEVER, |r| r.0.t);
        for f in 0..NF {
            let k = (s.now - w.off[f]).div_euclid(TPH) + 1;
            t = t.min(w.off[f] + k * TPH);
        }
        t = t.min((s.now / TPH + 1) * TPH);
        if !w.queue.is_empty() {
            t = t.min(s.now + 1);
        }
        if t > end {
            break;
        }
        let t0 = Instant::now();
        w.tick_plans = 0;
        w.tick_battles = 0;
        w.st.instants += 1;
        s.now = t;
        s.ph = 0;
        let mut dep = 1u32;
        let take = |s: &mut Sched, ph: u8, dep: &mut u32| -> Vec<Ev> {
            let mut out = Vec::new();
            while let Some(Reverse(it)) = s.heap.peek() {
                if it.t != t || it.ph != ph {
                    break;
                }
                let it = s.heap.pop().unwrap().0;
                let d = if t - it.origin <= CHAIN_WINDOW {
                    it.odepth + 1
                } else {
                    1
                };
                *dep = (*dep).max(d);
                out.push(it.ev);
            }
            out
        };
        // 2. 相遇
        s.ph = PH_MEET;
        let evs = take(&mut s, PH_MEET, &mut dep);
        s.depth = dep;
        let mut tiles: Vec<u32> = Vec::new();
        let mut swaps: Vec<(usize, usize)> = Vec::new();
        for ev in evs {
            let Ev::Meet { a, b, va, vb, swap } = ev else {
                unreachable!()
            };
            if !valid(&w, a, va) || !valid(&w, b, vb) {
                w.st.stale += 1;
                continue;
            }
            if swap {
                swaps.push((a, b));
            } else {
                tiles.push(w.pos(a, t));
            }
        }
        tiles.sort();
        tiles.dedup();
        swaps.sort();
        swaps.dedup();
        let groups: Vec<(u32, Vec<usize>)> = tiles
            .into_iter()
            .map(|c| {
                let mut m: Vec<usize> = s.index[c as usize]
                    .iter()
                    .filter(|r| valid(&w, r.a, r.v) && r.from <= t && t < r.to)
                    .map(|r| r.a)
                    .collect();
                m.sort();
                m.dedup();
                (c, m)
            })
            .collect();
        for (c, m) in groups {
            w.resolve_tile(c, &m, t);
            drain(&mut w, &mut s);
        }
        for (a, b) in swaps {
            w.resolve_swap(a, b, t);
            drain(&mut w, &mut s);
        }
        // 3. 到达
        s.ph = PH_ARRIVE;
        for ev in take(&mut s, PH_ARRIVE, &mut dep) {
            let Ev::Arrive { a, v } = ev else {
                unreachable!()
            };
            if valid(&w, a, v) && w.armies[a].st == St::Moving {
                w.arrive(a, t);
                drain(&mut w, &mut s);
            } else {
                w.st.stale += 1;
            }
        }
        // 4. 破城
        s.ph = PH_BREACH;
        s.depth = dep;
        for ev in take(&mut s, PH_BREACH, &mut dep) {
            let Ev::Breach { a, sv } = ev else {
                unreachable!()
            };
            let x = &w.armies[a];
            if x.st != St::Dead && x.sver == sv && matches!(x.st, St::Sieging(_)) {
                debug_assert!(w.breach_eta(a, t) == t);
                w.breach(a, t);
                drain(&mut w, &mut s);
            } else {
                w.st.stale += 1;
            }
        }
        // 5. 掠夺
        s.ph = PH_LOOT;
        s.depth = dep;
        for ev in take(&mut s, PH_LOOT, &mut dep) {
            let Ev::Loot { v } = ev else { unreachable!() };
            if v == s.loot_v {
                w.loot_check(t);
                drain(&mut w, &mut s);
            } else {
                w.st.stale += 1;
            }
        }
        // 6. 决策
        s.ph = 6;
        s.depth = dep;
        w.decisions(t);
        drain(&mut w, &mut s);
        // 7. 预警
        s.ph = PH_ALERT;
        for ev in take(&mut s, PH_ALERT, &mut dep) {
            match ev {
                Ev::Alert { a, siege: false, v } => {
                    if valid(&w, a, v) {
                        w.alert_moving(a, t);
                    }
                }
                Ev::Alert { a, siege: true, v } => {
                    if w.armies[a].sver == v {
                        w.alert_siege(a, t);
                    }
                }
                _ => unreachable!(),
            }
        }
        let dt = t0.elapsed().as_secs_f64() * 1e6;
        ticks.push((t, dt, w.tick_plans, w.tick_battles));
        depth.push(dep);
        if t % TPH == 0 {
            let f0 = Instant::now();
            fps.push(w.fingerprint(t));
            fp_time += f0.elapsed().as_secs_f64();
        }
    }
    let total_ms = (t_all.elapsed().as_secs_f64() - fp_time) * 1e3;
    let alive = w.armies.iter().filter(|x| x.st != St::Dead).count();
    Out {
        table_ms: w.table_ms,
        armies_end: w.armies.len(),
        alive_end: alive,
        log: w.log,
        fps,
        st: w.st,
        total_ms,
        ticks_us: ticks,
        depth,
    }
}

// ---------------------------------------------------------------- 命令行

fn quant(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * q).round() as usize]
}

fn report(variant: &str, o: &Opts, r: &Out) -> String {
    let mut us: Vec<f64> = r.ticks_us.iter().map(|x| x.1).collect();
    let worst = r
        .ticks_us
        .iter()
        .cloned()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        .unwrap_or((0, 0.0, 0, 0));
    // 一分钟游戏时间（6 刻）里加起来最多花多少
    let mut win: HashMap<i64, f64> = HashMap::new();
    for &(t, d, _, _) in &r.ticks_us {
        *win.entry(t / 6).or_default() += d;
    }
    let win_max = win.values().cloned().fold(0.0, f64::max);
    let mut dh = [0u32; 8];
    for &d in &r.depth {
        dh[(d as usize).min(7)] += 1;
    }
    let st = &r.st;
    format!(
        concat!(
            "{{\"variant\":\"{}\",\"armies\":{},\"side\":{},\"sites\":{},\"hours\":{},\"seed\":{},",
            "\"sync\":{},\"replan_all\":{},\"converge\":{},\"budget\":{},\"path_cache\":{},\"simple_battle\":{},",
            "\"table_ms\":{:.2},\"route_table\":{},\"ms\":{:.2},\"instants\":{},\"plans\":{},\"path_ms\":{:.2},\"battles\":{},\"battle_ms\":{:.2},",
            "\"pair_scans\":{},\"meets_sched\":{},\"stale\":{},\"sieges\":{},\"breaches\":{},\"captures\":{},",
            "\"alerts\":{},\"loot_waves\":{},\"spawns\":{},\"armies_end\":{},\"alive_end\":{},",
            "\"p50_us\":{:.1},\"p99_us\":{:.1},\"max_us\":{:.1},\"worst_t\":{},\"worst_plans\":{},\"worst_battles\":{},",
            "\"win1m_max_us\":{:.1},\"depth_max\":{},\"depth_hist\":{:?},\"log_hash\":\"{:016x}\",\"fp_hash\":\"{:016x}\",\"log_lines\":{}}}"
        ),
        variant, o.armies, o.side, o.sites, o.hours, o.seed,
        o.sync, o.replan_all, o.converge, if o.budget == usize::MAX { 0 } else { o.budget }, o.path_cache, o.simple_battle,
        r.table_ms, o.route_table, r.total_ms, st.instants, st.plans, st.path_us / 1e3, st.battles, st.battle_us / 1e3,
        st.pair_scans, st.meets_sched, st.stale, st.sieges, st.breaches, st.captures,
        st.alerts, st.loot_waves, st.spawns, r.armies_end, r.alive_end,
        quant(&mut us.clone(), 0.5), quant(&mut us.clone(), 0.99), quant(&mut us, 1.0), worst.0, worst.2, worst.3,
        win_max, r.depth.iter().max().copied().unwrap_or(0), dh,
        fnv(r.log.as_bytes()), fnv(&r.fps.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>()),
        r.log.lines().count()
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().cloned().unwrap_or_else(|| "check".into());
    let mut o = Opts {
        armies: 40,
        side: 48,
        sites: 16,
        hours: 72,
        seed: 1,
        sync: false,
        replan_all: false,
        converge: false,
        budget: usize::MAX,
        path_cache: false,
        route_table: false,
        simple_battle: false,
    };
    // 先把内容读进来、打一场热身，免得第一场仗的读文件算进耗时。
    {
        let mut w = World::new(
            &Opts {
                armies: 4,
                side: 8,
                sites: 4,
                hours: 1,
                ..o.clone()
            },
            false,
        );
        w.battle(P, 50, E, 50);
    }
    let mut variant = "r1".to_string();
    let mut ticks_out: Option<String> = None;
    let mut log_out: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        let v = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--armies" => o.armies = v.parse().unwrap(),
            "--side" => o.side = v.parse().unwrap(),
            "--sites" => o.sites = v.parse().unwrap(),
            "--hours" => o.hours = v.parse().unwrap(),
            "--seed" => o.seed = v.parse().unwrap(),
            "--budget" => o.budget = v.parse().unwrap(),
            "--variant" => variant = v,
            "--ticks" => ticks_out = Some(v),
            "--log" => log_out = Some(v),
            "--sync" => {
                o.sync = true;
                i -= 1;
            }
            "--replan-all" => {
                o.replan_all = true;
                i -= 1;
            }
            "--converge" => {
                o.converge = true;
                i -= 1;
            }
            "--route-table" => {
                o.route_table = true;
                i -= 1;
            }
            "--path-cache" => {
                o.path_cache = true;
                i -= 1;
            }
            "--simple-battle" => {
                o.simple_battle = true;
                i -= 1;
            }
            x => panic!("unknown flag {x}"),
        }
        i += 2;
    }
    match cmd.as_str() {
        "check" => {
            let a = run_r0(&o);
            let b = run_r1(&o);
            let same_log = a.log == b.log;
            let same_fp = a.fps == b.fps;
            if !same_log {
                for (k, (x, y)) in a.log.lines().zip(b.log.lines()).enumerate() {
                    if x != y {
                        eprintln!("first diff at line {k}:\n r0: {x}\n r1: {y}");
                        break;
                    }
                }
                eprintln!(
                    "lines r0 {} r1 {}",
                    a.log.lines().count(),
                    b.log.lines().count()
                );
            }
            if !same_fp {
                let k = a.fps.iter().zip(&b.fps).position(|(x, y)| x != y);
                eprintln!("first fingerprint diff at hour {k:?}");
            }
            println!("{}", report("r0", &o, &a));
            println!("{}", report("r1", &o, &b));
            println!(
                "{{\"same_log\":{same_log},\"same_fp\":{same_fp},\"speedup\":{:.1}}}",
                a.total_ms / b.total_ms.max(1e-6)
            );
            if !(same_log && same_fp) {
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
            if let Some(path) = log_out {
                std::fs::write(path, &r.log).unwrap();
            }
            if let Some(path) = ticks_out {
                let mut s = String::from("t,us,plans,battles\n");
                for (t, d, p, b) in &r.ticks_us {
                    let _ = writeln!(s, "{t},{d:.1},{p},{b}");
                }
                std::fs::write(path, s).unwrap();
            }
        }
        _ => panic!("check | run"),
    }
}
