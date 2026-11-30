//! 重摆（阶段 5a，docs/design-v2-city.md“建筑是物品”）：建筑造一次就一直拥有。两格之间对调
//! （`MoveBuilding`）、收进库房（`StoreBuilding`）、从库房摆回地上（`PlaceBuilding`），都不
//! 花钱。告急的格子上的建筑不能挪、不能收。收在库房里的建筑不产出，只按 `score.stored_bp`
//! 的比例计分（`mech::score`）。

use crate::data::board;
use crate::data::{content, hooks, Resources};
use crate::mech::state::{GameState, Terrain};
use crate::mech::world;
use crate::t;

use crate::mech::wiring::ActResult;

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

/// 建筑升级: what the level of the building on a tile adds to its numbers, in basis points (0 at
/// level one, and for a tile with no building).
pub fn grade_bp(cy: &crate::mech::state::Cycle, tile: u16) -> i64 {
    let grade = (cy.building_level(tile) - 1).max(0) as usize;
    if grade == 0 {
        return 0;
    }
    let up = &crate::data::balance().building_upgrade.output_bp;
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
    let up = &crate::data::balance().building_upgrade;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::balance;
    use crate::mech::commands::{apply, Command};
    use crate::mech::score;
    use crate::mech::sim;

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
