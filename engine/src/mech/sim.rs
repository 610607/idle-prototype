//! Time. Online and offline use the same discrete-event loop: jump to the next event (a trip
//! returning, a surge, the hourly settlement), process everything due at that instant in a fixed
//! order, then let the 规章 (automation rules) react. Forecasts run the same loop on a copy.

use crate::data::board;
use crate::data::{balance, content, OrgPerks};
use crate::kernel::clock::{self, Timeline};
use crate::kernel::geom::Cell;
use crate::kernel::rng::Rng;
use crate::mech::defense;
use crate::mech::economy;
use crate::mech::mapgen;
use crate::mech::operative::{self};
use crate::mech::registry::BEATS;
use crate::mech::routes;
use crate::mech::state::*;
use crate::mech::wiring::{Beat, Frame};
use crate::mech::world;
use crate::{l10n, t, txt};
use std::collections::BTreeMap;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::ChooseMap { index } => choose_map(state, *index),
        Command::Collapse => collapse(state),
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// New game, map choice, cycle reset
// ---------------------------------------------------------------------------

fn previews(rng: &mut Rng) -> Vec<MapPreview> {
    let c = content();
    (0..3)
        .map(|i| {
            let seed = rng.next_u64() >> 11;
            let m = &c.modifiers
                [(i + rng.below(c.modifiers.len() as u32) as usize) % c.modifiers.len()];
            mapgen::preview(seed, &m.id)
        })
        .collect()
}

fn empty_cycle(number: u32, previews: Vec<MapPreview>) -> Cycle {
    Cycle {
        number,
        phase: Phase::ChoosingMap,
        previews,
        seed: 0,
        modifier: String::new(),
        board: *crate::data::board::default_board(),
        started_at: 0,
        paused_secs: 0,
        asleep: Default::default(),
        entities: crate::mech::query::fresh_store(),
        roster: vec![],
        candidates: vec![],
        resources: Default::default(),
        carry: crate::data::Res::zeros(),
        ledger_at: 0,
        rate: crate::data::Res::zeros(),
        stats: Default::default(),
        core_cut: 0,
        research_offers: vec![],
        research_count: 0,
        rerolls: 0,
        reactions: Default::default(),
        rows_hit: Default::default(),
        armory: Default::default(),
        med_short: false,
        unlocks: None,
        map: None,
        done: Default::default(),
        script: None,
        mode: MapMode::Running,
        errand: None,
        threat_reads_stock: None,
        costs: None,
        missions_done: vec![],
    }
}

pub fn new_game(seed: u64, now: i64, device: &str) -> GameState {
    let mut rng = Rng::new(seed);
    let pv = previews(&mut rng);
    let mut rules = BTreeMap::new();
    for r in &content().rules {
        rules.insert(r.id.clone(), false);
    }
    GameState {
        version: SAVE_VERSION,
        revision: 0,
        device: device.to_string(),
        rng,
        time: now,
        next_id: 1,
        org: Org {
            exp: 0,
            cycles: 0,
            carry: None,
            carried: None,
            old_faces: vec![],
            rules,
            specials: vec![],
            met_specials: vec![],
            sealed: vec![],
            history: vec![],
            earlier: None,
            archive: vec![],
            known_doctrines: vec![],
            codex: Default::default(),
            tasks_done: vec![],
            med_line: Default::default(),
            departments: Default::default(),
            revealed: Default::default(),
        },
        cycle: empty_cycle(1, pv),
        events: vec![],
        debug: false,
        reports: vec![],
        command_shortfall: None,
        tide_log: None,
        trace: None,
        away: None,
        mailbox: vec![],
    }
}

/// A new game with a start configuration (`unlocks::Start`: which unlocks are open). `new_game`
/// is `Start::default()`: everything open.
pub fn new_game_with(
    seed: u64,
    now: i64,
    device: &str,
    start: &crate::mech::unlocks::Start,
) -> GameState {
    let mut state = new_game(seed, now, device);
    state.cycle.unlocks = crate::mech::unlocks::start(&start.profile);
    state
}

pub fn choose_map(state: &mut GameState, index: usize) -> Result<(), String> {
    let _here = state.here();
    let b = balance();
    if state.cycle.phase != Phase::ChoosingMap {
        return Err(t!("err.cycle_started"));
    }
    let p = state
        .cycle
        .previews
        .get(index)
        .ok_or_else(|| t!("err.no_map"))?
        .clone();
    let g = mapgen::generate(p.seed, &p.modifier);
    let level = state.org.level();
    let cy = &mut state.cycle;
    cy.phase = Phase::Active;
    cy.seed = p.seed;
    cy.modifier = p.modifier.clone();
    cy.started_at = state.time;
    cy.set_tiles(g.tiles, &g.owned);
    cy.set_districts(g.districts, &g.zones);
    let perks = &b.org_perks;
    let mut start = b.start_resources.clone();
    if level >= perks.start_bonus {
        start.add(&b.start_resources.map(|v| v * perks.start_bonus_bp / 10_000));
    }
    crate::mech::ledger::open(cy, start);
    // 快反规章: the first ring starts fully held.
    if level >= perks.rapid_response {
        for i in 0..board::tiles() as Cell {
            if crate::mech::pressure::starts_held(cy, i) {
                cy.tile_mut(i).warden = b.warden_max;
            }
        }
    }
    world::reveal_frontier(cy);

    // Starting crew from HQ, plus every special operative kept from earlier cycles.
    let mut ops = Vec::new();
    for class in &crate::data::start::start().crew {
        let id = state.next_id;
        state.next_id += 1;
        ops.push(operative::starter(&mut state.rng, id, class));
    }
    for sp in &state.org.specials {
        ops.push(sp.to_operative());
    }
    let squads = 1 + OrgPerks::count(&b.org_perks.squads, level);
    let mut first: Vec<u32> = ops.iter().take(3).map(|o| o.id.0).collect();
    join_carried(&state.org, &mut ops, &mut first);
    let mut sq = Vec::new();
    for k in 0..squads {
        let id = state.next_id;
        state.next_id += 1;
        sq.push(Squad::new(id, l10n::Text::item("names.squad", k as u16)));
    }
    let lead = sq[0].id;
    state.cycle.set_squads(sq);
    state.cycle.muster(ops, lead, &first);
    // 空队补人: a squad the org level adds starts with whoever is left on the bench.
    crate::mech::squads::fill_empty(state);
    // Sealed equipment comes back out; filed doctrines start held.
    state.cycle.restock(&state.org.sealed, &state.org.archive);
    sealed_people(state);
    crate::mech::unlocks::seat_departments(state);
    let n = state.cycle.number;
    state.event(
        EventKind::Info,
        txt!(
            "event.cycle_started",
            n = n,
            modifier = l10n::name("modifier", &p.modifier)
        ),
        None,
        None,
        None,
    );
    Ok(())
}

/// A new game on a fixed map (`maps.json`) instead of the map choice: the cycle starts right
/// away with the map's tiles, crew, resources and pace. `new_game` and `choose_map` stay as they
/// are (random maps).
pub fn new_map_game(seed: u64, now: i64, device: &str, map: &str) -> Result<GameState, String> {
    let mut state = new_game(seed, now, device);
    start_map(&mut state, map)?;
    Ok(state)
}

/// Start the cycle on fixed map `map` (between cycles).
pub fn start_map(state: &mut GameState, map: &str) -> Result<(), String> {
    let b = balance();
    if state.cycle.phase != Phase::ChoosingMap {
        return Err(t!("err.cycle_started"));
    }
    let m = content().map(map).ok_or_else(|| t!("err.no_map"))?;
    state.cycle.board = m.board();
    let _here = state.here();
    let mut g = mapgen::fixed(m);
    // 街区主色: a fixed map has no map seed, so the colours take theirs from the game's stream
    // without drawing from it (a copy is drawn), so nothing else the seed decides moves.
    let paint_seed = state.rng.clone().next_u64();
    mapgen::paint(
        &mut crate::kernel::rng::Rng::new(paint_seed ^ mapgen::PAINT_SALT),
        &mut g.districts,
        &g.zones,
    );
    let cy = &mut state.cycle;
    cy.phase = Phase::Active;
    cy.previews = vec![];
    cy.seed = 0;
    cy.modifier = String::new();
    cy.map = Some(m.id.clone());
    cy.unlocks = crate::mech::unlocks::start(&m.unlocks);
    cy.script = crate::mech::script::start(m);
    crate::mech::unlocks::seat_departments(state);
    let cy = &mut state.cycle;
    cy.started_at = state.time;
    cy.set_tiles(g.tiles, &g.owned);
    cy.set_districts(g.districts, &g.zones);
    // 开局就占着的城区格（`MapTileDef::owned`，家门口的巷子）：和占下来一样是民居，原住民进街区。
    for &i in &g.owned {
        if cy.tile(i).terrain != crate::mech::state::Terrain::City {
            continue;
        }
        cy.tile_mut(i).ever_owned = true;
        cy.build(i, crate::data::hooks::HOUSING);
        let natives = cy.tile(i).natives;
        if let Some(d) = cy.district_of(i) {
            cy.district_mut(d).population += natives;
        }
    }
    crate::mech::ledger::open(cy, m.resources.clone());
    // A small map keeps a small medicine stock: its 用药线 starts with a reserve to match.
    if let Some(r) = m.med_reserve {
        state.org.med_line.reserve = r;
    }
    let cy = &mut state.cycle;
    world::reveal_frontier(cy);

    // The map's crew, all in the first squad; specials kept from earlier cycles join the roster.
    let mut ops = Vec::new();
    for class in &m.crew {
        let id = state.alloc_id();
        let mut op = operative::starter(&mut state.rng, id, class);
        if m.steady_crew {
            operative::steady(&mut op);
        }
        ops.push(op);
    }
    let mut first: Vec<u32> = ops.iter().take(b.squad_size).map(|o| o.id.0).collect();
    for sp in &state.org.specials {
        ops.push(sp.to_operative());
    }
    join_carried(&state.org, &mut ops, &mut first);
    let sid = state.alloc_id();
    let only = vec![Squad::new(sid, l10n::Text::item("names.squad", 0))];
    state.cycle.set_squads(only);
    state.cycle.muster(ops, sid, &first);
    state.cycle.restock(&state.org.sealed, &state.org.archive);
    sealed_people(state);
    let n = state.cycle.number;
    state.event(
        EventKind::Info,
        txt!(
            "event.cycle_started",
            n = n,
            modifier = l10n::name("map", map)
        ),
        None,
        None,
        None,
    );
    // What the script gives at once (its opening hint).
    crate::mech::script::refresh(state);
    Ok(())
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct CycleResults {
    pub management: i64,
    pub defense: i64,
    pub exploration: i64,
    pub total: i64,
    pub lines: Vec<(String, i64)>,
}

pub fn cycle_results(state: &GameState) -> CycleResults {
    use crate::mech::score::{self, Group};
    let items = score::breakdown(state);
    let lines = items
        .iter()
        .filter(|i| i.always)
        .map(|i| (l10n::tr(i.key), i.value))
        .collect();
    let management = score::group_total(&items, Group::Management);
    let defense = score::group_total(&items, Group::Defense);
    let exploration = score::group_total(&items, Group::Exploration);
    CycleResults {
        management,
        defense,
        exploration,
        total: management + defense + exploration,
        lines,
    }
}

/// 收束防线: bank this cycle's results and start choosing the next map.
pub fn collapse(state: &mut GameState) -> Result<(), String> {
    if state.cycle.phase != Phase::Active {
        return Err(t!("err.cycle_not_started"));
    }
    // 家只增不减（#263）：不收束。
    if state.cycle.is_home() {
        return Err(t!("err.home_stays"));
    }
    let r = cycle_results(state);
    state.org.exp += r.total;
    state.org.cycles += 1;
    let kept = balance().history_kept;
    state.org.record(
        CycleSummary {
            number: state.cycle.number,
            modifier: state.cycle.modifier.clone(),
            exp: r.total,
            management: r.management,
            defense: r.defense,
            exploration: r.exploration,
            ended_at: state.time,
        },
        kept,
    );
    // Special operatives keep what they grew this cycle (not their equipment: it is per-cycle
    // unless sealed).
    for op in state
        .cycle
        .operatives()
        .filter(|o| o.persona().special.is_some())
    {
        if let Some(slot) = state
            .org
            .specials
            .iter_mut()
            .find(|s| s.persona.special == op.persona().special)
        {
            *slot = SealedSpecial::of(op);
        }
    }
    // 带走: the marked operative with the traits picked; with no mark, whoever was carried in
    // stays carried as they came, as long as they are still on the roster.
    let pick = state.org.carry.take();
    let here = |id: u32| state.cycle.operatives().find(|o| o.id.0 == id);
    state.org.carried = match pick.as_ref().and_then(|p| here(p.op).map(|o| (o, p))) {
        Some((op, p)) => Some(SealedSpecial::carried(op, &p.traits)),
        None => state.org.carried.take().filter(|c| here(c.id.0).is_some()),
    };
    let carried = state.org.carried.as_ref().map(|c| c.persona.name.clone());
    // 旧人重逢池: the ordinary operatives not carried out are remembered, newest last.
    let kept = state.org.carried.as_ref().map(|c| c.id);
    let left: Vec<OldFace> = state
        .cycle
        .operatives()
        .filter(|o| o.persona().special.is_none() && Some(o.id) != kept)
        .map(|o| OldFace::of(o, state.cycle.number))
        .collect();
    state.org.remember_faces(left);
    let pv = previews(&mut state.rng);
    let next = state.cycle.number + 1;
    let board = state.cycle.board;
    state.cycle = empty_cycle(next, pv);
    // 下一轮的图和这一轮一样大。
    state.cycle.board = board;
    state.event(
        EventKind::Info,
        txt!("event.collapsed", exp = r.total),
        None,
        None,
        None,
    );
    if let Some(name) = carried {
        state.event(
            EventKind::Info,
            txt!("event.carried", name = name),
            None,
            None,
            None,
        );
    }
    Ok(())
}

/// 封存的东西里能出战的（定义上有“可出战”块：也能装配的人）回来时是一个人：按它的
/// 定义新生成，上花名册、坐板凳（不连带：它当初槽里的东西不跟着来）。
fn sealed_people(state: &mut GameState) {
    let people: Vec<String> = state
        .org
        .sealed
        .iter()
        .filter(|d| content().def(d).is_some_and(|x| x.fighter.is_some()))
        .cloned()
        .collect();
    for d in people {
        let id = state.alloc_id();
        let origin = crate::mech::operative::Origin {
            label: txt!("origin.sealed"),
            district: None,
            profession: None,
            flavor_trait: None,
            policy_trait: None,
            rarity_bonus_bp: 0,
            min_rarity: 0,
            lock_trait: None,
        };
        let op = crate::mech::operative::generate(&mut state.rng, id, &d, &origin);
        let eid = op.id;
        state.cycle.admit(op);
        state.cycle.roster.push(eid);
        state.cycle.bench(eid.0);
    }
}

/// The operative carried out of the last cycle joins the roster and takes the last seat of the
/// first squad (the squad stays its size; whoever sat there waits at home).
fn join_carried(org: &crate::mech::state::Org, ops: &mut Vec<Operative>, first: &mut Vec<u32>) {
    let Some(c) = &org.carried else { return };
    let op = c.to_operative();
    // They take the seat of someone of their own class if the squad has one (the line-up keeps
    // its shape); otherwise the last seat.
    let same = first
        .iter()
        .position(|id| ops.iter().any(|o| o.id.0 == *id && o.def == op.def));
    let seat = same.or(first.len().checked_sub(1));
    ops.push(op);
    if let Some(i) = seat {
        first[i] = c.id.0;
    }
}

// ---------------------------------------------------------------------------
// The event loop
// ---------------------------------------------------------------------------

/// The clock's view of a game: what happens when, and in which order at one instant. The loop
/// itself is `kernel::clock`; the steps and their order at one instant are the table
/// `registry::BEATS`. A new periodic mechanic writes a `Beat` and adds one row there.
impl Timeline for GameState {
    /// The border and the pace, fixed for one instant.
    type Frame = Frame;

    fn now(&self) -> i64 {
        self.time
    }

    fn set_now(&mut self, t: i64) {
        self.time = t;
    }

    fn running(&self) -> bool {
        self.cycle.phase == Phase::Active
    }

    fn begin(&mut self) {
        // 账本：结账到现在，记下命令以后的产出速率（#273 第 2.4 节）。
        crate::mech::ledger::sync(self);
        crate::mech::registry::refresh_rate(self);
        // Squads that are idle but able start right away.
        let ids: Vec<u32> = self.cycle.squads().map(|s| s.id).collect();
        for id in &ids {
            let now = self.time;
            routes::try_start(self, *id, now);
        }
    }

    fn frame(&self) -> Frame {
        Frame {
            border: world::border_tiles(&self.cycle),
            pace: crate::mech::pace::of(&self.cycle),
            paused_secs: self.cycle.paused_secs,
        }
    }

    fn next_event(&self, f: &Frame) -> i64 {
        let t = self.time;
        BEATS
            .iter()
            .filter_map(|b| (b.next)(self, f, t))
            .min()
            .expect("the settlement always has a next instant")
    }

    fn due(&self, f: &Frame, t: i64) -> bool {
        BEATS.iter().any(|b| (b.due)(self, f, t))
    }

    fn instant(&mut self, f: &Frame, t: i64) {
        for b in BEATS {
            (b.step)(self, f, t);
        }
    }
}

/// Advance the simulation to `target` (the clock loop over this game's timeline). A fixed map
/// may bound how much absence one catch-up simulates (`MapDef::offline_cap_secs`): the first
/// `cap` seconds are played out in full. The rest passes without simulation, keeping
/// both the phase of periodic rules and the remaining delay of pending deadlines.
pub fn advance(state: &mut GameState, target: i64) {
    advance_one(state, target);
    // 另一张大地图各推各的（`mech::worlds`）：两张图推进时互不读写，先后不影响结果。
    crate::mech::worlds::with_away(state, |away| advance_one(away, target));
}

/// 推进正在推进的这一张图。
fn advance_one(state: &mut GameState, target: i64) {
    let _here = state.here();
    let cap = state
        .cycle
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .map_or(0, |m| m.offline_cap_secs);
    // 暂停、逐步中（`mech::errand`）：墙钟走、图内时间不动，按跳过算。
    if state.cycle.mode != MapMode::Running {
        if target > state.time {
            skip(state, target - state.time);
        }
        return;
    }
    if cap > 0 && state.cycle.phase == Phase::Active && target - state.time > cap {
        let played = state.time + cap;
        clock::advance(state, played);
        skip(state, target - played);
    } else {
        clock::advance(state, target);
    }
    // 停在两刻之间时，余额也结到现在（读不改结果，只是让界面看到的是此刻的余额）。
    crate::mech::ledger::sync(state);
}

/// 逐步（小地图走一步，`mech::errand::step`）：这张图推进 `secs` 秒，墙钟不动。先照常推到
/// 墙钟后 `secs` 秒，再把这段算回暂停（负的跳过），等着的倒计时和周期规则的相位一起挪回来。
pub fn step_map(state: &mut GameState, secs: i64) {
    let _here = state.here();
    let wall = state.time;
    clock::advance(state, wall + secs);
    skip(state, -secs);
    crate::mech::ledger::sync(state);
}

/// Let wall time pass while keeping the time left on each timer.
fn skip(state: &mut GameState, gap: i64) {
    state.time += gap;
    state.cycle.paused_secs += gap;
    for pause in BEATS.iter().filter_map(|beat| beat.pause) {
        pause(state, gap);
    }
}

/// 时钟：来潮。地图自己的（按格子顺序，边境在这一刻固定）和固定地图编排的，共用回城之后、来潮之前
/// 算一次的经济数，所以是一步。
pub const SURGE: Beat = Beat {
    name: "surge",
    next: |s, f, t| {
        [
            defense::surge_next(f, t),
            crate::mech::script::next_tide_after(&s.cycle, t),
        ]
        .into_iter()
        .flatten()
        .min()
    },
    due: |s, f, t| {
        defense::surge_due(f, t) || crate::mech::script::next_tide_after(&s.cycle, t - 1) == Some(t)
    },
    pause: Some(crate::mech::script::pause_tides),
    step: |state, f, t| {
        let calc = economy::calc(state);
        defense::surges(state, &calc, f, t);
        crate::mech::script::tides(state, &calc, t);
    },
};

/// 时钟：整点记一次防线自给（跟着结算，自己不定时刻）。
pub const SELF_SUFFICIENT: Beat = Beat::each_instant("self_sufficient", |state, f, t| {
    if f.hour_due(t) {
        self_sufficiency_tick(state);
    }
});

/// Patrol gain per surge interval on each owned border tile, from current routes.
pub fn patrol_rates(state: &GameState) -> BTreeMap<Cell, i32> {
    let b = balance();
    let pace = crate::mech::pace::of(&state.cycle);
    let mut out = BTreeMap::new();
    for s in state.cycle.squads() {
        if state.cycle.squad_size(s.id) == 0 || s.route.is_empty() {
            continue;
        }
        let dur = s
            .last
            .as_ref()
            .or(s.trip.as_ref())
            .map(|t| t.end - t.start)
            .unwrap_or(0);
        if dur <= 0 {
            continue;
        }
        let trips = pace.surge_interval * 100 / dur; // x100
        for &i in &s.route {
            if state.cycle.is_owned(i) {
                *out.entry(i).or_insert(0) += (b.warden_patrol as i64 * trips / 100) as i32;
            }
        }
    }
    out
}

/// 防线自给: every border tile either holds its surges or is patrolled back faster than it loses.
pub fn self_sufficient(state: &GameState) -> bool {
    let b = balance();
    let border = world::border_tiles(&state.cycle);
    if border.is_empty() {
        return false;
    }
    let patrol = patrol_rates(state);
    border.iter().all(|i| {
        let t = state.cycle.tile(*i);
        // Proven, not assumed: the last surge here was held, or patrols make up a loss.
        !state.cycle.is_alert(*i)
            && (t.last_surge == Some(true)
                || patrol.get(i).copied().unwrap_or(0) >= b.warden_surge_loss)
    })
}

fn self_sufficiency_tick(state: &mut GameState) {
    if self_sufficient(state) {
        state.cycle.stats.self_sufficient_hours += 1;
    }
}

// ---------------------------------------------------------------------------
// Forecast
// ---------------------------------------------------------------------------

/// Run a copy forward and collect every surge: the tide table.
pub fn forecast(state: &GameState, secs: i64) -> Vec<TideEntry> {
    forecast_run(state, secs).0
}

/// [`forecast`], also handing back the copy where the forecast left it (at `state.time + secs`),
/// so that a later forecast of the same game can go on from there ([`extend_run`]).
pub fn forecast_run(state: &GameState, secs: i64) -> (Vec<TideEntry>, GameState) {
    let mut copy = state.scratch();
    copy.tide_log = Some(Vec::new());
    copy.trace = None;
    let target = copy.time + secs;
    advance(&mut copy, target);
    let tide = copy.tide_log.replace(Vec::new()).unwrap_or_default();
    (tide, copy)
}

/// Go on with a forecast's copy ([`forecast_run`]) to `to`, returning the surges on the way. Equal
/// to the tail of a fresh forecast from the game as it is by then, when the game took no command in
/// between (time passing is all that happened to it) and neither run is cut short by the offline
/// cap ([`forecast_capped`]): playing on is the same whether the game or a copy of it plays.
pub fn extend_run(copy: &mut GameState, to: i64) -> Vec<TideEntry> {
    advance(copy, to);
    copy.tide_log.replace(Vec::new()).unwrap_or_default()
}

/// A tide table with the copy that made it (`forecast_run`), so the next one can go on from it.
pub struct TideRun {
    pub entries: Vec<TideEntry>,
    copy: GameState,
    /// The game's revision and time the run started from.
    revision: u64,
    from: i64,
}

/// The tide table of `state` over its horizon (`Pace::tide_horizon`). When `prev` was made from
/// the same game with no command since (same revision, earlier or same time, its copy not yet
/// behind the game) and neither run is
/// cut by the offline cap, it is `prev`'s tail played on from `prev`'s copy ([`extend_run`]),
/// equal to a fresh [`forecast_run`] (`tests/invariants.rs` checks it) at a sliver of the cost.
pub fn tide_on(state: &GameState, prev: Option<TideRun>) -> TideRun {
    let horizon = state.cycle.pace().tide_horizon;
    let (now, revision) = (state.time, state.revision);
    let end = now + horizon;
    let prev = prev.filter(|p| tide_goes_on(state, p));
    match prev {
        Some(mut p) => {
            p.entries.retain(|e| e.t > now);
            let more = extend_run(&mut p.copy, end);
            p.entries.extend(more);
            p.from = now;
            p
        }
        None => {
            let (entries, copy) = forecast_run(state, horizon);
            TideRun {
                entries,
                copy,
                revision,
                from: now,
            }
        }
    }
}

/// A forecast played in pieces (#354): the same copy as [`forecast_run`] is played on a slice of
/// game time at a time, so a client can spread it over several frames. Playing on in pieces is the
/// same as playing on in one go (the game itself is played on second by second), as long as the
/// forecast is not cut by the offline cap ([`forecast_capped`]): the cap only cuts one long jump,
/// so such a forecast is not started in pieces ([`TideJob::start`] gives `None`).
pub struct TideJob {
    copy: GameState,
    end: i64,
    entries: Vec<TideEntry>,
    revision: u64,
    from: i64,
}

impl TideJob {
    /// The forecast of `state` over its horizon, not yet played; `None` when the offline cap would
    /// cut it (then only [`tide_on`] in one go gives the same table).
    pub fn start(state: &GameState) -> Option<TideJob> {
        let horizon = state.cycle.pace().tide_horizon;
        if forecast_capped(state, horizon) {
            return None;
        }
        let mut copy = state.scratch();
        copy.tide_log = Some(Vec::new());
        copy.trace = None;
        Some(TideJob {
            end: copy.time + horizon,
            copy,
            entries: Vec::new(),
            revision: state.revision,
            from: state.time,
        })
    }

    /// Whether this forecast still stands for `state`: no command since it started (time passing
    /// is fine, [`tide_on`] plays the rest on from it).
    pub fn fits(&self, state: &GameState) -> bool {
        self.revision == state.revision && self.from <= state.time
    }

    /// Play on at most `secs` more game seconds; true once the whole horizon is played.
    pub fn step(&mut self, secs: i64) -> bool {
        let to = (self.copy.time + secs.max(1)).min(self.end);
        if to > self.copy.time {
            let more = extend_run(&mut self.copy, to);
            self.entries.extend(more);
        }
        self.copy.time >= self.end
    }

    /// The finished forecast, as [`forecast_run`] would have made it at the start; hand it to
    /// [`tide_on`] to bring it up to the game's time.
    pub fn finish(self) -> TideRun {
        TideRun {
            entries: self.entries,
            copy: self.copy,
            revision: self.revision,
            from: self.from,
        }
    }
}

/// Whether [`tide_on`] with `prev` goes on from it (cheap) rather than forecasting afresh.
pub fn tide_goes_on(state: &GameState, prev: &TideRun) -> bool {
    let horizon = state.cycle.pace().tide_horizon;
    // 副本得还没落在局面后头：落后了（干等的比预报跨度还久），从副本接着补会把已经过去的那段
    // 来潮也补进表里，而且补得比重新预报还久，不如重新算。
    prev.revision == state.revision
        && prev.from <= state.time
        && state.time <= prev.copy.time
        && prev.copy.time <= state.time + horizon
        && !forecast_capped(state, horizon)
}

/// Whether a forecast `secs` long from `state` is cut short by the fixed map's offline cap
/// (`MapDef::offline_cap_secs`): it then plays the cap and skips the rest.
pub fn forecast_capped(state: &GameState, secs: i64) -> bool {
    state
        .cycle
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .is_some_and(|m| m.offline_cap_secs > 0 && secs > m.offline_cap_secs)
}

/// 来潮失守了几次（潮汐表里没守住、也不是因告急跳过的）。
pub fn lost_in(tide: &[TideEntry]) -> usize {
    tide.iter().filter(|e| !e.held && !e.skipped_alert).count()
}

/// 和 [`forecast`] 一样往后算潮汐表，但失守数到 `cap` 次就停，返回 `None`；没数到就是整张表。
/// 机器人比较几个候选命令时用：比眼下最好的那个失守得还多的，不用算完。停之前走的和 `forecast`
/// 一模一样（`clock::advance_until`）；固定地图上一次补算会被截断的长度（`offline_cap_secs`）
/// 照旧整段算。
pub fn forecast_below(state: &GameState, secs: i64, cap: usize) -> Option<Vec<TideEntry>> {
    let mut copy = state.scratch();
    copy.tide_log = Some(Vec::new());
    copy.trace = None;
    let target = copy.time + secs;
    if forecast_capped(&copy, secs) {
        advance(&mut copy, target);
    } else {
        clock::advance_until(&mut copy, target, |s| {
            s.tide_log.as_deref().map_or(0, lost_in) >= cap
        });
    }
    let tide = copy.tide_log.take().unwrap_or_default();
    (lost_in(&tide) < cap).then_some(tide)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(seed: u64) -> GameState {
        let mut s = new_game(seed, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        choose_map(&mut s, 0).unwrap();
        s
    }

    /// 潮汐表接着算（`tide_on` 带上一次的副本）在局面走过整个预报跨度之后，还是等于重新预报的：
    /// 副本落在局面后头时不能接着往后补，补出来的是已经过去的来潮（每日整套随机走查，home_recruit
    /// 场景，预报跨度 240 秒、干等 4680 秒）。
    #[test]
    fn tide_goes_on_only_from_a_copy_not_behind_the_game() {
        let mut s = started(7);
        let h = s.cycle.pace().tide_horizon;
        let prev = tide_on(&s, None);
        let to = s.time + 3 * h + 60;
        advance(&mut s, to);
        let fresh = forecast(&s, h);
        // 跨度里要有来潮才看得出差别。
        assert!(!fresh.is_empty());
        let kept = tide_on(&s, Some(prev));
        let json = |t: &[TideEntry]| serde_json::to_string(t).unwrap();
        assert_eq!(json(&kept.entries), json(&fresh));
    }

    fn ring1_route(s: &GameState) -> Vec<Cell> {
        let hq = crate::data::board::hq();
        let n = crate::data::board::neighbors(hq)
            .find(|n| s.cycle.tile(*n).claimable_kind())
            .unwrap();
        vec![n]
    }

    #[test]
    fn customised_recruit_costs_district_residents() {
        let mut s = started(7);
        let city: Vec<Cell> = s
            .cycle
            .district_tiles(0)
            .filter(|t| s.cycle.tile(*t).terrain == Terrain::City)
            .collect();
        for t in &city {
            s.cycle.annex(*t);
            let tt = s.cycle.tile_mut(*t);
            tt.warden = 100;
            s.cycle.build(*t, crate::data::hooks::HOUSING);
        }
        s.cycle.build(city[0], "outpost");
        s.cycle.district_mut(0 as u16).population = 30;
        let lock = content().classes["vanguard"].trait_pool[0].clone();
        assert!(crate::mech::roster::customize(&mut s, 0, "militia", None, None, None).is_err());
        s.cycle.stats.contiguous_districts = 1;
        crate::mech::roster::customize(&mut s, 0, "militia", None, Some(&lock), Some(3)).unwrap();
        let cost = crate::mech::roster::customize_cost(false, true, Some(3));
        assert_eq!(s.cycle.district(0 as u16).population, 30 - cost);
        let cand = s.cycle.candidate_op(s.cycle.candidates.last().unwrap());
        assert_eq!(cand.class(), "vanguard");
        assert_eq!(cand.persona().rarity, 3);
        assert_eq!(cand.persona().traits[0], lock);
        // The mixed class needs engineers at work too; a big order needs enough residents.
        assert!(crate::mech::roster::customize(
            &mut s,
            0,
            "militia",
            Some("combat_sapper"),
            None,
            None
        )
        .is_err());
        s.cycle.district_mut(0 as u16).population = cost - 1;
        assert!(
            crate::mech::roster::customize(&mut s, 0, "militia", None, Some(&lock), Some(3))
                .is_err()
        );
    }

    #[test]
    fn housing_fills_by_growth_and_the_homeless_leave() {
        let mut s = started(9);
        let city: Vec<Cell> = s
            .cycle
            .district_tiles(0)
            .filter(|t| s.cycle.tile(*t).terrain == Terrain::City)
            .collect();
        for t in &city {
            s.cycle.annex(*t);
            let tt = s.cycle.tile_mut(*t);
            tt.warden = 100;
            s.cycle.build(*t, crate::data::hooks::HOUSING);
        }
        let homes = city.len() as i32 * balance().housing_capacity;
        s.cycle.district_mut(0 as u16).population = 1;
        for _ in 0..200 {
            economy::hourly(&mut s);
        }
        assert_eq!(s.cycle.district(0 as u16).population, homes);
        s.cycle.district_mut(0 as u16).population = homes + 20;
        economy::hourly(&mut s);
        assert!(s.cycle.district(0 as u16).population < homes + 20);
    }

    #[test]
    fn a_day_offline_is_deterministic() {
        let mut a = started(11);
        let mut b = started(11);
        let r = ring1_route(&a);
        let sq = a.cycle.squad_at(0).id;
        crate::mech::squads::sortie(&mut a, sq, &r, true).unwrap();
        crate::mech::squads::sortie(&mut b, sq, &r, true).unwrap();
        let t = a.time + 24 * 3600;
        advance(&mut a, t);
        // b gets there in small steps: online and offline must agree.
        let mut step = b.time;
        while step < t {
            step = (step + 997).min(t);
            advance(&mut b, step);
        }
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
    }

    #[test]
    fn routes_raise_wardenship_until_claimable() {
        let mut s = started(3);
        let r = ring1_route(&s);
        let sq = s.cycle.squad_at(0).id;
        crate::mech::squads::sortie(&mut s, sq, &r, true).unwrap();
        let t = s.time + 6 * 3600;
        advance(&mut s, t);
        let tile = s.cycle.tile(r[0]);
        assert!(tile.warden >= 100, "warden {}", tile.warden);
        assert!(crate::mech::world::claimable_tiles(&s).contains(&r[0]));
        crate::mech::territory::claim(&mut s, r[0]).unwrap();
        assert!(s.cycle.is_owned(r[0]));
    }

    #[test]
    fn offline_never_loses_tiles() {
        let mut s = started(5);
        let r = ring1_route(&s);
        let sq = s.cycle.squad_at(0).id;
        crate::mech::squads::sortie(&mut s, sq, &r, true).unwrap();
        {
            let t = s.time + 5 * 3600;
            advance(&mut s, t);
        }
        let claim: Vec<Cell> = crate::mech::world::claimable_tiles(&s);
        for t in claim {
            crate::mech::territory::claim(&mut s, t).unwrap();
        }
        let owned_before: Vec<usize> = (0..board::tiles())
            .filter(|i| s.cycle.is_owned((*i) as Cell))
            .collect();
        {
            let t = s.time + 3 * 24 * 3600;
            advance(&mut s, t);
        }
        let owned_after: Vec<usize> = (0..board::tiles())
            .filter(|i| s.cycle.is_owned((*i) as Cell))
            .collect();
        assert_eq!(
            owned_before, owned_after,
            "offline must not change the map's shape"
        );
    }

    #[test]
    fn forecast_matches_reality() {
        let mut s = started(8);
        let r = ring1_route(&s);
        let sq = s.cycle.squad_at(0).id;
        crate::mech::squads::sortie(&mut s, sq, &r, true).unwrap();
        let tide = forecast(&s, 12 * 3600);
        assert!(!tide.is_empty());
        let mut real = s.clone();
        real.tide_log = Some(vec![]);
        advance(&mut real, s.time + 12 * 3600);
        let got = real.tide_log.take().unwrap();
        assert_eq!(
            serde_json::to_string(&tide).unwrap(),
            serde_json::to_string(&got).unwrap()
        );
    }

    /// The forecast that gives up at so many lost surges: below the cap it is the forecast itself;
    /// at the cap it stops (and says so) instead of playing the rest.
    #[test]
    fn forecast_below_is_the_forecast_or_gives_up() {
        let mut s = started(8);
        let r = ring1_route(&s);
        let sq = s.cycle.squad_at(0).id;
        crate::mech::squads::sortie(&mut s, sq, &r, true).unwrap();
        let secs = 48 * 3600;
        let tide = forecast(&s, secs);
        let lost = lost_in(&tide);
        let full = forecast_below(&s, secs, lost + 1).unwrap();
        assert_eq!(
            serde_json::to_string(&tide).unwrap(),
            serde_json::to_string(&full).unwrap()
        );
        if lost > 0 {
            assert!(forecast_below(&s, secs, lost).is_none());
        }
    }

    #[test]
    fn collapse_keeps_org_and_resets_map() {
        let mut s = started(2);
        {
            let t = s.time + 3600 * 5;
            advance(&mut s, t);
        }
        collapse(&mut s).unwrap();
        assert_eq!(s.cycle.phase, Phase::ChoosingMap);
        assert_eq!(s.org.cycles, 1);
        assert_eq!(s.cycle.previews.len(), 3);
        choose_map(&mut s, 1).unwrap();
        assert_eq!(s.cycle.number, 2);
    }

    /// 带走: the marked operative starts the next cycle in the first squad with only the traits
    /// picked; with no new mark they are carried again as they came.
    #[test]
    fn the_carried_operative_starts_the_next_cycle_in_the_squad() {
        let mut s = started(2);
        let id = s.cycle.roster[0].0;
        {
            let p = s.op_mut(id).unwrap().persona_mut();
            p.traits = vec!["a".into(), "b".into()];
            p.exp_traits = vec!["c".into()];
            p.counters.insert("kills".into(), 7);
        }
        let cap = operative::carry_cap(s.op(id).unwrap().persona().rarity);
        let all: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        if cap < all.len() {
            assert!(crate::mech::roster::carry(&mut s, Some(id), &all).is_err());
        }
        assert!(crate::mech::roster::carry(&mut s, Some(id), &["x".to_string()]).is_err());
        let keep = vec!["a".to_string(), "c".to_string()];
        crate::mech::roster::carry(&mut s, Some(id), &keep).unwrap();
        let name = s.op(id).unwrap().persona().name.clone();
        collapse(&mut s).unwrap();
        assert!(s.org.carry.is_none());
        choose_map(&mut s, 0).unwrap();
        let p = s.op(id).expect("carried into the new cycle").persona();
        assert_eq!(p.name, name);
        assert_eq!(
            (p.traits.clone(), p.exp_traits.clone()),
            (vec!["a".to_string()], vec!["c".to_string()])
        );
        assert!(p.counters.is_empty());
        let squad = s.cycle.squads().next().unwrap().id;
        assert!(s.cycle.members(squad).any(|m| m == id));
        assert_eq!(s.cycle.members(squad).count(), 3);
        // No new mark: the same person, as they came.
        collapse(&mut s).unwrap();
        choose_map(&mut s, 0).unwrap();
        assert_eq!(s.op(id).unwrap().persona().traits, vec!["a".to_string()]);
        // Marked nobody and they left the roster: nobody is carried.
        crate::mech::roster::retire(&mut s, id).unwrap();
        collapse(&mut s).unwrap();
        assert!(s.org.carried.is_none());
    }

    /// 旧人重逢池: a collapse remembers the ordinary operatives not carried out (name, class,
    /// rarity, a grown trait before a rolled one), newest last and only the last few.
    #[test]
    fn a_collapse_remembers_who_was_left_behind() {
        let mut s = started(2);
        let ids: Vec<u32> = s.cycle.roster.iter().map(|e| e.0).collect();
        assert!(ids.len() >= 2);
        let (carried, grown) = (ids[0], ids[1]);
        let cycle_before = s.cycle.number;
        s.op_mut(grown).unwrap().persona_mut().exp_traits = vec!["g".into()];
        crate::mech::roster::carry(&mut s, Some(carried), &[]).unwrap();
        let want: Vec<OldFace> = ids[1..]
            .iter()
            .map(|id| OldFace::of(s.op(*id).unwrap(), cycle_before))
            .collect();
        collapse(&mut s).unwrap();
        assert_eq!(s.org.old_faces, want);
        let g = &s.org.old_faces[0];
        assert_eq!((g.mark.as_deref(), g.grown), (Some("g"), true));
        assert!(s.org.old_faces[1..].iter().all(|f| !f.grown));
        // The carried one is not on the list.
        assert!(s
            .org
            .old_faces
            .iter()
            .all(|f| Some(&f.name) != s.org.carried.as_ref().map(|c| &c.persona.name)));
        // Only the newest are kept.
        let cap = crate::data::balance().old_faces_kept;
        for _ in 0..cap {
            choose_map(&mut s, 0).unwrap();
            collapse(&mut s).unwrap();
        }
        assert_eq!(s.org.old_faces.len(), cap);
        assert!(!s.org.old_faces.contains(&want[0]));
    }

    /// 旧人重逢: someone remembered turns up as a city candidate now and then, with their name,
    /// class, rarity and mark, and is taken off the list; hiring stays the player's call.
    #[test]
    fn an_old_face_turns_up_among_the_candidates() {
        let mut s = started(3);
        let mark = content().classes["vanguard"].trait_pool[0].clone();
        let face = OldFace {
            name: crate::txt!("name.person", family = "x", given = "y"),
            def: "marksman".into(),
            rarity: 1,
            mark: Some(mark.clone()),
            grown: false,
            cycle: 0,
        };
        assert!(s.cycle.number > 0);
        s.org.old_faces = vec![face.clone()];
        let mut found = None;
        for _ in 0..2000 {
            crate::mech::economy::spawn_city_candidate(&mut s, 0, "militia", "vanguard");
            let c = s.cycle.candidates.last().unwrap();
            if c.familiar {
                found = Some(c.id);
                break;
            }
        }
        let cid = found.expect("an old face turns up");
        assert!(s.org.old_faces.is_empty());
        let c = s.cycle.candidate(cid).unwrap();
        assert_eq!(c.source, crate::txt!("origin.old_face"));
        let p = s.cycle.candidate_op(c).persona();
        assert_eq!(p.name, face.name);
        assert_eq!(s.cycle.candidate_op(c).class(), "marksman");
        assert_eq!(p.rarity, 1);
        assert!(p.traits.contains(&mark));
        assert!(p.traits.len() <= operative::trait_slots(1));
        // Nobody left to remember: no more familiar faces.
        let before = s.cycle.candidates.len();
        for _ in 0..50 {
            crate::mech::economy::spawn_city_candidate(&mut s, 0, "militia", "vanguard");
        }
        assert!(s.cycle.candidates[before..].iter().all(|c| !c.familiar));
        // A grown mark comes back as a grown trait.
        s.org.old_faces = vec![OldFace {
            grown: true,
            ..face.clone()
        }];
        while !s.org.old_faces.is_empty() {
            crate::mech::economy::spawn_city_candidate(&mut s, 0, "militia", "vanguard");
        }
        let c = s.cycle.candidates.last().unwrap();
        assert!(c.familiar);
        assert!(s.cycle.candidate_op(c).persona().exp_traits.contains(&mark));
    }

    /// 空队补人: a squad the org level adds starts with whoever is left on the bench (here a special
    /// kept from the last cycle), and a squad with nobody in it takes the next hire.
    #[test]
    fn an_empty_squad_takes_the_idle_and_the_next_hire() {
        let mut s = started(4);
        s.cycle.stats.surges_held = 10_000;
        s.cycle.stats.max_ring = 100;
        let f = s.frame();
        let now = s.time;
        (crate::mech::specials::ARRIVE.step)(&mut s, &f, now);
        let cid = s.cycle.candidates().next().unwrap().id;
        crate::mech::roster::hire(&mut s, cid).unwrap();
        collapse(&mut s).unwrap();
        s.org.exp = 1_000_000;
        choose_map(&mut s, 0).unwrap();
        let ids: Vec<u32> = s.cycle.squads().map(|q| q.id).collect();
        assert!(ids.len() >= 2);
        assert_eq!(
            s.cycle.squad_size(ids[1]),
            1,
            "the special fills the second squad"
        );
        crate::mech::squads::set_squad(&mut s, ids[1], &[]).unwrap();
        s.cycle.resources[crate::data::Res::with(crate::data::ResRole::Currency)] += 10_000;
        crate::mech::economy::spawn_city_candidate(&mut s, 0, "militia", "vanguard");
        let cid = s.cycle.candidates().last().unwrap().id;
        crate::mech::roster::hire(&mut s, cid).unwrap();
        assert_eq!(
            s.cycle.squad_size(ids[1]),
            1,
            "the hire joins the empty squad"
        );
    }

    /// A special kept from an earlier cycle comes back with its old number after the new crew, so
    /// the roster is not in number order; hiring keeps the candidate's entity number, dismissing
    /// drops the entity.
    #[test]
    fn specials_return_after_the_crew_with_their_number() {
        let mut s = started(4);
        s.cycle.stats.surges_held = 10_000;
        s.cycle.stats.max_ring = 100;
        let f = s.frame();
        let now = s.time;
        (crate::mech::specials::ARRIVE.step)(&mut s, &f, now);
        let (cid, eid) = {
            let c = s.cycle.candidates().next().unwrap();
            assert!(s.cycle.candidate_op(c).persona().special.is_some());
            (c.id, c.entity)
        };
        assert!(s.op(eid.0).is_none(), "a candidate is not on the roster");
        crate::mech::roster::hire(&mut s, cid).unwrap();
        assert_eq!(s.cycle.roster.last(), Some(&eid));
        assert_eq!(s.org.specials.len(), 1);
        let n = s.cycle.entities.len();
        let plain = s
            .cycle
            .candidate_ops()
            .find(|(_, o)| o.persona().special.is_none())
            .map(|(c, _)| c.id);
        if let Some(id) = plain {
            crate::mech::roster::dismiss(&mut s, id).unwrap();
            assert_eq!(s.cycle.entities.len(), n - 1);
        }
        collapse(&mut s).unwrap();
        choose_map(&mut s, 0).unwrap();
        let ids = s.cycle.roster_ids();
        assert_eq!(ids.len(), 4);
        assert_eq!(*ids.last().unwrap(), eid.0);
        assert!(ids[..3].iter().all(|i| *i > eid.0));
        let order: Vec<u32> = s.cycle.operatives().map(|o| o.id.0).collect();
        assert_eq!(order, ids);
    }
}
