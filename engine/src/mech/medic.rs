//! 血量和医疗（docs/design-v2-stage3.md S4，docs/design-v2-combat.md“血量、医疗和复活”）。
//!
//! 队员的血量留在“可出战”数据块（`state::Fighter`）上：缺多少血，倒没倒下，倒下的读条到几点。
//! 每场战斗用它开打、打完写回：路线在出发时把整趟打完（`routes::plan_trip`），每人回来时的血量
//! 记在这一趟上（`Trip::hp`），回城时写回；守城和反击当场写回（[`after_battle`]）。
//!
//! 站起来有三种办法：治疗（[`heal`]，花医疗）；路线经过自己领地上的医疗建筑（反应表的路过行，
//! [`route_heal`]，不花医疗）；回城后读条（[`stand_up`]）。在家休养（[`rest`]）每小时回一点血。用药线（[`med_line`]）是一条常设规则：在家、血量
//! 低于线的人自动治满，医疗不会因此低于保留线。

use crate::data::{balance, Res, ResRole};
use crate::kernel::geom::Cell;
use crate::mech::battle::report::{BattleInput, BattleKind, BattleReport, UnitSpec};
use crate::mech::state::{Cycle, EventKind, GameState, Hurt, Operative, Trace};
use crate::mech::unit;
use crate::mech::wiring::ActResult;
use crate::{l10n, t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Heal { op, hp } => heal_command(state, *op, *hp),
        Command::HealAll { squad } => heal_all(state, *squad).map(|_| ()),
        Command::SetMedLine {
            on,
            below_pct,
            reserve,
        } => set_med_line(state, *on, *below_pct, *reserve),
        _ => return None,
    })
}

/// An operative's max HP in a route fight: derived stats, then doctrines and the armory (the
/// same steps `routes::route_battle` takes). Missing HP and every heal are measured against it.
pub fn max_hp(state: &GameState, op: &Operative) -> i32 {
    let mut input = BattleInput {
        kind: BattleKind::Route,
        allies: vec![unit::spec(&state.cycle, op)],
        waves: vec![],
        ally_tags: vec![],
        enemy_tags: vec![],
        scene: vec![],
        setting: Default::default(),
        record: false,
    };
    crate::mech::attrs::hand_down(
        &state.cycle.entities,
        &mut input,
        crate::mech::query::SQUADS,
    );
    crate::mech::armory::apply(&state.cycle.armory, &mut input);
    input.allies[0].max_hp.max(1)
}

/// The operative's battle spec carrying their wounds (`None` when downed: they fight nowhere).
pub fn spec_of(cy: &Cycle, op: &Operative) -> Option<UnitSpec> {
    let f = op.fighter();
    if f.down {
        return None;
    }
    let mut s = unit::fielded(cy, op);
    s.damage = f.damage;
    Some(s)
}

/// HP left out of `max` for a health record.
pub fn hp_of(h: &Hurt, max: i32) -> i32 {
    if h.down {
        0
    } else {
        (max - h.damage).clamp(1, max)
    }
}

/// Where an operative's health lives now: on the trip they are out on (their health when it is
/// back), or at home on the fighter block.
fn away_trip(cy: &Cycle, id: u32) -> Option<usize> {
    let squad = cy.squad_of(cy.fighter(id)?)?;
    cy.squads()
        .position(|s| s.id == squad && s.trip.as_ref().is_some_and(|t| t.hp.contains_key(&id)))
}

/// An operative's health as the player sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Health {
    pub hp: i32,
    pub max: i32,
    pub down: bool,
    /// When a downed operative stands up by themselves (none while still out on the trip).
    pub up_at: Option<i64>,
    /// Out on a trip: `hp` is their health when it is back.
    pub away: bool,
    /// Lingering tags they carry into the next route fight (`Fighter::tags`).
    pub tags: Vec<(crate::data::Tag, i32)>,
}

impl Health {
    pub fn full(&self) -> bool {
        !self.down && self.hp >= self.max
    }
    /// Missing HP in basis points of max.
    pub fn missing_bp(&self) -> i64 {
        ((self.max - self.hp) as i64 * 10_000 / self.max.max(1) as i64).clamp(0, 10_000)
    }
}

fn record(state: &GameState, id: u32) -> Option<(Hurt, bool)> {
    let cy = &state.cycle;
    let op = cy.fighter(id)?;
    if let Some(si) = away_trip(cy, id) {
        let t = cy.squad_at(si).trip.as_ref().unwrap();
        return Some((t.hp[&id].clone(), true));
    }
    let f = op.fighter();
    Some((
        Hurt {
            damage: f.damage,
            down: f.down,
            tags: f.tags.clone(),
        },
        false,
    ))
}

pub fn health(state: &GameState, id: u32) -> Option<Health> {
    let op = state.cycle.fighter(id)?;
    let max = max_hp(state, op);
    let (h, away) = record(state, id)?;
    let f = op.fighter();
    Some(Health {
        hp: hp_of(&h, max),
        max,
        down: h.down,
        up_at: (!away && f.down && f.up_at > 0).then_some(f.up_at),
        away,
        tags: h.tags,
    })
}

/// Write a healed health record. Out on a trip, it is their health when it is back; the fighter
/// block (where they set out from) gets at least as healthy too, so a heal is not lost when the
/// trip is called off (a new route or lineup restarts it from the fighter block).
fn set_record(state: &mut GameState, id: u32, h: Hurt) {
    let away = away_trip(&state.cycle, id);
    if let Some(si) = away {
        if let Some(t) = state.cycle.squad_at_mut(si).trip.as_mut() {
            t.hp.insert(id, h.clone());
        }
    }
    if let Some(op) = state.cycle.fighter_mut(id) {
        let f = op.fighter_mut();
        if away.is_some() {
            f.damage = f.damage.min(h.damage);
        } else {
            f.damage = h.damage;
        }
        f.down = h.down;
        if !h.down {
            f.up_at = 0;
        }
        // A heal also clears what lingered from earlier fights.
        f.tags = h.tags;
    }
}

// ---------------------------------------------------------------------------
// Healing cost

/// 2^(x / 10000), x10000, for x >= 0: whole powers by shifting, the fraction by a cubic with
/// positive coefficients that is exact at both ends (so the curve is continuous, increasing and
/// convex). Integers only, the same on every platform.
fn exp2_bp(x_bp: i64) -> i64 {
    let x = x_bp.max(0);
    let (n, f) = (x / 10_000, x % 10_000);
    let p = 10_000 + f * (6958 + f * (2251 + f * 791 / 10_000) / 10_000) / 10_000;
    p << n.min(40)
}

/// Medicine for healing from `missing_bp` of max HP to full, in thousandths:
/// `heal_full_cost` x (2^(g m) - 1) / (2^g - 1).
pub fn full_cost_milli(missing_bp: i64) -> i64 {
    let b = balance();
    let g = b.heal_growth_bp.max(1) as i64;
    let num = exp2_bp(missing_bp.clamp(0, 10_000) * g / 10_000) - 10_000;
    let den = (exp2_bp(g) - 10_000).max(1);
    b.heal_full_cost * 1000 * num / den
}

/// Medicine for healing an operative of max HP `max` from `from` missing HP down to `to` missing
/// HP (a downed one counts as missing all of it): the full-heal cost where it starts minus the one
/// where it ends, rounded up, at least 1. Exponential in the missing share, so topping up small
/// wounds often costs less than one big heal.
pub fn heal_cost(max: i32, from: i32, to: i32) -> i64 {
    if to >= from {
        return 0;
    }
    let bp = |d: i32| d.clamp(0, max) as i64 * 10_000 / max.max(1) as i64;
    let milli = full_cost_milli(bp(from)) - full_cost_milli(bp(to));
    ((milli + 999) / 1000).max(1)
}

/// The cost of healing `h` up to `target` HP.
pub fn cost_to(h: &Health, target: i32) -> i64 {
    let from = if h.down { h.max } else { h.max - h.hp };
    heal_cost(h.max, from, h.max - target.clamp(1, h.max))
}

/// What healing an operative would cost now (the view's heal preview).
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct HealPlan {
    /// Medicine to heal to full.
    pub full: i64,
    /// HP the medicine in stock heals up to (the current HP when it heals nothing).
    pub reach: i32,
    /// Heals in steps of `heal_step_pct` of max HP above the current HP, then full.
    pub steps: Vec<HealStep>,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct HealStep {
    pub hp: i32,
    pub cost: i64,
}

/// The heal preview for `h`: the steps of `heal_step_pct` of max HP, the full heal, and the most
/// HP the medicine in stock pays for.
pub fn heal_plan(state: &GameState, h: &Health) -> HealPlan {
    let have = crate::mech::ledger::read(&state.cycle, Res::with(ResRole::Healing));
    let step = (h.max as i64 * balance().heal_step_pct.max(1) as i64 / 100).max(1) as i32;
    let mut steps = Vec::new();
    let mut hp = h.hp - h.hp % step + step;
    while hp < h.max {
        steps.push(HealStep {
            hp,
            cost: cost_to(h, hp),
        });
        hp += step;
    }
    let full = cost_to(h, h.max);
    steps.push(HealStep {
        hp: h.max,
        cost: full,
    });
    // The most HP the stock pays for (the cost rises with the target).
    let (mut lo, mut hi) = (h.hp, h.max);
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if cost_to(h, mid) <= have {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    HealPlan {
        full,
        reach: lo,
        steps,
    }
}

/// Heal operative `id` to `target` HP (full when `None`). Out of medicine for all of it, it heals
/// as far as the medicine goes. Healing a downed operative stands them up. Returns what it cost.
pub fn heal(
    state: &mut GameState,
    id: u32,
    target: Option<i32>,
    auto: bool,
) -> Result<i64, String> {
    let h = health(state, id).ok_or_else(|| t!("err.no_op"))?;
    if h.full() {
        return Err(t!("err.heal.full"));
    }
    let target = target.unwrap_or(h.max).clamp(1, h.max);
    if !h.down && target <= h.hp {
        return Err(t!("err.heal.not_more"));
    }
    let healing = Res::with(ResRole::Healing);
    let have = crate::mech::ledger::read(&state.cycle, healing);
    let from = if h.down { h.max } else { h.max - h.hp };
    let mut to = h.max - target;
    if heal_cost(h.max, from, to) > have {
        // The least missing HP the medicine pays for (cost falls as `to` rises).
        let (mut lo, mut hi) = (to, from);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if heal_cost(h.max, from, mid) <= have {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        if lo >= from || heal_cost(h.max, from, lo) > have {
            return Err(t!("err.heal.no_medicine"));
        }
        to = lo;
    }
    let cost = heal_cost(h.max, from, to);
    crate::mech::ledger::debit(state, healing, cost);
    set_record(
        state,
        id,
        Hurt {
            damage: to.min(h.max - 1),
            down: false,
            tags: Vec::new(),
        },
    );
    let t = state.time;
    if let Some(tr) = state.trace.as_mut() {
        tr.push(Trace::Heal { t, cost, auto });
    }
    Ok(cost)
}

/// `Command::Heal`.
pub fn heal_command(state: &mut GameState, id: u32, target: Option<i32>) -> ActResult {
    heal(state, id, target, false).map(|_| ())
}

/// Who `heal_all` heals, in its order: everyone hurt, at home, with a health record (in squad
/// `squad` when given), the downed first, then the lowest share of HP, then by id.
pub fn heal_all_order(state: &GameState, squad: Option<u32>) -> Vec<u32> {
    let mut hurt: Vec<(bool, std::cmp::Reverse<i64>, u32)> = state
        .cycle
        .fighters()
        .filter(|o| {
            squad
                .is_none_or(|s| state.cycle.post(o) == crate::mech::query::Post::Squad { squad: s })
        })
        .filter_map(|o| {
            let h = health(state, o.id.0)?;
            (!h.full() && !h.away).then(|| (!h.down, std::cmp::Reverse(h.missing_bp()), o.id.0))
        })
        .collect();
    hurt.sort();
    hurt.into_iter().map(|(_, _, id)| id).collect()
}

/// `Command::HealAll` (一键治疗): heals [`heal_all_order`] one after another, each to full or as
/// far as the medicine left goes. Returns how many it healed and what it cost; an error when it
/// healed no one.
pub fn heal_all(state: &mut GameState, squad: Option<u32>) -> Result<(usize, i64), String> {
    let order = heal_all_order(state, squad);
    if order.is_empty() {
        return Err(t!("err.heal.none_hurt"));
    }
    let (mut n, mut spent) = (0, 0);
    for id in order {
        if crate::mech::ledger::read(&state.cycle, Res::with(ResRole::Healing)) < 1 {
            break;
        }
        if let Ok(cost) = heal(state, id, None, false) {
            n += 1;
            spent += cost;
            // Each one healed counts as a heal by hand (the conditions' `count`).
            crate::mech::bus::emit(
                state,
                crate::data::event::Event::new(crate::data::event::EventKind::Healed),
            );
        }
    }
    if n == 0 {
        return Err(t!("err.heal.no_medicine"));
    }
    Ok((n, spent))
}

/// `Command::SetMedLine`: the rule switch and its two lines.
pub fn set_med_line(state: &mut GameState, on: bool, below_pct: i32, reserve: i64) -> ActResult {
    if !(1..=100).contains(&below_pct) || reserve < 0 {
        return Err(t!("err.med_line.bad"));
    }
    state
        .org
        .rules
        .insert(crate::data::hooks::RULE_AUTO_MEDICATE.to_string(), on);
    state.org.med_line = crate::mech::state::MedLine { below_pct, reserve };
    Ok(())
}

// ---------------------------------------------------------------------------
// Downed and standing up

fn get_up_secs(state: &GameState) -> i64 {
    crate::mech::pace::of(&state.cycle).get_up_secs
}

/// An operative goes down: the timer starts at `up_from` (now for a fight at home, the trip's end
/// for one out on a route).
/// 在外面倒下、刚点收回家的人（`errand::claim`）：起身计时从现在开始。
pub fn back_home_down(state: &mut GameState, id: u32) {
    let waiting = state
        .cycle
        .fighter(id)
        .is_some_and(|o| o.fighter().down && o.fighter().up_at == 0);
    if waiting {
        went_down(state, id, state.time, false);
    }
}

fn went_down(state: &mut GameState, id: u32, up_from: i64, wipe: bool) {
    let secs = get_up_secs(state);
    let Some(op) = state.cycle.fighter_mut(id) else {
        return;
    };
    let name = unit::mention(op);
    let f = op.fighter_mut();
    f.down = true;
    f.up_at = up_from + secs;
    let t = state.time;
    if let Some(tr) = state.trace.as_mut() {
        tr.push(Trace::Down { t, op: id, wipe });
    }
    state.event(
        EventKind::Info,
        txt!("event.medic.down", name = name, secs = secs),
        None,
        Some(id),
        None,
    );
}

/// After a fight at home (a surge, a counter): every operative in it keeps what the fight left.
pub fn after_battle(state: &mut GameState, report: &BattleReport) {
    let now = state.time;
    for u in &report.units {
        let Some(id) = u.entity.map(|e| e.0) else {
            continue;
        };
        if state.cycle.fighter(id).is_none() {
            continue;
        }
        if !u.alive || u.hp <= 0 {
            if let Some(op) = state.cycle.fighter_mut(id) {
                op.fighter_mut().damage = u.max_hp;
            }
            went_down(state, id, now, false);
        } else if let Some(op) = state.cycle.fighter_mut(id) {
            op.fighter_mut().damage = (u.max_hp - u.hp).max(0);
        }
    }
}

/// A trip is back: its members keep the health it left them; the downed start their timer.
pub fn commit(state: &mut GameState, squad: u32, trip: &crate::mech::state::Trip) {
    commit_hp(state, squad, &trip.hp, trip.end);
}

/// 小队带着 `hp` 这些伤回来（出门一趟、进一格小地图）：倒下的从 `end` 起开始起身计时。
pub fn commit_hp(
    state: &mut GameState,
    squad: u32,
    hp: &std::collections::BTreeMap<u32, crate::mech::state::Hurt>,
    end: i64,
) {
    // The squad, and whoever rode in their slots (kept in the trip's health too).
    let members: Vec<u32> = state
        .cycle
        .squad_fighters(squad)
        .flat_map(|o| state.cycle.carried_ops(o))
        .collect();
    let wipe = !hp.is_empty() && hp.values().all(|h| h.down);
    for (id, h) in hp {
        if !members.contains(id) {
            continue;
        }
        let Some(op) = state.cycle.fighter_mut(*id) else {
            continue;
        };
        let f = op.fighter_mut();
        f.damage = h.damage;
        f.down = false;
        f.up_at = 0;
        // 只管这一趟的标签（路过建筑给的）回到家清零；一直带着的留着。
        f.tags = h
            .tags
            .iter()
            .copied()
            .filter(|(t, _)| t.def().lingers())
            .collect();
        if h.down {
            went_down(state, *id, end, wipe);
        }
    }
}

/// 时钟：倒下的人到点起身（`registry::BEATS`）。
pub const STAND_UP: crate::mech::wiring::Beat = crate::mech::wiring::Beat {
    name: "stand_up",
    next: |s, _, t| next_up(&s.cycle, t),
    due: |s, _, t| next_up(&s.cycle, t - 1) == Some(t),
    pause: Some(|state, gap| {
        for id in state.cycle.fighter_ids() {
            if let Some(op) = state.cycle.fighter_mut(id) {
                let fighter = op.fighter_mut();
                if fighter.up_at > 0 {
                    fighter.up_at += gap;
                }
            }
        }
    }),
    step: |s, _, t| stand_up(s, t),
};

/// 时钟：整点在家休养（跟着结算，自己不定时刻）。
pub const REST: crate::mech::wiring::Beat =
    crate::mech::wiring::Beat::each_instant("rest", |s, f, t| {
        if f.hour_due(t) {
            rest(s);
        }
    });

/// The earliest time after `t` a downed operative stands up.
pub fn next_up(cy: &Cycle, t: i64) -> Option<i64> {
    cy.fighters()
        .map(|o| o.fighter())
        .filter(|f| f.down && f.up_at > t)
        .map(|f| f.up_at)
        .min()
}

/// Downed operatives whose timer ran out by `t` stand up with `get_up_hp_bp` of max HP.
pub fn stand_up(state: &mut GameState, t: i64) {
    let due: Vec<u32> = state
        .cycle
        .fighters()
        .filter(|o| {
            let f = o.fighter();
            f.down && f.up_at > 0 && f.up_at <= t
        })
        .map(|o| o.id.0)
        .collect();
    let bp = balance().get_up_hp_bp as i64;
    for id in due {
        let max = max_hp(state, state.cycle.fighter(id).unwrap());
        let hp = ((max as i64 * bp / 10_000) as i32).max(1);
        let op = state.cycle.fighter_mut(id).unwrap();
        let name = unit::mention(op);
        let f = op.fighter_mut();
        f.down = false;
        f.up_at = 0;
        f.damage = max - hp;
        state.event(
            EventKind::Info,
            txt!("event.medic.stood_up", name = name, hp = hp, max = max),
            None,
            Some(id),
            None,
        );
    }
}

/// 在家休养 (`Pace::rest_bp`: `balance.json` on random maps, the map's own pace on fixed maps):
/// once an hour of the pace, everyone at home (not
/// out on a trip, not downed) gets back `rest_bp` of max HP. A floor, not a cure: medicine is
/// much faster, but nobody is stuck with no medicine and no fight they can win.
pub fn rest(state: &mut GameState) {
    let bp = crate::mech::pace::of(&state.cycle).rest_bp;
    if bp <= 0 {
        return;
    }
    // At home, or out on a trip that fights nothing (walking their own ground counts as rest).
    let ids: Vec<(u32, Option<usize>)> = state
        .cycle
        .fighters()
        .map(|o| (o.id.0, away_trip(&state.cycle, o.id.0)))
        .filter(|(_, away)| {
            away.is_none_or(|si| {
                state
                    .cycle
                    .squad_at(si)
                    .trip
                    .as_ref()
                    .is_some_and(|t| t.results.is_empty())
            })
        })
        .collect();
    for (id, away) in ids {
        let max = max_hp(state, state.cycle.fighter(id).unwrap());
        let gain = ((max as i64 * bp / 10_000) as i32).max(1);
        if let Some(si) = away {
            let h = state
                .cycle
                .squad_at_mut(si)
                .trip
                .as_mut()
                .and_then(|t| t.hp.get_mut(&id));
            if let Some(h) = h.filter(|h| !h.down) {
                h.damage = (h.damage - gain).max(0);
            }
        }
        let f = state.cycle.fighter_mut(id).unwrap().fighter_mut();
        if !f.down {
            f.damage = (f.damage - gain).max(0);
        }
    }
}

// ---------------------------------------------------------------------------
// Medical buildings on the way

/// How much a route passing `tile` heals, in basis points of max HP: what the pass rows of the
/// reaction table (`mech::reactions::pass_rows`) the building there meets heal (an owned tile
/// not in alert). Whether that building is the one of its kind the trip meets is
/// `mech::reactions::passes`.
pub fn route_heal(cy: &Cycle, tile: Cell) -> Option<i32> {
    use crate::data::sentence::Outcome;
    let bp: i32 = crate::mech::reactions::pass_rows(cy, tile)
        .filter_map(|r| match &r.row {
            crate::data::ReactionRow::Pass(p) => Some(p.then.iter()),
            _ => None,
        })
        .flatten()
        .map(|o| match o {
            Outcome::Heal { bp, .. } => *bp,
            _ => 0,
        })
        .sum();
    (bp > 0).then_some(bp)
}

// ---------------------------------------------------------------------------
// 用药线

/// 用药线 (rule `RULE_AUTO_MEDICATE`): every operative at home in a squad or on a garrison, not
/// downed, below the line is healed to full, one at a time in roster order, as long as the
/// medicine left stays at or above the reserve. 这是交易阶段（阶段 2）的那一半；“药不够了”在
/// 发布阶段说（[`publish_med_short`]）。
pub fn med_line(state: &mut GameState) {
    let reserve = state.org.med_line.reserve;
    for (id, cost) in below_line(state) {
        let have = crate::mech::ledger::read(&state.cycle, Res::with(ResRole::Healing));
        if have - cost < reserve {
            continue;
        }
        let _ = heal(state, id, None, true);
    }
}

/// 用药线订阅什么：在线以下的每个人治满要的药加上储备，哪一笔付得起就醒（#273 第 2.5 节）；
/// 没人在线以下就不用醒。
pub fn med_line_wake(state: &GameState) -> crate::mech::wiring::Wake {
    let reserve = state.org.med_line.reserve;
    let healing = Res::with(ResRole::Healing);
    let wants: Vec<crate::data::Resources> = below_line(state)
        .into_iter()
        .map(|(_, cost)| crate::data::Resources::of(healing, cost + reserve))
        .collect();
    if wants.is_empty() {
        crate::mech::wiring::Wake::Never
    } else {
        crate::mech::wiring::Wake::Covers(wants)
    }
}

/// 在家（小队里或驻守）、没倒下、在用药线以下的人，按名册顺序，和各自治满要的药。
fn below_line(state: &GameState) -> Vec<(u32, i64)> {
    let below = state.org.med_line.below_pct as i64;
    state
        .cycle
        .fighters()
        .filter(|o| state.cycle.post(o) != crate::mech::query::Post::Idle)
        .filter_map(|o| {
            let h = health(state, o.id.0)?;
            (!h.away && !h.down && (h.hp as i64) * 100 < below * h.max as i64)
                .then(|| (o.id.0, cost_to(&h, h.max)))
        })
        .collect()
}

/// 发布阶段（阶段 3）：用药线开着时，交易之后还有人在线以下、治他会跌破储备，就是“药不够了”。
/// 和上次发布的比（`Cycle::med_short`），从没有变成有才说一次，点第一个治不起的人；变回没有时
/// 不说话，下次再缺再说（边沿触发，#273 第 2.5 节）。
pub fn publish_med_short(state: &mut GameState) {
    if !state
        .org
        .rules
        .get(crate::data::hooks::RULE_AUTO_MEDICATE)
        .copied()
        .unwrap_or(false)
    {
        return;
    }
    let reserve = state.org.med_line.reserve;
    let have = crate::mech::ledger::read(&state.cycle, Res::with(ResRole::Healing));
    let short = below_line(state)
        .into_iter()
        .find(|&(_, cost)| have - cost < reserve);
    match short {
        Some((id, cost)) if !state.cycle.med_short => {
            state.cycle.med_short = true;
            let name = state
                .cycle
                .fighter(id)
                .map_or_else(|| state.op_mention(id), unit::mention);
            state.event(
                EventKind::Rule,
                txt!(
                    "event.rule.med_short",
                    rule = l10n::name("rule", crate::data::hooks::RULE_AUTO_MEDICATE),
                    name = name,
                    cost = cost,
                    reserve = reserve
                ),
                None,
                Some(id),
                None,
            );
        }
        None => state.cycle.med_short = false,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heal_cost_grows_fast_and_bends_up() {
        let max = 100;
        let costs: Vec<i64> = (0..=100).map(|m| heal_cost(max, m, 0)).collect();
        assert_eq!(costs[0], 0);
        for w in costs.windows(2) {
            assert!(w[1] >= w[0], "{costs:?}");
        }
        // Convex in the underlying curve (thousandths, before rounding).
        let f: Vec<i64> = (0..=100).map(|m| full_cost_milli(m * 100)).collect();
        for w in f.windows(3) {
            assert!(w[2] - w[1] >= w[1] - w[0], "{f:?}");
        }
        assert_eq!(costs[100], balance().heal_full_cost);
        assert!(costs[90] > 20 * costs[10], "{} vs {}", costs[90], costs[10]);
        // Two half heals cost no more than one heal of the whole wound.
        assert!(heal_cost(max, 60, 30) + heal_cost(max, 30, 0) <= heal_cost(max, 60, 0) + 1);
    }

    #[test]
    fn exp2_is_exact_at_whole_powers() {
        for n in 0..6 {
            assert_eq!(exp2_bp(n * 10_000), 10_000 << n);
        }
        assert!((exp2_bp(5_000) - 14_142).abs() < 30);
    }
}
