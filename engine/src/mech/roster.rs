//! 人员：招募、定制、辞退候选、退役、驻守、带走一人、锁定、战术（docs/design-v2-decouple.md
//! 第 8 步，从 `actions` 拆出）。命令和规章（自动招募）都调这里。

use crate::data::{balance, content, Res, ResRole};
use crate::kernel::geom::Cell;
use crate::mech::attrs::skills_of;
use crate::mech::economy;
use crate::mech::operative;
use crate::mech::state::{EventKind, GameState, SealedSpecial};
use crate::mech::wiring::ActResult;
use crate::{l10n, t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Garrison { op, tile } => garrison(state, *op, *tile),
        Command::Hire { candidate } => hire(state, *candidate),
        Command::Dismiss { candidate } => dismiss(state, *candidate),
        Command::Customize {
            district,
            profession,
            class,
            lock,
            rarity,
        } => customize(
            state,
            *district,
            profession,
            class.as_deref(),
            lock.as_deref(),
            *rarity,
        ),
        Command::Retire { op } => retire(state, *op),
        Command::SetGambits { op, gambits } => set_gambits(state, *op, gambits.clone()),
        Command::Lock { op, locked } => lock(state, *op, *locked),
        Command::Carry { op, traits } => carry(state, *op, traits),
        _ => return None,
    })
}

/// 自动招募订阅什么：池子里要招的人（稀有以上和特别队员）各自的价钱，有一个付得起就醒；
/// 没有要招的人、名册满了，就不用醒。
pub fn auto_recruit_wake(state: &GameState) -> crate::mech::wiring::Wake {
    if state.cycle.roster_size() >= balance().roster_cap {
        return crate::mech::wiring::Wake::Never;
    }
    let currency = Res::with(ResRole::Currency);
    let wants: Vec<crate::data::Resources> = recruit_picks(state)
        .into_iter()
        .map(|(_, cost)| crate::data::Resources::of(currency, cost))
        .collect();
    if wants.is_empty() {
        crate::mech::wiring::Wake::Never
    } else {
        crate::mech::wiring::Wake::Covers(wants)
    }
}

/// 自动招募要招的人：候选池（前 `pool_cap` 个）里稀有以上的和特别队员，和各自的价钱。
fn recruit_picks(state: &GameState) -> Vec<(u32, i64)> {
    state
        .cycle
        .candidate_ops()
        .take(pool_cap(state))
        .filter(|(_, o)| o.persona().rarity >= 1 || o.persona().special.is_some())
        .map(|(c, o)| (c.id, hire_cost(c, o.persona().special.is_some())))
        .collect()
}

/// 规章“自动招募”（`hooks::RULE_AUTO_RECRUIT`，`registry::RULES`）：候选池里稀有以上的和特别队员，
/// 按顺序招。
pub fn auto_recruit(state: &mut GameState) {
    let picks: Vec<u32> = recruit_picks(state).into_iter().map(|(id, _)| id).collect();
    for id in picks {
        let name = state
            .cycle
            .candidates
            .iter()
            .find(|c| c.id == id)
            .map(|c| state.cycle.candidate_op(c).persona().name.clone())
            .unwrap_or_default();
        if hire(state, id).is_ok() {
            state.event(
                EventKind::Rule,
                txt!(
                    "event.rule.hired",
                    rule = l10n::name("rule", crate::data::hooks::RULE_AUTO_RECRUIT),
                    name = name.clone()
                ),
                None,
                None,
                None,
            );
        }
    }
}

pub fn hire(state: &mut GameState, candidate: u32) -> ActResult {
    let b = balance();
    let pos = state
        .cycle
        .candidates
        .iter()
        .position(|c| c.id == candidate)
        .ok_or_else(|| t!("err.no_candidate"))?;
    if pos >= pool_cap(state) {
        return Err(t!("err.queued"));
    }
    let normals = state.cycle.roster_size();
    if normals >= b.roster_cap {
        return Err(t!("err.roster_full", cap = b.roster_cap));
    }
    let is_special = state
        .cycle
        .candidate_op(&state.cycle.candidates[pos])
        .persona()
        .special
        .is_some();
    let cost = hire_cost(&state.cycle.candidates[pos], is_special);
    let currency = Res::with(ResRole::Currency);
    if !crate::mech::ledger::try_debit_one(state, currency, cost) {
        return Err(t!("err.not_enough_scrap"));
    }
    let c = state.cycle.candidates.remove(pos);
    let op = state
        .cycle
        .entities
        .get(c.entity)
        .expect("candidate entity");
    let name = crate::data::refs::RefKind::Op.kept(c.entity.0, op.persona().name.clone());
    if let Some(sid) = &op.persona().special {
        if !state
            .org
            .specials
            .iter()
            .any(|o| o.persona.special.as_deref() == Some(sid))
        {
            let sealed = SealedSpecial::of(op);
            state.org.specials.push(sealed);
        }
    }
    state.cycle.roster.push(c.entity);
    state.cycle.bench(c.entity.0);
    state.cycle.stats.hired += 1;
    // A scripted walk-in takes the first seat free; anyone else fills a squad with nobody in it
    // (空队补人), or waits on the bench.
    let empty = crate::mech::squads::first_empty(state);
    if c.joins {
        join_first_squad(state, c.entity.0);
    } else if let Some(sq) = empty {
        state.cycle.enlist(sq, c.entity.0);
        let squad = state.cycle.squad(sq).unwrap().mention();
        let text = txt!("event.hired_joined", name = name, squad = squad);
        state.event(EventKind::Info, text, None, Some(c.entity.0), None);
        let now = state.time;
        crate::mech::routes::try_start(state, sq, now);
        return Ok(());
    }
    state.event(
        EventKind::Info,
        txt!("event.hired", name = name),
        None,
        None,
        None,
    );
    Ok(())
}

/// What hiring this candidate costs in the currency: nothing for specials and scripted walk-ins.
pub fn hire_cost(c: &crate::mech::state::Candidate, special: bool) -> i64 {
    if special || c.free {
        0
    } else {
        balance().hire_cost
    }
}

/// Put a new hire in the first squad with room (a trip under way goes on; they go next time).
fn join_first_squad(state: &mut GameState, op: u32) {
    let size = balance().squad_size;
    let Some(sq) = state
        .cycle
        .squads()
        .find(|s| state.cycle.squad_size(s.id) < size)
        .map(|s| s.id)
    else {
        return;
    };
    state.cycle.enlist(sq, op);
    let now = state.time;
    crate::mech::routes::try_start(state, sq, now);
}

/// Customised recruits open once a district is contiguous this cycle, or after the first cycle.
pub fn customize_unlocked(state: &GameState) -> bool {
    state.org.cycles >= 1 || state.cycle.stats.contiguous_districts > 0
}

/// Residents a customised recruit costs (see `balance.customize_*`).
pub fn customize_cost(mixed: bool, lock: bool, rarity: Option<u8>) -> i32 {
    let b = balance();
    b.customize_base
        + if mixed { b.customize_class } else { 0 }
        + if lock { b.customize_lock } else { 0 }
        + rarity
            .map(|r| b.customize_rarity[r.min(3) as usize])
            .unwrap_or(0)
}

/// Raise a candidate on purpose: residents of `district` leave home to train as `profession`'s
/// class (or its mixed class), optionally with a locked trait and a rarity floor. The jobs they
/// held refill from whoever is left, by priority, so a scarce district feels it until it regrows.
pub fn customize(
    state: &mut GameState,
    district: u16,
    profession: &str,
    class: Option<&str>,
    lock: Option<&str>,
    rarity: Option<u8>,
) -> ActResult {
    let b = balance();
    let c = content();
    if !customize_unlocked(state) {
        return Err(t!("err.customize_locked"));
    }
    let d = state
        .cycle
        .district_opt(district)
        .ok_or_else(|| t!("err.no_district"))?;
    let prof = c
        .profession(profession)
        .ok_or_else(|| t!("err.no_profession"))?;
    let calc = economy::calc(state);
    let dc = calc
        .districts
        .iter()
        .find(|x| x.id == district)
        .ok_or_else(|| t!("err.no_district"))?;
    if dc.owned == 0 {
        return Err(t!("err.district_unowned"));
    }
    if !economy::customize_enough(dc, profession) {
        return Err(t!(
            "err.customize_workers",
            profession = prof.said(),
            n = b.customize_base
        ));
    }
    let plain = prof.class.clone();
    let class_id = match class {
        None => plain.clone(),
        Some(x) if x == plain => plain.clone(),
        Some(x) => {
            let m = c
                .mixed
                .iter()
                .find(|m| m.class == x && (m.a == profession || m.b == profession))
                .ok_or_else(|| t!("err.profession_class"))?;
            let other = if m.a == profession { &m.b } else { &m.a };
            if !economy::customize_enough(dc, other) {
                let on = c.profession(other).map(|p| p.said()).unwrap_or_default();
                return Err(t!(
                    "err.customize_mixed",
                    profession = on,
                    n = b.customize_base
                ));
            }
            x.to_string()
        }
    };
    if let Some(t) = lock {
        let cl = &c.classes[&class_id];
        if !cl.fixed_traits.is_empty() || !cl.trait_pool.iter().any(|x| x == t) {
            return Err(t!("err.profession_trait"));
        }
    }
    if rarity.is_some_and(|r| r > 3) {
        return Err(t!("err.no_rarity"));
    }
    let cost = customize_cost(class_id != plain, lock.is_some(), rarity);
    if d.population < cost {
        return Err(t!(
            "err.customize_residents",
            cost = cost,
            have = d.population
        ));
    }
    state.cycle.district_mut(district).population -= cost;
    state.cycle.stats.customized += 1;
    economy::spawn_city_candidate_with(
        state,
        district,
        profession,
        &class_id,
        lock,
        rarity.unwrap_or(0),
        true,
    );
    Ok(())
}

pub fn dismiss(state: &mut GameState, candidate: u32) -> ActResult {
    let pos = state
        .cycle
        .candidates
        .iter()
        .position(|c| c.id == candidate)
        .ok_or_else(|| t!("err.no_candidate"))?;
    if state
        .cycle
        .candidate_op(&state.cycle.candidates[pos])
        .persona()
        .special
        .is_some()
    {
        return Err(t!("err.special_no_dismiss"));
    }
    let c = state.cycle.candidates.remove(pos);
    state.cycle.entities.remove(c.entity);
    Ok(())
}

/// Retire: back to the origin profession as an instructor, speeding up talent there.
pub fn retire(state: &mut GameState, op_id: u32) -> ActResult {
    let pos = state
        .cycle
        .roster
        .iter()
        .position(|o| *o == op_id)
        .ok_or_else(|| t!("err.no_op"))?;
    let op = state.op(op_id).expect("roster entity").persona();
    if op.special.is_some() {
        return Err(t!("err.special_no_retire"));
    }
    if op.locked {
        return Err(t!("err.locked"));
    }
    home(state, op_id)?;
    let op = state.op(op_id).expect("roster entity").persona();
    let (d, p) = (op.origin_district, op.origin_prof.clone());
    let name = op.name.clone();
    unassign(state, op_id);
    // What they carried goes back to the stash (off a squad and a garrison, nothing strands).
    let _ = state.cycle.unequip(op_id);
    let id = state.cycle.roster.remove(pos);
    state.cycle.entities.remove(id).expect("roster entity");
    let note = match (d, p) {
        (Some(d), Some(p)) => {
            *state
                .cycle
                .district_mut(d)
                .instructors
                .entry(p.clone())
                .or_insert(0) += 1;
            txt!(
                "event.retired.instructor",
                name = name,
                district = state.cycle.district(d).mention(),
                profession = l10n::name("profession", &p),
                pct = balance().instructor_talent_bp / 100
            )
        }
        _ => txt!("event.retired.left", name = name),
    };
    state.event(EventKind::Info, note, None, None, None);
    Ok(())
}

/// Someone out on a trip with a squad cannot be stationed or retired until they are back: the
/// same answer as moving them to another squad (`squads::set_squad`). Not queued like a lineup
/// change: a garrison or a retirement is one step the player takes once they are home.
pub fn home(state: &GameState, op_id: u32) -> ActResult {
    match crate::mech::routes::out_with(state, op_id) {
        Some(sq) => Err(t!(
            "err.squad_member_away",
            name = state.op_mention(op_id).render(),
            squad = state.cycle.squad(sq).unwrap().said()
        )),
        None => Ok(()),
    }
}

pub fn unassign(state: &mut GameState, op_id: u32) {
    state.cycle.bench(op_id);
}

pub fn garrison(state: &mut GameState, op_id: u32, tile: Option<Cell>) -> ActResult {
    if state.op(op_id).is_none() {
        return Err(t!("err.no_op"));
    }
    home(state, op_id)?;
    if let Some(t) = tile {
        state.cycle.tile_opt(t).ok_or_else(|| t!("err.no_tile"))?;
        if !state.cycle.is_owned(t) {
            return Err(t!("err.garrison_owned_only"));
        }
        // One operative per tile: the previous one goes idle.
        for id in state.cycle.roster_ids() {
            if state.cycle.garrison_on(t) == Some(id) && id != op_id {
                state.cycle.bench(id);
            }
        }
    }
    unassign(state, op_id);
    if let Some(t) = tile {
        state.cycle.post_garrison(op_id, t);
    }
    Ok(())
}

pub fn pool_cap(state: &GameState) -> usize {
    let b = balance();
    b.pool_cap + crate::data::OrgPerks::count(&b.org_perks.pool, state.org.level())
}

/// `Command::Carry`: mark who is carried into the next cycle and which traits they keep.
pub fn carry(state: &mut GameState, op: Option<u32>, traits: &[String]) -> ActResult {
    if state.cycle.is_home() {
        return Err(t!("err.home_stays"));
    }
    let Some(id) = op else {
        state.org.carry = None;
        return Ok(());
    };
    let p = state.op(id).ok_or_else(|| t!("err.no_op"))?.persona();
    if p.special.is_some() {
        return Err(t!("err.carry_special"));
    }
    let cap = operative::carry_cap(p.rarity);
    if traits.len() > cap {
        return Err(t!("err.carry_traits", n = cap));
    }
    let own = |t: &String| p.traits.contains(t) || p.exp_traits.contains(t);
    let twice = traits
        .iter()
        .enumerate()
        .any(|(i, t)| traits[..i].contains(t));
    if twice || !traits.iter().all(own) {
        return Err(t!("err.carry_no_trait"));
    }
    state.org.carry = Some(crate::mech::state::CarryPick {
        op: id,
        traits: traits.to_vec(),
    });
    Ok(())
}

pub fn lock(state: &mut GameState, op_id: u32, locked: bool) -> ActResult {
    let op = state.op_mut(op_id).ok_or_else(|| t!("err.no_op"))?;
    op.persona_mut().locked = locked;
    Ok(())
}

pub fn set_gambits(
    state: &mut GameState,
    op_id: u32,
    gambits: Vec<crate::data::Gambit>,
) -> ActResult {
    let op = state.op(op_id).ok_or_else(|| t!("err.no_op"))?;
    let slots = operative::tactic_slots(op);
    if gambits.len() > slots {
        return Err(t!("err.gambit_slots", n = slots));
    }
    let skills = skills_of(&operative::probe(op, state.cycle.equipment(op)));
    for g in &gambits {
        if let crate::data::Act::Skill { skill } = &g.act {
            if !skills.contains(skill) {
                return Err(t!("err.unknown_skill"));
            }
        }
    }
    state.op_mut(op_id).unwrap().persona_mut().orders = crate::data::sentence::orders_of(&gambits);
    Ok(())
}
