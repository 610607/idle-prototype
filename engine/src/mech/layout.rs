//! 重摆（阶段 5a，docs/design-v2-city.md“建筑是物品”）：建筑造一次就一直拥有。两格之间对调
//! （`MoveBuilding`）、收进库房（`StoreBuilding`）、从库房摆回地上（`PlaceBuilding`），都不
//! 花钱。告急的格子上的建筑不能挪、不能收。收在库房里的建筑不产出，只按 `score.stored_bp`
//! 的比例计分（`mech::score`）。

use crate::data::{content, hooks};
use crate::kernel::geom;
use crate::mech::state::{GameState, Terrain};
use crate::mech::world;
use crate::t;

type ActResult = Result<(), String>;

/// A tile buildings can be rearranged on: ours, city ground, not in alert.
fn plot(state: &GameState, tile: u16) -> ActResult {
    let cy = &state.cycle;
    let t = cy.tile_opt(tile).ok_or_else(|| t!("err.no_tile"))?;
    if !cy.is_owned(tile) || t.terrain != Terrain::City {
        return Err(t!("err.build_city_only"));
    }
    if cy.is_alert(tile) {
        return Err(t!("err.layout_alert", tile = geom::label(tile)));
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
        return Err(t!("err.layout_nothing", tile = geom::label(from)));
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
        return Err(t!("err.layout_nothing", tile = geom::label(tile)));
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
        return Err(t!("err.layout_taken", tile = geom::label(tile)));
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
        return Err(t!("err.layout_taken", tile = geom::label(tile)));
    }
    world::reveal_frontier(&mut state.cycle);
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
            let near = geom::neighbors(i).any(|n| s.cycle.is_owned(n));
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
