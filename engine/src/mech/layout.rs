//! 重摆（阶段 5a，docs/design-v2-city.md“建筑是物品”）：建筑造一次就一直拥有。两格之间对调
//! （`MoveBuilding`）、收进库房（`StoreBuilding`）、从库房摆回地上（`PlaceBuilding`），都不
//! 花钱。告急的格子上的建筑不能挪、不能收。收在库房里的建筑不产出，只按 `score.stored_bp`
//! 的比例计分（`mech::score`）。

use crate::data::board;
use crate::data::{content, hooks, FacilityKind, Resources};
use crate::mech::state::{GameState, Terrain};
use crate::mech::world;
use crate::t;
use std::collections::BTreeMap;

use crate::mech::wiring::ActResult;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Build { tile, facility } => build(state, *tile, facility.as_deref()),
        Command::MoveBuilding { from, to } => move_building(state, *from, *to),
        Command::StoreBuilding { tile } => store(state, *tile),
        Command::UpgradeBuilding { tile } => upgrade(state, *tile),
        Command::PlaceBuilding { tile, facility } => place(state, *tile, facility),
        Command::AutoLayout { district } => auto(state, *district),
        Command::PinBuilding { tile, on } => pin(state, *tile, *on),
        _ => return None,
    })
}

/// A tile buildings can be rearranged on: ours, city ground, not in alert.
fn plot(state: &GameState, tile: u16) -> ActResult {
    let cy = &state.cycle;
    let t = cy.tile_opt(tile).ok_or_else(|| t!("err.no_tile"))?;
    if !cy.is_owned(tile) || t.terrain != Terrain::City {
        return Err(t!("err.build_city_only"));
    }
    if cy.is_alert(tile) {
        return Err(t!("err.layout_alert", tile = board::label(tile)));
    }
    Ok(())
}

/// `Command::MoveBuilding`: the buildings in use on two tiles of ours change places (homes
/// included, so moving onto a plain plot leaves homes behind). Staff who came with a building go
/// with it.
pub fn move_building(state: &mut GameState, from: u16, to: u16) -> ActResult {
    plot(state, from)?;
    plot(state, to)?;
    if from == to {
        return Err(t!("err.layout_same"));
    }
    if state.cycle.facility_on(from).is_none() {
        return Err(t!("err.layout_nothing", tile = board::label(from)));
    }
    state.cycle.swap_buildings(from, to);
    let (a, b) = (state.cycle.tile(from).staff, state.cycle.tile(to).staff);
    state.cycle.tile_mut(from).staff = b;
    state.cycle.tile_mut(to).staff = a;
    world::reveal_frontier(&mut state.cycle);
    Ok(())
}

/// `Command::StoreBuilding`: the facility on a tile goes into the depot; the plot is homes again.
pub fn store(state: &mut GameState, tile: u16) -> ActResult {
    plot(state, tile)?;
    if state.cycle.facility_on(tile).is_none() {
        return Err(t!("err.layout_nothing", tile = board::label(tile)));
    }
    state.cycle.pack_up(tile);
    state.cycle.build(tile, hooks::HOUSING);
    Ok(())
}

/// `Command::PlaceBuilding`: a building of this kind from the depot goes onto a plot of homes.
pub fn place(state: &mut GameState, tile: u16, facility: &str) -> ActResult {
    plot(state, tile)?;
    if content().facility(facility).is_none() {
        return Err(t!("err.no_facility"));
    }
    if state.cycle.facility_on(tile).is_some() {
        return Err(t!("err.layout_taken", tile = board::label(tile)));
    }
    let b = state
        .cycle
        .depot()
        .find(|(_, d)| *d == facility)
        .map(|(e, _)| e)
        .ok_or_else(|| t!("err.layout_not_stored"))?;
    state.cycle.raze(tile);
    if !state.cycle.set_down(b, tile) {
        state.cycle.build(tile, hooks::HOUSING);
        return Err(t!("err.layout_taken", tile = board::label(tile)));
    }
    world::reveal_frontier(&mut state.cycle);
    Ok(())
}

/// `Command::PinBuilding`: a 钉子 on the building of a tile of ours (自动摆放 leaves it where it
/// is), or off again.
pub fn pin(state: &mut GameState, tile: u16, on: bool) -> ActResult {
    plot(state, tile)?;
    if state.cycle.facility_on(tile).is_none() {
        return Err(t!("err.layout_nothing", tile = board::label(tile)));
    }
    if state.cycle.building_pinned(tile) == on {
        return Err(t!("err.pin_same"));
    }
    state.cycle.pin_building(tile, on);
    Ok(())
}

/// The facility in use on every tile of ours not in alert (自动摆放's picture of the city).
fn standing(cy: &crate::mech::state::Cycle) -> BTreeMap<u16, &'static str> {
    cy.owned_tiles()
        .filter(|t| !cy.is_alert(*t))
        .filter_map(|t| {
            let f = cy.facility_on(t)?;
            content().facility(f).map(|d| (t, d.id.as_str()))
        })
        .collect()
}

/// What a building of `def` on `tile` is worth for 自动摆放, in basis points of its output: its
/// old plot (`former_bonus_bp`; it also counts twice toward the district's specialty) and its
/// 邻格联动 with the buildings `at` holds on its four sides.
fn worth(
    cy: &crate::mech::state::Cycle,
    at: &BTreeMap<u16, &'static str>,
    tile: u16,
    def: &crate::data::FacilityDef,
) -> i64 {
    let mut v = 0;
    if cy.tile(tile).former.as_deref() == Some(def.id.as_str()) {
        v += crate::data::balance().former_bonus_bp as i64;
    }
    let Some(cat) = def.category.as_deref() else {
        return v;
    };
    for r in crate::mech::specialty::rules(cy)
        .iter()
        .filter(|r| r.of == cat)
    {
        let near = board::neighbors(tile).any(|n| {
            at.get(&n)
                .and_then(|f| content().facility(f))
                .and_then(|f| f.category.as_deref())
                == Some(r.near.as_str())
        });
        if near {
            v += r.output_bp as i64;
        }
    }
    v
}

/// The worth of every building in `at` (see [`worth`]).
fn total(cy: &crate::mech::state::Cycle, at: &BTreeMap<u16, &'static str>) -> i64 {
    at.iter()
        .filter_map(|(t, f)| content().facility(f).map(|d| worth(cy, at, *t, d)))
        .sum()
}

/// `Command::AutoLayout` (自动摆放): within one district of ours, buildings waiting in the depot
/// go onto homes the district can spare (it keeps a roof over everyone), then the buildings
/// without a 钉子 change places two at a time while a swap makes the district's [`worth`] larger,
/// the best swap first. Tiles in alert stay as they are. Nothing to improve is not an error: the
/// event says so.
pub fn auto(state: &mut GameState, district: u16) -> ActResult {
    let cy = &state.cycle;
    cy.district_opt(district)
        .ok_or_else(|| t!("err.no_district"))?;
    if world::district_owned(cy, district) == 0 {
        return Err(t!("err.zoning_not_ours"));
    }
    let free: Vec<u16> = cy
        .district_tiles(district)
        .filter(|t| plot(state, *t).is_ok() && !cy.building_pinned(*t))
        .collect();
    let mut moved = 0;
    let cap = crate::data::balance().housing_capacity;
    loop {
        let calc = crate::mech::economy::calc(state);
        let cy = &state.cycle;
        let spare = calc
            .districts
            .iter()
            .find(|d| d.id == district)
            .map_or(0, |d| d.housing - cy.district(district).population);
        let homes: Vec<u16> = free.iter().copied().filter(|t| cy.is_housing(*t)).collect();
        let kind = cy
            .depot()
            .find_map(|(_, f)| content().facility(f).map(|d| d.id.as_str()));
        let (Some(kind), true) = (kind, spare >= cap && !homes.is_empty()) else {
            break;
        };
        let at = standing(cy);
        let base = total(cy, &at);
        let best = homes
            .iter()
            .map(|h| {
                let mut with = at.clone();
                with.insert(*h, kind);
                (total(cy, &with) - base, std::cmp::Reverse(*h))
            })
            .max()
            .map(|(_, h)| h.0)
            .expect("homes are not empty");
        place(state, best, kind)?;
        moved += 1;
    }
    for _ in 0..free.len() * free.len() {
        let cy = &state.cycle;
        let at = standing(cy);
        let base = total(cy, &at);
        let mut best: Option<(i64, u16, u16)> = None;
        for (k, &a) in free.iter().enumerate() {
            for &b in &free[k + 1..] {
                if !at.contains_key(&a) && !at.contains_key(&b) {
                    continue;
                }
                let mut with = at.clone();
                let (fa, fb) = (with.remove(&a), with.remove(&b));
                if let Some(f) = fa {
                    with.insert(b, f);
                }
                if let Some(f) = fb {
                    with.insert(a, f);
                }
                let gain = total(cy, &with) - base;
                if gain > 0 && best.is_none_or(|(g, _, _)| gain > g) {
                    best = Some((gain, a, b));
                }
            }
        }
        let Some((_, a, b)) = best else { break };
        state.cycle.swap_buildings(a, b);
        let (x, y) = (state.cycle.tile(a).staff, state.cycle.tile(b).staff);
        state.cycle.tile_mut(a).staff = y;
        state.cycle.tile_mut(b).staff = x;
        moved += 1;
    }
    world::reveal_frontier(&mut state.cycle);
    let name = state.cycle.district(district).name.clone();
    let text = if moved > 0 {
        crate::txt!("event.layout.auto", district = name, n = moved)
    } else {
        crate::txt!("event.layout.auto_same", district = name)
    };
    state.event(crate::mech::state::EventKind::Info, text, None, None, None);
    Ok(())
}

/// What 自动摆放 would do to a district, without doing it: each building that would end up on a
/// different tile, as (facility id, tile). Empty when nothing would move; `None` when the command
/// would be refused.
pub fn auto_preview(state: &GameState, district: u16) -> Option<Vec<(String, u16)>> {
    let mut copy = state.clone();
    copy.trace = None;
    auto(&mut copy, district).ok()?;
    let (before, after) = (&state.cycle, &copy.cycle);
    Some(
        after
            .owned_tiles()
            .filter_map(|t| {
                let f = after.facility_on(t)?;
                (before.facility_on(t) != Some(f)).then(|| (f.to_string(), t))
            })
            .collect(),
    )
}

/// What stands between a building and its next level.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Nothing to upgrade here: no building, or one that makes nothing.
    None,
    Maxed,
    /// The district has not reached this tier of the building's category yet.
    NeedsTier(usize),
    Ready(Resources),
}

/// The 建筑升级 table of this cycle: the fixed map's own, or `balance.json`'s.
pub fn table(cy: &crate::mech::state::Cycle) -> &'static crate::data::BuildingUpgrade {
    cy.map
        .as_deref()
        .and_then(|m| content().map(m))
        .and_then(|m| m.building_upgrade.as_ref())
        .unwrap_or(&crate::data::balance().building_upgrade)
}

/// 建筑升级: what the level of the building on a tile adds to its numbers, in basis points (0 at
/// level one, and for a tile with no building).
pub fn grade_bp(cy: &crate::mech::state::Cycle, tile: u16) -> i64 {
    level_bp(cy, cy.building_level(tile))
}

/// 建筑升级: what a building at `level` adds to its numbers this cycle, in basis points (0 at
/// level one and below; past the end of the table, the last row).
pub fn level_bp(cy: &crate::mech::state::Cycle, level: i32) -> i64 {
    let grade = (level - 1).max(0) as usize;
    if grade == 0 {
        return 0;
    }
    let up = &table(cy).output_bp;
    up.get(grade - 1).or(up.last()).copied().unwrap_or(0) as i64
}

/// One of a building's numbers at the level of the building on `tile`.
pub fn graded(cy: &crate::mech::state::Cycle, tile: u16, v: i32) -> i32 {
    (v as i64 * (10_000 + grade_bp(cy, tile)) / 10_000) as i32
}

/// Does a level change anything this kind of building does? What a level scales: its output,
/// the power it supplies, the trust it gives the homes next to it, its bonus to the district's
/// output, its training bonus, and the posts of a defence building.
pub fn scales(def: &crate::data::FacilityDef) -> bool {
    !def.output.is_empty()
        || def.supply > 0
        || def.trust > 0
        || !def.district_bp.is_empty()
        || def.talent_bp > 0
        || (def.kind == crate::data::FacilityKind::Defense && def.jobs > 0)
}

/// 建筑升级: the next level of the building on a tile. Only buildings a level changes
/// something for have levels (`scales`); level n+1 asks for tier n of the building's category
/// in its district.
pub fn next_level(cy: &crate::mech::state::Cycle, tile: u16) -> Step {
    let up = table(cy);
    let Some(def) = cy.facility_on(tile).and_then(|f| content().facility(f)) else {
        return Step::None;
    };
    let Some(cat) = def.category.as_deref().filter(|_| scales(def)) else {
        return Step::None;
    };
    let level = cy.building_level(tile) as usize;
    let Some(cost) = up.costs.get(level - 1) else {
        return Step::Maxed;
    };
    let tier = cy
        .district_of(tile)
        .map(|d| crate::mech::specialty::of(cy, d))
        .and_then(|lines| lines.into_iter().find(|l| l.category == cat))
        .map_or(0, |l| l.tier);
    if tier < level {
        return Step::NeedsTier(level);
    }
    Step::Ready(cost.clone())
}

/// `Command::UpgradeBuilding`: the building on a tile gains a level.
pub fn upgrade(state: &mut GameState, tile: u16) -> ActResult {
    plot(state, tile)?;
    let label = board::label(tile);
    let cost = match next_level(&state.cycle, tile) {
        Step::None => return Err(t!("err.upgrade_nothing", tile = label)),
        Step::Maxed => return Err(t!("err.upgrade_maxed", tile = label)),
        Step::NeedsTier(n) => return Err(t!("err.upgrade_tier", tier = n)),
        Step::Ready(c) => c,
    };
    if !state.cycle.resources.covers(&cost) {
        return Err(t!("err.not_enough_materials"));
    }
    state.cycle.resources.sub(&cost);
    state.cycle.raise_building(tile);
    let name = state
        .cycle
        .facility_on(tile)
        .map(|f| crate::l10n::name("facility", f));
    if let Some(name) = name {
        let level = state.cycle.building_level(tile);
        state.event(
            crate::mech::state::EventKind::Info,
            crate::txt!(
                "event.building.upgraded",
                name = name,
                tile = label,
                level = level
            ),
            Some(tile),
            None,
            None,
        );
    }
    Ok(())
}

/// Choose what an owned city tile is: housing (None) or a facility.
pub fn build(state: &mut GameState, tile: u16, facility: Option<&str>) -> ActResult {
    let c = content();
    let t = state
        .cycle
        .tile_opt(tile)
        .ok_or_else(|| t!("err.no_tile"))?;
    if !state.cycle.is_owned(tile) || t.terrain != Terrain::City {
        return Err(t!("err.build_city_only"));
    }
    let was_housing = state.cycle.is_housing(tile);
    let district = state.cycle.district_of(tile);
    match facility {
        None => {
            state.cycle.build(tile, hooks::HOUSING);
        }
        Some(id) => {
            let f = c.facility(id).ok_or_else(|| t!("err.no_facility"))?;
            if state.cycle.facility_on(tile) == Some(id) {
                return Err(t!("err.same_facility"));
            }
            let price = crate::mech::cost::build_price(state, id).unwrap_or_default();
            if !state.cycle.resources.covers(&price) {
                return Err(t!("err.not_enough_materials"));
            }
            state.cycle.resources.sub(&price);
            state.cycle.build(tile, id);
            // Turning homes into military posts costs goodwill right away.
            if was_housing && f.kind == FacilityKind::Defense {
                if let Some(d) = district {
                    let dd = state.cycle.district_mut(d);
                    dd.trust = (dd.trust - 5).max(0);
                }
            }
            if f.reveal > 0 {
                world::reveal_frontier(&mut state.cycle);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::balance;
    use crate::mech::score;
    use crate::mech::sim;
    use crate::mech::{commands::apply, intent::Command};

    /// A random map with two more city tiles of ours, the first with a scrapyard.
    fn started() -> (GameState, u16, u16) {
        let mut s = sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        let mut mine = vec![];
        for i in 0..s.cycle.tile_count() as u16 {
            let near = board::neighbors(i).any(|n| s.cycle.is_owned(n));
            if mine.len() < 2
                && near
                && !s.cycle.is_owned(i)
                && s.cycle.tile(i).terrain == Terrain::City
            {
                s.cycle.annex(i);
                s.cycle.tile_mut(i).warden = balance().warden_max;
                s.cycle.build(i, hooks::HOUSING);
                mine.push(i);
            }
        }
        s.cycle.build(mine[0], "scrapyard");
        (s, mine[0], mine[1])
    }

    fn facilities(s: &GameState) -> i64 {
        score::breakdown(s)
            .into_iter()
            .find(|i| i.id == "facilities")
            .unwrap()
            .value
    }

    #[test]
    fn buildings_change_places_and_homes_stay_behind() {
        let (mut s, a, b) = started();
        apply(&mut s, &Command::MoveBuilding { from: a, to: b }).unwrap();
        assert_eq!(s.cycle.facility_on(b), Some("scrapyard"));
        assert!(s.cycle.is_housing(a));
        // Nothing to move from homes; a tile in alert is frozen.
        assert!(apply(&mut s, &Command::MoveBuilding { from: a, to: b }).is_err());
        s.cycle.tile_mut(a).warden = 0;
        assert!(apply(&mut s, &Command::MoveBuilding { from: b, to: a }).is_err());
        assert!(apply(&mut s, &Command::StoreBuilding { tile: a }).is_err());
    }

    #[test]
    fn a_building_gains_a_level_once_its_district_specialises() {
        let (mut s, a, b) = started();
        let up = Command::UpgradeBuilding { tile: a };
        s.cycle.resources[crate::data::Res::get("scrap")] = 10_000;
        s.cycle.resources[crate::data::Res::get("parts")] = 10_000;
        // Homes have no levels; one scrapyard alone is no specialty yet.
        s.cycle.tile_mut(a).former = None;
        assert!(apply(&mut s, &Command::UpgradeBuilding { tile: b }).is_err());
        assert_eq!(next_level(&s.cycle, a), Step::NeedsTier(1));
        assert!(apply(&mut s, &up).is_err());
        // On its old plot it counts twice: tier one, so level two.
        s.cycle.tile_mut(a).former = Some("scrapyard".into());
        let d = s.cycle.district_of(a).unwrap();
        s.cycle.district_mut(d).formal = true;
        let cost = balance().building_upgrade.costs[0].clone();
        apply(&mut s, &up).unwrap();
        assert_eq!(s.cycle.building_level(a), 2);
        assert_eq!(
            s.cycle.resources[crate::data::Res::get("scrap")],
            10_000 - cost[crate::data::Res::get("scrap")]
        );
        // Level three asks for tier two.
        assert_eq!(next_level(&s.cycle, a), Step::NeedsTier(2));
        // The level goes with the building.
        if s.cycle.district_of(b) == Some(d) {
            apply(&mut s, &Command::MoveBuilding { from: a, to: b }).unwrap();
            assert_eq!(s.cycle.building_level(b), 2);
            assert_eq!(s.cycle.building_level(a), 1);
        }
    }

    #[test]
    fn a_level_also_raises_what_a_building_that_makes_nothing_does() {
        let (mut s, a, b) = started();
        // Homes and buildings a level changes nothing for have none.
        assert_eq!(next_level(&s.cycle, b), Step::None);
        // A generator supplies more power per level; an outpost has more posts.
        s.cycle.raze(a);
        s.cycle.build(a, "generator");
        s.cycle.tile_mut(a).staff = 4;
        assert_ne!(next_level(&s.cycle, a), Step::None);
        let before = crate::mech::economy::calc(&s).power_supply;
        s.cycle.raise_building(a);
        let after = crate::mech::economy::calc(&s).power_supply;
        let bp = balance().building_upgrade.output_bp[0] as i64;
        assert_eq!(grade_bp(&s.cycle, a), bp);
        assert!(after > before, "{after} > {before}");
        s.cycle.raze(b);
        s.cycle.build(b, "outpost");
        let posts = |s: &GameState| {
            crate::mech::economy::calc(s)
                .facilities
                .iter()
                .find(|f| f.tile == b)
                .unwrap()
                .jobs
        };
        let one = posts(&s);
        s.cycle.raise_building(b);
        assert_eq!(posts(&s) as i64, one as i64 * (10_000 + bp) / 10_000);
    }

    #[test]
    fn a_lost_plot_sends_its_facility_to_the_depot() {
        let (mut s, a, b) = started();
        apply(&mut s, &Command::Abandon { tile: a }).unwrap();
        assert_eq!(s.cycle.depot().count(), 1);
        assert_eq!(s.cycle.frozen(a), None);
        // Homes stay with their plot and come back when it is retaken.
        apply(&mut s, &Command::Abandon { tile: b }).unwrap();
        assert_eq!(s.cycle.depot().count(), 1);
        assert!(s.cycle.frozen(b).is_some());
    }

    #[test]
    fn a_stored_building_scores_a_fifth_and_comes_back_for_free() {
        let (mut s, a, b) = started();
        let w = &balance().score;
        let before = facilities(&s);
        let had = s.cycle.resources.clone();
        apply(&mut s, &Command::StoreBuilding { tile: a }).unwrap();
        assert!(s.cycle.is_housing(a));
        assert_eq!(s.cycle.depot().count(), 1);
        assert_eq!(
            before - facilities(&s),
            w.facility - w.facility * w.stored_bp / 10_000
        );
        let back = Command::PlaceBuilding {
            tile: b,
            facility: "scrapyard".into(),
        };
        apply(&mut s, &back).unwrap();
        assert_eq!(s.cycle.facility_on(b), Some("scrapyard"));
        assert_eq!(s.cycle.depot().count(), 0);
        assert_eq!(facilities(&s), before);
        assert_eq!(s.cycle.resources, had, "rearranging is free");
        // Nothing of that kind left in the depot.
        let again = Command::PlaceBuilding {
            tile: a,
            facility: "scrapyard".into(),
        };
        assert!(apply(&mut s, &again).is_err());
    }
}
