//! The tutorial's walkthrough (docs/design-v2-stage3.md S7, S8): a small bot that plays chapter
//! one of `--map tutorial` with the commands a player has, looking at the board every `think`
//! seconds, and reports when each milestone came, in seconds from the start.
//!
//! `think` stands for the player: 1 is a bot that acts the moment something can be done; a few
//! seconds is a careful human who reads the board before each move.
//!
//! The **standard walkthrough** (标准走法, `engine/eval/tutorial_walk.json`) is one such game written
//! down: the accepted commands with their moments and the window each milestone must land in.
//! [`replay_standard`] plays it back on the current game; a test does so in `cargo test`, so a
//! change of numbers that breaks chapter one fails with the command or milestone that broke.
//! `eval tutorial --record` writes it again from the bot.
use idle_engine::client::api::Engine;
use idle_engine::client::textui::session::Entry;
use idle_engine::client::view::View;
use idle_engine::data::unlocks::{parse_label, System};
use idle_engine::data::{board, hooks};
use idle_engine::mech::intent::Command;
use idle_engine::mech::routes;
use idle_engine::mech::script;
use idle_engine::mech::state::{Trace, WaitKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const T0: i64 = 1_700_000_000;

/// Device name of walkthrough games (it only goes into the save).
const DEVICE: &str = "walk";

/// Milestones, in the order chapter one reaches them (`script` entries and a few of the
/// player's own steps).
pub const MILESTONES: [&str; 42] = [
    "first_dispatch",
    "first_win",
    "first_claim",
    "scrapyard",
    "clinic",
    "low_hp",
    "first_heal",
    "first_short",
    "dispatch_office",
    "office_founded",
    "residents",
    "striker",
    "striker_hired",
    "gate_stop",
    "gate_won",
    "first_reaction",
    "archive",
    "first_research",
    "first_pick",
    "research_office",
    "etched",
    "rusted",
    "second_reaction",
    "nest_won",
    "first_route",
    "gear",
    "first_equip",
    "west_scrap",
    "workshop",
    "formal",
    "medic",
    "medic_joined",
    "tide_warning",
    "guard_tier",
    "garrisoned",
    "tide_held",
    "marching",
    "glass_met",
    "heart_stop",
    "first_craft",
    "heart_tool",
    "heart_won",
];

/// The milestone that ends the walk: the map's ending.
pub const END: &str = "heart_won";

/// Where chapter three ends and chapter four starts: the first tide held.
pub const CH4_FROM: &str = "tide_held";

/// Where chapter three starts: chapter two's last fight.
pub const CH3_FROM: &str = "nest_won";

/// The chapters as the walk measures them: id (the `<ch>` of `tutorial.<ch>.idle`), the milestone
/// it starts at (the previous chapter's last fight; the first starts at 0) and the one that ends it.
pub const CHAPTERS: [(&str, Option<&str>, &str); 4] = [
    ("ch1", None, "gate_won"),
    ("ch2", Some("gate_won"), CH3_FROM),
    ("ch3", Some(CH3_FROM), CH4_FROM),
    ("ch4", Some(CH4_FROM), END),
];

/// Longest stretch with nothing to do inside one chapter (`from`..`to` of [`CHAPTERS`]): between two
/// moves, from the chapter's start to its first move and from its last move to its end (the wait
/// for the chapter's last fight or the tide counts too). `at` gives a milestone's moment, `moves`
/// the moments of the accepted commands in order. None when the chapter was not finished.
pub fn chapter_idle(
    at: impl Fn(&str) -> Option<i64>,
    moves: &[i64],
    from: Option<&str>,
    to: &str,
) -> Option<i64> {
    let a = match from {
        None => 0,
        Some(k) => at(k)?,
    };
    let b = at(to)?;
    let mut prev = a;
    let mut most = 0;
    for &t in moves.iter().filter(|t| **t > a && **t <= b) {
        most = most.max(t - prev);
        prev = t;
    }
    Some(most.max(b - prev))
}

/// The most a single game may sit idle in each chapter (`tutorial.<ch>.idle`): the `p90` upper
/// bound of that metric in `engine/eval/goals.json`, where the per-chapter bands live. A single
/// walk past it is a large regression (the band on the median is the gate in `eval review`).
pub fn idle_limits() -> BTreeMap<&'static str, i64> {
    let goals = crate::review::load(&crate::review::goals_path());
    CHAPTERS
        .iter()
        .map(|(ch, _, _)| {
            let id = format!("tutorial.{ch}.idle");
            let max = goals
                .iter()
                .filter_map(|g| g.checks.get(&id))
                .flatten()
                .find(|b| b.stat == "p90")
                .and_then(|b| b.max)
                .unwrap_or_else(|| panic!("goals.json: no p90 band with a max on {id}"));
            (*ch, max as i64)
        })
        .collect()
}

/// Chapter three's milestones (the `script` entries after the nest): the chapter's own share of
/// the walk is measured from `CH3_FROM` to `CH4_FROM`.
pub const CHAPTER3: [&str; 9] = [
    "west_scrap",
    "workshop",
    "formal",
    "medic",
    "medic_joined",
    "tide_warning",
    "guard_tier",
    "garrisoned",
    "tide_held",
];

/// Milestones that are the player's own first command of a kind: the command's kind
/// ([`kind`]: the name, a sortie split into going once and going round).
const BY_COMMAND: [(&str, &str); 9] = [
    ("first_dispatch", "sortie_once"),
    ("first_route", "sortie_loop"),
    ("first_pick", "pick_doctrine"),
    ("first_equip", "equip"),
    ("first_claim", "claim"),
    ("first_heal", "heal"),
    ("office_founded", "found_department"),
    ("striker_hired", "hire"),
    ("first_craft", "craft"),
];

/// A command's kind for [`BY_COMMAND`]: its name, with 出击 split into once and round.
fn kind(cmd: &Command) -> String {
    match cmd {
        Command::Sortie { repeat: false, .. } => "sortie_once".into(),
        Command::Sortie { repeat: true, .. } => "sortie_loop".into(),
        _ => idle_engine::client::textui::cmd_name(cmd),
    }
}

/// Milestones that are `script` entries of the map (the entry id is the milestone).
const BY_SCRIPT: [&str; 32] = [
    "first_reaction",
    "archive",
    "first_research",
    "research_office",
    "etched",
    "rusted",
    "gear",
    "second_reaction",
    "nest_won",
    "first_win",
    "scrapyard",
    "clinic",
    "low_hp",
    "dispatch_office",
    "residents",
    "striker",
    "gate_stop",
    "gate_won",
    "west_scrap",
    "workshop",
    "formal",
    "medic",
    "medic_joined",
    "tide_warning",
    "guard_tier",
    "garrisoned",
    "tide_held",
    "marching",
    "glass_met",
    "heart_stop",
    "heart_tool",
    "heart_won",
];

/// What a walkthrough measured.
#[derive(Clone, Debug, Default)]
pub struct Walk {
    /// Seconds from the start to each milestone reached.
    pub at: BTreeMap<&'static str, i64>,
    /// Commands accepted.
    pub commands: u32,
    /// Commands accepted, by name (`textui::cmd_name`).
    pub used: BTreeMap<String, u32>,
    /// The accepted commands, `t` in seconds from the start.
    pub journal: Vec<Entry>,
    /// Longest stretch (seconds) between two moves: nothing worth doing in between.
    pub longest_idle: i64,
    /// When that stretch ended (seconds from the start).
    pub idle_until: i64,
    /// Longest stretch with nothing to do in each finished chapter ([`chapter_idle`]), by id.
    pub chapter_idle: BTreeMap<&'static str, i64>,
    /// Claims made.
    pub claims: u32,
    /// Lowest HP share (percent) the vanguard came home with.
    pub lowest_hp_pct: i32,
    /// The fight number at which the squad first stopped (or was turned down) for lack of HP.
    pub first_short: Option<u32>,
    /// Fights fought (wins and losses).
    pub fights: u32,
    /// The lone vanguard, at full health, would lose the gate (checked at the start).
    pub lone_loses_gate: bool,
    /// Seconds played when the walk stopped (the chapter's end, or the limit).
    pub end: i64,
    /// This walk skips the guard buildings chapter three teaches (barricade and watchtower) and
    /// only garrisons someone: the tide must not be held that way ([`play_without_guard`]).
    pub skip_guard: bool,
    /// This walk takes the old scrapyard's plot (E9) as early as it can and builds something
    /// else on it before chapter three gives the scrapyard back ([`play_squatting`]).
    pub squat: bool,
    /// What the squatting walk built there.
    pub squatted: Option<String>,
    /// Tides lost before the walk stopped.
    pub tides_lost: i32,
    /// Every payoff felt (tier 1 and up, `engine/eval/payoff_classes.json`): seconds from the
    /// start and tier, in order.
    pub payoffs: Vec<(i64, u8)>,
}

impl Walk {
    fn mark(&mut self, k: &'static str, now: i64) {
        self.at.entry(k).or_insert(now);
    }

    /// The fight count and moment of the first stop for lack of HP, if this is it.
    fn short(&mut self, now: i64) {
        if self.first_short.is_none() {
            self.first_short = Some(self.fights + 1);
            self.mark("first_short", now);
        }
    }
}

/// Preferred order of tiles to fight and claim: the plots with a past first, then toward the
/// homes in the north-west and the gate.
const ORDER: [&str; 15] = [
    "J7", "I7", "K7", "I10", "G10", "H9", "G9", "F9", "F8", "H11", "H8", "F10", "E9", "E8", "E10",
];

/// Chapter three's ground (the west the nest opens): once the nest is won the bot fights and
/// claims only these, as its hints ask, and leaves the rest of the board alone.
const WEST_TILES: [&str; 7] = ["E9", "F9", "F8", "E8", "E10", "F10", "F11"];

/// Chapter four's ground (the glass source the first tide opens), the core last.
const NORTH_TILES: [&str; 6] = ["H6", "G6", "I6", "G5", "I5", "H5"];

fn west_only(e: &Engine) -> bool {
    script::fired(&e.state, "nest_won")
}

/// Ground the bot may fight and claim from chapter three on: the west, and the north once the
/// first tide is held (it is shut until then).
fn is_west(tile: u16) -> bool {
    WEST_TILES
        .iter()
        .chain(NORTH_TILES.iter())
        .any(|l| parse_label(l) == Some(tile))
}

/// The fights the squad goes for only once it would win them (a chapter's last fight), each with
/// the tile before it on the road and the script entry the bot waits for first (it follows the
/// hints: the gear before the nest), in the order the chapters reach them.
const WALLS: [(&str, &str, Option<&str>); 3] = [
    ("H7", "H8", None),
    ("K8", "K7", Some("etched")),
    ("H5", "H6", Some("heart_tool")),
];

fn rank(tile: u16) -> (usize, u16) {
    let pos = ORDER
        .iter()
        .position(|l| parse_label(l) == Some(tile))
        .unwrap_or(ORDER.len());
    (pos, tile)
}

fn try_cmd(e: &mut Engine, walk: &mut Walk, cmd: Command) -> bool {
    if !e.allows(&cmd) {
        return false;
    }
    let ok = e.command(&cmd).is_ok();
    if ok {
        walk.commands += 1;
        *walk
            .used
            .entry(idle_engine::client::textui::cmd_name(&cmd))
            .or_insert(0) += 1;
    }
    ok
}

/// During one decision time stands still. Successful commands bump the revision, so subsequent
/// choices only need a new player view after the board has actually changed.
fn current_view<'a>(e: &mut Engine, snapshot: &'a mut View) -> &'a View {
    if snapshot.revision != e.state.revision {
        *snapshot = e.view();
    }
    snapshot
}

/// One look at the board: do everything that is worth doing now. Returns whether anything was.
fn act(e: &mut Engine, walk: &mut Walk, now: i64) -> bool {
    let mut did = false;
    let mut snapshot = e.view();
    let sq = snapshot.squads[0].id;
    if walk.squat {
        did |= squat(e, &mut snapshot, walk);
    }
    // Claims, cheapest path first, as long as the price is covered.
    let west = west_only(e);
    let mut claimable: Vec<u16> = snapshot
        .tiles
        .iter()
        .filter(|t| t.claimable && (!west || is_west(t.i)))
        .map(|t| t.i)
        .collect();
    claimable.sort_by_key(|t| rank(*t));
    for tile in claimable {
        let price = idle_engine::mech::cost::claim_price_at(&e.state, tile);
        if !e.state.cycle.resources.covers(&price) {
            break;
        }
        if try_cmd(
            e,
            walk,
            Command::Claim {
                tile,
                garrison: None,
            },
        ) {
            walk.claims += 1;
            did = true;
        }
    }
    // A candidate the player can take.
    let v = current_view(e, &mut snapshot);
    for c in v.candidates.iter() {
        if c.cost <= v.resources[idle_engine::data::Res::with(idle_engine::data::ResRole::Currency)]
            && try_cmd(e, walk, Command::Hire { candidate: c.id })
        {
            did = true;
        }
    }
    // Departments.
    for d in current_view(e, &mut snapshot)
        .departments
        .iter()
        .filter(|d| d.can_found)
    {
        let id = d.id.clone();
        if try_cmd(e, walk, Command::FoundDepartment { department: id }) {
            did = true;
        }
    }
    // The 用药线, once it opens.
    let v = current_view(e, &mut snapshot);
    if v.med_line.is_open() && !v.med_line.on {
        let (b, r) = (v.med_line.below_pct, v.med_line.reserve);
        did |= try_cmd(
            e,
            walk,
            Command::SetMedLine {
                on: true,
                below_pct: b,
                reserve: r,
            },
        );
    }
    // Heal whoever is home and below two thirds, as far as the medicine goes; not between the
    // etcher and the nest (the hint asks to carry the erosion into the nest).
    let v = current_view(e, &mut snapshot);
    let carry = script::fired(&e.state, "etched") && !script::fired(&e.state, "nest_won");
    if v.shows(System::Medicine)
        && !carry
        && v.resources[idle_engine::data::Res::with(idle_engine::data::ResRole::Healing)] > 0
    {
        for o in &v.operatives {
            let h = &o.health;
            let hurt = h.down || h.hp * 3 < h.max * 2;
            // Worth a click: it heals fully, or at least a third of the way.
            let worth = |x: &idle_engine::client::view::HealView| {
                x.reach > h.hp
                    && (x.full
                        <= v.resources
                            [idle_engine::data::Res::with(idle_engine::data::ResRole::Healing)]
                        || v.resources
                            [idle_engine::data::Res::with(idle_engine::data::ResRole::Healing)]
                            * 3
                            >= x.full)
            };
            if hurt
                && h.heal.as_ref().is_some_and(worth)
                && try_cmd(e, walk, Command::Heal { op: o.id, hp: None })
            {
                did = true;
            }
        }
    }
    // Chapter three: the city (rearranging, the district, policy, levels, the first tide).
    if script::fired(&e.state, "nest_won") {
        did |= city(e, &mut snapshot, walk);
    }
    // A second scrapyard once there are hands for it, on a home that leaves everyone a roof
    // (chapters one and two; chapter three builds what its hints ask for).
    let v = current_view(e, &mut snapshot);
    let early = !script::fired(&e.state, "nest_won");
    if let Some(f) = v
        .facilities
        .iter()
        .find(|f| early && f.id != "clinic" && f.affordable && f.visible)
    {
        let cap = idle_engine::data::balance().housing_capacity;
        let spot = v
            .tiles
            .iter()
            .filter(|t| t.owned && t.usage_id() == "housing")
            .find(|t| {
                v.districts.iter().any(|d| {
                    Some(d.id) == t.district
                        && d.population - d.employed >= f.jobs / 2
                        && d.housing - cap >= d.population
                })
            })
            .map(|t| t.i);
        if let Some(tile) = spot {
            let id = f.id.clone();
            did |= try_cmd(
                e,
                walk,
                Command::Build {
                    tile,
                    facility: Some(id),
                },
            );
        }
    }
    // Research: pay for a draw when the intel covers it, keep the first of the three.
    let v = current_view(e, &mut snapshot);
    if v.research.is_open() {
        let r = &*v.research;
        if let Some(d) = r.offers.first() {
            let doctrine = d.id.clone();
            did |= try_cmd(e, walk, Command::PickDoctrine { doctrine });
        } else if r.affordable && r.left > 0 {
            did |= try_cmd(e, walk, Command::Research);
        }
    }
    // Chapter four: the tool against the core's shield, made at the workshop once the squad has
    // stopped in front of it, and put on the squad's fastest hand (the one who strikes first).
    did |= glass(e, &mut snapshot, walk);
    // Equipment: what lies in the stash goes on the last operative without any.
    let v = current_view(e, &mut snapshot);
    if let Some(item) = v.inventory.first().filter(|_| v.inventory.is_open()) {
        if let Some(o) = v.operatives.iter().rev().find(|o| o.equipment.is_none()) {
            let (op, item) = (o.id, Some(item.id.clone()));
            did |= try_cmd(e, walk, Command::Equip { op, item });
        }
    }
    // After the nest the hint names a route past the clinic (it clears what stays on the crew).
    // The bot takes the shortest way over its own ground from a medical building to a fight it
    // would win, as a standing route (循环出击); once it has served (the gear came), it calls the
    // squad home (召回) and goes on one trip at a time.
    let v = current_view(e, &mut snapshot);
    if script::fired(&e.state, "nest_won") && !script::fired(&e.state, "gear") {
        if let Some(route) = clinic_route(e, &mut snapshot, sq) {
            did |= try_cmd(
                e,
                walk,
                Command::Sortie {
                    squad: sq,
                    anchors: route,
                    repeat: true,
                },
            );
        }
    } else if script::fired(&e.state, "gear")
        && v.squads[0].loop_route.len() + v.squads[0].route.len() > 0
        && !v.squads[0].once
    {
        did |= try_cmd(e, walk, Command::Recall { squad: sq });
    }
    // 出击一趟: to the wall once the squad would get through the road to it in one go, else to
    // the next tile to win by `ORDER` (the way there filled in by the engine). One at a time:
    // the next when the squad is home.
    let v = current_view(e, &mut snapshot);
    if v.squads[0].running.is_some() || v.squads[0].once {
        return did;
    }
    let mut wall = None;
    for (w, before, wait) in WALLS {
        let (w, before) = (parse_label(w).unwrap(), parse_label(before).unwrap());
        if wait.is_some_and(|id| !script::fired(&e.state, id)) {
            break;
        }
        if !v.tiles[w as usize].revealed || v.tiles[w as usize].enemies.is_empty() {
            continue;
        }
        if routes::cleared(&e.state.cycle, w) {
            // Won already: the next wall.
            continue;
        }
        let road = e.preview_sortie(sq, &[before, w], false);
        if road.ok && road.stopped.is_none() && road.wait.is_none() {
            wall = Some(vec![before, w]);
        } else if road.ok && road.wait.is_none() && arrange_for(e, walk, sq, &[before, w]) {
            // Changing places turned the preview: go next look, with the new lineup.
            return true;
        }
        break;
    }
    // Chapter four: go for the core once the way to it is ours, to see why the squad stops
    // there (the stop is what the hints answer).
    let core = parse_label("H5").unwrap();
    let to_core = script::fired(&e.state, CH4_FROM)
        && !script::fired(&e.state, "heart_stop")
        && routes::cleared(&e.state.cycle, parse_label("H6").unwrap())
        && v.tiles[core as usize].revealed;
    let anchors = match wall {
        Some(w) => Some(w),
        None if to_core => Some(vec![core]),
        None => frontier(e, &mut snapshot, walk, now).map(|t| vec![t]),
    };
    if let Some(anchors) = anchors {
        did |= try_cmd(
            e,
            walk,
            Command::Sortie {
                squad: sq,
                anchors,
                repeat: false,
            },
        );
    }
    did
}

/// 摆位置 in front of a wall, as the gate's hint asks: try each member in the other row of their
/// column (on a copy of the game, as a player tries it in the planner), with whoever is hurt
/// healed first, and make the first move that lets the squad through `anchors` (healing for it
/// if that was part of it).
fn arrange_for(e: &mut Engine, walk: &mut Walk, sq: u32, anchors: &[u16]) -> bool {
    let save = e.save();
    let heals: Vec<Command> = e
        .view()
        .operatives
        .iter()
        .filter(|o| o.health.hp < o.health.max)
        .map(|o| Command::Heal { op: o.id, hp: None })
        .collect();
    let spots = routes::next_spots(&e.state, sq);
    for s in &spots {
        let cmd = Command::Arrange {
            squad: sq,
            op: s.op,
            slot: s.slot ^ 1,
        };
        for heal in [false, true] {
            let Ok(mut trial) = Engine::load(&save) else {
                return false;
            };
            if heal {
                for h in &heals {
                    let _ = trial.command(h);
                }
            }
            if trial.command(&cmd).is_err() {
                continue;
            }
            let p = trial.preview_sortie(sq, anchors, false);
            if p.ok && p.stopped.is_none() {
                if heal {
                    for h in &heals {
                        try_cmd(e, walk, h.clone());
                    }
                }
                return try_cmd(e, walk, cmd);
            }
        }
    }
    false
}

/// The item chapter four makes against the core's shield.
const BREAKER: &str = "shield_breaker";

/// Chapter four, as its hints ask: once the squad stopped in front of the core, make the shield
/// breaker at the workshop and give it to the member who gets the squad through the core in the
/// preview (the fastest first: the one who strikes first breaks the shield; the preview is free
/// to try on a copy of the game, as a player tries it in the planner).
fn glass(e: &mut Engine, snapshot: &mut View, walk: &mut Walk) -> bool {
    if !script::fired(&e.state, "heart_stop") {
        return false;
    }
    let mut did = false;
    let v = current_view(e, snapshot);
    let have = v.inventory.iter().any(|x| x.id == BREAKER)
        || v.operatives
            .iter()
            .any(|o| o.equipment.as_ref().is_some_and(|x| x.id == BREAKER));
    if !have
        && v.crafts
            .recipes
            .iter()
            .any(|r| r.item.id == BREAKER && r.affordable)
    {
        did |= try_cmd(
            e,
            walk,
            Command::Craft {
                item: BREAKER.into(),
            },
        );
    }
    let v = current_view(e, snapshot);
    if !v.inventory.iter().any(|x| x.id == BREAKER) {
        return did;
    }
    let sq = v.squads[0].id;
    let squad: Vec<u32> = v.squads[0].members.clone();
    let mut by_speed: Vec<(i32, u32)> = v
        .operatives
        .iter()
        .filter(|o| squad.contains(&o.id))
        .map(|o| (o.derived.spd, o.id))
        .collect();
    by_speed.sort_by_key(|(spd, id)| (std::cmp::Reverse(*spd), *id));
    let core = parse_label("H5").unwrap();
    let wins = |op: u32| {
        let mut trial = Engine::from_state(e.state.clone());
        trial
            .command(&Command::Equip {
                op,
                item: Some(BREAKER.into()),
            })
            .is_ok()
            && {
                let p = trial.preview_sortie(sq, &[core], false);
                p.ok && p.stopped.is_none()
            }
    };
    let op = by_speed
        .iter()
        .map(|(_, id)| *id)
        .find(|id| wins(*id))
        .or(by_speed.first().map(|(_, id)| *id));
    if let Some(op) = op {
        did |= try_cmd(
            e,
            walk,
            Command::Equip {
                op,
                item: Some(BREAKER.into()),
            },
        );
    }
    did
}

/// A tile by its label.
fn at(label: &str) -> u16 {
    parse_label(label).unwrap()
}

/// A build if that building is open and paid for.
fn build(e: &mut Engine, snapshot: &mut View, walk: &mut Walk, tile: u16, facility: &str) -> bool {
    let v = current_view(e, snapshot);
    let open = v
        .facilities
        .iter()
        .any(|f| f.id == facility && f.visible && f.affordable);
    open && try_cmd(
        e,
        walk,
        Command::Build {
            tile,
            facility: Some(facility.to_string()),
        },
    )
}

/// The guard building chapter three puts next to the tide's tile, and later marches with the squad.
const TOWER: &str = "watchtower";

/// Chapter three's last beat as its hint asks: once the tide is held, a carriage made at the
/// workshop goes on the tower and the tower stands in the squad in place of its last member.
/// It stays in the squad through chapter four (D2: it marks the foes as each fight opens).
fn march_tower(e: &mut Engine, snapshot: &mut View, walk: &mut Walk) -> bool {
    let mut did = false;
    if !script::fired(&e.state, "tide_held") {
        return false;
    }
    let sq = current_view(e, snapshot).squads[0].id;
    // Once it has marched (it leaves its tile while it is out), the member steps back in.
    // Once it has marched it stays: chapter four takes it north (its opening mark on the foes).
    if script::fired(&e.state, "marching") {
        return false;
    }
    let at = {
        let v = current_view(e, snapshot);
        v.tiles
            .iter()
            .find(|t| t.owned && t.usage_id() == TOWER)
            .map(|t| t.i)
    };
    let Some(tower) = at
        .and_then(|t| e.state.cycle.building_entity(t))
        .map(|o| o.id.0)
    else {
        return false;
    };
    let marches = at
        .and_then(|t| e.state.cycle.building_entity(t))
        .is_some_and(|o| e.state.cycle.marches(o));
    if !marches {
        let v = current_view(e, snapshot);
        let item = "carriage".to_string();
        if v.inventory.iter().any(|x| x.id == item) {
            did |= try_cmd(
                e,
                walk,
                Command::Equip {
                    op: tower,
                    item: Some(item),
                },
            );
        } else {
            did |= try_cmd(e, walk, Command::Craft { item: item.clone() });
            if v.inventory.is_open()
                && current_view(e, snapshot)
                    .inventory
                    .iter()
                    .any(|x| x.id == item)
            {
                did |= try_cmd(
                    e,
                    walk,
                    Command::Equip {
                        op: tower,
                        item: Some(item),
                    },
                );
            }
        }
        return did;
    }
    let v = current_view(e, snapshot);
    if v.squads[0].running.is_some() || v.squads[0].once {
        return did;
    }
    if let Some(last) = e.state.cycle.spots(sq).last().copied() {
        if try_cmd(
            e,
            walk,
            Command::Arrange {
                squad: sq,
                op: tower,
                slot: last.slot,
            },
        ) {
            did = true;
        }
    }
    did
}

/// A player's own idea for the old scrapyard's plot: as soon as chapter three hands it over
/// with the scrapyard on it, build the first other building there is over the scrapyard (not
/// the workshop the chapter asks for next).
fn squat(e: &mut Engine, snapshot: &mut View, walk: &mut Walk) -> bool {
    if walk.squatted.is_some() || !script::fired(&e.state, "west_scrap") {
        return false;
    }
    let tile = at(WEST);
    let v = current_view(e, snapshot);
    let other = v
        .facilities
        .iter()
        .find(|f| {
            ![v.tiles[tile as usize].usage_id(), "workshop"].contains(&f.id.as_str())
                && f.visible
                && f.affordable
        })
        .map(|f| f.id.clone());
    let Some(f) = other else { return false };
    let ok = build(e, snapshot, walk, tile, &f);
    if ok {
        walk.squatted = Some(f);
    }
    ok
}

/// The district of the west (the plot that used to be a scrapyard).
const WEST: &str = "E9";

/// Chapter three, step by step as its hints ask: a workshop next to the scrapyard the script put
/// back on its old plot, the west made a formal district, the clinic back on the old hospital,
/// the medic hired (the candidate loop does it), then a barricade on the tile the tide comes
/// for, a watchtower on another home of that district and whoever is on the bench stationed on
/// that tile; once the tide is held, a carriage on the tower and the tower into the squad.
fn city(e: &mut Engine, snapshot: &mut View, walk: &mut Walk) -> bool {
    let mut did = false;
    let west = current_view(e, snapshot).tiles[at(WEST) as usize].district;
    // The workshop on a home of ours next to a scrapyard, not the old homes (people live there).
    if script::fired(&e.state, "west_scrap") && !script::fired(&e.state, "workshop") {
        let v = current_view(e, snapshot);
        let spot = v
            .tiles
            .iter()
            .filter(|x| {
                x.owned && !x.alert && x.usage_id() == hooks::HOUSING && x.former_id().is_none()
            })
            .filter(|x| {
                board::neighbors(x.i).any(|n| v.tiles[n as usize].usage_id() == "scrapyard")
            })
            .min_by_key(|x| x.i)
            .map(|x| x.i);
        if let Some(tile) = spot {
            did |= build(e, snapshot, walk, tile, "workshop");
        }
    }
    // 立区: the west.
    if script::fired(&e.state, "workshop") {
        let v = current_view(e, snapshot);
        if let Some(d) = west.filter(|d| v.districts.iter().any(|x| x.id == *d && !x.formal)) {
            did |= try_cmd(
                e,
                walk,
                Command::SetFormal {
                    district: d,
                    on: true,
                },
            );
        }
    }
    // The clinic back on the old hospital.
    if script::fired(&e.state, "formal") {
        let v = current_view(e, snapshot);
        let spot = v
            .tiles
            .iter()
            .find(|x| x.owned && x.former_id() == Some("clinic") && x.usage_id() == hooks::HOUSING)
            .map(|x| x.i);
        if let Some(tile) = spot {
            did |= build(e, snapshot, walk, tile, "clinic");
        }
    }
    did |= march_tower(e, snapshot, walk);
    // The tide: a barricade on the tile it comes for, a watchtower on another home of that
    // district (not the old homes: residents live there), whoever is on the bench on that tile.
    if script::fired(&e.state, "tide_warning") {
        let v = current_view(e, snapshot);
        if let Some(target) = v.tide.first().map(|x| x.tile) {
            if !walk.skip_guard && v.tiles[target as usize].usage_id() == hooks::HOUSING {
                did |= build(e, snapshot, walk, target, TOWER);
            }
            let v = current_view(e, snapshot);
            let d = v.tiles[target as usize].district;
            let guarded = v
                .tiles
                .iter()
                .any(|x| x.district == d && x.usage_id() == "barricade");
            let spot = v
                .tiles
                .iter()
                .filter(|x| x.owned && x.district == d && x.usage_id() == hooks::HOUSING)
                .find(|x| x.former_id() != Some(hooks::HOUSING))
                .map(|x| x.i);
            if let (false, Some(tile), false) = (guarded, spot, walk.skip_guard) {
                did |= build(e, snapshot, walk, tile, "barricade");
            }
            let v = current_view(e, snapshot);
            let squad: Vec<u32> = v
                .squads
                .iter()
                .flat_map(|s| s.members.iter().copied())
                .collect();
            let free = v.tiles[target as usize].garrison.is_none();
            if let Some(op) = v
                .operatives
                .iter()
                .find(|o| free && !squad.contains(&o.id))
                .map(|o| o.id)
            {
                did |= try_cmd(
                    e,
                    walk,
                    Command::Garrison {
                        op,
                        tile: Some(target),
                    },
                );
            }
        }
    }
    did
}

/// A route from a medical building of ours over our own ground to a fight next to it that the
/// squad would win, the shortest first.
fn clinic_route(e: &mut Engine, snapshot: &mut View, sq: u32) -> Option<Vec<u16>> {
    let v = current_view(e, snapshot);
    let owned = |i: u16| v.tiles[i as usize].owned && !v.tiles[i as usize].alert;
    let medical: Vec<u16> = v
        .tiles
        .iter()
        .filter(|t| t.owned && idle_engine::mech::medic::route_heal(&e.state.cycle, t.i).is_some())
        .map(|t| t.i)
        .collect();
    let mut ways: Vec<Vec<u16>> = Vec::new();
    for m in medical {
        // Breadth first over our ground; every fight next to a tile reached is a way.
        let mut prev: BTreeMap<u16, u16> = BTreeMap::new();
        let mut seen = vec![m];
        let mut k = 0;
        while k < seen.len() {
            let at = seen[k];
            k += 1;
            for n in board::neighbors(at) {
                let t = &v.tiles[n as usize];
                if owned(n) {
                    if !seen.contains(&n) {
                        prev.insert(n, at);
                        seen.push(n);
                    }
                } else if t.revealed && !t.claimable && !t.enemies.is_empty() {
                    let mut way = vec![n, at];
                    let mut x = at;
                    while let Some(&p) = prev.get(&x) {
                        way.push(p);
                        x = p;
                    }
                    way.reverse();
                    ways.push(way);
                }
            }
        }
    }
    ways.sort_by_key(|w| w.len());
    ways.into_iter().find(|w| {
        let p = e.preview_sortie(sq, w, true);
        p.ok && p.stopped.is_none()
            && p.outcome == Some(idle_engine::mech::battle::report::Outcome::Victory)
    })
}

/// The next tile to push toward (not the gate), by `ORDER`: an `ORDER` tile anywhere on the way,
/// any other only next to the territory, and only when the squad would set out for it now.
fn frontier(e: &mut Engine, snapshot: &mut View, walk: &mut Walk, now: i64) -> Option<u16> {
    let v = current_view(e, snapshot);
    let sq = v.squads[0].id;
    let west = west_only(e);
    let mut targets: Vec<u16> = v
        .tiles
        .iter()
        .filter(|t| {
            (!west || is_west(t.i))
                && t.revealed
                && !t.owned
                && !t.claimable
                && !t.enemies.is_empty()
                && !WALLS.iter().any(|(w, _, _)| parse_label(w) == Some(t.i))
                && (rank(t.i).0 < ORDER.len()
                    || board::neighbors(t.i).any(|n| v.tiles[n as usize].owned))
        })
        .map(|t| t.i)
        .collect();
    targets.sort_by_key(|t| rank(*t));
    for tile in targets {
        let p = e.preview_sortie(sq, &[tile], false);
        if !p.ok {
            continue;
        }
        let hurt = p.wait.as_ref().is_some_and(|w| w.kind == WaitKind::Hurt);
        if (p.stopped.is_some() && p.low_hp) || hurt {
            walk.short(now);
        }
        if p.stopped.is_some() || p.wait.is_some() {
            continue;
        }
        return Some(tile);
    }
    None
}

/// Plays chapter one on `seed`, looking every `think` seconds, for at most `limit` seconds.
pub fn play(seed: u64, think: i64, limit: i64) -> Walk {
    play_at(seed, think, limit, T0).0
}

/// [`play`] with the game starting at `start` (unix seconds), also returning the game where the
/// walk stopped. A multi-cycle run (`eval run --start tutorial`) plays the tutorial before `T0`,
/// so that the random map after it starts at `T0` like every other measured game.
pub fn play_at(seed: u64, think: i64, limit: i64, start: i64) -> (Walk, Engine) {
    play_with(seed, think, limit, start, Walk::default())
}

/// [`play`] without the guard buildings of chapter three: everything else as taught, the
/// garrison included. The tide is meant to be lost that way (the chapter teaches the guard).
pub fn play_without_guard(seed: u64, think: i64, limit: i64) -> Walk {
    let walk = Walk {
        skip_guard: true,
        ..Default::default()
    };
    play_with(seed, think, limit, T0, walk).0
}

/// The walk of a player who built something else on the old scrapyard's plot first.
pub fn play_squatting(seed: u64, think: i64, limit: i64) -> Walk {
    let walk = Walk {
        squat: true,
        ..Default::default()
    };
    play_with(seed, think, limit, T0, walk).0
}

/// [`play`] on fixed map `map` (the home map plays the tutorial's script: `MapDef::follows`).
pub fn play_on(map: &str, seed: u64, think: i64, limit: i64) -> (Walk, Engine) {
    play_map(map, seed, think, limit, T0, Walk::default())
}

/// `play_on` starting at `start` instead of `T0` (`home::play` ends the opening by `T0`).
pub fn play_on_at(map: &str, seed: u64, think: i64, limit: i64, start: i64) -> (Walk, Engine) {
    play_map(map, seed, think, limit, start, Walk::default())
}

fn play_with(seed: u64, think: i64, limit: i64, start: i64, walk: Walk) -> (Walk, Engine) {
    let map = &idle_engine::data::start::start().home_map;
    play_map(map, seed, think, limit, start, walk)
}

fn play_map(
    map: &str,
    seed: u64,
    think: i64,
    limit: i64,
    start: i64,
    walk: Walk,
) -> (Walk, Engine) {
    let mut e = Engine::new_map(seed, start, DEVICE, map).expect("fixed map");
    e.state.trace = Some(Vec::new());
    let mut walk = Walk {
        lowest_hp_pct: 100,
        ..walk
    };
    let gate = parse_label("H7").unwrap();
    {
        let s = &e.state;
        let team: Vec<_> = s
            .cycle
            .operatives()
            .map(|o| idle_engine::mech::unit::spec(&s.cycle, o))
            .collect();
        let input = idle_engine::mech::routes::route_battle(s, &team, gate, false);
        walk.lone_loses_gate = !idle_engine::mech::battle::simulate(&input).won();
    }
    let mut last_act = 0;
    let mut seen_trips = 0;
    let think = think.max(1);
    let mut t = 0;
    while t <= limit {
        let now = t;
        let acted = act(&mut e, &mut walk, now);
        note(&e, &mut walk, now);
        if acted {
            // The wait before this move: the player had nothing to do.
            if now - last_act > walk.longest_idle {
                walk.longest_idle = now - last_act;
                walk.idle_until = now;
            }
            last_act = now;
        }
        t += think;
        e.advance(start + t);
        // Trips back: fights, health, a stop for lack of HP.
        let sq = e.state.cycle.squads().next().unwrap();
        if sq.trips > seen_trips {
            seen_trips = sq.trips;
            let stop_hp = sq.last.as_ref().is_some_and(|l| l.stop_hp);
            walk.fights += sq.last.as_ref().map_or(0, |l| l.results.len() as u32);
            if stop_hp {
                walk.short(t);
            }
            for o in e.state.cycle.operatives() {
                if let Some(h) = idle_engine::mech::medic::health(&e.state, o.id.0) {
                    walk.lowest_hp_pct = walk.lowest_hp_pct.min(h.hp * 100 / h.max.max(1));
                }
            }
        }
        note(&e, &mut walk, t);
        if walk.at.contains_key(END) {
            break;
        }
    }
    walk.end = t.min(limit);
    walk.tides_lost = e.state.cycle.stats.surges_lost;
    let trace = e.state.trace.take().unwrap_or_default();
    walk.payoffs = trace
        .iter()
        .filter_map(|x| match x {
            Trace::Event { t, kind, key, .. } => {
                let tier = crate::payoff::tier(*kind, key);
                (tier > 0).then_some((t - start, tier))
            }
            _ => None,
        })
        .collect();
    walk.journal = trace
        .into_iter()
        .filter_map(|x| match x {
            Trace::Command { t, cmd } => Some(Entry { t: t - start, cmd }),
            _ => None,
        })
        .collect();
    for (k, name) in BY_COMMAND {
        if let Some(x) = walk.journal.iter().find(|x| kind(&x.cmd) == name) {
            walk.at.insert(k, x.t);
        }
    }
    let moves: Vec<i64> = walk.journal.iter().map(|x| x.t).collect();
    for (ch, from, to) in CHAPTERS {
        if let Some(idle) = chapter_idle(|k| walk.at.get(k).copied(), &moves, from, to) {
            walk.chapter_idle.insert(ch, idle);
        }
    }
    if std::env::var("WALK_LOG").is_ok_and(|x| x == seed.to_string()) {
        log(&mut e, &walk, start);
    }
    (walk, e)
}

/// `WALK_LOG=<seed>`: that seed's commands, events and final board.
fn log(e: &mut Engine, walk: &Walk, start: i64) {
    for x in &walk.journal {
        println!(
            "  cmd {:>5} {}",
            x.t,
            serde_json::to_string(&x.cmd).unwrap()
        );
    }
    for ev in &e.state.events {
        println!(
            "    {:>5} {}",
            ev.t - start,
            idle_engine::client::view::event_view(ev).text
        );
    }
    let now = e.state.time;
    println!(
        "{}",
        idle_engine::client::textui::board(e, now - 1, &Default::default())
    );
}

/// Scripted milestones reached by now.
fn note(e: &Engine, walk: &mut Walk, t: i64) {
    for id in BY_SCRIPT {
        if script::fired(&e.state, id) {
            walk.mark(id, t);
        }
    }
}

/// `eval tutorial [--think N] [--seeds K]`: one line per milestone and seed.
pub fn print(think: i64, seeds: u64) {
    let walks: Vec<Walk> = (0..seeds).map(|s| play(s, think, 3600)).collect();
    println!("tutorial walkthrough, think {think} s, {seeds} seeds (seconds from the start)");
    for m in MILESTONES {
        let row: Vec<String> = walks
            .iter()
            .map(|w| w.at.get(m).map_or("-".into(), |t| t.to_string()))
            .collect();
        println!("  {m:<16} {}", row.join(" "));
    }
    let col = |f: &dyn Fn(&Walk) -> String| walks.iter().map(f).collect::<Vec<_>>().join(" ");
    println!("  {:<16} {}", "commands", col(&|w| w.commands.to_string()));
    println!("  {:<16} {}", "claims", col(&|w| w.claims.to_string()));
    println!("  {:<16} {}", "fights", col(&|w| w.fights.to_string()));
    println!(
        "  {:<16} {}",
        "short_fight",
        col(&|w| w.first_short.map_or("-".into(), |n| n.to_string()))
    );
    println!(
        "  {:<16} {}",
        "longest_idle",
        col(&|w| format!("{}@{}", w.longest_idle, w.idle_until))
    );
    println!("  {:<16} {}", "ch3 s/cmd/idle", col(&|w| ch_line(w, "ch3")));
    println!("  {:<16} {}", "ch4 s/cmd/idle", col(&|w| ch_line(w, "ch4")));
    println!(
        "  {:<16} {}",
        "idle ch1/2/3/4",
        col(&|w| {
            CHAPTERS
                .iter()
                .map(|(ch, _, _)| w.chapter_idle.get(ch).map_or("-".into(), |x| x.to_string()))
                .collect::<Vec<_>>()
                .join("/")
        })
    );
    println!(
        "  {:<16} {}",
        "lowest_hp_pct",
        col(&|w| w.lowest_hp_pct.to_string())
    );
    println!(
        "  {:<16} {}",
        "lone_loses_gate",
        col(&|w| w.lone_loses_gate.to_string())
    );
}

/// The walkthrough as metrics (`engine/eval/metrics.json`, `tutorial.*`).
pub fn metrics(w: &Walk) -> BTreeMap<String, Option<f64>> {
    let mut m = BTreeMap::new();
    for k in MILESTONES {
        m.insert(format!("tutorial.secs.{k}"), w.at.get(k).map(|t| *t as f64));
    }
    m.insert("tutorial.commands".into(), Some(w.commands as f64));
    m.insert("tutorial.longest_idle".into(), Some(w.longest_idle as f64));
    m.insert(
        "tutorial.first_short".into(),
        w.first_short.map(|n| n as f64),
    );
    // Each chapter on its own: how long, how many commands (the longest wait, the tide's too, is
    // the chapter's idle below), how many payoffs a minute, and the biggest one at its end.
    for (ch, from, to) in CHAPTERS {
        let a = match from {
            None => Some(0),
            Some(k) => w.at.get(k).copied(),
        };
        let b = w.at.get(to).copied();
        let span = a.zip(b);
        let felt = |a: i64, b: i64| w.payoffs.iter().filter(move |(t, _)| *t > a && *t <= b);
        m.insert(
            format!("tutorial.{ch}.payoff_per_min"),
            span.filter(|(a, b)| b > a)
                .map(|(a, b)| felt(a, b).count() as f64 * 60.0 / (b - a) as f64),
        );
        // The chapter's end: what was felt within the step that ended it.
        m.insert(
            format!("tutorial.{ch}.end_tier"),
            b.map(|b| {
                w.payoffs
                    .iter()
                    .filter(|(t, _)| *t == b)
                    .map(|(_, k)| *k)
                    .max()
                    .unwrap_or(0) as f64
            }),
        );
        m.insert(
            format!("tutorial.{ch}.secs"),
            span.map(|(a, b)| (b - a) as f64),
        );
        m.insert(
            format!("tutorial.{ch}.commands"),
            span.map(|(a, b)| w.journal.iter().filter(|x| x.t >= a && x.t <= b).count() as f64),
        );
    }
    // Each chapter's longest wait (its band is in goals.json, per chapter).
    for (ch, _, _) in CHAPTERS {
        m.insert(
            format!("tutorial.{ch}.idle"),
            w.chapter_idle.get(ch).map(|x| *x as f64),
        );
    }
    m
}

/// A chapter's own readings (three or four), for `eval tutorial`: seconds, commands, longest
/// wait.
fn ch_line(w: &Walk, ch: &str) -> String {
    let m = metrics(w);
    let f = |k: String| m[&k].map_or("-".into(), |x| format!("{x}"));
    format!(
        "{}/{}/{}",
        f(format!("tutorial.{ch}.secs")),
        f(format!("tutorial.{ch}.commands")),
        f(format!("tutorial.{ch}.idle"))
    )
}

// ---------------------------------------------------------------------------
// The standard walkthrough (标准走法)

/// `engine/eval/tutorial_walk.json`.
pub fn standard_path() -> String {
    crate::data("tutorial_walk.json")
}

/// The standard walkthrough of chapter one: a recorded bot game, replayed in `cargo test`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Standard {
    #[serde(rename = "_doc")]
    pub doc: String,
    /// The game: `Engine::new_map(seed, T0, …, "tutorial")`.
    pub seed: u64,
    /// The recording looked at the board every `think` seconds; the replay advances the clock
    /// on the same grid (squads that are idle start when the clock is advanced, so the grid is
    /// part of the game).
    pub think: i64,
    /// Seconds played: the chapter is over by then.
    pub end: i64,
    /// The window (seconds from the start, inclusive) each milestone must land in. Re-recording
    /// keeps these; widen or move them by hand when chapter one is changed on purpose.
    pub windows: BTreeMap<String, [i64; 2]>,
    /// When the recording reached each milestone.
    pub recorded: BTreeMap<String, i64>,
    /// The accepted commands, `t` in seconds from the start (always on the `think` grid).
    pub commands: Vec<Entry>,
}

/// Where the standard walkthrough left the game: the milestones reached and when.
pub struct Replayed {
    pub at: BTreeMap<String, i64>,
    /// Hints whose promise (`ScriptEntry::promise`) did not hold when the hint came up: the
    /// entry, the moment and what fell short ([`keep_promises`]).
    pub broken: Vec<String>,
    /// The promising hints checked (they came up).
    pub promised: std::collections::BTreeSet<String>,
    pub ended: Option<i64>,
    /// Longest stretch with nothing to do in each finished chapter ([`chapter_idle`]).
    pub idle: BTreeMap<&'static str, i64>,
}

/// Reads the standard walkthrough.
pub fn load_standard() -> Standard {
    let p = standard_path();
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{p}: {e}"))
}

/// The seed and `think` of the standard walkthrough on file, else the defaults a first recording
/// uses (seed 0, a look every 5 seconds: a player who reads before each move).
pub fn load_standard_or_default() -> (u64, i64) {
    std::fs::read_to_string(standard_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Standard>(&t).ok())
        .map_or((0, 5), |s| (s.seed, s.think))
}

/// Plays the standard walkthrough back: each command at its moment, the clock advanced on the
/// recording's grid. Err names the first command the game refused.
pub fn replay_standard(s: &Standard) -> Result<Replayed, String> {
    let mut e = Engine::new_map(
        s.seed,
        T0,
        DEVICE,
        &idle_engine::data::start::start().home_map,
    )?;
    let think = s.think.max(1);
    let mut at: BTreeMap<String, i64> = BTreeMap::new();
    let mut promised = std::collections::BTreeSet::new();
    let mut broken = Vec::new();
    let mut next = 0;
    let mut t = 0;
    let note = |e: &Engine, at: &mut BTreeMap<String, i64>, t: i64| {
        for id in BY_SCRIPT {
            if script::fired(&e.state, id) {
                at.entry(id.to_string()).or_insert(t);
            }
        }
    };
    while t <= s.end {
        while let Some(x) = s.commands.get(next) {
            if x.t > t {
                break;
            }
            if x.t < t {
                return Err(format!(
                    "command {} (t={} s) is off the {think}-second grid",
                    next + 1,
                    x.t
                ));
            }
            let name = kind(&x.cmd);
            e.command(&x.cmd).map_err(|err| {
                format!(
                    "command {} of {} (t={} s, {}) was refused: {err}\n  {}",
                    next + 1,
                    s.commands.len(),
                    x.t,
                    name,
                    serde_json::to_string(&x.cmd).unwrap()
                )
            })?;
            for (k, n) in BY_COMMAND {
                if n == name {
                    at.entry(k.to_string()).or_insert(t);
                }
            }
            next += 1;
            keep_promises(&e, t, &mut promised, &mut broken);
        }
        note(&e, &mut at, t);
        t += think;
        e.advance(T0 + t);
        note(&e, &mut at, t);
        keep_promises(&e, t, &mut promised, &mut broken);
    }
    if next < s.commands.len() {
        return Err(format!(
            "commands after the end ({} s): {} left",
            s.end,
            s.commands.len() - next
        ));
    }
    let moves: Vec<i64> = s.commands.iter().map(|x| x.t).collect();
    let idle = CHAPTERS
        .iter()
        .filter_map(|(ch, from, to)| {
            chapter_idle(|k| at.get(k).copied(), &moves, *from, to).map(|x| (*ch, x))
        })
        .collect();
    // 家没有收束（`MapDef::ending`），走到最后一拍（`END`，打下核心）就算走完。
    let ended = at.get(END).copied();
    Ok(Replayed {
        at,
        broken,
        promised,
        ended,
        idle,
    })
}

/// The hints that just came up and promise something (`ScriptEntry::promise`): each is checked
/// once, the first moment it is seen fired, by trying the specified sortie or defence on
/// the game as it is then (`mech::promise`). What fell short goes to `broken`.
fn keep_promises(
    e: &Engine,
    t: i64,
    checked: &mut std::collections::BTreeSet<String>,
    broken: &mut Vec<String>,
) {
    let Some(map) = e
        .state
        .cycle
        .map
        .as_deref()
        .and_then(|m| idle_engine::data::content().map(m))
    else {
        return;
    };
    for entry in map.script.iter().filter(|x| !x.promise.is_empty()) {
        if checked.contains(&entry.id) || !script::fired(&e.state, &entry.id) {
            continue;
        }
        checked.insert(entry.id.clone());
        for b in idle_engine::mech::promise::broken(&e.state, &entry.promise) {
            broken.push(format!("hint {} (t={t} s): {b}", entry.id));
        }
    }
}

/// Every hint of the map that promises something, by entry id (what `--check` covers).
pub fn promising_hints() -> Vec<String> {
    let map = &idle_engine::data::start::start().home_map;
    idle_engine::data::content()
        .map(map)
        .map(|m| {
            m.script
                .iter()
                .filter(|x| !x.promise.is_empty())
                .map(|x| x.id.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Everything wrong with a replay of `s`: refused commands, the chapter not ending by `end`,
/// milestones missing or outside their windows. Empty when chapter one still plays as recorded
/// (within the windows).
pub fn check_standard(s: &Standard) -> Vec<String> {
    let r = match replay_standard(s) {
        Ok(r) => r,
        Err(e) => return vec![e],
    };
    let mut bad = r.broken.clone();
    // A promising hint the replay never came to is a promise nobody checked: say so.
    for id in promising_hints() {
        if !r.promised.contains(&id) {
            bad.push(format!("hint {id} promises something but never came up"));
        }
    }
    if r.ended.is_none() {
        bad.push(format!(
            "the chapter did not end within {} s (the last fight not won)",
            s.end
        ));
    }
    // No chapter leaves the player idle longer than its own limit (goals.json, per chapter).
    for (ch, max) in idle_limits() {
        match r.idle.get(ch) {
            None => bad.push(format!("chapter {ch} not finished, its idle time unknown")),
            Some(x) if *x > max => bad.push(format!(
                "chapter {ch}: {x} s with nothing to do, more than its limit {max} s"
            )),
            _ => {}
        }
    }
    for (k, [lo, hi]) in &s.windows {
        match r.at.get(k) {
            None => bad.push(format!("milestone {k} never reached (window {lo}..{hi} s)")),
            Some(t) if t < lo || t > hi => bad.push(format!(
                "milestone {k} at {t} s, outside its window {lo}..{hi} s (recorded at {} s)",
                s.recorded.get(k).map_or("-".into(), |x| x.to_string())
            )),
            _ => {}
        }
    }
    bad
}

/// The window a newly recorded milestone gets: from two thirds to one and a half times its
/// moment (a log-scale band), at least five seconds either way.
fn window(t: i64) -> [i64; 2] {
    [(t * 2 / 3).min(t - 5).max(0), (t * 3 / 2).max(t + 5)]
}

/// `eval tutorial --record [--seed N] [--think S]`: plays the walkthrough and writes it as the
/// standard walkthrough, keeping the windows already in the file. Returns the milestones that
/// landed outside a kept window.
pub fn record(seed: u64, think: i64) -> Vec<String> {
    let w = play(seed, think, 3600);
    assert!(
        w.at.contains_key(END),
        "the walkthrough did not finish chapter one: {:?}",
        w.at
    );
    let old = std::fs::read_to_string(standard_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Standard>(&t).ok());
    let recorded: BTreeMap<String, i64> =
        w.at.iter()
            .filter(|(k, _)| BY_SCRIPT.contains(k) || BY_COMMAND.iter().any(|(m, _)| m == *k))
            .map(|(k, t)| (k.to_string(), *t))
            .collect();
    let mut windows = old.as_ref().map(|o| o.windows.clone()).unwrap_or_default();
    windows.retain(|k, _| recorded.contains_key(k));
    let mut outside = Vec::new();
    for (k, t) in &recorded {
        let wnd = windows.entry(k.clone()).or_insert_with(|| window(*t));
        if *t < wnd[0] || *t > wnd[1] {
            outside.push(format!("{k} at {t} s, window {}..{} s", wnd[0], wnd[1]));
        }
    }
    let s = Standard {
        doc: old.map(|o| o.doc).unwrap_or_else(|| STANDARD_DOC.into()),
        seed,
        think,
        end: w.at[END] + think,
        windows,
        recorded,
        commands: w.journal,
    };
    std::fs::write(
        standard_path(),
        serde_json::to_string_pretty(&s).unwrap() + "\n",
    )
    .unwrap();
    outside
}

/// The `_doc` of a newly written standard walkthrough.
const STANDARD_DOC: &str = "Standard walkthrough of tutorial chapter one (docs/balance-eval.md, \
    docs/design-v2-stage3.md S8): one game of evalkit/src/tutorial.rs's bot, every accepted command \
    with its moment (seconds from the start). cargo test replays it on the same think grid \
    (standard_walkthrough_still_finishes_chapter_one): a refused command, the gate not won by \
    `end`, or a milestone outside `windows` fails. Re-record: cargo run --release --example eval \
    -- tutorial --record (keeps the windows; a new milestone gets two thirds to one and a half \
    times its moment).";

#[cfg(test)]
mod tests {
    use super::*;

    /// 家开局（#263）照教学关的四章走：同一种子、同一走法，每一拍落在同一秒、下同样多的命令；
    /// 外面一圈到打下核心才露出来，家里不能收束。
    #[test]
    fn the_home_opening_walks_like_the_tutorial() {
        let start = idle_engine::data::start::start();
        let (a, _) = play_on(&start.tutorial_map, 0, 1, 1800);
        let (b, e) = play_on(&start.home_map, 0, 1, 1800);
        assert!(b.at.contains_key(END), "{b:?}");
        assert_eq!(a.at, b.at);
        assert_eq!(a.commands, b.commands);
        assert_eq!(a.fights, b.fights);
        assert!(e.state.cycle.is_home());
        let ring = parse_label("D4").unwrap();
        assert!(e.state.cycle.tile(ring).revealed(), "打下核心，外圈露出来");
        let mut e = e;
        assert!(e.command(&Command::Collapse).is_err(), "家不收束");
        assert!(e.command(&Command::LeaveMap).is_err(), "家不离开");
    }

    /// The walkthrough reaches the gate win, in order, within bounds; the lone vanguard cannot
    /// win the gate.
    #[test]
    fn the_walkthrough_finishes_chapter_one() {
        let w = play(0, 1, 1800);
        assert!(w.lone_loses_gate);
        let gate = w.at.get("gate_won").copied();
        assert!(gate.is_some(), "{w:?}");
        assert!(w.at["striker_hired"] <= gate.unwrap());
        // Chapter two: the reaction, the archive, the research, the gear, then the nest.
        let won = w.at.get(END).copied();
        assert!(won.is_some(), "{w:?}");
        for k in ["first_reaction", "archive", "first_pick", "first_equip"] {
            assert!(
                w.at.get(k)
                    .is_some_and(|t| *t >= gate.unwrap() && *t <= won.unwrap()),
                "{k} {w:?}"
            );
        }
        let m = metrics(&w);
        assert_eq!(m["tutorial.secs.gate_won"], gate.map(|t| t as f64));
        let reg = crate::registry::load();
        let bad: Vec<&String> = m
            .keys()
            .filter(|id| crate::registry::find(&reg, id).is_none())
            .collect();
        assert!(bad.is_empty(), "unregistered metric ids: {bad:?}");
        // Never long with nothing to do, chapter by chapter (each chapter's limit is in
        // goals.json; this only catches a large regression, the band on the median is the gate).
        for (ch, max) in idle_limits() {
            let idle = w.chapter_idle.get(ch).copied();
            assert!(idle.is_some_and(|x| x <= max), "{ch}: {idle:?} > {max}");
        }
        // The first stop for lack of HP is not one of the first two fights.
        assert!(w.first_short.is_none_or(|n| n >= 3), "{:?}", w.first_short);
        // Chapter three, step by step in the order its hints ask, after the nest.
        let mut prev = w.at["nest_won"];
        for k in [
            "west_scrap",
            "workshop",
            "formal",
            "medic",
            "tide_held",
            "first_craft",
        ] {
            let at = w.at.get(k).copied();
            assert!(at.is_some_and(|t| t >= prev), "{k} {w:?}");
            prev = at.unwrap();
        }
        // The tower marches (its carriage was the first craft); chapter four: the glass, the stop
        // in front of the core, the tool, the core.
        for k in [
            "marching",
            "glass_met",
            "heart_stop",
            "heart_tool",
            "heart_won",
        ] {
            let at = w.at.get(k).copied();
            assert!(at.is_some_and(|t| t >= prev), "{k} {w:?}");
            prev = at.unwrap();
        }
        let m = metrics(&w);
        assert!(m["tutorial.ch3.secs"].is_some_and(|s| s > 0.0), "{m:?}");
        assert!(m["tutorial.ch4.secs"].is_some_and(|s| s > 0.0), "{m:?}");
        // The four chapters, played at once, in a few minutes.
        assert!(gate.unwrap() <= 360, "{gate:?}");
        assert!(won.unwrap() <= 1200, "{won:?}");
        // Every accepted command is in the journal.
        assert_eq!(w.journal.len() as u32, w.commands);
    }

    /// Chapter three's tide needs what the chapter teaches: with the watchtower and the barricade
    /// (and someone garrisoned) the first tide holds; garrisoning alone loses it again and again.
    #[test]
    fn the_tide_needs_the_guard() {
        for seed in [0, 3, 7] {
            let w = play(seed, 5, 1800);
            let warn = w.at["tide_warning"];
            assert_eq!(w.tides_lost, 0, "seed {seed}: {w:?}");
            assert!(w.at.contains_key("guard_tier") && w.at.contains_key("garrisoned"));
            let bare = play_without_guard(seed, 5, warn + 200);
            assert!(!bare.at.contains_key("guard_tier"), "seed {seed}");
            assert!(bare.at.contains_key("garrisoned"), "seed {seed}");
            assert!(
                !bare.at.contains_key(CH4_FROM),
                "seed {seed}: held without the guard"
            );
            assert!(bare.tides_lost >= 3, "seed {seed}: {}", bare.tides_lost);
        }
    }

    /// A player who built something else on the old scrapyard's plot before chapter three still
    /// gets the scrapyard there and plays the chapter (and the tutorial) to the end.
    #[test]
    fn chapter_three_survives_a_squatted_plot() {
        for seed in [0, 3] {
            let w = play_squatting(seed, 5, 1800);
            assert!(w.squatted.is_some(), "seed {seed}: never built on the plot");
            for m in CHAPTER3 {
                assert!(w.at.contains_key(m), "seed {seed}: no {m}: {w:?}");
            }
            assert!(w.at.contains_key(END), "seed {seed}");
        }
    }

    /// A walk that starts earlier plays the same game, shifted (`eval run --start tutorial`
    /// plays it before `T0`).
    #[test]
    fn the_walk_does_not_depend_on_the_start_time() {
        let (a, _) = play_at(3, 4, 1800, T0);
        let (b, _) = play_at(3, 4, 1800, T0 - 7200);
        assert_eq!(a.at, b.at);
        assert_eq!(
            serde_json::to_string(&a.journal).unwrap(),
            serde_json::to_string(&b.journal).unwrap()
        );
    }

    /// The standard walkthrough (`engine/eval/tutorial_walk.json`) still plays chapter one to
    /// the end, every milestone inside its window. When this fails after a change of chapter
    /// one's numbers: look at what broke; if the change is on purpose, re-record with
    /// `cargo run --release --example eval -- tutorial --record` and move the windows by hand.
    #[test]
    fn standard_walkthrough_still_finishes_chapter_one() {
        let s = load_standard();
        let bad = check_standard(&s);
        assert!(
            bad.is_empty(),
            "the standard walkthrough of chapter one ({}) no longer plays through:\n  {}\n\
             If chapter one changed on purpose, re-record it with \
             `cargo run --release --example eval -- tutorial --record` and check the windows.",
            standard_path(),
            bad.join("\n  ")
        );
    }
}
