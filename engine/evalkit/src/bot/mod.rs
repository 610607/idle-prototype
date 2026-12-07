//! The greedy bot every pacing script and the eval personas play with.
//!
//! A [`Bot`] plays one game by a [`Policy`] and counts the commands the engine accepted (`eval`
//! reports the ones no persona ever uses, its blind spots). Each [`Bot::step`] is one turn:
//! claim, district settings, hire, garrison lost tiles, swap a member the 用药线 holds at home
//! for a rested idle one, fill squads and send them on routes,
//! squad care, build, research, armory, counter, defend. Nothing is kept between games except what the
//! caller holds; between the cycles of one game (`Bot::collapse`) only the command count is.
//!
//! The policy's focus changes what the bot builds first and how it runs its districts
//! (`districts.rs`); `tactics` adds squad care (`tactics.rs`); `outposts` opens 飞地 at rifts beyond
//! the front (`outposts.rs`). Everything else is the same greedy
//! play, so a persona's gap to `greedy` reads as the worth of what it does differently.
mod districts;
mod errands;
mod outposts;
pub(crate) mod tactics;
pub(crate) mod wants;

use idle_engine::client::api::Engine;
use idle_engine::client::view::{OpView, TideView, View};
use idle_engine::data::board;
use idle_engine::data::hooks::HOUSING;
use idle_engine::data::{ArmoryTarget, Resources};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Post;
use std::collections::BTreeMap;
use wants::Want;

/// The knobs a persona or a script turns; everything else is the same greedy play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// Route to the deepest target first instead of the nearest (the explorer style).
    pub deep_first: bool,
    /// Build where idle residents can staff the facility (accepting up to one tile of homeless),
    /// up to 5 of each kind, instead of only where everyone stays housed (3 of each).
    pub staffing: bool,
    /// Research whenever intel allows.
    pub research: bool,
    /// What the bot builds first and how it runs its districts.
    pub focus: Focus,
    /// Squad care (`tactics.rs`): the strongest lineup on the route squad, items equipped and
    /// tactics tuned on previews of the frontier, the candidate queue kept moving, made-to-order
    /// recruits.
    pub tactics: bool,
    /// Order a hard fight (`assault`) once at each new wall a squad stops in front of, when the
    /// preview says the squad would only fall back as planned (the explorer's scouting).
    pub assault: bool,
    /// Sandbagging (压分): no claim or build that would lift the threat level past a budget that
    /// starts at level 2 and rises one level every `SANDBAG_HOURS_PER_LEVEL` hours, to keep
    /// surges weak. Design v2 wants
    /// this to pay less than playing straight (docs/design-v2-plan.md 阶段 1).
    pub sandbag: bool,
    /// Opening by hand: a squad's first sorties of a cycle are manual dispatches (`dispatch`,
    /// one fight and back) until the dispatch office could be founded, then routes as usual (the
    /// explorer's style; the reference play routes from the start).
    pub dispatch: bool,
    /// 飞地 (`outposts.rs`): once the front is a few rings out, open a corridor to a rift beyond
    /// it, claim the rift alone and run routes from it.
    pub outposts: bool,
    /// 环线: route a squad round a 2×2 ring back to our ground when it wins every fight of
    /// it, instead of out and back (`ring_for`).
    pub rings: bool,
}

/// What a persona puts first. Each focus other than `Expand` uses commands the reference play
/// never issues (docs/balance-eval.md “机器人人格”).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The reference play: production first, an outpost where a border district lacks militia.
    Expand,
    /// Production buildings first, production jobs filled before militia (`set_priority`),
    /// market day wherever trust allows (`set_policy`).
    Economy,
    /// Defense buildings first, night watch on border districts (`set_policy`), owned rifts sealed
    /// (`set_dial`), new tiles claimed only while the forecast loses nothing (waiting half a day
    /// at most), and a tile on alert that a counter cannot retake given up, at most one a day
    /// (`abandon`).
    Defense,
    /// Archives first, clerks first (`set_priority`), and a research draw that wires into fewer
    /// than two held doctrines swapped once (`reroll`).
    Research,
}

impl Policy {
    /// The reference play (the `greedy` persona).
    pub const GREEDY: Policy = Policy {
        deep_first: false,
        staffing: true,
        research: true,
        focus: Focus::Expand,
        tactics: false,
        assault: false,
        sandbag: false,
        dispatch: false,
        outposts: true,
        rings: true,
    };

    /// `GREEDY`, with research off when the environment sets `BOT_NORESEARCH` (the switch the
    /// pacing scripts and `eval` have always honored).
    pub fn from_env() -> Policy {
        Policy {
            research: std::env::var("BOT_NORESEARCH").is_err(),
            ..Policy::GREEDY
        }
    }
}

/// One game's bot: its policy and the commands the engine accepted from it, by name.
pub struct Bot {
    pub policy: Policy,
    used: BTreeMap<String, u32>,
    /// Turns played (`step` calls), for the rules that act only every so many turns.
    turn: u32,
    /// The research count when the bot last swapped a draw (`reroll` once per draw).
    rerolled: Option<u32>,
    /// Turns in a row the cautious play has held its claims.
    waited: u32,
    /// Walls already fought through once (`Policy::assault`).
    assaulted: std::collections::BTreeSet<Cell>,
    /// The 飞地 being opened or run (`outposts.rs`).
    outpost: Option<Outpost>,
    /// A squad called back to have a rider fitted (`tactics.rs` `fit_riders`): left without a
    /// route until it is home.
    fitting: Option<u32>,
}

/// One 飞地 (`outposts.rs`): the squad that runs it, the rift it is built on and the corridor
/// tiles left unclaimed on the way there.
struct Outpost {
    squad: u32,
    rift: Cell,
    corridor: Vec<Cell>,
    /// Turns in a row its ring has been put away (the enclave in alert).
    parked: u32,
}

/// One turn by `Policy::from_env`, for scripts that keep no count of commands.
pub fn step(e: &mut Engine) {
    Bot::new(Policy::from_env()).step(e)
}

/// A squad with anyone in it.
fn manned(s: &idle_engine::client::view::SquadView) -> bool {
    !s.members.is_empty()
}

/// Idle the way the view says it: unassigned, or in a squad that no longer exists.
pub(crate) fn idle(v: &View, o: &OpView) -> bool {
    match o.assignment {
        Post::Idle => true,
        Post::Squad { squad } => !v.squads.iter().any(|s| s.id == squad),
        _ => false,
    }
}

/// The 2×2 ring through `tile` (`routes::rings`) that wins every fight and fights the most, at
/// least two.
fn ring_for(e: &Engine, squad: u32, tile: Cell) -> Option<Vec<Cell>> {
    let mut best: Option<(usize, Vec<Cell>)> = None;
    for r in idle_engine::mech::routes::rings(&e.state.cycle, tile) {
        let p = e.preview_sortie(squad, &r, true);
        if !(p.ok
            && p.closed
            && p.stopped.is_none()
            && p.outcome == Some(idle_engine::mech::battle::report::Outcome::Victory))
        {
            continue;
        }
        let n = p.steps.iter().filter(|s| s.fought).count();
        if n >= 2 && best.as_ref().is_none_or(|b| n > b.0) {
            best = Some((n, r));
        }
    }
    best.map(|b| b.1)
}

fn route_for(deep_first: bool, rings: bool, e: &mut Engine, squad: u32) -> Option<Vec<Cell>> {
    let v = e.view();
    // Nearest revealed unowned passable tile that is not yet claimable; try 1- and 2-step routes.
    // (Deepest first in the explorer style.)
    let mut targets: Vec<_> = v
        .tiles
        .iter()
        .filter(|t| {
            t.revealed
                && !t.owned
                && !t.claimable
                && t.terrain != "barrier"
                && !t.enemies.is_empty()
        })
        .map(|t| (t.ring, t.i))
        .collect();
    targets.sort();
    // The nearest-first scan stops after a dozen targets (one of them wins in practice). Deepest
    // first looks at all of them: with enemy strength stepping up by ring (prototype v2) the deepest
    // dozen can all lose, and stopping there sent the explorer into the same lost fight every turn.
    let mut scan = 12;
    if deep_first {
        targets.sort_by_key(|&(r, i)| (std::cmp::Reverse(r), i));
        scan = targets.len();
    }
    for (_, t) in targets.iter().take(scan) {
        // 环线 first: a ring through the target back to our ground walks no way back, so it
        // fights more per hour than going out and back (docs/design-v2-routes.md 三).
        if rings {
            if let Some(r) = ring_for(e, squad, *t) {
                return Some(r);
            }
        }
        let p = e.preview_sortie(squad, &[*t], true);
        if p.ok
            && p.stopped.is_none()
            && p.outcome
                .map(|o| o == idle_engine::mech::battle::report::Outcome::Victory)
                .unwrap_or(false)
        {
            return Some(vec![*t]);
        }
        for n in board::neighbors(*t) {
            let p = e.preview_sortie(squad, &[n, *t], true);
            if p.ok
                && p.stopped.is_none()
                && p.outcome
                    .map(|o| o == idle_engine::mech::battle::report::Outcome::Victory)
                    .unwrap_or(false)
            {
                return Some(vec![n, *t]);
            }
        }
    }
    // Fall back to any valid single tile even if it loses.
    targets.first().map(|(_, t)| vec![*t])
}

/// 路过 (docs/design-v2-one-vocabulary.md 第 4 步): a standing route with one building of ours put
/// in front of it, when the preview says the loop does better that way: it wins where it did
/// not, or it wins as before, fights as many, comes back healthier and takes at most a fifth
/// longer. Tried: for each origin tag the reaction table has a pass row for, the building of
/// ours carrying it nearest to the route's first tile (not already on the route).
fn with_building(e: &Engine, squad: u32, r: Vec<Cell>) -> Vec<Cell> {
    use idle_engine::client::api::SortiePreview;
    use idle_engine::data::{content, Occasion, ReactionRow};
    let won = |p: &SortiePreview| {
        p.ok && p.stopped.is_none()
            && p.outcome == Some(idle_engine::mech::battle::report::Outcome::Victory)
    };
    let fights = |p: &SortiePreview| p.steps.iter().filter(|s| s.fought).count();
    let base = e.preview_sortie(squad, &r, true);
    if !base.ok {
        return r;
    }
    let cy = &e.state.cycle;
    let Some(&first) = r.first() else {
        return r;
    };
    let mut tried: Vec<Cell> = Vec::new();
    for row in content().rows(Occasion::Pass) {
        if !matches!(row.row, ReactionRow::Pass(_)) {
            continue;
        }
        let near = (0..cy.tile_count() as Cell)
            .filter(|&t| {
                !base.route.contains(&t)
                    && !tried.contains(&t)
                    && idle_engine::mech::reactions::pass_rows(cy, t).any(|x| x.id == row.id)
            })
            .min_by_key(|&t| (board::manhattan(t, first), t));
        if let Some(t) = near {
            tried.push(t);
        }
    }
    let mut best: Option<(Vec<Cell>, SortiePreview)> = None;
    for t in tried {
        let mut anchors = vec![t];
        anchors.extend(r.iter().copied());
        let p = e.preview_sortie(squad, &anchors, true);
        if !won(&p) {
            continue;
        }
        let bar = best.as_ref().map_or(&base, |b| &b.1);
        let better = if !won(bar) {
            true
        } else {
            fights(&p) >= fights(bar) && p.hp_pct > bar.hp_pct && p.minutes * 5 <= base.minutes * 6
        };
        if better {
            best = Some((anchors, p));
        }
    }
    best.map_or(r, |b| b.0)
}

/// The nearest tile next to the territory a one-fight dispatch wins (none: route as usual).
fn dispatch_for(e: &mut Engine, squad: u32) -> Option<Cell> {
    let v = e.view();
    let mut targets: Vec<(i32, Cell)> = v
        .tiles
        .iter()
        .filter(|t| {
            t.revealed
                && !t.owned
                && t.terrain != "barrier"
                && !t.enemies.is_empty()
                && board::neighbors(t.i).any(|n| {
                    let n = &v.tiles[n as usize];
                    n.owned && !n.alert
                })
        })
        .map(|t| (t.claimable as i32 * 100 + t.ring, t.i))
        .collect();
    targets.sort();
    targets.into_iter().map(|(_, t)| t).find(|t| {
        let p = e.preview_sortie(squad, &[*t], false);
        p.ok && p.route.len() == 1
            && p.steps.first().is_some_and(|s| s.fought)
            && p.outcome == Some(idle_engine::mech::battle::report::Outcome::Victory)
    })
}

impl Bot {
    pub fn new(policy: Policy) -> Bot {
        Bot {
            policy,
            used: BTreeMap::new(),
            turn: 0,
            rerolled: None,
            waited: 0,
            assaulted: Default::default(),
            outpost: None,
            fitting: None,
        }
    }

    /// 收束: mark who is carried (`carry`, whatever the turn), bank the cycle (`Collapse`) and
    /// forget what this cycle's play kept (turns, walls, the outpost); the command count stays.
    pub fn collapse(&mut self, e: &mut Engine) -> Result<(), String> {
        self.turn = 0;
        self.carry(e);
        self.act(e, &Command::Collapse)?;
        let used = std::mem::take(&mut self.used);
        *self = Bot {
            used,
            ..Bot::new(self.policy)
        };
        Ok(())
    }

    /// Whether this turn is one of every `n`th (the first turn counts).
    fn every(&self, n: u32) -> bool {
        (self.turn - 1) % n == 0
    }

    /// Commands the engine accepted from this bot, by name (`textui::cmd_name`).
    pub fn used(&self) -> &BTreeMap<String, u32> {
        &self.used
    }

    /// Issues a command and counts it when accepted.
    pub fn act(&mut self, e: &mut Engine, cmd: &Command) -> Result<(), String> {
        if self.over_budget(e, cmd) {
            return Err("sandbag".into());
        }
        let r = e.command(cmd);
        if r.is_ok() {
            *self
                .used
                .entry(idle_engine::client::textui::cmd_name(cmd))
                .or_insert(0) += 1;
        }
        r
    }

    /// Whether the sandbagging play holds `cmd` back: a claim or a build that would put the threat
    /// level over the budget for this hour.
    fn over_budget(&self, e: &Engine, cmd: &Command) -> bool {
        use idle_engine::mech::pressure;
        if !self.policy.sandbag {
            return false;
        }
        let w = &idle_engine::data::balance().score;
        let extra = match cmd {
            Command::Claim { .. } => w.tile,
            Command::Build { .. } => w.facility,
            _ => return false,
        };
        let h = (e.state.time - e.state.cycle.started_at) / 3600;
        let budget = SANDBAG_START_BP + h * 10_000 / SANDBAG_HOURS_PER_LEVEL;
        pressure::threat_level_bp(pressure::threat(&e.state) + extra) > budget
    }

    /// One turn.
    pub fn step(&mut self, e: &mut Engine) {
        self.turn += 1;
        let staffing = self.policy.staffing;
        self.outpost_upkeep(e);
        let v = e.view();
        // Cautious play claims (and so widens the border) only while the forecast holds
        // everything, waiting at most `CLAIM_WAIT` turns in a row.
        let wait =
            self.policy.focus == Focus::Defense && lost_in(&v.tide) > 0 && self.waited < CLAIM_WAIT;
        if wait {
            self.waited += 1;
        } else {
            self.waited = 0;
            for i in v
                .tiles
                .iter()
                .filter(|t| t.claimable)
                .map(|t| t.i)
                .collect::<Vec<_>>()
            {
                // The corridor to an outpost stays open ground (`outposts.rs`).
                if self.corridor().contains(&i) {
                    continue;
                }
                // Where claims cost (and cost more each time, `mech::cost`): keep enough for a
                // build. Free claims (random maps for now) keep nothing back.
                let price = idle_engine::mech::cost::claim_price_at(&e.state, i);
                let have = &e.state.cycle.resources;
                if price != Resources::default()
                    && (have[idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                        - price[idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                        < CLAIM_RESERVE
                        || !have.covers(&price))
                {
                    break;
                }
                let _ = self.act(
                    e,
                    &Command::Claim {
                        tile: i,
                        garrison: None,
                    },
                );
            }
        }
        if self.turn == 1 {
            self.seat_carried(e);
        }
        self.found(e);
        self.carry(e);
        self.districts(e);
        if self.policy.tactics {
            self.queue(e);
        }
        let v = e.view();
        // Hire anything affordable up to the roster cap: operatives have no upkeep, and the ones not in
        // a squad are the garrisons `defend` moves around.
        let cap = idle_engine::data::balance().roster_cap as usize;
        let mut roster = v.operatives.len();
        for c in &v.candidates {
            if roster < cap
                && v.resources[idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                    >= c.cost + HIRE_RESERVE
                && self.act(e, &Command::Hire { candidate: c.id }).is_ok()
            {
                roster += 1;
            }
        }
        // 家里的信箱和任务板（随机图上没有）。
        self.errands(e);
        let v = e.view();
        // Fill squads up to 3 from idle operatives, keep one idle for garrisons per lost tile.
        let idle: Vec<u32> = v
            .operatives
            .iter()
            .filter(|o| idle(&v, o))
            .map(|o| o.id)
            .collect();
        let lost: Vec<Cell> = {
            let mut l: Vec<Cell> = v
                .tide
                .iter()
                .filter(|t| !t.held && !t.skipped)
                .map(|t| t.tile)
                .collect();
            l.sort();
            l.dedup();
            l
        };
        let mut pool = idle.clone();
        for tile in &lost {
            if v.tiles[*tile as usize].garrison.is_some() {
                continue;
            }
            let opts = e.garrison_options(*tile);
            if let Some(o) = opts
                .iter()
                .find(|o| o.held && o.op.map(|id| pool.contains(&id)).unwrap_or(false))
            {
                let id = o.op.unwrap();
                if self
                    .act(
                        e,
                        &Command::Garrison {
                            op: id,
                            tile: Some(*tile),
                        },
                    )
                    .is_ok()
                {
                    pool.retain(|x| *x != id);
                }
            }
        }
        self.relieve(e, &mut pool);
        self.outpost_start(e);
        if self.policy.tactics {
            self.fit_riders(e);
        }
        let v = e.view();
        for s in &v.squads {
            let mut members = s.members.clone();
            while members.len() < 3 {
                match pool.pop() {
                    Some(id) => members.push(id),
                    None => break,
                }
            }
            if members != s.members {
                let _ = self.act(
                    e,
                    &Command::SetSquad {
                        squad: s.id,
                        members: members.clone(),
                    },
                );
            }
            if self.outpost_squad(s.id) && self.outpost_turn(e, s.id) {
                continue;
            }
            let v2 = e.view();
            let sq = v2.squads.iter().find(|x| x.id == s.id).unwrap();
            let stale = sq.route.is_empty()
                || sq
                    .route
                    .iter()
                    .all(|t| v2.tiles[*t as usize].owned || v2.tiles[*t as usize].claimable);
            // Stopped at a wall: look for a route it wins (keep patrolling if there is none).
            let wall = sq.last.as_ref().and_then(|l| l.stopped.as_ref());
            // Called back for a fit: no route until it is home (`fit_riders`).
            let fitting = self.fitting == Some(s.id);
            if !sq.members.is_empty() && (stale || wall.is_some()) && !fitting {
                if let Some(r) = route_for(self.policy.deep_first, self.policy.rings, e, s.id) {
                    let r = with_building(e, s.id, r);
                    let hand = if self.by_hand(e) && sq.running.is_none() {
                        dispatch_for(e, s.id)
                    } else {
                        None
                    };
                    if let Some(tile) = hand {
                        let _ = self.act(
                            e,
                            &Command::Sortie {
                                squad: s.id,
                                anchors: vec![tile],
                                repeat: false,
                            },
                        );
                    } else if self.by_hand(e) && sq.running.is_some() {
                        // Out on a dispatch: the next one when it is back.
                    } else if r != sq.route && r != sq.anchors {
                        let _ = self.act(
                            e,
                            &Command::Sortie {
                                squad: s.id,
                                anchors: r,
                                repeat: true,
                            },
                        );
                    }
                }
            }
            if let (true, Some(w)) = (self.policy.assault, wall) {
                let mild = w.outcome == Some(idle_engine::mech::battle::report::Outcome::Planned);
                if mild && !sq.force && !self.assaulted.contains(&w.tile) {
                    let tile = w.tile;
                    if self.act(e, &Command::Assault { squad: s.id }).is_ok() {
                        self.assaulted.insert(tile);
                    }
                }
            }
        }
        if self.policy.tactics {
            self.squad_care(e);
        }
        // Build: one facility per hour, only where the district keeps everyone housed.
        let v = e.view();
        let cap = idle_engine::data::balance().housing_capacity;
        let border_districts: Vec<u16> = v
            .tiles
            .iter()
            .filter(|t| t.border)
            .filter_map(|t| t.district)
            .collect();
        let mut wants: Vec<&str> = Vec::new();
        let short_of_militia = v
            .districts
            .iter()
            .any(|d| border_districts.contains(&d.id) && d.militia < 8 && d.owned >= 2);
        if short_of_militia && self.policy.focus != Focus::Economy {
            wants.extend(Want::Guard.ids());
        }
        // A squad held at home by the 用药线 with no clinic at all (no medicine coming in): one
        // clinic first.
        let held = v.squads.iter().any(|s| {
            s.wait
                .as_ref()
                .is_some_and(|w| w.kind == idle_engine::mech::state::WaitKind::Hurt)
        });
        if held && !v.tiles.iter().any(|t| Want::Care.is(t.usage_id())) {
            wants.extend(Want::Care.ids());
        }
        wants.extend(
            wants::build_order(self.policy.focus)
                .into_iter()
                .flat_map(Want::ids),
        );
        for f in wants {
            let have = v.tiles.iter().filter(|t| t.usage_id() == f).count();
            if have >= if staffing { 5 } else { 3 } {
                continue;
            }
            let Some(opt) = v.facilities.iter().find(|x| x.id == f) else {
                continue;
            };
            if !opt.affordable {
                continue;
            }
            // Plots that used to be this kind of building first (旧址对口).
            let mut plots: Vec<_> = v
                .tiles
                .iter()
                .filter(|t| t.owned && t.terrain == "city" && t.usage_id() == HOUSING)
                .collect();
            // Then districts that already count towards this building's 专精 (same category).
            let same_category = |d: Option<u16>| {
                d.and_then(|d| v.districts.iter().find(|x| x.id == d))
                    .and_then(|dv| {
                        let cat = &opt.category_ref.as_ref()?.id;
                        dv.specialty.iter().find(|sp| &sp.r#ref.id == cat)
                    })
                    .map_or(0, |sp| sp.count)
            };
            // Then plots where the neighbours help it (邻格联动).
            let def = idle_engine::data::content().facility(f);
            let linked = |i: Cell| {
                def.map_or(0, |def| {
                    idle_engine::mech::reactions::links(&e.state.cycle, i, def)
                        .iter()
                        .map(|l| l.output_bp)
                        .sum::<i32>()
                })
            };
            // Then, for a building that gives a tag when a surge comes (守城入场: 守备、学术、
            // 工坊), the plot that enters the most border tiles' defences: itself if it is on the
            // border, and each border tile next to it.
            let gives_in_defence = opt.defend.iter().any(|r| r.gives.is_some());
            let border: Vec<Cell> = v.tiles.iter().filter(|t| t.border).map(|t| t.i).collect();
            let covers = |i: Cell| {
                if !gives_in_defence {
                    return 0;
                }
                std::iter::once(i)
                    .chain(idle_engine::data::board::neighbors(i))
                    .filter(|n| border.contains(n))
                    .count()
            };
            plots.sort_by_key(|t| {
                (
                    t.former_id() != Some(f),
                    std::cmp::Reverse(same_category(t.district)),
                    std::cmp::Reverse(covers(t.i)),
                    std::cmp::Reverse(linked(t.i)),
                )
            });
            let spot = plots.into_iter().map(|t| (t.i, t.district)).find(|(i, d)| {
                let Some(dv) = d.and_then(|d| v.districts.iter().find(|x| x.id == d)) else {
                    return false;
                };
                if Want::Guard.is(f) && !border_districts.contains(&dv.id) {
                    return false;
                }
                let fits = if staffing {
                    dv.population - dv.employed >= (opt.jobs + 1) / 2
                        && dv.population - (dv.housing - cap) <= cap
                } else {
                    dv.housing - cap >= dv.population
                };
                fits && e.accepts(&Command::Build {
                    tile: *i,
                    facility: Some(f.into()),
                })
            });
            if let Some((i, _)) = spot {
                let _ = self.act(
                    e,
                    &Command::Build {
                        tile: i,
                        facility: Some(f.into()),
                    },
                );
                break;
            }
        }
        // 重摆: a building whose kind has an empty old plot in the same district moves there.
        let v = e.view();
        let swap = v
            .tiles
            .iter()
            .filter(|to| to.owned && to.usage_id() == HOUSING && to.former_id().is_some())
            .find_map(|to| {
                let kind = to.former_id()?;
                v.tiles
                    .iter()
                    .find(|from| {
                        from.owned
                            && from.usage_id() == kind
                            && from.former_id() != Some(kind)
                            && from.district == to.district
                    })
                    .map(|from| (from.i, to.i))
            });
        if let Some((from, to)) = swap {
            let cmd = Command::MoveBuilding { from, to };
            if e.accepts(&cmd) {
                let _ = self.act(e, &cmd);
            }
        }
        // A building in the depot (its plot was given up) goes back onto the first free plot.
        let v = e.view();
        if let Some(kind) = v.depot_refs.first() {
            let plots = v
                .tiles
                .iter()
                .filter(|t| t.owned && !t.alert && t.terrain == "city" && t.usage_id() == HOUSING);
            for t in plots {
                let cmd = Command::PlaceBuilding {
                    tile: t.i,
                    facility: kind.id.clone(),
                };
                if e.accepts(&cmd) {
                    let _ = self.act(e, &cmd);
                    break;
                }
            }
        }
        self.zoning(e);
        self.medicate(e);
        self.research(e);
        self.arm(e);
        // 建筑升级: whatever can take its next level, cheapest first, after the armory has
        // taken its steps, keeping its reserve.
        for _ in 0..ARM_STEPS {
            let v = e.view();
            let pick = v
                .tiles
                .iter()
                .filter_map(|t| {
                    let u = t.upgrade.as_ref().filter(|u| u.affordable)?;
                    let cost = u.cost.as_ref()?;
                    // Parts are what an armory breakthrough is short of: keep enough for one.
                    let spare = v.resources
                        [idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                        - cost[idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                        >= ARM_RESERVE
                        && v.resources[idle_engine::data::Res::get("parts")]
                            - cost[idle_engine::data::Res::get("parts")]
                            >= PARTS_RESERVE;
                    spare.then_some((
                        cost[idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)],
                        t.i,
                    ))
                })
                .min();
            let Some((_, tile)) = pick else { break };
            if self.act(e, &Command::UpgradeBuilding { tile }).is_err() {
                break;
            }
        }
        // Counter only what the preview says wins, like the engine's auto_counter rule: a lost counter
        // costs nothing but still counts its reactions, so blind retries farm the codex.
        let v = e.view();
        for t in v.tiles.iter().filter(|t| t.alert) {
            let cmd = Command::Counter { tile: t.i };
            if e.accepts(&cmd) {
                let _ = self.act(e, &cmd);
            }
        }
        self.defend(e);
        if self.policy.focus == Focus::Defense && self.every(24) {
            self.give_up(e);
        }
    }
}

impl Bot {
    /// 换人: a squad held at home by the 用药线 (someone below the line and no medicine to heal
    /// them) swaps each member below the line, or down, for an idle operative standing at or
    /// above it, from `pool` (the idle not kept for garrisons). The one swapped out rests at home.
    fn relieve(&mut self, e: &mut Engine, pool: &mut Vec<u32>) {
        use idle_engine::mech::state::WaitKind;
        let v = e.view();
        let line = v.med_line.below_pct.max(1) as i64;
        let fit = |o: &OpView| {
            let h = &o.health;
            !h.down && !h.away && (h.hp as i64) * 100 >= line * h.max as i64
        };
        for s in &v.squads {
            if !s.wait.as_ref().is_some_and(|w| w.kind == WaitKind::Hurt) {
                continue;
            }
            let mut members = s.members.clone();
            for m in members.iter_mut() {
                let Some(o) = v.operatives.iter().find(|o| o.id == *m) else {
                    continue;
                };
                if fit(o) {
                    continue;
                }
                let Some(k) = pool.iter().position(|id| {
                    v.operatives
                        .iter()
                        .find(|o| o.id == *id)
                        .is_some_and(|o| fit(o))
                }) else {
                    break;
                };
                *m = pool.remove(k);
            }
            if members != s.members {
                let _ = self.act(
                    e,
                    &Command::SetSquad {
                        squad: s.id,
                        members,
                    },
                );
            }
        }
    }

    /// Health care: the 用药线 on with its default lines as soon as it opens (it heals squads and
    /// garrisons at home), and by hand what the rule leaves: anyone downed or below the line,
    /// healed to full when the medicine left stays above `HEAL_RESERVE`.
    fn medicate(&mut self, e: &mut Engine) {
        let v = e.view();
        if v.med_line.is_open() && !v.med_line.on {
            let m = &*v.med_line;
            let _ = self.act(
                e,
                &Command::SetMedLine {
                    on: true,
                    below_pct: m.below_pct,
                    reserve: m.reserve,
                },
            );
        }
        let v = e.view();
        let mut have =
            v.resources[idle_engine::data::Res::with(idle_engine::data::ResRole::Healing)];
        let line = v.med_line.below_pct.max(1) as i64;
        for o in v
            .operatives
            .iter()
            .filter(|o| !matches!(o.assignment, Post::Idle))
        {
            let (h, Some(heal)) = (&o.health, &o.health.heal) else {
                continue;
            };
            let low = h.down || (h.hp as i64) * 100 < line * h.max as i64;
            if !low || h.away || have - heal.full < HEAL_RESERVE {
                continue;
            }
            if self.act(e, &Command::Heal { op: o.id, hp: None }).is_ok() {
                have -= heal.full;
            }
        }
    }
}

/// Medicine the bot keeps when healing by hand.
const HEAL_RESERVE: i64 = 20;

/// Turns in a row the defensive focus may hold its claims for a losing forecast.
const CLAIM_WAIT: u32 = 12;
/// The sandbagging play's threat budget starts at level 2 and rises one level this often (the
/// reference play goes from level 1 to about 7 in its first 72 hours; this is half that pace).
const SANDBAG_START_BP: i64 = 20_000;
const SANDBAG_HOURS_PER_LEVEL: i64 = 24;
/// Scrap the armory leaves for builds and hires.
const ARM_RESERVE: i64 = 120;
/// Parts a building upgrade leaves in the stores (an armory breakthrough takes up to this).
const PARTS_RESERVE: i64 = 40;
/// Most armory steps in one turn.
const ARM_STEPS: usize = 6;

/// Scrap the bot keeps after hiring.
const HIRE_RESERVE: i64 = 40;

/// Scrap the bot keeps after a claim (claims grow in price; this leaves a base-price build).
const CLAIM_RESERVE: i64 = 60;

/// Manual dispatches the opening-by-hand play makes before it routes (the dispatch office's
/// condition in `departments.json`).
const HAND_DISPATCHES: u32 = 5;

/// A doctrine that opens a second-stage row of the reaction table (`switch open_row`).
fn adds_row(id: &str) -> bool {
    use idle_engine::data::sentence::{Outcome, Switch};
    idle_engine::data::content().def(id).is_some_and(|d| {
        d.given_passives()
            .any(|s| s.does(|o| matches!(o, Outcome::Switch(Switch::OpenRow { .. }))))
    })
}

/// The research focus swaps a draw whose best offer wires into fewer held doctrines than this.
const REROLL_LINKS: usize = 2;

/// Scrap the research focus keeps after paying for a reroll.
const REROLL_RESERVE: i64 = 60;

/// Guard moves the defense pass may make per call, and moves it may dry-run choosing each.
const DEFENSE_MOVES: usize = 3;
const DEFENSE_TRIES: usize = 12;

/// Surges a forecast says will be lost.
fn lost_in(tide: &[TideView]) -> usize {
    tide.iter().filter(|t| !t.held && !t.skipped).count()
}

impl Bot {
    /// Whether this turn's sorties go by hand (`Policy::dispatch`).
    fn by_hand(&self, e: &Engine) -> bool {
        use idle_engine::data::event::EventKind;
        let done = e
            .state
            .cycle
            .done
            .get(&EventKind::Dispatched)
            .copied()
            .unwrap_or(0);
        (self.policy.dispatch && done < HAND_DISPATCHES)
            || !e.allows(&Command::Sortie {
                squad: 0,
                anchors: vec![0],
                repeat: true,
            })
    }

    /// Found every department that can be founded now (cheap: they cost a little scrap, and in a
    /// game with everything open they change nothing else).
    /// 带走: mark the rarest operative with the most traits for the next cycle, keeping as many
    /// traits as their rarity allows (grown ones first: they cost a cycle to grow).
    fn carry(&mut self, e: &mut Engine) {
        if self.turn > 0 && !self.every(24) {
            return;
        }
        let v = e.view();
        let Some(o) = v
            .operatives
            .iter()
            .filter(|o| o.carry_cap > 0)
            .max_by_key(|o| (o.rarity, o.traits.len(), std::cmp::Reverse(o.id)))
        else {
            return;
        };
        let mut traits: Vec<&idle_engine::client::view::TraitView> = o.traits.iter().collect();
        traits.sort_by_key(|t| !t.exp);
        let traits: Vec<String> = traits
            .iter()
            .take(o.carry_cap)
            .map(|t| t.id.clone())
            .collect();
        let same = v
            .org
            .carry
            .as_ref()
            .is_some_and(|c| c.op == o.id && c.traits == traits);
        if !same {
            let _ = self.act(
                e,
                &Command::Carry {
                    op: Some(o.id),
                    traits,
                },
            );
        }
    }

    /// 带走, the cycle after: the carried operative takes the last seat of the first squad
    /// (`sim::join_carried`) whoever sat there. When that leaves two of one class in the squad
    /// and the one sent home was of a class the squad now lacks, swap the carried operative's
    /// double for them, so the squad keeps the starting crew's mix of roles.
    fn seat_carried(&mut self, e: &mut Engine) {
        let v = e.view();
        let Some(carried) = v.org.carried else { return };
        let class = |id: u32| {
            v.operatives
                .iter()
                .find(|o| o.id == id)
                .map(|o| o.class.clone())
        };
        let Some(sq) = v.squads.iter().find(|s| s.members.contains(&carried)) else {
            return;
        };
        let Some(own) = class(carried) else { return };
        let Some(double) = sq
            .members
            .iter()
            .copied()
            .find(|&m| m != carried && class(m).as_deref() == Some(own.as_str()))
        else {
            return;
        };
        let held: Vec<String> = sq.members.iter().filter_map(|&m| class(m)).collect();
        let Some(home) = v
            .operatives
            .iter()
            .find(|o| idle(&v, o) && !held.contains(&o.class))
            .map(|o| o.id)
        else {
            return;
        };
        let members = sq
            .members
            .iter()
            .map(|&m| if m == double { home } else { m })
            .collect();
        let _ = self.act(
            e,
            &Command::SetSquad {
                squad: sq.id,
                members,
            },
        );
    }

    fn found(&mut self, e: &mut Engine) {
        let ready: Vec<String> = e
            .view()
            .departments
            .iter()
            .filter(|d| d.can_found)
            .map(|d| d.id.clone())
            .collect();
        for department in ready {
            let _ = self.act(e, &Command::FoundDepartment { department });
        }
    }

    /// Defense pass, played off the forecast the way a careful player does once the free fix (an idle
    /// operative guarding a threatened tile, earlier in `Bot::step`) is used up:
    /// 1. Guard moves: while the forecast loses surges, dry-run garrisons of the threatened tiles by
    ///    operatives not in a squad (idle, or guarding elsewhere) whose preview holds, and take the
    ///    one that saves the most. A move is judged on the whole forecast (`dry_run`'s `tide_after`),
    ///    so the tile a guard leaves counts against it: losing one surge there to save three here is
    ///    a good move.
    /// 2. One defensive building (`fortify`).
    ///
    /// Buildings are chosen by rule, not dry run: a dry run plays the 12-hour forecast (about a tenth
    /// of a second), and trying every building in reach each hour made a week's game five times
    /// slower for a few points of `surge_lost.all` (docs/balance-eval.md “机器人人格”).
    fn defend(&mut self, e: &mut Engine) {
        for _ in 0..DEFENSE_MOVES {
            let v = e.view();
            let base = lost_in(&v.tide);
            if base == 0 {
                return;
            }
            let mut threatened: Vec<Cell> = v
                .tide
                .iter()
                .filter(|t| !t.held && !t.skipped)
                .map(|t| t.tile)
                .collect();
            threatened.sort();
            threatened.dedup();
            let mut moves: Vec<(u32, Cell)> = Vec::new();
            for &tile in &threatened {
                for o in e
                    .garrison_options(tile)
                    .iter()
                    .filter(|o| o.held && !o.current)
                {
                    let Some(id) = o.op else { continue };
                    let free = v
                        .operatives
                        .iter()
                        .find(|x| x.id == id)
                        .is_some_and(|x| !matches!(x.assignment, Post::Squad { .. }));
                    if free {
                        moves.push((id, tile));
                    }
                }
            }
            let mut best: Option<(usize, Command)> = None;
            for (op, tile) in moves.into_iter().take(DEFENSE_TRIES) {
                let mv = Command::Garrison {
                    op,
                    tile: Some(tile),
                };
                // Only a move that loses fewer than the best so far (and than none at all) counts,
                // so the forecast stops once it has lost that many (`Engine::dry_run_lost`).
                let below = best.as_ref().map_or(base, |b| b.0.min(base));
                if let Some(after) = e.dry_run_lost(&mv, below) {
                    best = Some((after, mv));
                }
            }
            match best {
                Some((_, mv)) if self.act(e, &mv).is_ok() => {}
                _ => break,
            }
        }
        self.fortify(e);
    }

    /// One defensive building for a tile the forecast still loses: an outpost in its district when
    /// the district has none (militia guard every tile of a district), else a building that gives
    /// the tile a plot mark a defend row reads and it lacks (范围光环: lit, watched), within the
    /// reach of its gift, else a barricade next to it (radius 1, fortify). Only where the district has idle residents to staff half of it and
    /// housing to spare, like the staffing builds in `Bot::step`.
    fn fortify(&mut self, e: &mut Engine) {
        let v = e.view();
        let cap = idle_engine::data::balance().housing_capacity;
        let mut threatened: Vec<Cell> = v
            .tide
            .iter()
            .filter(|t| !t.held && !t.skipped)
            .map(|t| t.tile)
            .collect();
        threatened.sort();
        threatened.dedup();
        for tile in threatened {
            let Some(d) = v.tiles[tile as usize].district else {
                continue;
            };
            let Some(dv) = v.districts.iter().find(|x| x.id == d) else {
                continue;
            };
            let has_guard = v
                .tiles
                .iter()
                .any(|t| t.district == Some(d) && Want::Guard.is(t.usage_id()));
            // 范围光环: a building that gives the tile a plot mark some defend row reads (the
            // view's `defend` rows with a `mark`), when the tile does not carry it yet; it goes
            // within the reach of its gift. Picked by what it gives, not by name.
            let marks_here: Vec<&str> = v.tiles[tile as usize]
                .given_marks
                .iter()
                .map(|m| m.id)
                .collect();
            let lights: Vec<(Option<Want>, &str, i32)> = v
                .facilities
                .iter()
                .filter_map(|o| {
                    let mark = o
                        .defend
                        .iter()
                        .filter_map(|r| r.mark.as_deref())
                        .find(|m| !marks_here.contains(m))?;
                    let reach = idle_engine::data::content()
                        .def(&o.id)?
                        .gives_around(mark)?;
                    Some((None, o.id.as_str(), reach as i32))
                })
                .collect();
            // A guard post holds its whole district; works hold what is within their radius.
            let radius = |f: &str| {
                idle_engine::data::content()
                    .facility(f)
                    .map_or(0, |d| d.radius)
            };
            let options: Vec<(Option<Want>, &str, i32)> = Want::Guard
                .ids()
                .map(|f| (Some(Want::Guard), f, i32::MAX))
                .chain(lights)
                .chain(
                    Want::Fortify
                        .ids()
                        .map(|f| (Some(Want::Fortify), f, radius(f))),
                )
                .collect();
            for (want, f, reach) in options {
                if want == Some(Want::Guard) && has_guard {
                    continue;
                }
                let Some(opt) = v.facilities.iter().find(|x| x.id == f && x.affordable) else {
                    continue;
                };
                let staffed = dv.population - dv.employed >= (opt.jobs + 1) / 2
                    && dv.population - (dv.housing - cap) <= cap;
                if !staffed {
                    continue;
                }
                let spots: Vec<Cell> = v
                    .tiles
                    .iter()
                    .filter(|t| {
                        t.owned
                            && t.terrain == "city"
                            && t.usage_id() == HOUSING
                            && t.district == Some(d)
                            && board::manhattan(t.i, tile) <= reach
                    })
                    .map(|t| t.i)
                    .collect();
                for i in spots {
                    let cmd = Command::Build {
                        tile: i,
                        facility: Some(f.into()),
                    };
                    if self.act(e, &cmd).is_ok() {
                        return;
                    }
                }
            }
        }
    }

    /// Claims finished tasks; then, when the policy researches, researches whenever intel allows and
    /// keeps the offer that wires into the most held doctrines; on ties, one that adds a
    /// second-stage row to the reaction table (第二段反应) first. (The hub came first on ties while
    /// it switched the reaction table on; since step 5 the reactions need no doctrine and the hub
    /// only keeps reaction cards a round longer.)
    /// 军械: spend what is left after builds, hires and research, cheapest step first. A
    /// breakthrough is taken as soon as it is affordable (it unblocks the track); the militia
    /// tracks weigh double while the forecast loses nothing, the squad tracks while it does.
    fn arm(&mut self, e: &mut Engine) {
        for _ in 0..ARM_STEPS {
            let v = e.view();
            let losing = lost_in(&v.tide) > 0;
            let pick = v
                .armory
                .iter()
                .filter(|a| {
                    a.affordable
                        && v.resources
                            [idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                            - a.cost
                                [idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                            >= ARM_RESERVE
                })
                .min_by_key(|a| {
                    let militia = a.target == ArmoryTarget::Militia;
                    let weight = if militia != losing { 2 } else { 1 };
                    (
                        a.next != "breakthrough",
                        a.cost[idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                            * weight,
                    )
                })
                .map(|a| a.id.clone());
            let Some(track) = pick else { return };
            if self.act(e, &Command::Upgrade { track }).is_err() {
                return;
            }
        }
    }

    fn research(&mut self, e: &mut Engine) {
        let done: Vec<String> = e
            .view()
            .tasks
            .open
            .iter()
            .filter(|t| t.done)
            .map(|t| t.id.clone())
            .collect();
        for task in done {
            let _ = self.act(e, &Command::ClaimTask { task });
        }
        if !self.policy.research {
            return;
        }
        loop {
            let v = e.view();
            if v.research.offers.is_empty() {
                if !v.research.affordable || v.research.left == 0 {
                    return;
                }
                if self.act(e, &Command::Research).is_err() {
                    return;
                }
                continue;
            }
            let best = v
                .research
                .offers
                .iter()
                .max_by_key(|o| (o.links_held_refs.len(), adds_row(&o.id), -(o.rarity)))
                .unwrap();
            // A draw that wires into fewer than two held doctrines: the research focus swaps it
            // once. (Every level-1 doctrine but two links to the hub, which the first draw always
            // offers, so "wires into nothing" never happens.)
            let draw = e.state.cycle.research_count;
            if self.policy.focus == Focus::Research
                && best.links_held_refs.len() < REROLL_LINKS
                && self.rerolled != Some(draw)
                && v.research.reroll_ok
                && v.resources[idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
                    >= v.research.reroll_cost + REROLL_RESERVE
            {
                self.rerolled = Some(draw);
                if self.act(e, &Command::Reroll).is_ok() {
                    continue;
                }
            }
            let best = best.id.clone();
            if self
                .act(e, &Command::PickDoctrine { doctrine: best })
                .is_err()
            {
                return;
            }
        }
    }
}
