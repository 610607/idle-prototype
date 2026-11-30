//! Time. Online and offline use the same discrete-event loop: jump to the next event (a trip
//! returning, a surge, the hourly settlement), process everything due at that instant in a fixed
//! order, then let the 规章 (automation rules) react. Forecasts run the same loop on a copy.

use crate::data::hooks;
use crate::data::maps::Pace;
use crate::data::{balance, content, OrgPerks};
use crate::kernel::clock::{self, Timeline};
use crate::kernel::geom::TILES;
use crate::kernel::rng::Rng;
use crate::mech::actions;
use crate::mech::battle::BattleReport;
use crate::mech::defense;
use crate::mech::economy;
use crate::mech::mapgen;
use crate::mech::operative::{self, Origin};
use crate::mech::routes;
use crate::mech::state::*;
use crate::mech::world;
use crate::{l10n, t, txt};
use std::collections::BTreeMap;

pub fn org_level(state: &GameState) -> u32 {
    balance()
        .org_levels
        .iter()
        .filter(|x| state.org.exp >= **x)
        .count() as u32
}

pub fn bump_counter(state: &mut GameState, op_id: u32, counter: &str, by: i32) {
    let forecasting = state.tide_log.is_some();
    let Some(op) = state.op_mut(op_id) else {
        return;
    };
    let grown = operative::bump(op, counter, by);
    let name = op.persona().name.clone();
    if forecasting {
        return;
    }
    for id in grown {
        state.event(
            EventKind::Trait,
            txt!(
                "event.trait_grown",
                op = name.clone(),
                name = l10n::name("trait", &id)
            ),
            None,
            Some(op_id),
            None,
        );
    }
}

pub fn apply_battle_counters(
    state: &mut GameState,
    op_id: u32,
    report: &BattleReport,
    won: bool,
    win_counter: &str,
) {
    let Some(u) = report
        .units
        .iter()
        .find(|u| u.entity == Some(crate::kernel::entity::EntityId(op_id)))
    else {
        return;
    };
    let (shock, erosion, consumed, low) = (
        u.tags_received[hooks::shock().idx()],
        u.tags_received[hooks::erosion().idx()],
        u.tags_consumed,
        u.alive && u.hp * 100 < u.max_hp * 30,
    );
    bump_counter(state, op_id, "shock_received", shock);
    bump_counter(state, op_id, "erosion_received", erosion);
    bump_counter(state, op_id, "tags_consumed", consumed);
    if low {
        bump_counter(state, op_id, "low_hp_survivals", 1);
    }
    if won {
        bump_counter(state, op_id, win_counter, 1);
    }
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
        started_at: 0,
        entities: crate::mech::query::fresh_store(),
        roster: vec![],
        squads: vec![],
        candidates: vec![],
        resources: Default::default(),
        carry: [0; economy::RES_N],
        stats: Default::default(),
        core_cut: 0,
        research_offers: vec![],
        research_count: 0,
        rerolls: 0,
        reactions: Default::default(),
        armory: Default::default(),
        med_short: false,
        unlocks: None,
        map: None,
        done: Default::default(),
        script: None,
        zoning: Default::default(),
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
            archive: vec![],
            known_doctrines: vec![],
            codex: Default::default(),
            tasks_done: vec![],
            med_line: Default::default(),
            departments: Default::default(),
            records: Default::default(),
        },
        cycle: empty_cycle(1, pv),
        events: vec![],
        reports: vec![],
        tide_log: None,
        trace: None,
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
    let level = org_level(state);
    let cy = &mut state.cycle;
    cy.phase = Phase::Active;
    cy.seed = p.seed;
    cy.modifier = p.modifier.clone();
    cy.started_at = state.time;
    cy.set_tiles(g.tiles, &g.owned);
    cy.set_districts(g.districts);
    cy.resources = b.start_resources.clone();
    let perks = &b.org_perks;
    if level >= perks.start_bonus {
        cy.resources.scrap += b.start_resources.scrap * perks.start_bonus_bp / 10_000;
        cy.resources.parts += b.start_resources.parts * perks.start_bonus_bp / 10_000;
    }
    // 快反规章: the first ring starts fully held.
    if level >= perks.rapid_response {
        for i in 0..TILES as u16 {
            if crate::mech::pressure::starts_held(cy, i) {
                cy.tile_mut(i).warden = b.warden_max;
            }
        }
    }
    world::reveal_frontier(cy);

    // Starting crew from HQ, plus every special operative kept from earlier cycles.
    let mut ops = Vec::new();
    for class in hooks::START_CREW {
        let id = state.next_id;
        state.next_id += 1;
        let origin = Origin {
            label: txt!("origin.hq"),
            district: None,
            profession: None,
            flavor_trait: None,
            policy_trait: None,
            rarity_bonus_bp: 0,
            min_rarity: 0,
            lock_trait: None,
        };
        let mut op = operative::generate(&mut state.rng, id, class, &origin);
        op.persona_mut().rarity = op.persona().rarity.min(1);
        ops.push(op);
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
    // Sealed equipment comes back out; filed doctrines start held.
    state.cycle.restock(&state.org.sealed, &state.org.archive);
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
    let g = mapgen::fixed(m);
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
    cy.set_districts(g.districts);
    cy.resources = m.resources.clone();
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
        let origin = Origin {
            label: txt!("origin.hq"),
            district: None,
            profession: None,
            flavor_trait: None,
            policy_trait: None,
            rarity_bonus_bp: 0,
            min_rarity: 0,
            lock_trait: None,
        };
        let mut op = operative::generate(&mut state.rng, id, class, &origin);
        op.persona_mut().rarity = op.persona().rarity.min(1);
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

/// Leave a fixed map whose ending was reached: the cycle ends (nothing to bank: the tutorial
/// scores nothing) and the next one starts at the map choice, random maps, everything open,
/// founded departments in place (`seat_departments` in `choose_map`). Kept specials stay kept.
pub fn leave_map(state: &mut GameState) -> Result<(), String> {
    if state.cycle.phase != Phase::Active {
        return Err(t!("err.cycle_not_started"));
    }
    if crate::mech::script::ended(state).is_none() {
        return Err(t!("err.map_not_done"));
    }
    let map = state.cycle.map.clone().unwrap_or_default();
    state.org.cycles += 1;
    let pv = previews(&mut state.rng);
    let next = state.cycle.number + 1;
    state.cycle = empty_cycle(next, pv);
    state.event(
        EventKind::Info,
        txt!("event.map_left", map = l10n::name("map", &map)),
        None,
        None,
        None,
    );
    Ok(())
}

/// 收束防线: bank this cycle's results and start choosing the next map.
pub fn collapse(state: &mut GameState) -> Result<(), String> {
    if state.cycle.phase != Phase::Active {
        return Err(t!("err.cycle_not_started"));
    }
    let r = cycle_results(state);
    state.org.exp += r.total;
    state.org.cycles += 1;
    state.org.history.push(CycleSummary {
        number: state.cycle.number,
        modifier: state.cycle.modifier.clone(),
        exp: r.total,
        management: r.management,
        defense: r.defense,
        exploration: r.exploration,
        ended_at: state.time,
    });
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
    state.cycle = empty_cycle(next, pv);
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

/// The operative carried out of the last cycle joins the roster and takes the last seat of the
/// first squad (the squad stays its size; whoever sat there waits at home).
fn join_carried(org: &crate::mech::state::Org, ops: &mut Vec<Operative>, first: &mut Vec<u32>) {
    let Some(c) = &org.carried else { return };
    ops.push(c.to_operative());
    if let Some(last) = first.last_mut() {
        *last = c.id.0;
    }
}

// ---------------------------------------------------------------------------
// The event loop
// ---------------------------------------------------------------------------

/// The clock's view of a game: what happens when, and in which order at one instant. The loop
/// itself is `kernel::clock`; a new periodic mechanic adds its next time to `next_event`, its
/// check to `due` and its step to `instant`.
impl Timeline for GameState {
    /// The border and the pace, fixed for one instant.
    type Frame = (Vec<u16>, Pace);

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
        // Squads that are idle but able start right away.
        let ids: Vec<u32> = self.cycle.squads().map(|s| s.id).collect();
        for id in &ids {
            let now = self.time;
            routes::try_start(self, *id, now);
        }
    }

    fn frame(&self) -> (Vec<u16>, Pace) {
        (
            world::border_tiles(&self.cycle),
            crate::mech::pace::of(&self.cycle),
        )
    }

    fn next_event(&self, (border, pace): &(Vec<u16>, Pace)) -> i64 {
        let t = self.time;
        let every = pace.econ_interval;
        let mut next = (t / every + 1) * every;
        for s in self.cycle.squads() {
            if let Some(trip) = &s.trip {
                next = next.min(trip.end.max(t + 1));
            }
        }
        if let Some(up) = crate::mech::medic::next_up(&self.cycle, t) {
            next = next.min(up);
        }
        for &i in border {
            next = next.min(defense::next_surge_after(pace, i, t));
        }
        if let Some(at) = crate::mech::timed::next_after(&self.cycle, t) {
            next = next.min(at);
        }
        next
    }

    fn due(&self, (border, pace): &(Vec<u16>, Pace), t: i64) -> bool {
        t % pace.econ_interval == 0
            || self
                .cycle
                .squads()
                .any(|s| s.trip.as_ref().is_some_and(|x| x.end == t))
            || crate::mech::medic::next_up(&self.cycle, t - 1) == Some(t)
            || border
                .iter()
                .any(|i| defense::next_surge_after(pace, *i, t - 1) == t)
            || crate::mech::timed::next_after(&self.cycle, t - 1) == Some(t)
    }

    fn instant(&mut self, (border, pace): &(Vec<u16>, Pace), t: i64) {
        process_instant(self, border, pace, t);
    }
}

/// Advance the simulation to `target` (the clock loop over this game's timeline). A fixed map
/// may bound how much absence one catch-up simulates (`MapDef::offline_cap_secs`): the first
/// `cap` seconds are played out in full, the rest is skipped as if the game had been paused
/// (every pending timer moves on by the skipped time), so nothing due is lost or doubled.
pub fn advance(state: &mut GameState, target: i64) {
    let cap = state
        .cycle
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .map_or(0, |m| m.offline_cap_secs);
    if cap > 0 && state.cycle.phase == Phase::Active && target - state.time > cap {
        let played = state.time + cap;
        clock::advance(state, played);
        skip(state, target - played);
    }
    clock::advance(state, target);
}

/// Move the clock on by `gap` seconds without playing them: trips under way and get-up timers
/// keep the time they had left, and the economy's settlement grid stays where it was.
fn skip(state: &mut GameState, gap: i64) {
    // Whole settlement intervals only, so the settlement times stay on their grid.
    let every = crate::mech::pace::of(&state.cycle).hour_secs();
    let gap = gap / every * every;
    if gap <= 0 {
        return;
    }
    state.time += gap;
    for s in state.cycle.squads_mut() {
        if let Some(t) = s.trip.as_mut() {
            t.start += gap;
            t.end += gap;
        }
    }
    for id in state.cycle.roster_ids() {
        if let Some(op) = state.op_mut(id) {
            let f = op.fighter_mut();
            if f.up_at > 0 {
                f.up_at += gap;
            }
        }
    }
}

fn process_instant(state: &mut GameState, border: &[u16], pace: &Pace, t: i64) {
    // 0. Downed operatives whose timer ran out stand up.
    crate::mech::medic::stand_up(state, t);
    // 1. Trips returning (in squad order), then start the next trip right away.
    let ids: Vec<u32> = state.cycle.squads().map(|s| s.id).collect();
    for id in &ids {
        let ends = state
            .cycle
            .squads()
            .find(|s| s.id == *id)
            .and_then(|s| s.trip.as_ref())
            .is_some_and(|x| x.end <= t);
        if ends {
            routes::commit_trip(state, *id);
        }
    }
    // 2. Surges due now (tile order). Border is fixed for this instant.
    let calc = economy::calc(state);
    for &i in border {
        if defense::next_surge_after(pace, i, t - 1) == t {
            defense::resolve_surge(state, &calc, i);
        }
    }
    // 3. Settlement: resources every interval, the rest once per hour of the pace.
    if t % pace.econ_interval == 0 {
        let hour = t % pace.hour_secs() == 0;
        economy::settle(state, hour);
        if hour {
            self_sufficiency_tick(state);
            crate::mech::medic::rest(state);
        }
    }
    // 4. Rules and special operatives react.
    run_rules(state);
    check_specials(state);
    for id in &ids {
        routes::try_start(state, *id, t);
    }
    // 5. Effects that happen every so often.
    crate::mech::timed::run(state, t);
    crate::mech::unlocks::refresh(state);
    crate::mech::script::refresh(state);
}

/// Patrol gain per surge interval on each owned border tile, from current routes.
pub fn patrol_rates(state: &GameState) -> BTreeMap<u16, i32> {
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

pub(crate) fn run_rules(state: &mut GameState) {
    let rules = state.org.rules.clone();
    if rules
        .get(hooks::RULE_AUTO_MEDICATE)
        .copied()
        .unwrap_or(false)
    {
        crate::mech::medic::med_line(state);
    }
    // 研究队列: the draw is paid as soon as it can be; the three wait for the player's pick.
    if rules
        .get(hooks::RULE_AUTO_RESEARCH)
        .copied()
        .unwrap_or(false)
        && crate::mech::unlocks::rule_open(state, hooks::RULE_AUTO_RESEARCH)
        && state.cycle.research_offers.is_empty()
    {
        let cost = crate::mech::doctrine::research_cost(state);
        if crate::mech::doctrine::research(state).is_ok() {
            state.event(
                EventKind::Rule,
                txt!(
                    "event.rule.researched",
                    rule = l10n::name("rule", hooks::RULE_AUTO_RESEARCH),
                    cost = cost
                ),
                None,
                None,
                None,
            );
        }
    }
    if rules.get(hooks::RULE_AUTO_CLAIM).copied().unwrap_or(false) {
        for tile in actions::claimable_tiles(state) {
            // Claims cost (`mech::cost`): nothing to weigh while the next one is unaffordable.
            if !state
                .cycle
                .resources
                .covers(&crate::mech::cost::claim_price(state))
            {
                break;
            }
            // A 飞地 (no ground of ours next to it) is the player's call, never the rule's.
            if crate::mech::cost::enclave_bp(&state.cycle, tile).is_some() {
                continue;
            }
            let t = state.cycle.tile(tile);
            if t.terrain != Terrain::City {
                continue;
            }
            let (before, after) = actions::border_after_claim(state, tile);
            if after <= before && actions::claim(state, tile).is_ok() {
                state.event(
                    EventKind::Rule,
                    txt!(
                        "event.rule.claimed",
                        rule = l10n::name("rule", hooks::RULE_AUTO_CLAIM),
                        tile = crate::kernel::geom::label(tile),
                        before = before,
                        after = after
                    ),
                    Some(tile),
                    None,
                    None,
                );
            }
        }
    }
    if rules
        .get(hooks::RULE_AUTO_RECRUIT)
        .copied()
        .unwrap_or(false)
    {
        let cap = actions::pool_cap(state);
        let picks: Vec<u32> = state
            .cycle
            .candidate_ops()
            .take(cap)
            .filter(|(_, o)| o.persona().rarity >= 1 || o.persona().special.is_some())
            .map(|(c, _)| c.id)
            .collect();
        for id in picks {
            let name = state
                .cycle
                .candidates
                .iter()
                .find(|c| c.id == id)
                .map(|c| state.cycle.candidate_op(c).persona().name.clone())
                .unwrap_or_default();
            if actions::hire(state, id).is_ok() {
                state.event(
                    EventKind::Rule,
                    txt!(
                        "event.rule.hired",
                        rule = l10n::name("rule", hooks::RULE_AUTO_RECRUIT),
                        name = name.clone()
                    ),
                    None,
                    None,
                    None,
                );
            }
        }
    }
    if rules
        .get(hooks::RULE_AUTO_COUNTER)
        .copied()
        .unwrap_or(false)
    {
        for tile in actions::alert_tiles(state) {
            if let Some((r, _)) = crate::mech::field::preview(
                state,
                crate::mech::field::Ask::Defence {
                    tile,
                    op: None,
                    record: false,
                },
            )
            .defence()
            {
                if r.won() && actions::counter(state, tile).is_ok() {
                    state.event(
                        EventKind::Rule,
                        txt!(
                            "event.rule.countered",
                            rule = l10n::name("rule", hooks::RULE_AUTO_COUNTER),
                            tile = crate::kernel::geom::label(tile)
                        ),
                        Some(tile),
                        None,
                        None,
                    );
                }
            }
        }
    }
}

pub fn special_progress(state: &GameState, id: &str) -> (i32, i32) {
    let c = content();
    let Some(s) = c.special(id) else {
        return (0, 0);
    };
    let cy = &state.cycle;
    let have = match s.condition.as_str() {
        "trust_full" => cy
            .districts()
            .filter(|d| world::district_owned(cy, d.id) > 0)
            .map(|d| d.trust)
            .max()
            .unwrap_or(0),
        "route_ring" => cy.stats.max_ring,
        "surges_held" => cy.stats.surges_held,
        _ => 0,
    };
    (have.min(s.need), s.need)
}

fn check_specials(state: &mut GameState) {
    if state.tide_log.is_some() {
        return;
    }
    let c = content();
    for s in &c.specials {
        let (have, need) = special_progress(state, &s.id);
        if have < need {
            continue;
        }
        let recruited = state
            .org
            .specials
            .iter()
            .any(|o| o.persona.special.as_deref() == Some(&s.id));
        let waiting = state
            .cycle
            .candidate_ops()
            .any(|(_, x)| x.persona().special.as_deref() == Some(&s.id));
        let present = state
            .cycle
            .operatives()
            .any(|o| o.persona().special.as_deref() == Some(&s.id));
        if recruited || waiting || present {
            continue;
        }
        if !state.org.met_specials.contains(&s.id) {
            state.org.met_specials.push(s.id.clone());
        }
        let id = state.alloc_id();
        let origin = Origin {
            label: txt!(
                "origin.special",
                side = l10n::Text::new(&format!("special.{}.side", s.id))
            ),
            district: None,
            profession: None,
            flavor_trait: None,
            policy_trait: None,
            rarity_bonus_bp: 0,
            min_rarity: 0,
            lock_trait: None,
        };
        let op = operative::generate(&mut state.rng, id, &s.class, &origin);
        let cid = state.alloc_id();
        let entity = op.id;
        state.cycle.admit(op);
        // Specials jump the queue.
        state.cycle.candidates.insert(
            0,
            Candidate {
                id: cid,
                entity,
                source: origin.label.clone(),
                arrived: state.time,
                free: false,
                joins: false,
                familiar: false,
            },
        );
        state.event(
            EventKind::Special,
            txt!(
                "event.special_arrived",
                name = l10n::name("special", &s.id),
                rule = l10n::Text::new(&format!("special.{}.rule", s.id))
            ),
            None,
            None,
            None,
        );
    }
}

// ---------------------------------------------------------------------------
// Forecast
// ---------------------------------------------------------------------------

/// Run a copy forward and collect every surge: the tide table.
pub fn forecast(state: &GameState, secs: i64) -> Vec<TideEntry> {
    let mut copy = state.clone();
    copy.reports.clear();
    copy.tide_log = Some(Vec::new());
    copy.trace = None;
    let target = copy.time + secs;
    advance(&mut copy, target);
    copy.tide_log.take().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(seed: u64) -> GameState {
        let mut s = new_game(seed, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        choose_map(&mut s, 0).unwrap();
        s
    }

    fn ring1_route(s: &GameState) -> Vec<u16> {
        let hq = crate::kernel::geom::HQ;
        let n = crate::kernel::geom::neighbors(hq)
            .find(|n| s.cycle.tile(*n).claimable_kind())
            .unwrap();
        vec![n]
    }

    #[test]
    fn customised_recruit_costs_district_residents() {
        let mut s = started(7);
        let city: Vec<u16> = s
            .cycle
            .district(0 as u16)
            .tiles
            .iter()
            .copied()
            .filter(|t| s.cycle.tile(*t).terrain == Terrain::City)
            .collect();
        for t in &city {
            s.cycle.annex(*t);
            let tt = s.cycle.tile_mut(*t);
            tt.warden = 100;
            s.cycle.build(*t, hooks::HOUSING);
        }
        s.cycle.build(city[0], "outpost");
        s.cycle.district_mut(0 as u16).population = 30;
        let lock = content().classes["vanguard"].trait_pool[0].clone();
        assert!(actions::customize(&mut s, 0, "militia", None, None, None).is_err());
        s.cycle.stats.contiguous_districts = 1;
        actions::customize(&mut s, 0, "militia", None, Some(&lock), Some(3)).unwrap();
        let cost = actions::customize_cost(false, true, Some(3));
        assert_eq!(s.cycle.district(0 as u16).population, 30 - cost);
        let cand = s.cycle.candidate_op(s.cycle.candidates.last().unwrap());
        assert_eq!(cand.class(), "vanguard");
        assert_eq!(cand.persona().rarity, 3);
        assert_eq!(cand.persona().traits[0], lock);
        // The mixed class needs engineers at work too; a big order needs enough residents.
        assert!(
            actions::customize(&mut s, 0, "militia", Some("combat_sapper"), None, None).is_err()
        );
        s.cycle.district_mut(0 as u16).population = cost - 1;
        assert!(actions::customize(&mut s, 0, "militia", None, Some(&lock), Some(3)).is_err());
    }

    #[test]
    fn housing_fills_by_growth_and_the_homeless_leave() {
        let mut s = started(9);
        let city: Vec<u16> = s
            .cycle
            .district(0 as u16)
            .tiles
            .iter()
            .copied()
            .filter(|t| s.cycle.tile(*t).terrain == Terrain::City)
            .collect();
        for t in &city {
            s.cycle.annex(*t);
            let tt = s.cycle.tile_mut(*t);
            tt.warden = 100;
            s.cycle.build(*t, hooks::HOUSING);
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
        actions::set_route(&mut a, sq, &r).unwrap();
        actions::set_route(&mut b, sq, &r).unwrap();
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
        actions::set_route(&mut s, sq, &r).unwrap();
        let t = s.time + 6 * 3600;
        advance(&mut s, t);
        let tile = s.cycle.tile(r[0]);
        assert!(tile.warden >= 100, "warden {}", tile.warden);
        assert!(actions::claimable_tiles(&s).contains(&r[0]));
        actions::claim(&mut s, r[0]).unwrap();
        assert!(s.cycle.is_owned(r[0]));
    }

    #[test]
    fn offline_never_loses_tiles() {
        let mut s = started(5);
        let r = ring1_route(&s);
        let sq = s.cycle.squad_at(0).id;
        actions::set_route(&mut s, sq, &r).unwrap();
        {
            let t = s.time + 5 * 3600;
            advance(&mut s, t);
        }
        let claim: Vec<u16> = actions::claimable_tiles(&s);
        for t in claim {
            actions::claim(&mut s, t).unwrap();
        }
        let owned_before: Vec<usize> = (0..TILES)
            .filter(|i| s.cycle.is_owned((*i) as u16))
            .collect();
        {
            let t = s.time + 3 * 24 * 3600;
            advance(&mut s, t);
        }
        let owned_after: Vec<usize> = (0..TILES)
            .filter(|i| s.cycle.is_owned((*i) as u16))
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
        actions::set_route(&mut s, sq, &r).unwrap();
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
            assert!(actions::carry(&mut s, Some(id), &all).is_err());
        }
        assert!(actions::carry(&mut s, Some(id), &["x".to_string()]).is_err());
        let keep = vec!["a".to_string(), "c".to_string()];
        actions::carry(&mut s, Some(id), &keep).unwrap();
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
        actions::retire(&mut s, id).unwrap();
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
        actions::carry(&mut s, Some(carried), &[]).unwrap();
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

    /// A dismissed ordinary candidate is remembered, but can only turn up in a later cycle.
    #[test]
    fn a_dismissed_candidate_comes_back_only_in_a_later_cycle() {
        let mut s = started(5);
        crate::mech::economy::spawn_city_candidate(&mut s, 0, "militia", "vanguard");
        let cid = s.cycle.candidates.last().unwrap().id;
        let name = s
            .cycle
            .candidate_op(s.cycle.candidate(cid).unwrap())
            .persona()
            .name
            .clone();
        actions::dismiss(&mut s, cid).unwrap();
        assert_eq!(s.org.old_faces.len(), 1);
        assert_eq!(s.org.old_faces[0].name, name);
        // Same cycle: never back.
        for _ in 0..300 {
            crate::mech::economy::spawn_city_candidate(&mut s, 0, "militia", "vanguard");
        }
        assert!(s.cycle.candidates.iter().all(|c| !c.familiar));
        assert_eq!(s.org.old_faces.len(), 1);
        // Next cycle: may be.
        collapse(&mut s).unwrap();
        choose_map(&mut s, 0).unwrap();
        let mut back = false;
        for _ in 0..2000 {
            crate::mech::economy::spawn_city_candidate(&mut s, 0, "militia", "vanguard");
            if s.cycle.candidates.last().unwrap().familiar {
                back = true;
                break;
            }
        }
        assert!(back);
    }

    /// A special kept from an earlier cycle comes back with its old number after the new crew, so
    /// the roster is not in number order; hiring keeps the candidate's entity number, dismissing
    /// drops the entity.
    #[test]
    fn specials_return_after_the_crew_with_their_number() {
        let mut s = started(4);
        s.cycle.stats.surges_held = 10_000;
        s.cycle.stats.max_ring = 100;
        check_specials(&mut s);
        let (cid, eid) = {
            let c = s.cycle.candidates().next().unwrap();
            assert!(s.cycle.candidate_op(c).persona().special.is_some());
            (c.id, c.entity)
        };
        assert!(s.op(eid.0).is_none(), "a candidate is not on the roster");
        actions::hire(&mut s, cid).unwrap();
        assert_eq!(s.cycle.roster.last(), Some(&eid));
        assert_eq!(s.org.specials.len(), 1);
        let n = s.cycle.entities.len();
        let plain = s
            .cycle
            .candidate_ops()
            .find(|(_, o)| o.persona().special.is_none())
            .map(|(c, _)| c.id);
        if let Some(id) = plain {
            actions::dismiss(&mut s, id).unwrap();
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
