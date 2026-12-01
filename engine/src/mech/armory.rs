//! 军械：用废材逐级升级的全局加成，每隔一段要用晶体和零件突破。
//!
//! Tracks are data (`content/armory_tracks.json`): who they strengthen, how much per level, what a level
//! and a breakthrough cost. Levels belong to the cycle and reset with it, so they are the
//! in-cycle growth line that turns income into combat strength: a level is a small step, a
//! breakthrough multiplies the whole track. The bonus lands on every battle through [`apply`],
//! next to the doctrines (route fights, surges, counters).

use crate::data::{content, ArmoryDef, ArmoryTarget, Resources};
use crate::mech::battle::BattleInput;
use crate::mech::cost::spend;
pub use crate::mech::state::Track;
use crate::mech::state::*;
use crate::mech::wiring::ActResult;
use crate::{t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Upgrade { track } => upgrade(state, track),
        _ => return None,
    })
}

/// What pressing "upgrade" on a track does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Level(Resources),
    Breakthrough(Resources),
    Maxed,
}

/// The cycle's 军械 levels by track id (`Cycle::armory`).
pub type Levels = std::collections::BTreeMap<String, Track>;

pub fn track(levels: &Levels, id: &str) -> Track {
    levels.get(id).cloned().unwrap_or_default()
}

fn scaled(base: &Resources, growth_bp: i32, k: i32) -> Resources {
    let f = |v: i64| {
        let mut c = v;
        for _ in 0..k {
            c = c * growth_bp as i64 / 10_000;
        }
        c
    };
    base.map(f)
}

fn times_bp(base: &Resources, bp: i64) -> Resources {
    base.map(|v| v * bp / 10_000)
}

/// The next step on a track and its cost.
pub fn next(def: &ArmoryDef, t: &Track) -> Next {
    if t.level >= def.max {
        return Next::Maxed;
    }
    if def.every > 0 && t.level > 0 && t.level % def.every == 0 && t.breaks < t.level / def.every {
        let bp = 10_000 + t.breaks as i64 * def.breakthrough_step_bp as i64;
        return Next::Breakthrough(times_bp(&def.breakthrough, bp));
    }
    Next::Level(scaled(&def.cost, def.growth_bp, t.level))
}

/// The track after its next step (unchanged when maxed).
pub fn stepped(def: &ArmoryDef, t: &Track) -> Track {
    let mut n = t.clone();
    match next(def, t) {
        Next::Level(_) => n.level += 1,
        Next::Breakthrough(_) => n.breaks += 1,
        Next::Maxed => {}
    }
    n
}

/// The track's multiplier on HP and attack, in basis points (10000 = unchanged).
pub fn mult_bp(def: &ArmoryDef, t: &Track) -> (i64, i64) {
    let mut hp = 10_000 + t.level as i64 * def.hp_bp as i64;
    let mut atk = 10_000 + t.level as i64 * def.atk_bp as i64;
    // A breakthrough multiplies only what the track raises.
    for _ in 0..t.breaks {
        if def.hp_bp > 0 {
            hp = hp * (10_000 + def.breakthrough_bp as i64) / 10_000;
        }
        if def.atk_bp > 0 {
            atk = atk * (10_000 + def.breakthrough_bp as i64) / 10_000;
        }
    }
    (hp, atk)
}

/// Combined multiplier of every track on one target.
pub fn total_bp(levels: &Levels, target: ArmoryTarget) -> (i64, i64) {
    let mut hp = 10_000i64;
    let mut atk = 10_000i64;
    for def in content().armory.iter().filter(|d| d.target == target) {
        let (h, a) = mult_bp(def, &track(levels, &def.id));
        hp = hp * h / 10_000;
        atk = atk * a / 10_000;
    }
    (hp, atk)
}

/// Strengthen the allies of a battle: operatives by the squad tracks, militia and the HQ guard
/// by the militia tracks. Facility fixtures stay as built.
pub fn apply(levels: &Levels, input: &mut BattleInput) {
    for u in input.allies.iter_mut().filter(|u| !u.support()) {
        let mods = crate::mech::attrs::faction(levels, &u.def_id);
        crate::mech::attrs::put(u, mods);
    }
}

/// Take the next step on a track: a level, or the breakthrough that unblocks the next levels.
pub fn upgrade(state: &mut GameState, id: &str) -> ActResult {
    if state.cycle.phase != Phase::Active {
        return Err(t!("err.cycle_not_active"));
    }
    let def = content()
        .armory_track(id)
        .ok_or_else(|| t!("err.armory.unknown"))?;
    let cur = track(&state.cycle.armory, id);
    let (cost, breakthrough) = match next(def, &cur) {
        Next::Maxed => return Err(t!("err.armory.maxed")),
        Next::Level(c) => (c, false),
        Next::Breakthrough(c) => (c, true),
    };
    spend(state, &cost)?;
    let t = state.cycle.armory.entry(id.to_string()).or_default();
    if breakthrough {
        t.breaks += 1;
        let n = t.breaks;
        state.event(
            EventKind::Info,
            txt!(
                "event.armory.breakthrough",
                name = crate::l10n::name("armory", id),
                n = n
            ),
            None,
            None,
            None,
        );
    } else {
        t.level += 1;
        let level = t.level;
        state.event(
            EventKind::Info,
            txt!(
                "event.armory.level",
                name = crate::l10n::name("armory", id),
                level = level
            ),
            None,
            None,
            None,
        );
    }
    Ok(())
}
