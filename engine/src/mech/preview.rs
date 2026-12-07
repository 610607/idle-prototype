//! 预演（docs/design-v2-decouple.md“分组”第 8 组）：在局面的副本上把规则试一遍，不动真的局面。
//!
//! 试走一条路线、整圈连算、占一格以后守不守得住、每个守军候选各守一次来潮、推进令会怎么走，
//! 都在这里算出数和判断；客户端只取结果，翻成视图和文字。只在当前局面上打一场来潮（不先执行
//! 别的操作）的那一种是 [`field::surge`]，规章也要用，所以留在战场组。

use crate::data::{balance, content, Res, ResRole};
use crate::kernel::geom::Cell;
use crate::mech::battle::report::BattleReport;
use crate::mech::defense::ClaimForecast;
use crate::mech::economy;
use crate::mech::field;
use crate::mech::state::{GameState, Trip, Wait};
use serde::Serialize;

// ---------------------------------------------------------------------------
// 试走路线、占格以后
// ---------------------------------------------------------------------------

/// 出击预演 (`Engine::preview_sortie`): what a `Command::Sortie` with these anchors would do.
pub struct SortieForecast {
    /// The whole route, the way between the anchors filled in (empty when refused).
    pub route: Vec<Cell>,
    /// Why the order would be refused.
    pub error: Option<String>,
    /// The trip it would walk if it left now (the order accepted); its `closed` says whether it
    /// comes back around to ground of ours.
    pub trip: Option<Trip>,
    /// It would stay at home first, and why (`routes::waiting`).
    pub wait: Option<Wait>,
    /// Tiles other squads hold against this route (`routes::locks`), with the squad holding it.
    pub locks: Vec<(Cell, u32)>,
    /// 循环出击: the route run several laps ahead (`laps`).
    pub laps: Option<LapsPreview>,
    /// 派塔: what goes on the trip out of a place kept for it (`State::home`), with that place's
    /// tile and how many surges come in within its reach of that tile before the trip is back
    /// ([`away_surges`]).
    pub away: Vec<Away>,
}

/// Something that marches out of a tile's building place: who, from which tile, and how many
/// surges it misses there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Away {
    pub id: u32,
    pub tile: Cell,
    pub surges: u32,
}

/// The surges that come in between `from` and `to` (both included: the trip is out then) on the
/// border tiles of ours within `reach` of `tile` (the tiles a building there stands with the
/// defenders of): how many a building marching out of `tile` is not there for.
pub fn away_surges(state: &GameState, tile: Cell, reach: i32, from: i64, to: i64) -> u32 {
    let cy = &state.cycle;
    let pace = crate::mech::pace::of(cy);
    crate::mech::world::border_tiles(cy)
        .into_iter()
        .filter(|&b| crate::data::board::manhattan(b, tile) <= reach)
        .map(|b| {
            let mut n = 0;
            let mut t = from - 1;
            loop {
                t = crate::mech::defense::next_surge_after(&pace, cy.paused_secs, b, t);
                if t > to {
                    break n;
                }
                n += 1;
            }
        })
        .sum()
}

/// What `Command::Sortie { squad, anchors, repeat }` would do if given now: the filled-in route,
/// the trip as it would go if the squad left now (planned the way the real trip is), whether it
/// would wait at home first, what other squads hold, and for a standing route the laps ahead.
pub fn sortie(state: &GameState, squad: u32, anchors: &[Cell], repeat: bool) -> SortieForecast {
    let (mut out, copy) = first(state, squad, anchors, repeat);
    let Some(copy) = copy else {
        return out;
    };
    if let Some(trip) = &out.trip {
        // 派塔: what leaves a building place kept for it, and the surges it misses there.
        let cy = &copy.cycle;
        out.away = cy
            .squad_fighters(squad)
            .filter_map(|e| {
                let tile = cy.tile_of(e.state.home?.container)?;
                let reach = content().facility(&e.def).map_or(0, |f| f.radius);
                Some(Away {
                    id: e.id.0,
                    tile,
                    surges: away_surges(&copy, tile, reach, trip.start, trip.end),
                })
            })
            .collect();
    }
    if repeat {
        out.laps = laps(state, squad, Some(anchors));
    }
    out
}

/// Whether the first trip of `Command::Sortie { squad, anchors, repeat }` would be a clean win:
/// the order taken, the trip not stopped on the way, and victory. Shares the order's checks and
/// the first trip's planning with [`sortie`] but not the laps ahead or what the player is shown
/// besides; for callers that only sort routes by that (the evaluation bots, #166).
pub fn first_trip_wins(state: &GameState, squad: u32, anchors: &[Cell], repeat: bool) -> bool {
    let (out, _) = first(state, squad, anchors, repeat);
    out.error.is_none()
        && out.trip.is_some_and(|t| {
            t.stopped_at.is_none() && t.outcome == crate::mech::battle::report::Outcome::Victory
        })
}

/// [`sortie`] up to the first trip (no laps, nothing away), with the copy it was planned on.
fn first(
    state: &GameState,
    squad: u32,
    anchors: &[Cell],
    repeat: bool,
) -> (SortieForecast, Option<GameState>) {
    let locks = crate::mech::routes::locks(&state.cycle, squad, repeat);
    let mut out = SortieForecast {
        route: vec![],
        error: None,
        trip: None,
        wait: None,
        locks,
        laps: None,
        away: vec![],
    };
    let cmd = crate::mech::intent::Command::Sortie {
        squad,
        anchors: anchors.to_vec(),
        repeat,
    };
    if let Err(error) = crate::mech::unlocks::available(state, &cmd) {
        out.error = Some(error);
        return (out, None);
    }
    let mut copy = state.scratch();
    copy.tide_log = Some(Vec::new());
    copy.trace = None;
    // The next trip goes with the lineup, and what people carry, held for when it is back
    // (回来后生效).
    if copy
        .cycle
        .squad(squad)
        .is_some_and(|s| s.pending.is_some() || !s.refits.is_empty())
    {
        copy.squad_mut(squad).unwrap().trip = None;
        crate::mech::routes::take_pending(&mut copy, squad);
        crate::mech::routes::take_refits(&mut copy, squad);
    }
    if let Err(e) = crate::mech::squads::order(&mut copy, squad, anchors, repeat) {
        out.error = Some(e);
        return (out, None);
    }
    let Some(sq) = copy.squad_mut(squad) else {
        return (out, None);
    };
    // As if it left now: the trip under way called off, the route given walked first.
    sq.trip = None;
    if repeat {
        sq.once = None;
    }
    out.route = sq.next_route().to_vec();
    if out.route.is_empty() {
        return (out, None);
    }
    out.wait = crate::mech::routes::waiting(&copy, squad);
    let t = copy.time;
    out.trip = crate::mech::routes::plan_trip(&mut copy, squad, t);
    (out, Some(copy))
}

/// What the surges on a claimable tile would do once it is claimed. The claim line shows it, so
/// the cost of a claim is seen before leaving, not after (docs/design-v2-outline.md 原则 5).
pub fn claim(state: &GameState, tile: Cell) -> ClaimForecast {
    use crate::mech::query::Post;
    let mut s = state.scratch();
    s.trace = None;
    if crate::mech::territory::claim(&mut s, tile).is_err() {
        return ClaimForecast::Holds;
    }
    let holds = |op: Option<Option<u32>>| {
        field::surge(&s, tile, op, false)
            .map(|(r, _)| r.won())
            .unwrap_or(true)
    };
    if holds(None) {
        return ClaimForecast::Holds;
    }
    let cy = &s.cycle;
    let idle = cy.idle_operatives();
    let squad = cy
        .operatives()
        .filter(|o| matches!(cy.post(o), Post::Squad { .. }));
    let guard = idle
        .chain(squad)
        .map(|o| o.id.0)
        .filter(|id| crate::mech::routes::out_with(&s, *id).is_none())
        .find(|id| holds(Some(Some(*id))));
    guard
        .map(ClaimForecast::Guard)
        .unwrap_or(ClaimForecast::Falls)
}

// ---------------------------------------------------------------------------
// 守军候选
// ---------------------------------------------------------------------------

/// One candidate for a tile's garrison with the next surge fought out in advance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GarrisonForecast {
    /// Who stands there: an operative, or `None` for nobody (the militia alone).
    pub op: Option<u32>,
    pub held: bool,
    pub lost_wave: Option<u8>,
    pub total_waves: u8,
    pub rounds: u32,
    pub hp_left_pct: i32,
    pub warden_gain: i32,
}

/// Every candidate for `tile`'s garrison (nobody first, then the operatives in roster order; the
/// ones the tile would not be attacked with left out), holding first, then the later the lost
/// wave, then the more health left.
pub fn garrison(state: &GameState, tile: Cell) -> Vec<GarrisonForecast> {
    let cy = &state.cycle;
    let mut out = Vec::new();
    let summarize = |op: Option<u32>, r: &BattleReport| {
        let (hp, max) = r
            .units
            .iter()
            .filter(|u| u.side == crate::mech::battle::report::Side::Ally)
            .fold((0, 0), |a, u| (a.0 + u.hp.max(0), a.1 + u.max_hp));
        GarrisonForecast {
            op,
            held: r.won(),
            lost_wave: r.lost_wave,
            total_waves: r.total_waves,
            rounds: r.rounds,
            hp_left_pct: if max > 0 { hp * 100 / max } else { 0 },
            warden_gain: r.warden_gain,
        }
    };
    if let Some((r, _)) = field::surge(state, tile, Some(None), false) {
        out.push(summarize(None, &r));
    }
    for o in cy.operatives() {
        let Some((r, _)) = field::surge(state, tile, Some(Some(o.id.0)), false) else {
            continue;
        };
        out.push(summarize(Some(o.id.0), &r));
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

// ---------------------------------------------------------------------------
// 整圈连算
// ---------------------------------------------------------------------------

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
    pub tile: Option<Cell>,
    /// The party's health when it is back, percent.
    pub hp_pct: i32,
    pub down: u32,
    /// How long the lap takes, seconds, with the wait for the downed to stand up before the next
    /// one sets out.
    pub secs: i64,
    /// What the lap brings home.
    pub loot: crate::data::Resources,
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

/// The lap's verdict, the number of the fight it stops at, and the health it comes back with.
pub fn verdict(trip: &Trip) -> (Verdict, Option<u32>, i32, u32) {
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
    if trip.outcome != crate::mech::battle::report::Outcome::Victory {
        return (Verdict::Lost, Some(fights.max(1)), hp, down);
    }
    if down > 0 {
        return (Verdict::Losses, None, hp, down);
    }
    (Verdict::Clear, None, hp, down)
}

/// 整圈连算: the squad's standing route (or the one through `anchors` taken up now) run
/// `balance.lap_preview` laps ahead on a copy of the game, the way the clock plays them: a lap
/// comes back, the 用药线 (when it is on) heals the squad, the downed are waited for, the next lap
/// sets out. The laps' loot, time and medicine give the route's net output per hour.
pub fn laps(state: &GameState, squad: u32, anchors: Option<&[Cell]>) -> Option<LapsPreview> {
    use crate::data::hooks::RULE_AUTO_MEDICATE;
    use crate::mech::medic;
    let sq = state.cycle.squad(squad)?;
    if anchors.is_none() && sq.route.is_empty() {
        return None;
    }
    let b = balance();
    let mut copy = state.scratch();
    copy.tide_log = Some(Vec::new());
    copy.trace = None;
    // A lap under way comes back first (and the lineup held for then takes over, `commit_trip`).
    if let Some(a) = anchors {
        // Taken up now: the trip under way is called off, so a held lineup goes at once.
        let s = copy.cycle.squad(squad)?;
        if s.pending.is_some() || !s.refits.is_empty() {
            copy.squad_mut(squad)?.trip = None;
            crate::mech::routes::take_pending(&mut copy, squad);
            crate::mech::routes::take_refits(&mut copy, squad);
        }
        crate::mech::squads::order(&mut copy, squad, a, true).ok()?;
        copy.squad_mut(squad)?.trip = None;
    }
    // Only the standing route's laps: a one-off waiting to go is left out.
    copy.squad_mut(squad)?.once = None;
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
    let mut skipped = false;
    // Heal the squad as the 用药线 would once a lap is back; the medicine it took.
    let heal = |copy: &mut GameState, skipped: &mut bool| -> i64 {
        if !medicate {
            return 0;
        }
        let healing = Res::with(ResRole::Healing);
        let before = crate::mech::ledger::read(&copy.cycle, healing);
        medic::med_line(copy);
        let line = copy.org.med_line.below_pct as i64;
        *skipped |= copy.cycle.members(squad).any(|id| {
            medic::health(copy, id)
                .is_some_and(|h| !h.down && !h.away && (h.hp as i64) * 100 < line * h.max as i64)
        });
        before - crate::mech::ledger::read(&copy.cycle, healing)
    };
    let mut laps: Vec<Lap> = vec![];
    let mut steady = false;
    let mut before: Option<std::collections::BTreeMap<u32, crate::mech::state::Hurt>> = None;
    for _ in 0..b.lap_preview {
        if copy.cycle.squad(squad)?.trip.is_none() {
            let t = copy.time;
            if !crate::mech::routes::try_start(&mut copy, squad, t) {
                // Nobody standing: the squad waits for the first of its downed to get up.
                let up = copy
                    .cycle
                    .members(squad)
                    .filter_map(|id| copy.op(id))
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
        // The lap under way was planned before this engine was loaded (its chain is not kept
        // in a save), or it is a one-off: it only moves the clock.
        let known = !trip.chain.is_empty() && trip.once.is_none();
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
    let spare =
        (crate::mech::ledger::read(&state.cycle, healing) - state.org.med_line.reserve).max(0);
    // Hours of stock x100 = spare x100 x100 / burn; laps = that x 3600 / lap_secs / 100.
    let left = spare * 100 * 3600 / burn / lap_secs.max(1);
    (left < balance().lap_med_warn as i64).then_some(left as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_claim_forecast_names_who_holds_and_they_do() {
        use crate::mech::sim;
        for seed in 0..4u64 {
            let mut s = sim::new_game(seed, 1_000_000_000 - 1_000_000_000 % 3600, "test");
            sim::choose_map(&mut s, 0).unwrap();
            for tile in crate::mech::world::claimable_tiles(&s) {
                let f = claim(&s, tile);
                let mut c = s.clone();
                let guard = match f {
                    ClaimForecast::Guard(op) => Some(op),
                    _ => None,
                };
                crate::mech::territory::claim_with(&mut c, tile, guard).unwrap();
                let held = field::surge(&c, tile, None, false).map(|(r, _)| r.won());
                match f {
                    ClaimForecast::Falls => assert_eq!(held, Some(false), "{seed}/{tile}"),
                    _ => assert_ne!(held, Some(false), "{seed}/{tile}: {f:?}"),
                }
            }
        }
    }
}
