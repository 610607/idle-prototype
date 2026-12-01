//! The engine's whole surface for clients: JSON strings in, JSON strings out. Both the wasm
//! bindings and (later) UniFFI wrap this one type, so web and iOS can't drift apart.

use crate::client::view::{self, TideView};
use crate::data::board;
use crate::data::{balance, Resources};
use crate::kernel::save;
use crate::mech::field;
use crate::mech::outlook;
use crate::mech::preview;
use crate::mech::query::Post;
use crate::mech::report::BattleReport;
use crate::mech::sim;
use crate::mech::state::{GameState, Phase, TideEntry};
use crate::mech::{commands, intent::Command};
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

/// 试运行的读数在机制层（`mech/outlook.rs`），这里留原来的路径。
pub use crate::mech::outlook::Metrics;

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
    pub outcome: Option<crate::mech::report::Outcome>,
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

/// 整圈连算的类型在机制层（`mech/preview.rs`），这里留原来的路径。
pub use crate::mech::preview::{Lap, LapsPreview, Verdict};

#[derive(Serialize)]
pub struct RoutePreview {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub steps: Vec<RouteStep>,
    pub outcome: Option<crate::mech::report::Outcome>,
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

    /// A new game on fixed map `map` (`maps.json`), e.g. `data::start::start().tutorial_map`.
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

    /// Every squad's standing route run ahead (`preview::laps`), kept while nothing moved.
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
                    .filter_map(|s| preview::laps(&self.state, s.id, None).map(|l| (s.id, l)))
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

    /// 本局套路（`client::routine`）：不进视图，网页和文字版另取。
    pub fn routine(&self) -> crate::client::routine::RoutineView {
        crate::client::routine::routine_view(&self.state)
    }

    /// 词条（`client::glossary`）：不进视图，网页按版本号取一次，文字版的 `term`、`info` 读它。
    pub fn glossary(&self) -> crate::client::glossary::Glossary {
        crate::client::glossary::glossary(&self.state)
    }

    /// 研究三选一每张牌对现在的队伍有什么影响（`client::impact`）：不进视图，只在有待选的牌时
    /// 有内容，网页打开研究页时取，文字版接在菜单的牌后面。
    pub fn research_impact(&self) -> crate::client::impact::ImpactView {
        crate::client::impact::impact_view(&self.state)
    }

    pub fn view_json(&mut self) -> String {
        serde_json::to_string(&self.view()).unwrap()
    }

    /// One changed reading in words: its name and the numbers before and after.
    fn delta(c: &outlook::Change) -> Delta {
        use outlook::{Kind, Value};
        let label = match &c.kind {
            Kind::Resource(r) => r.name(),
            Kind::Income(r) => t!("delta.income", res = r.name()),
            Kind::Power => t!("delta.power"),
            Kind::Border => t!("delta.border"),
            Kind::TideLost => t!("delta.tide_lost", h = balance().tide_horizon / 3600),
            Kind::LostTiles => t!("delta.lost_tiles"),
            Kind::Alerts => t!("delta.alerts"),
            Kind::TrustTarget(name) => t!("delta.trust_target", district = name),
            Kind::Housing => t!("delta.housing"),
            Kind::Unhoused => t!("delta.unhoused"),
            Kind::Talent => t!("delta.talent"),
            Kind::SelfSufficient => t!("delta.self_sufficient"),
            Kind::Roster => t!("delta.roster"),
            Kind::Population => t!("delta.population"),
            Kind::Candidates => t!("delta.candidates"),
        };
        let fmt = |v: &Value| match v {
            Value::Count(n) => n.to_string(),
            Value::Rate(v) => fmt_rate(*v),
            Value::Power(supply, demand) => format!("{}/{}", supply, demand),
            Value::Times(n) => t!("delta.times", n = *n),
            Value::Tiles(v) => {
                if v.is_empty() {
                    t!("delta.none")
                } else {
                    v.iter()
                        .map(|t| board::label(*t))
                        .collect::<Vec<_>>()
                        .join(" ")
                }
            }
            Value::Absent => "—".into(),
            Value::Talent(r) => t!("delta.per_hour", v = format!("{:.1}", *r as f64 / 100.0)),
            Value::Flag(v) => t!(if *v { "delta.yes" } else { "delta.no" }),
        };
        Delta {
            label,
            before: fmt(&c.before),
            after: fmt(&c.after),
            better: c.better,
        }
    }

    /// Apply a command to a copy and say what changes, including the next 12 hours of tides.
    pub fn dry_run(&mut self, cmd: &Command) -> DryRun {
        let before_tide = self.tide().to_vec();
        match outlook::dry_run(&self.state, &before_tide, cmd) {
            Err(e) => DryRun {
                ok: false,
                error: Some(e),
                irreversible: cmd.changes_shape(),
                deltas: vec![],
                tide_before: vec![],
                tide_after: vec![],
            },
            Ok(o) => DryRun {
                ok: true,
                error: None,
                irreversible: cmd.changes_shape(),
                deltas: o.changes.iter().map(Self::delta).collect(),
                tide_before: view::tide_view(&before_tide),
                tide_after: view::tide_view(&o.tide_after),
            },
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
        preview::garrison(&self.state, tile)
            .into_iter()
            .map(|g| {
                let Some(o) = g.op.and_then(|id| self.state.op(id)) else {
                    return GarrisonOption {
                        op: None,
                        name: t!("view.garrison.militia"),
                        icon: "militia".into(),
                        current: current.is_none(),
                        busy: None,
                        held: g.held,
                        lost_wave: g.lost_wave,
                        total_waves: g.total_waves,
                        rounds: g.rounds,
                        hp_left_pct: g.hp_left_pct,
                        warden_gain: g.warden_gain,
                    };
                };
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
                GarrisonOption {
                    op: Some(o.id.0),
                    name: o.persona().name.render(),
                    icon,
                    current: current == Some(o.id.0),
                    busy,
                    held: g.held,
                    lost_wave: g.lost_wave,
                    total_waves: g.total_waves,
                    rounds: g.rounds,
                    hp_left_pct: g.hp_left_pct,
                    warden_gain: g.warden_gain,
                }
            })
            .collect()
    }

    /// Full logged report of the next surge on `tile` with `op` (None = current setup).
    pub fn preview_surge(&self, tile: u16, op: Option<Option<u32>>) -> Option<BattleReport> {
        field::surge(&self.state, tile, op, true).map(|(r, _)| r)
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
        crate::mech::routes::replay(&self.state, squad, tile)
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
        let trip = match preview::route(&self.state, squad, route) {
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
        let (v, station, hp_pct, _) = preview::verdict(&trip);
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
        preview::laps(&self.state, squad, route)
    }

    /// What an advance order on `tile` would do if the squad left now: the way, the first
    /// trip's preview, and whether it sets out or why not.
    pub fn preview_advance(&self, squad: u32, tile: u16) -> AdvancePreview {
        let f = match preview::advance(&self.state, squad, tile) {
            Ok(f) => f,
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
        AdvancePreview {
            ok: true,
            error: None,
            first: Some(self.preview_route(squad, &f.route)),
            can_go: f.stop.is_none(),
            stop: f.stop.as_ref().map(view::advance_stop_view),
            path: f.path,
            route: f.route,
            next: f.next,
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
