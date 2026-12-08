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
use crate::kernel::geom::Cell;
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
/// random-map game; `Start::home()` opens only the home opening's first systems.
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
    pub fn home() -> Self {
        Start {
            profile: content()
                .map(&crate::data::start::start().home_map)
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
    let wins: Vec<Cell> = state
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

    fn unlock_events(s: &GameState) -> Vec<String> {
        s.events
            .iter()
            .filter(|e| e.kind == EventKind::Unlock)
            .map(|e| e.text.render())
            .collect()
    }

    /// 出击 1 趟 to one tile.
    fn one(squad: u32, tile: Cell) -> Command {
        Command::Sortie {
            squad,
            anchors: vec![tile],
            repeat: false,
        }
    }

    fn near_hq(s: &GameState) -> Cell {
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

    /// The first squad's next sortie, run to its return.
    fn dispatch_and_return(s: &mut GameState, tile: Cell) {
        let squad = s.cycle.squad_at(0).id;
        apply(s, &one(squad, tile)).unwrap();
        let end = s.cycle.squad_at(0).trip.as_ref().unwrap().end;
        sim::advance(s, end);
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
