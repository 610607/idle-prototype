//! Text client: the board as text plus a numbered menu built from the engine's own previews,
//! for LLM playtests (`examples/agent_cli.rs`, docs/llm-playtest.md). It sits next to the web
//! client and must keep up with it: what a player can see or do there should be reachable here.
//! `reach` lists every command with no catch-all arm, so a new command does not compile until
//! someone decides how the text client offers it.
//!
//! `session` is the play-session protocol on top (docs/eval-interface.md): schedule, observation
//! and action JSON, session directory. It reads and writes files, so it stays out of wasm.
use crate::client::api::{Engine, SortiePreview};
use crate::client::view::{OpView, SurgeDirection, TideView, TileView, View};
use crate::data::board::{self};
use crate::data::refs::RefKind;
use crate::data::unlocks::System;
use crate::data::{content, Act, Cond, Gambit, Res, ResRole, Stat, Tag, Target};
use crate::kernel::geom::Cell;
use crate::mech::battle::report::Outcome;
use crate::mech::intent::Command;
use crate::mech::state::{Dial, GameState, MapMode, Phase};
use crate::t;

#[cfg(not(target_arch = "wasm32"))]
pub mod session;

pub const T0: i64 = 1_700_000_000;
/// Longest single wait, so decisions come at least this often.
pub const MAX_WAIT: i64 = 4;

#[derive(Clone, Debug)]
pub struct Options {
    /// The cycle stops at this hour.
    pub hours: i64,
    /// Off for the no-research control group: no research in the menu, and refused as JSON.
    pub research: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            hours: 72,
            research: true,
        }
    }
}

pub struct Item {
    pub label: String,
    pub cmd: Command,
}

/// How the text client offers a command.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Listed in the menu when it applies.
    Menu,
    /// Not in the menu; `--json` (see the command reference in `info`).
    Json,
    /// Done for the player (rules the harness turns on, finished tasks).
    Auto,
    /// Ends the cycle. The harness plays one cycle to `Options::hours` and does not offer it.
    BetweenCycles,
}

/// No catch-all arm on purpose: adding a command means choosing how the text client offers it.
pub fn reach(cmd: &Command) -> Reach {
    match cmd {
        Command::Sortie { .. }
        | Command::Recall { .. }
        | Command::FoundDepartment { .. }
        | Command::Assault { .. }
        | Command::Garrison { .. }
        | Command::Claim { .. }
        | Command::Build { .. }
        | Command::UpgradeBuilding { .. }
        | Command::PlaceBuilding { .. }
        | Command::MoveBuilding { .. }
        | Command::AutoLayout { .. }
        | Command::PinBuilding { .. }
        | Command::Counter { .. }
        | Command::Abandon { .. }
        | Command::Hire { .. }
        | Command::SetPolicy { .. }
        | Command::SetFormal { .. }
        | Command::Research
        | Command::Reroll
        | Command::PickDoctrine { .. }
        | Command::Equip { .. }
        | Command::Craft { .. }
        | Command::Dismantle { .. }
        | Command::Upgrade { .. }
        | Command::Heal { .. }
        | Command::HealAll { .. }
        | Command::SetMedLine { .. }
        | Command::SetSquad { .. }
        | Command::Arrange { .. }
        | Command::Fit { .. }
        | Command::ChooseMap { .. }
        // 恢复只在暂停时出现；点收只在信箱里有东西时出现。
        | Command::Resume
        | Command::ClaimParcel { .. }
        // 任务板：出发（带头几个闲着的人）和打任务都在菜单里。
        | Command::StartMission { .. }
        | Command::MissionFight
        // 小地图（#288）：进门、走向一组、撤出，都在菜单里。
        | Command::MissionEnter { .. }
        | Command::MissionWalk { .. }
        | Command::MissionLeave
        // 家地图上有小地图的野格：每格给一项，派头一支在家待命的小队。
        | Command::Sweep { .. }
        // 世界地图上走：小队不在一个地点上时，每个地点给一项“走过去”（随便哪一格只走 --json）。
        | Command::Travel { .. }
        // 做血瓶（药品够时）、小地图里喝血瓶（带了、有人受伤时）。
        | Command::Brew { .. }
        | Command::MissionHeal { .. }
        // 做道具（资源够时每种一项）、小地图里用道具（对人的给伤最重的，对格子的给几个落点）。
        | Command::MakeKit { .. }
        | Command::MissionUse { .. }
        // 原地等一回合：图上有会走的敌人时一项。
        | Command::MissionWait
        // 镇上的人：挨着时说话一项，开店的每样货买、卖各一项。
        | Command::MissionTalk { .. }
        | Command::MissionTrade { .. }
        // 据点：每种外壳一项（付得起时），盖在第一处放得下的地方。
        | Command::MissionBuild { .. }
        // 射程里的敌对组：每组一项。
        | Command::MissionShoot { .. } => Reach::Menu,
        Command::SetDial { .. }
        | Command::Dismiss { .. }
        | Command::StoreBuilding { .. }
        | Command::Zone { .. }
        // Looks only (the district's colour): a player who cares writes it as JSON; the menu
        // keeps to what changes the game.
        | Command::PaintDistrict { .. }
        | Command::Customize { .. }
        | Command::Retire { .. }
        | Command::SetPriority { .. }
        | Command::SetGambits { .. }

        | Command::Lock { .. }
        // 暂停：菜单里不放（试玩的人点了会以为卡住了），要用写 JSON。
        | Command::Pause
        // 带走、封存：只在收束一轮前用（随机地图），菜单里不放（旧教学关的章末挑选退役了，#287）。
        | Command::Seal { .. }
        | Command::Carry { .. }
        | Command::Archive { .. } => Reach::Json,
        Command::SetRule { .. } | Command::ClaimTask { .. } => Reach::Auto,
        Command::Collapse => Reach::BetweenCycles,
    }
}

/// One example of every command, for the reference in `info` (a test checks none is missing).
/// The tag the command samples name: `mark` (the example the help text has always shown), or the
/// first tag of the table if this content has no `mark`.
fn sample_tag() -> Tag {
    Tag::named("mark")
        .or_else(|| Tag::states().next())
        .expect("tags.json has at least one tag")
}

pub fn samples() -> Vec<Command> {
    vec![
        Command::ChooseMap { index: 0 },
        Command::Sortie {
            squad: 4,
            anchors: vec![97, 95],
            repeat: true,
        },
        Command::SetSquad {
            squad: 4,
            members: vec![1, 2, 3],
        },
        Command::Arrange {
            squad: 4,
            op: 2,
            slot: 1,
        },
        Command::Fit { host: 1, op: 2 },
        Command::Assault { squad: 4 },
        Command::Garrison {
            op: 2,
            tile: Some(97),
        },
        Command::Claim {
            tile: 97,
            garrison: None,
        },
        Command::Build {
            tile: 97,
            facility: Some("scrapyard".into()),
        },
        Command::SetFormal {
            district: 3,
            on: true,
        },
        Command::Zone {
            tile: 97,
            district: 3,
        },
        Command::PaintDistrict {
            district: 3,
            color: 1,
        },
        Command::MoveBuilding { from: 97, to: 98 },
        Command::AutoLayout { district: 3 },
        Command::PinBuilding { tile: 97, on: true },
        Command::StoreBuilding { tile: 97 },
        Command::UpgradeBuilding { tile: 97 },
        Command::PlaceBuilding {
            tile: 97,
            facility: "scrapyard".into(),
        },
        Command::Counter { tile: 97 },
        Command::Abandon { tile: 97 },
        Command::SetDial {
            tile: 97,
            dial: Dial::Balance,
        },
        Command::Hire { candidate: 5 },
        Command::Dismiss { candidate: 5 },
        Command::Customize {
            district: 3,
            profession: "militia".into(),
            class: None,
            lock: None,
            rarity: None,
        },
        Command::Retire { op: 2 },
        Command::SetPolicy {
            district: 3,
            policy: Some("night_watch".into()),
        },
        Command::SetPriority {
            district: 3,
            priority: vec!["militia".into()],
        },
        Command::SetRule {
            rule: "auto_claim".into(),
            on: true,
        },
        Command::SetGambits {
            op: 2,
            gambits: vec![Gambit {
                cond: Cond::EnemyCountAtLeast { n: 2 },
                cond2: Some(Cond::EnemyHasTag { tag: sample_tag() }),
                act: Act::Skill {
                    skill: "skill_id".into(),
                },
                target: Target::WithTag,
                on: true,
            }],
        },
        Command::Equip {
            op: 2,
            item: Some("item_id".into()),
        },
        Command::Seal {
            item: "item_id".into(),
            on: true,
        },
        Command::Craft {
            item: "item_id".into(),
        },
        Command::Dismantle {
            item: "item_id".into(),
        },
        Command::Lock {
            op: 2,
            locked: true,
        },
        Command::Carry {
            op: Some(2),
            traits: vec!["trait_id".into()],
        },
        Command::Research,
        Command::Reroll,
        Command::PickDoctrine {
            doctrine: "react".into(),
        },
        Command::Archive {
            doctrine: "react".into(),
            on: true,
        },
        Command::ClaimTask {
            task: "route".into(),
        },
        Command::Upgrade {
            track: "arms".into(),
        },
        Command::Collapse,
        Command::Heal { op: 2, hp: None },
        Command::HealAll { squad: None },
        Command::SetMedLine {
            on: true,
            below_pct: 50,
            reserve: 20,
        },
        Command::Recall { squad: 4 },
        Command::FoundDepartment {
            department: "dispatch_office".into(),
        },
        Command::Pause,
        Command::Resume,
        Command::ClaimParcel { parcel: 1 },
        Command::StartMission {
            mission: "rescue".into(),
            people: vec![2],
            items: vec![],
            potions: 1,
            kit: vec![("flashbang".into(), 1)],
        },
        Command::MissionFight,
        Command::MissionEnter { entrance: 0 },
        Command::MissionWalk { cell: 12 },
        Command::MissionLeave,
        Command::Sweep {
            squad: 1,
            tile: 0,
            potions: 2,
            kit: vec![],
        },
        Command::Travel { squad: 1, tile: 3 },
        Command::Brew { n: 1 },
        Command::MissionHeal { op: None },
        Command::MissionWait,
        Command::MissionTalk { group: 0 },
        Command::MissionTrade {
            group: 0,
            item: "potion".into(),
            buy: true,
        },
        Command::MissionBuild {
            shell: "hut".into(),
            cell: 13,
        },
        Command::MissionShoot { group: 0 },
        Command::MakeKit {
            item: "decoy".into(),
            n: 1,
        },
        Command::MissionUse {
            item: "flashbang".into(),
            op: None,
            cell: Some(12),
        },
    ]
}

pub fn cmd_name(cmd: &Command) -> String {
    serde_json::to_value(cmd)
        .ok()
        .and_then(|v| v.get("cmd").and_then(|c| c.as_str()).map(String::from))
        .unwrap_or_default()
}

fn is_research(cmd: &Command) -> bool {
    matches!(
        cmd,
        Command::Research | Command::Reroll | Command::PickDoctrine { .. }
    )
}

/// Run a command for the player; the no-research control group cannot research at all.
pub fn run(e: &mut Engine, cmd: &Command, opts: &Options) -> Result<(), String> {
    let _here = e.state.here();
    if !opts.research && is_research(cmd) {
        return Err(t!("cli.no_research"));
    }
    e.command(cmd)
}

// ---------------------------------------------------------------------------
// Small pieces

fn list(v: &[String]) -> String {
    v.join(&t!("cli.sep.list"))
}

fn none_or(v: &[String], sep: &str) -> String {
    if v.is_empty() {
        t!("cli.none")
    } else {
        v.join(sep)
    }
}

pub fn outcome(o: Option<Outcome>) -> String {
    t!(match o {
        Some(Outcome::Victory) => "outcome.victory",
        Some(Outcome::Planned) => "outcome.planned",
        Some(Outcome::Emergency) => "outcome.emergency",
        Some(Outcome::Wipe) => "outcome.wipe",
        None => "outcome.none",
    })
}

/// An amount of one resource, as "废材120".
fn res_item(r: Res, n: i64) -> String {
    t!("cli.armory.cost", name = r.said(), n = n)
}

/// A cost as "废材120 晶体30": the nonzero resources only.
fn cost_text(c: &crate::data::Resources) -> String {
    let parts: Vec<String> = c
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(r, n)| res_item(r, n))
        .collect();
    parts.join(" ")
}

/// A building's price, as "废材60 零件0": every resource some facility costs, zero or not.
fn build_cost_text(c: &crate::data::Resources) -> String {
    let parts: Vec<String> = Res::all()
        .filter(|&r| content().facilities.iter().any(|f| f.cost[r] != 0))
        .map(|r| res_item(r, c[r]))
        .collect();
    parts.join(" ")
}

/// 街区主色的名字（色板里的编号，`content().district_colors`）。
fn color_name(c: u16) -> String {
    content()
        .district_colors
        .get(c as usize)
        .map(|x| x.name.clone())
        .unwrap_or_default()
}

fn tags(t: &[Tag]) -> String {
    t.iter().map(|x| x.said()).collect::<Vec<_>>().join("/")
}

fn terrain(t: &str) -> String {
    t!(match t {
        "city" => "terrain.city",
        "rift" => "terrain.rift",
        "special" => "terrain.special",
        "hq" => "terrain.hq",
        "barrier" => "terrain.barrier",
        _ => "terrain.unknown",
    })
}

fn row(front: bool) -> String {
    t!(if front { "row.front" } else { "row.back" })
}

/// "G7" → tile index.
pub fn parse_label(s: &str) -> Option<Cell> {
    let s = s.trim();
    let mut ch = s.chars();
    let col = ch.next()?.to_ascii_uppercase();
    let row: i32 = ch.as_str().parse().ok()?;
    board::idx(col as i32 - 'A' as i32, row - 1)
}

/// A JSON command where tiles may be written as board labels ("H7").
pub fn parse_json(j: &str) -> Result<Command, String> {
    let mut v: serde_json::Value =
        serde_json::from_str(j).map_err(|e| t!("cli.bad_json", err = e))?;
    fn fix(x: &mut serde_json::Value) {
        if let Some(t) = x.as_str().and_then(parse_label) {
            *x = serde_json::json!(t);
        }
    }
    if let Some(o) = v.as_object_mut() {
        if let Some(t) = o.get_mut("tile") {
            fix(t);
        }
        if let Some(serde_json::Value::Array(r)) = o.get_mut("anchors") {
            r.iter_mut().for_each(fix);
        }
    }
    serde_json::from_value(v).map_err(|e| t!("cli.bad_json", err = e))
}

/// Seconds in one `--wait` unit: an hour on a map with the normal pace, a second on a fast map
/// (the tutorial's "hour" is half a minute, so waiting there goes by the second).
pub fn wait_unit(v: &View) -> i64 {
    match v.pace.as_ref() {
        Some(p) if p.hour_secs() < 3600 => 1,
        _ => 3600,
    }
}

/// The longest single wait in seconds: `MAX_WAIT` of the map's hours (four hours on a random
/// map, two minutes on the tutorial).
pub fn max_wait_secs(v: &View) -> i64 {
    MAX_WAIT * v.pace.as_ref().map_or(3600, |p| p.hour_secs())
}

/// "…过了 N 小时" for whole hours on a normal map, else in minutes and seconds.
pub fn waited_text(v: &View, secs: i64) -> String {
    if wait_unit(v) == 3600 && secs % 3600 == 0 {
        t!("cli.run.waited", h = secs / 3600)
    } else {
        t!("cli.run.waited_secs", time = clock_text(secs))
    }
}

/// A span of seconds as "N 秒" or "M 分 S 秒".
pub fn clock_text(secs: i64) -> String {
    if secs < 60 {
        t!("cli.time.secs", s = secs)
    } else if secs % 60 == 0 {
        t!("cli.time.mins", m = secs / 60)
    } else {
        t!("cli.time.mins_secs", m = secs / 60, s = secs % 60)
    }
}

/// Hours into the cycle; 0 between cycles.
pub fn hour(e: &Engine, v: &View) -> i64 {
    let _here = e.state.here();
    if v.phase != Phase::Active {
        return 0;
    }
    (e.state.time - v.started_at) / 3600
}

/// Device name in text-client saves (it is part of the save, so replays use it too).
pub const DEVICE: &str = "agent";

/// A cycle on map 0 with the three rules the scripted bot also uses.
pub fn new_game(seed: u64) -> Engine {
    let mut e = Engine::new(seed, T0, DEVICE);
    setup(&mut e);
    e
}

/// A game on fixed map `map` (`maps.json`), started right away; no rules turned on.
pub fn new_map_game(seed: u64, map: &str) -> Result<Engine, String> {
    Engine::new_map(seed, T0, DEVICE, map)
}

/// The commands `new_game` sends to a fresh `Engine::new(seed, T0, DEVICE)`; a play session runs
/// them with the trace on so they land in its journal.
pub fn setup(e: &mut Engine) {
    let _here = e.state.here();
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    for r in ["auto_claim", "auto_recruit", "auto_counter"] {
        e.command(&Command::SetRule {
            rule: r.into(),
            on: true,
        })
        .unwrap();
    }
}

/// Finished 见习任务 are free; both players claim them automatically.
pub fn claim_tasks(e: &mut Engine) -> Vec<String> {
    let _here = e.state.here();
    let done: Vec<(String, String)> = e
        .view()
        .tasks
        .open
        .iter()
        .filter(|t| t.done)
        .map(|t| (t.id.clone(), t.r#ref.name.clone()))
        .collect();
    let mut out = vec![];
    for (id, name) in done {
        if e.command(&Command::ClaimTask { task: id }).is_ok() {
            out.push(name);
        }
    }
    out
}

fn op_name(v: &View, id: u32) -> String {
    v.operatives
        .iter()
        .find(|o| o.id == id)
        .map(|o| RefKind::Op.mark(o.id, &o.r#ref.name))
        .or_else(|| unit_of(v, id).map(unit_name))
        .unwrap_or_else(|| format!("#{id}"))
}

/// Something of ours that can fight and is not a person (`View::units`), by entity number.
fn unit_of(v: &View, id: u32) -> Option<&crate::client::view::UnitView> {
    v.units.iter().find(|u| u.id == id)
}

fn unit_name(u: &crate::client::view::UnitView) -> String {
    u.r#ref
        .as_ref()
        .map_or_else(|| u.name.clone(), |r| r.kind.mark(&r.id, &r.name))
}

/// 范围光环: the plot marks given to a tile, each with the building that gives it.
fn given_marks_text(marks: &[crate::client::view::PlotMarkView]) -> String {
    let items: Vec<String> = marks
        .iter()
        .map(|m| {
            t!(
                "cli.board.mark_item",
                mark = m.name,
                tile = board::said(m.from_tile),
                by = m.from.as_ref().map_or_else(String::new, |r| r.name.clone())
            ) + &defend_rows_text(&m.rows)
        })
        .collect();
    items.join(&t!("cli.sep.item"))
}

/// 随队的建筑: each one, where it stands (in a squad, its place kept; or on its tile), its health,
/// what it carries and whether it can march.
fn unit_lines(o: &mut String, v: &View) {
    for u in &v.units {
        let at = match (
            u.squad.and_then(|s| v.squads.iter().find(|x| x.id == s)),
            u.tile,
        ) {
            (Some(s), Some(t)) => t!(
                "cli.unit.in_squad_kept",
                squad = s.r#ref.name,
                tile = board::said(t)
            ),
            (Some(s), None) => t!("cli.unit.in_squad", squad = s.r#ref.name),
            (None, Some(t)) => t!("cli.unit.on_tile", tile = board::said(t)),
            (None, None) => String::new(),
        };
        let item = match &u.item_ref {
            Some(r) => t!("cli.unit.item", item = r.name),
            None => t!("cli.unit.no_item"),
        };
        let h = &u.health;
        let hp = if h.down {
            t!("cli.unit.down")
        } else {
            t!("cli.unit.hp", hp = h.hp, max = h.max)
        };
        let marches = t!(if u.marches {
            "cli.unit.marches"
        } else {
            "cli.unit.stays"
        });
        line(
            o,
            t!(
                "cli.unit.line",
                name = unit_name(u),
                id = u.id,
                at = at,
                hp = hp,
                item = item,
                marches = marches
            ),
        );
        if !u.given.is_empty() {
            line(o, t!("cli.unit.given", list = given_text(&u.given)));
        }
    }
}

/// 随队的建筑 in the menu: what it can carry from the stash (only one standing on its tile:
/// the slot cannot change out with a squad), taking it off, coming into a squad at home (the first
/// free place, or the last member's when it is full) and standing down from one.
fn unit_items(v: &View, m: &mut Vec<Item>) {
    let size = crate::data::balance().squad_size;
    for u in &v.units {
        if u.squad.is_none() && v.shows(System::Equipment) {
            match &u.item_ref {
                None => {
                    for x in v.inventory.iter() {
                        m.push(Item {
                            label: t!(
                                "cli.menu.equip",
                                op = unit_name(u),
                                item = x.r#ref.name,
                                desc = x.desc
                            ),
                            cmd: Command::Equip {
                                op: u.id,
                                item: Some(x.id.clone()),
                            },
                        });
                    }
                }
                Some(r) => m.push(Item {
                    label: t!("cli.menu.unit_unequip", name = unit_name(u), item = r.name),
                    cmd: Command::Equip {
                        op: u.id,
                        item: None,
                    },
                }),
            }
        }
        if !v.shows(System::Squad) || u.health.down {
            continue;
        }
        match u.squad.and_then(|s| v.squads.iter().find(|x| x.id == s)) {
            Some(s) => {
                let members: Vec<u32> = s.members.iter().copied().filter(|x| *x != u.id).collect();
                m.push(Item {
                    label: t!(
                        "cli.menu.unit_out",
                        name = unit_name(u),
                        squad = s.r#ref.name
                    ),
                    cmd: Command::SetSquad {
                        squad: s.id,
                        members,
                    },
                });
            }
            None if u.marches => {
                for s in v.squads.iter().filter(|s| s.running.is_none()) {
                    let free = (0..s.cells.len()).find(|k| s.cells[*k].is_none());
                    let (slot, label) = match free.filter(|_| s.members.len() < size) {
                        Some(k) => (
                            k,
                            t!(
                                "cli.menu.unit_in",
                                name = unit_name(u),
                                squad = s.r#ref.name,
                                row = t!(if k % 2 == 0 { "row.front" } else { "row.back" }),
                                col = k / 2 + 1
                            ),
                        ),
                        None => {
                            let Some(k) = (0..s.cells.len()).rev().find(|k| s.cells[*k].is_some())
                            else {
                                continue;
                            };
                            let other = op_name(v, s.cells[k].unwrap());
                            (
                                k,
                                t!(
                                    "cli.menu.unit_in_for",
                                    name = unit_name(u),
                                    squad = s.r#ref.name,
                                    other = other
                                ),
                            )
                        }
                    };
                    m.push(Item {
                        label,
                        cmd: Command::Arrange {
                            squad: s.id,
                            op: u.id,
                            slot: slot as u16,
                        },
                    });
                }
            }
            None => {}
        }
    }
}

/// 别处给的（`mech::carry`）：每一样和它从哪来。
fn given_text(given: &[crate::client::view::GivenView]) -> String {
    let sep = t!("cli.sep.item");
    let items: Vec<String> = given
        .iter()
        .map(|g| {
            let from = g.from.name.clone();
            match (&g.cat, g.tag) {
                (Some(cat), _) => t!(
                    "cli.op.given_cat",
                    from = from,
                    cat = g.cat_name.clone().unwrap_or_else(|| cat.clone())
                ),
                (None, Some(tag)) => t!("cli.op.given_tag", from = from, n = g.n, tag = tag.said()),
                (None, None) => t!(
                    "cli.op.given_passive",
                    from = from,
                    rw = rw(&g.reads, &g.writes)
                ),
            }
        })
        .collect();
    items.join(&sep)
}

/// 站位: the six places of a lineup (`SquadView::cells`), front row then back row, column by
/// column.
fn formation_text(v: &View, cells: &[Option<u32>]) -> String {
    let row = |r: usize| -> String {
        let places: Vec<String> = cells
            .iter()
            .enumerate()
            .filter(|(k, _)| k % 2 == r)
            .map(|(k, c)| {
                let col = k / 2 + 1;
                match c {
                    Some(id) => t!("cli.board.cell", col = col, name = op_name(v, *id)),
                    None => t!("cli.board.cell_empty", col = col),
                }
            })
            .collect();
        places.join(&t!("cli.sep.list"))
    };
    t!("cli.board.formation_rows", front = row(0), back = row(1))
}

/// 装到别人身上 in the menu: each idle person who can be fitted onto each squad member whose slot
/// is empty; and taking off whoever rides on someone. A squad out on a trip takes it when it is
/// back (回来后生效, `routes::refit`); what is held can be called off.
fn fit_items(v: &View, m: &mut Vec<Item>) {
    use crate::mech::query::Post;
    let riders: Vec<&crate::client::view::OpView> = v
        .operatives
        .iter()
        .filter(|o| o.fittable && o.assignment == Post::Idle && !o.health.down)
        .collect();
    let later = |label: String, away: bool| {
        if away {
            t!("cli.menu.later", what = label)
        } else {
            label
        }
    };
    for s in &v.squads {
        let away = s.running.is_some();
        for host in s
            .members
            .iter()
            .filter_map(|id| v.operatives.iter().find(|o| o.id == *id))
        {
            if host.equipment.is_some() || !host.riders.is_empty() {
                continue;
            }
            if s.refits.iter().any(|h| h.host == host.id) {
                continue;
            }
            for r in &riders {
                m.push(Item {
                    label: later(
                        t!(
                            "cli.menu.fit",
                            name = op_name(v, r.id),
                            host = op_name(v, host.id)
                        ),
                        away,
                    ),
                    cmd: Command::Fit {
                        host: host.id,
                        op: r.id,
                    },
                });
            }
        }
    }
    let held = |id: u32| {
        v.squads
            .iter()
            .any(|s| s.refits.iter().any(|h| h.host == id))
    };
    for o in v
        .operatives
        .iter()
        .filter(|o| !o.riders.is_empty() && !held(o.id))
    {
        m.push(Item {
            label: later(t!("cli.menu.unfit", host = op_name(v, o.id)), o.health.away),
            cmd: Command::Equip {
                op: o.id,
                item: None,
            },
        });
    }
    // Calling off what is held: asking for what the host carries now.
    for h in v.squads.iter().flat_map(|s| &s.refits) {
        let Some(o) = v.operatives.iter().find(|o| o.id == h.host) else {
            continue;
        };
        let cmd = match (o.riders.first(), &o.equipment) {
            (Some(r), _) => Command::Fit {
                host: o.id,
                op: r.id.parse().unwrap_or_default(),
            },
            (None, Some(it)) => Command::Equip {
                op: o.id,
                item: Some(it.id.clone()),
            },
            (None, None) => Command::Equip {
                op: o.id,
                item: None,
            },
        };
        m.push(Item {
            label: t!("cli.menu.refit_undo", host = op_name(v, o.id)),
            cmd,
        });
    }
}

/// 回来后生效的换装 of a squad out on a trip, as one line (`SquadView::refits`).
fn refits_text(v: &View, s: &crate::client::view::SquadView) -> String {
    let each: Vec<String> = s
        .refits
        .iter()
        .map(|h| match h.kind {
            "equip" => t!(
                "cli.board.refit_equip",
                name = op_name(v, h.host),
                item = h
                    .item_ref
                    .as_ref()
                    .map(|r| r.name.clone())
                    .unwrap_or_default()
            ),
            "fit" => t!(
                "cli.board.refit_fit",
                name = op_name(v, h.host),
                op = op_name(v, h.op.unwrap_or_default())
            ),
            _ => t!("cli.board.refit_off", name = op_name(v, h.host)),
        })
        .collect();
    t!("cli.board.refits", list = each.join(&t!("cli.sep.list")))
}

/// 摆位置 in the menu: each member of the lineup that leaves next can cross to the other row of
/// its column (changing places with whoever stands there); any other place goes by JSON.
fn arrange_items(v: &View, s: &crate::client::view::SquadView, m: &mut Vec<Item>) {
    let cells = s.pending_cells.as_ref().unwrap_or(&s.cells);
    for (k, c) in cells.iter().enumerate() {
        let Some(id) = c else { continue };
        let to = k ^ 1;
        let row = t!(if to % 2 == 0 { "row.front" } else { "row.back" });
        let label = match cells[to] {
            Some(other) => t!(
                "cli.menu.arrange_swap",
                squad = s.r#ref.name,
                name = op_name(v, *id),
                other = op_name(v, other)
            ),
            None => t!(
                "cli.menu.arrange",
                squad = s.r#ref.name,
                name = op_name(v, *id),
                row = row,
                col = to / 2 + 1
            ),
        };
        m.push(Item {
            label: label
                + &if s.running.is_some() {
                    t!("cli.menu.arrange_later")
                } else {
                    String::new()
                },
            cmd: Command::Arrange {
                squad: s.id,
                op: *id,
                slot: to as u16,
            },
        });
    }
}

/// 回来后生效: the lineup a squad out on a trip takes when it is back, and who steps in and out.
fn pending_text(v: &View, s: &crate::client::view::SquadView) -> String {
    let Some(p) = &s.pending else {
        return String::new();
    };
    let names = |ids: Vec<&u32>| -> Vec<String> { ids.iter().map(|id| op_name(v, **id)).collect() };
    let joins = names(p.iter().filter(|m| !s.members.contains(m)).collect());
    let leaves = names(s.members.iter().filter(|m| !p.contains(m)).collect());
    let mut moves = vec![];
    if !joins.is_empty() {
        moves.push(t!("cli.board.swap_in", names = list(&joins)));
    }
    if !leaves.is_empty() {
        moves.push(t!("cli.board.swap_out", names = list(&leaves)));
    }
    let lineup = names(p.iter().collect());
    t!(
        "cli.board.squad_pending",
        lineup = if lineup.is_empty() {
            t!("cli.board.nobody")
        } else {
            list(&lineup)
        },
        moves = moves.join(&t!("cli.sep.list"))
    )
}

fn rw(reads: &[Tag], writes: &[Tag]) -> String {
    if reads.is_empty() && writes.is_empty() {
        String::new()
    } else {
        t!("cli.op.rw", reads = tags(reads), writes = tags(writes))
    }
}

/// 带什么、读什么（docs/design-v2-one-vocabulary.md）：读的标签眼下没人能给时注明。只是事实，
/// 不评价该不该选。
/// 建造候选守城时给相邻的边界格什么：“〔守城时：守城守备（守军各挂 1 层固守……）〕”。
fn defend_rows_text(rows: &[crate::client::view::DefendRowView]) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let items: Vec<String> = rows
        .iter()
        .map(|r| {
            t!(
                "cli.defend.item",
                name = r.r#ref.name,
                effects = r.effects.join(&t!("cli.sep.comma"))
            )
        })
        .collect();
    t!("cli.defend.line", list = items.join(&t!("cli.sep.item")))
}

fn carry_read(
    carries: &std::collections::BTreeMap<String, crate::client::glossary::CarryRead>,
    key: &str,
    supplied: &std::collections::BTreeSet<Tag>,
) -> String {
    let Some(x) = carries.get(key) else {
        return String::new();
    };
    let (writes, reads) = (x.writes.as_slice(), x.reads.as_slice());
    if reads.is_empty() && writes.is_empty() {
        return String::new();
    }
    let r: Vec<String> = reads
        .iter()
        .map(|x| {
            if supplied.contains(x) {
                x.name()
            } else {
                t!("cli.rw.unsupplied", tag = x.name())
            }
        })
        .collect();
    t!(
        "cli.rw.line",
        writes = if writes.is_empty() {
            t!("cli.rw.none")
        } else {
            tags(writes)
        },
        reads = if r.is_empty() {
            t!("cli.rw.none")
        } else {
            list(&r)
        }
    )
}

/// A combat condition in words (the web's 战术 editor wording).
fn cond_text(c: &Cond) -> String {
    match c {
        Cond::Always => t!("cli.cond.always"),
        Cond::SelfHpBelow { pct } => t!("cli.cond.self_hp_below", pct = pct),
        Cond::SelfHpAbove { pct } => t!("cli.cond.self_hp_above", pct = pct),
        Cond::AllyHpBelow { pct } => t!("cli.cond.ally_hp_below", pct = pct),
        Cond::EnemyHasTag { tag } => t!("cli.cond.enemy_has_tag", tag = tag.name()),
        Cond::SelfHasTag { tag } => t!("cli.cond.self_has_tag", tag = tag.name()),
        Cond::EnemyTagAtLeast { tag, n } => {
            t!("cli.cond.enemy_tag_at_least", tag = tag.name(), n = n)
        }
        Cond::AnyTagAtLeast { n } => t!("cli.cond.any_tag_at_least", n = n),
        Cond::EnemyCountAtLeast { n } => t!("cli.cond.enemy_count_at_least", n = n),
        Cond::WaveAtLeast { n } => t!("cli.cond.wave_at_least", n = n),
        Cond::RoundAtLeast { n } => t!("cli.cond.round_at_least", n = n),
    }
}

fn target_text(t: Target) -> String {
    t!(match t {
        Target::Default => "cli.target.default",
        Target::FrontLowest => "cli.target.front_lowest",
        Target::BackFirst => "cli.target.back_first",
        Target::HighestAtk => "cli.target.highest_atk",
        Target::WithTag => "cli.target.with_tag",
        Target::LowestAlly => "cli.target.lowest_ally",
        Target::SelfUnit => "cli.target.self",
        Target::MostTags => "cli.target.most_tags",
    })
}

/// One 战术 rule in words, then its JSON for `set_gambits`.
fn gambit_line(o: &OpView, k: usize, g: &Gambit) -> String {
    let action = match &g.act {
        Act::Skill { skill } => t!(
            "cli.gambit.use_skill",
            skill = o
                .skills
                .iter()
                .find(|s| &s.id == skill)
                .map(|s| s.r#ref.name.clone())
                .unwrap_or_else(|| skill.clone()),
            target = target_text(g.target)
        ),
        Act::RetreatPlanned => t!("cli.gambit.planned"),
        Act::RetreatEmergency => t!("cli.gambit.emergency"),
    };
    let rule = t!(
        "cli.gambit.rule",
        cond = cond_text(&g.cond),
        and = g
            .cond2
            .as_ref()
            .map(|c| t!("cli.gambit.and", cond = cond_text(c)))
            .unwrap_or_default(),
        action = action
    );
    t!(
        if g.on {
            "cli.op.gambit_on"
        } else {
            "cli.op.gambit_off"
        },
        k = k,
        rule = rule,
        json = serde_json::to_string(g).unwrap_or_default()
    )
}

/// Current health: "生命 a/b", downed with the timer, or as it will be when the trip is back.
fn hp_text(o: &OpView) -> String {
    let h = &o.health;
    let base = if h.down {
        match h.up_in {
            Some(s) => t!("cli.op.hp_down", max = h.max, s = s),
            None => t!("cli.op.hp_down_away", max = h.max),
        }
    } else if h.away && h.hp < h.max {
        t!("cli.op.hp_back", hp = h.hp, max = h.max)
    } else {
        t!("cli.op.hp", hp = h.hp, max = h.max)
    };
    // Tags that linger into the next route fight (maps that carry tags).
    if h.carried.is_empty() {
        return base;
    }
    let tags: Vec<String> = h
        .carried
        .iter()
        .map(|c| t!("cli.op.carried_tag", name = c.r#ref.name, n = c.n))
        .collect();
    format!("{base}{}", t!("cli.op.carried", tags = list(&tags)))
}

/// Everything the web's operative page shows, one fact per line. `own` adds what only the
/// player's operatives have (equipment, 战术); candidates show the rest, as on the web.
/// 旧人重逢: the light touch on a candidate someone left behind before (empty otherwise).
fn familiar(c: &crate::client::view::CandidateView) -> String {
    if c.familiar {
        t!("cli.op.familiar")
    } else {
        String::new()
    }
}

fn op_line(o: &OpView, own: bool) -> String {
    let d = &o.derived;
    let sep = t!("cli.sep.item");
    let mut out = vec![t!(
        "cli.op.head",
        id = o.id,
        name = o.r#ref.name,
        rarity = o.rarity_name,
        class = o.class_ref.name,
        row = row(o.front),
        hp = hp_text(o),
        atk = d.atk,
        def = d.def,
        spd = d.spd,
        status = o.status
    )];
    let stats: Vec<String> = Stat::all()
        .map(|s| t!("cli.op.stat", name = s.name(), n = o.stats[s.idx()]))
        .collect();
    out.push(t!(
        "cli.op.more",
        origin = o.origin,
        special = if o.special.is_some() {
            t!("cli.op.special")
        } else {
            String::new()
        },
        locked = if o.locked {
            t!("cli.op.locked")
        } else {
            String::new()
        },
        carry = if o.carry_cap > 0 {
            t!("cli.op.carry", n = o.carry_cap)
        } else {
            String::new()
        },
        ap = d.ap,
        pp = d.pp,
        stats = stats.join(" ")
    ));
    let traits: Vec<String> = o
        .traits
        .iter()
        .map(|x| {
            t!(
                if x.exp {
                    "cli.op.trait_exp"
                } else {
                    "cli.op.trait"
                },
                name = x.r#ref.name,
                rw = rw(&x.reads, &x.writes),
                desc = x.desc
            )
        })
        .collect();
    out.push(t!("cli.op.traits", list = none_or(&traits, &sep)));
    if !o.growing.is_empty() {
        let growing: Vec<String> = o
            .growing
            .iter()
            .map(|g| {
                t!(
                    "cli.op.growing_one",
                    name = g.r#ref.name,
                    have = g.have,
                    need = g.need,
                    hint = g.hint
                )
            })
            .collect();
        out.push(t!("cli.op.growing", list = growing.join(&sep)));
    }
    let skills: Vec<String> = o
        .skills
        .iter()
        .map(|s| {
            t!(
                "cli.op.skill",
                passive = if s.passive {
                    t!("cli.op.passive")
                } else {
                    String::new()
                },
                name = s.r#ref.name,
                id = s.id,
                from = s
                    .from
                    .as_ref()
                    .map(|r| t!("cli.op.skill_from", name = r.name))
                    .unwrap_or_default(),
                rw = rw(&s.reads, &s.writes),
                desc = s.desc
            )
        })
        .collect();
    out.push(t!("cli.op.skills", list = none_or(&skills, &sep)));
    // 槽里装着的人（能出战又能装配的）。
    if !o.riders.is_empty() {
        let names: Vec<String> = o.riders.iter().map(|r| r.name.clone()).collect();
        out.push(t!("cli.op.riders", names = names.join(&sep)));
    }
    // 别处给的（`mech::carry`）：生效的标签和被动，各自从哪来。
    if !o.given.is_empty() {
        out.push(t!("cli.op.given", list = given_text(&o.given)));
    }
    if let Some(h) = &o.health.heal {
        let steps: Vec<String> = h
            .steps
            .iter()
            .map(|x| t!("cli.op.heal_step", hp = x.hp, cost = x.cost))
            .collect();
        out.push(t!(
            "cli.op.heal",
            full = h.full,
            reach = h.reach,
            steps = steps.join(&sep)
        ));
    }
    if own {
        if let Some(it) = &o.equipment {
            out.push(t!(
                "cli.op.equip",
                name = it.r#ref.name,
                rw = rw(&it.reads, &it.writes),
                desc = it.desc
            ));
        }
        out.push(t!(
            "cli.op.gambits",
            on = o.gambits.iter().filter(|g| g.on).count(),
            slots = d.tactic_slots
        ));
        for (k, g) in o.gambits.iter().enumerate() {
            out.push(gambit_line(o, k + 1, g));
        }
    }
    out.join("\n")
}

fn op_short(o: &OpView) -> String {
    let mut r: Vec<Tag> = vec![];
    let mut w: Vec<Tag> = vec![];
    for (rs, ws) in o
        .skills
        .iter()
        .map(|s| (&s.reads, &s.writes))
        .chain(o.traits.iter().map(|t| (&t.reads, &t.writes)))
    {
        for x in rs {
            if !r.contains(x) {
                r.push(*x);
            }
        }
        for x in ws {
            if !w.contains(x) {
                w.push(*x);
            }
        }
    }
    let traits: Vec<String> = o
        .traits
        .iter()
        .map(|x| RefKind::Trait.mark(&x.id, &x.r#ref.name))
        .collect();
    let dash = |v: &[Tag]| {
        if v.is_empty() {
            "—".to_string()
        } else {
            tags(v)
        }
    };
    t!(
        "cli.op.short",
        id = o.id,
        name = RefKind::Op.mark(o.id, &o.r#ref.name),
        rarity = o.rarity_name,
        class = RefKind::Class.mark(&o.class_ref.id, &o.class_ref.name),
        row = row(o.front),
        hp = hp_text(o),
        atk = o.derived.atk,
        def = o.derived.def,
        spd = o.derived.spd,
        status = o.status,
        lock = if o.locked {
            t!("cli.op.lock_short")
        } else {
            String::new()
        },
        writes = dash(&w),
        reads = dash(&r),
        traits = none_or(&traits, &t!("cli.sep.list")),
        equip = o
            .equipment
            .as_ref()
            .map(|it| t!(
                "cli.op.equip_short",
                name = RefKind::Equip.mark(&it.id, &it.r#ref.name),
                rw = rw(&it.reads, &it.writes)
            ))
            .unwrap_or_default()
    )
}

// ---------------------------------------------------------------------------
// Map, board, details

/// Rows top to bottom; # owned, ! alert, * claimable, @ a place to go in, o unowned with enemies,
/// . revealed empty,
/// ? unknown, X barrier, H headquarters.
fn map(v: &View) -> String {
    // A fixed map draws only its own rectangle (board labels stay as they are).
    let (x0, y0, w, h) = v
        .bounds
        .map_or((0, 0, board::w(), board::h()), |b| (b.x, b.y, b.w, b.h));
    let mut o = String::from("    ");
    for x in x0..x0 + w {
        o.push((b'A' + x as u8) as char);
    }
    o.push('\n');
    for y in y0..y0 + h {
        o += &format!("{:>3} ", y + 1);
        for x in x0..x0 + w {
            let tv = &v.tiles[board::idx(x, y).unwrap() as usize];
            o.push(if tv.terrain == "hq" {
                'H'
            } else if tv.terrain == "barrier" {
                'X'
            } else if v.squads.iter().any(|s| s.at == tv.i) {
                'Q'
            } else if tv.alert {
                '!'
            } else if tv.owned {
                '#'
            } else if tv.claimable {
                '*'
            } else if !tv.revealed {
                '?'
            } else if v.missions.sweeps.iter().any(|s| s.tile == tv.i) {
                '@'
            } else if !tv.enemies.is_empty() {
                'o'
            } else {
                '.'
            });
        }
        o.push('\n');
    }
    o += &t!("cli.map.legend");
    o.push('\n');
    o
}

/// 曾经的用途 of a fixed map's plot, as a suffix (empty when it has none).
fn former(f: Option<&str>) -> String {
    match f {
        None => String::new(),
        Some("housing") => t!("cli.board.former_housing"),
        Some(id) => {
            let def = content().facility(id);
            let name = def
                .map(|x| RefKind::Facility.mark(id, &x.name))
                .unwrap_or_else(|| id.to_string());
            // 旧址对口: a building that makes something does better on its old plot.
            if def.is_some_and(|x| !x.output.is_empty()) {
                t!(
                    "cli.board.former_bonus",
                    name = name,
                    pct = crate::data::balance().former_bonus_bp / 100
                )
            } else {
                t!("cli.board.former", name = name)
            }
        }
    }
}

fn line(o: &mut String, s: String) {
    o.push_str(&s);
    o.push('\n');
}

/// Organisation level, experience and what each level unlocks (the web's 总部 → 组织 panel).
fn org(o: &mut String, v: &View) {
    let g = &v.org;
    line(
        o,
        match g.next {
            Some(next) => t!("cli.org.title", level = g.level, exp = g.exp, next = next),
            None => t!("cli.org.title_max", level = g.level, exp = g.exp),
        },
    );
    for p in &g.perks {
        line(
            o,
            t!(
                if p.unlocked {
                    "cli.org.perk_on"
                } else {
                    "cli.org.perk_off"
                },
                level = p.level,
                text = p.text
            ),
        );
    }
}

/// The rest of the web's 总部 page: rules, special operatives, sealed items, past cycles.
fn hq(o: &mut String, v: &View) {
    let g = &v.org;
    if v.shows(System::OrgLevel) {
        org(o, v);
    }
    if v.shows(System::Rules) {
        line(o, t!("cli.rules.title"));
    }
    for r in &g.rules {
        line(
            o,
            t!(
                if r.on {
                    "cli.rules.on"
                } else {
                    "cli.rules.off"
                },
                name = r.r#ref.name,
                id = r.id,
                desc = r.desc
            ),
        );
    }
    line(o, t!("cli.specials.title"));
    for x in &g.specials {
        line(
            o,
            t!(
                "cli.specials.one",
                name = x.r#ref.name,
                side = x.side,
                state = if x.recruited {
                    t!("cli.specials.recruited")
                } else if x.met {
                    t!("cli.specials.met")
                } else {
                    String::new()
                },
                rule = x.rule,
                hint = x.hint,
                have = x.have.min(x.need),
                need = x.need
            ),
        );
    }
    keep_lines(o, v);
    if !g.history.is_empty() {
        line(o, t!("cli.history.title"));
        if let Some(e) = &g.earlier {
            line(
                o,
                t!(
                    "cli.history.earlier",
                    n = e.cycles,
                    exp = e.exp,
                    m = e.management,
                    d = e.defense,
                    x = e.exploration,
                    best = e.best_exp
                ),
            );
        }
        for h in &g.history {
            let s = &h.summary;
            line(
                o,
                t!(
                    "cli.history.one",
                    n = s.number,
                    modifier = h
                        .modifier_ref
                        .as_ref()
                        .map_or(s.modifier.as_str(), |r| r.name.as_str()),
                    exp = s.exp,
                    m = s.management,
                    d = s.defense,
                    x = s.exploration
                ),
            );
        }
    }
}

/// The 知识库: every doctrine researched so far; the archived ones start the next cycle held.
fn library(o: &mut String, v: &View) {
    if !v.shows(System::Research) {
        return;
    }
    let r = &v.research;
    line(
        o,
        t!(
            "cli.library.title",
            n = r.archive.len(),
            slots = r.archive_slots,
            have = r.library.len(),
            total = r.total
        ),
    );
    if r.library.is_empty() {
        line(o, t!("cli.library.empty"));
    }
    for d in &r.library {
        line(
            o,
            t!(
                if d.archived {
                    "cli.library.on"
                } else {
                    "cli.library.off"
                },
                name = d.r#ref.name,
                id = d.id,
                desc = d.desc
            ),
        );
    }
}

/// Events after `since`, the latest few, each with its 战报诊断 when it has one (worked out here:
/// the view does not carry it, the web reads the report's own).
fn events(o: &mut String, state: &GameState, v: &View, since: i64) {
    let ev: Vec<_> = v.events.iter().filter(|x| x.t > since).collect();
    const SHOWN: usize = 12;
    let n = ev.len();
    line(
        o,
        if n > SHOWN {
            t!("cli.board.events_more", n = n, shown = SHOWN)
        } else {
            t!("cli.board.events", n = n)
        },
    );
    for x in ev.into_iter().take(SHOWN) {
        line(o, format!("  - {}", x.text));
        let diagnosis = state
            .events
            .iter()
            .rev()
            .find(|e| e.id == x.id)
            .and_then(|e| crate::client::api::Diagnosis::for_event(state, e));
        if let Some(d) = diagnosis {
            line(o, format!("    {}", d.text));
        }
    }
}

/// Between cycles (the web's map choice): the maps on offer, the 知识库, the 总部 page and what
/// just happened. The maps themselves are menu items.
fn between(state: &GameState, v: &View, since: i64) -> String {
    let mut o = String::new();
    line(&mut o, t!("cli.between.title", n = v.org.cycles));
    line(
        &mut o,
        t!("cli.between.maps", cycle = v.cycle, n = v.previews.len()),
    );
    library(&mut o, v);
    hq(&mut o, v);
    events(&mut o, state, v, since);
    o
}

/// 信箱里一件的内容：人、东西、资源，没有的不写。
fn parcel_text(p: &crate::client::view::ParcelView) -> String {
    let mut parts: Vec<String> = vec![];
    if !p.people.is_empty() {
        parts.push(list(&p.people));
    }
    if !p.items.is_empty() {
        let names: Vec<String> = p.items.iter().map(|r| r.name.clone()).collect();
        parts.push(list(&names));
    }
    let res = cost_text(&p.resources);
    if !res.is_empty() {
        parts.push(res);
    }
    none_or(&parts, &t!("cli.sep.item"))
}

/// 一组敌人的名字。
fn foes_text(foes: &[String]) -> String {
    list(
        &foes
            .iter()
            .filter_map(|f| crate::client::refs::of_def(f).map(|r| r.name))
            .collect::<Vec<_>>(),
    )
}

/// 一组敌人，每个带生命和攻击（按这一趟的强弱档，和网页敌人卡一样）。
fn foes_stats_text(
    state: &GameState,
    sk: &crate::mech::skirmish::Skirmish,
    k: usize,
    foes: &[String],
) -> String {
    let hurt = crate::mech::skirmish::foe_hurt(sk, k);
    list(
        &foes
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let r = crate::client::refs::of_def(f)?;
                let u = crate::mech::skirmish::foe_spec(state, sk.site, f);
                // 和别家互打留下的伤：没了的写倒下，带伤的写剩多少。
                Some(match hurt.get(i).copied().unwrap_or(0) {
                    d if d < 0 => t!("cli.board.skirmish_down", name = r.name),
                    0 => t!(
                        "cli.board.skirmish_foe",
                        name = r.name,
                        hp = u.max_hp,
                        atk = u.atk
                    ),
                    d => t!(
                        "cli.board.skirmish_foe_hurt",
                        name = r.name,
                        hp = (u.max_hp - d).max(1),
                        max = u.max_hp,
                        atk = u.atk
                    ),
                })
            })
            .collect::<Vec<_>>(),
    )
}

/// 任务的小地图（#288）：字符画（`#` 墙，`E` 入口，`@` 小队，数字是还在的敌人组）和还在的组。
fn skirmish_text(o: &mut String, state: &GameState, sk: &crate::mech::skirmish::Skirmish) {
    use crate::data::skirmish::Ground;
    let Some(map) = sk.def() else { return };
    let g = map.grid();
    line(o, t!("cli.board.skirmish", steps = sk.steps));
    let cols: String = (0..g.w).map(|x| (b'A' + x as u8) as char).collect();
    line(o, format!("    {cols}"));
    for y in 0..g.h {
        let mut row = format!("{:>3} ", y + 1);
        for x in 0..g.w {
            let Some(i) = g.idx(x, y) else { continue };
            let group = (0..map.groups.len())
                .find(|&k| sk.alive(k) && crate::mech::skirmish::group_at(map, sk, k) == Some(i));
            row.push(if sk.at == Some(i) {
                '@'
            } else if let Some(k) = group {
                char::from_digit((k as u32 + 1) % 36, 36).unwrap_or('?')
            } else {
                match map.ground(i) {
                    Ground::Wall => '#',
                    Ground::Entrance => 'E',
                    // 地形照地图里写的字画（图例在下面）。
                    Ground::Floor => map.glyph(i),
                }
            });
        }
        line(o, row);
    }
    // 地形图例：图上有的地形，写它的字和开打时给谁挂什么。
    let c = crate::data::content();
    for t in &c.terrains {
        if !g.all().any(|i| map.glyph(i) == t.glyph) {
            continue;
        }
        let tags = |v: &[(crate::data::Tag, i32)]| {
            list(
                &v.iter()
                    .map(|&(tag, n)| {
                        t!(
                            "cli.board.terrain_tag",
                            tag = crate::client::refs::tag_name(state, tag),
                            n = n
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        };
        let name = t!(&format!("cli.board.terrain.{}", t.id));
        let mut parts = Vec::new();
        if !t.both.is_empty() {
            parts.push(t!("cli.board.terrain_both", tags = tags(&t.both)));
        }
        if !t.own.is_empty() {
            parts.push(t!("cli.board.terrain_own", tags = tags(&t.own)));
        }
        if t.light > 0 {
            parts.push(t!("cli.board.terrain_light", n = t.light));
        }
        line(
            o,
            t!(
                "cli.board.terrain_line",
                glyph = t.glyph.to_string(),
                name = name,
                what = parts.join("；")
            ),
        );
    }
    // 亮着的格子（路灯、点起来的光）：趋光、怕光的组看它走。
    let lit = crate::mech::skirmish::light_mask(map, sk);
    let lit: Vec<String> = g
        .all()
        .filter(|&i| lit[i as usize])
        .map(|i| g.label(i))
        .collect();
    if !lit.is_empty() {
        line(o, t!("cli.board.skirmish_lit", cells = lit.join(" ")));
    }
    for (k, grp) in map.groups.iter().enumerate() {
        if !sk.alive(k) {
            continue;
        }
        let at = crate::mech::skirmish::group_at(map, sk, k)
            .map(|c| g.label(c))
            .unwrap_or_default();
        // 镇上的人（不和小队敌对）：名字、标签、开不开店，不写血量和警戒。
        if !crate::mech::skirmish::foe(map, sk, k) {
            let tags: Vec<String> = crate::mech::skirmish::shown_tags(map, sk, k)
                .into_iter()
                .map(|t| t.name())
                .collect();
            let mut text = t!(
                "cli.board.skirmish_person",
                n = k + 1,
                at = at,
                who = crate::mech::skirmish::group_name(map, k),
                tags = list(&tags)
            );
            if grp.shop.is_some() {
                text = t!("cli.board.skirmish_shop", line = text);
            }
            if crate::mech::skirmish::beside(map, sk, k) {
                text = t!("cli.board.skirmish_beside", line = text);
            }
            line(o, text);
            let mut heard = crate::mech::skirmish::lore_lines(map, sk, k);
            let keep = crate::data::balance().lore_shown as usize;
            heard.drain(..heard.len().saturating_sub(keep));
            if !heard.is_empty() {
                line(o, t!("cli.board.skirmish_heard", lines = heard.join("；")));
            }
            continue;
        }
        let mut text = t!(
            "cli.board.skirmish_group",
            n = k + 1,
            at = at,
            foes = foes_stats_text(state, sk, k, &crate::mech::skirmish::foe_defs(sk, k)),
            alert = grp.alert
        );
        if let Some(f) = crate::mech::skirmish::faction_of(map, sk, k) {
            text = t!(
                "cli.board.skirmish_faction",
                line = text,
                faction = f.name()
            );
        }
        // 会走的组写上行为标签（守点的和以前一样不写）。
        if grp.act != crate::data::skirmish::Act::Guard {
            let act = t!(&format!("cli.board.skirmish_act.{}", grp.act.id()));
            text = if crate::mech::skirmish::roused(sk, k) {
                t!("cli.board.skirmish_roused", line = text, act = act)
            } else {
                t!("cli.board.skirmish_calm", line = text, act = act)
            };
        }
        let reach = crate::mech::skirmish::group_reach(state, map, sk, k);
        if reach > 0 {
            text = t!("cli.board.skirmish_reach", line = text, n = reach);
        }
        if crate::mech::skirmish::can_shoot(state, map, sk, k) {
            text = t!("cli.board.skirmish_in_reach", line = text);
        }
        for m in &grp.mods {
            text = t!(
                "cli.board.skirmish_mod",
                line = text,
                m = t!(&format!("cli.board.skirmish_mod.{}", m.id()))
            );
        }
        if let Some(x) = sk.heard(k) {
            text = t!("cli.board.skirmish_heard", line = text, at = g.label(x));
        }
        if crate::mech::skirmish::stunned(sk, k) {
            text = t!("cli.board.skirmish_stunned", line = text);
        }
        line(o, text);
    }
    if let Some(b) = sk.brawls.last() {
        line(
            o,
            t!(
                "cli.board.skirmish_brawl",
                step = b.step,
                a = b.at + 1,
                b = b.with + 1,
                winner = b.winner + 1
            ),
        );
    }
    // 据点：盖好的外壳、屋里的家具、离开后每小时入账。
    if map.build {
        for (sh, items) in sk
            .shells
            .iter()
            .zip(crate::mech::skirmish::furnished(map, sk))
        {
            let cells = crate::mech::skirmish::shell_cells(map, sh);
            let name = content()
                .stronghold
                .shells
                .iter()
                .find(|d| d.id == sh.id)
                .map(|d| d.name.clone())
                .unwrap_or_default();
            let things: Vec<String> = items
                .iter()
                .map(|i| crate::data::Res::get(i).name())
                .collect();
            line(
                o,
                t!(
                    "cli.board.skirmish_shell",
                    name = name,
                    from = cells.first().map(|&c| g.label(c)).unwrap_or_default(),
                    to = cells.last().map(|&c| g.label(c)).unwrap_or_default(),
                    things = if things.is_empty() {
                        t!("cli.board.skirmish_shell_empty")
                    } else {
                        list(&things)
                    }
                ),
            );
        }
        let y = crate::mech::skirmish::keep_yield(map, sk);
        if !y.is_zero() {
            line(o, t!("cli.board.skirmish_yield", list = cost_text(&y)));
        }
    }
    // 镇上最近发生的几件事。
    let recent = sk
        .chatter
        .len()
        .saturating_sub(crate::data::balance().chatter_shown as usize);
    for c in &sk.chatter[recent..] {
        line(
            o,
            t!(
                "cli.board.skirmish_chat",
                step = c.step,
                text = crate::mech::skirmish::chat_text(map, &sk.chatter, c)
            ),
        );
    }
    if let Some(f) = sk.fights.last() {
        line(
            o,
            t!(
                "cli.board.skirmish_fight",
                at = g.label(f.at),
                step = f.step,
                n = f.groups.len()
            ),
        );
    }
}

/// 任务板上一个任务：名字、档、带几个人几件东西、家要过多久、打赢带回什么。
fn mission_text(m: &crate::client::view::MissionView) -> String {
    let mut reward: Vec<String> = m.rescue.iter().map(|r| r.name.clone()).collect();
    let res = cost_text(&m.reward);
    if !res.is_empty() {
        reward.push(res);
    }
    let foes: Vec<String> = m
        .waves
        .iter()
        .map(|w| list(&w.iter().map(|r| r.name.clone()).collect::<Vec<_>>()))
        .collect();
    t!(
        "cli.board.mission_line",
        name = m.name,
        level = m.level,
        party = m.party_max,
        items = m.items_max,
        steps = m.steps,
        foes = none_or(&foes, &t!("cli.sep.item")),
        reward = none_or(&reward, &t!("cli.sep.item"))
    )
}

pub fn board(e: &mut Engine, since: i64, opts: &Options) -> String {
    let here = e.state.here();
    let out = crate::l10n::unhide(board_text(e, since, opts));
    drop(here);
    out
}

fn board_text(e: &mut Engine, since: i64, opts: &Options) -> String {
    let _here = e.state.here();
    let v = e.view();
    let mut o = String::new();
    if v.debug {
        line(&mut o, t!("cli.board.debug"));
    }
    if v.phase != Phase::Active {
        return o + &between(&e.state, &v, since);
    }
    let res = &v.resources;
    let rate = |x: i64| format!("{:.1}", x as f64 / 100.0);
    line(
        &mut o,
        if v.pace.is_some() {
            t!(
                "cli.board.title_secs",
                time = clock_text(e.state.time - v.started_at),
                cycle = v.cycle
            )
        } else {
            t!(
                "cli.board.title",
                h = hour(e, &v),
                total = opts.hours,
                cycle = v.cycle
            )
        },
    );
    if let Some((modifier, desc)) = v.modifier_ref.as_ref().zip(v.modifier_desc.as_deref()) {
        line(
            &mut o,
            t!(
                "cli.board.climate",
                name = RefKind::Modifier.mark(&modifier.id, &modifier.name),
                desc = desc
            ),
        );
    }
    match v.mode {
        MapMode::Running => {}
        MapMode::Paused => line(&mut o, t!("cli.board.paused")),
    }
    for p in &v.mailbox {
        line(&mut o, t!("cli.board.parcel", what = parcel_text(p)));
    }
    if let Some(on) = v.missions.on.as_ref().filter(|o| o.sweep.is_some()) {
        line(
            &mut o,
            t!(
                "cli.board.sweep_on",
                tile = on.name,
                who = list(&on.people),
                steps = on.steps
            ),
        );
        if let Some(sk) = crate::mech::missions::skirmish(&e.state) {
            skirmish_text(&mut o, &e.state, sk);
        }
        if let Some(skv) = on.skirmish.as_ref() {
            party_text(&mut o, skv);
        }
    } else if let Some(on) = &v.missions.on {
        line(
            &mut o,
            t!(
                "cli.board.mission_on",
                mission = on.name,
                who = list(&on.people),
                steps = on.steps
            ),
        );
        if let Some(sk) = crate::mech::missions::skirmish(&e.state) {
            skirmish_text(&mut o, &e.state, sk);
        }
        if let Some(skv) = on.skirmish.as_ref() {
            party_text(&mut o, skv);
        }
    }
    for m in &v.missions.board {
        line(&mut o, t!("cli.board.mission", what = mission_text(m)));
    }
    for x in &v.missions.sweeps {
        let text = if x.revisit {
            t!(
                "cli.board.place",
                name = x.name,
                tile = x.label,
                level = x.level,
                n = x.groups
            )
        } else {
            t!(
                "cli.board.sweep",
                name = x.name,
                tile = x.label,
                level = x.level,
                n = x.groups
            )
        };
        let text = if x.yields.is_zero() {
            text
        } else {
            t!(
                "cli.board.place_yield",
                line = text,
                list = cost_text(&x.yields)
            )
        };
        line(&mut o, text);
    }
    if let Some(h) = &v.hint {
        line(&mut o, t!("cli.board.hint", text = h.text));
    }
    if let Some(g) = &v.goal {
        match g.tile.filter(|_| g.stalled) {
            Some(tile) => line(
                &mut o,
                t!(
                    "cli.board.goal_stalled",
                    text = g.text,
                    tile = crate::data::board::label(tile)
                ),
            ),
            None => line(&mut o, t!("cli.board.goal", text = g.text)),
        }
        if let Some(w) = &g.why {
            line(&mut o, t!("cli.board.goal_why", text = w.text));
            if let Some(f) = &w.fix {
                line(&mut o, t!("cli.board.goal_fix", text = f));
            }
        }
    }
    // A fast map counts per minute and leaves out what it has none of; a random map keeps the
    // old hourly line.
    let per_min = v.pace.is_some_and(|p| p.hour_secs() < 3600);
    // The stock line holds every resource without a line of its own; one with its own line
    // (`aside`) gets it once its system is open.
    let aside = |r: Res| r.def().aside.is_some_and(|sys| v.shows(sys));
    if per_min {
        let rate_min = |x: i64| format!("{:.1}", x as f64 / 6000.0);
        let mut parts = vec![];
        for r in Res::all() {
            let (have, income) = (res[r], v.income[r.idx()]);
            if aside(r) {
                continue;
            }
            if r.is(ResRole::Currency) || have > 0 || income > 0 {
                parts.push(t!(
                    "cli.board.res_item",
                    name = r.said(),
                    n = have,
                    rate = rate_min(income)
                ));
            }
        }
        line(&mut o, t!("cli.board.res_min", list = parts.join(" ")));
        for r in Res::all().filter(|&r| aside(r)) {
            line(
                &mut o,
                t!(
                    "cli.board.res_aside_min",
                    name = r.said(),
                    n = res[r],
                    rate = rate_min(v.income[r.idx()])
                ),
            );
        }
    } else {
        let stock = || Res::all().filter(|r| r.def().aside.is_none());
        let have: Vec<String> = stock().map(|r| res_item(r, res[r])).collect();
        let rates: Vec<String> = stock()
            .map(|r| t!("cli.board.res_rate", rate = rate(v.income[r.idx()])))
            .collect();
        line(
            &mut o,
            t!(
                "cli.board.res",
                list = have.join(" "),
                rates = rates.join("/")
            ),
        );
        for r in Res::all().filter(|r| r.def().aside.is_some()) {
            let income = v.income[r.idx()];
            if res[r] > 0 || income > 0 || aside(r) {
                line(
                    &mut o,
                    t!(
                        "cli.board.res_aside",
                        name = r.said(),
                        n = res[r],
                        rate = rate(income),
                        cap = v.storage_cap[r]
                    ),
                );
            }
        }
    }
    if v.med_line.is_open() {
        let m = &*v.med_line;
        line(
            &mut o,
            t!(
                if m.on {
                    "cli.board.med_line_on"
                } else {
                    "cli.board.med_line_off"
                },
                pct = m.below_pct,
                reserve = m.reserve,
                short = if m.short {
                    t!("cli.board.med_line_short")
                } else {
                    String::new()
                }
            ),
        );
        if m.rest_bp > 0 {
            line(
                &mut o,
                t!(
                    "cli.board.rest",
                    pct = crate::client::glossary::pct(m.rest_bp)
                ),
            );
        }
    }
    let cap = &v.storage_cap;
    let stock = || Res::all().filter(|r| r.def().aside.is_none());
    // With systems still locked the storage cap only matters once a stock gets near it.
    let near_cap = stock().any(|r| res[r] * 2 >= cap[r]);
    if v.locked.is_empty() || near_cap {
        let list: Vec<String> = stock()
            .map(|r| {
                t!(
                    "cli.board.cap_item",
                    name = r.said(),
                    n = cap[r],
                    full = if res[r] >= cap[r] {
                        t!("cli.board.cap_full")
                    } else {
                        String::new()
                    }
                )
            })
            .collect();
        line(&mut o, t!("cli.board.cap", list = list.join(" ")));
    }
    if v.power.is_open() {
        line(
            &mut o,
            t!(
                "cli.board.power",
                supply = v.power.0,
                demand = v.power.1,
                eff = v.power.2 / 100
            ),
        );
    }
    if v.threat.is_open() {
        line(
            &mut o,
            t!(
                "cli.board.threat",
                threat = v.threat.value,
                level = format!("{:.1}", v.threat.level_bp as f64 / 10_000.0),
                mult = v.threat.strength_bp / 100,
                next = v.threat.next
            ),
        );
    }
    let alerts: Vec<String> = v
        .tiles
        .iter()
        .filter(|x| x.alert)
        .map(|x| board::said(x.i))
        .collect();
    let st = &e.state.cycle.stats;
    if !v.threat.is_open() {
        // No surges yet: how far and how long the border is does not matter.
        line(
            &mut o,
            t!(
                "cli.board.land_short",
                owned = v.tiles.iter().filter(|x| x.owned).count()
            ),
        );
    } else {
        line(
            &mut o,
            t!(
                "cli.board.land",
                owned = v.tiles.iter().filter(|x| x.owned).count(),
                ring = st.max_ring,
                border = v.border_count,
                held = st.surges_held,
                lost = st.surges_lost,
                alerts = alerts.len(),
                list = if alerts.is_empty() {
                    String::new()
                } else {
                    t!("cli.paren", x = alerts.join(" "))
                }
            ),
        );
    }
    if !v.depot_refs.is_empty() {
        let names: Vec<String> = v
            .depot_refs
            .iter()
            .map(|d| RefKind::Facility.mark(&d.id, &d.name))
            .collect();
        line(
            &mut o,
            t!("cli.board.depot", list = names.join(&t!("cli.sep.comma"))),
        );
    }
    if let (Some(p), true) = (&v.claim_price, v.shows(System::Claim)) {
        line(
            &mut o,
            t!("cli.board.claim_price", cost = cost_text(p))
                + &crate::mech::cost::shortfall_reason(&v.resources, p)
                    .map(|reason| t!("cli.shortfall_suffix", reason = reason))
                    .unwrap_or_default(),
        );
    }
    let lost: Vec<String> = TideView::attacks(&v.tide)
        .filter(|x| !x.held)
        .map(|x| {
            t!(
                "cli.board.lost_one",
                tile = board::said(x.tile),
                h = (x.t - v.time + 3599) / 3600,
                wave = x.lost_wave.unwrap_or(0),
                waves = x.total_waves,
                before = x.warden_before,
                after = x.warden_after
            )
        })
        .collect();
    if v.tide.is_open() && wait_unit(&v) < 3600 {
        // A fast map (the tutorial): every tide coming, by the second, where from and how it goes.
        let each: Vec<String> = TideView::attacks(&v.tide)
            .take(4)
            .map(|x| {
                t!(
                    "cli.board.tide_one_secs",
                    tile = board::said(x.tile),
                    when = clock_text((x.t - v.time).max(0)),
                    from = board::said(x.source),
                    result = if x.held {
                        t!("cli.board.tide_holds")
                    } else {
                        t!(
                            "cli.board.tide_falls",
                            wave = x.lost_wave.unwrap_or(0),
                            waves = x.total_waves,
                            before = x.warden_before,
                            after = x.warden_after
                        )
                    }
                )
            })
            .collect();
        line(
            &mut o,
            t!(
                "cli.board.tide_secs",
                span = clock_text(e.state.cycle.pace().tide_horizon),
                n = TideView::attacks(&v.tide).count(),
                lost = lost.len(),
                list = if each.is_empty() {
                    String::new()
                } else {
                    t!("cli.colon_list", list = each.join(&t!("cli.sep.item")))
                }
            ),
        );
    } else if v.tide.is_open() {
        line(
            &mut o,
            t!(
                "cli.board.tide",
                h = e.state.cycle.pace().tide_horizon / 3600,
                n = TideView::attacks(&v.tide).count(),
                lost = lost.len(),
                list = if lost.is_empty() {
                    String::new()
                } else {
                    t!(
                        "cli.colon_list",
                        list = lost
                            .into_iter()
                            .take(8)
                            .collect::<Vec<_>>()
                            .join(&t!("cli.sep.item"))
                    )
                }
            ),
        );
    }
    // 守城时入场：接下来几次来潮打到的格子，各有哪些建筑入场。
    if v.tide.is_open() {
        let mut seen: Vec<Cell> = Vec::new();
        for x in TideView::attacks(&v.tide) {
            if seen.contains(&x.tile) || seen.len() >= 4 {
                continue;
            }
            seen.push(x.tile);
            if let Some(tv) = v.tiles.iter().find(|tv| tv.i == x.tile) {
                if !tv.muster.is_empty() {
                    line(
                        &mut o,
                        t!(
                            "cli.board.muster",
                            tile = board::said(x.tile),
                            list = muster_list(&tv.muster)
                        ),
                    );
                }
            }
        }
    }
    if v.results.is_open() {
        line(
            &mut o,
            t!(
                "cli.board.score",
                total = v.results.total,
                m = v.results.management,
                d = v.results.defense,
                x = v.results.exploration
            ),
        );
        if !v.results.lines.is_empty() {
            let l: Vec<String> = v
                .results
                .lines
                .iter()
                .map(|(k, n)| format!("{k}{n}"))
                .collect();
            line(
                &mut o,
                t!(
                    "cli.board.score_lines",
                    lines = l.join(&t!("cli.sep.comma"))
                ),
            );
        }
    }
    let g = &v.org;
    if v.shows(System::OrgLevel) {
        line(
            &mut o,
            match g.next {
                Some(next) => t!("cli.board.org", level = g.level, exp = g.exp, next = next),
                None => t!("cli.board.org_max", level = g.level, exp = g.exp),
            },
        );
    }
    line(&mut o, t!("cli.board.map"));
    o += &map(&v);
    line(&mut o, t!("cli.board.squads"));
    for s in &v.squads {
        let members: Vec<String> = s.members.iter().map(|id| op_name(&v, *id)).collect();
        let route: Vec<String> = s.route.iter().map(|x| board::said(*x)).collect();
        let last = s
            .last
            .as_ref()
            .map(|trip| {
                let r: Vec<String> = trip
                    .results
                    .iter()
                    .map(|x| format!("{}{}", board::said(x.tile), outcome(Some(x.outcome))))
                    .collect();
                let mut text = if trip.patrol {
                    t!(
                        "cli.board.trip_patrol",
                        loot = match cost_text(&trip.loot) {
                            x if x.is_empty() => res_item(Res::with(ResRole::Currency), 0),
                            x => x,
                        }
                    )
                } else if r.is_empty() {
                    t!("cli.board.trip_none", outcome = outcome(Some(trip.outcome)))
                } else {
                    t!(
                        "cli.board.trip",
                        outcome = outcome(Some(trip.outcome)),
                        results = r.join(" ")
                    )
                };
                if trip.forced {
                    text += &t!("cli.board.trip_forced");
                }
                if let Some(st) = &trip.stopped {
                    text += &t!(
                        if st.low_hp {
                            "cli.board.stopped_hp"
                        } else {
                            "cli.board.stopped"
                        },
                        tile = board::said(st.tile),
                        outcome = outcome(st.outcome),
                        foes = foes_of(&v.tiles[st.tile as usize])
                    );
                }
                if let Some(d) = &trip.diagnosis {
                    text += &t!("cli.route.diagnosis", text = d.text);
                }
                if !trip.healed_at.is_empty() {
                    let at: Vec<String> = trip.healed_at.iter().map(|x| board::said(*x)).collect();
                    text += &t!("cli.board.route_healed", tiles = at.join(" "));
                }
                if !trip.passed.is_empty() {
                    let at: Vec<String> = trip
                        .passed
                        .iter()
                        .map(|x| {
                            t!(
                                "cli.route.pass_item",
                                tile = board::said(x.tile),
                                name = RefKind::Reaction.mark(&x.id, &x.r#ref.name)
                            )
                        })
                        .collect();
                    text += &t!(
                        "cli.board.route_passed",
                        list = at.join(&t!("cli.sep.list"))
                    );
                }
                text
            })
            .unwrap_or_else(|| t!("cli.board.never"));
        let state = if s.force {
            t!("cli.board.force_next")
        } else if let Some(d) = s.running.as_ref().and_then(|r| r.deploy_secs) {
            t!("cli.board.deploying", mins = d / 60)
        } else if s.running.is_some() {
            t!("cli.board.on_road")
        } else if let Some(w) = &s.walk {
            let to = *w.path.last().expect("a walk has a path");
            t!(
                "cli.board.walking",
                tile = board::said(to),
                n = w.path.len() - 1
            )
        } else if v.tiles.iter().any(|t| t.terrain == "hq" && t.i != s.at) {
            t!("cli.board.stands", tile = board::said(s.at))
        } else if let Some(w) = &s.wait {
            t!("cli.board.waiting", why = w.text)
        } else if !s.members.is_empty()
            && s.members.iter().all(|id| {
                v.operatives
                    .iter()
                    .find(|o| o.id == *id)
                    .is_some_and(|o| o.health.down)
            })
        {
            t!("cli.board.all_down")
        } else {
            t!("cli.board.ready")
        };
        let stale = !s.route.is_empty()
            && s.route
                .iter()
                .all(|x| v.tiles[*x as usize].owned || v.tiles[*x as usize].claimable);
        line(
            &mut o,
            t!(
                "cli.board.squad",
                name = RefKind::Squad.mark(s.id, &s.r#ref.name),
                id = s.id,
                members = if members.is_empty() {
                    t!("cli.board.nobody_hint")
                } else {
                    list(&members)
                },
                route = if route.is_empty() && !s.parked.is_empty() {
                    let kept: Vec<String> = s.parked.iter().map(|x| board::said(*x)).collect();
                    t!("cli.board.parked", route = kept.join("→"))
                } else if route.is_empty() {
                    t!("cli.board.no_route")
                } else {
                    route.join("→")
                },
                stale = (if s.queued.is_empty() {
                    String::new()
                } else {
                    let q: Vec<String> = s.queued.iter().map(|x| board::said(*x)).collect();
                    t!("cli.board.queued", route = q.join("→"))
                }) + &if s.once && !s.loop_route.is_empty() {
                    let kept: Vec<String> = s.loop_route.iter().map(|x| board::said(*x)).collect();
                    t!("cli.board.once_then_loop", route = kept.join("→"))
                } else if s.once {
                    t!("cli.board.once")
                } else if !route.is_empty() && stale {
                    t!("cli.board.stale")
                } else {
                    String::new()
                } + &pending_text(&v, s),
                state = state,
                last = last
            ),
        );
        if !s.members.is_empty() {
            line(
                &mut o,
                t!("cli.board.formation", cells = formation_text(&v, &s.cells)),
            );
        }
        if !s.given.is_empty() {
            line(
                &mut o,
                t!("cli.board.squad_given", list = given_text(&s.given)),
            );
        }
        if let Some(p) = &s.pending_cells {
            line(
                &mut o,
                t!("cli.board.formation_later", cells = formation_text(&v, p)),
            );
        }
        if !s.refits.is_empty() {
            line(&mut o, refits_text(&v, s));
        }
        if let Some(l) = e.squad_laps().get(&s.id).cloned() {
            line(&mut o, laps_line(&l));
        }
        if let Some(net) = net_line(s, per_min) {
            line(&mut o, net);
        }
    }
    let front: Vec<String> = v
        .tiles
        .iter()
        .filter(|x| {
            x.revealed
                && !x.owned
                && x.terrain != "barrier"
                && board::neighbors(x.i).any(|n| v.tiles[n as usize].owned)
        })
        .map(|x| {
            t!(
                // A fixed map's tiles carry their own level (档), not a ring.
                if v.bounds.is_some() {
                    "cli.board.front_tile_level"
                } else {
                    "cli.board.front_tile"
                },
                tile = board::said(x.i),
                ring = x.ring,
                terrain = terrain(x.terrain),
                warden = x.warden,
                claim = if x.claimable {
                    t!("cli.board.claimable")
                } else {
                    String::new()
                } + &former(x.former_id())
            )
        })
        .collect();
    line(&mut o, t!("cli.board.front", tiles = front.join(" ")));
    departments(&mut o, &v);
    line(
        &mut o,
        if v.shows(System::Hire) {
            t!(
                "cli.board.roster",
                n = v.operatives.len(),
                cap = v.roster_cap
            )
        } else {
            t!("cli.board.roster_nocap")
        },
    );
    for op in &v.operatives {
        line(&mut o, op_short(op));
    }
    let stash: Vec<String> = v
        .inventory
        .iter()
        .map(|x| RefKind::Equip.mark(&x.id, &x.r#ref.name))
        .collect();
    if v.shows(System::Equipment) {
        line(
            &mut o,
            if stash.is_empty() {
                t!("cli.board.stash_empty")
            } else {
                t!("cli.board.stash", n = stash.len(), list = list(&stash))
            },
        );
    }
    // 工坊造装备、拆装备。
    if v.shows(System::Craft) && !v.crafts.recipes.is_empty() {
        let recipes: Vec<String> = v
            .crafts
            .recipes
            .iter()
            .map(|r| {
                t!(
                    "cli.board.recipe",
                    item = RefKind::Equip.mark(&r.item.id, &r.item.r#ref.name),
                    cost = cost_text(&r.cost),
                    desc = r.item.desc
                )
            })
            .collect();
        line(
            &mut o,
            t!(
                "cli.board.crafts",
                facility = v.crafts.recipes[0].facility_ref.name,
                list = recipes.join(&t!("cli.sep.item")),
                salvage = v.crafts.salvage.as_ref().map(cost_text).unwrap_or_default()
            ),
        );
    }
    // The reaction codex can open before research does (the tutorial's first reaction): then
    // only the held doctrines and the codex.
    let research = v.shows(System::Research);
    if research || v.shows(System::Codex) {
        let r = &v.research;
        if !research {
            line(&mut o, t!("cli.board.doctrines_held", n = r.held.len()));
        }
        if research {
            line(
                &mut o,
                t!(
                    "cli.board.doctrines",
                    n = r.held.len(),
                    left = r.left,
                    cost = r.cost,
                    step = r.step
                ),
            );
        }
        let supplied = crate::mech::routine::supplied(&e.state);
        let carries = e.glossary().carries;
        for d in &r.held {
            line(
                &mut o,
                t!(
                    "cli.board.doctrine",
                    name = RefKind::Doctrine.mark(&d.id, &d.r#ref.name),
                    desc = d.desc
                ) + &carry_read(&carries, &format!("doctrine.{}", d.id), &supplied),
            );
        }
        if let Some(ring) = r.unlock_ring.filter(|_| research) {
            line(
                &mut o,
                t!("cli.board.doctrine_unlock", ring = ring, n = r.unlock_count),
            );
        }
        if !r.offers.is_empty() && opts.research {
            line(&mut o, t!("cli.board.offers"));
        }
        line(&mut o, codex_found(&r.found));
        routine_lines(&mut o, &e.routine());
    }
    if v.shows(System::Armory) {
        let pct = |target: crate::data::ArmoryTarget| {
            let (hp, atk) = crate::mech::armory::total_bp(&e.state.cycle.armory, target);
            ((hp - 10_000) / 100, (atk - 10_000) / 100)
        };
        let (shp, satk) = pct(crate::data::ArmoryTarget::Squad);
        let (mhp, matk) = pct(crate::data::ArmoryTarget::Militia);
        line(
            &mut o,
            t!(
                "cli.board.armory",
                satk = satk,
                shp = shp,
                matk = matk,
                mhp = mhp
            ),
        );
        for a in &v.armory {
            let next = match a.next.as_str() {
                "level" => t!("cli.armory.next.level", cost = cost_text(&a.cost)),
                "breakthrough" => t!("cli.armory.next.breakthrough", cost = cost_text(&a.cost)),
                _ => t!("cli.armory.next.maxed"),
            };
            line(
                &mut o,
                t!(
                    "cli.board.armory_track",
                    name = a.r#ref.name,
                    level = a.level,
                    max = a.max,
                    breaks = a.breaks,
                    next = next
                ),
            );
        }
    }
    line(&mut o, t!("cli.board.districts"));
    let empty: Vec<String> = v
        .districts
        .iter()
        .filter(|d| d.owned > 0 && d.population == 0 && d.housing == 0)
        .map(|d| {
            t!(
                "cli.board.district_color",
                name = d.r#ref.name,
                color = color_name(d.color)
            )
        })
        .collect();
    for d in v
        .districts
        .iter()
        .filter(|d| d.owned > 0 && (d.population > 0 || d.housing > 0))
    {
        line(
            &mut o,
            t!(
                // No surges yet: no militia to speak of.
                if v.threat.is_open() {
                    "cli.board.district"
                } else {
                    "cli.board.district_quiet"
                },
                name = d.r#ref.name,
                color = color_name(d.color),
                owned = d.owned,
                total = d.total,
                pop = d.population,
                housing = d.housing,
                unhoused = if d.unhoused > 0 {
                    t!("cli.board.unhoused", n = d.unhoused)
                } else {
                    String::new()
                },
                employed = d.employed,
                militia = d.militia,
                trust = d.trust,
                target = d.trust_target,
                policy = d
                    .policy
                    .as_ref()
                    .map(|p| {
                        let name = content().policy(p).map_or(p.clone(), |x| x.name.clone());
                        t!("cli.board.policy", p = name)
                    })
                    .unwrap_or_default()
                    + &if d.formal {
                        String::new()
                    } else {
                        t!("cli.board.side_street")
                    }
            ),
        );
        // 街区专精: per category, how many count and what the tier reached pays.
        for sp in &d.specialty {
            let pays = if sp.tier == 0 {
                t!("cli.board.specialty_none")
            } else {
                t!(
                    "cli.board.specialty_pays",
                    tier = sp.tier,
                    output = sp.output_bp / 100,
                    trust = sp.trust,
                    militia = sp.militia_pct
                )
            };
            let next = sp
                .next
                .map(|n| t!("cli.board.specialty_next", n = n))
                .unwrap_or_default();
            line(
                &mut o,
                t!(
                    "cli.board.specialty",
                    name = sp.r#ref.name,
                    count = sp.count,
                    pays = pays,
                    next = next
                ),
            );
        }
    }
    if !empty.is_empty() {
        line(
            &mut o,
            t!(
                "cli.board.empty_districts",
                n = empty.len(),
                list = list(&empty)
            ),
        );
    }
    let mut built: std::collections::BTreeMap<String, usize> = Default::default();
    for x in v
        .tiles
        .iter()
        .filter(|x| x.owned && x.usage_id() != "housing" && x.usage_id() != "hq")
    {
        if x.terrain == "city" || x.usage_id() != "none" {
            *built.entry(x.usage_id().to_owned()).or_default() += 1;
        }
    }
    let names: Vec<String> = built
        .iter()
        .map(|(k, n)| {
            // From the content, not the build menu: a scripted building stands before building
            // is open.
            let name = content()
                .facility(k)
                .map(|f| f.name.clone())
                .unwrap_or(k.clone());
            t!("cli.board.facility_count", name = name, n = n)
        })
        .collect();
    line(
        &mut o,
        t!("cli.board.facilities", list = none_or(&names, " ")),
    );
    // 建筑升级: the buildings above their first level, by tile.
    let raised: Vec<String> = v
        .tiles
        .iter()
        .filter_map(|x| Some((x, x.upgrade.as_ref().filter(|u| u.level > 1)?)))
        .map(|(x, u)| {
            let name = content()
                .facility(x.usage_id())
                .map(|f| f.name.clone())
                .unwrap_or(x.usage_id().to_owned());
            t!(
                "cli.board.raised_one",
                tile = board::said(x.i),
                name = name,
                level = u.level,
                pct = u.pct
            )
        })
        .collect();
    if !raised.is_empty() {
        line(
            &mut o,
            t!("cli.board.raised", list = raised.join(&t!("cli.sep.comma"))),
        );
    }
    // 随队的建筑: buildings that can march with a squad (or could, carrying the right thing).
    unit_lines(&mut o, &v);
    // 范围光环: tiles that carry a plot mark given from around, by mark.
    let marked: Vec<String> = v
        .tiles
        .iter()
        .filter(|x| !x.given_marks.is_empty())
        .map(|x| {
            t!(
                "cli.board.marked_tile",
                tile = board::said(x.i),
                list = given_marks_text(&x.given_marks)
            )
        })
        .collect();
    if !marked.is_empty() {
        line(
            &mut o,
            t!("cli.board.marked", list = marked.join(&t!("cli.sep.list"))),
        );
    }
    // 原位留着: tiles kept for a building out with a squad.
    for x in v.tiles.iter().filter(|x| x.kept_for.is_some()) {
        let name = x.kept_for.map(|id| op_name(&v, id)).unwrap_or_default();
        line(
            &mut o,
            t!("cli.board.kept", tile = board::said(x.i), name = name),
        );
    }
    // 钉子: the buildings 自动摆放 leaves where they are.
    let pinned: Vec<String> = v
        .tiles
        .iter()
        .filter(|x| x.pinned)
        .map(|x| {
            let name = content()
                .facility(x.usage_id())
                .map(|f| f.name.clone())
                .unwrap_or(x.usage_id().to_owned());
            t!("cli.board.pinned_one", tile = board::said(x.i), name = name)
        })
        .collect();
    if !pinned.is_empty() {
        line(
            &mut o,
            t!("cli.board.pinned", list = pinned.join(&t!("cli.sep.comma"))),
        );
    }
    // 邻格联动: which buildings gain or lose from what stands next to them.
    let linked: Vec<String> = v
        .tiles
        .iter()
        .flat_map(|x| x.links.iter().map(move |l| (x, l)))
        .map(|(x, l)| {
            let name = content()
                .facility(x.usage_id())
                .map(|f| f.name.clone())
                .unwrap_or(x.usage_id().to_owned());
            t!(
                if l.pct >= 0 {
                    "cli.board.link_up"
                } else {
                    "cli.board.link_down"
                },
                tile = board::said(x.i),
                name = name,
                near = board::said(l.near),
                category = l.category_ref.name,
                pct = l.pct.abs()
            )
        })
        .collect();
    if !linked.is_empty() {
        line(
            &mut o,
            t!("cli.board.links", list = linked.join(&t!("cli.sep.comma"))),
        );
    }
    // 守城时撑：每座建筑在来潮打到哪几格时入场。
    let held: Vec<String> = v
        .tiles
        .iter()
        .filter(|x| !x.holds.is_empty())
        .map(|x| {
            let name = content()
                .facility(x.usage_id())
                .map(|f| f.name.clone())
                .unwrap_or(x.usage_id().to_owned());
            t!(
                "cli.board.holds_one",
                tile = board::said(x.i),
                name = name,
                tiles = hold_tiles(&x.holds)
            )
        })
        .collect();
    if !held.is_empty() {
        line(
            &mut o,
            t!("cli.board.holds", list = held.join(&t!("cli.sep.item"))),
        );
    }
    // The ones held back by the district's specialty, so the way forward is visible.
    let held = v
        .tiles
        .iter()
        .filter_map(|x| x.upgrade.as_ref()?.needs_tier)
        .count();
    if held > 0 {
        line(&mut o, t!("cli.board.upgrade_held", n = held));
    }
    events(&mut o, &e.state, &v, since);
    if !v.pending.is_empty() {
        line(&mut o, t!("cli.board.pending"));
        for p in v.pending.iter().take(8) {
            line(&mut o, format!("  - {}", p.text));
        }
    }
    matters_lines(&mut o, &v);
    next_lines(&mut o, &v);
    o
}

/// 格子上的事（视图每格的 `matters`，和待办条同一份来源）：“H6 告急、来潮会失守；I7 停工”。
fn matters_lines(o: &mut String, v: &View) {
    let items: Vec<String> = v
        .tiles
        .iter()
        .filter(|x| !x.matters.is_empty())
        .map(|x| {
            let names: Vec<String> = x.matters.iter().map(|m| m.name.clone()).collect();
            t!(
                "cli.board.matter_tile",
                tile = x.r#ref.name,
                kinds = list(&names)
            )
        })
        .collect();
    if items.is_empty() {
        return;
    }
    line(o, t!("cli.board.matters"));
    line(o, format!("  {}", items.join(&t!("cli.sep.item"))));
}

/// 地块详情里这一格的事，每件一行：短名和详情。
fn matter_detail(o: &mut String, ms: &[crate::client::matters::MatterView]) {
    for m in ms {
        line(o, t!("cli.term.tile_matter", name = m.name, text = m.text));
    }
}

/// 收束时留下的：封存的装备和带走的人（总部信息里）。
fn keep_lines(o: &mut String, v: &View) {
    let sealed: Vec<String> = v
        .sealed
        .iter()
        .map(|x| t!("cli.sealed_item", name = x.r#ref.name, id = x.id))
        .collect();
    if v.shows(System::Retire) {
        line(
            o,
            t!(
                "cli.sealed",
                n = sealed.len(),
                slots = v.org.sealed_slots,
                list = none_or(&sealed, &t!("cli.sep.list"))
            ),
        );
    }
    if v.shows(System::Collapse) {
        line(
            o,
            match &v.org.carry {
                Some(c) => t!(
                    "cli.carry.picked",
                    id = c.op,
                    name = c.op_ref.name,
                    traits = none_or(
                        &c.trait_refs
                            .iter()
                            .map(|r| r.name.clone())
                            .collect::<Vec<_>>(),
                        &t!("cli.sep.list")
                    )
                ),
                None => t!("cli.carry.none"),
            },
        );
    }
}

/// The departments: founded, ready, or how far along (with what founding costs).
fn departments(o: &mut String, v: &View) {
    if v.departments.is_empty() {
        return;
    }
    line(o, t!("cli.board.departments"));
    for d in &v.departments {
        let cost = if cost_text(&d.cost).is_empty() {
            t!("cli.board.dept_free")
        } else {
            cost_text(&d.cost)
        };
        line(
            o,
            if d.founded {
                t!(
                    "cli.board.dept_founded",
                    name = RefKind::Department.mark(&d.id, &d.r#ref.name),
                    desc = d.desc
                )
            } else if d.can_found {
                t!(
                    "cli.board.dept_ready",
                    name = RefKind::Department.mark(&d.id, &d.r#ref.name),
                    cost = cost,
                    desc = d.desc
                )
            } else if d.ready {
                t!(
                    "cli.board.dept_ready_short",
                    name = RefKind::Department.mark(&d.id, &d.r#ref.name),
                    cost = cost,
                    desc = d.desc
                )
            } else {
                t!(
                    "cli.board.dept_progress",
                    name = RefKind::Department.mark(&d.id, &d.r#ref.name),
                    cond = d.cond,
                    have = d.have,
                    need = d.need,
                    cost = cost,
                    desc = d.desc
                )
            },
        );
    }
}

/// The unlocks the player is working toward (none when everything is open).
fn next_lines(o: &mut String, v: &View) {
    if v.next.is_empty() {
        return;
    }
    line(o, t!("cli.board.next"));
    for n in &v.next {
        line(
            o,
            t!(
                "cli.board.next_item",
                name = n.r#ref.name,
                cond = n.cond,
                have = n.have,
                need = n.need,
                hint = n.hint
            ),
        );
    }
}

/// 本局套路：成形的，其余的反应照图鉴写（见过的写效果，没见过的只写传闻）。判断全在
/// `mech::routine`，这里只排版；“差一半、谁能补”不写（不替玩家算）。
fn routine_lines(o: &mut String, r: &crate::client::routine::RoutineView) {
    use crate::client::routine::{RoutineEntry, SideView};
    let side = |s: &SideView| {
        let mut who: Vec<String> = s.grouped.clone();
        if !s.foes.is_empty() {
            who.push(t!(
                "cli.routine.foes",
                tag = s.tag.r#ref.name,
                names = list(&s.foes)
            ));
        }
        t!(
            "cli.routine.side",
            tag = s.tag.r#ref.name,
            who = who.join(&t!("cli.routine.lack_sep"))
        )
    };
    let head = |key: &str, x: &RoutineEntry| {
        t!(
            key,
            name = x.name,
            a = x.a.tag.r#ref.name,
            b = x.b.tag.r#ref.name,
            text = if x.seen {
                x.text.clone()
            } else {
                t!("cli.routine.rumor", text = x.text)
            },
            n = x.this_cycle,
            total = x.total
        )
    };
    line(o, t!("cli.routine.title"));
    if r.formed.is_empty() {
        line(o, t!("cli.routine.none"));
    }
    for x in &r.formed {
        line(o, head("cli.routine.formed", x));
        line(o, side(&x.a));
        line(o, side(&x.b));
        if !x.boosts.is_empty() {
            line(
                o,
                t!(
                    "cli.routine.boosts",
                    list = x.boosts_grouped.join(&t!("cli.routine.lack_sep"))
                ),
            );
        }
    }
    if !r.rest.is_empty() {
        line(o, t!("cli.routine.rest_title"));
    }
    for c in &r.rest {
        line(
            o,
            if c.seen {
                t!(
                    "cli.board.codex_seen",
                    a = c.a.tag.r#ref.name,
                    b = c.b.tag.r#ref.name,
                    name = c.name,
                    text = c.text,
                    n = c.this_cycle
                )
            } else {
                t!("cli.board.codex_rumor", text = c.text)
            },
        );
    }
}

/// 研究的牌、候选人身上的套路标记（“补全：短路”“加强：锁定”），接在菜单那一行后面。
fn marks_suffix(marks: Option<&Vec<crate::client::routine::MarkView>>) -> String {
    match marks {
        Some(m) if !m.is_empty() => {
            let l: Vec<String> = m.iter().map(|x| x.label.clone()).collect();
            t!("cli.menu.marks", marks = list(&l))
        }
        _ => String::new(),
    }
}

/// Full skill and trait text (with equipment), candidates, the stash, facilities, policies, the
/// 总部 page (organisation, rules, special operatives, sealed items, past cycles), the 知识库
/// and the command reference.
pub fn info(e: &mut Engine) -> String {
    let here = e.state.here();
    let out = crate::l10n::unhide(info_text(e));
    drop(here);
    out
}

fn info_text(e: &mut Engine) -> String {
    let _here = e.state.here();
    let v = e.view();
    let mut o = String::new();
    line(&mut o, t!("cli.info.ops"));
    for op in &v.operatives {
        line(&mut o, op_line(op, true));
    }
    if !v.candidates.is_empty() {
        line(&mut o, t!("cli.info.candidates"));
        for c in &v.candidates {
            line(&mut o, op_line(&c.op, false) + &familiar(c));
        }
    }
    if v.shows(System::Equipment) {
        line(&mut o, t!("cli.info.stash", n = v.inventory.len()));
        if v.inventory.is_empty() {
            line(&mut o, t!("cli.info.stash_empty"));
        }
        for it in &v.inventory {
            line(
                &mut o,
                t!(
                    "cli.info.stash_item",
                    name = it.r#ref.name,
                    id = it.id,
                    rw = rw(&it.reads, &it.writes),
                    desc = it.desc
                ),
            );
        }
    }
    let supplied = crate::mech::routine::supplied(&e.state);
    let carries = e.glossary().carries;
    if v.shows(System::Build) {
        line(&mut o, t!("cli.info.facilities"));
        for f in v.facilities.iter().filter(|f| f.visible) {
            line(
                &mut o,
                t!(
                    "cli.info.facility",
                    name = f.r#ref.name,
                    jobs = f.jobs,
                    power = f.power,
                    cost = build_cost_text(&f.cost),
                    desc = f.desc
                ) + &carry_read(&carries, &format!("facility.{}", f.id), &supplied)
                    + &defend_rows_text(&f.defend)
                    + &crate::mech::cost::shortfall_reason(&v.resources, &f.cost)
                        .map(|reason| t!("cli.shortfall_suffix", reason = reason))
                        .unwrap_or_default(),
            );
        }
    }
    line(
        &mut o,
        t!(
            "cli.info.colors",
            json = serde_json::to_string(&Command::PaintDistrict {
                district: 0,
                color: 0
            })
            .unwrap()
        ),
    );
    for (k, x) in content().district_colors.iter().enumerate() {
        line(
            &mut o,
            t!("cli.info.color", n = k, name = x.name, rgb = x.rgb),
        );
    }
    if v.shows(System::Policy) {
        line(&mut o, t!("cli.info.policies"));
        for d in v.districts.iter().filter(|d| d.owned > 0) {
            for p in &d.policy_options {
                line(
                    &mut o,
                    t!(
                        "cli.info.policy",
                        district = d.r#ref.name,
                        name = p.r#ref.name,
                        desc = p.desc,
                        reason = p
                            .reason
                            .as_ref()
                            .map(|r| t!("cli.paren", x = r))
                            .unwrap_or_default()
                    ),
                );
            }
        }
    }
    hq(&mut o, &v);
    library(&mut o, &v);
    line(&mut o, t!("cli.info.glossary"));
    let g = e.glossary();
    for x in &g.terms {
        glossary_card(&mut o, x);
    }
    line(&mut o, t!("cli.info.tiles"));
    let mut tagged = g.tiles.iter().peekable();
    for tile in &v.tiles {
        if tagged.peek().is_some_and(|x| x.tile == tile.i) {
            tile_card(&mut o, &g, tagged.next().unwrap(), Some(tile), &v.tide);
        } else if has_tile_defence(tile) {
            line(
                &mut o,
                t!("cli.term.tile_head", tile = board::label(tile.i)),
            );
            tile_defence(&mut o, tile, &v.tide);
        } else {
            continue;
        }
        matter_detail(&mut o, &tile.matters);
    }
    line(&mut o, t!("cli.info.commands"));
    let tag_ids: Vec<String> = Tag::states()
        .map(|x| t!("cli.tag_id", id = x.id(), name = x.name()))
        .collect();
    for c in samples() {
        if reach(&c) == Reach::BetweenCycles || !e.allows(&c) {
            continue;
        }
        let name = cmd_name(&c);
        line(
            &mut o,
            t!(
                "cli.info.command",
                json = serde_json::to_string(&c).unwrap(),
                desc = t!(
                    &format!("cli.cmd.{name}"),
                    squad_size = crate::data::balance().squad_size,
                    tags = list(&tag_ids)
                )
            ),
        );
    }
    o
}

// ---------------------------------------------------------------------------
// 词条

/// 一张词条卡写成几行（和网页的卡同一份内容，`client::glossary`）。
/// 人物页（[`crate::client::view::CharSheet`]）：职业、敌人、守军、NPC 同一个写法。
fn char_lines(o: &mut String, c: &crate::client::view::CharSheet) {
    let tag_name = |t: &Tag| t!(&format!("tag.{}.name", t.id()));
    line(
        o,
        t!(
            "cli.char.head",
            kind = t!(&format!("cli.char.kind.{}", c.kind)),
            row = row(c.front),
            hp = c.hp,
            atk = c.atk,
            def = c.def,
            spd = c.spd,
            ap = c.ap,
            pp = c.pp
        ),
    );
    let stats: Vec<String> = Stat::all()
        .map(|s| t!("cli.op.stat", name = s.name(), n = c.stats[s.idx()]))
        .collect();
    line(o, t!("cli.char.stats", stats = list(&stats)));
    let labels: Vec<String> = c.labels.iter().map(tag_name).collect();
    line(
        o,
        t!(
            "cli.char.sides",
            labels = none_or(&labels, &t!("cli.sep.item")),
            faction = c
                .faction
                .as_ref()
                .map_or_else(|| t!("cli.char.no_faction"), tag_name),
            join = t!(&format!(
                "join.{}.name",
                serde_json::to_value(c.join)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default()
            ))
        ),
    );
    if !c.traits.is_empty() {
        let traits: Vec<String> = c
            .traits
            .iter()
            .map(|x| {
                t!(
                    "cli.op.trait",
                    name = x.r#ref.name,
                    rw = rw(&x.reads, &x.writes),
                    desc = x.desc
                )
            })
            .collect();
        line(o, t!("cli.char.traits", list = list(&traits)));
    }
    if let Some(r) = &c.recruit_as {
        line(o, t!("cli.char.recruit", class = r.name));
    }
}

fn glossary_card(o: &mut String, x: &crate::client::glossary::Term) {
    let family = x
        .family
        .filter(|_| x.kind == crate::data::refs::RefKind::Tag)
        .map(|f| {
            t!(match f {
                crate::data::TagFamily::State => "glossary.family.state.name",
                crate::data::TagFamily::Reaction => "glossary.family.reaction.name",
                crate::data::TagFamily::Origin => "glossary.family.origin.name",
            })
        })
        .map(|f| t!("cli.paren", x = f))
        .unwrap_or_default();
    line(
        o,
        t!(
            "cli.term.head",
            name = x.name,
            id = x.id,
            family = family,
            text = x.text
        ),
    );
    for l in &x.lines {
        line(o, t!("cli.term.line", text = l));
    }
    // 职业、敌人：同一张人物页（#378）。
    if matches!(
        x.kind,
        crate::data::refs::RefKind::Class | crate::data::refs::RefKind::Enemy
    ) {
        let id = x.id.split_once('.').map_or(x.id.as_str(), |(_, b)| b);
        if let Some(c) = crate::client::view::char_sheet(id) {
            char_lines(o, &c);
        }
    }
    if let Some(r) = &x.row {
        line(o, t!("cli.term.line", text = r.line));
    }
    for g in &x.groups {
        line(o, t!("cli.term.group", name = g.name));
        for r in &g.rows {
            line(o, t!("cli.term.row", text = r.line));
        }
    }
    if let Some(l) = &x.links {
        links_lines(o, l, "");
    }
    if !x.see.is_empty() {
        line(o, t!("cli.term.see", list = list(&x.see)));
    }
}

/// 一条反应的“现有已知联动”：每一边带它要的标签的有谁，凑不凑得出（`client::links`）。
fn links_lines(o: &mut String, l: &crate::client::links::Links, pad: &str) {
    line(o, t!("cli.term.links", pad = pad, verdict = l.verdict));
    for s in &l.sides {
        let who: Vec<String> = s.who.iter().map(|c| c.line.clone()).collect();
        line(
            o,
            t!(
                "cli.term.links_side",
                pad = pad,
                side = s.name,
                who = if who.is_empty() {
                    t!("cli.term.links_nobody")
                } else {
                    who.join(&t!("cli.sep.item"))
                }
            ),
        );
    }
}

/// 守城时入场的建筑，一座一项：“C3 瞭望塔 守城守备（守军各挂 1 层固守……）”。
fn muster_list(m: &[crate::client::view::MusterView]) -> String {
    m.iter()
        .map(|x| {
            t!(
                "cli.muster.item",
                tile = x.tile_ref.name,
                building = x.facility_ref.name,
                name = x.row.r#ref.name,
                effects = x.row.effects.join(&t!("cli.sep.comma"))
            )
        })
        .collect::<Vec<_>>()
        .join(&t!("cli.sep.item"))
}

/// 守城时撑的格子，按被打的格子去重：“H8、H9”。
fn hold_tiles(h: &[crate::client::view::HoldView]) -> String {
    let mut tiles: Vec<&str> = Vec::new();
    for x in h {
        if !tiles.contains(&x.tile_ref.name.as_str()) {
            tiles.push(&x.tile_ref.name);
        }
    }
    tiles.join(&t!("cli.sep.list"))
}

/// 地块详情的“守城时撑：H8、H9（守城守备：守军各挂 1 层固守……）”。
fn holds_line(o: &mut String, h: &[crate::client::view::HoldView]) {
    if h.is_empty() {
        return;
    }
    let mut rows: Vec<String> = Vec::new();
    for x in h {
        let r = t!(
            "cli.muster.row",
            name = x.row.r#ref.name,
            effects = x.row.effects.join(&t!("cli.sep.comma"))
        );
        if !rows.contains(&r) {
            rows.push(r);
        }
    }
    line(
        o,
        t!(
            "cli.term.tile_holds",
            tiles = hold_tiles(h),
            rows = rows.join(&t!("cli.sep.item"))
        ),
    );
}

fn has_tile_defence(tile: &TileView) -> bool {
    tile.surge_direction.is_some() || !tile.muster.is_empty() || !tile.holds.is_empty()
}

fn tile_defence(o: &mut String, tile: &TileView, tide: &[TideView]) {
    if let (Some(attack), Some(direction)) = (
        TideView::attacks(tide).find(|x| x.tile == tile.i),
        tile.surge_direction,
    ) {
        let key = match direction {
            SurgeDirection::North => "cli.tide.direction.north",
            SurgeDirection::East => "cli.tide.direction.east",
            SurgeDirection::South => "cli.tide.direction.south",
            SurgeDirection::West => "cli.tide.direction.west",
            SurgeDirection::Here => "cli.tide.direction.here",
        };
        line(
            o,
            t!(
                "cli.term.tile_surge",
                from = board::said(attack.source),
                side = t!(key)
            ),
        );
        if tile.muster.is_empty() {
            line(o, t!("cli.term.tile_muster_none"));
        }
    }
    if !tile.muster.is_empty() {
        line(
            o,
            t!("cli.term.tile_muster", list = muster_list(&tile.muster)),
        );
    }
    holds_line(o, &tile.holds);
}

/// 一格的标签、正在生效的反应、还能参与的反应（地块详情，`client::links::TileInfo`），和来潮
/// 打到它时入场的建筑。
fn tile_card(
    o: &mut String,
    g: &crate::client::glossary::Glossary,
    x: &crate::client::links::TileInfo,
    tile: Option<&TileView>,
    tide: &[TideView],
) {
    line(o, t!("cli.term.tile_head", tile = board::label(x.tile)));
    let tags: Vec<String> = x
        .tags
        .iter()
        .map(|tt| {
            t!(
                &format!("cli.term.tile_tag.{}", tt.from),
                tag = tt.tag.name(),
                by = tt.by
            )
        })
        .collect();
    if !tags.is_empty() {
        line(
            o,
            t!("cli.term.tile_tags", list = tags.join(&t!("cli.sep.item"))),
        );
    }
    for r in &x.active {
        line(o, t!("cli.term.tile_active", text = r.line));
    }
    for r in &x.pass {
        line(o, t!("cli.term.tile_pass", text = r.line));
    }
    for r in &x.defend {
        line(o, t!("cli.term.tile_defend", text = r.line));
    }
    if let Some(tile) = tile.filter(|t| !t.given_marks.is_empty()) {
        line(
            o,
            t!(
                "cli.term.tile_marks",
                list = given_marks_text(&tile.given_marks)
            ),
        );
    }
    if let Some(tile) = tile {
        tile_defence(o, tile, tide);
    }
    if !x.can.is_empty() {
        let names: Vec<String> = x
            .can
            .iter()
            .filter_map(|id| g.get(&format!("reaction.{id}")))
            .map(|r| t!("cli.term.index_item", id = r.id, name = r.name))
            .collect();
        line(o, t!("cli.term.tile_can", list = list(&names)));
    }
}

/// 反应图鉴：这一局在用的反应表，按场合分组，每一行下面是现有已知联动。
/// 图鉴的计数：战斗里的基本表和研究加的分开数（和网页图鉴的抬头同一处来的数）。
fn codex_found(f: &crate::client::view::CodexTally) -> String {
    let base = t!("cli.board.codex_found", found = f.found, total = f.total);
    if f.research_total == 0 {
        return base;
    }
    base + &t!(
        "cli.board.codex_found_research",
        found = f.research_found,
        total = f.research_total
    )
}

fn codex_lines(o: &mut String, e: &Engine, g: &crate::client::glossary::Glossary) {
    line(o, t!("cli.term.codex"));
    line(o, codex_found(&crate::client::view::codex_tally(&e.state)));
    for at in g
        .terms
        .iter()
        .filter(|x| x.kind == crate::data::refs::RefKind::At)
    {
        line(o, t!("cli.term.group", name = at.name));
        for gr in &at.groups {
            for r in &gr.rows {
                line(o, t!("cli.term.row", text = r.line));
                if let Some(l) = g.get(&r.term).and_then(|x| x.links.as_ref()) {
                    links_lines(o, l, "    ");
                }
            }
        }
    }
}

/// 查一个词条（id、去掉前缀的 id 或名字）；不给词或查不到时列出全部词条的 id 和名字。
pub fn term(e: &mut Engine, q: &str) -> String {
    let here = e.state.here();
    let out = crate::l10n::unhide(term_text(e, q));
    drop(here);
    out
}

fn term_text(e: &mut Engine, q: &str) -> String {
    let _here = e.state.here();
    let g = e.glossary();
    let mut o = String::new();
    let q = q.trim();
    // 一格（“C3”）：这一格的标签和反应，和这一格眼下有什么事（视图的 `matters`）。
    if let Some(i) = parse_label(q) {
        let v = e.view();
        let tile = v.tiles.get(i as usize);
        match (g.tiles.iter().find(|x| x.tile == i), tile) {
            (Some(x), _) => tile_card(&mut o, &g, x, tile, &v.tide),
            (None, Some(tile)) if has_tile_defence(tile) || !tile.matters.is_empty() => {
                line(&mut o, t!("cli.term.tile_head", tile = board::label(i)));
                tile_defence(&mut o, tile, &v.tide);
            }
            (None, _) => line(&mut o, t!("cli.term.tile_none", tile = board::label(i))),
        }
        if let Some(x) = tile {
            matter_detail(&mut o, &x.matters);
            let claim_cost = x.enclave_price.as_ref().or(v.claim_price.as_ref());
            if let Some(reason) = claim_cost
                .filter(|_| x.claimable && v.shows(System::Claim))
                .and_then(|cost| crate::mech::cost::shortfall_reason(&v.resources, cost))
            {
                line(&mut o, t!("cli.term.claim_shortfall", reason = reason));
            }
            if let Some(reason) = x
                .upgrade
                .as_ref()
                .filter(|u| !x.alert && u.needs_tier.is_none())
                .and_then(|u| u.cost.as_ref())
                .and_then(|cost| crate::mech::cost::shortfall_reason(&v.resources, cost))
            {
                line(&mut o, t!("cli.term.upgrade_shortfall", reason = reason));
            }
        }
        return o;
    }
    if q == t!("cli.term.codex_word") || q == "codex" {
        codex_lines(&mut o, e, &g);
        return o;
    }
    // 按“种类 + 编号”查（`tag.medical`、`facility clinic`、`tile 112`）：名字有歧义时只有这样准。
    if let Some((kind, id)) = ref_query(q) {
        if kind == crate::data::refs::RefKind::Tile {
            if let Some(i) = id
                .parse::<Cell>()
                .ok()
                .filter(|i| (*i as usize) < board::tiles())
            {
                return term(e, &board::label(i));
            }
        }
        match g.lookup(kind, &id) {
            Some(x) => glossary_card(&mut o, x),
            None => line(&mut o, t!("cli.term.missing", q = q)),
        }
        return o;
    }
    if let Some(x) = g.get(q) {
        glossary_card(&mut o, x);
        return o;
    }
    // 按名字：跨种类重名时每一种都列出来，各写它的“种类.编号”。
    let named = g.named(q);
    if named.len() > 1 {
        let all: Vec<String> = named
            .iter()
            .map(|x| {
                t!(
                    "cli.term.kind_item",
                    id = x.id,
                    kind = t!(&format!("ref.kind.{}", x.kind.id()))
                )
            })
            .collect();
        line(&mut o, t!("cli.term.ambiguous", q = q, list = list(&all)));
        for x in named {
            glossary_card(&mut o, x);
        }
        return o;
    }
    match g.find(q) {
        Some(x) => glossary_card(&mut o, x),
        None => {
            if !q.trim().is_empty() {
                line(&mut o, t!("cli.term.missing", q = q));
            }
            // 索引只列卡片类的词（局面里的东西、内容的长名单按“种类.编号”查）。
            use crate::data::refs::RefKind as K;
            let all: Vec<String> = g
                .all()
                .filter(|x| {
                    matches!(
                        x.kind,
                        K::Tag
                            | K::Reaction
                            | K::At
                            | K::Family
                            | K::Word
                            | K::Kin
                            | K::Res
                            | K::Facility
                    )
                })
                .map(|x| t!("cli.term.index_item", id = x.id, name = x.name))
                .collect();
            line(&mut o, t!("cli.term.index", list = list(&all)));
            let kinds: Vec<String> = K::ALL
                .iter()
                .map(|k| {
                    t!(
                        "cli.term.kind_item",
                        id = k.id(),
                        kind = t!(&format!("ref.kind.{}", k.id()))
                    )
                })
                .collect();
            line(&mut o, t!("cli.term.kinds", list = list(&kinds)));
        }
    }
    o
}

/// `term … --json`：查到的词条卡（跨种类重名时几张都给），每张带它的引用；卡里的句子按引用契约
/// 分段（docs/ref-contract.md）。查不到时是空数组。
pub fn term_json(e: &mut Engine, q: &str) -> String {
    let _here = e.state.here();
    let q = q.trim().to_string();
    e.json(|e| {
        let g = e.glossary();
        let found: Vec<crate::client::glossary::Term> = match ref_query(&q)
            .or_else(|| parse_label(&q).map(|i| (crate::data::refs::RefKind::Tile, i.to_string())))
        {
            Some((k, id)) => g.lookup(k, &id).cloned().into_iter().collect(),
            None => match g.get(&q) {
                Some(x) => vec![x.clone()],
                None => {
                    let named: Vec<_> = g.named(&q).into_iter().cloned().collect();
                    if named.is_empty() {
                        g.find(&q).cloned().into_iter().collect()
                    } else {
                        named
                    }
                }
            },
        };
        found
            .into_iter()
            .map(|x| {
                let r = crate::client::refs::get(
                    &e.state,
                    x.kind,
                    x.id.split_once('.').map_or("", |p| p.1),
                );
                serde_json::json!({ "ref": r, "card": x })
            })
            .collect::<Vec<_>>()
    })
}

/// `<种类>.<编号>` 或 `<种类> <编号>`（种类是 `data::refs::RefKind` 的 id）。
fn ref_query(q: &str) -> Option<(crate::data::refs::RefKind, String)> {
    let (k, id) = q
        .split_once(' ')
        .or_else(|| q.split_once('.'))
        .map(|(a, b)| (a.trim(), b.trim()))?;
    let kind = crate::data::refs::RefKind::named(k)?;
    (!id.is_empty()).then(|| (kind, id.to_string()))
}

// ---------------------------------------------------------------------------
// Menu

/// The enemies on a tile, each once, with the tags they write (“未知” when none are known).
fn foes_of(tv: &crate::client::view::TileView) -> String {
    let foes: Vec<String> = tv
        .enemies
        .iter()
        .flatten()
        .map(|en| {
            let mut name = RefKind::Enemy.mark(&en.id, &en.r#ref.name);
            if let Some(k) = &en.kin_ref {
                name += &t!("cli.route.foe_kin", kin = RefKind::Kin.mark(&k.id, &k.name));
            }
            if !en.rules.is_empty() {
                name += &t!(
                    "cli.route.foe_rules",
                    rules = en.rules.join(&t!("cli.sep.item"))
                );
            }
            if en.writes.is_empty() {
                name
            } else {
                t!("cli.route.foe_tags", name = name, tags = tags(&en.writes))
            }
        })
        .map(|name| (crate::l10n::plain(&name), name))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into_values()
        .collect();
    if foes.is_empty() {
        t!("cli.unknown")
    } else {
        list(&foes)
    }
}

fn route_options(e: &mut Engine, squad: u32) -> Vec<(Vec<Cell>, String)> {
    let v = e.view();
    let mut targets: Vec<_> = v
        .tiles
        .iter()
        .filter(|x| {
            x.revealed
                && !x.owned
                && !x.claimable
                && x.terrain != "barrier"
                && !x.enemies.is_empty()
        })
        .map(|x| (x.ring, x.i))
        .collect();
    targets.sort();
    // A fixed map's hardest tile in sight (the gate) is always offered too: the hints send the
    // player there to see why the squad stops.
    let extra = targets.last().copied().filter(|_| v.bounds.is_some());
    let mut picks: Vec<(i32, Cell)> = targets
        .iter()
        .filter(|x| Some(**x) != extra)
        .take(10)
        .copied()
        .collect();
    picks.extend(extra);
    // Someone in the squad carries tags into the next fight: try a way past a medical building of
    // ours first (passing it clears them).
    let members: Vec<u32> = v
        .squads
        .iter()
        .filter(|s| s.id == squad)
        .flat_map(|s| s.members.iter().copied())
        .collect();
    let carrying = v
        .operatives
        .iter()
        .any(|o| members.contains(&o.id) && !o.health.carried.is_empty());
    let medical: Vec<Cell> = if carrying {
        v.tiles
            .iter()
            .filter(|x| x.owned && crate::mech::medic::route_heal(&e.state.cycle, x.i).is_some())
            .map(|x| x.i)
            .collect()
    } else {
        Vec::new()
    };
    let mut out = vec![];
    let mut seen: std::collections::BTreeSet<Vec<Cell>> = Default::default();
    for (ring, tile) in picks.iter() {
        let last = Some((*ring, *tile)) == extra;
        if out.len() >= 4 && !last {
            continue;
        }
        let tv = &v.tiles[*tile as usize];
        let foes = foes_of(tv);
        let mut best: Option<(Vec<Cell>, SortiePreview)> = None;
        // 环线 first (no way back to walk), when the squad gets round it whole.
        let rings = crate::mech::routes::rings(&e.state.cycle, *tile);
        let ringed = rings.len();
        let mut tries = rings;
        let via = medical
            .iter()
            .filter_map(|&m| via_owned(&v, m, *tile))
            .min_by_key(|r| r.len());
        let vias = via.is_some() as usize;
        if let Some(r) = via {
            tries.insert(0, r);
        }
        let ringed = ringed + vias;
        tries.push(vec![*tile]);
        tries.extend(board::neighbors(*tile).map(|n| vec![n, *tile]));
        for (k, r) in tries.into_iter().enumerate() {
            let p = e.preview_sortie(squad, &r, true);
            if !p.ok || (k >= vias && k < ringed && !p.closed) {
                continue;
            }
            let win = p.outcome == Some(Outcome::Victory);
            let better = match &best {
                None => true,
                Some((_, b)) => win && b.outcome != Some(Outcome::Victory),
            };
            if better {
                best = Some((r, p));
            }
            if win {
                break;
            }
        }
        // Two targets can share their best route: list it once.
        let best = best.filter(|(_, p)| seen.insert(p.route.clone()));
        if let Some((r, p)) = best {
            let labels: Vec<String> = p.route.iter().map(|x| board::label(*x)).collect();
            let via_medical = r.iter().any(|x| medical.contains(x));
            let key = if p.seconds.is_some() {
                "cli.route.option_secs"
            } else {
                "cli.route.option"
            };
            out.push((
                r,
                t!(
                    key,
                    route = labels.join("→"),
                    ring = ring,
                    danger = tv.danger_pct,
                    warden = tv.warden,
                    terrain = terrain(tv.terrain),
                    foes = foes,
                    outcome = outcome(p.outcome)
                        + &if p.low_hp {
                            t!("cli.route.low_hp")
                        } else if p.stopped.is_some() && v.bounds.is_some() {
                            t!("cli.route.stops")
                        } else if p.closed {
                            t!("cli.route.closed")
                        } else {
                            String::new()
                        }
                        + &if via_medical {
                            t!("cli.route.via_medical")
                        } else {
                            String::new()
                        }
                        + &chain_text(&p)
                        + &pass_text(&p),
                    minutes = p.minutes,
                    seconds = p.seconds.unwrap_or(0)
                ),
            ));
        }
        if out.len() >= 4 && extra.is_none() {
            break;
        }
    }
    out
}

/// A route that sets out from `start` (ground of ours), keeps to ground of ours and ends on
/// `target`: the shortest such way, or `None`.
fn via_owned(v: &View, start: Cell, target: Cell) -> Option<Vec<Cell>> {
    let mut prev: std::collections::BTreeMap<Cell, Cell> = Default::default();
    let mut seen = vec![start];
    let mut k = 0;
    while k < seen.len() {
        let at = seen[k];
        k += 1;
        if board::adjacent(at, target) {
            let mut way = vec![target, at];
            let mut x = at;
            while let Some(&p) = prev.get(&x) {
                way.push(p);
                x = p;
            }
            way.reverse();
            return Some(way);
        }
        for n in board::neighbors(at) {
            let t = &v.tiles[n as usize];
            if t.owned && !t.alert && !seen.contains(&n) {
                prev.insert(n, at);
                seen.push(n);
            }
        }
    }
    None
}

/// 整圈连算: how a standing route goes when it is run lap after lap from here.
fn laps_line(l: &crate::client::api::LapsPreview) -> String {
    use crate::client::api::Verdict;
    let n = l.laps.len();
    let last = l.laps.last().expect("a laps preview has a lap");
    let at = last.tile.map(board::label).unwrap_or_default();
    let station = last.station.unwrap_or(0);
    match last.verdict {
        Verdict::Clear if l.steady => t!("cli.board.laps_steady", n = n, hp = last.hp_pct),
        Verdict::Clear => t!("cli.board.laps_clear", n = n, hp = last.hp_pct),
        Verdict::Losses => t!("cli.board.laps_losses", n = n, down = last.down),
        Verdict::Wall => t!("cli.board.laps_wall", n = n, station = station, tile = at),
        Verdict::LowHp => t!("cli.board.laps_low_hp", n = n, station = station, tile = at),
        Verdict::Lost => t!("cli.board.laps_lost", n = n, station = station),
    }
}

/// 每小时净产出 of a squad's standing route (per minute on a fast map), and 整圈耗药超标 when the
/// medicine runs out within a few laps.
fn net_line(s: &crate::client::view::SquadView, per_min: bool) -> Option<String> {
    let net = s.net_per_hour.as_ref()?;
    let parts: Vec<String> = Res::all()
        .zip(net.iter().copied())
        .filter(|(_, x)| *x != 0)
        .map(|(r, x)| {
            let v = if per_min {
                x as f64 / 6000.0
            } else {
                x as f64 / 100.0
            };
            t!(
                "cli.board.net_item",
                name = r.name(),
                v = format!("{v:+.1}")
            )
        })
        .collect();
    let list = if parts.is_empty() {
        t!("cli.board.net_none")
    } else {
        parts.join(" ")
    };
    let mut out = if per_min {
        t!("cli.board.net_min", list = list)
    } else {
        t!("cli.board.net", list = list)
    };
    if let Some(n) = s.med_laps_left {
        out += &t!("cli.board.med_short", n = n);
    }
    Some(out)
}

/// 路过 and reactions of a previewed trip: what the buildings on the way give, station by
/// station, and the reactions each fight is expected to set off (unknown ones only as unknown).
fn pass_text(p: &SortiePreview) -> String {
    let mut out = String::new();
    // 派塔: a building leaving its place misses the surges there until it is back.
    for a in &p.away {
        out += &t!(
            if a.surges == 0 {
                "cli.route.away_none"
            } else {
                "cli.route.away"
            },
            name = a.name,
            tile = a.label,
            n = a.surges
        );
    }
    let passed: Vec<String> = p
        .steps
        .iter()
        .flat_map(|s| {
            s.passed.iter().map(move |x| {
                t!(
                    "cli.route.pass_item",
                    tile = s.tile_ref.name,
                    name = x.r#ref.name.clone()
                        + &t!(
                            "cli.route.pass_effects",
                            effects = x.effects.join(&t!("cli.sep.comma"))
                        )
                )
            })
        })
        .collect();
    if !passed.is_empty() {
        out += &t!("cli.route.passes", list = passed.join(&t!("cli.sep.list")));
    }
    let fights: Vec<String> = p
        .steps
        .iter()
        .filter(|s| !s.reactions.is_empty())
        .map(|s| {
            let names: Vec<String> = s
                .reactions
                .iter()
                .map(|r| {
                    t!(
                        if r.second {
                            "cli.route.reaction_second"
                        } else {
                            "cli.route.reaction"
                        },
                        name = r
                            .r#ref
                            .as_ref()
                            .map(|x| x.name.clone())
                            .or_else(|| r.plain.clone())
                            .unwrap_or_else(|| t!("view.reaction.unknown")),
                        n = r.n
                    )
                })
                .collect();
            t!(
                "cli.route.pass_item",
                tile = s.tile_ref.name,
                name = names.join(&t!("cli.sep.comma"))
            )
        })
        .collect();
    if !fights.is_empty() {
        out += &t!(
            "cli.route.reactions",
            list = fights.join(&t!("cli.sep.list"))
        );
    }
    // 护盾撑过的回合，和战报诊断。
    let held: Vec<String> = p
        .steps
        .iter()
        .filter(|s| s.shield_rounds > 0)
        .map(|s| {
            t!(
                "cli.route.shield_item",
                tile = s.tile_ref.name,
                n = s.shield_rounds,
                of = s.rounds.max(s.shield_rounds)
            )
        })
        .collect();
    if !held.is_empty() {
        out += &t!("cli.route.shields", list = held.join(&t!("cli.sep.list")));
    }
    if let Some(d) = &p.diagnosis {
        out += &t!("cli.route.diagnosis", text = d.text);
    }
    out
}

/// The party's health after each fight of a previewed route (only worth a line from two fights).
fn chain_text(p: &SortiePreview) -> String {
    let steps: Vec<String> = p
        .steps
        .iter()
        .filter(|s| s.fought || s.healed)
        .filter_map(|s| {
            let key = if s.healed {
                "cli.route.chain_heal"
            } else {
                "cli.route.chain_step"
            };
            s.hp_pct.map(|hp| t!(key, tile = s.tile_ref.name, hp = hp))
        })
        .collect();
    if steps.len() < 2 {
        return String::new();
    }
    t!("cli.route.chain", chain = steps.join("→"))
}

/// 出击 1 趟 targets for a squad, nearest first, with the preview: tiles with enemies next to the
/// territory (a one-tile trip), then tiles further out whose way the engine fills in (the fixed
/// map's goals first, then fewest fights on the way). Each is the anchors to send and the label.
fn once_options(e: &mut Engine, squad: u32) -> Vec<(Vec<Cell>, String)> {
    let v = e.view();
    let goals = crate::mech::script::goal_tiles(&e.state);
    // Tiles next to the territory with enemies: the ones not claimable yet first, then claimable
    // ones (fighting there again still brings loot, which pays for the next claim), and walls
    // (a fight the squad would turn down) last.
    let mut near: Vec<(bool, bool, i32, Cell)> = vec![];
    // Further out: goals first, then fewest fights, then the shortest way.
    let mut far: Vec<(bool, usize, usize, Cell)> = vec![];
    let candidates: Vec<Cell> = v
        .tiles
        .iter()
        .filter(|x| x.revealed && !x.owned && x.terrain != "barrier" && !x.enemies.is_empty())
        .map(|x| x.i)
        .collect();
    let mut previews: std::collections::BTreeMap<Cell, SortiePreview> = Default::default();
    for i in candidates {
        let next_door = board::neighbors(i).any(|n| {
            let t = &v.tiles[n as usize];
            t.owned && !t.alert
        });
        // The way first (cheap); only the ones listed are previewed in full.
        let Ok(route) = crate::mech::routes::fill(&e.state, squad, &[i], false) else {
            continue;
        };
        if next_door && route.len() == 1 {
            let p = e.preview_sortie(squad, &[i], false);
            if !p.ok {
                continue;
            }
            let wall = !p.steps.first().is_some_and(|s| s.fought);
            near.push((
                wall,
                v.tiles[i as usize].claimable,
                v.tiles[i as usize].ring,
                i,
            ));
            previews.insert(i, p);
        } else {
            let cy = &e.state.cycle;
            let fights = route
                .iter()
                .filter(|&&t| crate::mech::routes::fights_on(cy, t))
                .count();
            if fights > 0 {
                far.push((!goals.contains(&i), fights, route.len(), i));
            }
        }
    }
    near.sort();
    far.sort();
    // A fixed map's goals (the tiles its script and ending wait to see won: the tutorial's gate,
    // the nest) are always listed once next to the territory: the hints send the player there.
    if let Some(g) = near.iter().position(|t| goals.contains(&t.3)) {
        if g >= DISPATCH_SHOWN {
            let t = near.remove(g);
            near.insert(DISPATCH_SHOWN - 1, t);
        }
    }
    let mut out = vec![];
    let picks = near
        .into_iter()
        .take(DISPATCH_SHOWN)
        .map(|(wall, _, ring, tile)| (wall, ring, tile))
        .chain(
            far.into_iter()
                .take(FAR_SHOWN)
                .map(|(_, _, _, tile)| (false, v.tiles[tile as usize].ring, tile)),
        );
    let picks: Vec<(bool, i32, Cell)> = picks.collect();
    for (wall, ring, tile) in picks {
        if !previews.contains_key(&tile) {
            let p = e.preview_sortie(squad, &[tile], false);
            if !p.ok {
                continue;
            }
            previews.insert(tile, p);
        }
        let p = &previews[&tile];
        let tv = &v.tiles[tile as usize];
        let key = if p.seconds.is_some() {
            "cli.dispatch.option_secs"
        } else {
            "cli.dispatch.option"
        };
        let wait = p
            .wait
            .as_ref()
            .map(|w| t!("cli.sortie.waits", why = w.text))
            .unwrap_or_default();
        let way = if p.route.len() > 1 {
            t!("cli.sortie.way", route = labels(&p.route))
        } else {
            String::new()
        };
        out.push((
            vec![tile],
            t!(
                key,
                // A plot with a past says so (empty on random maps).
                tile = tv.r#ref.name.clone()
                    + &former(tv.former_id()).replacen(
                        &t!("cli.sep.comma"),
                        &t!("cli.dispatch.former_sep"),
                        1
                    )
                    + &way,
                ring = ring,
                danger = tv.danger_pct,
                warden = tv.warden,
                terrain = terrain(tv.terrain),
                foes = foes_of(tv),
                outcome = if p.stopped.is_some() && p.low_hp {
                    t!("cli.dispatch.wall_hp")
                } else if wall || p.stopped.is_some() {
                    t!("cli.dispatch.wall")
                } else {
                    outcome(p.outcome)
                } + &wait
                    + &pass_text(p),
                minutes = p.minutes,
                seconds = p.seconds.unwrap_or(0)
            ),
        ));
    }
    out
}

/// Most 出击 1 趟 targets next to the territory listed per squad.
const DISPATCH_SHOWN: usize = 6;
/// Most 出击 1 趟 targets further out listed per squad.
const FAR_SHOWN: usize = 4;

fn labels(tiles: &[Cell]) -> String {
    tiles
        .iter()
        .map(|x| board::label(*x))
        .collect::<Vec<_>>()
        .join("→")
}

pub fn menu(e: &mut Engine, opts: &Options) -> Vec<Item> {
    let _here = e.state.here();
    let v = e.view();
    let routine = e.routine();
    let supplied = crate::mech::routine::supplied(&e.state);
    let carries = e.glossary().carries;
    let mut m: Vec<Item> = vec![];
    if v.phase != Phase::Active {
        for p in &v.previews {
            m.push(Item {
                label: t!(
                    "cli.menu.map",
                    cycle = v.cycle,
                    name = p.modifier_ref.as_ref().map_or("", |r| r.name.as_str()),
                    desc = p.modifier_desc,
                    rifts = p.rifts,
                    specials = p.specials,
                    districts = p.districts
                ),
                cmd: Command::ChooseMap { index: p.index },
            });
        }
        return m;
    }
    let r = &v.research;
    if opts.research {
        if r.offers.is_empty() {
            if r.left > 0 && r.affordable {
                m.push(Item {
                    label: t!("cli.menu.research", cost = r.cost),
                    cmd: Command::Research,
                });
            }
        } else {
            for o in &r.offers {
                let links = if o.links_held_refs.is_empty() {
                    String::new()
                } else {
                    t!(
                        "cli.menu.links",
                        links = list(
                            &o.links_held_refs
                                .iter()
                                .map(|r| r.name.clone())
                                .collect::<Vec<_>>()
                        )
                    )
                };
                // 只写它带什么、读什么（读的标签眼下有没有人给），不替玩家算对队伍的影响。
                m.push(Item {
                    label: t!(
                        "cli.menu.pick",
                        name = o.r#ref.name,
                        links = links,
                        desc = o.desc
                    ) + &carry_read(&carries, &format!("doctrine.{}", o.id), &supplied),
                    cmd: Command::PickDoctrine {
                        doctrine: o.id.clone(),
                    },
                });
            }
            if r.reroll_ok {
                m.push(Item {
                    label: t!("cli.menu.reroll", cost = r.reroll_cost),
                    cmd: Command::Reroll,
                });
            }
        }
    }
    // Gear in the stash, for squad members with nothing on yet (the rest goes by `--json`).
    if v.shows(System::Equipment) {
        let squad: Vec<u32> = v
            .squads
            .iter()
            .flat_map(|s| s.members.iter().copied())
            .collect();
        for x in v.inventory.iter() {
            for o in v
                .operatives
                .iter()
                .filter(|o| o.equipment.is_none() && squad.contains(&o.id))
            {
                m.push(Item {
                    label: t!(
                        "cli.menu.equip",
                        op = o.r#ref.name,
                        item = x.r#ref.name,
                        desc = x.desc
                    ),
                    cmd: Command::Equip {
                        op: o.id,
                        item: Some(x.id.clone()),
                    },
                });
            }
        }
    }
    // 工坊：造得起的装备，和仓库里能拆的装备。
    if v.shows(System::Craft) {
        for r in v.crafts.recipes.iter().filter(|r| r.affordable) {
            m.push(Item {
                label: t!(
                    "cli.menu.craft",
                    item = r.item.r#ref.name,
                    facility = r.facility_ref.name,
                    cost = cost_text(&r.cost),
                    desc = r.item.desc
                ),
                cmd: Command::Craft {
                    item: r.item.id.clone(),
                },
            });
        }
        if let Some(gain) = &v.crafts.salvage {
            for x in v.inventory.iter() {
                m.push(Item {
                    label: t!(
                        "cli.menu.dismantle",
                        item = x.r#ref.name,
                        gain = cost_text(gain)
                    ),
                    cmd: Command::Dismantle { item: x.id.clone() },
                });
            }
        }
    }
    // Armory steps the player can pay for.
    for a in v.armory.iter().filter(|a| a.affordable) {
        let key = if a.next == "breakthrough" {
            "cli.menu.breakthrough"
        } else {
            "cli.menu.upgrade"
        };
        m.push(Item {
            label: t!(
                key,
                name = a.r#ref.name,
                level = a.level + 1,
                cost = cost_text(&a.cost),
                atk = a.atk_pct,
                hp = a.hp_pct,
                natk = a.next_atk_pct,
                nhp = a.next_hp_pct
            ),
            cmd: Command::Upgrade {
                track: a.id.clone(),
            },
        });
    }
    // Claims the auto rule leaves to the player, while the next claim is affordable.
    // When nobody stationed would hold the tile, the claim line names who would: offer that first.
    // No price in the view: claims are free on this map (and the labels say no cost).
    let claim_ok = v.claim_price.as_ref().is_none_or(|p| v.resources.covers(p));
    let claim_cost = v.claim_price.as_ref().map(cost_text);
    for p in v.pending.iter().filter(|p| p.kind == "claim") {
        if let Some(tile) = p.tile {
            // A 飞地 has its own price (distance surcharge), said on its line.
            let far = v.tiles[tile as usize].enclave_price.as_ref();
            if !far.map_or(claim_ok, |f| v.resources.covers(f)) {
                continue;
            }
            let far_cost = far.map(|f| t!("cli.menu.enclave_cost", cost = cost_text(f)));
            let claim_cost = far_cost.or(claim_cost.clone());
            if let Some(op) = p.op.and_then(|id| e.state.op(id)) {
                m.push(Item {
                    label: match &claim_cost {
                        Some(cost) => t!(
                            "cli.menu.claim_guard_paid",
                            name = op.persona().name.render(),
                            text = p.text,
                            cost = cost
                        ),
                        None => t!(
                            "cli.menu.claim_guard",
                            name = op.persona().name.render(),
                            text = p.text
                        ),
                    },
                    cmd: Command::Claim {
                        tile,
                        garrison: Some(op.id.0),
                    },
                });
            }
            m.push(Item {
                label: match &claim_cost {
                    Some(cost) => t!("cli.menu.claim_paid", text = p.text, cost = cost),
                    None => t!("cli.menu.claim", text = p.text),
                },
                cmd: Command::Claim {
                    tile,
                    garrison: None,
                },
            });
        }
    }
    // Counters the auto rule did not take (it only takes predicted wins).
    let mut hopeless = vec![];
    for x in v.tiles.iter().filter(|x| x.alert) {
        if !crate::mech::outlook::counter_lifts(&e.state, x.i) {
            hopeless.push(x.i);
            continue;
        }
        m.push(Item {
            label: t!("cli.menu.counter", tile = x.r#ref.name, ring = x.ring),
            cmd: Command::Counter { tile: x.i },
        });
    }
    if let Some(first) = hopeless.first() {
        let labels: Vec<String> = hopeless.iter().map(|x| board::label(*x)).collect();
        m.push(Item {
            label: t!(
                "cli.menu.abandon",
                tiles = labels.join(" "),
                tile = board::label(*first)
            ),
            cmd: Command::Abandon { tile: *first },
        });
    }
    // Garrisons for tiles the forecast says will fall.
    let mut lost: Vec<Cell> = v
        .tide
        .iter()
        .filter(|x| !x.held && !x.skipped)
        .map(|x| x.tile)
        .collect();
    lost.sort();
    lost.dedup();
    for tile in lost.iter().take(6) {
        let cur = v.tiles[*tile as usize].garrison;
        let mut n = 0;
        for o in e
            .garrison_options(*tile)
            .iter()
            .filter(|o| o.held && !o.current && !o.away)
        {
            let Some(id) = o.op else { continue };
            let Some(op) = &o.op_ref else { continue };
            m.push(Item {
                label: t!(
                    "cli.menu.garrison",
                    tile = board::label(*tile),
                    name = op.name,
                    hp = o.hp_left_pct,
                    busy = o
                        .busy
                        .as_ref()
                        .map(|b| t!("cli.menu.garrison_busy", what = b))
                        .unwrap_or_default(),
                    replace = if cur.is_some() {
                        t!("cli.menu.garrison_replace")
                    } else {
                        String::new()
                    }
                ),
                cmd: Command::Garrison {
                    op: id,
                    tile: Some(*tile),
                },
            });
            n += 1;
            if n >= 2 {
                break;
            }
        }
    }
    // Hires the player can pay for.
    let currency = Res::with(ResRole::Currency);
    for c in v
        .candidates
        .iter()
        .filter(|c| v.resources[currency] >= c.cost)
    {
        let o = &c.op;
        let traits: Vec<String> = o.traits.iter().map(|x| x.r#ref.name.clone()).collect();
        m.push(Item {
            label: t!(
                "cli.menu.hire",
                name = o.r#ref.name,
                rarity = o.rarity_name,
                class = o.class_ref.name,
                traits = list(&traits),
                cost = c.cost,
                familiar = familiar(c)
            ) + &marks_suffix(
                routine
                    .candidates
                    .iter()
                    .find(|x| x.id == c.id)
                    .map(|x| &x.marks),
            ),
            cmd: Command::Hire { candidate: c.id },
        });
    }
    // Builds: one suggested tile per affordable facility, with the client's dry-run deltas.
    for f in v.facilities.iter().filter(|f| f.visible && f.affordable) {
        let homes = |x: &crate::client::view::TileView| {
            let d = v.districts.iter().find(|d| Some(d.id) == x.district)?;
            Some((x.i, d.population - d.employed, d.r#ref.name.clone(), d))
        };
        let candidates = v
            .tiles
            .iter()
            .filter(|x| x.owned && x.terrain == "city" && x.usage_id() == "housing")
            .filter_map(homes)
            .filter(|(_, idle, _, _)| *idle > 0);
        let spot = if v.bounds.is_some() {
            // A fixed map: a defence building where the next tide comes, then the plot that used
            // to be this building, then one whose neighbours it links with, then a home whose
            // residents still have a roof once it is gone, then the rest.
            let def = content().facility(&f.id);
            candidates
                .max_by_key(|(i, idle, _, d)| {
                    let x = &v.tiles[*i as usize];
                    (
                        def.map_or(0, |def| tide_pref(e, &v, def, *i)),
                        x.former_id() == Some(f.id.as_str()),
                        def.map_or(0, |def| link_gain(e, &v, def, *i)),
                        // Not the plot that was homes before: people live there.
                        x.former_id() != Some(crate::data::unlocks::HOUSING),
                        d.housing - crate::data::balance().housing_capacity >= d.population,
                        *idle,
                        std::cmp::Reverse(*i),
                    )
                })
                .map(|(i, idle, name, _)| (i, idle, name))
        } else {
            candidates
                .max_by_key(|(i, idle, _, _)| (*idle, std::cmp::Reverse(*i)))
                .map(|(i, idle, name, _)| (i, idle, name))
        };
        let Some((tile, idle, district)) = spot else {
            continue;
        };
        let cmd = Command::Build {
            tile,
            facility: Some(f.id.clone()),
        };
        let dry = e.dry_run(&cmd);
        if !dry.ok {
            continue;
        }
        let deltas: Vec<String> = dry
            .deltas
            .iter()
            .map(|d| {
                t!(
                    "cli.menu.delta",
                    label = d.label,
                    before = d.before,
                    after = d.after
                )
            })
            .collect();
        let built = v.tiles.iter().any(|x| x.usage_id() == f.id);
        m.push(Item {
            label: t!(
                "cli.menu.build",
                name = f.r#ref.name,
                tile = board::label(tile),
                district = district,
                idle = idle,
                jobs = f.jobs,
                power = f.power,
                cost = build_cost_text(&f.cost),
                deltas = none_or(&deltas, &t!("cli.sep.comma")),
                desc = f
                    .category_ref
                    .as_ref()
                    .map(|c| t!("cli.menu.category", name = c.name))
                    .unwrap_or_default()
                    + &if built {
                        String::new()
                    } else {
                        t!("cli.menu.desc", desc = f.desc)
                    }
            ),
            cmd,
        });
    }
    // 建筑升级: every building that can take its next level now.
    for x in v.tiles.iter() {
        let Some(u) = x.upgrade.as_ref() else {
            continue;
        };
        let (Some(cost), true) = (u.cost.as_ref(), u.affordable) else {
            continue;
        };
        let name = content()
            .facility(x.usage_id())
            .map(|f| f.name.clone())
            .unwrap_or(x.usage_id().to_owned());
        m.push(Item {
            label: t!(
                "cli.menu.upgrade_building",
                name = name,
                tile = x.r#ref.name,
                level = u.level + 1,
                pct = u.next_pct,
                cost = build_cost_text(cost)
            ),
            cmd: Command::UpgradeBuilding { tile: x.i },
        });
    }
    // 立区: a 边街 of ours can be made a formal district while there is room for one.
    if v.shows(System::District) {
        for d in v.districts.iter().filter(|d| d.owned > 0 && !d.formal) {
            let cmd = Command::SetFormal {
                district: d.id,
                on: true,
            };
            if e.dry_run(&cmd).ok {
                m.push(Item {
                    label: t!("cli.menu.set_formal", district = d.r#ref.name),
                    cmd,
                });
            }
        }
    }
    // 库房: each kind packed up, back onto the first plot of homes that takes it.
    let mut kinds: Vec<&String> = v.depot_refs.iter().map(|r| &r.id).collect();
    kinds.dedup();
    for d in kinds {
        let spot = v
            .tiles
            .iter()
            .filter(|x| {
                x.owned
                    && !x.alert
                    && x.terrain == "city"
                    && x.usage_id() == crate::data::hooks::HOUSING
            })
            .map(|x| Command::PlaceBuilding {
                tile: x.i,
                facility: d.clone(),
            })
            .find(|c| e.dry_run(c).ok);
        if let Some(cmd) = spot {
            let Command::PlaceBuilding { tile, .. } = &cmd else {
                continue;
            };
            m.push(Item {
                label: t!(
                    "cli.menu.place_building",
                    name = crate::l10n::name("facility", d).render(),
                    tile = board::label(*tile)
                ),
                cmd,
            });
        }
    }
    if v.shows(System::Layout) {
        layout_items(e, &v, &mut m);
    }
    for d in v
        .districts
        .iter()
        .filter(|d| d.policy_unlocked && d.policy_options.is_open())
    {
        for p in d.policy_options.iter().filter(|p| p.available) {
            if d.policy.as_deref() == Some(p.id.as_str()) {
                continue;
            }
            m.push(Item {
                label: t!(
                    "cli.menu.policy",
                    district = d.r#ref.name,
                    name = p.r#ref.name,
                    desc = p.desc
                ),
                cmd: Command::SetPolicy {
                    district: d.id,
                    policy: Some(p.id.clone()),
                },
            });
        }
    }
    // Heals: to full when the stock pays for it, else as far as it goes; the downed first.
    let mut hurt: Vec<&OpView> = v
        .operatives
        .iter()
        .filter(|o| o.health.heal.is_some())
        .collect();
    hurt.sort_by_key(|o| (!o.health.down, o.health.hp * 100 / o.health.max.max(1)));
    // 一键治疗: offered once two or more are hurt and at home (the engine heals them in its own
    // order: the downed first, then the lowest share of HP).
    let home: Vec<&&OpView> = hurt.iter().filter(|o| !o.health.away).collect();
    if home.len() > 1 {
        let full: i64 = home
            .iter()
            .filter_map(|o| o.health.heal.as_ref())
            .map(|h| h.full)
            .sum();
        m.push(Item {
            label: t!(
                "cli.menu.heal_all",
                n = home.len(),
                cost = full,
                have = v.resources[Res::with(ResRole::Healing)]
            ),
            cmd: Command::HealAll { squad: None },
        });
    }
    for o in hurt {
        let h = o.health.heal.as_ref().unwrap();
        if h.reach <= o.health.hp && !(o.health.down && h.reach > 0) {
            continue;
        }
        let have = v.resources[Res::with(ResRole::Healing)];
        let label = if h.full <= have {
            t!(
                "cli.menu.heal_full",
                name = o.r#ref.name,
                hp = hp_text(o),
                cost = h.full
            )
        } else {
            t!(
                "cli.menu.heal_part",
                name = o.r#ref.name,
                hp = hp_text(o),
                reach = h.reach,
                max = o.health.max,
                cost = have,
                full = h.full
            )
        };
        m.push(Item {
            label,
            cmd: Command::Heal { op: o.id, hp: None },
        });
    }
    if v.med_line.is_open() {
        let ml = &*v.med_line;
        m.push(Item {
            label: if ml.on {
                t!(
                    "cli.menu.med_line_off",
                    pct = ml.below_pct,
                    reserve = ml.reserve
                )
            } else {
                t!(
                    "cli.menu.med_line_on",
                    pct = ml.below_pct,
                    reserve = ml.reserve
                )
            },
            cmd: Command::SetMedLine {
                on: !ml.on,
                below_pct: ml.below_pct,
                reserve: ml.reserve,
            },
        });
    }
    for d in v.departments.iter().filter(|d| d.can_found) {
        m.push(Item {
            label: t!(
                "cli.menu.found",
                name = d.r#ref.name,
                cost = if cost_text(&d.cost).is_empty() {
                    t!("cli.board.dept_free")
                } else {
                    cost_text(&d.cost)
                },
                desc = d.desc
            ),
            cmd: Command::FoundDepartment {
                department: d.id.clone(),
            },
        });
    }
    for s in &v.squads {
        if v.shows(System::Squad) {
            if s.pending.is_some() {
                // 撤销回来后的换人: the lineup it has now, set again.
                m.push(Item {
                    label: t!("cli.menu.squad_keep", squad = s.r#ref.name),
                    cmd: Command::SetSquad {
                        squad: s.id,
                        members: s.members.clone(),
                    },
                });
            } else if s.members.is_empty() {
                // 去编队: whoever is idle (on the bench, standing) fills the empty squad.
                let idle: Vec<u32> = e
                    .state
                    .cycle
                    .idle_operatives()
                    .filter(|o| !o.fighter().down)
                    .take(crate::data::balance().squad_size)
                    .map(|o| o.id.0)
                    .collect();
                if !idle.is_empty() {
                    let names: Vec<String> = idle.iter().map(|id| op_name(&v, *id)).collect();
                    m.push(Item {
                        label: t!(
                            "cli.menu.squad_fill",
                            squad = s.r#ref.name,
                            names = list(&names)
                        ),
                        cmd: Command::SetSquad {
                            squad: s.id,
                            members: idle,
                        },
                    });
                }
            }
        }
        if s.members.is_empty() {
            continue;
        }
        // 出击: one group, each item says whether it goes once or keeps going round. 出击从总部
        // 出发：在世界地图上走开的小队（`mech::travel`）没有这一组。
        if v.shows(System::Dispatch) && crate::mech::travel::at_home(&e.state, s.id) {
            if s.running.is_none() && !s.once {
                for (anchors, label) in once_options(e, s.id) {
                    m.push(Item {
                        label: t!("cli.menu.sortie_once", squad = s.r#ref.name, target = label),
                        cmd: Command::Sortie {
                            squad: s.id,
                            anchors,
                            repeat: false,
                        },
                    });
                }
            }
            if !s.route.is_empty() || !s.parked.is_empty() || s.once {
                m.push(Item {
                    label: t!("cli.menu.recall", squad = s.r#ref.name),
                    cmd: Command::Recall { squad: s.id },
                });
            }
        }
        if let Some(st) = s.last.as_ref().and_then(|l| l.stopped.as_ref()) {
            // A hard fight goes down a route with someone on it; a one-off that stopped has none left.
            if s.assault {
                m.push(Item {
                    label: t!(
                        "cli.menu.assault",
                        squad = s.r#ref.name,
                        tile = st.tile_ref.name,
                        outcome = outcome(st.outcome)
                    ),
                    cmd: Command::Assault { squad: s.id },
                });
            }
        }
        if !v.shows(System::Routes) {
            continue;
        }
        let current = if s.once { &s.loop_anchors } else { &s.anchors };
        for (anchors, label) in route_options(e, s.id) {
            if &anchors == current {
                continue;
            }
            m.push(Item {
                label: t!("cli.menu.sortie_loop", squad = s.r#ref.name, route = label),
                cmd: Command::Sortie {
                    squad: s.id,
                    anchors,
                    repeat: true,
                },
            });
        }
    }
    // 摆位置 last: the moves are many and small.
    if v.shows(System::Squad) {
        for s in &v.squads {
            arrange_items(&v, s, &mut m);
        }
    }
    // 装到别人身上 / 卸下: someone idle who can be fitted, onto a squad member at home with an
    // empty slot; whoever carries someone can take them off.
    if v.shows(System::Equipment) {
        fit_items(&v, &mut m);
    }
    // 随队的建筑: carrying what lets it march, coming into a squad, standing down.
    unit_items(&v, &mut m);
    if v.mode == MapMode::Paused {
        m.push(Item {
            label: t!("cli.menu.resume"),
            cmd: Command::Resume,
        });
    }
    for p in &v.mailbox {
        m.push(Item {
            label: t!("cli.menu.claim_parcel", what = parcel_text(p)),
            cmd: Command::ClaimParcel { parcel: p.id },
        });
    }
    // 任务板：在做一个就只给“打任务”；没在做时每个任务给一项，带头几个闲着、没倒下的人。
    if let Some(on) = v.missions.on.as_ref().filter(|o| o.sweep.is_some()) {
        if let Some(sk) = crate::mech::missions::skirmish(&e.state) {
            skirmish_items(&mut m, e, sk);
            wait_item(&mut m, sk);
            people_items(&e.state, &mut m, sk);
            build_items(&e.state, &mut m, sk);
            shoot_items(&e.state, &mut m, sk);
            kit_items(&mut m, e, sk);
        }
        if let Some(skv) = on.skirmish.as_ref() {
            heal_item(&mut m, skv);
        }
        let foes = crate::mech::missions::skirmish(&e.state)
            .is_some_and(|sk| sk.crew.alive.iter().any(|(_, a)| a));
        if foes {
            m.push(Item {
                label: t!("cli.menu.sweep_fight", tile = on.name),
                cmd: Command::MissionFight,
            });
        }
        m.push(Item {
            label: if on.place {
                t!("cli.menu.place_leave", tile = on.name)
            } else {
                t!("cli.menu.sweep_leave", tile = on.name)
            },
            cmd: Command::MissionLeave,
        });
    } else if let Some(on) = &v.missions.on {
        if let Some(sk) = crate::mech::missions::skirmish(&e.state) {
            skirmish_items(&mut m, e, sk);
            wait_item(&mut m, sk);
            people_items(&e.state, &mut m, sk);
            build_items(&e.state, &mut m, sk);
            shoot_items(&e.state, &mut m, sk);
            kit_items(&mut m, e, sk);
        }
        if let Some(skv) = on.skirmish.as_ref() {
            heal_item(&mut m, skv);
        }
        m.push(Item {
            label: t!("cli.menu.mission_fight", mission = on.name),
            cmd: Command::MissionFight,
        });
        if crate::mech::missions::skirmish(&e.state).is_some() {
            m.push(Item {
                label: t!("cli.menu.mission_leave", mission = on.name),
                cmd: Command::MissionLeave,
            });
        }
    } else {
        let idle: Vec<(u32, String)> = e
            .state
            .cycle
            .idle_operatives()
            .filter(|o| !o.fighter().down)
            .map(|o| (o.id.0, crate::mech::unit::name(o).render()))
            .collect();
        // 进小地图带几瓶血瓶：默认的瓶数，库存不够就带全部。
        let carry = (v.resources[Res::with(ResRole::Potion)].max(0) as u32)
            .min(crate::data::balance().potion_carry);
        // 做血瓶：有能进的小地图（能清剿的格子、带小地图的任务）、药品够做一瓶时一项。
        let small_maps =
            !v.missions.sweeps.is_empty() || v.missions.board.iter().any(|x| x.small_map);
        if small_maps
            && crate::data::balance().potion_medicine > 0
            && v.resources[Res::with(ResRole::Healing)] >= crate::data::balance().potion_medicine
        {
            m.push(Item {
                label: t!(
                    "cli.menu.brew",
                    cost = crate::data::balance().potion_medicine,
                    have = v.resources[Res::with(ResRole::Potion)]
                ),
                cmd: Command::Brew { n: 1 },
            });
        }
        // 做道具：有能进的小地图、资源够做一件时每种一项。
        if small_maps {
            for k in &crate::data::content().kits {
                let r = Res::get(&k.id);
                if !crate::mech::ledger::covers(&e.state.cycle, &k.cost) {
                    continue;
                }
                m.push(Item {
                    label: t!(
                        "cli.menu.make_kit",
                        name = r.name(),
                        cost = cost_text(&k.cost),
                        have = v.resources[r]
                    ),
                    cmd: Command::MakeKit {
                        item: k.id.clone(),
                        n: 1,
                    },
                });
            }
        }
        // 进小地图带的道具：家里有的每种带一件，血瓶之外装满背包为止。
        let kit: Vec<(String, u32)> = crate::data::content()
            .kits
            .iter()
            .filter(|k| v.resources[Res::get(&k.id)] > 0)
            .take(
                crate::data::balance()
                    .bag_slots
                    .saturating_sub(u32::from(carry > 0)) as usize,
            )
            .map(|k| (k.id.clone(), 1))
            .collect();
        // 清剿：派头一支在家待命、有人站得起来的小队。
        let ready = e.state.cycle.squads().find(|s| {
            s.trip.is_none()
                && s.route.is_empty()
                && s.once.is_none()
                && e.state
                    .cycle
                    .squad_fighters(s.id)
                    .any(|o| !o.fighter().down)
        });
        if let Some(sq) = ready {
            let here = crate::mech::travel::here(&e.state, sq.id);
            let walking = crate::mech::travel::walking(&e.state, sq.id);
            for x in &v.missions.sweeps {
                // 小队不在这一格：先走过去（`mech::travel`）。
                if walking || here != x.tile {
                    let Some(way) = crate::mech::travel::path(&e.state, here, x.tile) else {
                        continue;
                    };
                    if here == x.tile {
                        continue;
                    }
                    m.push(Item {
                        label: t!(
                            "cli.menu.travel",
                            squad = sq.id,
                            name = x.name,
                            tile = x.label,
                            n = way.len() - 1
                        ),
                        cmd: Command::Travel {
                            squad: sq.id,
                            tile: x.tile,
                        },
                    });
                    continue;
                }
                m.push(Item {
                    label: if x.revisit {
                        t!(
                            "cli.menu.place",
                            name = x.name,
                            tile = x.label,
                            n = x.groups,
                            squad = sq.id,
                            potions = carry
                        )
                    } else {
                        t!(
                            "cli.menu.sweep",
                            tile = x.label,
                            n = x.groups,
                            squad = sq.id,
                            potions = carry
                        )
                    },
                    cmd: Command::Sweep {
                        squad: sq.id,
                        tile: x.tile,
                        potions: carry,
                        kit: kit.clone(),
                    },
                });
            }
        }
        for x in &v.missions.board {
            let pick: Vec<&(u32, String)> = idle.iter().take(x.party_max).collect();
            if pick.is_empty() {
                continue;
            }
            let names: Vec<String> = pick.iter().map(|p| p.1.clone()).collect();
            m.push(Item {
                label: t!(
                    "cli.menu.start_mission",
                    mission = x.name,
                    who = list(&names)
                ),
                cmd: Command::StartMission {
                    mission: x.id.clone(),
                    people: pick.iter().map(|p| p.0).collect(),
                    items: vec![],
                    potions: if x.small_map { carry } else { 0 },
                    kit: if x.small_map { kit.clone() } else { vec![] },
                },
            });
        }
    }
    if !crate::mech::unlocks::all_open(&e.state) {
        m.retain(|i| e.allows(&i.cmd));
    }
    m
}

/// 小地图里喝一瓶血瓶：带了血瓶、有还站着的人受伤时一项（给伤最重的喝）。
fn heal_item(m: &mut Vec<Item>, skv: &crate::client::view::SkirmishView) {
    if skv.potions > 0 && skv.party.iter().any(|p| !p.down && p.hp < p.max) {
        m.push(Item {
            label: t!(
                "cli.menu.mission_heal",
                n = skv.potions,
                hp = crate::data::balance().potion_heal
            ),
            cmd: Command::MissionHeal { op: None },
        });
    }
}

/// 小地图里用带进来的道具：对人的（绷带）有还站着的人受伤时给伤最重的；对格子的给几个落点——
/// 闪光弹、毒瓶扔到够得着的每一组身上，雷放在往最近一组走的第一格，诱饵扔到够得着的、离小队最远
/// 的一格（把追猎的引开）。
fn kit_items(m: &mut Vec<Item>, e: &Engine, sk: &crate::mech::skirmish::Skirmish) {
    use crate::data::skirmish::KitUse;
    let (Some(map), Some(at)) = (sk.def(), sk.at) else {
        return;
    };
    if sk.end.is_some() {
        return;
    }
    let g = map.grid();
    let hurt = crate::mech::missions::party_health(&e.state, sk)
        .iter()
        .any(|w| w.2 > 0 && !w.3);
    for (id, n) in &sk.kit {
        let Some(def) = crate::data::content().kit(id) else {
            continue;
        };
        let name = Res::get(id).name();
        let mut cells: Vec<Cell> = Vec::new();
        match &def.effect {
            KitUse::Heal { hp } => {
                if hurt {
                    m.push(Item {
                        label: t!("cli.menu.mission_use_heal", name = name, n = n, hp = hp),
                        cmd: Command::MissionUse {
                            item: id.clone(),
                            op: None,
                            cell: None,
                        },
                    });
                }
                continue;
            }
            KitUse::Flash { .. } | KitUse::Fog { .. } => {
                for k in 0..map.groups.len() {
                    if let Some(c) = crate::mech::skirmish::group_at(map, sk, k)
                        .filter(|&c| sk.alive(k) && g.manhattan(at, c) <= def.reach)
                    {
                        cells.push(c);
                    }
                }
            }
            KitUse::Fire { .. } | KitUse::Watch { .. } | KitUse::Tent { .. } => {
                // 据点里先挑外壳里的一格（摆进屋里才算家具）。
                let rooms: Vec<Cell> = sk
                    .shells
                    .iter()
                    .flat_map(|s| crate::mech::skirmish::shell_cells(map, s))
                    .collect();
                let free: Vec<Cell> = g
                    .neighbors(at)
                    .filter(|&c| {
                        map.ground(c) != crate::data::skirmish::Ground::Wall
                            && crate::mech::skirmish::camp_at(sk, c).is_none()
                            && !(0..map.groups.len()).any(|k| {
                                sk.alive(k)
                                    && crate::mech::skirmish::group_at(map, sk, k) == Some(c)
                            })
                    })
                    .collect();
                cells.extend(
                    free.iter()
                        .find(|c| rooms.contains(c))
                        .or(free.first())
                        .copied(),
                );
            }
            KitUse::Wall {} | KitUse::Mine { .. } => {
                if let Some((_, goal)) = crate::mech::skirmish::nearest(map, sk) {
                    if let Ok(p) = crate::mech::skirmish::path_to(map, sk, goal) {
                        cells.extend(p.first().map(|&c| c as Cell));
                    }
                }
            }
            KitUse::Decoy { .. } => {
                cells.extend(
                    g.all()
                        .filter(|&c| {
                            map.ground(c) != crate::data::skirmish::Ground::Wall
                                && g.manhattan(at, c) <= def.reach
                        })
                        .max_by_key(|&c| (g.manhattan(at, c), std::cmp::Reverse(c))),
                );
            }
        }
        for c in cells {
            m.push(Item {
                label: t!(
                    "cli.menu.mission_use_cell",
                    name = name,
                    n = n,
                    at = g.label(c)
                ),
                cmd: Command::MissionUse {
                    item: id.clone(),
                    op: None,
                    cell: Some(c),
                },
            });
        }
    }
}

/// 射程里的敌对组：每组一项“远程先打”。
fn shoot_items(state: &GameState, m: &mut Vec<Item>, sk: &crate::mech::skirmish::Skirmish) {
    let Some(map) = sk.def() else { return };
    for k in 0..map.groups.len() {
        if crate::mech::skirmish::can_shoot(state, map, sk, k) {
            m.push(Item {
                label: t!("cli.menu.mission_shoot", n = k + 1),
                cmd: Command::MissionShoot { group: k as u16 },
            });
        }
    }
}

/// 据点里能盖的外壳：每种一项（家里的钱够时），盖在离小队最近、放得下的地方。
fn build_items(state: &GameState, m: &mut Vec<Item>, sk: &crate::mech::skirmish::Skirmish) {
    let Some(map) = sk.def() else { return };
    let Some(at) = sk.at else { return };
    if !map.build || sk.end.is_some() {
        return;
    }
    let g = map.grid();
    for def in &content().stronghold.shells {
        if !crate::mech::ledger::covers(&state.cycle, &def.cost) {
            continue;
        }
        let spot = g
            .all()
            .filter(|&c| {
                let mut probe = sk.clone();
                crate::mech::skirmish::build(map, &mut probe, &def.id, c).is_ok()
            })
            .min_by_key(|&c| (g.manhattan(at, c), c));
        if let Some(c) = spot {
            m.push(Item {
                label: t!(
                    "cli.menu.mission_build",
                    name = def.name.clone(),
                    at = g.label(c),
                    cost = cost_text(&def.cost)
                ),
                cmd: Command::MissionBuild {
                    shell: def.id.clone(),
                    cell: c,
                },
            });
        }
    }
}

/// 小地图里挨着的镇上的人：说话一项；开店的每样货买、卖各一项（做得成的）。
fn people_items(state: &GameState, m: &mut Vec<Item>, sk: &crate::mech::skirmish::Skirmish) {
    use crate::mech::skirmish as s;
    let Some(map) = sk.def() else { return };
    for k in 0..map.groups.len() {
        if !s::beside(map, sk, k) {
            continue;
        }
        let who = s::group_name(map, k);
        m.push(Item {
            label: t!("cli.menu.mission_talk", who = who),
            cmd: Command::MissionTalk { group: k as u16 },
        });
        let Some(shop) = map.groups[k]
            .shop
            .as_deref()
            .and_then(|x| content().town.shops.iter().find(|s| s.id == x))
        else {
            continue;
        };
        for w in &shop.sells {
            if crate::mech::ledger::covers(&state.cycle, &w.price) {
                m.push(Item {
                    label: t!(
                        "cli.menu.mission_buy",
                        who = who,
                        item = crate::data::Res::get(&w.item).name(),
                        price = cost_text(&w.price)
                    ),
                    cmd: Command::MissionTrade {
                        group: k as u16,
                        item: w.item.clone(),
                        buy: true,
                    },
                });
            }
        }
        for w in &shop.buys {
            if sk.loot[crate::data::Res::get(&w.item)] > 0 {
                m.push(Item {
                    label: t!(
                        "cli.menu.mission_sell",
                        who = who,
                        item = crate::data::Res::get(&w.item).name(),
                        price = cost_text(&w.price)
                    ),
                    cmd: Command::MissionTrade {
                        group: k as u16,
                        item: w.item.clone(),
                        buy: false,
                    },
                });
            }
        }
    }
}

/// 小地图里原地等一回合：图上有会走的敌人时一项。
fn wait_item(m: &mut Vec<Item>, sk: &crate::mech::skirmish::Skirmish) {
    let Some(map) = sk.def() else { return };
    if sk.at.is_some() && sk.end.is_none() && crate::mech::skirmish::moving(map) {
        m.push(Item {
            label: t!("cli.menu.mission_wait"),
            cmd: Command::MissionWait,
        });
    }
}

/// 小地图里这一趟的人的血和带进来的血瓶。
fn party_text(o: &mut String, skv: &crate::client::view::SkirmishView) {
    let who: Vec<String> = skv
        .party
        .iter()
        .map(|p| {
            if p.down {
                t!("cli.board.skirmish_down", name = p.name)
            } else {
                t!(
                    "cli.board.skirmish_hp",
                    name = p.name,
                    hp = p.hp,
                    max = p.max
                )
            }
        })
        .collect();
    line(
        o,
        t!(
            "cli.board.skirmish_party",
            who = list(&who),
            n = skv.potions
        ),
    );
    if !skv.kit.is_empty() {
        let items: Vec<String> = skv
            .kit
            .iter()
            .map(|k| {
                let name = crate::data::Res::get(&k.id).name();
                if k.effect.camp() {
                    t!("cli.board.skirmish_kit_camp", name = name, n = k.n)
                } else if k.on_cell {
                    t!(
                        "cli.board.skirmish_kit_item",
                        name = name,
                        n = k.n,
                        reach = k.reach
                    )
                } else {
                    t!("cli.board.skirmish_kit_self", name = name, n = k.n)
                }
            })
            .collect();
        line(o, t!("cli.board.skirmish_kit", list = list(&items)));
    }
    if !skv.loot.is_zero() {
        line(
            o,
            t!("cli.board.skirmish_loot", list = cost_text(&skv.loot)),
        );
    }
    if !skv.marks.is_empty() {
        let items: Vec<String> = skv
            .marks
            .iter()
            .map(|m| {
                t!(
                    "cli.board.skirmish_mark",
                    name = crate::data::Res::get(&m.item).name(),
                    at = m.label.clone()
                )
            })
            .collect();
        line(o, t!("cli.board.skirmish_marks", list = list(&items)));
    }
}

/// 走完、打完以后每人的血（倒下的写倒下）。
fn after_text(after: &crate::client::view::SkirmishView) -> String {
    list(
        &after
            .party
            .iter()
            .map(|p| {
                if p.down {
                    t!("cli.board.skirmish_down", name = p.name)
                } else {
                    t!(
                        "cli.board.skirmish_hp",
                        name = p.name,
                        hp = p.hp,
                        max = p.max
                    )
                }
            })
            .collect::<Vec<_>>(),
    )
}

/// 小地图上能做的：没进门时每个入口一项，进门后每个还在、走得到的组一项（走到挨着它的格子）。
fn skirmish_items(m: &mut Vec<Item>, e: &Engine, sk: &crate::mech::skirmish::Skirmish) {
    let Some(map) = sk.def() else { return };
    let g = map.grid();
    if sk.at.is_none() {
        for (i, c) in map.entrances().into_iter().enumerate() {
            m.push(Item {
                label: t!("cli.menu.mission_enter", at = g.label(c)),
                cmd: Command::MissionEnter { entrance: i },
            });
        }
        return;
    }
    for (k, grp) in map.groups.iter().enumerate() {
        let Some((cell, steps)) = crate::mech::skirmish::approach(map, sk, k) else {
            continue;
        };
        // 路上先挨上别的组就在那里停下开打（和网页点格子时的路线预演一样）。
        // 路上先挨上别的组就在那里停下开打、或者先惊动了会走的敌人就停下（和网页点格子时的路线
        // 预演一样，敌人一格一格走）。
        let plan = crate::mech::skirmish::plan(&e.state, map, sk, cell).ok();
        let fight = plan
            .as_ref()
            .and_then(|p| p.fight_at.filter(|&s| s + 1 < steps).map(|s| (p, s)));
        let roused = plan
            .as_ref()
            .and_then(|p| p.roused_at.filter(|&s| s + 1 < steps).map(|s| (p, s)));
        let label = if let Some((p, s)) = fight {
            let at = p.path[s];
            let mut there = sk.clone();
            if let Some(pos) = p.foes.get(s) {
                for (k, &c) in pos.iter().enumerate() {
                    there.set_pos(k, c);
                }
            }
            there.at = Some(at);
            let first = crate::mech::skirmish::contact(map, &there, at)
                .first()
                .copied()
                .unwrap_or(k as u16);
            t!(
                "cli.menu.mission_walk_stop",
                n = k + 1,
                foes = foes_text(&grp.foes),
                at = g.label(at),
                steps = s + 1,
                m = first + 1
            )
        } else if let Some((p, s)) = roused {
            t!(
                "cli.menu.mission_walk_roused",
                n = k + 1,
                foes = foes_text(&grp.foes),
                at = g.label(p.path[s]),
                steps = s + 1
            )
        } else {
            t!(
                "cli.menu.mission_walk",
                n = k + 1,
                foes = foes_text(&grp.foes),
                at = g.label(cell),
                steps = steps
            )
        };
        // 打完预计：这一趟走完、打完每人剩多少血（和真走一样算）。
        let label = match e.walk_after(cell) {
            Some(after) => t!(
                "cli.menu.mission_walk_after",
                walk = label,
                who = after_text(&after)
            ),
            None => label,
        };
        m.push(Item {
            label,
            cmd: Command::MissionWalk { cell },
        });
    }
}

/// How much a building suits a plot for the tide forecast: one that acts on the defenders near it
/// (`defence`) wants the tile the tide comes for (2) or one within its reach (1); a defence
/// building that only adds posts wants another plot of that tile's district (1).
fn tide_pref(e: &Engine, v: &View, def: &crate::data::FacilityDef, tile: Cell) -> i32 {
    let targets: Vec<Cell> = v.tide.iter().map(|x| x.tile).collect();
    if targets.is_empty() {
        return 0;
    }
    if !def.defence.is_empty() {
        if targets.contains(&tile) {
            return 2;
        }
        let near = targets
            .iter()
            .any(|t| board::manhattan(*t, tile) <= def.radius);
        return near as i32;
    }
    let same = targets
        .iter()
        .any(|t| *t != tile && e.state.cycle.district_of(*t) == e.state.cycle.district_of(tile));
    (def.kind == crate::data::FacilityKind::Defense && same) as i32
}

/// The 邻格联动 (basis points) a building of `def` would get on `tile` from what stands on its
/// four sides now.
fn link_gain(e: &Engine, v: &View, def: &crate::data::FacilityDef, tile: Cell) -> i32 {
    let near = |n: Cell| {
        let x = &v.tiles[n as usize];
        content().def(x.usage_id()).filter(|_| x.owned)
    };
    crate::mech::reactions::links_with(&e.state.cycle, tile, def, near)
        .iter()
        .map(|l| l.output_bp)
        .sum()
}

/// 重摆 in the menu: a building that stands off its old plot while that plot of ours is homes goes
/// back onto it; 自动摆放 for each district where it would change something; a 钉子 for each
/// building raised above its first level (the ones worth keeping where they are), and off again.
fn layout_items(e: &mut Engine, v: &View, m: &mut Vec<Item>) {
    let name_of = |id: &str| {
        content()
            .facility(id)
            .map(|f| f.name.clone())
            .unwrap_or(id.to_string())
    };
    for x in v.tiles.iter().filter(|x| x.owned && !x.alert) {
        let Some(f) = content().facility(x.usage_id()) else {
            continue;
        };
        if x.former_id() == Some(f.id.as_str()) {
            continue;
        }
        let spot = v.tiles.iter().find(|y| {
            y.owned
                && !y.alert
                && y.usage_id() == crate::data::hooks::HOUSING
                && y.former_id() == Some(f.id.as_str())
        });
        let Some(y) = spot else { continue };
        let cmd = Command::MoveBuilding { from: x.i, to: y.i };
        if e.dry_run(&cmd).ok {
            m.push(Item {
                label: t!(
                    "cli.menu.move_former",
                    name = f.name,
                    from = x.r#ref.name,
                    to = y.r#ref.name,
                    pct = crate::data::balance().former_bonus_bp / 100
                ),
                cmd,
            });
        }
    }
    for d in v.districts.iter().filter(|d| d.owned > 0) {
        let cmd = Command::AutoLayout { district: d.id };
        if !e.allows(&cmd) {
            continue;
        }
        let Some(plan) = crate::mech::layout::auto_preview(&e.state, d.id) else {
            continue;
        };
        if !plan.is_empty() {
            let moves: Vec<String> = plan
                .iter()
                .map(|(f, tile)| {
                    t!(
                        "cli.menu.auto_layout_to",
                        name = name_of(f),
                        tile = board::label(*tile)
                    )
                })
                .collect();
            m.push(Item {
                label: t!(
                    "cli.menu.auto_layout",
                    district = d.r#ref.name,
                    moves = moves.join(&t!("cli.sep.comma"))
                ),
                cmd,
            });
        }
    }
    for x in v.tiles.iter().filter(|x| x.owned && !x.alert) {
        let raised = x.upgrade.as_ref().is_some_and(|u| u.level > 1);
        if !(x.pinned || raised) || content().facility(x.usage_id()).is_none() {
            continue;
        }
        m.push(Item {
            label: t!(
                if x.pinned {
                    "cli.menu.unpin"
                } else {
                    "cli.menu.pin"
                },
                name = name_of(x.usage_id()),
                tile = x.r#ref.name
            ),
            cmd: Command::PinBuilding {
                tile: x.i,
                on: !x.pinned,
            },
        });
    }
}

pub fn menu_text(e: &mut Engine, items: &[Item]) -> String {
    let here = e.state.here();
    let out = crate::l10n::unhide(menu_text_text(e, items));
    drop(here);
    out
}

fn menu_text_text(e: &mut Engine, items: &[Item]) -> String {
    let _here = e.state.here();
    let v = e.view();
    let sq = v.squads.first().map(|s| s.id).unwrap_or(1);
    let mut o = String::new();
    line(&mut o, t!("cli.menu.header"));
    for (i, it) in items.iter().enumerate() {
        line(&mut o, format!("  {}. {}", i + 1, it.label));
    }
    if v.phase != Phase::Active {
        // The hints below are about the map.
        return o;
    }
    if wait_unit(&v) == 1 {
        // A fast map: say that waiting goes by the second here.
        line(
            &mut o,
            t!("cli.menu.wait_secs", max = clock_text(max_wait_secs(&v))),
        );
    }
    if !v.locked.is_empty() {
        // The hints below name routes, squads and garrisons, which may still be locked.
        return o;
    }
    line(
        &mut o,
        t!(
            "cli.menu.other",
            sq = sq,
            squad_size = crate::data::balance().squad_size
        ),
    );
    o
}

/// One line of results for logs and comparisons (ASCII keys, content names as they are).
pub fn summary(e: &mut Engine) -> String {
    let here = e.state.here();
    let out = crate::l10n::unhide(summary_text(e));
    drop(here);
    out
}

fn summary_text(e: &mut Engine) -> String {
    let _here = e.state.here();
    let v = e.view();
    let st = e.state.cycle.stats.clone();
    let lit = v.research.codex.iter().filter(|c| c.seen).count();
    let held: Vec<String> = v
        .research
        .held
        .iter()
        .map(|d| d.r#ref.name.clone())
        .collect();
    // The currency and what research costs, keyed by resource id.
    let stock: Vec<String> = [ResRole::Currency, ResRole::Research]
        .map(Res::with)
        .iter()
        .map(|&r| format!("{}={}", r.id(), v.resources[r]))
        .collect();
    format!(
        "h={} owned={} ring={} held={} lost={} alerts={} exp={} ops={} doctrines={} reactions={} lit={} {} [{}]",
        hour(e, &v),
        v.tiles.iter().filter(|x| x.owned).count(),
        st.max_ring,
        st.surges_held,
        st.surges_lost,
        v.tiles.iter().filter(|x| x.alert).count(),
        v.results.total,
        v.operatives.len(),
        held.len(),
        e.state.cycle.reactions.values().sum::<u32>(),
        lit,
        stock.join(" "),
        held.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serde lists every command name when it meets an unknown one; the reference must match.
    #[test]
    fn samples_cover_every_command() {
        let err = serde_json::from_str::<Command>(r#"{"cmd":"__none__"}"#)
            .unwrap_err()
            .to_string();
        let mut all: Vec<String> = err
            .split('`')
            .skip(3)
            .step_by(2)
            .map(String::from)
            .collect();
        all.sort();
        let mut have: Vec<String> = samples().iter().map(cmd_name).collect();
        have.sort();
        assert_eq!(
            have, all,
            "add the new command to textui::samples and cli.cmd.*"
        );
        for c in samples() {
            let key = format!("cli.cmd.{}", cmd_name(&c));
            if reach(&c) != Reach::BetweenCycles {
                assert!(crate::l10n::has(&key), "missing {key}");
            }
        }
    }

    /// Every menu item is something the engine accepts, and no text is left as a bare key.
    #[test]
    fn menu_items_apply_and_text_resolves() {
        let opts = Options::default();
        let mut e = new_game(1);
        let mut kinds = std::collections::BTreeSet::new();
        for turn in 0..10 {
            claim_tasks(&mut e);
            let since = e.state.time - MAX_WAIT * 3600;
            let text = board(&mut e, since, &opts) + &info(&mut e);
            let items = menu(&mut e, &opts);
            let text = text + &menu_text(&mut e, &items);
            assert!(!text.contains("cli."), "unresolved key in:\n{text}");
            for it in &items {
                let dry = e.dry_run(&it.cmd);
                assert!(
                    dry.ok,
                    "menu offers a refused command: {} ({:?})",
                    it.label, dry.error
                );
                kinds.insert(cmd_name(&it.cmd));
            }
            // Take a different kind of item each turn so the state moves around.
            if let Some(it) = items.get(turn % items.len().max(1)) {
                let _ = run(&mut e, &it.cmd.clone(), &opts);
            }
            let now = e.state.time;
            e.advance(now + MAX_WAIT * 3600);
        }
        for k in ["sortie", "claim", "build"] {
            assert!(kinds.contains(k), "menu never offered {k}: {kinds:?}");
        }
    }

    /// The HQ page shows in a cycle (a line on the board, everything in info) and between
    /// cycles, where the board used to index an empty map and the maps are now menu items.
    #[test]
    fn hq_is_shown_in_and_between_cycles() {
        let opts = Options::default();
        let mut e = new_game(0);
        let now = e.state.time;
        e.advance(now + 24 * 3600);
        let v = e.view();
        let line = t!(
            "cli.board.org",
            level = v.org.level,
            exp = v.org.exp,
            next = v.org.next.unwrap()
        );
        let text = board(&mut e, now, &opts);
        assert!(text.contains(&line));
        assert!(text.contains(&v.modifier_ref.as_ref().unwrap().name));
        let text = info(&mut e);
        assert!(v.org.perks.iter().all(|p| text.contains(&p.text)));
        assert!(v.org.rules.iter().all(|r| text.contains(&r.desc)));
        assert!(v.org.specials.iter().all(|x| text.contains(&x.rule)));
        assert!(v.research.library.iter().all(|d| text.contains(&d.desc)));

        e.command(&Command::Collapse).unwrap();
        let v = e.view();
        assert!(v.org.exp > 0);
        assert_eq!(hour(&e, &v), 0);
        let text = board(&mut e, now, &opts);
        assert!(!text.contains("cli."), "unresolved key in:\n{text}");
        assert!(text.contains(&t!("cli.between.title", n = v.org.cycles)));
        assert!(v.org.perks.iter().all(|p| text.contains(&p.text)));
        assert!(text.contains(&v.org.history[0].modifier_ref.as_ref().unwrap().name));
        assert!(v.events.iter().any(|x| text.contains(&x.text)));
        let items = menu(&mut e, &opts);
        assert_eq!(items.len(), v.previews.len());
        assert!(!menu_text(&mut e, &items).contains("cli."));
        for it in &items {
            assert!(matches!(it.cmd, Command::ChooseMap { .. }));
            assert!(e.dry_run(&it.cmd).ok, "{}", it.label);
        }
        run(&mut e, &items[1].cmd, &opts).unwrap();
        let v = e.view();
        assert_eq!(v.phase, Phase::Active);
        assert_eq!(hour(&e, &v), 0);
        assert!(board(&mut e, now, &opts).contains(&v.modifier_ref.as_ref().unwrap().name));
    }

    /// The stash shows on the board and with ids in info; equipping and sealing by those ids
    /// works. An equipped item leaves the stash and shows on the operative; a sealed one stays in
    /// the stash (sealing only marks it to come back next cycle) and also shows in the sealed list.
    #[test]
    fn stash_and_equipment_are_shown() {
        let opts = Options::default();
        let mut e = new_game(0);
        let now = e.state.time;
        assert!(board(&mut e, now, &opts).contains(&t!("cli.board.stash_empty")));
        let items: Vec<String> = content()
            .equipment
            .iter()
            .take(2)
            .map(|x| x.id.clone())
            .collect();
        for it in &items {
            e.state.cycle.stash(it);
        }
        let v = e.view();
        let text = board(&mut e, now, &opts) + &info(&mut e);
        assert!(!text.contains("cli."), "unresolved key in:\n{text}");
        for it in &v.inventory {
            assert!(text.contains(&it.r#ref.name) && text.contains(&format!("（{}）", it.id)));
        }
        let op = v.operatives[0].id;
        let equip = format!(r#"{{"cmd":"equip","op":{op},"item":"{}"}}"#, items[0]);
        run(&mut e, &parse_json(&equip).unwrap(), &opts).unwrap();
        let seal = format!(r#"{{"cmd":"seal","item":"{}","on":true}}"#, items[1]);
        run(&mut e, &parse_json(&seal).unwrap(), &opts).unwrap();
        let v = e.view();
        assert_eq!(v.inventory.len(), 1);
        assert_eq!(v.inventory[0].id, items[1]);
        let it = v.operatives[0].equipment.as_ref().unwrap();
        let short = t!(
            "cli.op.equip_short",
            name = it.r#ref.name,
            rw = rw(&it.reads, &it.writes)
        );
        assert!(board(&mut e, now, &opts).contains(&short));
        let text = info(&mut e);
        assert!(text.contains(&it.desc));
        let sealed = &v.sealed[0];
        assert!(text.contains(&t!(
            "cli.sealed_item",
            name = sealed.r#ref.name,
            id = sealed.id
        )));
    }

    /// What the web's operative page shows is in info: origin, base stats, growing traits,
    /// skill ids and the combat rules with their JSON, which set_gambits takes back as printed.
    #[test]
    fn operative_page_is_shown() {
        let opts = Options::default();
        let mut e = new_game(0);
        let now = e.state.time;
        e.advance(now + 24 * 3600);
        let v = e.view();
        let text = info(&mut e);
        assert!(!text.contains("cli."), "unresolved key in:\n{text}");
        for o in &v.operatives {
            assert!(text.contains(&o.origin));
            for s in Stat::all() {
                assert!(text.contains(&t!("cli.op.stat", name = s.name(), n = o.stats[s.idx()])));
            }
            assert!(o.growing.iter().all(|g| text.contains(&g.hint)));
            assert!(o
                .skills
                .iter()
                .all(|s| text.contains(&format!("（{}）", s.id))));
            for g in &o.gambits {
                assert!(text.contains(&serde_json::to_string(g).unwrap()));
            }
        }
        let header = t!("cli.op.gambits", on = 0, slots = 0);
        let header = header.split('（').next().unwrap();
        assert_eq!(text.matches(header).count(), v.operatives.len());

        // Reorder and switch off a rule by sending back the printed JSON, then lock.
        let o = &v.operatives[0];
        let mut rules: Vec<String> = o
            .gambits
            .iter()
            .rev()
            .map(|g| serde_json::to_string(g).unwrap())
            .collect();
        rules[0] = rules[0].replace(r#""on":true"#, r#""on":false"#);
        let cmd = format!(
            r#"{{"cmd":"set_gambits","op":{},"gambits":[{}]}}"#,
            o.id,
            rules.join(",")
        );
        run(&mut e, &parse_json(&cmd).unwrap(), &opts).unwrap();
        let lock = format!(r#"{{"cmd":"lock","op":{},"locked":true}}"#, o.id);
        run(&mut e, &parse_json(&lock).unwrap(), &opts).unwrap();
        let v = e.view();
        let o = &v.operatives[0];
        assert!(!o.gambits[0].on);
        let text = info(&mut e);
        assert!(text.contains(&gambit_line(o, 1, &o.gambits[0])));
        assert!(text.contains(&t!("cli.op.locked")));
        assert!(board(&mut e, now, &opts).contains(&t!("cli.op.lock_short")));
    }

    /// The set_gambits help names every condition, action and target the JSON can take.
    #[test]
    fn set_gambits_help_lists_every_choice() {
        let help = t!("cli.cmd.set_gambits");
        let tag = sample_tag();
        let conds = [
            Cond::Always,
            Cond::SelfHpBelow { pct: 0 },
            Cond::SelfHpAbove { pct: 0 },
            Cond::AllyHpBelow { pct: 0 },
            Cond::EnemyHasTag { tag },
            Cond::SelfHasTag { tag },
            Cond::EnemyTagAtLeast { tag, n: 0 },
            Cond::AnyTagAtLeast { n: 0 },
            Cond::EnemyCountAtLeast { n: 0 },
            Cond::WaveAtLeast { n: 0 },
            Cond::RoundAtLeast { n: 0 },
        ];
        // Each condition also has words (cond_text has no catch-all arm).
        assert!(conds.iter().all(|c| !cond_text(c).contains("cli.")));
        let acts = [
            Act::Skill { skill: "x".into() },
            Act::RetreatPlanned,
            Act::RetreatEmergency,
        ];
        let name = |v: serde_json::Value| v["t"].as_str().unwrap().to_string();
        let mut words: Vec<String> = conds
            .iter()
            .map(|c| name(serde_json::to_value(c).unwrap()))
            .chain(acts.iter().map(|a| name(serde_json::to_value(a).unwrap())))
            .collect();
        for t in [
            Target::Default,
            Target::FrontLowest,
            Target::BackFirst,
            Target::HighestAtk,
            Target::WithTag,
            Target::LowestAlly,
            Target::SelfUnit,
            Target::MostTags,
        ] {
            assert!(!target_text(t).contains("cli."));
            words.push(
                serde_json::to_value(t)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string(),
            );
        }
        for w in words {
            assert!(
                help.contains(&w),
                "cli.cmd.set_gambits does not mention {w}"
            );
        }
    }

    #[test]
    fn control_group_cannot_research() {
        let opts = Options {
            research: false,
            ..Options::default()
        };
        let mut e = new_game(0);
        assert!(run(&mut e, &Command::Research, &opts).is_err());
        assert!(menu(&mut e, &opts).iter().all(|i| !is_research(&i.cmd)));
    }

    #[test]
    fn labels_in_json() {
        let c = parse_json(r#"{"cmd":"garrison","op":1,"tile":"H7"}"#).unwrap();
        assert!(
            matches!(c, Command::Garrison { tile: Some(t), .. } if t == parse_label("H7").unwrap())
        );
    }

    /// Every command is in the unlock registry (or deliberately ungated), and so is every
    /// building: a new one has to be filed under an unlock (docs/unlocks.md).
    #[test]
    fn every_command_and_facility_is_in_the_unlock_registry() {
        let reg = &content().unlocks;
        for c in samples() {
            match c.system() {
                None => assert!(
                    matches!(
                        c,
                        Command::ChooseMap { .. }
                            | Command::FoundDepartment { .. }
                            // Looks only (a district's colour).
                            | Command::PaintDistrict { .. }
                            // Small-map moves: the command that opened the trip (mission, sweep) is gated.
                            | Command::MissionFight
                            | Command::MissionEnter { .. }
                            | Command::MissionWalk { .. }
                            | Command::MissionLeave
                            | Command::MissionHeal { .. }
                            | Command::MissionWait
                            | Command::MissionTalk { .. }
                            | Command::MissionTrade { .. }
                            | Command::MissionBuild { .. }
                            | Command::MissionShoot { .. }
                            | Command::Brew { .. }
                            | Command::MakeKit { .. }
                            | Command::MissionUse { .. }
                    ),
                    "{c:?} is ungated"
                ),
                Some(s) => assert!(reg.of_system(s).is_some(), "{c:?}: {s:?} has no unlock"),
            }
        }
        for f in &content().facilities {
            assert!(
                reg.of_facility(&f.id).is_some() || reg.ungated_facilities.contains(&f.id),
                "facility {} is in no unlock",
                f.id
            );
        }
        for r in &content().rules {
            assert!(
                reg.of_rule(&r.id).is_some(),
                "rule {} is in no unlock",
                r.id
            );
        }
    }

    fn tutorial_game() -> Engine {
        Engine::new_map(1, T0, DEVICE, "home").unwrap()
    }

    #[test]
    fn tutorial_shows_only_what_is_open() {
        let opts = Options::default();
        let mut e = tutorial_game();
        let items = menu(&mut e, &opts);
        assert!(!items.is_empty());
        assert!(items.iter().all(|i| e.allows(&i.cmd)));
        assert!(items.iter().all(|i| matches!(
            &i.cmd,
            Command::Claim { .. } | Command::Sortie { repeat: false, .. } | Command::Recall { .. }
        )));
        assert!(items
            .iter()
            .any(|i| matches!(&i.cmd, Command::Sortie { repeat: false, .. })));
        let text = board(&mut e, 0, &opts);
        assert!(text.contains(&t!("cli.board.departments")));
        let dept = content().departments.get("dispatch_office").unwrap();
        assert!(text.contains(&dept.name));
        let hidden = content().departments.get("research_office").unwrap();
        assert!(
            !text.contains(&hidden.name),
            "later departments stay hidden"
        );
        assert!(text.contains(&t!("cli.board.next")));
        let build = &content().unlocks.get("build").unwrap();
        assert!(text.contains(&build.hint));
        assert!(!text.contains(&t!("cli.routine.title")));
        let info = info(&mut e);
        assert!(!info.contains(&t!("cli.info.facilities")));
        assert!(!info.contains(r#"{"cmd":"research"}"#));
        let v: serde_json::Value = serde_json::from_str(&e.view_json()).unwrap();
        for key in [
            "research",
            "armory",
            "tasks",
            "facilities",
            "candidates",
            "inventory",
        ] {
            assert!(v.get(key).is_none(), "{key} is shown while locked");
        }
        assert!(v["org"].get("rules").is_none());
        assert_eq!(v["next"][0]["id"], "build");
        assert_eq!(
            (v["next"][0]["have"].as_i64(), v["next"][0]["need"].as_i64()),
            (Some(0), Some(2))
        );
        assert!(v["locked"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "research"));
    }

    #[test]
    fn default_games_have_no_unlock_fields() {
        let mut e = new_game(1);
        let v: serde_json::Value = serde_json::from_str(&e.view_json()).unwrap();
        assert!(v.get("locked").is_none() && v.get("next").is_none());
        for key in [
            "research",
            "armory",
            "tasks",
            "facilities",
            "candidates",
            "inventory",
        ] {
            assert!(v.get(key).is_some(), "{key} is missing");
        }
    }
}
