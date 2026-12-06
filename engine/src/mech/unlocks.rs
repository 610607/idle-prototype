//! 解锁（docs/unlocks.md）：哪些系统开了、开放条件的进度、命令被不被接受。
//!
//! 状态在 `Cycle::unlocks`：`None` 是全部开放（随机地图的局，开局档案 `default`），这时这里的
//! 每个函数都直接放行、不记数、不出事件，所以正式局的行为和局面数据都和没有这套机制时一样。
//! 有状态时，每条命令被接受以后、时间线上每个时刻处理完以后，按登记表的顺序检查一遍条件
//! （[`refresh`]），新开的解锁写一条事件。

use crate::data::content;
use crate::data::event::{Event, EventKind as Happened};
use crate::data::refs::RefKind;
use crate::data::unlocks::{Condition, DepartmentDef, System, UnlockDef, HOUSING};
use crate::mech::intent::Command;
use crate::mech::state::{EventKind, GameState, Phase, Unlocks};
use crate::{l10n, t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::FoundDepartment { department } => found(state, department),
        _ => return None,
    })
}

/// How a game starts (the start configuration's unlock part). `Start::default()` is today's
/// random-map game; `Start::tutorial()` opens only chapter one's opening.
#[derive(Clone, Debug)]
pub struct Start {
    /// Unlock profile id (`unlocks.json`, `profiles`).
    pub profile: String,
}

impl Default for Start {
    fn default() -> Self {
        Start {
            profile: crate::data::start::start().profile.clone(),
        }
    }
}

impl Start {
    pub fn tutorial() -> Self {
        Start {
            profile: content()
                .map(&crate::data::start::start().tutorial_map)
                .map(|m| m.unlocks.clone())
                .unwrap_or_default(),
        }
    }
}

/// The unlock state a game with this profile starts with (`None`: everything open).
pub fn start(profile: &str) -> Option<Unlocks> {
    let p = content()
        .unlocks
        .profile(profile)
        .unwrap_or_else(|| panic!("unknown unlock profile {profile}"));
    if p.all {
        return None;
    }
    Some(Unlocks {
        profile: profile.to_string(),
        open: p.open.iter().cloned().collect(),
        ..Default::default()
    })
}

fn condition<'a>(u: &'a Unlocks, def: &'a UnlockDef) -> &'a Condition {
    content()
        .unlocks
        .profile(&u.profile)
        .and_then(|p| p.when.get(&def.id))
        .unwrap_or(&def.when)
}

/// Whether everything is open (no unlock state).
pub fn all_open(state: &GameState) -> bool {
    state.cycle.unlocks.is_none()
}

/// Whether an unlock id is open.
pub fn is_open(state: &GameState, id: &str) -> bool {
    state
        .cycle
        .unlocks
        .as_ref()
        .is_none_or(|u| u.open.contains(id))
}

/// Whether a command group / view block is open (an ungated one always is).
pub fn system_open(state: &GameState, s: System) -> bool {
    match &state.cycle.unlocks {
        None => true,
        Some(u) => content()
            .unlocks
            .of_system(s)
            .is_none_or(|d| u.open.contains(&d.id)),
    }
}

/// Whether a building (facility id or `housing`) may be built, the build system aside.
pub fn facility_open(state: &GameState, id: &str) -> bool {
    match &state.cycle.unlocks {
        None => true,
        Some(u) => content()
            .unlocks
            .of_facility(id)
            .is_none_or(|d| u.open.contains(&d.id)),
    }
}

/// Phase and unlock gates shared by command execution and sortie previews.
pub(super) fn available(state: &GameState, cmd: &Command) -> Result<(), String> {
    let active = state.cycle.phase == Phase::Active;
    if !active
        && !matches!(
            cmd,
            Command::ChooseMap { .. }
                | Command::SetRule { .. }
                | Command::Archive { .. }
                | Command::ClaimTask { .. }
        )
    {
        return Err(t!("err.choose_map_first"));
    }
    check(state, cmd)
}

/// Whether an automation rule may be switched, the rules system aside.
pub fn rule_open(state: &GameState, id: &str) -> bool {
    match &state.cycle.unlocks {
        None => true,
        Some(u) => content()
            .unlocks
            .of_rule(id)
            .is_none_or(|d| u.open.contains(&d.id)),
    }
}

/// Systems that are locked now, in `System::ALL` order (empty when everything is open).
pub fn locked_systems(state: &GameState) -> Vec<System> {
    if all_open(state) {
        return vec![];
    }
    System::ALL
        .into_iter()
        .filter(|s| !system_open(state, *s))
        .collect()
}

fn refuse(def: &UnlockDef) -> String {
    t!(
        "err.locked",
        name = RefKind::Unlock.mark(&def.id, &def.name)
    )
}

/// Whether the command is open: its system, and the building or rule it names. The error names
/// the unlock it waits for.
pub fn check(state: &GameState, cmd: &Command) -> Result<(), String> {
    let Some(u) = &state.cycle.unlocks else {
        return Ok(());
    };
    let reg = &content().unlocks;
    let closed = |d: Option<&UnlockDef>| -> Result<(), String> {
        match d {
            Some(d) if !u.open.contains(&d.id) => Err(refuse(d)),
            _ => Ok(()),
        }
    };
    if let Some(s) = cmd.system() {
        closed(reg.of_system(s))?;
    }
    match cmd {
        Command::Build { facility, .. } => {
            closed(reg.of_facility(facility.as_deref().unwrap_or(HOUSING)))
        }
        Command::SetRule { rule, .. } => closed(reg.of_rule(rule)),
        // Claiming and stationing someone at once also needs the garrison system.
        Command::Claim {
            garrison: Some(_), ..
        } => closed(reg.of_system(System::Garrison)),
        _ => Ok(()),
    }
}

/// What the player did with an accepted command, as an event (the conditions' `count`, R5).
fn played(cmd: &Command) -> Option<Event<u32>> {
    Some(match cmd {
        // 出击 1 趟 by hand; a standing route set (not cleared).
        Command::Sortie { repeat: false, .. } => Event::new(Happened::Dispatched),
        Command::Sortie {
            repeat: true,
            anchors,
            ..
        } if !anchors.is_empty() => Event::new(Happened::RouteSet),
        Command::Claim { .. } => Event::new(Happened::Claimed),
        Command::Build { .. } => Event::new(Happened::Built),
        Command::Hire { .. } => Event::new(Happened::Hired),
        // 一键治疗 says it once for each one it healed (`medic::heal_all`).
        Command::Heal { .. } => Event::new(Happened::Healed),
        Command::Equip { item: Some(_), .. } => Event::new(Happened::Equipped),
        Command::MoveBuilding { .. } | Command::PlaceBuilding { .. } => {
            Event::new(Happened::Rearranged)
        }
        Command::AutoLayout { .. } => Event::new(Happened::AutoLaidOut),
        _ => return None,
    })
}

/// After an accepted command: say what the player did (the event bus counts it, in every game:
/// departments read it too), then check the conditions (when there is unlock state).
pub fn after_command(state: &mut GameState, cmd: &Command) {
    if let Some(ev) = played(cmd) {
        crate::mech::bus::emit(state, ev);
    }
    if state.cycle.unlocks.is_some() {
        refresh(state);
    }
}

/// Progress toward a condition as (have, need), `have` capped at `need`; `None` for `never`.
/// Works without unlock state too (won tiles are only tracked with it).
pub fn progress(state: &GameState, c: &Condition) -> Option<(i32, i32)> {
    crate::mech::measure::progress(state, c)
}

fn met(state: &GameState, c: &Condition) -> bool {
    crate::mech::measure::holds(state, c)
}

fn after_met(u: &Unlocks, def: &UnlockDef) -> bool {
    def.after.as_ref().is_none_or(|a| u.open.contains(a))
}

/// 时钟：每一刻处理完以后查一遍解锁（`registry::BEATS`）。
pub const REFRESH: crate::mech::wiring::Beat =
    crate::mech::wiring::Beat::each_instant("unlocks", |s, _, _| refresh(s));

/// Check every closed unlock in registry order and open those whose condition holds (an unlock's
/// `after` is always listed earlier, so one pass is enough). Each one opened writes an event.
pub fn refresh(state: &mut GameState) {
    if state.cycle.unlocks.is_none() {
        return;
    }
    // Wins from the trips that came back (each squad's last trip stays until its next return).
    let wins: Vec<u16> = state
        .cycle
        .squads()
        .filter_map(|s| s.last.as_ref())
        .flat_map(|t| t.results.iter())
        .filter(|r| r.outcome == crate::mech::battle::report::Outcome::Victory)
        .map(|r| r.tile)
        .collect();
    state.cycle.unlocks.as_mut().unwrap().won.extend(wins);
    // Read with the unlocks in place: a condition may read them (`won` on a tile).
    let mut opened = Vec::new();
    for def in &content().unlocks.unlocks {
        let u = state.cycle.unlocks.as_ref().unwrap();
        if u.open.contains(&def.id) || !after_met(u, def) {
            continue;
        }
        if met(state, condition(u, def)) {
            state
                .cycle
                .unlocks
                .as_mut()
                .unwrap()
                .open
                .insert(def.id.clone());
            opened.push(def.id.clone());
        }
    }
    for id in opened {
        announce(state, &id);
    }
}

fn announce(state: &mut GameState, id: &str) {
    state.event(
        EventKind::Unlock,
        txt!("event.unlocked", name = l10n::name("unlock", id)),
        None,
        None,
        None,
    );
}

/// Opens an unlock whatever its condition (a department, the cycle shell). No-op when open.
pub fn grant(state: &mut GameState, id: &str) {
    let Some(u) = state.cycle.unlocks.as_mut() else {
        return;
    };
    if content().unlocks.get(id).is_none() || !u.open.insert(id.to_string()) {
        return;
    }
    announce(state, id);
    refresh(state);
}

/// One closed unlock whose prerequisite is open, with its progress.
#[derive(Clone, Debug)]
pub struct Next {
    pub id: String,
    pub condition: Condition,
    pub have: i32,
    pub need: i32,
}

/// The first `k` closed unlocks (registry order) whose `after` is open and whose condition can be
/// met by playing (not `Never`): what the player is working toward.
pub fn next(state: &GameState, k: usize) -> Vec<Next> {
    let Some(u) = &state.cycle.unlocks else {
        return vec![];
    };
    content()
        .unlocks
        .unlocks
        .iter()
        .filter(|d| !u.open.contains(&d.id) && after_met(u, d))
        .filter_map(|d| {
            let c = condition(u, d);
            let (have, need) = progress(state, c)?;
            Some(Next {
                id: d.id.clone(),
                condition: c.clone(),
                have,
                need,
            })
        })
        .take(k)
        .collect()
}

// ---------------------------------------------------------------------------
// Departments (`departments.json`): founded once, kept by the organisation.

/// Whether a department is listed at all (its `shown_after` unlock is open, or it has none).
pub fn department_shown(state: &GameState, d: &DepartmentDef) -> bool {
    d.shown_after.as_deref().is_none_or(|u| is_open(state, u))
}

/// A department's founding condition in this game: the start profile's own, or its
/// `departments.json` one.
pub fn department_when<'a>(state: &GameState, d: &'a DepartmentDef) -> &'a Condition {
    state
        .cycle
        .unlocks
        .as_ref()
        .and_then(|u| content().unlocks.profile(&u.profile))
        .and_then(|p| p.departments.get(&d.id))
        .unwrap_or(&d.when)
}

/// Progress toward founding a department, as (have, need).
pub fn department_progress(state: &GameState, d: &DepartmentDef) -> (i32, i32) {
    progress(state, department_when(state, d)).unwrap_or((0, 1))
}

/// Whether a department could be founded now, and why not.
pub fn department_check(state: &GameState, id: &str) -> Result<(), String> {
    let d = content()
        .departments
        .get(id)
        .ok_or_else(|| t!("err.no_department"))?;
    if state.org.departments.contains(id) {
        return Err(t!(
            "err.department_founded",
            name = RefKind::Department.mark(&d.id, &d.name)
        ));
    }
    if !department_shown(state, d) {
        let unlock = d
            .shown_after
            .as_deref()
            .and_then(|u| content().unlocks.get(u));
        return Err(unlock.map_or_else(|| t!("err.locked", name = ""), refuse));
    }
    let (have, need) = department_progress(state, d);
    if have < need {
        return Err(t!("err.department_not_ready", have = have, need = need));
    }
    if !crate::mech::ledger::covers(&state.cycle, &d.cost) {
        return Err(t!("err.not_enough_materials"));
    }
    Ok(())
}

/// Found a department: pay, keep it on the organisation, open what it grants.
pub fn found(state: &mut GameState, id: &str) -> Result<(), String> {
    department_check(state, id)?;
    let d = content().departments.get(id).expect("checked");
    let paid = crate::mech::ledger::try_debit(state, &d.cost);
    debug_assert!(paid, "checked");
    state.org.departments.insert(id.to_string());
    state.event(
        EventKind::Unlock,
        txt!(
            "event.department_founded",
            name = l10n::name("department", id)
        ),
        None,
        None,
        None,
    );
    for g in &d.grants {
        grant(state, g);
    }
    for r in &d.rules_on {
        state.org.rules.insert(r.clone(), true);
    }
    refresh(state);
    Ok(())
}

/// At the start of a cycle: every founded department is in place, free, and its grants are open
/// (no events: nothing new happened). No-op without unlock state.
pub fn seat_departments(state: &mut GameState) {
    let founded = state.org.departments.clone();
    let Some(u) = state.cycle.unlocks.as_mut() else {
        return;
    };
    for id in founded {
        if let Some(d) = content().departments.get(&id) {
            u.open.extend(d.grants.iter().cloned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::board;
    use crate::mech::commands::apply;
    use crate::mech::sim;
    use crate::mech::state::Terrain;

    fn tutorial(seed: u64) -> GameState {
        let mut s = sim::new_game_with(seed, 1_000_000, "test", &Start::tutorial());
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        s
    }

    /// City tiles, nearest the HQ first, for owning them in tests.
    fn city_tiles(s: &GameState) -> Vec<u16> {
        let mut v: Vec<u16> = (0..s.cycle.tile_count() as u16)
            .filter(|i| s.cycle.tile(*i).terrain == Terrain::City)
            .collect();
        v.sort_by_key(|i| (board::ring(*i), *i));
        v
    }

    fn own(s: &mut GameState, tile: u16) {
        s.cycle.annex(tile);
        let t = s.cycle.tile_mut(tile);
        t.warden = 100;
    }

    fn unlock_events(s: &GameState) -> Vec<String> {
        s.events
            .iter()
            .filter(|e| e.kind == EventKind::Unlock)
            .map(|e| e.text.render())
            .collect()
    }

    /// 出击 1 趟 to one tile.
    fn one(squad: u32, tile: u16) -> Command {
        Command::Sortie {
            squad,
            anchors: vec![tile],
            repeat: false,
        }
    }

    fn near_hq(s: &GameState) -> u16 {
        board::neighbors(board::hq())
            .find(|i| s.cycle.tile(*i).passable())
            .unwrap()
    }

    #[test]
    fn default_games_keep_no_unlock_state() {
        let mut s = sim::new_game(3, 1_000_000, "test");
        assert!(s.cycle.unlocks.is_none());
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        sim::advance(&mut s, 1_000_000 + 6 * 3600);
        assert!(s.cycle.unlocks.is_none());
        assert!(unlock_events(&s).is_empty());
        assert!(locked_systems(&s).is_empty());
        assert!(next(&s, 2).is_empty());
        for sys in System::ALL {
            assert!(system_open(&s, sys));
        }
    }

    #[test]
    fn tutorial_refuses_locked_commands() {
        let mut s = tutorial(3);
        let tile = city_tiles(&s)[0];
        let squad = s.cycle.squad_at(0).id;
        let err = apply(
            &mut s,
            &Command::Build {
                tile,
                facility: None,
            },
        )
        .unwrap_err();
        let build = &content().unlocks.get("build").unwrap().name;
        assert_eq!(err, t!("err.locked", name = build));
        for cmd in [
            Command::Research,
            Command::SetRule {
                rule: crate::data::hooks::RULE_AUTO_CLAIM.into(),
                on: true,
            },
            Command::Hire { candidate: 1 },
            Command::Assault { squad },
            Command::Sortie {
                squad,
                anchors: vec![tile, tile],
                repeat: true,
            },
            Command::Sortie {
                squad,
                anchors: vec![near_hq(&s)],
                repeat: true,
            },
            Command::Collapse,
        ] {
            let sys = cmd.system().unwrap();
            let name = &content().unlocks.of_system(sys).unwrap().name;
            assert_eq!(apply(&mut s, &cmd), Err(t!("err.locked", name = name)));
        }
        // The manual dispatch is open and counted.
        let near = near_hq(&s);
        apply(&mut s, &one(squad, near)).unwrap();
        assert_eq!(s.cycle.done[&Happened::Dispatched], 1);
    }

    #[test]
    fn conditions_open_in_order_with_events() {
        let mut s = tutorial(5);
        let tiles = city_tiles(&s);
        assert!(!is_open(&s, "build") && !is_open(&s, "hire"));
        let n = next(&s, 2);
        assert_eq!(n.len(), 2, "hire waits for build, the rest for grants");
        assert_eq!((n[0].id.as_str(), n[0].have, n[0].need), ("build", 0, 2));
        // The tutorial profile's own condition: a former clinic plot.
        assert_eq!((n[1].id.as_str(), n[1].have, n[1].need), ("healing", 0, 1));
        own(&mut s, tiles[0]);
        refresh(&mut s);
        assert!(!is_open(&s, "build"));
        assert_eq!((next(&s, 2)[0].have, next(&s, 2)[0].need), (1, 2));
        own(&mut s, tiles[1]);
        // Opened by the next instant of the timeline.
        let t = s.time;
        sim::advance(&mut s, t + 3600);
        assert!(is_open(&s, "build"));
        assert!(!is_open(&s, "hire"));
        let n = next(&s, 2);
        assert_eq!((n[0].id.as_str(), n[0].have, n[0].need), ("hire", 0, 1));
        // Housing is now buildable; building it does not open hiring, owning the former housing
        // at F8 does (the tutorial profile's own condition, checked after the next command). A
        // former clinic plot opens healing.
        apply(
            &mut s,
            &Command::Build {
                tile: tiles[0],
                facility: None,
            },
        )
        .unwrap();
        assert!(!is_open(&s, "hire"));
        s.cycle.set_former(tiles[3], Some("clinic"));
        for t in &tiles[2..4] {
            own(&mut s, *t);
        }
        own(&mut s, crate::data::unlocks::parse_label("F8").unwrap());
        apply(
            &mut s,
            &Command::Build {
                tile: tiles[1],
                facility: Some("clinic".into()),
            },
        )
        .unwrap();
        assert!(is_open(&s, "hire"));
        assert!(system_open(&s, System::Squad));
        assert!(system_open(&s, System::Medicine));
        // The 用药线 waits for two heals by hand and the etcher's tile won (chapter two).
        assert!(!system_open(&s, System::MedLine));
        for _ in 0..2 {
            crate::mech::bus::emit(&mut s, Event::new(Happened::Healed));
        }
        refresh(&mut s);
        assert!(!system_open(&s, System::MedLine));
        s.cycle
            .unlocks
            .as_mut()
            .unwrap()
            .won
            .insert(crate::data::unlocks::parse_label("K8").unwrap());
        refresh(&mut s);
        assert!(system_open(&s, System::MedLine));
        let names: Vec<String> = ["build", "hire", "healing", "med_line"]
            .iter()
            .map(|id| txt!("event.unlocked", name = l10n::name("unlock", id)).render())
            .collect();
        assert_eq!(unlock_events(&s), names);
        // A facility of a closed unlock is still refused.
        let e = apply(
            &mut s,
            &Command::Build {
                tile: tiles[1],
                facility: Some("archive".into()),
            },
        )
        .unwrap_err();
        let research = &content().unlocks.get("research").unwrap().name;
        assert_eq!(e, t!("err.locked", name = research));
        // A grant opens an unlock whatever its condition, once.
        grant(&mut s, "research");
        grant(&mut s, "research");
        assert!(system_open(&s, System::Research));
        assert_eq!(unlock_events(&s).len(), 5);
    }

    #[test]
    fn every_condition_kind_reports_progress() {
        let mut s = tutorial(7);
        let tiles = city_tiles(&s);
        let p = |s: &GameState, c: &str| progress(s, &serde_json::from_str(c).unwrap());
        let tile = |t: u16| format!(r#"{{"read":"owned","tile":{t},"at_least":1}}"#);
        assert_eq!(p(&s, r#""never""#), None);
        assert_eq!(p(&s, r#""always""#), Some((1, 1)));
        assert_eq!(p(&s, &tile(tiles[0])), Some((0, 1)));
        own(&mut s, tiles[0]);
        assert_eq!(p(&s, &tile(tiles[0])), Some((1, 1)));
        assert_eq!(
            p(&s, r#"{"read":"tiles_owned","at_least":4}"#),
            Some((1, 4))
        );
        s.cycle.build(tiles[0], "clinic");
        let built = format!(r#"{{"read":"built","id":"{}","at_least":2}}"#, "clinic");
        assert_eq!(p(&s, &built), Some((1, 2)));
        let former = format!(r#"{{"read":"owned_former","id":"{HOUSING}","at_least":1}}"#);
        assert_eq!(p(&s, &former), Some((0, 1)));
        s.cycle.set_former(tiles[0], Some(HOUSING));
        assert_eq!(p(&s, &former), Some((1, 1)));
        // Dispatches are counted by the event bus (the dispatch office counts them).
        crate::mech::bus::emit(&mut s, Event::new(Happened::Dispatched));
        crate::mech::bus::emit(&mut s, Event::new(Happened::Dispatched));
        s.cycle.stats.surges_held = 5;
        assert_eq!(
            p(&s, r#"{"count":"dispatched","at_least":3}"#),
            Some((2, 3))
        );
        assert_eq!(
            p(&s, r#"{"read":"surges_held","at_least":3}"#),
            Some((3, 3))
        );
        let won = format!(r#"{{"read":"won","tile":{},"at_least":1}}"#, tiles[1]);
        assert_eq!(p(&s, &won), Some((0, 1)));
        let dept = r#"{"read":"department","id":"dispatch_office","at_least":1}"#;
        assert_eq!(p(&s, dept), Some((0, 1)));
        s.org.departments.insert("dispatch_office".into());
        assert_eq!(p(&s, dept), Some((1, 1)));
        let low = r#"{"read":"hp_pct","of":"roster","below":50}"#;
        assert_eq!(p(&s, low), Some((0, 1)));
        let both =
            r#"{"all":[{"read":"tiles_owned","at_least":1},{"read":"tiles_owned","at_least":9}]}"#;
        assert_eq!(p(&s, both), Some((1, 2)));
    }

    #[test]
    fn won_fights_are_remembered() {
        let mut s = tutorial(3);
        let squad = s.cycle.squad_at(0).id;
        let near = near_hq(&s);
        apply(&mut s, &one(squad, near)).unwrap();
        let t = s.time;
        sim::advance(&mut s, t + 6 * 3600);
        assert!(s.cycle.stats.route_wins > 0);
        assert!(s.cycle.unlocks.as_ref().unwrap().won.contains(&near));
    }

    /// The first squad's next sortie, run to its return.
    fn dispatch_and_return(s: &mut GameState, tile: u16) {
        let squad = s.cycle.squad_at(0).id;
        apply(s, &one(squad, tile)).unwrap();
        let end = s.cycle.squad_at(0).trip.as_ref().unwrap().end;
        sim::advance(s, end);
    }

    #[test]
    fn a_dispatch_fights_once_and_the_squad_stands_by() {
        let mut s = tutorial(3);
        let squad = s.cycle.squad_at(0).id;
        let near = near_hq(&s);
        apply(&mut s, &one(squad, near)).unwrap();
        let trip = s.cycle.squad_at(0).trip.clone().expect("goes right away");
        assert_eq!(trip.once.as_ref().unwrap().route, vec![near]);
        assert!(s.cycle.squad_at(0).route.is_empty(), "no standing route");
        sim::advance(&mut s, trip.end);
        let sq = s.cycle.squad_at(0);
        assert!(sq.trip.is_none() && sq.route.is_empty() && sq.once.is_none());
        assert_eq!(sq.trips, 1);
        assert_eq!(sq.last.as_ref().unwrap().results.len(), 1);
        sim::advance(&mut s, trip.end + 600);
        let sq = s.cycle.squad_at(0);
        assert!(sq.trip.is_none(), "no second trip");
        assert_eq!(sq.trips, 1);
        // A tile away from the territory: the way there is filled in (or refused with why).
        let far = city_tiles(&s)
            .into_iter()
            .rev()
            .find(|t| !board::neighbors(*t).any(|n| s.cycle.is_owned(n)))
            .unwrap();
        let filled = crate::mech::routes::fill(&s, squad, &[far], false);
        match apply(&mut s, &one(squad, far)) {
            Ok(()) => assert!(filled.is_ok_and(|r| r.len() > 1)),
            Err(e) => assert!(filled.is_err() || !e.is_empty()),
        }
    }

    #[test]
    fn three_dispatches_found_the_tutorials_dispatch_office_and_open_routes() {
        let mut s = tutorial(3);
        let squad = s.cycle.squad_at(0).id;
        let near = near_hq(&s);
        let route = Command::Sortie {
            squad,
            anchors: vec![near],
            repeat: true,
        };
        let routes = &content().unlocks.get("routes").unwrap().name;
        assert_eq!(apply(&mut s, &route), Err(t!("err.locked", name = routes)));
        let found = Command::FoundDepartment {
            department: "dispatch_office".into(),
        };
        for k in 0..3 {
            assert!(apply(&mut s, &found).is_err(), "after {k} dispatches");
            dispatch_and_return(&mut s, near);
        }
        let d = content().departments.get("dispatch_office").unwrap();
        assert_eq!(department_progress(&s, d), (3, 3));
        s.cycle.resources[crate::data::Res::get("scrap")] =
            d.cost[crate::data::Res::get("scrap")] - 1;
        assert_eq!(apply(&mut s, &found), Err(t!("err.not_enough_materials")));
        s.cycle.resources[crate::data::Res::get("scrap")] =
            d.cost[crate::data::Res::get("scrap")] + 7;
        apply(&mut s, &found).unwrap();
        assert_eq!(s.cycle.resources[crate::data::Res::get("scrap")], 7);
        assert!(s.org.departments.contains("dispatch_office"));
        assert!(system_open(&s, System::Routes));
        assert!(apply(&mut s, &found).is_err(), "only once");
        apply(&mut s, &route).unwrap();
        // A one-off stays available beside the standing route: it goes next.
        apply(&mut s, &one(squad, near)).unwrap();
        assert!(
            !s.cycle.squad_at(0).route.is_empty(),
            "the standing route stays"
        );
    }

    #[test]
    fn founded_departments_survive_collapse_and_are_in_place_next_cycle() {
        let mut s = sim::new_map_game(
            3,
            1_000_000,
            "test",
            &crate::data::start::start().tutorial_map,
        )
        .unwrap();
        let scrap = s.cycle.resources[crate::data::Res::get("scrap")];
        s.org.departments.insert("dispatch_office".into());
        grant(&mut s, "collapse");
        apply(&mut s, &Command::Collapse).unwrap();
        assert!(s.org.departments.contains("dispatch_office"));
        let before = unlock_events(&s).len();
        sim::start_map(&mut s, &crate::data::start::start().tutorial_map).unwrap();
        assert!(system_open(&s, System::Routes), "in place at the start");
        assert_eq!(
            s.cycle.resources[crate::data::Res::get("scrap")],
            scrap,
            "free"
        );
        assert!(s.cycle.done.is_empty(), "the counters are per cycle");
        assert_eq!(unlock_events(&s).len(), before, "nothing new to announce");
        assert!(next(&s, 2).iter().all(|n| n.id != "routes"));
    }

    #[test]
    fn default_games_count_and_found_departments_but_keep_no_unlock_state() {
        let mut s = sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        let near = near_hq(&s);
        for _ in 0..5 {
            dispatch_and_return(&mut s, near);
        }
        assert_eq!(s.cycle.done[&Happened::Dispatched], 5);
        s.cycle.resources[crate::data::Res::get("scrap")] += 100;
        apply(
            &mut s,
            &Command::FoundDepartment {
                department: "dispatch_office".into(),
            },
        )
        .unwrap();
        assert!(s.org.departments.contains("dispatch_office"));
        assert!(s.cycle.unlocks.is_none(), "still everything open, no state");
        assert!(unlock_events(&s).len() == 1, "only the founding itself");
    }
}
