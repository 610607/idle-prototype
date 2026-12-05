//! Squad care for the `tactician` persona. Previews decide the lineup, the items and the tactic
//! rules: each squad is tested on the tiles a route could fight on from the next ring outward, as
//! far as it takes to include a fight the squad loses (`trial_tiles`). A lineup or item change is
//! kept only when the preview strictly improves (more battles won, then more HP left); a tactic
//! edit only when it wins more, since tuning for HP on fights already won overfits to easy fights
//! (a first version did that and its fixed-ladder wins fell below `greedy`'s). The candidate
//! queue is kept moving and residents are trained to order. Everything is otherwise greedy play,
//! so the gap to `greedy` reads as what these systems are worth to a player who tends them.
use super::{Bot, HIRE_RESERVE};
use crate::game::{deepest_owned, fightable};
use crate::power;
use idle_engine::battle::report::UnitSpec;
use idle_engine::client::api::Engine;
use idle_engine::data::board::ring;
use idle_engine::data::defs::{cat, Gift, Toward};
use idle_engine::data::{balance, Cond, Gambit, Target};
use idle_engine::mech::attrs::Scene;
use idle_engine::mech::intent::Command;
use idle_engine::mech::operative;
use idle_engine::mech::query;
use idle_engine::mech::roster::pool_cap;
use idle_engine::mech::routes;
use idle_engine::mech::state::{GameState, Operative, Spot};
use idle_engine::mech::unit::{self, Stand};

/// Turns between lineup and item passes, and between tactic passes.
const LINEUP_EVERY: u32 = 6;
const TACTICS_EVERY: u32 = 24;
/// Stash items kept even when they help nobody now (the rest are taken apart for parts).
const KEEP_SPARE: usize = 3;
/// Turns between made-to-order recruits.
const CUSTOMIZE_EVERY: u32 = 24;
/// Rarity floor asked for a made-to-order recruit (R).
const CUSTOMIZE_RARITY: u8 = 1;
/// Rounds of tactic edits per member per pass (each keeps the best edit of the round).
const TACTIC_ROUNDS: usize = 3;
/// Tactic thresholds move in these steps and stay within these bounds.
const PCT_STEP: i32 = 20;
const PCT_RANGE: std::ops::RangeInclusive<i32> = 10..=90;
/// Targets a damage rule may switch between.
const ENEMY_TARGETS: [Target; 4] = [
    Target::Default,
    Target::FrontLowest,
    Target::BackFirst,
    Target::HighestAtk,
];

/// Preview result: battles won, then ally HP left (thousandths, summed over battles).
type Score = (usize, i64);

/// What `march_buildings` does: a building comes into a squad (given what lets it march first,
/// made first if need be), or one stands down.
enum March {
    In {
        squad: u32,
        building: u32,
        slot: u16,
        fit: Option<String>,
        craft: bool,
    },
    Out {
        squad: u32,
        members: Vec<u32>,
    },
}

/// The tiles a squad is tested on: those a route could fight on in the next two rings, then ring
/// by ring outward until the squad as it stands loses one of them (or the map ends).
fn trial_tiles(st: &GameState, ops: &[Operative]) -> Vec<u16> {
    let m = deepest_owned(st);
    let all: Vec<u16> = fightable(st).filter(|t| ring(*t) > m).collect();
    let last = all.iter().map(|t| ring(*t)).max().unwrap_or(m);
    let mut tiles = Vec::new();
    for r in m + 1..=last {
        tiles.extend(all.iter().filter(|t| ring(**t) == r));
        if r >= m + 2 && score(st, ops, &tiles).0 < tiles.len() {
            break;
        }
    }
    tiles
}

fn score(st: &GameState, ops: &[Operative], tiles: &[u16]) -> Score {
    score_fit(st, ops, tiles, None)
}

/// `score` with member `fit.0` carrying item `fit.1` instead of their own (a what-if: the item is
/// not an instance, so it cannot be put on a copy of the operative).
fn score_fit(
    st: &GameState,
    ops: &[Operative],
    tiles: &[u16],
    fit: Option<(usize, &str)>,
) -> Score {
    let members: Vec<UnitSpec> = ops
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let item = match fit {
                Some((k, item)) if k == i => Some(item),
                _ => st.cycle.equipment(o),
            };
            unit::person(o, item)
        })
        .collect();
    tiles.iter().fold((0, 0), |(w, l), t| {
        let s = power::sample(&routes::route_battle(st, &members, *t, false), ring(*t));
        (w + s.won as usize, l + (s.left * 1000.0).round() as i64)
    })
}

/// `score` of a squad standing as `spots` say (each member's row and column from its place, not
/// its class).
fn score_at(st: &GameState, spots: &[Spot], tiles: &[u16]) -> Score {
    let members: Vec<UnitSpec> = spots
        .iter()
        .filter_map(|s| {
            let o = st.cycle.operative(s.op)?;
            let mut u = unit::spec(&st.cycle, o);
            let (row, column) = query::row_column(s.slot);
            u.row = row;
            u.column = Some(column);
            Some(u)
        })
        .collect();
    tiles.iter().fold((0, 0), |(w, l), t| {
        let s = power::sample(&routes::route_battle(st, &members, *t, false), ring(*t));
        (w + s.won as usize, l + (s.left * 1000.0).round() as i64)
    })
}

/// Non-empty squads with their members and trial tiles (squads with nothing to fight left out).
fn squads(st: &GameState) -> Vec<(u32, Vec<Operative>, Vec<u16>)> {
    st.cycle
        .manned_squads()
        .map(|s| {
            let ops: Vec<Operative> = st.cycle.member_ops(s.id).cloned().collect();
            let tiles = trial_tiles(st, &ops);
            (s.id, ops, tiles)
        })
        .filter(|(_, _, tiles)| !tiles.is_empty())
        .collect()
}

impl Bot {
    /// Lineup and items every few turns, tactic rules once a day.
    pub(super) fn squad_care(&mut self, e: &mut Engine) {
        if self.every(LINEUP_EVERY) {
            self.lineup(e);
            self.arrange(e);
            self.order_rider(e);
            self.march_buildings(e);
            self.equip(e);
        }
        if self.every(TACTICS_EVERY) {
            self.tune(e);
        }
    }

    /// Swaps one rested idle operative into each squad when the preview improves. A changed squad
    /// restarts its trip, so a squad on the way swaps only for an extra win.
    fn lineup(&mut self, e: &mut Engine) {
        for (squad, members, tiles) in squads(&e.state) {
            let tiles = &tiles[..];
            let pick = {
                let st = &e.state;
                let bench: Vec<&Operative> = st
                    .cycle
                    .idle_operatives()
                    .filter(|o| !o.fighter().down)
                    .collect();
                let base = score(st, &members, tiles);
                let mut best: Option<(Score, Vec<u32>)> = None;
                for k in 0..members.len() {
                    for b in &bench {
                        let mut trial = members.clone();
                        trial[k] = (*b).clone();
                        let s = score(st, &trial, tiles);
                        if s > best.as_ref().map_or(base, |x| x.0) {
                            best = Some((s, trial.iter().map(|o| o.id.0).collect()));
                        }
                    }
                }
                let travelling = st.cycle.squad(squad).is_some_and(|s| s.trip.is_some());
                best.filter(|(s, _)| !travelling || s.0 > base.0)
            };
            if let Some((_, mut ids)) = pick {
                // Whoever in the lineup is not a person (a building marching with it) stays.
                let st = &e.state;
                ids.extend(
                    st.cycle
                        .members(squad)
                        .filter(|m| st.cycle.operative(*m).is_none()),
                );
                let _ = self.act(
                    e,
                    &Command::SetSquad {
                        squad,
                        members: ids,
                    },
                );
            }
        }
    }

    /// 摆位置: in each squad, tries each member of the lineup that leaves next in the other row of
    /// its column (changing places with whoever stands there) and makes the one move that
    /// improves the preview most, if any does. A squad on the way (the move waits for it to be
    /// back) moves only for an extra win, like `lineup`.
    fn arrange(&mut self, e: &mut Engine) {
        for (squad, _, tiles) in squads(&e.state) {
            let pick = {
                let st = &e.state;
                let travelling = st.cycle.squad(squad).is_some_and(|s| s.trip.is_some());
                let now = routes::next_spots(st, squad);
                let base = score_at(st, &now, &tiles);
                let mut best: Option<(Score, u32, u16)> = None;
                for s in &now {
                    let to = s.slot ^ 1;
                    let Some(trial) = query::moved(&now, s.op, to) else {
                        continue;
                    };
                    let sc = score_at(st, &trial, &tiles);
                    if sc > best.map_or(base, |x| x.0) {
                        best = Some((sc, s.op, to));
                    }
                }
                best.filter(|(s, _, _)| !travelling || s.0 > base.0)
            };
            if let Some((_, op, slot)) = pick {
                let _ = self.act(e, &Command::Arrange { squad, op, slot });
            }
        }
    }

    /// 装到别人身上 (every turn, before squads are sent out): someone idle who can both fight and
    /// be fitted (by interface) goes into the empty gear slot of the squad member where the
    /// preview improves most, if it does anywhere. Nobody out on a trip can be fitted, and a squad
    /// on a standing route is out whenever the bot looks, so for a squad on the way that would win
    /// more fights with it the bot calls it back (`recall`) and leaves it without a route until it
    /// is home (`Bot::fitting`); the fit is made then, and the squad is routed again as usual.
    /// (Standing in the lineup by itself is `lineup`'s swap, like anyone.)
    pub(super) fn fit_riders(&mut self, e: &mut Engine) {
        let pick = {
            let st = &e.state;
            let c = idle_engine::data::content();
            let riders: Vec<&Operative> = st
                .cycle
                .idle_operatives()
                .filter(|o| !o.fighter().down)
                .filter(|o| {
                    c.def(o.class())
                        .is_some_and(|d| d.fighter.is_some() && d.fitting.is_some())
                })
                .collect();
            let mut best: Option<(Score, u32, u32, u32, bool)> = None;
            for (squad, members, tiles) in squads(st) {
                if riders.is_empty() {
                    break;
                }
                let travelling = st.cycle.squad(squad).is_some_and(|s| s.trip.is_some());
                let specs = |with: Option<(usize, &Operative)>| -> Vec<UnitSpec> {
                    members
                        .iter()
                        .enumerate()
                        .map(|(k, o)| {
                            let mut u = unit::fielded(&st.cycle, o);
                            if let Some((_, r)) = with.filter(|(h, _)| *h == k) {
                                u.fitted = vec![unit::person(r, None)];
                            }
                            u
                        })
                        .collect()
                };
                let run = |members: &[UnitSpec]| -> Score {
                    tiles.iter().fold((0, 0), |(w, l), t| {
                        let s =
                            power::sample(&routes::route_battle(st, members, *t, false), ring(*t));
                        (w + s.won as usize, l + (s.left * 1000.0).round() as i64)
                    })
                };
                let base = run(&specs(None));
                for (k, host) in members.iter().enumerate() {
                    // Only an empty slot: nothing worn is taken off for it.
                    if st.cycle.worn(host).is_some() {
                        continue;
                    }
                    let host_def = c.def(host.class());
                    for r in &riders {
                        let takes = host_def
                            .zip(c.def(r.class()))
                            .is_some_and(|(h, x)| h.takes_gear(x));
                        if !takes {
                            continue;
                        }
                        let sc = run(&specs(Some((k, r))));
                        let gain = sc > base && (!travelling || sc.0 > base.0);
                        if gain && best.as_ref().is_none_or(|b| sc > b.0) {
                            best = Some((sc, squad, host.id.0, r.id.0, travelling));
                        }
                    }
                }
            }
            best
        };
        // A squad called back for a fit that is home now: route it again whatever happens.
        if let Some(sq) = self.fitting {
            if e.state.cycle.squad(sq).is_none_or(|s| s.trip.is_none()) {
                self.fitting = None;
            }
        }
        match pick {
            Some((_, squad, _, _, true)) => {
                if self.fitting.is_none() && self.act(e, &Command::Recall { squad }).is_ok() {
                    self.fitting = Some(squad);
                }
            }
            Some((_, _, host, op, false)) => {
                let _ = self.act(e, &Command::Fit { host, op });
            }
            None => {}
        }
    }

    /// 建筑随队: a building of ours that can fight and has a gear slot (by interface) takes the
    /// place of the member of a squad where the preview improves most, if it does anywhere, once
    /// it carries something that lets it march (an item in the stash, or one a workshop of ours
    /// can make now, that gives `cat::MOBILE` one level up; tried carrying it). A building already
    /// in a squad stands down when the preview is better without it. A squad on the way changes
    /// only for an extra win, when it is back.
    fn march_buildings(&mut self, e: &mut Engine) {
        let pick = {
            let st = &e.state;
            let cy = &st.cycle;
            let c = idle_engine::data::content();
            let lets_march = |item: &str| {
                c.def(item).is_some_and(|d| {
                    d.gives.iter().any(|g| {
                        matches!(&g.give, Gift::Cat(t) if t == cat::MOBILE)
                            && matches!(g.to, Toward::Up(r) if r.covers(1))
                    })
                })
            };
            let stashed = cy.inventory().find(|x| lets_march(x)).map(String::from);
            let made = idle_engine::mech::stash::crafters(st)
                .flat_map(|f| f.crafts.iter())
                .find(|x| lets_march(&x.item) && cy.resources.covers(&x.cost))
                .map(|x| x.item.clone());
            let towers: Vec<&Operative> = cy
                .owned_tiles()
                .filter_map(|t| cy.building_entity(t))
                .filter(|b| {
                    c.def(&b.def)
                        .is_some_and(|d| d.fighter.is_some() && d.gear_slots() > 0)
                        && b.state.fighter.as_ref().is_some_and(|f| !f.down)
                })
                .collect();
            let run = |members: &[UnitSpec], tiles: &[u16]| -> Score {
                tiles.iter().fold((0, 0), |(w, l), t| {
                    let s = power::sample(&routes::route_battle(st, members, *t, false), ring(*t));
                    (w + s.won as usize, l + (s.left * 1000.0).round() as i64)
                })
            };
            let mut best: Option<(Score, March)> = None;
            for (squad, _, tiles) in squads(st) {
                let Some(sq) = cy.squad(squad) else {
                    continue;
                };
                // A squad on the way takes the change when it is back (held, like `lineup`'s
                // swaps), so only for an extra win. (A first version left squads on the way
                // alone; a squad on a standing route is often on the way when the bot looks.)
                let travelling = sq.trip.is_some();
                let lineup: Vec<&Operative> = cy.squad_fighters(squad).collect();
                let specs: Vec<UnitSpec> = lineup.iter().map(|o| unit::fielded(cy, o)).collect();
                let base = run(&specs, &tiles);
                let gain = |sc: Score| sc > base && (!travelling || sc.0 > base.0);
                // One marching already: better without it?
                for (k, o) in lineup.iter().enumerate() {
                    if o.state.persona.is_some() {
                        continue;
                    }
                    let mut without = specs.clone();
                    without.remove(k);
                    let sc = run(&without, &tiles);
                    if gain(sc) && best.as_ref().is_none_or(|b| sc > b.0) {
                        let members = lineup
                            .iter()
                            .filter(|x| x.id != o.id)
                            .map(|x| x.id.0)
                            .collect();
                        best = Some((sc, March::Out { squad, members }));
                    }
                }
                for b in &towers {
                    let carries = cy.worn(b).map(|w| cy.def_of(w));
                    let ready = carries.is_some_and(|x| lets_march(x));
                    // Not carrying one yet: the one from the stash, or one to make. (A first
                    // version also wanted one in hand for a tower already carrying one.)
                    let item = if ready {
                        None
                    } else {
                        match stashed.clone().or_else(|| made.clone()) {
                            Some(x) => Some(x),
                            None => continue,
                        }
                    };
                    // The tower as it would march: carrying that item in its slot (a first
                    // version tried it as it stands, without what the item gives it).
                    let marching = || match &item {
                        None => unit::spec(cy, b),
                        Some(x) => unit::of_def(
                            &b.def,
                            Stand {
                                key: format!("ent:{}", b.id.0),
                                name: unit::def_name(&b.def),
                                scene: Scene::bare(),
                                entity: Some(b.id),
                                below: idle_engine::mech::carry::Rig::items([x.as_str()]),
                            },
                        ),
                    };
                    for (k, o) in lineup.iter().enumerate() {
                        let Some(slot) = cy.cell(o) else {
                            continue;
                        };
                        let mut trial = specs.clone();
                        let mut u = marching();
                        let (row, column) = query::row_column(slot);
                        u.row = row;
                        u.column = Some(column);
                        trial[k] = u;
                        let sc = run(&trial, &tiles);
                        if gain(sc) && best.as_ref().is_none_or(|x| sc > x.0) {
                            let fit = item.clone();
                            let craft = fit.is_some() && stashed.is_none();
                            best = Some((
                                sc,
                                March::In {
                                    squad,
                                    building: b.id.0,
                                    slot,
                                    fit,
                                    craft,
                                },
                            ));
                        }
                    }
                }
            }
            best.map(|b| b.1)
        };
        match pick {
            Some(March::Out { squad, members }) => {
                let _ = self.act(e, &Command::SetSquad { squad, members });
            }
            Some(March::In {
                squad,
                building,
                slot,
                fit,
                craft,
            }) => {
                if let Some(item) = fit {
                    if craft && self.act(e, &Command::Craft { item: item.clone() }).is_err() {
                        return;
                    }
                    let equip = Command::Equip {
                        op: building,
                        item: Some(item),
                    };
                    if self.act(e, &equip).is_err() {
                        return;
                    }
                }
                let _ = self.act(
                    e,
                    &Command::Arrange {
                        squad,
                        op: building,
                        slot,
                    },
                );
            }
            None => {}
        }
    }

    /// Equips the one item that improves a squad's preview the most: one in the stash, or one a
    /// workshop of ours can make now (made first, then put on: the 战报诊断 "a shield nobody
    /// answers" is what makes the shield breaker worth it). Stash items that help no member of any
    /// squad are taken apart for parts while there are more than `KEEP_SPARE`.
    fn equip(&mut self, e: &mut Engine) {
        let (pick, useless) = {
            let st = &e.state;
            let mut items: Vec<String> = st.cycle.inventory().map(String::from).collect();
            items.sort();
            items.dedup();
            let made: Vec<String> = idle_engine::mech::stash::crafters(st)
                .flat_map(|f| f.crafts.iter())
                .filter(|x| st.cycle.resources.covers(&x.cost) && !items.contains(&x.item))
                .map(|x| x.item.clone())
                .collect();
            let mut helps: Vec<String> = Vec::new();
            let mut best: Option<((i64, i64), u32, String, bool)> = None;
            let all = squads(st);
            for (_, members, tiles) in &all {
                let tiles = &tiles[..];
                let base = score(st, members, tiles);
                for (item, craft) in items
                    .iter()
                    .map(|x| (x, false))
                    .chain(made.iter().map(|x| (x, true)))
                {
                    for k in 0..members.len() {
                        let s = score_fit(st, members, tiles, Some((k, item)));
                        let gain = (s.0 as i64 - base.0 as i64, s.1 - base.1);
                        if s > base {
                            helps.push(item.clone());
                            if best.as_ref().is_none_or(|b| gain > b.0) {
                                best = Some((gain, members[k].id.0, item.clone(), craft));
                            }
                        }
                    }
                }
            }
            let mut useless: Vec<String> = Vec::new();
            if !all.is_empty() && idle_engine::mech::stash::crafters(st).next().is_some() {
                let stash: Vec<String> = st.cycle.inventory().map(String::from).collect();
                let extra = stash.len().saturating_sub(KEEP_SPARE);
                useless = stash
                    .into_iter()
                    .filter(|x| !helps.contains(x))
                    .take(extra)
                    .collect();
            }
            (best, useless)
        };
        if let Some((_, op, item, craft)) = pick {
            if !craft || self.act(e, &Command::Craft { item: item.clone() }).is_ok() {
                let _ = self.act(
                    e,
                    &Command::Equip {
                        op,
                        item: Some(item),
                    },
                );
            }
        }
        for item in useless {
            let _ = self.act(e, &Command::Dismantle { item });
        }
    }

    /// Hill-climbs each squad member's tactic rules (as many as the member can use) on the
    /// preview, keeping an edit only when it wins more battles.
    fn tune(&mut self, e: &mut Engine) {
        for (_, mut members, tiles) in squads(&e.state) {
            let tiles = &tiles[..];
            for k in 0..members.len() {
                let found = {
                    let st = &e.state;
                    let slots = operative::tactic_slots(&members[k]);
                    let start: Vec<Gambit> =
                        idle_engine::data::sentence::rules(&members[k].persona().orders)
                            .into_iter()
                            .take(slots)
                            .collect();
                    let mut cur = start.clone();
                    let mut trial = members.clone();
                    let mut best = score(st, &members, tiles).0;
                    for _ in 0..TACTIC_ROUNDS {
                        let mut improved = None;
                        for cand in edits(&cur) {
                            trial[k].persona_mut().orders =
                                idle_engine::data::sentence::orders_of(&cand);
                            let s = score(st, &trial, tiles).0;
                            if s > best {
                                best = s;
                                improved = Some(cand);
                            }
                        }
                        match improved {
                            Some(c) => cur = c,
                            None => break,
                        }
                    }
                    (cur != start).then_some(cur)
                };
                if let Some(gambits) = found {
                    let cmd = Command::SetGambits {
                        op: members[k].id.0,
                        gambits: gambits.clone(),
                    };
                    if self.act(e, &cmd).is_ok() {
                        members[k].persona_mut().orders =
                            idle_engine::data::sentence::orders_of(&gambits);
                    }
                }
            }
        }
    }

    /// The candidate queue. At the roster cap: plain (N) recruits in the window are let go while
    /// others wait behind them; and every few turns, a waiting candidate who would win more
    /// preview fights in a squad member's place takes it, the member retiring (an instructor at
    /// home). The preview is a battle simulation, skills included: a first version compared the
    /// strength index (no skills), traded a squad's support member for raw stats and cost the
    /// squad a third of its ladder wins. Below the cap with nobody waiting: once a day, residents
    /// train to order where the most work.
    pub(super) fn queue(&mut self, e: &mut Engine) {
        let b = balance();
        let window = pool_cap(&e.state);
        if e.state.cycle.roster_size() < b.roster_cap {
            if self.every(CUSTOMIZE_EVERY) && e.state.cycle.candidate_count() == 0 {
                self.order(e);
            }
            return;
        }
        if e.state.cycle.candidate_count() > window {
            let plain: Vec<u32> = e
                .state
                .cycle
                .candidate_ops()
                .take(window)
                .filter(|(_, o)| o.persona().rarity == 0 && o.persona().special.is_none())
                .map(|(c, _)| c.id)
                .collect();
            for candidate in plain {
                let _ = self.act(e, &Command::Dismiss { candidate });
            }
        }
        if !self.every(LINEUP_EVERY) {
            return;
        }
        // A waiting candidate who, put in a squad member's place, wins more preview fights takes
        // that place; the member retires.
        let swap = {
            let st = &e.state;
            let mut best: Option<(Score, u32, u32, u32, Vec<u32>)> = None;
            let squads = squads(st);
            for (c, op) in st.cycle.candidate_ops().take(window) {
                let cost = if op.persona().special.is_some() {
                    0
                } else {
                    b.hire_cost
                };
                if st.cycle.resources
                    [idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                    < cost + HIRE_RESERVE
                {
                    continue;
                }
                for (squad, members, tiles) in &squads {
                    let base = score(st, members, tiles);
                    for k in 0..members.len() {
                        if members[k].persona().special.is_some() || members[k].persona().locked {
                            continue;
                        }
                        let mut trial = members.clone();
                        trial[k] = op.clone();
                        let s = score(st, &trial, tiles);
                        let gain = (s.0.saturating_sub(base.0), s.1 - base.1);
                        if s.0 > base.0 && best.as_ref().is_none_or(|x| gain > x.0) {
                            let ids = trial.iter().map(|o| o.id.0).collect();
                            best = Some((gain, members[k].id.0, c.id, *squad, ids));
                        }
                    }
                }
            }
            best
        };
        if let Some((_, op, candidate, squad, members)) = swap {
            if self.act(e, &Command::Retire { op }).is_ok()
                && self.act(e, &Command::Hire { candidate }).is_ok()
            {
                let _ = self.act(e, &Command::SetSquad { squad, members });
            }
        }
    }

    /// Trains residents into a recruit (base class, rarity floor R) in the district whose
    /// profession has the most workers, paid from residents without a job.
    fn order(&mut self, e: &mut Engine) {
        let v = e.view();
        let pick = v
            .districts
            .iter()
            .filter(|d| d.customize.unlocked)
            .filter(|d| {
                let cost = d.customize.base + d.customize.rarity_cost[CUSTOMIZE_RARITY as usize];
                d.population - d.employed >= cost
            })
            .flat_map(|d| {
                d.customize
                    .options
                    .iter()
                    .filter(|o| o.ok)
                    .map(move |o| (d, o))
            })
            .max_by_key(|(d, o)| (o.workers, std::cmp::Reverse(d.id)));
        if let Some((d, o)) = pick {
            let _ = self.act(
                e,
                &Command::Customize {
                    district: d.id,
                    profession: o.prof.clone(),
                    class: None,
                    lock: None,
                    rarity: Some(CUSTOMIZE_RARITY),
                },
            );
        }
    }
}

impl Bot {
    /// 凑骑手 (an idle rider for `fit_riders`), every few turns: with nobody on the roster or in the
    /// candidate queue who can both fight and be fitted (by interface), and the preview saying a
    /// fresh one riding in the empty gear slot of some squad member wins more fights or brings
    /// more HP back, it works towards one through the mixed class whose definition has both blocks
    /// (`professions.json` `mixed`):
    /// 1. a district with the workers of both professions and the residents for it, and room on
    ///    the roster: residents are trained into it (`customize` with that class);
    /// 2. else a district with the workers of one of the two and not the other: one building that
    ///    employs the other is put up there (`build`, staffed like the bot's other builds), so the
    ///    pair comes together.
    fn order_rider(&mut self, e: &mut Engine) {
        let v = e.view();
        let c = idle_engine::data::content();
        let b = balance();
        let rides = |id: &str| {
            c.def(id)
                .is_some_and(|d| d.fighter.is_some() && d.fitting.is_some())
        };
        let st = &e.state;
        if st.cycle.operatives().any(|o| rides(o.class()))
            || st.cycle.candidate_ops().any(|(_, o)| rides(o.class()))
        {
            return;
        }
        // The mixed classes that ride, with the preview's gain from a fresh one.
        let run = |members: &[UnitSpec], tiles: &[u16]| -> Score {
            tiles.iter().fold((0, 0), |(w, l), t| {
                let s = power::sample(&routes::route_battle(st, members, *t, false), ring(*t));
                (w + s.won as usize, l + (s.left * 1000.0).round() as i64)
            })
        };
        let all = squads(st);
        let helps = |class: &str| {
            let rider_def = c.def(class).unwrap();
            let rider = unit::of_def(class, Stand::new("rider", class, Scene::bare()));
            all.iter().any(|(_, members, tiles)| {
                let specs: Vec<UnitSpec> = members
                    .iter()
                    .map(|o| unit::fielded(&st.cycle, o))
                    .collect();
                let base = run(&specs, tiles);
                members.iter().enumerate().any(|(k, host)| {
                    if st.cycle.worn(host).is_some()
                        || !c.def(host.class()).is_some_and(|h| h.takes_gear(rider_def))
                    {
                        return false;
                    }
                    let mut trial = specs.clone();
                    trial[k].fitted = vec![rider.clone()];
                    run(&trial, tiles) > base
                })
            })
        };
        let pairs: Vec<&idle_engine::data::MixedDef> = c
            .mixed
            .iter()
            .filter(|m| rides(&m.class) && helps(&m.class))
            .collect();
        if pairs.is_empty() {
            return;
        }
        let workers = |d: &idle_engine::client::view::DistrictView, p: &str| {
            d.customize
                .options
                .iter()
                .find(|o| o.prof == p)
                .map_or(0, |o| o.workers)
        };
        let room = st.cycle.roster_size() < b.roster_cap;
        // 1. Train one where both professions are at work.
        if room {
            let cost = b.customize_base + b.customize_class;
            for d in v
                .districts
                .iter()
                .filter(|d| d.owned > 0 && d.customize.unlocked && d.population >= cost)
            {
                for m in &pairs {
                    let ok = d.customize.options.iter().any(|o| {
                        o.ok && (o.prof == m.a || o.prof == m.b)
                            && o.classes.iter().any(|k| k.id == m.class && k.ok)
                    });
                    if !ok {
                        continue;
                    }
                    let cmd = Command::Customize {
                        district: d.id,
                        profession: m.a.clone(),
                        class: Some(m.class.clone()),
                        lock: None,
                        rarity: None,
                    };
                    if self.act(e, &cmd).is_ok() {
                        return;
                    }
                }
            }
        }
        // 2. Bring the missing profession to a district that has the other: one building that
        // employs it, on a housing plot there, where idle residents can staff half of it.
        let cap = b.housing_capacity;
        for m in &pairs {
            for d in v.districts.iter().filter(|d| d.owned > 0) {
                let (has, lacks) = if workers(d, &m.a) >= b.customize_base {
                    (&m.a, &m.b)
                } else if workers(d, &m.b) >= b.customize_base {
                    (&m.b, &m.a)
                } else {
                    continue;
                };
                if workers(d, lacks) >= b.customize_base || workers(d, has) < b.customize_base {
                    continue;
                }
                for opt in v.facilities.iter().filter(|f| f.affordable) {
                    let employs = c
                        .facility(&opt.id)
                        .is_some_and(|f| f.profession.as_deref() == Some(lacks.as_str()));
                    let staffed = d.population - d.employed >= (opt.jobs + 1) / 2
                        && d.population - (d.housing - cap) <= cap;
                    if !employs || !staffed {
                        continue;
                    }
                    let plot = v.tiles.iter().find(|t| {
                        t.owned
                            && t.district == Some(d.id)
                            && t.usage_id() == idle_engine::data::hooks::HOUSING
                            && e.accepts(&Command::Build {
                                tile: t.i,
                                facility: Some(opt.id.clone()),
                            })
                    });
                    if let Some(t) = plot {
                        let cmd = Command::Build {
                            tile: t.i,
                            facility: Some(opt.id.clone()),
                        };
                        if self.act(e, &cmd).is_ok() {
                            return;
                        }
                    }
                }
            }
        }
    }
}

/// One-step edits of a tactic list: neighbours swapped, a threshold nudged, a damage rule's target
/// switched, a rule turned off or on.
fn edits(g: &[Gambit]) -> Vec<Vec<Gambit>> {
    let mut out = Vec::new();
    for i in 1..g.len() {
        let mut v = g.to_vec();
        v.swap(i - 1, i);
        out.push(v);
    }
    for i in 0..g.len() {
        for c in nudges(&g[i].cond) {
            let mut v = g.to_vec();
            v[i].cond = c;
            out.push(v);
        }
        if ENEMY_TARGETS.contains(&g[i].target) {
            for t in ENEMY_TARGETS.into_iter().filter(|t| *t != g[i].target) {
                let mut v = g.to_vec();
                v[i].target = t;
                out.push(v);
            }
        }
        let mut v = g.to_vec();
        v[i].on = !v[i].on;
        out.push(v);
    }
    out
}

fn nudges(c: &Cond) -> Vec<Cond> {
    let pcts = |p: i32| {
        [p - PCT_STEP, p + PCT_STEP]
            .into_iter()
            .filter(|x| PCT_RANGE.contains(x))
    };
    let ns = |n: i32| [n - 1, n + 1].into_iter().filter(|x| *x >= 1);
    match *c {
        Cond::SelfHpBelow { pct } => pcts(pct).map(|pct| Cond::SelfHpBelow { pct }).collect(),
        Cond::SelfHpAbove { pct } => pcts(pct).map(|pct| Cond::SelfHpAbove { pct }).collect(),
        Cond::AllyHpBelow { pct } => pcts(pct).map(|pct| Cond::AllyHpBelow { pct }).collect(),
        Cond::EnemyTagAtLeast { tag, n } => {
            ns(n).map(|n| Cond::EnemyTagAtLeast { tag, n }).collect()
        }
        Cond::AnyTagAtLeast { n } => ns(n).map(|n| Cond::AnyTagAtLeast { n }).collect(),
        Cond::EnemyCountAtLeast { n } => ns(n).map(|n| Cond::EnemyCountAtLeast { n }).collect(),
        Cond::WaveAtLeast { n } => ns(n).map(|n| Cond::WaveAtLeast { n }).collect(),
        Cond::RoundAtLeast { n } => ns(n).map(|n| Cond::RoundAtLeast { n }).collect(),
        _ => Vec::new(),
    }
}
