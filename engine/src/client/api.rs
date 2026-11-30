//! The engine's whole surface for clients: JSON strings in, JSON strings out. Both the wasm
//! bindings and (later) UniFFI wrap this one type, so web and iOS can't drift apart.

use crate::client::view::{self, TideView};
use crate::data::board;
use crate::data::{balance, Res, ResRole, Resources};
use crate::kernel::save;
use crate::l10n::Text;
use crate::mech::battle::{self, BattleReport};
use crate::mech::commands::{self, Command};
use crate::mech::economy;
use crate::mech::field::{self, Ask};
use crate::mech::query::Post;
use crate::mech::sim;
use crate::mech::state::{GameState, Phase, TideEntry};
use crate::mech::world;
use crate::t;
use serde::Serialize;

struct TideCache {
    key: (u64, u32, i64),
    entries: Vec<TideEntry>,
}

struct LapsCache {
    key: (u64, u32, i64, u32),
    laps: std::collections::BTreeMap<u32, LapsPreview>,
}

pub struct Engine {
    pub state: GameState,
    tide: Option<TideCache>,
    laps: Option<LapsCache>,
}

#[derive(Serialize)]
struct Ack<'a> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shape: Option<&'a str>,
}

#[derive(Serialize, Clone, PartialEq)]
pub struct Metrics {
    pub resources: Resources,
    pub income: Vec<i64>,
    pub power: (i32, i32),
    pub border: usize,
    pub alerts: usize,
    pub claimable: usize,
    pub held: usize,
    pub lost: usize,
    pub lost_tiles: Vec<u16>,
    pub trust_targets: Vec<(Text, i32)>,
    pub unhoused: i32,
    pub housing: i32,
    pub talent_rate: i32,
    pub self_sufficient: bool,
    pub roster: usize,
    pub population: i32,
    pub candidates: usize,
}

/// One row of a red→green preview. `better` is the engine's verdict so the client only colours.
#[derive(Serialize)]
pub struct Delta {
    pub label: String,
    pub before: String,
    pub after: String,
    pub better: bool,
}

#[derive(Serialize)]
pub struct DryRun {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub irreversible: bool,
    pub deltas: Vec<Delta>,
    pub tide_before: Vec<TideView>,
    pub tide_after: Vec<TideView>,
}

#[derive(Serialize)]
pub struct GarrisonOption {
    pub op: Option<u32>,
    pub name: String,
    pub icon: String,
    pub current: bool,
    pub busy: Option<String>,
    pub held: bool,
    pub lost_wave: Option<u8>,
    pub total_waves: u8,
    pub rounds: u32,
    pub hp_left_pct: i32,
    pub warden_gain: i32,
}

#[derive(Serialize)]
pub struct RouteStep {
    pub tile: u16,
    pub label: String,
    pub fought: bool,
    pub outcome: Option<battle::Outcome>,
    pub rounds: u32,
    /// The party's health after this tile, percent (整圈连算: wounds carry on); absent for the
    /// tiles the squad never reaches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hp_pct: Option<i32>,
    /// How many of the party are down after this tile.
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub down: u32,
    /// A medical building of ours healed the party here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub healed: bool,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

/// How a whole lap ends, in one word (整圈连算的总评).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Walked to the end, everyone standing.
    Clear,
    /// Walked to the end, but somebody went down on the way.
    Losses,
    /// Turned back in front of a fight it would not win even at full health.
    Wall,
    /// Turned back in front of a fight it would win at full health: wounds stopped it.
    LowHp,
    /// A hard fight that was lost.
    Lost,
}

/// One lap of a standing route run ahead (`Engine::preview_laps`).
#[derive(Clone, Debug, Serialize)]
pub struct Lap {
    pub verdict: Verdict,
    /// The fight it stops at, counted from one along the route.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub station: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<u16>,
    /// The party's health when it is back, percent.
    pub hp_pct: i32,
    pub down: u32,
    /// How long the lap takes, seconds, with the wait for the downed to stand up before the next
    /// one sets out.
    pub secs: i64,
    /// What the lap brings home.
    pub loot: Resources,
    /// Medicine the 用药线 spends on the squad once it is back from this lap.
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub med: i64,
}

fn is_zero_i64(n: &i64) -> bool {
    *n == 0
}

/// A standing route run several laps ahead with wounds carried from lap to lap.
#[derive(Clone, Debug, Serialize)]
pub struct LapsPreview {
    pub laps: Vec<Lap>,
    /// The last lap run came back exactly as the one before it and went through: it keeps going.
    pub steady: bool,
    /// 每小时净产出 over the laps run: what they bring home less the medicine spent on the squad
    /// between laps, per hour of real time x100 (one per resource, `resources.json` order), the
    /// laps' whole time (waits for the downed included) as the period.
    pub per_hour: Vec<i64>,
    /// 整圈耗药超标: set when the medicine stock above the 用药线's reserve runs out within
    /// `balance.lap_med_warn` laps at the rate the route uses it (less the city's medicine
    /// output), or the 用药线 already skipped healing the squad in the laps run. How many whole
    /// laps the stock still pays for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub med_laps_left: Option<u32>,
}

#[derive(Serialize)]
pub struct RoutePreview {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub steps: Vec<RouteStep>,
    pub outcome: Option<battle::Outcome>,
    pub minutes: i64,
    /// The duration in seconds, on a fixed map only (its pace counts in seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<i64>,
    pub loot: Resources,
    pub drops: Vec<String>,
    /// The route would turn back in front of this tile (not a sure win there), fighting nothing
    /// past it; `outcome` then says how the turned-down fight would end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<u16>,
    /// It would turn back for lack of HP (it wins that fight at full health).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub low_hp: bool,
    /// 环线: a ring back to ground of ours, walked whole, with no way back to walk.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// 整圈连算的总评; absent when the route is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// The fight it stops at, counted from one along the route.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub station: Option<u32>,
    /// The party's health when it is back, percent.
    pub hp_pct: i32,
}

/// The lap's verdict, the number of the fight it stops at, and the health it comes back with.
fn verdict(trip: &crate::mech::state::Trip) -> (Verdict, Option<u32>, i32, u32) {
    let end = trip.chain.last();
    let down = end.map(|s| s.down).unwrap_or(0);
    let hp = end.map(|s| s.hp_pct).unwrap_or(100);
    let fights = trip.results.len() as u32;
    if trip.stopped_at.is_some() {
        let v = if trip.stop_hp {
            Verdict::LowHp
        } else {
            Verdict::Wall
        };
        return (v, Some(fights + 1), hp, down);
    }
    if trip.outcome != battle::Outcome::Victory {
        return (Verdict::Lost, Some(fights.max(1)), hp, down);
    }
    if down > 0 {
        return (Verdict::Losses, None, hp, down);
    }
    (Verdict::Clear, None, hp, down)
}

/// 整圈连算 (`Engine::preview_laps`): the squad's standing route (or `route` taken up now) run
/// `balance.lap_preview` laps ahead on a copy of the game, the way the clock plays them: a lap
/// comes back, the 用药线 (when it is on) heals the squad, the downed are waited for, the next lap
/// sets out. The laps' loot, time and medicine give the route's net output per hour.
pub fn laps_ahead(state: &GameState, squad: u32, route: Option<&[u16]>) -> Option<LapsPreview> {
    use crate::data::hooks::RULE_AUTO_MEDICATE;
    use crate::mech::medic;
    let sq = state.cycle.squad(squad)?;
    if route.is_none() && (sq.route.is_empty() || sq.once || sq.advance.is_some()) {
        return None;
    }
    let b = balance();
    let mut copy = state.clone();
    copy.reports.clear();
    copy.tide_log = Some(Vec::new());
    copy.trace = None;
    if let Some(r) = route {
        crate::mech::actions::set_route(&mut copy, squad, r).ok()?;
    }
    let medicate = copy
        .org
        .rules
        .get(RULE_AUTO_MEDICATE)
        .copied()
        .unwrap_or(false);
    // The 用药线 heals whoever is hurt at home now first: what it spends from here on is the
    // squad's laps' wounds.
    if medicate {
        medic::med_line(&mut copy);
    }
    let members: Vec<u32> = copy.cycle.members(squad).collect();
    let mut skipped = false;
    // Heal the squad as the 用药线 would once a lap is back; the medicine it took.
    let heal = |copy: &mut GameState, skipped: &mut bool| -> i64 {
        if !medicate {
            return 0;
        }
        let healing = Res::with(ResRole::Healing);
        let before = copy.cycle.resources[healing];
        medic::med_line(copy);
        let line = copy.org.med_line.below_pct as i64;
        *skipped |= members.iter().any(|&id| {
            medic::health(copy, id)
                .is_some_and(|h| !h.down && !h.away && (h.hp as i64) * 100 < line * h.max as i64)
        });
        before - copy.cycle.resources[healing]
    };
    let mut laps: Vec<Lap> = vec![];
    let mut steady = false;
    let mut before: Option<std::collections::BTreeMap<u32, crate::mech::state::Hurt>> = None;
    for _ in 0..b.lap_preview {
        if copy.cycle.squad(squad)?.trip.is_none() {
            let t = copy.time;
            if !crate::mech::routes::try_start(&mut copy, squad, t) {
                // Nobody standing: the squad waits for the first of its downed to get up.
                let up = members
                    .iter()
                    .filter_map(|&id| copy.op(id))
                    .map(|o| o.fighter())
                    .filter(|f| f.down && f.up_at > t)
                    .map(|f| f.up_at)
                    .min();
                let Some(up) = up else {
                    break;
                };
                copy.time = up;
                medic::stand_up(&mut copy, up);
                let med = heal(&mut copy, &mut skipped);
                if let Some(l) = laps.last_mut() {
                    l.secs += up - t;
                    l.med += med;
                }
                if !crate::mech::routes::try_start(&mut copy, squad, up) {
                    break;
                }
            }
        }
        let trip = copy.cycle.squad(squad)?.trip.clone()?;
        // The lap under way was planned before this engine was loaded: its chain is not
        // kept in a save, so it only moves the clock.
        let known = !trip.chain.is_empty();
        copy.time = copy.time.max(trip.end);
        crate::mech::routes::commit_trip(&mut copy, squad);
        let med = heal(&mut copy, &mut skipped);
        if !known {
            continue;
        }
        let (v, station, hp_pct, down) = verdict(&trip);
        laps.push(Lap {
            verdict: v,
            station,
            tile: trip.stopped_at,
            hp_pct,
            down,
            secs: trip.end - trip.start,
            loot: trip.loot.clone(),
            med,
        });
        if v != Verdict::Clear {
            break;
        }
        if before.as_ref() == Some(&trip.hp) {
            steady = true;
            break;
        }
        before = Some(trip.hp);
    }
    if laps.is_empty() {
        return None;
    }
    let secs: i64 = laps.iter().map(|l| l.secs).sum::<i64>().max(1);
    let mut net = Res::zeros();
    let healing = Res::with(ResRole::Healing).idx();
    for l in &laps {
        for (k, n) in net.iter_mut().zip(l.loot.amounts()) {
            *k += n;
        }
        net[healing] -= l.med;
    }
    let per_hour: Vec<i64> = net.iter().map(|v| v * 3600 * 100 / secs).collect();
    let med_laps_left = med_short(state, &laps, &per_hour, skipped);
    Some(LapsPreview {
        laps,
        steady,
        per_hour,
        med_laps_left,
    })
}

/// 整圈耗药超标 (`LapsPreview::med_laps_left`): how many laps the medicine above the reserve
/// still pays for, when that is under `balance.lap_med_warn` or the 用药线 already fell short.
fn med_short(state: &GameState, laps: &[Lap], per_hour: &[i64], skipped: bool) -> Option<u32> {
    if skipped {
        return Some(0);
    }
    let healing = Res::with(ResRole::Healing);
    let med = healing.idx();
    // The city's medicine output, per hour of real time x100 (as `View::income`).
    let pace = state.cycle.pace();
    let city = economy::calc(state).income[med] * pace.output_mult / 100;
    let burn = -(per_hour[med] + city);
    if burn <= 0 {
        return None;
    }
    let lap_secs = laps.iter().map(|l| l.secs).sum::<i64>() / laps.len() as i64;
    let spare = (state.cycle.resources[healing] - state.org.med_line.reserve).max(0);
    // Hours of stock x100 = spare x100 x100 / burn; laps = that x 3600 / lap_secs / 100.
    let left = spare * 100 * 3600 / burn / lap_secs.max(1);
    (left < balance().lap_med_warn as i64).then_some(left as u32)
}

/// What an advance order (`Command::Advance`) would do if given now (`Engine::preview_advance`).
#[derive(Serialize)]
pub struct AdvancePreview {
    /// The order would be accepted (the target is reachable and not cleared yet).
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The way from the territory to the target, in walking order.
    pub path: Vec<u16>,
    /// The first trip's route: up to and including the next fight.
    pub route: Vec<u16>,
    /// The next tile it would fight.
    pub next: Option<u16>,
    /// The first trip, previewed like any route (`preview_route`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<RoutePreview>,
    /// It would set out now (an order is accepted either way; when not, it stops at once).
    pub can_go: bool,
    /// Why it would not set out now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<view::AdvanceStopView>,
}

fn fmt_rate(v: i64) -> String {
    // income is x100 per hour
    let sign = if v < 0 { "-" } else { "" };
    let a = v.abs();
    let v = format!("{}{}.{}", sign, a / 100, (a % 100) / 10);
    t!("delta.per_hour", v = v)
}

impl Engine {
    pub fn new(seed: u64, now: i64, device: &str) -> Engine {
        Engine {
            state: sim::new_game(seed, now, device),
            tide: None,
            laps: None,
        }
    }

    /// A new game with a start configuration (`mech::unlocks::Start`; `new` is the default one,
    /// everything open). `Start::tutorial()` opens only chapter one's opening.
    pub fn new_with(
        seed: u64,
        now: i64,
        device: &str,
        start: &crate::mech::unlocks::Start,
    ) -> Engine {
        Engine {
            state: sim::new_game_with(seed, now, device, start),
            tide: None,
            laps: None,
        }
    }

    /// Whether the command's system (and the building or rule it names) is unlocked.
    pub fn allows(&self, cmd: &Command) -> bool {
        crate::mech::unlocks::check(&self.state, cmd).is_ok()
    }

    /// A new game on fixed map `map` (`maps.json`), e.g. `data::hooks::TUTORIAL_MAP`.
    pub fn new_map(seed: u64, now: i64, device: &str, map: &str) -> Result<Engine, String> {
        Ok(Engine::from_state(sim::new_map_game(
            seed, now, device, map,
        )?))
    }

    pub fn from_state(state: GameState) -> Engine {
        Engine {
            state,
            tide: None,
            laps: None,
        }
    }

    pub fn load(json: &str) -> Result<Engine, String> {
        Ok(Engine::from_state(save::decode(json)?))
    }

    pub fn save(&self) -> String {
        save::encode(&self.state)
    }

    /// Catch up to wall-clock `now` (online ticks and offline return use the same path).
    /// Returns how many new events were written.
    pub fn advance(&mut self, now: i64) -> usize {
        let before = self.state.events.last().map(|e| e.id).unwrap_or(0);
        sim::advance(&mut self.state, now);
        self.state.events.iter().filter(|e| e.id > before).count()
    }

    pub fn command(&mut self, cmd: &Command) -> Result<(), String> {
        let r = commands::apply(&mut self.state, cmd);
        if r.is_ok() {
            self.tide = None;
            let t = self.state.time;
            if let Some(tr) = self.state.trace.as_mut() {
                tr.push(crate::mech::state::Trace::Command {
                    t,
                    cmd: cmd.clone(),
                });
            }
        }
        r
    }

    pub fn command_json(&mut self, json: &str) -> String {
        let r = match serde_json::from_str::<Command>(json) {
            Ok(cmd) => self.command(&cmd).map(|_| cmd.changes_shape()),
            Err(e) => Err(t!("err.bad_command", err = e)),
        };
        let ack = match r {
            Ok(shape) => Ack {
                ok: true,
                error: None,
                shape: shape.then_some("shape"),
            },
            Err(e) => Ack {
                ok: false,
                error: Some(e),
                shape: None,
            },
        };
        serde_json::to_string(&ack).unwrap()
    }

    fn tide_key(&self) -> (u64, u32, i64) {
        (
            self.state.revision,
            self.state.next_id,
            self.state.time / 60,
        )
    }

    pub fn tide(&mut self) -> &[TideEntry] {
        let key = self.tide_key();
        if self.state.cycle.phase != Phase::Active {
            self.tide = Some(TideCache {
                key,
                entries: vec![],
            });
        } else if self.tide.as_ref().map(|c| c.key) != Some(key) {
            let entries = sim::forecast(&self.state, self.state.cycle.pace().tide_horizon);
            self.tide = Some(TideCache { key, entries });
        }
        &self.tide.as_ref().unwrap().entries
    }

    /// Every squad's standing route run ahead (`laps_ahead`), kept while nothing moved.
    pub fn squad_laps(&mut self) -> &std::collections::BTreeMap<u32, LapsPreview> {
        let trips = self.state.cycle.squads().map(|s| s.trips).sum::<u32>();
        let (r, n, m) = self.tide_key();
        let key = (r, n, m, trips);
        if self.laps.as_ref().map(|c| c.key) != Some(key) {
            let laps = if self.state.cycle.phase != Phase::Active {
                Default::default()
            } else {
                self.state
                    .cycle
                    .squads()
                    .filter_map(|s| laps_ahead(&self.state, s.id, None).map(|l| (s.id, l)))
                    .collect()
            };
            self.laps = Some(LapsCache { key, laps });
        }
        &self.laps.as_ref().unwrap().laps
    }

    pub fn view(&mut self) -> view::View {
        let tide = self.tide().to_vec();
        let laps = self.squad_laps().clone();
        view::build(&self.state, &tide, &laps)
    }

    pub fn view_json(&mut self) -> String {
        serde_json::to_string(&self.view()).unwrap()
    }

    fn metrics(state: &GameState, tide: &[TideEntry]) -> Metrics {
        let calc = economy::calc(state);
        let cy = &state.cycle;
        let mut lost_tiles: Vec<u16> = tide
            .iter()
            .filter(|e| !e.held && !e.skipped_alert)
            .map(|e| e.tile)
            .collect();
        lost_tiles.sort();
        lost_tiles.dedup();
        Metrics {
            resources: cy.resources.clone(),
            income: calc.income.iter().map(|v| v / 100).collect(),
            power: (calc.power_supply, calc.power_demand),
            border: world::border_tiles(cy).len(),
            alerts: crate::mech::actions::alert_tiles(state).len(),
            claimable: crate::mech::actions::claimable_tiles(state).len(),
            held: tide.iter().filter(|e| e.held).count(),
            lost: tide.iter().filter(|e| !e.held && !e.skipped_alert).count(),
            lost_tiles,
            trust_targets: calc
                .districts
                .iter()
                .filter(|d| d.owned > 0)
                .map(|d| (cy.district(d.id).name.clone(), d.trust_target))
                .collect(),
            unhoused: calc.districts.iter().map(|d| d.unhoused).sum(),
            housing: calc.districts.iter().map(|d| d.housing).sum(),
            talent_rate: calc
                .districts
                .iter()
                .map(|d| d.talent_rate.values().sum::<i32>())
                .sum(),
            self_sufficient: sim::self_sufficient(state),
            roster: cy.roster_size(),
            population: cy.districts().map(|d| d.population).sum(),
            candidates: cy.candidate_count(),
        }
    }

    fn deltas(a: &Metrics, b: &Metrics) -> Vec<Delta> {
        let mut out = Vec::new();
        let names: Vec<String> = Res::all().map(Res::name).collect();
        let ra = a.resources.amounts();
        let rb = b.resources.amounts();
        for i in 0..names.len() {
            if ra[i] != rb[i] {
                out.push(Delta {
                    label: names[i].clone(),
                    before: ra[i].to_string(),
                    after: rb[i].to_string(),
                    better: rb[i] > ra[i],
                });
            }
        }
        for i in 0..names.len() {
            if a.income[i] != b.income[i] {
                out.push(Delta {
                    label: t!("delta.income", res = names[i]),
                    before: fmt_rate(a.income[i]),
                    after: fmt_rate(b.income[i]),
                    better: b.income[i] > a.income[i],
                });
            }
        }
        if a.power != b.power {
            let ok_a = a.power.0 >= a.power.1;
            let ok_b = b.power.0 >= b.power.1;
            out.push(Delta {
                label: t!("delta.power"),
                before: format!("{}/{}", a.power.0, a.power.1),
                after: format!("{}/{}", b.power.0, b.power.1),
                better: (ok_b && !ok_a)
                    || (ok_a == ok_b && (b.power.0 - b.power.1) >= (a.power.0 - a.power.1)),
            });
        }
        if a.border != b.border {
            out.push(Delta {
                label: t!("delta.border"),
                before: a.border.to_string(),
                after: b.border.to_string(),
                better: b.border < a.border,
            });
        }
        if a.lost != b.lost || a.held != b.held {
            out.push(Delta {
                label: t!("delta.tide_lost", h = balance().tide_horizon / 3600),
                before: t!("delta.times", n = a.lost),
                after: t!("delta.times", n = b.lost),
                better: b.lost < a.lost || (b.lost == a.lost && b.held >= a.held),
            });
        }
        if a.lost_tiles != b.lost_tiles {
            let fmt = |v: &Vec<u16>| {
                if v.is_empty() {
                    t!("delta.none")
                } else {
                    v.iter()
                        .map(|t| board::label(*t))
                        .collect::<Vec<_>>()
                        .join(" ")
                }
            };
            out.push(Delta {
                label: t!("delta.lost_tiles"),
                before: fmt(&a.lost_tiles),
                after: fmt(&b.lost_tiles),
                better: b.lost_tiles.len() <= a.lost_tiles.len(),
            });
        }
        if a.alerts != b.alerts {
            out.push(Delta {
                label: t!("delta.alerts"),
                before: a.alerts.to_string(),
                after: b.alerts.to_string(),
                better: b.alerts < a.alerts,
            });
        }
        for (name, ta) in &a.trust_targets {
            if let Some((_, tb)) = b.trust_targets.iter().find(|(n, _)| n == name) {
                if ta != tb {
                    out.push(Delta {
                        label: t!("delta.trust_target", district = name),
                        before: ta.to_string(),
                        after: tb.to_string(),
                        better: tb > ta,
                    });
                }
            }
        }
        for (name, tb) in &b.trust_targets {
            if !a.trust_targets.iter().any(|(n, _)| n == name) {
                out.push(Delta {
                    label: t!("delta.trust_target", district = name),
                    before: "—".into(),
                    after: tb.to_string(),
                    better: true,
                });
            }
        }
        // Building over a home: residents stay for now but have nowhere to live later.
        if a.housing != b.housing {
            out.push(Delta {
                label: t!("delta.housing"),
                before: a.housing.to_string(),
                after: b.housing.to_string(),
                better: b.housing > a.housing,
            });
        }
        if a.unhoused != b.unhoused {
            out.push(Delta {
                label: t!("delta.unhoused"),
                before: a.unhoused.to_string(),
                after: b.unhoused.to_string(),
                better: b.unhoused < a.unhoused,
            });
        }
        if a.talent_rate != b.talent_rate {
            out.push(Delta {
                label: t!("delta.talent"),
                before: t!(
                    "delta.per_hour",
                    v = format!("{:.1}", a.talent_rate as f64 / 100.0)
                ),
                after: t!(
                    "delta.per_hour",
                    v = format!("{:.1}", b.talent_rate as f64 / 100.0)
                ),
                better: b.talent_rate > a.talent_rate,
            });
        }
        if a.self_sufficient != b.self_sufficient {
            let f = |v: bool| t!(if v { "delta.yes" } else { "delta.no" });
            out.push(Delta {
                label: t!("delta.self_sufficient"),
                before: f(a.self_sufficient),
                after: f(b.self_sufficient),
                better: b.self_sufficient,
            });
        }
        if a.roster != b.roster {
            out.push(Delta {
                label: t!("delta.roster"),
                before: a.roster.to_string(),
                after: b.roster.to_string(),
                better: b.roster > a.roster,
            });
        }
        if a.population != b.population {
            out.push(Delta {
                label: t!("delta.population"),
                before: a.population.to_string(),
                after: b.population.to_string(),
                better: b.population > a.population,
            });
        }
        // Only new candidates: hiring one away is already shown as a roster change.
        if b.candidates > a.candidates {
            out.push(Delta {
                label: t!("delta.candidates"),
                before: a.candidates.to_string(),
                after: b.candidates.to_string(),
                better: b.candidates > a.candidates,
            });
        }
        out
    }

    /// Apply a command to a copy and say what changes, including the next 12 hours of tides.
    pub fn dry_run(&mut self, cmd: &Command) -> DryRun {
        let before_tide = self.tide().to_vec();
        // Between cycles there is no map to measure (and `collapse` clears it).
        let active = |s: &GameState| s.cycle.phase == Phase::Active;
        let before = active(&self.state).then(|| Self::metrics(&self.state, &before_tide));
        let mut copy = self.state.clone();
        copy.reports.clear();
        let r = commands::apply(&mut copy, cmd);
        match r {
            Err(e) => DryRun {
                ok: false,
                error: Some(e),
                irreversible: cmd.changes_shape(),
                deltas: vec![],
                tide_before: vec![],
                tide_after: vec![],
            },
            Ok(()) => {
                let after_tide = if copy.cycle.phase == Phase::Active {
                    sim::forecast(&copy, copy.cycle.pace().tide_horizon)
                } else {
                    vec![]
                };
                let after = active(&copy).then(|| Self::metrics(&copy, &after_tide));
                DryRun {
                    ok: true,
                    error: None,
                    irreversible: cmd.changes_shape(),
                    deltas: match (&before, &after) {
                        (Some(b), Some(a)) => Self::deltas(b, a),
                        _ => vec![],
                    },
                    tide_before: view::tide_view(&before_tide),
                    tide_after: view::tide_view(&after_tide),
                }
            }
        }
    }

    pub fn dry_run_json(&mut self, json: &str) -> String {
        let r = match serde_json::from_str::<Command>(json) {
            Ok(cmd) => self.dry_run(&cmd),
            Err(e) => DryRun {
                ok: false,
                error: Some(t!("err.bad_command", err = e)),
                irreversible: false,
                deltas: vec![],
                tide_before: vec![],
                tide_after: vec![],
            },
        };
        serde_json::to_string(&r).unwrap()
    }

    /// Every candidate for a tile's garrison with the next surge fought out in advance.
    pub fn garrison_options(&self, tile: u16) -> Vec<GarrisonOption> {
        let cy = &self.state.cycle;
        let current = cy.garrison_on(tile);
        let mut out = Vec::new();
        let summarize = |r: &BattleReport| {
            let (hp, max) = r
                .units
                .iter()
                .filter(|u| u.side == battle::Side::Ally)
                .fold((0, 0), |a, u| (a.0 + u.hp.max(0), a.1 + u.max_hp));
            (
                r.won(),
                r.lost_wave,
                r.total_waves,
                r.rounds,
                if max > 0 { hp * 100 / max } else { 0 },
                r.warden_gain,
            )
        };
        if let Some((r, _)) = field::preview(
            &self.state,
            Ask::Defence {
                tile,
                op: Some(None),
                record: false,
            },
        )
        .defence()
        {
            let (held, lw, tw, rounds, hp, wg) = summarize(&r);
            out.push(GarrisonOption {
                op: None,
                name: t!("view.garrison.militia"),
                icon: "militia".into(),
                current: current.is_none(),
                busy: None,
                held,
                lost_wave: lw,
                total_waves: tw,
                rounds,
                hp_left_pct: hp,
                warden_gain: wg,
            });
        }
        for o in cy.operatives() {
            let Some((r, _)) = field::preview(
                &self.state,
                Ask::Defence {
                    tile,
                    op: Some(Some(o.id.0)),
                    record: false,
                },
            )
            .defence() else {
                continue;
            };
            let (held, lw, tw, rounds, hp, wg) = summarize(&r);
            let busy = match cy.post(o) {
                Post::Idle => None,
                Post::Garrison { tile: t } if t == tile => None,
                Post::Garrison { tile: t } => {
                    Some(t!("view.garrison.busy_garrison", tile = board::label(t)))
                }
                Post::Squad { squad } => cy
                    .squad(squad)
                    .map(|s| t!("view.garrison.busy_squad", squad = s.name)),
            };
            let icon = crate::data::content()
                .classes
                .get(o.class())
                .map(|c| c.icon.clone())
                .unwrap_or_default();
            out.push(GarrisonOption {
                op: Some(o.id.0),
                name: o.persona().name.render(),
                icon,
                current: current == Some(o.id.0),
                busy,
                held,
                lost_wave: lw,
                total_waves: tw,
                rounds,
                hp_left_pct: hp,
                warden_gain: wg,
            });
        }
        // Holding first, then fewer rounds; the current choice stays visible anyway.
        out.sort_by_key(|g| {
            (
                !g.held,
                std::cmp::Reverse(g.lost_wave.unwrap_or(99)),
                std::cmp::Reverse(g.hp_left_pct),
            )
        });
        out
    }

    /// Full logged report of the next surge on `tile` with `op` (None = current setup).
    pub fn preview_surge(&self, tile: u16, op: Option<Option<u32>>) -> Option<BattleReport> {
        field::preview(
            &self.state,
            Ask::Defence {
                tile,
                op: op,
                record: true,
            },
        )
        .defence()
        .map(|(r, _)| r)
    }

    pub fn report(&self, id: u32) -> Option<&BattleReport> {
        self.state
            .reports
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, r)| r)
    }

    /// Replay a fight from a squad's running or last trip with the full cause-chain log.
    pub fn trip_battle(&self, squad: u32, tile: u16) -> Option<BattleReport> {
        let s = self.state.cycle.squad(squad)?;
        let trip = s
            .trip
            .as_ref()
            .filter(|t| t.inputs.iter().any(|(i, _)| *i == tile))
            .or(s.last.as_ref())?;
        let (_, input) = trip.inputs.iter().find(|(i, _)| *i == tile)?;
        let mut rec = input.clone();
        rec.record = true;
        Some(battle::simulate(&rec))
    }

    /// What a route would do if the squad left now with it.
    pub fn preview_route(&self, squad: u32, route: &[u16]) -> RoutePreview {
        let empty = |e: String| RoutePreview {
            ok: false,
            error: Some(e),
            steps: vec![],
            outcome: None,
            minutes: 0,
            seconds: None,
            loot: Resources::default(),
            drops: vec![],
            stopped: None,
            low_hp: false,
            closed: false,
            verdict: None,
            station: None,
            hp_pct: 0,
        };
        let trip = match field::preview(&self.state, Ask::Route { squad, route }).trip() {
            Ok(trip) => trip,
            Err(e) => return empty(e),
        };
        let steps = route
            .iter()
            .map(|&tile| {
                let r = trip.results.iter().find(|r| r.tile == tile);
                let st = trip.chain.iter().find(|s| s.tile == tile);
                RouteStep {
                    tile,
                    label: board::label(tile),
                    fought: r.is_some(),
                    outcome: r.map(|r| r.outcome),
                    rounds: r.map(|r| r.rounds).unwrap_or(0),
                    hp_pct: st.map(|s| s.hp_pct),
                    down: st.map(|s| s.down).unwrap_or(0),
                    healed: st.is_some_and(|s| s.healed),
                }
            })
            .collect();
        let (v, station, hp_pct, _) = verdict(&trip);
        RoutePreview {
            ok: true,
            error: None,
            verdict: Some(v),
            station,
            hp_pct,
            steps,
            outcome: Some(match trip.stopped_at {
                Some(_) => trip.stop_outcome.unwrap_or(trip.outcome),
                None => trip.outcome,
            }),
            minutes: (trip.end - trip.start + 59) / 60,
            seconds: self
                .state
                .cycle
                .map
                .is_some()
                .then_some(trip.end - trip.start),
            loot: trip.loot,
            drops: trip.drops,
            stopped: trip.stopped_at,
            low_hp: trip.stop_hp,
            closed: trip.closed,
        }
    }

    /// 整圈连算: the squad's standing route run `balance.lap_preview` laps ahead from where it
    /// stands (the lap under way first), wounds carried from lap to lap. `None` for a squad with
    /// no standing route (standing by, a single dispatch, an advance).
    ///
    /// With `route`, it is that route taken up now instead (the route being drawn).
    pub fn preview_laps(&self, squad: u32, route: Option<&[u16]>) -> Option<LapsPreview> {
        laps_ahead(&self.state, squad, route)
    }

    /// What an advance order on `tile` would do if the squad left now: the way, the first
    /// trip's preview, and whether it sets out or why not.
    pub fn preview_advance(&self, squad: u32, tile: u16) -> AdvancePreview {
        let path = match crate::mech::advance::order(&self.state, squad, tile) {
            Ok(p) => p,
            Err(e) => {
                return AdvancePreview {
                    ok: false,
                    error: Some(e),
                    path: vec![],
                    route: vec![],
                    next: None,
                    first: None,
                    can_go: false,
                    stop: None,
                }
            }
        };
        let cy = &self.state.cycle;
        let route = crate::mech::advance::trip_route(cy, &path);
        let next = crate::mech::advance::next_fight(cy, &path);
        let stop = crate::mech::advance::check(&self.state, squad, &route).err();
        AdvancePreview {
            ok: true,
            error: None,
            first: Some(self.preview_route(squad, &route)),
            can_go: stop.is_none(),
            stop: stop.as_ref().map(view::advance_stop_view),
            path,
            route,
            next,
        }
    }

    pub fn content_json() -> String {
        serde_json::to_string(&view::content_view()).unwrap()
    }

    /// The resource table (`view::resources_view`).
    pub fn resources_json() -> String {
        serde_json::to_string(&view::resources_view()).unwrap()
    }

    pub fn balance_json() -> String {
        serde_json::to_string(balance()).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started() -> Engine {
        let mut e = Engine::new(11, 1_700_000_000, "test");
        e.command(&Command::ChooseMap { index: 0 }).unwrap();
        e
    }

    #[test]
    fn view_serialises_in_both_phases() {
        let mut e = Engine::new(3, 1_700_000_000, "test");
        let v = e.view_json();
        assert!(
            v.contains("\"phase\":\"choosing_map\"")
                || v.contains("ChoosingMap")
                || v.contains("choosing")
        );
        e.command(&Command::ChooseMap { index: 1 }).unwrap();
        let v = e.view_json();
        assert!(v.len() > 1000);
        assert!(!e.view().tide.is_empty() || e.view().border_count == 0);
    }

    /// `collapse` clears the map and the screen between cycles has none; previews must not panic.
    #[test]
    fn dry_run_without_a_map() {
        let mut e = started();
        assert!(e.dry_run(&Command::Collapse).ok);
        e.command(&Command::Collapse).unwrap();
        let d = e.dry_run(&Command::ChooseMap { index: 0 });
        assert!(d.ok && d.deltas.is_empty());
    }

    #[test]
    fn dry_run_leaves_state_alone() {
        let mut e = started();
        let before = e.save();
        let tile = crate::data::board::neighbors(crate::data::board::hq())
            .next()
            .unwrap();
        let d = e.dry_run(&Command::Build {
            tile,
            facility: Some("workshop".into()),
        });
        let _ = d;
        assert_eq!(e.save(), before);
        let bad = e.dry_run_json("{\"cmd\":\"nope\"}");
        assert!(bad.contains("\"ok\":false"));
    }

    #[test]
    fn garrison_options_cover_roster() {
        let mut e = started();
        let v = e.view();
        let border = v.tiles.iter().find(|t| t.border).map(|t| t.i).unwrap();
        let opts = e.garrison_options(border);
        assert_eq!(opts.len(), e.state.cycle.roster_size() + 1);
    }

    #[test]
    fn laps_ahead_start_with_the_lap_the_route_preview_shows() {
        let mut e = started();
        let v = e.view();
        let sq = v.squads[0].id;
        assert!(e.preview_laps(sq, None).is_none(), "no standing route yet");
        let route: Vec<u16> = v
            .tiles
            .iter()
            .filter(|t| t.revealed && !t.owned && t.terrain != "barrier")
            .map(|t| vec![t.i])
            .find(|r| e.preview_route(sq, r).ok)
            .expect("a tile to walk to");
        let before = e.save();
        let one = e.preview_route(sq, &route);
        let laps = e
            .preview_laps(sq, Some(&route))
            .expect("laps of a drawn route");
        assert_eq!(e.save(), before, "previews leave the game alone");
        // The first lap run ahead is the lap the route preview shows.
        assert_eq!(Some(laps.laps[0].verdict), one.verdict);
        assert_eq!(laps.laps[0].hp_pct, one.hp_pct);
        assert_eq!(laps.laps[0].station, one.station);
        assert!(laps.laps.len() <= crate::data::balance().lap_preview as usize);
        // Every tile reached carries the health after it.
        assert!(one.steps.iter().any(|s| s.hp_pct.is_some()));
        // Steady means: went through, and came back as the lap before did.
        if laps.steady {
            let n = laps.laps.len();
            assert!(n >= 2);
            assert_eq!(laps.laps[n - 1].verdict, Verdict::Clear);
            assert_eq!(laps.laps[n - 1].hp_pct, laps.laps[n - 2].hp_pct);
        }
        // Taken up for real, the squad's own laps are the same ones.
        e.command(&Command::SetRoute {
            squad: sq,
            route: route.clone(),
        })
        .unwrap();
        let own = e.preview_laps(sq, None).expect("a standing route");
        assert_eq!(own.laps[0].verdict, laps.laps[0].verdict);
        assert_eq!(own.laps[0].hp_pct, laps.laps[0].hp_pct);
    }

    /// A started game whose first squad stands on a one-tile route that leaves it hurt.
    fn hurt_route() -> (Engine, u32) {
        let mut e = started();
        let v = e.view();
        let sq = v.squads[0].id;
        let route: Vec<u16> = v
            .tiles
            .iter()
            .filter(|t| t.revealed && !t.owned && t.terrain != "barrier")
            .map(|t| vec![t.i])
            .find(|r| {
                let p = e.preview_route(sq, r);
                p.ok && p.verdict == Some(Verdict::Clear) && p.hp_pct < 100
            })
            .expect("a tile the squad wins hurt");
        e.command(&Command::SetRoute { squad: sq, route }).unwrap();
        (e, sq)
    }

    #[test]
    fn net_output_is_the_laps_loot_less_medicine_over_their_time() {
        let mut e = started();
        let sq = e.view().squads[0].id;
        assert!(
            e.view().squads[0].net_per_hour.is_none(),
            "no standing route, no net output"
        );
        let (mut e, sq2) = hurt_route();
        assert_eq!(sq, sq2);
        // The 用药线 heals anyone short of full, with medicine to spare.
        e.state
            .org
            .rules
            .insert(crate::data::hooks::RULE_AUTO_MEDICATE.into(), true);
        e.state.org.med_line = crate::mech::state::MedLine {
            below_pct: 100,
            reserve: 0,
        };
        e.state.cycle.resources[crate::data::Res::get("medicine")] = 10_000;
        let before = e.save();
        let l = e.preview_laps(sq, None).expect("a standing route");
        assert_eq!(e.save(), before, "previews leave the game alone");
        let secs: i64 = l.laps.iter().map(|x| x.secs).sum();
        assert!(secs > 0);
        let med: i64 = l.laps.iter().map(|x| x.med).sum();
        assert!(med > 0, "the laps' wounds are healed with medicine");
        let scrap: i64 = l
            .laps
            .iter()
            .map(|x| x.loot[crate::data::Res::get("scrap")])
            .sum();
        let loot_med: i64 = l
            .laps
            .iter()
            .map(|x| x.loot[crate::data::Res::get("medicine")])
            .sum();
        assert_eq!(l.per_hour[0], scrap * 3600 * 100 / secs);
        assert_eq!(l.per_hour[4], (loot_med - med) * 3600 * 100 / secs);
        // A big stock lasts: no flag.
        assert_eq!(l.med_laps_left, None);
        // The view carries the same numbers.
        let v = e.view();
        let s = v.squads.iter().find(|s| s.id == sq).unwrap();
        assert_eq!(s.net_per_hour, Some(l.per_hour));
        assert_eq!(s.med_laps_left, None);
        // Without the 用药线 nothing is spent on the way: the net is the loot alone.
        e.state
            .org
            .rules
            .insert(crate::data::hooks::RULE_AUTO_MEDICATE.into(), false);
        let off = e.preview_laps(sq, None).unwrap();
        assert!(off.laps.iter().all(|x| x.med == 0));
        assert_eq!(off.med_laps_left, None);
    }

    #[test]
    fn a_route_the_medicine_cannot_keep_up_with_is_flagged() {
        let (mut e, sq) = hurt_route();
        e.state
            .org
            .rules
            .insert(crate::data::hooks::RULE_AUTO_MEDICATE.into(), true);
        e.state.org.med_line = crate::mech::state::MedLine {
            below_pct: 100,
            reserve: 0,
        };
        // Exactly enough for one lap's heal (as the preview measures it), less than the warning.
        e.state.cycle.resources[crate::data::Res::get("medicine")] = 10_000;
        let l = e.preview_laps(sq, None).unwrap();
        let per_lap = l.laps.iter().map(|x| x.med).max().unwrap();
        assert!(per_lap > 0);
        e.state.cycle.resources[crate::data::Res::get("medicine")] = per_lap;
        e.state.revision += 1;
        let l = e.preview_laps(sq, None).unwrap();
        let left = l
            .med_laps_left
            .expect("the stock runs out within the warning");
        assert!(left < crate::data::balance().lap_med_warn);
        let v = e.view();
        let s = v.squads.iter().find(|s| s.id == sq).unwrap();
        assert_eq!(s.med_laps_left, Some(left));
        let json = serde_json::to_string(s).unwrap();
        assert!(json.contains("\"med_laps_left\""));
        // Nothing at all to heal with: the 用药线 skips the squad, flagged at zero laps.
        e.state.cycle.resources[crate::data::Res::get("medicine")] = 0;
        assert_eq!(e.preview_laps(sq, None).unwrap().med_laps_left, Some(0));
        // Plenty again: the flag goes, and the view leaves the field out.
        e.state.cycle.resources[crate::data::Res::get("medicine")] = 10_000;
        e.state.revision += 1;
        let v = e.view();
        let s = v.squads.iter().find(|s| s.id == sq).unwrap();
        assert!(!serde_json::to_string(s).unwrap().contains("med_laps_left"));
    }

    #[test]
    fn trip_replay_matches_result() {
        let mut e = started();
        let start = e.state.time;
        // Give squad 1 a short route into the fog edge if one validates.
        let v = e.view();
        let sq = v.squads[0].id;
        let targets: Vec<u16> = v
            .tiles
            .iter()
            .filter(|t| t.revealed && !t.owned && t.terrain != "barrier")
            .map(|t| t.i)
            .collect();
        let mut set = false;
        for t in targets {
            if e.command(&Command::SetRoute {
                squad: sq,
                route: vec![t],
            })
            .is_ok()
            {
                set = true;
                break;
            }
        }
        assert!(set);
        e.advance(start + 60);
        let s = e.state.cycle.squad(sq).unwrap();
        let trip = s.trip.as_ref().or(s.last.as_ref()).unwrap().clone();
        if let Some(r) = trip.results.first() {
            let replay = e.trip_battle(sq, r.tile).unwrap();
            assert_eq!(replay.outcome, r.outcome);
            assert!(!replay.log.is_empty());
        }
    }
}
