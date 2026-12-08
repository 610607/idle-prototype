//! Management: what the buildings put out (every post filled) and power. Resources accrue
//! continuously in the ledger at the hourly rate this module computes (`mech::ledger`,
//! #273 第 2.4 节); rifts step once per hour of the pace (`Pace::hour_secs`).

use crate::data::board;
use crate::data::{balance, content, FacilityKind, Res, ResRole};
use crate::kernel::geom::Cell;
use crate::mech::query::Built;
use crate::mech::state::{Dial, GameState, Terrain};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize)]
pub struct FacilityCalc {
    pub tile: Cell,
    pub facility: String,
    pub jobs: i32,
    pub workers: i32,
    pub powered: bool,
    /// Output per hour x10000 per resource key.
    pub output: BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct DistrictCalc {
    pub id: u16,
    pub owned: usize,
    /// Posts per profession in the district's buildings (every post is filled).
    pub workers: BTreeMap<String, i32>,
    pub militia: i32,
    /// 街区专精 (`mech::reactions`: the origin tags stacked in the district).
    #[serde(skip)]
    pub specialty: Vec<crate::mech::reactions::Line>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct EconCalc {
    pub power_supply: i32,
    pub power_demand: i32,
    pub power_bp: i32,
    pub districts: Vec<DistrictCalc>,
    pub facilities: Vec<FacilityCalc>,
    /// Income per hour x10000, one per resource (`resources.json` order).
    pub income: Vec<i64>,
    /// What the owned rifts put out per hour, in the rift resource (`ResRole::Rift`).
    pub rift: i64,
}

/// Where an output key (a resource id) goes in `EconCalc::income`.
fn key_idx(k: &str) -> usize {
    Res::named(k).map(Res::idx).unwrap_or(0)
}

/// 经济数（#215 第 3 步）：[`work_out`] 只读局面里的一小部分（下面 [`reads`] 列的），同一个读集
/// 算出来的永远一样。来潮、自动反击、预演在同一个局面上要问很多次（一局评估里约八成是重算上一次
/// 的），所以按读集的原样字节记下最近几次的结果，读集逐字节相同就直接给出。不是摘要比对，不会撞。
/// 读集漏了什么由 [`verify_memo`] 核对：打开时每次复用都重算一遍对照（参考轨迹和全内容测试开着）。
pub fn calc(state: &GameState) -> std::rc::Rc<EconCalc> {
    MEMO.with(|m| {
        let mut m = m.borrow_mut();
        let Memo { key, seen } = &mut *m;
        reads(&state.cycle, key);
        if let Some(at) = seen.iter().position(|(k, _)| k == key) {
            let hit = seen.remove(at);
            let out = hit.1.clone();
            seen.insert(0, hit);
            if VERIFY.load(std::sync::atomic::Ordering::Relaxed) {
                let fresh = work_out(state);
                let (a, b) = (
                    serde_json::to_string(&*out).unwrap(),
                    serde_json::to_string(&fresh).unwrap(),
                );
                assert!(
                    a == b,
                    "economy::reads misses something calc reads:\n{a}\n{b}"
                );
            }
            return out;
        }
        let out = std::rc::Rc::new(work_out(state));
        seen.truncate(MEMO_KEEP - 1);
        seen.insert(0, (key.clone(), out.clone()));
        out
    })
}

/// How many recent results [`calc`] keeps: the real state and the copy a forecast runs on.
const MEMO_KEEP: usize = 2;

#[derive(Default)]
struct Memo {
    /// The read set of the state being asked about, written in place (no allocation per call).
    key: Vec<u8>,
    /// Recent (read set, result), most recent first.
    seen: Vec<(Vec<u8>, std::rc::Rc<EconCalc>)>,
}

thread_local! {
    static MEMO: std::cell::RefCell<Memo> = std::cell::RefCell::new(Memo::default());
}

/// [`verify_memo`] is on (for every thread: the evaluation kit plays seeds on threads of its own).
static VERIFY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// From now on, check every reuse of a remembered economy against a fresh one, on every thread
/// (panics on a difference: [`reads`] missed something the economy reads). Turned on by the
/// reference trajectories, the tutorial check and the invariant walks; it only adds work.
pub fn verify_memo() {
    VERIFY.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Everything [`work_out`] reads, written out as bytes into `out`: the map (its reaction rows and
/// building upgrade table), each tile (marks, terrain, its plot,
/// rift dial, special, staff, which district it is in, and the building in use with its level and
/// pin), each district (whether contiguous and formal), and the garrisons' traits and equipment. Content and balance are fixed once loaded.
/// What changes all the time and the economy does not read (wounds, squads on the road,
/// resources) is left out: that is what makes reuse pay. Written by hand,
/// field by field: building it has to cost far less than working the economy out.
fn reads(cy: &crate::mech::state::Cycle, out: &mut Vec<u8>) {
    use crate::kernel::entity::{EntityId, Place};
    use crate::mech::query::TILE_BASE;
    fn n(out: &mut Vec<u8>, v: i64) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    fn s(out: &mut Vec<u8>, v: &str) {
        n(out, v.len() as i64);
        out.extend_from_slice(v.as_bytes());
    }
    fn os(out: &mut Vec<u8>, v: Option<&str>) {
        match v {
            Some(v) => s(out, v),
            None => n(out, -1),
        }
    }
    fn all(out: &mut Vec<u8>, v: &[String]) {
        n(out, v.len() as i64);
        for x in v {
            s(out, x);
        }
    }
    fn place(out: &mut Vec<u8>, p: Option<Place>) {
        let (c, k) = p.map_or((-1, -1), |p| {
            (p.container.0 as i64, p.slot.map_or(-1, |k| k as i64))
        });
        n(out, c);
        n(out, k);
    }
    out.clear();
    os(out, cy.map.as_deref());
    // 这张图的棋盘（#245）：同一线程里交替算几张不同大小的图，记下的结果不串。
    n(out, cy.board.w as i64);
    n(out, cy.board.h as i64);
    n(out, cy.board.hq[0] as i64);
    n(out, cy.board.hq[1] as i64);
    for (i, t) in cy.tiles() {
        n(out, i as i64);
        if let Some(e) = cy.entities.get(EntityId(TILE_BASE + i as u32)) {
            s(out, &e.def);
            all(out, &e.tags);
            place(out, e.at);
        }
        n(out, t.marks.bits() as i64);
        n(out, t.terrain as i64);
        n(out, t.rift.as_ref().map_or(-1, |r| r.dial as i64));
        n(out, t.special.map_or(-1, |k| k as i64));
        n(out, t.special_done as i64);
        n(out, t.level.map_or(-1, |l| l as i64));
        os(out, t.former.as_deref());
        match cy.building_entity(i) {
            Some(b) => {
                s(out, &b.def);
                all(out, &b.tags);
                n(out, b.state.grade as i64);
                n(out, b.state.pinned as i64);
            }
            None => n(out, -1),
        }
    }
    for d in cy.districts() {
        n(out, d.id as i64);
        n(out, d.contiguous as i64);
        n(out, d.formal as i64);
    }
    for (o, tile) in cy.garrisons() {
        let p = o.persona();
        n(out, o.id.0 as i64);
        n(out, tile as i64);
        all(out, &p.traits);
        all(out, &p.exp_traits);
        os(out, cy.equipment(o));
    }
}

/// The economy worked out from scratch (what [`calc`] gives, without reuse).
pub fn work_out(state: &GameState) -> EconCalc {
    let c = content();
    let b = balance();
    let cy = &state.cycle;
    let mut out = EconCalc {
        income: Res::zeros(),
        ..EconCalc::default()
    };
    // What stands on each tile, looked up once: the loops below ask many times per tile.
    let built: Vec<Built<'_>> = cy.tiles().map(|(i, _)| cy.building(i)).collect();
    // Which building works on each tile, for the reaction rows read many times per tile below.
    let working = crate::mech::reactions::working(cy);
    let near = |t: Cell| working.get(t as usize).copied().flatten();

    // 1. Buildings per district: every post is filled (人口和岗位随 #453 删了，见 archive/).
    let mut fac: Vec<FacilityCalc> = Vec::new();
    for d in cy.districts() {
        let mut dc = DistrictCalc {
            id: d.id,
            ..Default::default()
        };
        for t in cy.district_tiles(d.id) {
            if !cy.is_owned(t) {
                continue;
            }
            dc.owned += 1;
            let Built::Facility(id) = built[t as usize] else {
                continue;
            };
            let Some(f) = c.facility(id) else {
                continue;
            };
            // 建筑升级: a defence building has more posts per level.
            let jobs = if f.kind == FacilityKind::Defense {
                crate::mech::layout::graded(cy, t, f.jobs)
            } else {
                f.jobs
            };
            fac.push(FacilityCalc {
                tile: t,
                facility: id.to_string(),
                jobs,
                workers: jobs,
                ..Default::default()
            });
            if let Some(p) = &f.profession {
                *dc.workers.entry(p.clone()).or_insert(0) += jobs;
            }
        }
        dc.militia = c
            .professions
            .iter()
            .filter(|p| p.defends)
            .filter_map(|p| dc.workers.get(&p.id))
            .sum();
        out.districts.push(dc);
    }

    // 2. Power: HQ plus generators, shared by every facility that needs it.
    let mut supply = b.hq_power;
    let mut demand = 0;
    for f in &fac {
        let def = c.facility(&f.facility).unwrap();
        supply += crate::mech::layout::graded(cy, f.tile, def.supply * f.workers);
        if def.power > 0 && (f.workers > 0 || def.jobs == 0) {
            demand += def.power;
        }
    }
    out.power_supply = supply;
    out.power_demand = demand;
    out.power_bp = if demand <= supply || demand == 0 {
        10_000
    } else {
        (supply as i64 * 10_000 / demand as i64) as i32
    };

    // 3. Output.
    let curve = crate::mech::cost::of(cy);
    let specialty: BTreeMap<u16, Vec<crate::mech::reactions::Line>> = cy
        .districts()
        .map(|d| (d.id, crate::mech::reactions::stacks(cy, d.id)))
        .collect();
    for f in fac.iter_mut() {
        let def = c.facility(&f.facility).unwrap();
        let d = cy.district(cy.district_of(f.tile).unwrap());
        f.powered = def.power == 0 || out.power_bp >= 10_000;
        for (k, per) in &def.output {
            let mut v: i64 = *per as i64 * f.workers as i64 * 10_000;
            if def.power > 0 {
                v = v * out.power_bp as i64 / 10_000;
            }
            let mut bonus: i64 = 0;
            if d.contiguous {
                bonus += b.contiguity_output_bp as i64;
            }
            bonus += crate::mech::reactions::output_bp(&specialty[&d.id], def) as i64;
            // 邻格联动: what stands on the four sides.
            bonus += crate::mech::reactions::links_with(cy, f.tile, def, near)
                .iter()
                .map(|l| l.output_bp as i64)
                .sum::<i64>();
            // 建筑升级: each level above the first.
            bonus += crate::mech::layout::grade_bp(cy, f.tile);
            // 旧址对口: the plot under it used to be this very kind of building.
            bonus += crate::mech::reactions::plot_bp(cy, f.tile, def) as i64;
            // 本街区: what is given to the whole district (a market).
            let res = Res::named(k).into_iter();
            for s in
                res.flat_map(|r| crate::mech::reactions::district_output(cy, d.id, &f.facility, r))
            {
                bonus += match s.from {
                    Some(from) if s.by_level => crate::mech::layout::graded(cy, from, s.bp),
                    _ => s.bp,
                } as i64;
            }
            v = v * (10_000 + bonus).max(0) / 10_000;
            // 收入按环成倍涨（#197）：越深的格子上的建筑产出越多。
            let level = crate::mech::pressure::attack_level(cy, f.tile);
            if let Some(bp) = crate::mech::cost::by_index(&curve.output_level_bp, level) {
                v = v * bp / 10_000;
            }
            f.output.insert(k.clone(), v);
            out.income[key_idx(k)] += v;
        }
    }
    // Rifts.
    for (i, t) in cy.tiles() {
        if t.rift.is_none() {
            continue;
        }
        if let (true, Some(r)) = (cy.is_owned(i), &t.rift) {
            out.rift += b.rift_yield[r.dial.idx()];
        }
    }
    out.income[Res::with(ResRole::Rift).idx()] += out.rift * 10_000;
    // 据点（方向丙）：上次离开时按外壳里的家具数出来的每小时入账（睡着的小地图的 `Frozen::yields`）。
    for (_, nap) in cy.asleep.iter() {
        for (r, n) in nap.summary.yields.nonzero() {
            out.income[r.idx()] += n * 10_000;
        }
    }

    for dc in out.districts.iter_mut() {
        dc.specialty = specialty.get(&dc.id).cloned().unwrap_or_default();
    }
    out.facilities = fac;
    out
}

/// The hour's step on its own (tests).
pub fn hourly(state: &mut GameState) {
    settle(state);
}

/// 时钟：整点（`registry::BEATS`）。整点永远有
/// 下一次，所以时钟总能找到下一刻。
pub const SETTLE: crate::mech::wiring::Beat = crate::mech::wiring::Beat {
    name: "settle",
    next: |_, f, t| {
        let every = f.pace.hour_secs();
        let next = (t - f.paused_secs).div_euclid(every) + 1;
        Some(next * every + f.paused_secs)
    },
    due: |_, f, t| f.hour_due(t),
    pause: None,
    step: |state, f, t| {
        if f.hour_due(t) {
            settle(state);
        }
    },
};

/// 整点：裂隙、驻守经验走一步（资源产出由账本按速率连续累积，
/// `mech::ledger`，不在这里付）。
pub fn settle(state: &mut GameState) {
    let calc = calc(state);
    hour_step(state, &calc);
}

/// The hour's step: rifts, garrison experience.
fn hour_step(state: &mut GameState, _calc: &EconCalc) {
    // Rifts: dial decides crystals and residents.
    for i in 0..board::tiles() {
        let owned = state.cycle.is_owned(i as Cell);
        let Some(r) = state.cycle.tile_mut(i as Cell).rift.as_mut() else {
            continue;
        };
        if !owned {
            continue;
        }
        if r.dial == Dial::Mine {
            r.residents = (r.residents - 1).max(0);
        }
    }

    // Garrison experience.
    let rift_garrisons: Vec<u32> = state
        .cycle
        .garrisons()
        .filter(|&(_, tile)| state.cycle.tile(tile).terrain == Terrain::Rift)
        .map(|(o, _)| o.id.0)
        .collect();
    for id in rift_garrisons {
        crate::mech::bus::emit(
            state,
            crate::data::event::Event::new(crate::data::event::EventKind::RiftGarrisonHour)
                .on(id)
                .n(1),
        );
    }
}

/// Militia strength of the district a tile belongs to.
pub fn militia_of(calc: &EconCalc, district: Option<u16>) -> i32 {
    district
        .and_then(|d| calc.districts.iter().find(|x| x.id == d))
        .map(|x| x.militia)
        .unwrap_or(0)
}

/// 仓库上限（#197）：见 [`Cycle::storage_cap`](crate::mech::state::Cycle::storage_cap)。
pub fn storage_cap(cy: &crate::mech::state::Cycle) -> crate::data::Resources {
    cy.storage_cap()
}
