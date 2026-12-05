//! Management: residents live in housing, fill facility jobs by the district's priority, become
//! professions, accumulate talent, and grow candidates. Trust drives talent and migration.
//! Outputs are written per hour. Resources settle every `econ_interval` of the map's pace
//! (`mech::pace`), a share of the hour each time with the remainder carried, so an hour adds up to
//! the hourly amount exactly; trust, talent, growth, migration and rifts step once per hour of the
//! pace (`Pace::hour_secs`). On a random map both are the one hourly settlement.

use crate::data::board;
use crate::data::refs::RefKind;
use crate::data::sentence::Switch;
use crate::data::{balance, content, FacilityKind, Res, ResRole};
use crate::mech::operative::{self, Origin};
use crate::mech::query::Built;
use crate::mech::state::{Candidate, Dial, EventKind, GameState, SpecialKind, Terrain};
use crate::mech::wiring::ActResult;
use crate::{l10n, t, txt};
use serde::Serialize;
use std::collections::BTreeMap;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::SetPolicy { district, policy } => set_policy(state, *district, policy.as_deref()),
        Command::SetPriority { district, priority } => set_priority(state, *district, priority),
        _ => return None,
    })
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct FacilityCalc {
    pub tile: u16,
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
    pub housing: i32,
    /// Housing including homes on alert tiles.
    pub shelter: i32,
    pub unhoused: i32,
    pub employed: i32,
    pub jobs: BTreeMap<String, i32>,
    pub workers: BTreeMap<String, i32>,
    pub militia: i32,
    pub volunteers: i32,
    pub trust_target: i32,
    /// What makes up the trust target, line by line; the view renders the text.
    pub trust_factors: Vec<TrustFactor>,
    /// 街区专精 (`mech::reactions`: the origin tags stacked in the district).
    #[serde(skip)]
    pub specialty: Vec<crate::mech::reactions::Line>,
    /// Talent gained per hour x100, per profession.
    pub talent_rate: BTreeMap<String, i32>,
    /// Residents gained per hour x10000 (0 when housing is full).
    pub growth_rate: i32,
    pub training_bp: i32,
}

/// One line of a district's trust target (`DistrictCalc::trust_factors`).
#[derive(Clone, Copy, Debug, Serialize)]
pub struct TrustFactor {
    /// Catalog key of its label.
    pub key: &'static str,
    pub trust: i32,
    /// What the label names when it is a thing of its own (告急 is the glossary's word `alert`):
    /// the view marks the label as a mention of it (docs/ref-contract.md).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mentions: Option<(RefKind, &'static str)>,
}

impl TrustFactor {
    fn new(key: &'static str, trust: i32) -> Self {
        TrustFactor {
            key,
            trust,
            mentions: None,
        }
    }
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
/// building upgrade table), each tile (marks, terrain, whether it holds any wardenship, its plot,
/// rift dial, special, staff, which district it is in, and the building in use with its level and
/// pin), each district (residents, trust, priority, policy, instructors, whether contiguous and
/// formal), and the garrisons' traits and equipment. Content and balance are fixed once loaded.
/// What changes all the time and the economy does not read (wounds, squads on the road,
/// resources, how much wardenship) is left out: that is what makes reuse pay. Written by hand,
/// field by field: building it has to cost far less than working the economy out.
fn reads(cy: &crate::mech::state::Cycle, out: &mut Vec<u8>) {
    use crate::kernel::entity::{EntityId, Place, TILE_BASE};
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
    for (i, t) in cy.tiles() {
        n(out, i as i64);
        if let Some(e) = cy.entities.get(EntityId(TILE_BASE + i as u32)) {
            s(out, &e.def);
            all(out, &e.tags);
            place(out, e.at);
        }
        n(out, t.marks.bits() as i64);
        n(out, t.terrain as i64);
        n(out, (t.warden > 0) as i64);
        n(out, t.natives as i64);
        n(out, t.rift.as_ref().map_or(-1, |r| r.dial as i64));
        n(out, t.special.map_or(-1, |k| k as i64));
        n(out, t.special_done as i64);
        n(out, t.level.map_or(-1, |l| l as i64));
        os(out, t.former.as_deref());
        n(out, t.staff as i64);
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
        n(out, d.trust as i64);
        n(out, d.population as i64);
        all(out, &d.priority);
        os(out, d.policy.as_deref());
        n(out, d.instructors.len() as i64);
        for (k, v) in &d.instructors {
            s(out, k);
            n(out, *v as i64);
        }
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
    let facility_on = |t: u16| built[t as usize].facility();
    // Which building works on each tile, for the reaction rows read many times per tile below.
    let working = crate::mech::reactions::working(cy);
    let near = |t: u16| working.get(t as usize).copied().flatten();

    // 1. Jobs and workers per district, filled by profession priority, facilities in tile order.
    let mut fac: Vec<FacilityCalc> = Vec::new();
    for d in cy.districts() {
        let mut dc = DistrictCalc {
            id: d.id,
            ..Default::default()
        };
        let mut tiles_by_prof: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for t in cy.district_tiles(d.id) {
            if !cy.is_owned(t) {
                continue;
            }
            dc.owned += 1;
            let here = built[t as usize];
            if here == Built::Housing {
                dc.shelter += b.housing_capacity;
            }
            if cy.is_alert(t) {
                continue;
            }
            match here {
                Built::Housing => dc.housing += b.housing_capacity,
                Built::Facility(id) => {
                    if let Some(f) = c.facility(id) {
                        let fi = fac.len();
                        // A scripted building's own staff fill its jobs first.
                        // 建筑升级: a defence building has more posts per level.
                        let jobs = if f.kind == FacilityKind::Defense {
                            crate::mech::layout::graded(cy, t, f.jobs)
                        } else {
                            f.jobs
                        };
                        let staff = cy.tile(t).staff.clamp(0, jobs);
                        fac.push(FacilityCalc {
                            tile: t,
                            facility: id.to_string(),
                            jobs,
                            workers: staff,
                            ..Default::default()
                        });
                        if let Some(p) = &f.profession {
                            *dc.jobs.entry(p.clone()).or_insert(0) += jobs;
                            if staff > 0 {
                                *dc.workers.entry(p.clone()).or_insert(0) += staff;
                            }
                            tiles_by_prof.entry(p.clone()).or_default().push(fi);
                        }
                    }
                }
                Built::Empty => {}
            }
        }
        let mut free = d.population;
        for p in &d.priority {
            for &fi in tiles_by_prof.get(p).map(|v| v.as_slice()).unwrap_or(&[]) {
                let n = free.min(fac[fi].jobs - fac[fi].workers);
                fac[fi].workers += n;
                free -= n;
                *dc.workers.entry(p.clone()).or_insert(0) += n;
            }
        }
        dc.employed = d.population - free;
        dc.unhoused = (d.population - dc.housing).max(0);
        // Housed residents who trust you turn out as volunteers when the tide comes.
        let housed = d.population.min(dc.housing);
        dc.volunteers = (housed * d.trust / b.volunteer_div.max(1)).min(b.volunteer_cap);
        let defending: i32 = c
            .professions
            .iter()
            .filter(|p| p.defends)
            .filter_map(|p| dc.workers.get(&p.id))
            .sum();
        dc.militia = defending + dc.volunteers;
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
            // 本街区: what is given to the whole district (a market, the district's policy).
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
        if let (true, false, Some(r)) = (cy.is_owned(i), cy.is_alert(i), &t.rift) {
            out.rift += b.rift_yield[r.dial.idx()];
        }
    }
    out.income[Res::with(ResRole::Rift).idx()] += out.rift * 10_000;

    // 4. Trust targets and talent rates.
    for dc in out.districts.iter_mut() {
        let d = cy.district(dc.id);
        if dc.owned == 0 {
            dc.trust_target = d.trust;
            continue;
        }
        let cohabit = crate::mech::reactions::district_switch(cy, d.id, Switch::Cohabit);
        let mut factors = vec![TrustFactor::new("trust.base", b.trust_base)];
        let mut service = 0;
        let mut rift_adj = 0;
        let mut landmark = false;
        for t in cy.district_tiles(d.id) {
            if !cy.is_owned(t) {
                continue;
            }
            for n in board::neighbors(t) {
                let nt = cy.tile(n);
                if cy.is_owned(n) && nt.special == Some(SpecialKind::Landmark) {
                    landmark = true;
                }
            }
            if cy.is_alert(t) {
                continue;
            }
            // 邻格给来的：反应表里读类别标签的相邻行（住宅读四边给来的标签）。
            for n in crate::mech::reactions::trust_around_with(cy, t, near) {
                service += if n.by_level {
                    crate::mech::layout::graded(cy, n.from, n.trust)
                } else {
                    n.trust
                };
            }
            if built[t as usize] != Built::Housing {
                continue;
            }
            for n in board::neighbors(t) {
                let (nt, held) = cy.plot(n);
                if !held || nt.warden <= 0 {
                    continue;
                }
                if nt.terrain == Terrain::Rift {
                    rift_adj += if cohabit {
                        b.trust_rift_cohabit
                    } else {
                        b.trust_rift_adjacent
                    };
                }
            }
        }
        if service != 0 {
            factors.push(TrustFactor::new(
                "trust.service",
                service.clamp(-b.trust_service_cap, b.trust_service_cap),
            ));
        }
        if rift_adj != 0 {
            factors.push(TrustFactor::new(
                "trust.rift",
                rift_adj.clamp(b.trust_rift_range[0], b.trust_rift_range[1]),
            ));
        }
        if landmark {
            factors.push(TrustFactor::new("trust.landmark", b.trust_landmark));
        }
        if d.contiguous {
            factors.push(TrustFactor::new("trust.contiguous", b.contiguity_trust));
        }
        if dc.unhoused > 0 {
            factors.push(TrustFactor::new(
                "trust.unhoused",
                -(dc.unhoused / b.trust_unhoused_per).clamp(1, b.trust_unhoused_cap),
            ));
        }
        let alerts = cy.district_tiles(d.id).filter(|t| cy.is_alert(*t)).count() as i32;
        if alerts > 0 {
            factors.push(TrustFactor {
                mentions: Some((RefKind::Word, "alert")),
                ..TrustFactor::new("trust.alerts", b.trust_per_alert * alerts)
            });
        }
        let needs_power = cy.district_tiles(d.id).any(|t| {
            cy.is_owned(t)
                && cy
                    .facility_on(t)
                    .and_then(|f| c.facility(f))
                    .is_some_and(|f| f.power > 0)
        });
        if out.power_bp < 10_000 && needs_power {
            factors.push(TrustFactor::new("trust.blackout", b.trust_blackout));
        }
        let talker = cy.garrisons().any(|(o, tile)| {
            cy.district_of(tile) == Some(d.id)
                && operative::has_map_effect(o, cy.equipment(o), |m| *m == Switch::TrustGarrison)
        });
        if talker {
            factors.push(TrustFactor::new("trust.garrison", b.trust_garrison));
        }
        dc.specialty = specialty.get(&d.id).cloned().unwrap_or_default();
        let special = crate::mech::reactions::trust(&dc.specialty);
        if special > 0 {
            factors.push(TrustFactor::new("trust.specialty", special));
        }
        dc.trust_target = factors.iter().map(|f| f.trust).sum::<i32>().clamp(0, 100);
        dc.trust_factors = factors;

        // Talent: workers x trust x (training + instructors + policy).
        let training: i32 = cy
            .district_tiles(d.id)
            .filter_map(|t| {
                let (tt, held) = cy.plot(t);
                if !held || tt.warden <= 0 {
                    return None;
                }
                let f = c.facility(facility_on(t)?)?;
                let staffed = fac
                    .iter()
                    .any(|x| x.tile == t && (x.workers > 0 || x.jobs == 0));
                (f.talent_bp > 0 && staffed)
                    .then(|| crate::mech::layout::graded(cy, t, f.talent_bp))
            })
            .sum();
        dc.training_bp = training;
        let talent_bp = crate::mech::reactions::district_talent_bp(cy, d.id);
        let trust_bp = b.trust_growth_base_bp + d.trust * b.trust_growth_per_bp;
        if d.population < dc.housing {
            let homes = (dc.housing / b.housing_capacity.max(1)) as i64;
            dc.growth_rate = (homes * b.growth_bp as i64 * trust_bp as i64 / 10_000) as i32;
        }
        for (p, w) in &dc.workers {
            if *w <= 0 {
                continue;
            }
            let inst = d.instructors.get(p).copied().unwrap_or(0);
            let mods = 10_000 + training + inst * b.instructor_talent_bp + talent_bp;
            let rate =
                (*w as i64 * 100 * trust_bp as i64 / 10_000 * mods.max(0) as i64 / 10_000) as i32;
            dc.talent_rate.insert(p.clone(), rate);
        }
    }
    out.facilities = fac;
    out
}

/// A whole settlement with the hour's step (on a random map, the hourly settlement).
pub fn hourly(state: &mut GameState) {
    settle(state, true);
}

/// 时钟：结算，资源每个结算间隔一次，其余每小时一次（`registry::BEATS`）。结算的时间格永远有
/// 下一次，所以时钟总能找到下一刻。
pub const SETTLE: crate::mech::wiring::Beat = crate::mech::wiring::Beat {
    name: "settle",
    next: |_, f, t| {
        let every = f.pace.econ_interval;
        let next = (t - f.paused_secs).div_euclid(every) + 1;
        Some(next * every + f.paused_secs)
    },
    due: |_, f, t| settle_due(f, t),
    pause: None,
    step: |state, f, t| {
        if settle_due(f, t) {
            settle(state, f.hour_due(t));
        }
    },
};

fn settle_due(f: &crate::mech::wiring::Frame, t: i64) -> bool {
    (t - f.paused_secs) % f.pace.econ_interval == 0
}

/// One economy settlement: this interval's share of the hourly income (with fractional carry,
/// capped by storage), then, when `hour` is set, the hour's step for everything else.
pub fn settle(state: &mut GameState, hour: bool) {
    let calc = calc(state);
    let per_hour = crate::mech::pace::of(&state.cycle).settles_per_hour();
    let whole = pay(&mut state.cycle.carry, &calc.income, per_hour);
    let mut income = crate::data::Resources::default();
    for r in Res::all() {
        income[r] += whole[r.idx()];
    }
    state.gain_traced(&income, false, Vec::new());
    if hour {
        hour_step(state, &calc);
    }
}

/// One settlement's whole resources out of an hourly income (x10000), `per_hour` settlements to
/// the hour. The carry is in 1/10000 of a resource times `per_hour`, so each settlement adds the
/// full hourly rate and an hour's settlements together pay out exactly the hourly amount.
pub fn pay(carry: &mut [i64], income: &[i64], per_hour: i64) -> Vec<i64> {
    let unit = 10_000 * per_hour.max(1);
    let mut out = vec![0; income.len()];
    for k in 0..income.len() {
        let total = carry[k] + income[k];
        out[k] = total / unit;
        carry[k] = total % unit;
    }
    out
}

/// Talent (x100) a district's profession needs for one candidate.
pub fn talent_threshold() -> i32 {
    balance().talent_per_candidate * 100
}

/// Otherworld talent (x100) a rift needs for one candidate.
pub fn rift_talent_threshold() -> i32 {
    balance().otherworld_talent_per_candidate * 100
}

/// 人才进度: how far `have` talent (x100) is toward the next candidate, in percent, and the hours
/// left at `rate` (x100 per hour; none when it does not grow).
pub fn talent_progress(have: i32, rate: i32) -> (i32, Option<i32>) {
    let threshold = talent_threshold();
    (
        have * 100 / threshold.max(1),
        (rate > 0).then(|| (threshold - have + rate - 1) / rate),
    )
}

/// A rift's otherworld talent toward its next candidate, in percent.
pub fn rift_talent_pct(talent: i32) -> i32 {
    talent * 100 / rift_talent_threshold().max(1)
}

/// 定制: are there enough workers of `profession` in the district to raise one (the profession
/// itself, and for a mixed class the other profession too)?
pub fn customize_enough(dc: &DistrictCalc, profession: &str) -> bool {
    dc.workers.get(profession).copied().unwrap_or(0) >= balance().customize_base
}

/// Whether this cycle's map lets a district choose the policy (a fixed map may name a few,
/// `MapDef::policies`; otherwise every policy is offered).
pub fn policy_offered(state: &GameState, policy: &str) -> bool {
    state
        .cycle
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .is_none_or(|m| m.policies.is_empty() || m.policies.iter().any(|p| p == policy))
}

/// The trust a formal district needs before it may choose a policy: the fixed map's own, or
/// `balance.json`'s `trust_policy`.
pub fn trust_policy(state: &GameState) -> i32 {
    state
        .cycle
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .and_then(|m| m.trust_policy)
        .unwrap_or(balance().trust_policy)
}

/// Is a district's policy slot open: a formal district of ours with the trust for it (a 边街 or a
/// district not yet entered never has it open).
pub fn policy_open(state: &GameState, district: u16) -> bool {
    let cy = &state.cycle;
    let d = cy.district(district);
    d.trust >= trust_policy(state)
        && d.formal
        && crate::mech::world::district_owned(cy, district) > 0
}

/// The hour's step: trust, talent and candidates, growth, migration, rifts, garrison experience.
fn hour_step(state: &mut GameState, calc: &EconCalc) {
    let c = content();
    let b = balance();

    // Trust drifts toward its target.
    for dc in &calc.districts {
        if dc.owned == 0 {
            continue;
        }
        let d = state.cycle.district_mut(dc.id);
        let diff = dc.trust_target - d.trust;
        let step = if diff.abs() > b.trust_drift_fast_over {
            b.trust_drift_fast_step
        } else {
            1
        };
        d.trust += diff.signum() * step.min(diff.abs());
        let trust = d.trust;
        if trust > state.cycle.stats.best_trust {
            state.cycle.stats.best_trust = trust;
        }
    }

    // Talent and candidates (a fixed map may have none: its candidates are scripted).
    let threshold = talent_threshold();
    let talent = state
        .cycle
        .map
        .as_deref()
        .and_then(|m| c.map(m))
        .is_none_or(|m| m.talent);
    // 边街 raise nobody (`mech::zoning`).
    let formal: Vec<bool> = calc
        .districts
        .iter()
        .map(|dc| state.cycle.district(dc.id).formal)
        .collect();
    for (_, dc) in calc
        .districts
        .iter()
        .enumerate()
        .filter(|(k, _)| talent && formal[*k])
    {
        for (p, rate) in &dc.talent_rate {
            let did = dc.id as usize;
            let v = state
                .cycle
                .district_mut(did as u16)
                .talent
                .entry(p.clone())
                .or_insert(0);
            *v += rate;
            if *v >= threshold {
                *v -= threshold;
                let class = mixed_or_plain(state, dc, p);
                spawn_city_candidate(state, did as u16, p, &class);
            }
        }
    }

    // Growth: free housing fills over time, faster where residents trust you. People with no
    // home at all drift away.
    for dc in &calc.districts {
        let d = state.cycle.district_mut(dc.id);
        let homeless = d.population - dc.shelter;
        if b.homeless_leave_bp > 0 && homeless > 0 && dc.owned > 0 {
            let leave = (homeless * b.homeless_leave_bp / 10_000).max(1);
            d.population -= leave;
        }
        if dc.growth_rate <= 0 {
            d.growth = 0;
            continue;
        }
        d.growth += dc.growth_rate;
        let born = (d.growth / 10_000).min(dc.housing - d.population);
        d.growth %= 10_000;
        d.population += born.max(0);
    }

    // Migration: one resident per hour from the least to the most trusted district with room.
    let mut best: Option<(usize, usize, i32)> = None;
    for a in &calc.districts {
        if a.owned == 0 || state.cycle.district(a.id).population <= 0 {
            continue;
        }
        for h in &calc.districts {
            if h.owned == 0 || h.id == a.id {
                continue;
            }
            let room = h.housing - state.cycle.district(h.id).population;
            let diff = state.cycle.district(h.id).trust - state.cycle.district(a.id).trust;
            if room > 0
                && diff >= balance().migrate_trust_gap
                && best.is_none_or(|(_, _, bd)| diff > bd)
            {
                best = Some((a.id as usize, h.id as usize, diff));
            }
        }
    }
    if let Some((from, to, _)) = best {
        state.cycle.district_mut(from as u16).population -= 1;
        state.cycle.district_mut(to as u16).population += 1;
    }

    // Rifts: dial decides crystals, residents and otherworld talent.
    let ow_threshold = rift_talent_threshold();
    for i in 0..board::tiles() {
        let (owned, alert) = (
            state.cycle.is_owned(i as u16),
            state.cycle.is_alert(i as u16),
        );
        let Some(r) = state.cycle.tile_mut(i as u16).rift.as_mut() else {
            continue;
        };
        if !owned || alert {
            continue;
        }
        match r.dial {
            Dial::Mine => r.residents = (r.residents - 1).max(0),
            Dial::Balance => r.talent += r.residents * 100,
            Dial::Seal => {}
        }
        if r.talent >= ow_threshold {
            r.talent -= ow_threshold;
            let kind = r.kind.clone();
            spawn_rift_candidate(state, i as u16, &kind);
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
    let _ = c;
}

fn mixed_or_plain(state: &mut GameState, dc: &DistrictCalc, p: &str) -> String {
    let c = content();
    let plain = c
        .profession(p)
        .map(|x| x.class.clone())
        .unwrap_or_else(|| crate::data::start::start().fallback_class.clone());
    for m in &c.mixed {
        let other = if m.a == p {
            &m.b
        } else if m.b == p {
            &m.a
        } else {
            continue;
        };
        if dc.workers.get(other).copied().unwrap_or(0) >= balance().mixed_workers_min
            && state.rng.chance_bp(balance().mixed_chance_bp)
        {
            return m.class.clone();
        }
    }
    plain
}

pub fn spawn_city_candidate(state: &mut GameState, district: u16, prof: &str, class: &str) {
    spawn_city_candidate_with(state, district, prof, class, None, 0, false);
}

/// A city candidate, optionally customised: `lock` takes the first trait slot, rarity is at
/// least `min_rarity`, and `custom` marks the source as raised on purpose.
pub fn spawn_city_candidate_with(
    state: &mut GameState,
    district: u16,
    prof: &str,
    class: &str,
    lock: Option<&str>,
    min_rarity: u8,
    custom: bool,
) {
    let c = content();
    let d = state.cycle.district(district).clone();
    let policy_trait = d
        .policy
        .as_deref()
        .and_then(|p| c.policy(p))
        .and_then(|p| p.recruit_trait.clone());
    let id = state.alloc_id();
    let key = if custom {
        "origin.city_custom"
    } else {
        "origin.city"
    };
    // 旧人重逢: a street candidate (not one raised on purpose) may be someone left behind.
    let face = if custom { None } else { old_face(state) };
    let rolled_mark = face
        .as_ref()
        .filter(|f| !f.grown)
        .and_then(|f| f.mark.clone());
    let origin = Origin {
        label: txt!(
            key,
            district = d.mention(),
            profession = l10n::name("profession", prof)
        ),
        district: Some(district),
        profession: Some(prof),
        flavor_trait: Some(&d.flavor),
        policy_trait: policy_trait.as_deref(),
        rarity_bonus_bp: (d.trust - balance().recruit_trust_from).max(0)
            * balance().recruit_trust_rarity_bp,
        min_rarity: face.as_ref().map_or(min_rarity, |f| f.rarity),
        lock_trait: rolled_mark.as_deref().or(lock),
    };
    let class = face.as_ref().map_or(class, |f| f.def.as_str());
    let mut op = operative::generate(&mut state.rng, id, class, &origin);
    if let Some(f) = &face {
        operative::reunite(&mut op, f);
    }
    let label = if face.is_some() {
        txt!("origin.old_face")
    } else {
        origin.label.clone()
    };
    let cid = push_candidate(state, op, label);
    if face.is_some() {
        if let Some(c) = state.cycle.candidates.iter_mut().find(|c| c.id == cid) {
            c.familiar = true;
        }
    }
}

/// 旧人重逢池: with `balance.old_face_bp`, someone from `Org::old_faces` (taken off the list).
/// No roll while the list is empty, so a first cycle rolls as it always did.
fn old_face(state: &mut GameState) -> Option<crate::mech::state::OldFace> {
    // Only those noted in an earlier cycle: nobody dismissed today is back today.
    let now = state.cycle.number;
    let ready: Vec<usize> = (0..state.org.old_faces.len())
        .filter(|i| state.org.old_faces[*i].cycle < now)
        .collect();
    if ready.is_empty() || !state.rng.chance_bp(balance().old_face_bp) {
        return None;
    }
    let i = ready[state.rng.below(ready.len() as u32) as usize];
    let f = state.org.old_faces.remove(i);
    content().classes.contains_key(&f.def).then_some(f)
}

pub fn spawn_rift_candidate(state: &mut GameState, tile: u16, kind: &str) {
    let c = content();
    let Some(k) = c.rift_kind(kind) else { return };
    let id = state.alloc_id();
    let origin = Origin {
        label: txt!(
            "origin.rift",
            rift = l10n::name("rift", kind),
            tile = board::mention(tile),
            resident = l10n::Text::new(&format!("rift.{kind}.resident"))
        ),
        district: None,
        profession: None,
        flavor_trait: None,
        policy_trait: None,
        rarity_bonus_bp: balance().rift_recruit_rarity_bp,
        min_rarity: 0,
        lock_trait: None,
    };
    let op = operative::generate(&mut state.rng, id, &k.class, &origin);
    push_candidate(state, op, origin.label.clone());
}

pub fn push_candidate(
    state: &mut GameState,
    op: crate::mech::state::Operative,
    source: l10n::Text,
) -> u32 {
    let cid = state.alloc_id();
    let name = op.persona().name.clone();
    let class = l10n::name("class", op.class());
    let rarity = operative::RARITY_NAMES[op.persona().rarity as usize];
    let entity = op.id;
    state.cycle.admit(op);
    state.cycle.candidates.push(Candidate {
        id: cid,
        entity,
        source: source.clone(),
        arrived: state.time,
        free: false,
        joins: false,
        familiar: false,
    });
    state.cycle.stats.candidates += 1;
    state.event(
        EventKind::Candidate,
        txt!(
            "event.candidate",
            rarity = rarity,
            name = name,
            class = class,
            source = source.clone()
        ),
        None,
        None,
        None,
    );
    cid
}

/// Militia strength of the district a tile belongs to.
pub fn militia_of(calc: &EconCalc, district: Option<u16>) -> i32 {
    district
        .and_then(|d| calc.districts.iter().find(|x| x.id == d))
        .map(|x| x.militia)
        .unwrap_or(0)
}

/// Read-only check shared by the command and the view's policy list.
pub fn policy_check(state: &GameState, district: u16, policy: Option<&str>) -> ActResult {
    let c = content();
    let d = state
        .cycle
        .district_opt(district)
        .ok_or_else(|| t!("err.no_district"))?;
    if let Some(p) = policy {
        if !d.formal {
            return Err(t!("err.zoning_informal"));
        }
        if d.trust < trust_policy(state) {
            return Err(t!("err.policy_trust", n = trust_policy(state)));
        }
        c.policy(p).ok_or_else(|| t!("err.no_policy"))?;
        if !policy_offered(state, p) {
            return Err(t!("err.policy_not_here"));
        }
        if c.def(p)
            .is_some_and(|d| crate::mech::reactions::opens(d, Switch::Cohabit))
        {
            let near_rift = state.cycle.district_tiles(d.id).any(|t| {
                board::neighbors(t).any(|n| {
                    let nt = state.cycle.tile(n);
                    state.cycle.is_owned(n) && nt.terrain == Terrain::Rift
                })
            });
            if !near_rift {
                return Err(t!("err.policy_needs_rift"));
            }
        }
    }
    Ok(())
}

pub fn set_policy(state: &mut GameState, district: u16, policy: Option<&str>) -> ActResult {
    policy_check(state, district, policy)?;
    state.cycle.district_mut(district).policy = policy.map(|s| s.to_string());
    Ok(())
}

pub fn set_priority(state: &mut GameState, district: u16, priority: &[String]) -> ActResult {
    let c = content();
    let d = state
        .cycle
        .district_mut_opt(district)
        .ok_or_else(|| t!("err.no_district"))?;
    let mut p: Vec<String> = priority
        .iter()
        .filter(|x| c.profession(x).is_some())
        .cloned()
        .collect();
    for prof in &c.professions {
        if !p.contains(&prof.id) {
            p.push(prof.id.clone());
        }
    }
    d.priority = p;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settling a share of the hour many times adds up to the hourly amount exactly, remainders
    /// included, and one settlement per hour is the old hourly settlement.
    #[test]
    fn short_settlements_add_up_to_the_hour() {
        let income = [37_000, 12_345, 9_999, 250_001, 4_321];
        for per_hour in [1, 6, 720] {
            let n = income.len();
            let (mut carry, mut hourly) = (vec![0; n], vec![0; n]);
            let (mut sum, mut want) = (vec![0; n], vec![0; n]);
            for _ in 0..5 {
                let w = pay(&mut hourly, &income, 1);
                for k in 0..n {
                    want[k] += w[k];
                }
                for _ in 0..per_hour {
                    let got = pay(&mut carry, &income, per_hour);
                    for k in 0..n {
                        sum[k] += got[k];
                    }
                }
                assert_eq!(sum, want, "{per_hour} settlements an hour");
            }
        }
    }
}

/// 仓库上限（#197）：见 [`Cycle::storage_cap`](crate::mech::state::Cycle::storage_cap)。
pub fn storage_cap(cy: &crate::mech::state::Cycle) -> crate::data::Resources {
    cy.storage_cap()
}
