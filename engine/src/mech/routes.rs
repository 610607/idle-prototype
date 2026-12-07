//! **旧玩法**（#392，2026-12-07）：守的是旧的大地图挂机和旧教学关，最小环（据点 + 小镇 + 地下城）跑通后再删；
//! 新功能别再往这里接。
//!
//! Routes (巡): a squad walks a chain of adjacent tiles out from the territory and back, fighting a
//! deterministic battle on every unowned tile. Wins push wardenship up; owned border tiles on the way
//! get patrolled back up. With the map unchanged a trip always takes the same time and yields the same
//! result, so offline trips are just repeated.
//!
//! Design v2: a squad only fights what it surely wins. At the first tile it would not win it turns
//! back (`Trip::stopped_at`) and keeps patrolling the ground behind it, so idle offense never loses.
//! Fighting through anyway is the player's call (`Command::Assault`), and a lost hard fight rests.

use crate::data::board;
use crate::data::event::{Event, EventKind as Happened};
use crate::data::sentence::Switch;
use crate::data::{balance, content, Resources};
use crate::kernel::geom::Cell;
use crate::mech::battle;
use crate::mech::battle::report::{BattleInput, Outcome, UnitSpec};
use crate::mech::field::{self, Lineup, Occasion};
use crate::mech::operative;
use crate::mech::state::{
    Cycle, EventKind, GameState, Hurt, SpecialKind, Spot, Station, TileResult, Trip, Wait, WaitKind,
};
use crate::mech::unit;
use crate::mech::unit::entering;
use crate::mech::world;
use crate::rules::walk::Flow;
use crate::{l10n, t, txt};
use std::collections::BTreeMap;

pub fn squad_effect(
    state: &GameState,
    members: &[u32],
    f: impl Fn(&Switch) -> bool + Copy,
) -> bool {
    members
        .iter()
        .filter_map(|id| state.op(*id))
        .any(|o| operative::has_map_effect(o, state.cycle.equipment(o), f))
}

/// Whether this map's routes walk through tiles that are claimable but not claimed yet
/// (`MapDef::pass_claimable`) instead of fighting them again.
pub fn passes_claimable(cy: &crate::mech::state::Cycle) -> bool {
    cy.map
        .as_deref()
        .and_then(|m| content().map(m))
        .is_some_and(|m| m.pass_claimable)
}

/// Whether lingering tags stay on from one route fight to the next now: the map says so and the
/// script entry it names has fired (`MapDef::carry_tags`).
pub fn carries_tags(state: &GameState) -> bool {
    state
        .cycle
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .and_then(|m| m.carry_tags.as_deref())
        .is_some_and(|id| {
            let script = state.cycle.script.as_ref();
            script.is_some_and(|s| s.fired.iter().any(|x| x == id))
        })
}

/// What lingers (`TagDef::lingers`) on a unit after a fight: of each such tag, what it still
/// carries or what landed on it during the fight, whichever is more (a short fight ends before
/// the stacks wear off; they keep working on the way), at most the tag's cap.
pub fn lingering(
    end: &crate::data::Stacks,
    received: &crate::data::Stacks,
) -> Vec<(crate::data::Tag, i32)> {
    content()
        .tags
        .iter()
        .filter(|d| d.lingers())
        .map(|d| (d.id, end[d.id.idx()].max(received[d.id.idx()]).min(d.max)))
        .filter(|(_, n)| *n > 0)
        .collect()
}

pub fn validate(state: &GameState, members: &[u32], route: &[Cell]) -> Result<(), String> {
    let b = balance();
    let cy = &state.cycle;
    if route.is_empty() {
        return Ok(());
    }
    if route.len() > b.route_max_len {
        return Err(t!("err.route_too_long", n = b.route_max_len));
    }
    let cross = squad_effect(state, members, |e| *e == Switch::CrossBarrier);
    let fog = squad_effect(state, members, |e| *e == Switch::FogWalk);
    for (k, &i) in route.iter().enumerate() {
        if i as usize >= cy.tile_count() {
            return Err(t!("err.no_tile"));
        }
        let t = cy.tile(i);
        if !t.passable() && !cross {
            return Err(t!("err.route_barrier", tile = board::said(i)));
        }
        if !t.revealed() && !fog {
            return Err(t!("err.route_fog", tile = board::said(i)));
        }
        if route[..k].contains(&i) {
            return Err(t!("err.route_repeat"));
        }
        if k == 0 {
            let ok = cy.is_owned(i) || board::neighbors(i).any(|n| cy.is_owned(n));
            if !ok {
                return Err(t!("err.route_start"));
            }
        } else if !board::adjacent(route[k - 1], i) {
            return Err(t!("err.route_adjacent"));
        }
    }
    Ok(())
}

/// 环线: how a route comes back to ground of ours without walking its way again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closure {
    /// The ground of ours it sets out from (the first tile, or the one next to it).
    pub base: Cell,
    /// Steps from the last tile back to `base` over ground of ours: one when the last tile is
    /// next to `base`, more when it comes back onto another tile of the same stretch.
    pub steps: i64,
}

/// 环线: the ground of ours (not in alert) a route comes back to without walking its way
/// again. `None`: an out-and-back route, the way home is the way out.
pub fn anchor(cy: &Cycle, route: &[Cell]) -> Option<Cell> {
    closure(cy, route).map(|c| c.base)
}

/// How the route closes (`Closure`), with ground of ours in alert not counted.
pub fn closure(cy: &Cycle, route: &[Cell]) -> Option<Closure> {
    closure_by(cy.tile_count(), route, |w| {
        cy.is_owned(w) && !cy.is_alert(w)
    })
}

/// The route closes when its last tile is next to ground of ours (`home`) that is joined, over
/// ground of ours off the route, to the ground it set out from: the first tile when that is ours,
/// else a tile of ours next to it. The walk back over our ground counts by its tiles; it is taken
/// only when it is no longer than the route itself (else the squad walks its way back), and the
/// whole ring has four tiles or more (no stepping out and straight back).
fn closure_by(n: usize, route: &[Cell], home: impl Fn(Cell) -> bool) -> Option<Closure> {
    let (&first, &last) = (route.first()?, route.last()?);
    let at_home = home(first);
    let starts: Vec<Cell> = if at_home {
        vec![first]
    } else {
        board::neighbors(first)
            .filter(|&w| home(w) && !route.contains(&w))
            .collect()
    };
    if starts.is_empty() {
        return None;
    }
    // Over ground of ours off the route (the start itself may be the first tile).
    let walk = |w: Cell| home(w) && (!route.contains(&w) || (at_home && w == first));
    let mut dist: Vec<Option<i64>> = vec![None; n];
    let mut queue = std::collections::VecDeque::new();
    for w in board::neighbors(last).filter(|&w| walk(w)) {
        if dist[w as usize].is_none() {
            dist[w as usize] = Some(1);
            queue.push_back(w);
        }
    }
    let mut found: Option<Closure> = None;
    while let Some(u) = queue.pop_front() {
        let d = dist[u as usize].unwrap_or(0);
        if starts.contains(&u) {
            found = Some(Closure { base: u, steps: d });
            break;
        }
        // The first tile of the route is only ever the end of the way back.
        if at_home && u == first {
            continue;
        }
        for v in board::neighbors(u) {
            if walk(v) && dist[v as usize].is_none() {
                dist[v as usize] = Some(d + 1);
                queue.push_back(v);
            }
        }
    }
    let c = found?;
    let len = route.len() as i64;
    // Moves around the ring: along the route, out from the base, back to it.
    let ring = (len - 1) + (!at_home) as i64 + c.steps;
    (ring >= 4 && c.steps <= len).then_some(c)
}

/// The ground of ours a 环线 would come back to if it were not in alert: `Some` for a ring that
/// has lost its footing (every tile it could close on is in alert), `None` for a ring that still
/// closes and for a route that never was one.
pub fn lost_ground(cy: &Cycle, route: &[Cell]) -> Option<Cell> {
    if anchor(cy, route).is_some() {
        return None;
    }
    closure_by(cy.tile_count(), route, |w| cy.is_owned(w)).map(|c| c.base)
}

/// 暗轨调防: how many steps from headquarters the ground a route sets out from is, when that
/// ground is an outpost (ours, not in alert, and cut off from headquarters: no way there over
/// ground of ours). `None` for a route that sets out from the ground around headquarters.
pub fn outpost(cy: &Cycle, route: &[Cell]) -> Option<i64> {
    let &first = route.first()?;
    let home = |w: Cell| cy.is_owned(w) && !cy.is_alert(w);
    let base = anchor(cy, route)
        .or_else(|| home(first).then_some(first))
        .or_else(|| board::neighbors(first).find(|&w| home(w)))?;
    let hq = crate::mech::cost::hq(cy);
    let mut seen = vec![hq];
    let mut k = 0;
    while k < seen.len() {
        if seen[k] == base {
            return None;
        }
        for n in board::neighbors(seen[k]) {
            if cy.is_owned(n) && !seen.contains(&n) {
                seen.push(n);
            }
        }
        k += 1;
    }
    Some(board::manhattan(hq, base) as i64)
}

/// The smallest 环线 through `tile`: the 2×2 blocks holding it and one tile of ours (not in
/// alert), as routes over the other three, starting next to ours.
pub fn rings(cy: &Cycle, tile: Cell) -> Vec<Vec<Cell>> {
    let (x, y) = board::xy(tile);
    let mut out = vec![];
    for (dx, dy) in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
        // The block clockwise from its top-left corner.
        let cells: Vec<Cell> = [(0, 0), (1, 0), (1, 1), (0, 1)]
            .into_iter()
            .filter_map(|(a, b)| board::idx(x + dx + a, y + dy + b))
            .collect();
        if cells.len() < 4 {
            continue;
        }
        for k in 0..4 {
            if !cy.is_owned(cells[k]) || cy.is_alert(cells[k]) {
                continue;
            }
            let route: Vec<Cell> = (1..4).map(|j| cells[(k + j) % 4]).collect();
            if route.contains(&tile) && anchor(cy, &route).is_some() {
                out.push(route.iter().rev().copied().collect());
                out.push(route);
            }
        }
    }
    out
}

/// 多队互斥: the tiles other squads hold against a route of `squad`, each with the squad that
/// holds it. A tile not ours on any route of another squad (its standing route, or a one-off
/// waiting or under way) is held against every route; a standing route (`repeat`) also keeps
/// off every tile of the other standing routes, ground of ours included. A one-off may cross
/// another squad's standing route on ground of ours.
pub fn locks(cy: &Cycle, squad: u32, repeat: bool) -> Vec<(Cell, u32)> {
    let mut out: Vec<(Cell, u32)> = Vec::new();
    for s in cy.squads().filter(|s| s.id != squad) {
        let ones = s
            .once
            .iter()
            .chain(s.trip.as_ref().and_then(|t| t.once.as_ref()))
            .flat_map(|l| l.route.iter().map(|&i| (i, false)));
        let standing = s.route.iter().map(|&i| (i, true));
        for (i, on_loop) in standing.chain(ones) {
            let held = !cy.is_owned(i) || (repeat && on_loop);
            if held && !out.iter().any(|(t, _)| *t == i) {
                out.push((i, s.id));
            }
        }
    }
    out
}

/// A route of `squad` may not step on what other squads hold (`locks`).
pub fn exclusive(
    state: &GameState,
    squad: u32,
    route: &[Cell],
    repeat: bool,
) -> Result<(), String> {
    let cy = &state.cycle;
    let locks = locks(cy, squad, repeat);
    if let Some(&(i, by)) = route
        .iter()
        .find_map(|i| locks.iter().find(|(t, _)| t == i))
    {
        let name = cy.squad(by).map(|s| s.said()).unwrap_or_default();
        return Err(t!("err.route_taken", tile = board::said(i), squad = name));
    }
    Ok(())
}

/// Nothing left to fight there: owned, won over (claimable), a sealed core, or a barrier the
/// squad walks across. The way between anchors goes around fights where it can.
pub fn cleared(cy: &Cycle, i: Cell) -> bool {
    let (t, owned) = cy.plot(i);
    owned
        || (t.claimable_kind() && t.warden >= balance().warden_max)
        || !t.passable()
        || (t.special == Some(SpecialKind::Core) && t.special_done)
}

/// Whether a trip fights on this tile (as `plan_trip` walks it): not ours, passable, not a sealed
/// core, not a claimable tile this map walks through.
pub fn fights_on(cy: &Cycle, i: Cell) -> bool {
    let (t, owned) = cy.plot(i);
    !owned
        && t.passable()
        && !(t.special == Some(SpecialKind::Core) && t.special_done)
        && !(passes_claimable(cy) && cy.is_claimable(i))
}

/// 锚点补路 (`Command::Sortie`): the whole route through `anchors`, in order. The first anchor is
/// reached from the territory over tiles not ours (unless it is ours or next to ours); between
/// two anchors not next to each other the way is filled in. A filled-in way never steps on a
/// tile already on the route or on a later anchor, goes around barriers and the fog (unless the
/// squad crosses them) and around what other squads hold (`locks`), and takes the fewest fights,
/// then the fewest steps; ties go to the lower tile index, so the same board always fills the
/// same way. Anchors that are each next to the one before give exactly those tiles.
pub fn fill(
    state: &GameState,
    squad: u32,
    anchors: &[Cell],
    repeat: bool,
) -> Result<Vec<Cell>, String> {
    let members = next_members(state, squad);
    fill_for(state, squad, &members, anchors, repeat)
}

pub(super) fn fill_for(
    state: &GameState,
    squad: u32,
    members: &[u32],
    anchors: &[Cell],
    repeat: bool,
) -> Result<Vec<Cell>, String> {
    let cy = &state.cycle;
    let n = cy.tile_count();
    let cross = squad_effect(state, members, |e| *e == Switch::CrossBarrier);
    let fog = squad_effect(state, members, |e| *e == Switch::FogWalk);
    let locks = locks(cy, squad, repeat);
    let locked = |i: Cell| locks.iter().find(|(t, _)| *t == i).map(|(_, s)| *s);
    for (k, &a) in anchors.iter().enumerate() {
        if a as usize >= n {
            return Err(t!("err.no_tile"));
        }
        let t = cy.tile(a);
        if !t.passable() && !cross {
            return Err(t!("err.route_barrier", tile = board::said(a)));
        }
        if !t.revealed() && !fog {
            return Err(t!("err.route_fog", tile = board::said(a)));
        }
        if anchors[..k].contains(&a) {
            return Err(t!("err.route_repeat"));
        }
        if let Some(by) = locked(a) {
            let name = cy.squad(by).map(|s| s.said()).unwrap_or_default();
            return Err(t!("err.route_taken", tile = board::said(a), squad = name));
        }
    }
    let enterable = |i: Cell| {
        let t = cy.tile(i);
        (t.passable() || cross) && (t.revealed() || fog) && locked(i).is_none()
    };
    let mut route: Vec<Cell> = Vec::new();
    for (k, &a) in anchors.iter().enumerate() {
        let later = &anchors[k + 1..];
        let free = |v: Cell| v == a || (enterable(v) && !route.contains(&v) && !later.contains(&v));
        let way = match route.last() {
            None if cy.is_owned(a) || board::neighbors(a).any(|w| cy.is_owned(w)) => Some(vec![a]),
            // From the territory: start next to ground of ours, walk tiles not ours.
            None => {
                let sources: Vec<Cell> = (0..n as Cell)
                    .filter(|&i| cy.is_owned(i))
                    .flat_map(board::neighbors)
                    .filter(|&v| !cy.is_owned(v) && free(v))
                    .collect();
                shortest(cy, &sources, a, |v| !cy.is_owned(v) && free(v))
            }
            Some(&from) if board::adjacent(from, a) => Some(vec![a]),
            Some(&from) => {
                let sources: Vec<Cell> = board::neighbors(from).filter(|&v| free(v)).collect();
                shortest(cy, &sources, a, free)
            }
        };
        let way = way.ok_or_else(|| t!("err.route_no_way", tile = board::said(a)))?;
        route.extend(way);
    }
    let max = balance().route_max_len;
    if route.len() > max {
        return Err(t!("err.route_too_long", n = max));
    }
    Ok(route)
}

/// 界城的格子当一张图（`rules::space`）：挨着的是棋盘上的四邻，`ok` 说能不能进（迷雾、屏障、
/// 别队锁路、路线上已有的格子都由调用的一方挂进来），走进一格先算打不打仗（`cleared` 的不打），
/// 再算一步。
struct Board<'a, F> {
    cy: &'a Cycle,
    ok: F,
}

/// 走一段路的花费：先比打几仗，再比走几步。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Way {
    fights: u32,
    steps: u32,
}

impl std::ops::Add for Way {
    type Output = Way;
    fn add(self, o: Way) -> Way {
        Way {
            fights: self.fights + o.fights,
            steps: self.steps + o.steps,
        }
    }
}

impl<F: Fn(Cell) -> bool> crate::rules::space::Graph for Board<'_, F> {
    type Cost = Way;
    fn size(&self) -> usize {
        self.cy.tile_count()
    }
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        board::neighbors(u as Cell).map(|c| c as usize)
    }
    fn enter(&self, v: usize) -> Option<Way> {
        let v = v as Cell;
        (self.ok)(v).then(|| Way {
            fights: (!cleared(self.cy, v)) as u32,
            steps: 1,
        })
    }
}

/// The cheapest way from any of `sources` (each one step in) to `target` over tiles `ok` allows:
/// fewest fights (`cleared` tiles cost none), then fewest steps, ties to the lower index. The
/// tiles in walking order, the first a source, the last `target`. The search itself is
/// `rules::space::shortest`; the sources are ones `ok` allows.
fn shortest(
    cy: &Cycle,
    sources: &[Cell],
    target: Cell,
    ok: impl Fn(Cell) -> bool,
) -> Option<Vec<Cell>> {
    let sources: Vec<usize> = sources.iter().map(|&v| v as usize).collect();
    let way = crate::rules::space::shortest(&Board { cy, ok }, &sources, target as usize)?;
    Some(way.into_iter().map(|v| v as Cell).collect())
}

/// 在家等: why a squad with a route to walk stays at home now. With the 用药线 on, someone
/// down or below it whom it could not heal: the squad waits for medicine or rest and sets out by
/// itself once everyone is over the line. Without it, only a squad with nobody standing waits.
pub fn waiting(state: &GameState, squad: u32) -> Option<Wait> {
    let cy = &state.cycle;
    if cy.members(squad).next().is_none() {
        return None;
    }
    let medicate = state
        .org
        .rules
        .get(crate::data::hooks::RULE_AUTO_MEDICATE)
        .copied()
        .unwrap_or(false);
    if medicate {
        let line = state.org.med_line.below_pct as i64;
        for id in cy.members(squad) {
            let Some(h) = crate::mech::medic::health(state, id) else {
                continue;
            };
            if !h.away && (h.down || (h.hp as i64) * 100 < line * h.max as i64) {
                return Some(Wait {
                    kind: WaitKind::Hurt,
                    op: Some(id),
                });
            }
        }
    }
    if cy.squad_fighters(squad).all(|o| o.fighter().down) {
        return Some(Wait {
            kind: WaitKind::Down,
            op: None,
        });
    }
    None
}

/// The fight for `tile` on a route: the squad's lineup and the tile's waves, handed to the field.
pub fn route_battle(
    state: &GameState,
    members: &[UnitSpec],
    tile: Cell,
    record: bool,
) -> BattleInput {
    let occasion = Occasion::Route { tile };
    let theirs = field::foes(state, &occasion)
        .map(|f| f.0)
        .unwrap_or_default();
    field::stage(state, &occasion, Lineup::of(members), theirs, record)
}

/// Replay the fight for `tile` from a squad's running or last trip with the full cause-chain log.
pub fn replay(
    state: &GameState,
    squad: u32,
    tile: Cell,
) -> Option<crate::mech::battle::report::BattleReport> {
    let s = state.cycle.squad(squad)?;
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

fn tile_loot(state: &mut GameState, tile: Cell, drops: &mut Vec<String>) -> Resources {
    let b = balance();
    let c = content();
    let t = state.cycle.tile(tile);
    let r = crate::mech::pressure::attack_level(&state.cycle, tile) as i64;
    let mut loot = Resources::default();
    match (t.terrain, t.special) {
        (crate::mech::state::Terrain::Rift, _) => {
            loot.add(&b.loot_rift.map(|v| v * r));
            if state
                .rng
                .chance_bp(b.equip_drop_bp + r as i32 * b.equip_drop_level_bp)
            {
                let weights: Vec<i32> = c
                    .equipment
                    .iter()
                    .map(|e| b.equip_drop_weights[e.rarity.clamp(0, 3) as usize])
                    .collect();
                if let Some(i) = state.rng.pick_weighted(&weights) {
                    drops.push(c.equipment[i].id.clone());
                }
            }
        }
        (_, Some(SpecialKind::Cache)) if !t.special_done => {
            loot.add(&b.cache);
        }
        (_, Some(SpecialKind::Clue)) if !t.special_done => {
            loot.add(&b.clue);
        }
        (_, Some(SpecialKind::Core)) => {}
        _ => loot.add(&b.loot_city.map(|v| v * r)),
    }
    // 收入按环成倍涨（#197）。
    if let Some(bp) =
        crate::mech::cost::by_index(&crate::mech::cost::of(&state.cycle).loot_level_bp, r as i32)
    {
        loot = loot.map(|v| v * bp / 10_000);
    }
    loot
}

/// 一趟的逐步走法（#204）：走进一格时发生的事（路过、打仗、停下），和到这一格为止攒下的东西。
/// `plan_trip` 出发时用它一格一格走完整条路线（跳跃），再收成一趟。
struct TripWalk {
    // 出发时定下的：节奏、小队、强行出发、能否穿过已收服的格、标签能否带着走、路过表。
    pace: crate::data::maps::Pace,
    squad: crate::mech::state::Squad,
    forced: bool,
    pass: bool,
    carry: bool,
    passing: Vec<(Cell, &'static crate::data::ReactionDef)>,
    // 一路攒下的。
    party: Vec<Member>,
    healed_at: Vec<Cell>,
    passed_at: Vec<(Cell, String)>,
    stop_hp: bool,
    walked: Vec<Cell>,
    results: Vec<TileResult>,
    travel: i64,
    rounds: u32,
    loot: Resources,
    drops: Vec<String>,
    outcome: Outcome,
    counters: BTreeMap<u32, BTreeMap<String, i32>>,
    inputs: Vec<(Cell, BattleInput)>,
    chain: Vec<crate::mech::state::Station>,
    stopped_at: Option<Cell>,
    stop_report: Option<u32>,
    stop_outcome: Option<Outcome>,
    stop_shields: crate::mech::battle::report::ShieldRead,
    stop_trouble: Option<crate::mech::battle::report::Trouble>,
    patrolled: i64,
    /// What passing put on the next fight's foes.
    foe_gifts: Vec<(crate::data::Tag, i32)>,
    /// Banked loot (中途入库).
    banked: Option<(Resources, usize)>,
    /// The reactions of each fight fought, in the order of `results`.
    fought_rx: Vec<Vec<(String, u32)>>,
}

impl crate::rules::walk::Walker<GameState> for TripWalk {
    /// 走进路线上的一格：自己的地、穿过的地只是走过（路过的建筑碰上小队）；要打的格子打一仗，
    /// 打不赢就停在它前面，输了就停在那里。
    fn enter(&mut self, state: &mut GameState, tile: usize) -> Flow {
        let tile = tile as Cell;
        let TripWalk {
            pace,
            squad,
            forced,
            pass,
            carry,
            passing,
            party,
            healed_at,
            passed_at,
            stop_hp,
            walked,
            results,
            travel,
            rounds,
            loot,
            drops,
            outcome,
            counters,
            inputs,
            chain,
            stopped_at,
            stop_report,
            stop_outcome,
            stop_shields,
            stop_trouble,
            patrolled,
            foe_gifts,
            banked,
            fought_rx,
        } = self;
        let (forced, pass, carry) = (*forced, *pass, *carry);
        let t = state.cycle.tile(tile).clone();
        let held = state.cycle.is_owned(tile);
        let step = if held {
            pace.travel_owned
        } else {
            pace.travel_unowned
        };
        if pass && state.cycle.is_claimable(tile) {
            // Already won over: walk through, the claim is the player's to make.
            walked.push(tile);
            *travel += step;
            chain.push(station(&party, tile, false, false));
            return Flow::Go;
        }
        if held || !t.passable() || (t.special == Some(SpecialKind::Core) && t.special_done) {
            walked.push(tile);
            *travel += step;
            if held && world::is_border(&state.cycle, tile) {
                *patrolled += 1;
            }
            // 路过: the buildings here meet the squad (the rows `passes` put on this tile).
            let mut healed = false;
            let mut passed = Vec::new();
            for (_, r) in passing.iter().filter(|(at, _)| *at == tile) {
                let crate::data::ReactionRow::Pass(p) = &r.row else {
                    continue;
                };
                passed.push(r.id.clone());
                passed_at.push((tile, r.id.clone()));
                *state.cycle.rows_hit.entry(r.id.clone()).or_insert(0) += 1;
                healed |= pass_by(p, party, foe_gifts);
                if p.then
                    .contains(&crate::data::sentence::Outcome::Switch(Switch::Bank))
                {
                    *banked = Some((loot.clone(), drops.len()));
                }
            }
            if healed {
                healed_at.push(tile);
            }
            let mut st = station(&party, tile, false, healed);
            st.passed = passed;
            chain.push(st);
            return Flow::Go;
        }
        let specs: Vec<UnitSpec> = party
            .iter()
            .filter(|m| m.host.is_none())
            .filter_map(|m| unit_of(&party, m))
            .collect();
        if specs.is_empty() {
            *stopped_at = Some(tile);
            *stop_hp = true;
            return Flow::Halt;
        }
        // Fought with something passing gave: a tag that lasts the trip on someone standing, or
        // one waiting for the foes.
        let boosted = !foe_gifts.is_empty()
            || party
                .iter()
                .filter(|m| !m.hurt.down)
                .any(|m| m.hurt.tags.iter().any(|(t, _)| !t.def().lingers()));
        let mut input = route_battle(state, &specs, tile, false);
        gift_foe(&mut input, &foe_gifts);
        let report = battle::simulate(&input);
        if !report.won() && !forced {
            // Would the squad win it at full health? Then it stopped for lack of HP.
            let hurt = party.iter().any(|m| m.hurt.down || m.hurt.damage > 0);
            if hurt {
                let full: Vec<UnitSpec> = party
                    .iter()
                    .filter(|m| m.host.is_none())
                    .map(|m| full_of(&party, m))
                    .collect();
                let mut at_full = route_battle(state, &full, tile, false);
                gift_foe(&mut at_full, &foe_gifts);
                *stop_hp = battle::simulate(&at_full).won();
            }
            // Not a sure win: turn back in front of it (combat is deterministic, so this is the
            // fight the squad would have lost). Keep why, once per wall.
            *stopped_at = Some(tile);
            *stop_outcome = Some(report.outcome);
            *stop_shields = report.shields;
            *stop_trouble = report.trouble();
            // The same fight as last time (same wall, nothing fought before it, same health)
            // keeps its report number. Reports are not saved, so after a load (or once the
            // buffer dropped it) the report is put back under that number: whether a game was
            // saved and loaded in between never changes what happens next.
            let now_hp: BTreeMap<u32, Hurt> =
                party.iter().map(|m| (m.id, m.hurt.clone())).collect();
            *stop_report = squad
                .last
                .as_ref()
                .filter(|l| {
                    l.stopped_at == Some(tile)
                        && results.is_empty()
                        && l.results.is_empty()
                        && l.hp == now_hp
                })
                .and_then(|l| l.stop_report);
            let replay = || {
                let mut rec = input.clone();
                rec.record = true;
                battle::simulate(&rec)
            };
            match *stop_report {
                Some(id) => {
                    if !state.reports.iter().any(|(r, _)| *r == id) {
                        state.restore_report(id, replay);
                    }
                }
                None => *stop_report = Some(state.store_report(replay)),
            }
            inputs.push((tile, input));
            return Flow::Halt;
        }
        walked.push(tile);
        *travel += step;
        // What passing put on the foes went into this fight.
        foe_gifts.clear();
        // Filed in the codex when this fight is fought on the trip's timeline (`Trip::found`).
        fought_rx.push(report.reactions.clone());
        inputs.push((tile, input.clone()));
        *rounds += report.rounds;
        wound(party, &report, carry);
        let mut st = station(&party, tile, true, false);
        st.boosted = boosted;
        st.reactions = report.reactions.clone();
        st.foe_reactions = report.foe_reactions.iter().map(|x| x.1).sum();
        chain.push(st);
        for u in &report.units {
            if let Some(id) = u.entity.map(|e| e.0) {
                let e = counters.entry(id).or_default();
                let won = report.won().then(|| Event::new(Happened::RouteFightWon));
                for ev in operative::battle_events(u, won) {
                    crate::mech::bus::tally(e, &ev);
                }
            }
        }
        if report.won() {
            let l = tile_loot(state, tile, drops);
            loot.add(&l);
            results.push(TileResult {
                tile,
                outcome: report.outcome,
                rounds: report.rounds,
                report: None,
                boosted,
                shields: report.shields,
                trouble: report.trouble(),
            });
        } else {
            let rid = state.store_report(|| {
                let mut rec = input.clone();
                rec.record = true;
                battle::simulate(&rec)
            });
            results.push(TileResult {
                tile,
                outcome: report.outcome,
                rounds: report.rounds,
                report: Some(rid),
                boosted,
                shields: report.shields,
                trouble: report.trouble(),
            });
            *outcome = report.outcome;
            let y = report.yield_bp as i64;
            // 中途入库: what was banked on the way is kept whole; the rest is cut.
            let (kept, kept_drops) = banked.clone().unwrap_or_default();
            let mut rest = loot.clone();
            rest.sub(&kept);
            *loot = kept;
            loot.add(&rest.map(|v| v * y / 10_000));
            if *outcome == Outcome::Wipe {
                drops.truncate(kept_drops);
            }
            return Flow::Halt;
        }
        Flow::Go
    }
}

/// Plan the next trip for a squad starting at `start`: battles are fought now against the current
/// map; results are applied when the squad returns at `trip.end`.
pub fn plan_trip(state: &mut GameState, squad_id: u32, start: i64) -> Option<Trip> {
    let b = balance();
    let pace = crate::mech::pace::of(&state.cycle);
    let squad = state.cycle.squads().find(|s| s.id == squad_id)?.clone();
    let members: Vec<u32> = state.cycle.members(squad_id).collect();
    // A one-off waiting to go comes first; the standing route stays for the trips after it.
    let route = squad.next_route().to_vec();
    if route.is_empty() || members.is_empty() {
        return None;
    }
    if validate(state, &members, &route).is_err() {
        return None;
    }
    // Who goes: the members standing now, with their wounds (`mech::medic`). The downed stay home
    // on their timer; a squad with nobody standing does not set out.
    // Whoever rides in their slots goes along, wounds kept per head (`Member::host`).
    let mut party: Vec<Member> = Vec::new();
    for o in state
        .cycle
        .squad_fighters(squad_id)
        .filter(|o| !o.fighter().down)
    {
        join(state, o, None, &mut party);
    }
    if party.is_empty() {
        return None;
    }
    let forced = squad.force;
    if forced {
        if let Some(s) = state.squad_mut(squad_id) {
            s.force = false;
        }
    }
    // 暗轨调防: the first lap of a standing route based on an outpost takes the way there on
    // top (a one-off going first leaves it for that lap).
    let deploy = if squad.once.is_some() {
        0
    } else if squad.deploy {
        if let Some(s) = state.squad_mut(squad_id) {
            s.deploy = false;
        }
        outpost(&state.cycle, &route).unwrap_or(0) * b.deploy_step_secs
    } else {
        0
    };

    let pass = passes_claimable(&state.cycle);
    let carry = carries_tags(state);
    // 路过 (反应表的路过行): where on the route each origin tag meets the squad, once a lap.
    let passing = crate::mech::reactions::passes(&state.cycle, &route);
    let mut walk = TripWalk {
        pace,
        squad,
        forced,
        pass,
        carry,
        passing,
        party,
        healed_at: Vec::new(),
        passed_at: Vec::new(),
        stop_hp: false,
        walked: Vec::new(),
        results: Vec::new(),
        travel: 0,
        rounds: 0,
        loot: Resources::default(),
        drops: Vec::new(),
        outcome: Outcome::Victory,
        counters: BTreeMap::new(),
        inputs: Vec::new(),
        chain: Vec::new(),
        stopped_at: None,
        stop_report: None,
        stop_outcome: None,
        stop_shields: crate::mech::battle::report::ShieldRead::default(),
        stop_trouble: None,
        patrolled: 0,
        foe_gifts: Vec::new(),
        banked: None,
        fought_rx: Vec::new(),
    };
    // 整趟快算（#204 的跳跃）：出发时对着当前的局面一格一格走完。界城没有在半路改这一趟的
    // 规则（没人插手），所以和到每一格时再走（逐步）一样。
    let path: Vec<usize> = route.iter().map(|&t| t as usize).collect();
    crate::rules::walk::walk(&mut walk, state, &path);
    let TripWalk {
        squad: _,
        party,
        healed_at,
        passed_at,
        stop_hp,
        walked,
        results,
        travel,
        rounds,
        mut loot,
        drops,
        outcome,
        counters,
        inputs,
        chain,
        stopped_at,
        stop_report,
        stop_outcome,
        stop_shields,
        stop_trouble,
        patrolled,
        fought_rx,
        ..
    } = walk;
    let patrol = results.is_empty();
    if patrol {
        loot.add(&b.patrol_loot.map(|v| v * patrolled));
    }
    // 环线: the whole ring walked, the last steps are back over ground of ours to the ground it
    // started from, a step a tile; any other trip walks its way back.
    let ring = closure(&state.cycle, &route)
        .filter(|_| stopped_at.is_none() && walked.len() == route.len());
    let closed = ring.is_some();
    let duration = if let Some(c) = ring {
        pace.loop_secs(
            travel + c.steps * pace.travel_owned,
            results.len() as i64,
            rounds as i64,
        )
    } else {
        pace.trip_secs(travel, results.len() as i64, rounds as i64)
    };
    let mut trip = Trip {
        start,
        end: start + duration + deploy,
        deploy,
        results,
        walked,
        outcome,
        loot,
        drops,
        counters,
        inputs,
        chain,
        stopped_at,
        stop_report,
        stop_outcome,
        stop_shields,
        stop_trouble,
        forced,
        patrol,
        hp: party.into_iter().map(|m| (m.id, m.hurt)).collect(),
        stop_hp,
        healed_at,
        passed: passed_at,
        closed,
        once: None,
        found: Vec::new(),
    };
    // When each fight is over: its reactions are filed then (`file_found`).
    let ends: Vec<f64> = segments(&trip, &state.cycle.pace())
        .iter()
        .filter(|g| g.fight)
        .map(|g| g.t1)
        .collect();
    trip.found = fought_rx
        .into_iter()
        .zip(ends)
        .filter(|(rx, _)| !rx.is_empty())
        .map(|(reactions, end)| crate::mech::state::Found {
            at: (end.ceil() as i64).clamp(trip.start, trip.end),
            reactions,
        })
        .collect();
    Some(trip)
}

/// One stretch of a trip on its timeline: walking to a tile (or to the edge of it, `half`, when
/// a fight waits there), fighting at the edge of a tile (`fight`: the position stays), or the way
/// home (`to: None`). Times are game seconds with a fraction.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Segment {
    pub t0: f64,
    pub t1: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Cell>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub half: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fight: bool,
}

/// The trip as walks and fights in time: the timeline the board plays back and the codex files
/// reactions by. The engine only counts a trip's whole length (`Pace::trip_secs`: the walk there
/// and back plus each fight); this lays it out the same way: each fight gets what the pace counts
/// for it (`battle_secs`, or its rounds at `battle_round_secs`), up to four fifths of the trip
/// between them, and the rest is the walk, half out and half back, a step a tile. A fight sits at
/// the edge of its tile, after six tenths of the step there; a lost fight ends the way out.
pub fn segments(trip: &Trip, pace: &crate::data::maps::Pace) -> Vec<Segment> {
    let dur = (trip.end - trip.start).max(1) as f64;
    let mut secs: Vec<f64> = trip
        .results
        .iter()
        .map(|r| {
            if pace.battle_secs > 0 {
                pace.battle_secs as f64
            } else {
                r.rounds.max(1) as f64 * pace.battle_round_secs as f64
            }
        })
        .collect();
    let total: f64 = secs.iter().sum();
    let budget = total.min(dur * 0.8);
    if total > 0.0 {
        for x in secs.iter_mut() {
            *x = *x * budget / total;
        }
    }
    let fight_sum: f64 = secs.iter().sum();
    let path = &trip.walked;
    let step = if path.is_empty() {
        0.0
    } else {
        (dur - fight_sum) / 2.0 / path.len() as f64
    };
    let mut out = Vec::new();
    let mut t = trip.start as f64;
    let seg = |t0: f64, t1: f64, to: Option<Cell>, half: bool, fight: bool| Segment {
        t0,
        t1,
        to,
        half,
        fight,
    };
    for &tile in path {
        match trip.results.iter().position(|r| r.tile == tile) {
            Some(k) => {
                out.push(seg(t, t + step * 0.6, Some(tile), true, false));
                t += step * 0.6;
                out.push(seg(t, t + secs[k], Some(tile), true, true));
                t += secs[k];
                if trip.results[k].outcome != Outcome::Victory {
                    break;
                }
                out.push(seg(t, t + step * 0.4, Some(tile), false, false));
                t += step * 0.4;
            }
            None => {
                out.push(seg(t, t + step, Some(tile), false, false));
                t += step;
            }
        }
    }
    out.push(seg(t, trip.end as f64, None, false, false));
    out
}

/// File in the codex what the fights of a squad's trip set off up to `t` (`Trip::found`).
fn file_found(state: &mut GameState, squad_id: u32, t: i64) {
    let Some(trip) = state.squad_mut(squad_id).and_then(|q| q.trip.as_mut()) else {
        return;
    };
    let due: Vec<_> = trip.found.iter().filter(|f| f.at <= t).cloned().collect();
    if due.is_empty() {
        return;
    }
    trip.found.retain(|f| f.at > t);
    for f in due {
        crate::mech::doctrine::note_reactions(state, &f.reactions);
    }
}

/// 路过 one pass row: what it gives goes on everyone standing (to the cap of the tag) or waits for
/// the next fight's foes; what it does happens now. Whether it healed. “Everyone” is the squad
/// itself, whoever stands in its lineup: those riding in their slots are not (they are its
/// living, not its members: docs/design-v2-tag-flow.md 第 6 节).
fn pass_by(
    p: &crate::data::PassRow,
    party: &mut [Member],
    foe_gifts: &mut Vec<(crate::data::Tag, i32)>,
) -> bool {
    use crate::data::sentence::Outcome as Step;
    let mut healed = false;
    if let Some(g) = p.give {
        match g.to {
            crate::data::GiftTo::Squad => {
                for m in party
                    .iter_mut()
                    .filter(|m| !m.hurt.down && m.host.is_none())
                {
                    add_stacks(&mut m.hurt.tags, g.tag, g.n);
                }
            }
            crate::data::GiftTo::Foe => add_stacks(foe_gifts, g.tag, g.n),
        }
    }
    for o in &p.then {
        match o {
            // The downed stand up, everyone heals.
            Step::Heal { bp, .. } => {
                healed = true;
                for m in party.iter_mut().filter(|m| m.host.is_none()) {
                    let gain = (m.max as i64 * *bp as i64 / 10_000) as i32;
                    let hp = crate::mech::medic::hp_of(&m.hurt, m.max);
                    m.hurt.damage = (m.max - (hp + gain).min(m.max)).max(0);
                    m.hurt.down = false;
                }
            }
            Step::Set { tags, .. } => {
                for m in party.iter_mut().filter(|m| m.host.is_none()) {
                    m.hurt.tags.retain(|(t, _)| !tags.contains(t));
                }
            }
            _ => {}
        }
    }
    healed
}

/// `n` more stacks of `tag`, to its cap.
fn add_stacks(tags: &mut Vec<(crate::data::Tag, i32)>, tag: crate::data::Tag, n: i32) {
    let max = tag.def().max;
    match tags.iter_mut().find(|(t, _)| *t == tag) {
        Some((_, k)) => *k = (*k + n).min(max),
        None => tags.push((tag, n.min(max))),
    }
}

/// Of the tags that last the trip (`Lasts::Trip`) a member went into a fight with, what is left
/// at its end (no more than went in: what the fight itself put on goes with it).
fn left_of_trip(
    went_in: &[(crate::data::Tag, i32)],
    end: &crate::data::Stacks,
) -> Vec<(crate::data::Tag, i32)> {
    went_in
        .iter()
        .filter(|(t, _)| !t.def().lingers())
        .map(|&(t, n)| (t, n.min(end[t.idx()])))
        .filter(|(_, n)| *n > 0)
        .collect()
}

/// What passing put on the next fight's foes goes on one enemy of its first wave: the one with the
/// most HP, one who comes in behind a shield before any other (issue 7: the tag should land on
/// the wall the detour was for, not on a straggler); of equals, the first in the wave. Read off
/// the fighters as staged, so a preview and the trip pick the same one.
fn gift_foe(input: &mut BattleInput, gifts: &[(crate::data::Tag, i32)]) {
    if gifts.is_empty() {
        return;
    }
    let Some(first) = input.waves.first_mut().filter(|w| !w.is_empty()) else {
        return;
    };
    if let Some(k) = gift_target(first) {
        first[k].start_tags.extend(gifts.iter().copied());
    }
}

/// Which of a wave gets what passing gave (`gift_foe`): shielded ones first, then the most HP
/// (max HP less the wounds it starts with), then the first in the wave.
pub fn gift_target(wave: &[UnitSpec]) -> Option<usize> {
    (0..wave.len()).min_by_key(|&i| {
        let u = &wave[i];
        (
            !battle::comes_shielded(u),
            std::cmp::Reverse(u.max_hp - u.damage),
            i,
        )
    })
}

/// The party's health after `tile`, for the trip's chain.
fn station(party: &[Member], tile: Cell, fought: bool, healed: bool) -> Station {
    let max: i64 = party.iter().map(|m| m.max as i64).sum();
    let hp: i64 = party
        .iter()
        .map(|m| crate::mech::medic::hp_of(&m.hurt, m.max) as i64)
        .sum();
    Station {
        tile,
        fought,
        healed,
        hp_pct: (hp * 100 / max.max(1)) as i32,
        down: party.iter().filter(|m| m.hurt.down).count() as u32,
        ..Default::default()
    }
}

/// 打完一仗以后每个人身上的伤：倒下的记满伤；站着的记掉的血，`carry` 时带着能留到下一仗的标签
/// （路过给的、这一仗没用掉的也留着）。路线和小地图（`mech::skirmish`）都用它。
pub(crate) fn wound(
    party: &mut [Member],
    report: &crate::mech::battle::report::BattleReport,
    carry: bool,
) {
    for m in party.iter_mut() {
        if let Some(u) = report
            .units
            .iter()
            .find(|u| u.entity == Some(crate::kernel::entity::EntityId(m.id)))
        {
            m.hurt = if !u.alive || u.hp <= 0 || report.outcome == Outcome::Wipe {
                Hurt {
                    damage: m.max,
                    down: true,
                    tags: Vec::new(),
                }
            } else {
                let mut tags = if carry {
                    lingering(&u.end_tags, &u.tags_received)
                } else {
                    Vec::new()
                };
                // What passing gave and the fight did not use up stays for the trip.
                tags.extend(left_of_trip(&m.hurt.tags, &u.end_tags));
                Hurt {
                    damage: (u.max_hp - u.hp).max(0),
                    down: false,
                    tags,
                }
            };
        }
    }
}

/// One operative on a trip: their battle spec at full health (without who rides on them), max
/// HP and health so far, and whose slot they ride in.
pub(crate) struct Member {
    pub(crate) id: u32,
    pub(crate) spec: UnitSpec,
    pub(crate) max: i32,
    pub(crate) hurt: Hurt,
    pub(crate) host: Option<u32>,
}

/// `o` joins the trip, then whoever rides in its slots (with `o` as their host).
pub(crate) fn join(
    state: &GameState,
    o: &crate::mech::state::Operative,
    host: Option<u32>,
    party: &mut Vec<Member>,
) {
    let mut spec = unit::fielded(&state.cycle, o);
    spec.fitted.clear();
    party.push(Member {
        id: o.id.0,
        spec,
        max: crate::mech::medic::max_hp(state, o),
        hurt: o.fighter().hurt(),
        host,
    });
    for r in state.cycle.riders(o) {
        if let Some(ro) = state.cycle.fighter(r) {
            join(state, ro, Some(o.id.0), party);
        }
    }
}

/// `m` entering a fight with the wounds of the trip so far, and those riding on it with theirs.
pub(crate) fn unit_of(party: &[Member], m: &Member) -> Option<UnitSpec> {
    let mut u = entering(&m.spec, &m.hurt)?;
    u.fitted = party
        .iter()
        .filter(|r| r.host == Some(m.id))
        .filter_map(|r| unit_of(party, r))
        .collect();
    Some(u)
}

/// `m` and those riding on it at full health.
fn full_of(party: &[Member], m: &Member) -> UnitSpec {
    let mut u = m.spec.clone();
    u.fitted = party
        .iter()
        .filter(|r| r.host == Some(m.id))
        .map(|r| full_of(party, r))
        .collect();
    u
}

/// 时钟：出征回城（按小队顺序，`registry::BEATS`）。
pub const RETURN: crate::mech::wiring::Beat = crate::mech::wiring::Beat {
    name: "return",
    // A fight of a trip under way is over: its reactions go in the codex (`Trip::found`).
    next: |s, _, t| {
        s.cycle
            .squads()
            .filter_map(|q| q.trip.as_ref())
            .flat_map(|trip| {
                std::iter::once(trip.end.max(t + 1))
                    .chain(trip.found.iter().map(|f| f.at).filter(|&a| a > t))
            })
            .min()
    },
    due: |s, _, t| {
        s.cycle.squads().any(|q| {
            q.trip
                .as_ref()
                .is_some_and(|x| x.end == t || x.found.iter().any(|f| f.at == t))
        })
    },
    pause: Some(|state, gap| {
        for squad in state.cycle.squads_mut() {
            if let Some(trip) = squad.trip.as_mut() {
                trip.start += gap;
                trip.end += gap;
                for found in &mut trip.found {
                    found.at += gap;
                }
            }
        }
    }),
    step: |state, _, t| {
        let ids: Vec<u32> = state.cycle.squads().map(|s| s.id).collect();
        for id in &ids {
            file_found(state, *id, t);
        }
        for id in &ids {
            let ends = state
                .cycle
                .squads()
                .find(|s| s.id == *id)
                .and_then(|s| s.trip.as_ref())
                .is_some_and(|x| x.end <= t);
            if ends {
                commit_trip(state, *id);
            }
        }
    },
};

/// 时钟：空闲的小队出发（按小队顺序；每一刻都看一遍）。
pub const DEPART: crate::mech::wiring::Beat =
    crate::mech::wiring::Beat::each_instant("depart", |state, _, t| {
        let ids: Vec<u32> = state.cycle.squads().map(|s| s.id).collect();
        for id in &ids {
            try_start(state, *id, t);
        }
    });

/// Apply a finished trip.
pub fn commit_trip(state: &mut GameState, squad_id: u32) {
    let b = balance();
    // Whatever the trip set off is in the codex by the time it is back.
    file_found(state, squad_id, i64::MAX);
    let Some(si) = state.cycle.squads().position(|s| s.id == squad_id) else {
        return;
    };
    let Some(trip) = state.cycle.squad_at_mut(si).trip.take() else {
        return;
    };
    let members: Vec<u32> = state.cycle.members(squad_id).collect();
    let mut wins = 0;
    for r in &trip.results {
        if r.outcome != Outcome::Victory {
            continue;
        }
        wins += 1;
        let i = r.tile as usize;
        let label = board::mention(r.tile);
        let special = state.cycle.tile(i as Cell).special;
        if special == Some(SpecialKind::Core) && !state.cycle.tile(i as Cell).special_done {
            state.cycle.tile_mut(i as Cell).special_done = true;
            state.cycle.stats.core_sealed = true;
            state.cycle.core_cut += b.core_threat_cut;
            state.gain(&b.core_reward);
            let core = l10n::Text::new(&format!("modifier.{}.core_name", state.cycle.modifier));
            state.event(
                EventKind::Core,
                b.core_reward.args(txt!(
                    "event.core_sealed",
                    core = core,
                    tile = label.clone(),
                    cut = b.core_threat_cut
                )),
                Some(r.tile),
                None,
                None,
            );
            continue;
        }
        if matches!(special, Some(SpecialKind::Cache) | Some(SpecialKind::Clue))
            && !state.cycle.tile(i as Cell).special_done
        {
            state.cycle.tile_mut(i as Cell).special_done = true;
            let text = if special == Some(SpecialKind::Cache) {
                b.cache.args(txt!("event.cache", tile = label.clone()))
            } else {
                b.clue.args(txt!("event.clue", tile = label.clone()))
            };
            state.event(EventKind::Info, text, Some(r.tile), None, None);
        }
        let held = state.cycle.is_owned(i as Cell);
        let t = state.cycle.tile_mut(i as Cell);
        if !held && t.claimable_kind() {
            let before = t.warden;
            t.warden = (t.warden + b.warden_route_win).min(b.warden_max);
            if before < b.warden_max && t.warden >= b.warden_max {
                let key = if t.terrain == crate::mech::state::Terrain::Rift {
                    "event.claimable.rift"
                } else {
                    "event.claimable.city"
                };
                state.event(
                    EventKind::Claimable,
                    txt!(key, tile = label.clone()),
                    Some(r.tile),
                    None,
                    None,
                );
            }
        }
    }
    // Patrol: owned border tiles on the walked path get wardenship back.
    for &w in &trip.walked {
        if state.cycle.is_owned(w) && world::is_border(&state.cycle, w) {
            let t = state.cycle.tile_mut(w);
            t.warden = (t.warden + b.warden_patrol).min(b.warden_max);
        }
    }
    // Fog.
    let bonus = members
        .iter()
        .filter_map(|id| state.op(*id))
        .map(|o| operative::reveal_bonus(o, state.cycle.equipment(o)))
        .max()
        .unwrap_or(0);
    let radius = (1 + bonus - world::fog_penalty(&state.cycle)).max(1);
    let mut revealed = 0;
    for &w in &trip.walked {
        revealed += world::reveal(&mut state.cycle, w, radius);
    }
    // Loot and drops.
    state.gain(&trip.loot);
    for d in &trip.drops {
        crate::mech::stash::receive_item(state, d);
    }
    // Experience.
    for (id, cs) in &trip.counters {
        for (k, v) in cs {
            operative::bump_counter(state, *id, k, *v);
        }
    }
    if revealed > 0 {
        for id in &members {
            crate::mech::bus::emit(
                state,
                Event::new(Happened::TilesRevealed)
                    .on(*id)
                    .n(revealed as i64),
            );
        }
    }
    let deepest = crate::mech::pressure::deepest_of(&state.cycle, &trip.walked);
    let st = &mut state.cycle.stats;
    st.route_wins += wins;
    st.max_ring = st.max_ring.max(deepest);
    if trip.outcome != Outcome::Victory {
        let lost_at = trip
            .results
            .last()
            .map(|r| board::mention(r.tile))
            .unwrap_or_else(|| "".into());
        let rid = trip.results.last().and_then(|r| r.report);
        let key = match trip.outcome {
            Outcome::Planned => "event.trip.planned",
            Outcome::Emergency => "event.trip.emergency",
            _ => "event.trip.wiped",
        };
        let name = state.cycle.squad_at(si).mention();
        state.event(
            EventKind::Trip,
            txt!(
                key,
                squad = name,
                tile = lost_at,
                pct = trip.outcome.yield_bp() / 100
            ),
            trip.results.last().map(|r| r.tile),
            None,
            rid,
        );
    }
    // Health: what the trip left everyone with; the downed start their timer.
    crate::mech::medic::commit(state, squad_id, &trip);
    // A new wall: say where the squad stopped and why (once, not every patrol).
    if let Some(at) = trip.stopped_at {
        let before = state
            .cycle
            .squad_at(si)
            .last
            .as_ref()
            .map(|l| (l.stopped_at, l.stop_hp));
        if before != Some((Some(at), trip.stop_hp)) {
            let name = state.cycle.squad_at(si).mention();
            let key = if trip.stop_hp {
                "event.trip.stopped_hp"
            } else {
                "event.trip.stopped"
            };
            state.event(
                EventKind::Trip,
                txt!(key, squad = name, tile = board::mention(at)),
                Some(at),
                None,
                trip.stop_report,
            );
        }
    }
    if let Some(tr) = state.trace.as_mut() {
        tr.extend(trip.results.iter().map(|r| {
            crate::mech::state::Trace::Route {
                t: trip.end,
                tile: r.tile,
                won: r.outcome == Outcome::Victory,
                boosted: r.boosted,
                reactions: fought_reactions(&trip, r.tile, false),
                second: fought_reactions(&trip, r.tile, true),
                foe_reactions: trip
                    .chain
                    .iter()
                    .find(|s| s.tile == r.tile && s.fought)
                    .map_or(0, |s| s.foe_reactions),
                trouble: r.trouble.as_ref().map(|x| x.kind()),
            }
        }));
        tr.extend(
            trip.passed
                .iter()
                .filter_map(|(tile, id)| match &content().reaction(id)?.row {
                    crate::data::ReactionRow::Pass(p) => Some(crate::mech::state::Trace::Pass {
                        t: trip.end,
                        tile: *tile,
                        tag: p.tag,
                    }),
                    _ => None,
                }),
        );
    }
    let sq = state.cycle.squad_at_mut(si);
    sq.trips += 1;
    sq.last = Some(trip);
    // Back home: the lineup set while it was out takes over (the next trip goes with it), then
    // the changes to what people carry held for then (its wounds are written back by now).
    take_pending(state, squad_id);
    take_refits(state, squad_id);
}

/// The squad that `op` is out with: one of its members while it has a trip under way.
pub fn out_with(state: &GameState, op: u32) -> Option<u32> {
    let o = state.cycle.fighter(op)?;
    // Riding in someone's slot: out with whomever that one is out with.
    if let Some(host) = state.cycle.host_of(o) {
        return out_with(state, host);
    }
    let sq = state.cycle.squad_of(o)?;
    state.cycle.squad(sq)?.trip.as_ref().map(|_| sq)
}

/// Stand the squad as `spots` say (`Cycle::set_formation`), the ones it had and are not in it going
/// to the bench; a route the new lineup may not walk is dropped.
pub fn lineup(state: &mut GameState, squad: u32, spots: &[Spot]) {
    state.cycle.set_formation(squad, spots);
    let members: Vec<u32> = state.cycle.members(squad).collect();
    let members = &members[..];
    let s = state.squad_mut(squad).unwrap();
    s.pending = None;
    let route = s.route.clone();
    if crate::mech::routes::validate(state, members, &route).is_err() {
        let s = state.squad_mut(squad).unwrap();
        s.route.clear();
        s.anchors.clear();
    }
    let once = state.cycle.squad(squad).and_then(|s| s.once.clone());
    if once.is_some_and(|l| crate::mech::routes::validate(state, members, &l.route).is_err()) {
        state.squad_mut(squad).unwrap().once = None;
    }
}

/// The lineup eligible for the next departure, including a change held until return.
pub(super) fn next_members(state: &GameState, squad: u32) -> Vec<u32> {
    next_spots(state, squad).iter().map(|s| s.op).collect()
}

/// [`next_members`] with the slots they will stand in: the lineup held for when the squad is
/// back (whoever has left the roster or is out with another squad by then left out), else the
/// one it has.
pub fn next_spots(state: &GameState, squad: u32) -> Vec<Spot> {
    let Some(held) = state.cycle.squad(squad).and_then(|s| s.pending.as_ref()) else {
        return state.cycle.spots(squad);
    };
    held.iter()
        .copied()
        .filter(|s| {
            state.cycle.fighter(s.op).is_some() && out_with(state, s.op).is_none_or(|o| o == squad)
        })
        .take(balance().squad_size)
        .collect()
}

/// A squad back home takes up the lineup held for it (`Squad::pending`): whoever has left the
/// roster or is out with another squad by now is left out. One event per member who steps in or
/// out (none on a preview's copy, which writes no history).
pub fn take_pending(state: &mut GameState, squad: u32) {
    if state.cycle.squad(squad).is_none_or(|s| s.pending.is_none()) {
        return;
    }
    let spots = next_spots(state, squad);
    state.squad_mut(squad).unwrap().pending = None;
    if spots == state.cycle.spots(squad) {
        return;
    }
    let old: Vec<u32> = state.cycle.members(squad).collect();
    let members: Vec<u32> = spots.iter().map(|s| s.op).collect();
    lineup(state, squad, &spots);
    let name = state.cycle.squad(squad).unwrap().mention();
    for m in members.iter().filter(|m| !old.contains(m)) {
        let who = state
            .cycle
            .fighter(*m)
            .map_or_else(|| state.op_mention(*m), crate::mech::unit::mention);
        let text = txt!("event.squad.swap_in", squad = name.clone(), name = who);
        state.event(
            crate::mech::state::EventKind::Info,
            text,
            None,
            Some(*m),
            None,
        );
    }
    for m in old.iter().filter(|m| !members.contains(m)) {
        let who = state
            .cycle
            .fighter(*m)
            .map_or_else(|| state.op_mention(*m), crate::mech::unit::mention);
        let text = txt!("event.squad.swap_out", squad = name.clone(), name = who);
        state.event(
            crate::mech::state::EventKind::Info,
            text,
            None,
            Some(*m),
            None,
        );
    }
}

/// Reactions the fight at `tile` of a trip set off (only the rows research added: `second`).
fn fought_reactions(trip: &Trip, tile: Cell, second: bool) -> u32 {
    let Some(s) = trip.chain.iter().find(|s| s.tile == tile && s.fought) else {
        return 0;
    };
    s.reactions
        .iter()
        .filter(|(id, _)| !second || content().reaction(id).is_some_and(|x| x.by_research()))
        .map(|(_, n)| *n)
        .sum()
}

/// Start a trip if the squad is idle and able. Returns true if one started. A squad that has to
/// wait at home (`waiting`) keeps why in `Squad::wait` and says so once.
pub fn try_start(state: &mut GameState, squad_id: u32, at: i64) -> bool {
    let Some(si) = state.cycle.squads().position(|s| s.id == squad_id) else {
        return false;
    };
    if state.cycle.squad_at(si).trip.is_some() {
        return false;
    }
    stand_by_or_resume(state, si);
    // A one-off the board no longer allows (ground lost, a tile taken) is dropped.
    if let Some(leg) = state.cycle.squad_at(si).once.clone() {
        let members: Vec<u32> = state.cycle.members(squad_id).collect();
        if validate(state, &members, &leg.route).is_err() {
            state.cycle.squad_at_mut(si).once = None;
        }
    }
    if state.cycle.squad_at(si).next_route().is_empty() {
        state.cycle.squad_at_mut(si).wait = None;
        return false;
    }
    let wait = waiting(state, squad_id);
    if wait.is_some() {
        let sq = state.cycle.squad_at(si);
        if sq.wait != wait {
            let name = sq.mention();
            let w = wait.clone().unwrap();
            let text = match (w.kind, w.op.and_then(|id| state.cycle.fighter(id))) {
                (WaitKind::Hurt, Some(o)) => txt!(
                    "event.trip.wait_hurt",
                    squad = name,
                    name = unit::name(o),
                    pct = state.org.med_line.below_pct
                ),
                _ => txt!("event.trip.wait_down", squad = name),
            };
            state.event(EventKind::Trip, text, None, w.op, None);
            state.cycle.squad_at_mut(si).wait = wait;
        }
        return false;
    }
    state.cycle.squad_at_mut(si).wait = None;
    match plan_trip(state, squad_id, at) {
        Some(mut trip) => {
            let sq = state.cycle.squad_at_mut(si);
            trip.once = sq.once.take();
            sq.trip = Some(trip);
            true
        }
        None => false,
    }
}

/// 环线失去依托: a standing ring whose ground fell into alert is put away and the squad stands
/// by (the lap under way was finished: this runs between trips); a ring put away is taken up
/// again once its ground is held and the route is still allowed.
fn stand_by_or_resume(state: &mut GameState, si: usize) {
    let sq = state.cycle.squad_at(si);
    let (id, name) = (sq.id, sq.name.clone());
    if let Some(at) = lost_ground(&state.cycle, &sq.route) {
        let sq = state.cycle.squad_at_mut(si);
        sq.parked = std::mem::take(&mut sq.route);
        state.event(
            EventKind::Trip,
            txt!("event.trip.parked", squad = name, tile = board::mention(at)),
            Some(at),
            None,
            None,
        );
    } else if sq.route.is_empty() && !sq.parked.is_empty() {
        let route = sq.parked.clone();
        let Some(at) = anchor(&state.cycle, &route) else {
            return;
        };
        let members: Vec<u32> = state.cycle.members(id).collect();
        if members.is_empty()
            || validate(state, &members, &route).is_err()
            || exclusive(state, id, &route, true).is_err()
        {
            return;
        }
        let sq = state.cycle.squad_at_mut(si);
        sq.route = std::mem::take(&mut sq.parked);
        sq.deploy = true;
        state.event(
            EventKind::Trip,
            txt!(
                "event.trip.resumed",
                squad = name,
                tile = board::mention(at)
            ),
            Some(at),
            None,
            None,
        );
    }
}

// ---------------------------------------------------------------- 回来后生效的换装 (#164)

use crate::mech::state::HeldRefit;
use crate::mech::wiring::ActResult;

/// A change to what someone carries (`Command::Equip`, `Command::Fit`). Nobody out on a trip is
/// moved: when it would move someone out with a squad (the host, or who goes into its slot), it is
/// checked on a copy as if done now and held on that squad (`Squad::refits`, 回来后生效, the way a
/// lineup set while out is held), taken up when it is back ([`take_refits`]); `squads::equip`, `squads::fit`. Asking for what the
/// host carries now drops what was held for it. Done at once otherwise, and what was held for the
/// host is dropped: the last word counts.
pub fn refit(state: &mut GameState, change: HeldRefit) -> ActResult {
    if same_as_now(state, &change) {
        drop_held(state, &change);
        return Ok(());
    }
    if let Some(squad) = waits_on(state, &change) {
        let mut copy = state.scratch();
        copy.trace = None;
        apply(&mut copy, &change)?;
        drop_held(state, &change);
        state.squad_mut(squad).unwrap().refits.push(change);
        return Ok(());
    }
    apply(state, &change)?;
    drop_held(state, &change);
    Ok(())
}

/// The squad a change waits on: the one its host, or who goes into the slot, is out with.
pub fn waits_on(state: &GameState, change: &HeldRefit) -> Option<u32> {
    let out = |id: u32| out_with(state, id);
    out(change.host()).or_else(|| change.rider().and_then(out))
}

/// Whether the change would leave things as they are: the host already carries that item (and no
/// one rides in its slot), carries nothing, or has that one in its slot.
fn same_as_now(state: &GameState, change: &HeldRefit) -> bool {
    let cy = &state.cycle;
    let Some(h) = cy.fighter(change.host()) else {
        return false;
    };
    let worn = cy.worn(h);
    match change {
        HeldRefit::Equip { item: None, .. } => worn.is_none(),
        HeldRefit::Equip { item: Some(it), .. } => {
            worn.is_some_and(|w| cy.operative(w.0).is_none() && cy.def_of(w) == it.as_str())
        }
        HeldRefit::Fit { op, .. } => worn.is_some_and(|w| w.0 == *op),
    }
}

/// Drop what is held for the change's host, and for a fit what is held to fit the same one
/// elsewhere.
fn drop_held(state: &mut GameState, change: &HeldRefit) {
    let host = change.host();
    let rider = change.rider();
    let ids: Vec<u32> = state.cycle.squads().map(|s| s.id).collect();
    for id in ids {
        let s = state.squad_mut(id).unwrap();
        s.refits
            .retain(|h| h.host() != host && (rider.is_none() || h.rider() != rider));
    }
}

/// Do the change now (`Cycle::equip`, `Cycle::ride`), as the player reads a refusal.
fn apply(state: &mut GameState, change: &HeldRefit) -> ActResult {
    match change {
        HeldRefit::Equip { host, item } => crate::mech::stash::equip(state, *host, item.as_deref()),
        HeldRefit::Fit { host, op } => {
            if state.cycle.fighter(*host).is_none() || state.op(*op).is_none() {
                return Err(t!("err.no_op"));
            }
            let r = state.cycle.ride(*host, *op);
            crate::mech::stash::refused(state, *host, r, "err.fit_refused")
        }
    }
}

/// A squad back home takes up the changes to what people carry held on it (`Squad::refits`), in
/// the order they were asked for, after its trip's wounds are written back. One still waiting on
/// another squad out moves over to it. One that no longer can be done (the item gone from the
/// stash, someone gone from the roster, it would not fit) is dropped, saying why; one event for
/// each change (none on a preview's copy, which writes no history).
pub fn take_refits(state: &mut GameState, squad: u32) {
    let Some(held) = state
        .squad_mut(squad)
        .map(|s| std::mem::take(&mut s.refits))
    else {
        return;
    };
    for change in held {
        if let Some(other) = waits_on(state, &change) {
            state.squad_mut(other).unwrap().refits.push(change);
            continue;
        }
        let host = change.host();
        let mention = |state: &GameState, id: u32| {
            state
                .cycle
                .fighter(id)
                .map_or_else(|| state.op_mention(id), crate::mech::unit::mention)
        };
        let who = mention(state, host);
        let text = match apply(state, &change) {
            Ok(()) => match &change {
                HeldRefit::Equip { item: Some(it), .. } => txt!(
                    "event.refit.equip",
                    name = who,
                    item = crate::l10n::name("equip", it)
                ),
                HeldRefit::Equip { item: None, .. } => txt!("event.refit.off", name = who),
                HeldRefit::Fit { op, .. } => {
                    txt!("event.refit.fit", name = who, op = mention(state, *op))
                }
            },
            Err(_) => txt!("event.refit.dropped", name = who),
        };
        state.event(
            crate::mech::state::EventKind::Info,
            text,
            None,
            Some(host),
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mech::sim::{advance, choose_map, new_game};
    use crate::mech::state::Leg;

    fn started(seed: u64) -> GameState {
        let mut s = new_game(seed, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        choose_map(&mut s, 0).unwrap();
        s
    }

    /// A tile next to the territory with enemies on it.
    fn front(s: &GameState) -> Cell {
        let cy = &s.cycle;
        (0..cy.tile_count() as Cell)
            .find(|&i| {
                let t = cy.tile(i);
                !cy.is_owned(i)
                    && t.revealed()
                    && t.passable()
                    && !t.waves.is_empty()
                    && board::neighbors(i).any(|n| cy.is_owned(n))
            })
            .expect("a front tile")
    }

    fn squad(s: &GameState) -> u32 {
        s.cycle.squad_at(0).id
    }

    /// 循环出击 on these anchors, the trip under way called off (as setting a route used to).
    fn set(s: &mut GameState, sq: u32, anchors: &[Cell]) -> Result<(), String> {
        if let Some(q) = s.cycle.squad_mut(sq) {
            q.trip = None;
        }
        crate::mech::squads::sortie(s, sq, anchors, true)
    }

    /// Make `tile` a fight no starting squad wins.
    fn wall(s: &mut GameState, tile: Cell) {
        let strongest = content()
            .enemies
            .iter()
            .max_by_key(|(_, e)| e.base.hp)
            .map(|(id, _)| id.clone())
            .unwrap();
        let t = s.cycle.tile_mut(tile);
        t.waves = vec![vec![strongest; 5]; 3];
        t.danger_bp = 200_000;
    }

    /// On the timeline a fight takes what the pace counts for it (its rounds at
    /// `battle_round_secs` on a random map), not a share of the trip: the walk is the walk.
    #[test]
    fn a_fight_on_the_timeline_lasts_its_rounds() {
        let mut s = started(5);
        let (sq, tile) = (squad(&s), front(&s));
        set(&mut s, sq, &[tile]).unwrap();
        let trip = s.cycle.squad_at(0).trip.clone().unwrap();
        let r = &trip.results[0];
        let segs = segments(&trip, &s.cycle.pace());
        let fight = segs.iter().find(|g| g.fight).unwrap();
        let want = r.rounds.max(1) as f64 * s.cycle.pace().battle_round_secs as f64;
        assert!(
            (fight.t1 - fight.t0 - want).abs() < 1e-6,
            "{fight:?} vs {want}"
        );
        assert_eq!(segs.last().unwrap().t1, trip.end as f64);
    }

    /// A fight's reactions go in the codex when that fight is over on the trip's timeline, not
    /// when the squad sets off (design: a reaction's name comes out the first time it goes off).
    #[test]
    fn reactions_are_filed_when_their_fight_is_fought() {
        let mut s = started(5);
        let (sq, tile) = (squad(&s), front(&s));
        set(&mut s, sq, &[tile]).unwrap();
        let trip = s.cycle.squad_at(0).trip.clone().unwrap();
        assert!(!trip.results.is_empty(), "the trip fights at {tile}");
        // The fight's end on the timeline the board plays (`segments`).
        let segs = segments(&trip, &s.cycle.pace());
        let fight = segs.iter().find(|g| g.fight).unwrap();
        assert!(fight.t0 > trip.start as f64 && fight.t1 < trip.end as f64);
        let at = fight.t1.ceil() as i64;
        // Whatever this squad set off, file a known reaction at that moment.
        let id = content()
            .reactions
            .iter()
            .find(|r| matches!(r.row, crate::data::ReactionRow::Target(_)))
            .unwrap()
            .id
            .clone();
        s.org.codex.clear();
        s.cycle.squad_at_mut(0).trip.as_mut().unwrap().found = vec![crate::mech::state::Found {
            at,
            reactions: vec![(id.clone(), 1)],
        }];
        advance(&mut s, at - 1);
        assert!(
            !s.org.codex.contains_key(&id),
            "not yet: the fight is still ahead"
        );
        advance(&mut s, at);
        assert_eq!(
            s.org.codex.get(&id),
            Some(&1),
            "filed the second the fight is over"
        );
        assert!(s.cycle.squad_at(0).trip.as_ref().unwrap().found.is_empty());
        let lit = s
            .events
            .iter()
            .rev()
            .find(|e| e.text.key == "event.codex_lit")
            .unwrap();
        assert_eq!(lit.t, at);
    }

    #[test]
    fn a_previewed_win_is_won() {
        let mut s = started(5);
        let (sq, tile) = (squad(&s), front(&s));
        let mut copy = s.clone();
        copy.tide_log = Some(Vec::new());
        copy.cycle.squad_at_mut(0).route = vec![tile];
        let t = copy.time;
        let preview = plan_trip(&mut copy, sq, t).unwrap();
        set(&mut s, sq, &[tile]).unwrap();
        let end = s.cycle.squad_at(0).trip.as_ref().unwrap().end;
        advance(&mut s, end + 1);
        let done = s.cycle.squad_at(0).last.as_ref().unwrap();
        assert_eq!(done.outcome, preview.outcome);
        let tiles = |t: &Trip| {
            t.results
                .iter()
                .map(|r| (r.tile, r.outcome))
                .collect::<Vec<_>>()
        };
        assert_eq!(tiles(done), tiles(&preview));
        assert_eq!(done.stopped_at, preview.stopped_at);
    }

    #[test]
    fn a_lineup_set_while_out_waits_until_the_squad_is_back() {
        use crate::mech::squads::set_squad;
        let mut s = started(5);
        let (sq, tile) = (squad(&s), front(&s));
        crate::mech::squads::sortie(&mut s, sq, &[tile], false).unwrap();
        let trip = s.cycle.squad_at(0).trip.clone().expect("out on a trip");
        let sorted = |s: &GameState| {
            let mut m: Vec<u32> = s.cycle.members(sq).collect();
            m.sort_unstable();
            m
        };
        let held = |s: &GameState| {
            s.cycle.squad_at(0).pending.as_ref().map(|p| {
                let mut m: Vec<u32> = p.iter().map(|x| x.op).collect();
                m.sort_unstable();
                m
            })
        };
        let before = sorted(&s);
        let after = before[..before.len() - 1].to_vec();
        set_squad(&mut s, sq, &after).unwrap();
        // Out: the lineup and the trip stay as they left; the change is held.
        assert_eq!(sorted(&s), before);
        assert!(s.cycle.squad_at(0).trip.is_some());
        assert_eq!(held(&s), Some(after.clone()));
        // The same people again is 撤销.
        set_squad(&mut s, sq, &before).unwrap();
        assert!(s.cycle.squad_at(0).pending.is_none());
        set_squad(&mut s, sq, &after).unwrap();
        // Held through a save.
        let json = serde_json::to_string(&s).unwrap();
        let back: GameState = serde_json::from_str(&json).unwrap();
        assert_eq!(held(&back), Some(after.clone()));
        advance(&mut s, trip.end + 1);
        assert_eq!(sorted(&s), after);
        assert!(s.cycle.squad_at(0).pending.is_none());
    }

    /// 摆位置 while out: the squad fights its trip as it left; the new places are held, kept
    /// through a save, and taken up when it is back. The preview of the next trip already
    /// stands them where they will stand.
    #[test]
    fn places_set_while_out_wait_until_the_squad_is_back() {
        use crate::mech::squads::arrange;
        let mut s = started(5);
        let (sq, tile) = (squad(&s), front(&s));
        crate::mech::squads::sortie(&mut s, sq, &[tile], false).unwrap();
        let trip = s.cycle.squad_at(0).trip.clone().expect("out on a trip");
        let before = s.cycle.spots(sq);
        let mover = before[0];
        let to = mover.slot ^ 1;
        arrange(&mut s, sq, mover.op, to).unwrap();
        assert_eq!(
            s.cycle.spots(sq),
            before,
            "the lineup out on the trip stays"
        );
        let want = crate::mech::query::moved(&before, mover.op, to).unwrap();
        assert_eq!(s.cycle.squad_at(0).pending.as_deref(), Some(&want[..]));
        assert_eq!(
            next_spots(&s, sq),
            want,
            "the next departure stands as held"
        );
        let json = serde_json::to_string(&s).unwrap();
        let back: GameState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.cycle.squad_at(0).pending, s.cycle.squad_at(0).pending);
        // Moving back to where it stands now is nothing to hold.
        arrange(&mut s, sq, mover.op, mover.slot).unwrap();
        assert!(s.cycle.squad_at(0).pending.is_none());
        arrange(&mut s, sq, mover.op, to).unwrap();
        advance(&mut s, trip.end + 1);
        assert_eq!(s.cycle.spots(sq), want, "taken up once back");
        assert!(s.cycle.squad_at(0).pending.is_none());
        let o = s.cycle.operative(mover.op).unwrap();
        assert_eq!(s.cycle.cell(o), Some(to));
    }

    #[test]
    fn someone_out_with_a_squad_is_stationed_or_retired_only_once_back() {
        use crate::mech::roster::{garrison, retire};
        let mut s = started(5);
        let (sq, tile) = (squad(&s), front(&s));
        crate::mech::squads::sortie(&mut s, sq, &[tile], false).unwrap();
        let trip = s.cycle.squad_at(0).trip.clone().expect("out on a trip");
        let m = s
            .cycle
            .members(sq)
            .find(|m| s.op(*m).unwrap().persona().special.is_none())
            .expect("an ordinary member");
        let home = board::all()
            .find(|i| s.cycle.is_owned(*i))
            .expect("ground of our own");
        let away = t!(
            "err.squad_member_away",
            name = s.op(m).unwrap().persona().name.clone(),
            squad = s.cycle.squad(sq).unwrap().name.render()
        );
        assert_eq!(garrison(&mut s, m, Some(home)), Err(away.clone()));
        assert_eq!(garrison(&mut s, m, None), Err(away.clone()));
        assert_eq!(retire(&mut s, m), Err(away));
        assert!(s.cycle.members(sq).any(|x| x == m), "still with the squad");
        advance(&mut s, trip.end + 1);
        garrison(&mut s, m, Some(home)).unwrap();
        assert_eq!(s.cycle.garrison_on(home), Some(m));
        retire(&mut s, m).unwrap();
        assert!(s.op(m).is_none());
    }

    #[test]
    fn routes_stop_in_front_of_walls_and_hard_fights_rest() {
        let mut s = started(5);
        let (sq, tile) = (squad(&s), front(&s));
        wall(&mut s, tile);
        let before = s.reports.len();
        set(&mut s, sq, &[tile]).unwrap();
        let trip = s.cycle.squad_at(0).trip.clone().unwrap();
        assert_eq!(trip.stopped_at, Some(tile));
        assert!(trip.stop_outcome.is_some_and(|o| o != Outcome::Victory));
        assert!(trip.results.is_empty(), "the wall is not fought");
        assert!(trip.patrol);
        assert_eq!(trip.outcome, Outcome::Victory, "no loss");
        assert_eq!(s.reports.len(), before + 1, "why it stopped, kept once");
        advance(&mut s, trip.end + 1);
        assert!(
            s.cycle.operatives().all(|o| !o.fighter().down),
            "nobody down after a stop"
        );
        // The next stop at the same wall keeps the same report.
        let again = s.cycle.squad_at(0).trip.clone().unwrap();
        assert_eq!(again.stop_report, trip.stop_report);
        assert_eq!(s.reports.len(), before + 1);

        // A hard fight goes in, loses, and sends the squad to rest.
        crate::mech::squads::assault(&mut s, sq).unwrap();
        assert!(s.cycle.squad_at(0).force);
        advance(&mut s, again.end + 1);
        let hard = s.cycle.squad_at(0).trip.clone().unwrap();
        assert!(hard.forced && !s.cycle.squad_at(0).force);
        assert_eq!(hard.results.len(), 1);
        assert_ne!(hard.outcome, Outcome::Victory);
        advance(&mut s, hard.end + 1);
        // A wipe downs everyone who went (no squad rest any more: the get-up timer replaces it).
        if hard.outcome == Outcome::Wipe {
            assert!(hard.hp.values().all(|h| h.down));
            assert!(s.cycle.operatives().all(|o| o.fighter().down));
            assert!(
                s.cycle.squad_at(0).trip.is_none(),
                "nobody standing sets out"
            );
        }
    }

    #[test]
    fn patrols_bring_back_a_little() {
        let mut s = started(5);
        let sq = squad(&s);
        let cy = &s.cycle;
        let border = (0..cy.tile_count() as Cell)
            .find(|&i| {
                cy.is_owned(i)
                    && cy.tile(i).terrain != crate::mech::state::Terrain::Hq
                    && world::is_border(cy, i)
            })
            .or_else(|| {
                (0..cy.tile_count() as Cell).find(|&i| cy.is_owned(i) && world::is_border(cy, i))
            })
            .unwrap();
        set(&mut s, sq, &[border]).unwrap();
        let trip = s.cycle.squad_at(0).trip.clone().unwrap();
        assert!(trip.patrol && trip.stopped_at.is_none());
        assert_eq!(
            trip.loot[crate::data::Res::get("scrap")],
            balance().patrol_loot[crate::data::Res::get("scrap")]
        );
    }

    /// The 2×2 block right-below the HQ: the three tiles around it, in walking order.
    fn block() -> [Cell; 3] {
        let (x, y) = board::xy(board::hq());
        [(1, 0), (1, 1), (0, 1)].map(|(a, b)| board::idx(x + a, y + b).unwrap())
    }

    #[test]
    fn a_ring_back_to_our_ground_has_no_way_back_to_walk() {
        let mut s = started(3);
        let sq = squad(&s);
        let ring = block();
        for i in ring {
            s.cycle.annex(i);
            s.cycle.tile_mut(i).warden = balance().warden_max;
        }
        let pace = s.cycle.pace();
        // All ours: it starts at home and comes back over the HQ, two steps.
        assert_eq!(
            closure(&s.cycle, &ring),
            Some(Closure {
                base: ring[0],
                steps: 2
            })
        );
        let mut whole = vec![board::hq()];
        whole.extend(ring);
        assert_eq!(anchor(&s.cycle, &whole), Some(board::hq()));
        assert_eq!(
            anchor(&s.cycle, &whole[..2]),
            None,
            "out and straight back: no ring"
        );
        set(&mut s, sq, &whole).unwrap();
        let trip = s.cycle.squad(sq).unwrap().trip.clone().expect("out");
        assert!(trip.closed);
        assert_eq!(
            trip.end - trip.start,
            pace.loop_secs(5 * pace.travel_owned, 0, 0)
        );
        // Out and straight back: there and back.
        let line = [whole[0], whole[1]];
        set(&mut s, sq, &line).unwrap();
        let trip = s.cycle.squad(sq).unwrap().trip.clone().expect("out");
        assert!(!trip.closed);
        assert_eq!(
            trip.end - trip.start,
            pace.trip_secs(2 * pace.travel_owned, 0, 0)
        );
        // Ending next to another tile of the same stretch of ours: it closes over it, the
        // steps back counted by tile (here the end is next to b, b next to the start a).
        let around = [whole[1], whole[0], whole[3]];
        let c = closure(&s.cycle, &around).expect("closes over the fourth tile");
        assert_eq!((c.base, c.steps), (whole[1], 2));
        set(&mut s, sq, &around).unwrap();
        let trip = s.cycle.squad(sq).unwrap().trip.clone().expect("out");
        assert!(trip.closed);
        assert_eq!(
            trip.end - trip.start,
            pace.loop_secs(5 * pace.travel_owned, 0, 0)
        );
        // An anchor in alert is no anchor.
        s.cycle.tile_mut(board::hq()).warden = 0;
        assert_eq!(anchor(&s.cycle, &whole), None);
    }

    #[test]
    fn a_ring_whose_ground_falls_into_alert_is_put_away_until_it_is_held_again() {
        let mut s = started(3);
        let sq = squad(&s);
        let mut whole = vec![board::hq()];
        for i in block() {
            s.cycle.annex(i);
            s.cycle.tile_mut(i).warden = balance().warden_max;
            whole.push(i);
        }
        set(&mut s, sq, &whole).unwrap();
        let trip = s.cycle.squad(sq).unwrap().trip.clone().expect("out");
        s.cycle.tile_mut(board::hq()).warden = 0;
        assert_eq!(lost_ground(&s.cycle, &whole), Some(board::hq()));
        assert_eq!(lost_ground(&s.cycle, &whole[1..3]), None, "never a ring");
        // The lap under way is finished, then the squad stands by with the ring put away.
        let now = s.time;
        assert!(!try_start(&mut s, sq, now), "still out");
        assert_eq!(s.cycle.squad(sq).unwrap().route, whole);
        s.cycle.squad_mut(sq).unwrap().trip = None;
        assert!(!try_start(&mut s, sq, trip.end));
        let q = s.cycle.squad(sq).unwrap();
        assert!(q.route.is_empty() && q.trip.is_none());
        assert_eq!(q.parked, whole);
        // Held again: the ring is taken up where it was.
        s.cycle.tile_mut(board::hq()).warden = balance().warden_max;
        assert!(try_start(&mut s, sq, trip.end));
        let q = s.cycle.squad(sq).unwrap();
        assert_eq!(q.route, whole);
        assert!(q.parked.is_empty() && q.trip.as_ref().is_some_and(|t| t.closed));
    }

    #[test]
    fn the_first_trip_from_an_outpost_takes_the_way_there_on_top() {
        let mut s = started(3);
        let sq = squad(&s);
        // A tile taken with nothing of ours next to it.
        let far = (0..s.cycle.tile_count() as Cell)
            .find(|&i| {
                s.cycle.tile(i).passable()
                    && !s.cycle.is_owned(i)
                    && !board::neighbors(i).any(|n| s.cycle.is_owned(n))
            })
            .unwrap();
        s.cycle.annex(far);
        s.cycle.tile_mut(far).warden = balance().warden_max;
        s.cycle.tile_mut(far).set_revealed(true);
        let steps = board::manhattan(board::hq(), far) as i64;
        assert_eq!(outpost(&s.cycle, &[far]), Some(steps));
        assert_eq!(outpost(&s.cycle, &[board::hq()]), None);
        set(&mut s, sq, &[far]).unwrap();
        let first = s.cycle.squad(sq).unwrap().trip.clone().expect("out");
        assert_eq!(first.deploy, steps * balance().deploy_step_secs);
        assert!(!s.cycle.squad(sq).unwrap().deploy, "paid once");
        s.cycle.squad_mut(sq).unwrap().trip = None;
        assert!(try_start(&mut s, sq, first.end));
        let next = s.cycle.squad(sq).unwrap().trip.clone().unwrap();
        assert_eq!(next.deploy, 0);
        assert_eq!(
            first.end - first.start,
            next.end - next.start + first.deploy
        );
    }

    #[test]
    fn rings_are_offered_around_ground_of_ours() {
        let s = started(3);
        let ring = block();
        let found = rings(&s.cycle, ring[1]);
        assert!(found.contains(&ring.to_vec()), "{found:?}");
        assert!(found.iter().all(|r| anchor(&s.cycle, r).is_some()));
    }

    #[test]
    fn squads_do_not_share_route_tiles() {
        let mut s = started(3);
        let a = squad(&s);
        let mut other = s.cycle.squad(a).unwrap().clone();
        other.id = a + 1000;
        other.route.clear();
        other.trip = None;
        let b = other.id;
        s.cycle.add_squad(other);
        let f = front(&s);
        set(&mut s, a, &[f]).unwrap();
        // A tile not ours on another squad's route: taken, for a standing route and a one-off.
        assert!(set(&mut s, b, &[f]).is_err());
        assert!(exclusive(&s, b, &[f], true).is_err());
        assert!(exclusive(&s, b, &[f], false).is_err());
        assert_eq!(locks(&s.cycle, b, false), vec![(f, a)]);
        assert!(locks(&s.cycle, a, true).is_empty());
        // Standing routes share no ground of ours either; a one-off of the other squad may
        // cross it.
        set(&mut s, a, &[board::hq()]).unwrap();
        assert!(exclusive(&s, b, &[board::hq()], true).is_err());
        assert!(exclusive(&s, b, &[board::hq()], false).is_ok());
        // Ground of ours on a one-off holds against nobody.
        let q = s.cycle.squads_mut().find(|q| q.id == a).unwrap();
        q.once = Some(Leg {
            anchors: q.route.clone(),
            route: std::mem::take(&mut q.route),
        });
        assert!(exclusive(&s, b, &[board::hq()], true).is_ok());
    }

    /// Two tiles two steps apart with nothing in the way, the first next to ours.
    fn gap(s: &GameState) -> Option<(Cell, Cell, Cell)> {
        let cy = &s.cycle;
        let open = |i: Cell| cy.tile(i).passable() && cy.tile(i).revealed() && !cy.is_owned(i);
        (0..cy.tile_count() as Cell).find_map(|a| {
            if !open(a) || !board::neighbors(a).any(|n| cy.is_owned(n)) {
                return None;
            }
            board::neighbors(a)
                .filter(|&m| open(m))
                .flat_map(|m| board::neighbors(m).map(move |c| (m, c)))
                .find(|&(_, c)| c != a && open(c) && !board::adjacent(a, c))
                .map(|(m, c)| (a, m, c))
        })
    }

    #[test]
    fn anchors_next_to_each_other_are_the_route_and_gaps_are_filled() {
        let s = started(5);
        let sq = squad(&s);
        let (a, m, c) = gap(&s).expect("an open stretch");
        assert_eq!(fill(&s, sq, &[a, m, c], false).unwrap(), vec![a, m, c]);
        let filled = fill(&s, sq, &[a, c], false).unwrap();
        assert_eq!(filled.len(), 3);
        assert_eq!((filled[0], filled[2]), (a, c));
        assert!(board::adjacent(filled[0], filled[1]) && board::adjacent(filled[1], filled[2]));
        // The way is filled from the territory to a tile further out.
        let far = fill(&s, sq, &[c], false).unwrap();
        assert_eq!(*far.last().unwrap(), c);
        assert!(board::neighbors(far[0]).any(|n| s.cycle.is_owned(n)));
        assert!(validate(&s, &s.cycle.members(sq).collect::<Vec<_>>(), &far).is_ok());
        // A repeated anchor is refused, the same board fills the same way.
        assert!(fill(&s, sq, &[a, c, a], false).is_err());
        assert_eq!(fill(&s, sq, &[a, c], true).unwrap(), filled);
    }

    #[test]
    fn a_one_off_keeps_the_standing_route_and_a_new_one_waits_for_the_trip() {
        let mut s = started(5);
        let sq = squad(&s);
        let border = (0..s.cycle.tile_count() as Cell)
            .find(|&i| s.cycle.is_owned(i) && world::is_border(&s.cycle, i))
            .unwrap();
        set(&mut s, sq, &[border]).unwrap();
        let lap = s
            .cycle
            .squad(sq)
            .unwrap()
            .trip
            .clone()
            .expect("out on a lap");
        assert!(lap.once.is_none());
        // A one-off given while out goes next; the standing route stays.
        let f = front(&s);
        crate::mech::squads::sortie(&mut s, sq, &[f], false).unwrap();
        assert_eq!(s.cycle.squad(sq).unwrap().route, vec![border]);
        assert!(s.cycle.squad(sq).unwrap().once.is_some());
        advance(&mut s, lap.end);
        let q = s.cycle.squad(sq).unwrap();
        let one = q.trip.clone().expect("the one-off set out");
        assert_eq!(one.once.as_ref().unwrap().route, vec![f]);
        assert!(q.once.is_none() && q.route == vec![border]);
        // A new standing route while out: the trip under way is kept, the route is taken up
        // when it is back.
        let other = f;
        crate::mech::squads::sortie(&mut s, sq, &[other], true).unwrap();
        assert_eq!(
            s.cycle.squad(sq).unwrap().trip.as_ref().map(|t| t.start),
            Some(one.start)
        );
        advance(&mut s, one.end);
        let q = s.cycle.squad(sq).unwrap();
        assert_eq!(q.route, vec![other]);
        assert!(q.trip.as_ref().is_some_and(|t| t.once.is_none()));
        // 召回: the trip under way comes back, then nothing more.
        let end = q.trip.as_ref().unwrap().end;
        crate::mech::squads::recall(&mut s, sq).unwrap();
        advance(&mut s, end + 3600);
        let q = s.cycle.squad(sq).unwrap();
        assert!(q.trip.is_none() && q.route.is_empty());
        assert!(crate::mech::squads::recall(&mut s, sq).is_err());
        // A one-off with no fight on it is refused.
        let e = crate::mech::squads::sortie(&mut s, sq, &[border], false).unwrap_err();
        assert_eq!(e, t!("err.sortie_no_fight", tile = board::label(border)));
    }

    #[test]
    fn below_the_med_line_the_squad_waits_at_home_and_goes_by_itself() {
        let mut s = started(5);
        let sq = squad(&s);
        s.org
            .rules
            .insert(crate::data::hooks::RULE_AUTO_MEDICATE.into(), true);
        s.org.med_line = crate::mech::state::MedLine {
            below_pct: 60,
            reserve: 0,
        };
        let id = s.cycle.members(sq).next().unwrap();
        let max = crate::mech::medic::health(&s, id).unwrap().max;
        s.op_mut(id).unwrap().fighter_mut().damage = max * 3 / 4;
        let healing = crate::data::Res::with(crate::data::ResRole::Healing);
        s.cycle.resources[healing] = 0;
        let f = front(&s);
        crate::mech::squads::sortie(&mut s, sq, &[f], true).unwrap();
        let q = s.cycle.squad(sq).unwrap();
        assert!(q.trip.is_none(), "waits");
        assert_eq!(
            q.wait.as_ref().map(|w| (w.kind, w.op)),
            Some((WaitKind::Hurt, Some(id)))
        );
        assert!(s
            .events
            .iter()
            .any(|e| e.text.key == "event.trip.wait_hurt"));
        // Medicine comes in: the 用药线 heals and the squad sets out by itself.
        s.cycle.resources[healing] = 10_000;
        let t = s.time + 3600;
        advance(&mut s, t);
        let q = s.cycle.squad(sq).unwrap();
        assert!((q.trip.is_some() || q.trips > 0) && q.wait.is_none());
        // With the 用药线 off nobody waits for wounds.
        let mut s = started(5);
        s.op_mut(id).unwrap().fighter_mut().damage = max * 3 / 4;
        crate::mech::squads::sortie(&mut s, sq, &[f], true).unwrap();
        assert!(s.cycle.squad(sq).unwrap().trip.is_some());
    }

    /// A front tile and a tile of ours next to it, ours held (not in alert) with a building that
    /// carries `tag` on it.
    fn by_building(s: &mut GameState, tag: &str) -> (Cell, Cell) {
        let f = front(s);
        let o = board::neighbors(f)
            .find(|&n| s.cycle.is_owned(n) && n != board::hq())
            .or_else(|| board::neighbors(f).find(|&n| s.cycle.is_owned(n)))
            .unwrap();
        build_tagged(s, o, tag);
        (o, f)
    }

    fn build_tagged(s: &mut GameState, tile: Cell, tag: &str) {
        let tag = crate::data::Tag::named(tag).unwrap();
        let def = content()
            .facilities
            .iter()
            .find(|d| d.tags.contains(&tag))
            .unwrap();
        s.cycle.tile_mut(tile).warden = balance().warden_max;
        s.cycle.build(tile, &def.id);
    }

    fn row_of(tag: &str) -> &'static crate::data::ReactionDef {
        let tag = crate::data::Tag::named(tag).unwrap();
        content()
            .rows(crate::data::Occasion::Pass)
            .find(|r| matches!(&r.row, crate::data::ReactionRow::Pass(p) if p.tag == tag))
            .unwrap()
    }

    #[test]
    fn passing_a_building_gives_its_tag_into_the_next_fight_and_home_clears_it() {
        let mut s = started(5);
        let sq = squad(&s);
        let (o, f) = by_building(&mut s, "guard");
        let row = row_of("guard");
        let crate::data::ReactionRow::Pass(p) = &row.row else {
            unreachable!()
        };
        let gift = p.give.unwrap();
        s.cycle.squad_at_mut(0).route = vec![o, f];
        let t = s.time;
        let mut copy = s.clone();
        let trip = plan_trip(&mut copy, sq, t).unwrap();
        let at = trip.chain.iter().find(|x| x.tile == o).unwrap();
        assert_eq!(at.passed, vec![row.id.clone()]);
        assert_eq!(trip.passed, vec![(o, row.id.clone())]);
        let (_, input) = trip.inputs.iter().find(|(i, _)| *i == f).unwrap();
        assert!(input
            .allies
            .iter()
            .all(|a| a.start_tags.contains(&(gift.tag, gift.n))));
        assert!(trip.results.iter().any(|r| r.tile == f && r.boosted));
        // Back home, what lasts the trip is gone.
        set(&mut s, sq, &[o, f]).unwrap();
        let end = s.cycle.squad_at(0).trip.as_ref().unwrap().end;
        advance(&mut s, end + 1);
        for o in s.cycle.member_ops(sq) {
            assert!(o.fighter().tags.iter().all(|(t, _)| t.def().lingers()));
        }
    }

    #[test]
    fn a_gift_for_the_foes_goes_on_one_of_them() {
        let mut s = started(5);
        let sq = squad(&s);
        let (o, f) = by_building(&mut s, "academic");
        let crate::data::ReactionRow::Pass(p) = &row_of("academic").row else {
            unreachable!()
        };
        let gift = p.give.unwrap();
        assert_eq!(gift.to, crate::data::GiftTo::Foe);
        s.cycle.squad_at_mut(0).route = vec![o, f];
        let t = s.time;
        let trip = plan_trip(&mut s.clone(), sq, t).unwrap();
        let (_, input) = trip.inputs.iter().find(|(i, _)| *i == f).unwrap();
        let marked: Vec<usize> = input.waves[0]
            .iter()
            .enumerate()
            .filter(|(_, e)| e.start_tags.contains(&(gift.tag, gift.n)))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(marked.len(), 1);
        // The one the rule picks, on the wave as staged without the gift.
        let bare = route_battle(&s, &[], f, false);
        assert_eq!(Some(marked[0]), gift_target(&bare.waves[0]));
    }

    /// 路过给敌人的标签挂在谁身上（issue 7 第 2 点）：第一波里带护盾进场的优先，其次血最多的，
    /// 一样多取排在前面的。遍历内容里每一对敌人（各种层级）排成一波来查；“带护盾进场”按句式认，
    /// 和战斗里开打前那一刻谁身上真有护盾对得上。
    #[test]
    fn the_foes_gift_goes_on_the_shielded_then_the_biggest() {
        use crate::mech::battle::report::{BattleKind, LogKind, Side};
        let c = content();
        let ids: Vec<&String> = c.enemies.keys().collect();
        let mut shielded = 0;
        for id in &ids {
            let spec = crate::mech::unit::enemy_spec(id, 2, 10_000);
            let input = BattleInput {
                kind: BattleKind::Route,
                allies: vec![crate::mech::unit::enemy_spec(ids[0], 1, 10_000)],
                waves: vec![vec![spec.clone()]],
                ally_tags: vec![],
                enemy_tags: vec![],
                scene: vec![],
                setting: Default::default(),
                record: true,
            };
            let r = battle::simulate(&input);
            let before_anyone_acts: Vec<_> = r
                .log
                .iter()
                .take_while(|l| l.kind != LogKind::Action)
                .collect();
            let shown = before_anyone_acts
                .iter()
                .rev()
                .find(|l| !l.snap.is_empty())
                .is_some_and(|l| l.snap.iter().any(|u| u.side == Side::Enemy && u.shield > 0));
            assert_eq!(battle::comes_shielded(&spec), shown, "{id}");
            shielded += shown as u32;
        }
        assert!(shielded > 0, "no enemy comes in behind a shield");
        for a in &ids {
            for b in &ids {
                for (la, lb) in [(1, 1), (1, 3), (3, 1)] {
                    let wave = vec![
                        crate::mech::unit::enemy_spec(a, la, 10_000),
                        crate::mech::unit::enemy_spec(b, lb, 10_000),
                    ];
                    let k = gift_target(&wave).unwrap();
                    let key = |u: &UnitSpec| (battle::comes_shielded(u), u.max_hp - u.damage);
                    for (i, u) in wave.iter().enumerate() {
                        assert!(
                            key(u) < key(&wave[k]) || (key(u) == key(&wave[k]) && i >= k),
                            "{a} L{la} + {b} L{lb}: picked {k}"
                        );
                    }
                }
            }
        }
        assert_eq!(gift_target(&[]), None);
    }

    #[test]
    fn one_kind_of_building_meets_a_squad_once_a_trip_at_the_highest_level() {
        let mut s = started(5);
        let (o, f) = by_building(&mut s, "guard");
        let other = board::neighbors(o).find(|&n| n != f).unwrap();
        s.cycle.annex(other);
        build_tagged(&mut s, other, "guard");
        let route = vec![other, o, f];
        let rows = crate::mech::reactions::passes(&s.cycle, &route);
        assert_eq!(
            rows.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
            vec![other]
        );
        // The one further on is higher: that one.
        s.cycle.raise_building(o);
        let rows = crate::mech::reactions::passes(&s.cycle, &route);
        assert_eq!(rows.iter().map(|(t, _)| *t).collect::<Vec<_>>(), vec![o]);
        // A building on ground in alert gives nothing.
        s.cycle.tile_mut(o).warden = 0;
        let rows = crate::mech::reactions::passes(&s.cycle, &route);
        assert_eq!(
            rows.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
            vec![other]
        );
    }

    /// 路过给“全队”的（标签、治疗、清标签）只给小队容器的直接成员，槽里带来的人不算全队。
    #[test]
    fn passing_gives_the_squad_not_what_rides_in_its_slots() {
        use crate::data::sentence::Outcome as Step;
        let tag = crate::data::Tag::stacking().next().unwrap();
        let member = |id: u32, host: Option<u32>| Member {
            id,
            spec: crate::mech::unit::class_unit("vanguard", "op:1"),
            max: 100,
            hurt: Hurt {
                damage: 50,
                down: false,
                tags: vec![(tag, 1)],
            },
            host,
        };
        let mut party = vec![member(1, None), member(2, Some(1))];
        let row = crate::data::PassRow {
            tag: crate::data::Tag::origins().next().unwrap(),
            give: Some(crate::data::PassGift {
                tag,
                n: 1,
                to: crate::data::GiftTo::Squad,
            }),
            then: vec![Step::Heal {
                bp: 10_000,
                of: crate::data::sentence::Of::MaxHp,
                scale: None,
                per: Default::default(),
                to: Default::default(),
            }],
        };
        assert!(pass_by(&row, &mut party, &mut vec![]));
        assert_eq!(party[0].hurt.damage, 0, "the member is healed");
        assert_eq!(party[0].hurt.tags, vec![(tag, 2)], "and given the stack");
        assert_eq!(party[1].hurt.damage, 50, "the rider is not");
        assert_eq!(party[1].hurt.tags, vec![(tag, 1)]);
    }
}
