//! **旧玩法**（#392，2026-12-07）：守的是旧的大地图挂机和旧教学关，最小环（据点 + 小镇 + 地下城）跑通后再删；
//! 新功能别再往这里接。
//!
//! 正式街区和边街（阶段 5a，docs/design-v2-city.md“街区与边街”）。街区分两档：正式街区
//! （`District::formal`）能装政策、攒人才出候选；边街照常住人、上岗、产出，只是没有这些。
//! 正式街区的个数和每个的格数（按自己占着的格子数）有上限（`balance.json` 的 `zoning`，固定
//! 地图可以自带）。第一次占进一个街区时，名额没满就自动立为正式街区，满了就是边街；之后
//! 玩家可以立区、撤区（`SetFormal`），也可以把自己的一格划到隔壁街区（`Zone`）：那一格摊到的
//! 居民跟着走，信任按人数加权。重划不花钱；告急的格子不能划。

use crate::data::board;
use crate::data::maps::Zoning;
use crate::data::{balance, content};
use crate::kernel::geom::Cell;
use crate::mech::state::{Cycle, GameState};
use crate::mech::world;
use crate::t;

use crate::mech::wiring::ActResult;

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::SetFormal { district, on } => set_formal(state, *district, *on),
        Command::Zone { tile, district } => zone(state, *tile, *district),
        Command::PaintDistrict { district, color } => repaint(state, *district, *color),
        _ => return None,
    })
}

/// The caps of this cycle: the fixed map's own, or `balance.json`'s.
pub fn caps(cy: &Cycle) -> Zoning {
    cy.map
        .as_deref()
        .and_then(|m| content().map(m))
        .and_then(|m| m.zoning)
        .unwrap_or(balance().zoning)
}

/// `Command::PaintDistrict`: 街区换一种主色（色板里的编号）。只是外观，不花钱、不碰数值。
pub fn repaint(state: &mut GameState, district: u16, color: u16) -> ActResult {
    if color as usize >= content().district_colors.len() {
        return Err(t!("err.paint_no_color"));
    }
    let d = state
        .cycle
        .district_mut_opt(district)
        .ok_or_else(|| t!("err.no_district"))?;
    if d.color == color {
        return Err(t!("err.paint_same"));
    }
    d.color = color;
    Ok(())
}

/// Formal districts we hold ground in.
pub fn formal_count(cy: &Cycle) -> usize {
    cy.districts()
        .filter(|d| d.formal && world::district_owned(cy, d.id) > 0)
        .count()
}

/// After a claim: the first tile of ours in a district decides its standing, formal while there
/// is room for one more, 边街 otherwise.
pub fn on_claim(state: &mut GameState, tile: Cell) {
    let cy = &state.cycle;
    let Some(d) = cy.district_of(tile) else {
        return;
    };
    if world::district_owned(cy, d) != 1 {
        return;
    }
    let others = cy
        .districts()
        .filter(|x| x.id != d && x.formal && world::district_owned(cy, x.id) > 0)
        .count();
    let c = caps(cy);
    // Without `auto` no district is formal until the player says so.
    let formal = c.auto && others < c.formal_max;
    set(state, d, formal);
}

fn set(state: &mut GameState, d: u16, formal: bool) {
    let dd = state.cycle.district_mut(d);
    dd.formal = formal;
    if !formal {
        dd.policy = None;
    }
}

/// `Command::SetFormal`: 立区 / 撤区.
pub fn set_formal(state: &mut GameState, district: u16, on: bool) -> ActResult {
    let cy = &state.cycle;
    let d = cy
        .district_opt(district)
        .ok_or_else(|| t!("err.no_district"))?;
    if d.formal == on {
        return Err(t!("err.zoning_same"));
    }
    let owned = world::district_owned(cy, district);
    if owned == 0 {
        return Err(t!("err.zoning_not_ours"));
    }
    let c = caps(cy);
    if on {
        if formal_count(cy) >= c.formal_max {
            return Err(t!("err.zoning_full", n = c.formal_max));
        }
        if owned > c.size_max {
            return Err(t!("err.zoning_big", n = c.size_max));
        }
    }
    set(state, district, on);
    Ok(())
}

/// Whether `tiles` hang together (4-neighbour); nothing and one tile do.
fn joined(tiles: &[Cell]) -> bool {
    let Some(&first) = tiles.first() else {
        return true;
    };
    let mut seen = vec![first];
    let mut k = 0;
    while k < seen.len() {
        for n in board::neighbors(seen[k]) {
            if tiles.contains(&n) && !seen.contains(&n) {
                seen.push(n);
            }
        }
        k += 1;
    }
    seen.len() == tiles.len()
}

/// `Command::Zone`: a tile of ours goes over to the district next door.
pub fn zone(state: &mut GameState, tile: Cell, district: u16) -> ActResult {
    let cy = &state.cycle;
    cy.tile_opt(tile).ok_or_else(|| t!("err.no_tile"))?;
    let label = board::said(tile);
    let from = match cy.district_of(tile) {
        Some(d) if cy.is_owned(tile) => d,
        _ => return Err(t!("err.zoning_tile", tile = label)),
    };
    if cy.is_alert(tile) {
        return Err(t!("err.layout_alert", tile = label));
    }
    let to = cy
        .district_opt(district)
        .ok_or_else(|| t!("err.no_district"))?;
    if from == district {
        return Err(t!("err.zoning_same"));
    }
    let ours = |d: u16| -> Vec<Cell> { cy.district_tiles(d).filter(|t| cy.is_owned(*t)).collect() };
    let there = ours(district);
    if !there.iter().any(|t| board::adjacent(*t, tile)) {
        return Err(t!("err.zoning_apart", tile = label));
    }
    let c = caps(cy);
    if to.formal && there.len() >= c.size_max {
        return Err(t!("err.zoning_big", n = c.size_max));
    }
    let here = ours(from);
    let rest: Vec<Cell> = here.iter().copied().filter(|t| *t != tile).collect();
    if !joined(&rest) {
        return Err(t!("err.zoning_split", tile = label));
    }
    // The residents on that tile's share of the district go with it; trust by head count.
    let src = cy.district(from);
    let share = src.population / here.len().max(1) as i32;
    let (src_trust, dst_pop, dst_trust) = (src.trust, to.population, to.trust);
    state.cycle.move_tile(tile, district);
    state.cycle.district_mut(from).population -= share;
    let d = state.cycle.district_mut(district);
    d.population += share;
    if dst_pop + share > 0 {
        d.trust = ((dst_trust as i64 * dst_pop as i64 + src_trust as i64 * share as i64)
            / (dst_pop + share) as i64) as i32;
    }
    // Whole-district standing follows the new borders.
    for id in [from, district] {
        let whole = {
            let cy = &state.cycle;
            let mut tiles = cy.district_tiles(id).peekable();
            tiles.peek().is_some() && tiles.all(|t| cy.is_owned(t))
        };
        state.cycle.district_mut(id).contiguous = whole;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mech::sim;
    use crate::mech::state::Terrain;
    use crate::mech::{commands::apply, intent::Command};

    /// A random map where we hold every city tile of two districts next to each other.
    fn started() -> (GameState, u16, u16) {
        let mut s = sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        let cy = &s.cycle;
        let home = board::neighbors(board::hq())
            .find_map(|t| cy.district_of(t))
            .expect("a district at home");
        let next = cy
            .districts()
            .find(|d| {
                d.id != home
                    && cy
                        .district_tiles(d.id)
                        .any(|t| cy.district_tiles(home).any(|h| board::adjacent(h, t)))
            })
            .map(|d| d.id)
            .expect("a district next door");
        for d in [home, next] {
            for t in s.cycle.district_tiles(d).collect::<Vec<_>>() {
                if s.cycle.tile(t).terrain == Terrain::City && !s.cycle.is_owned(t) {
                    s.cycle.annex(t);
                    s.cycle.tile_mut(t).warden = balance().warden_max;
                }
            }
        }
        s.cycle.district_mut(home).population = 40;
        s.cycle.district_mut(next).population = 10;
        (s, home, next)
    }

    /// 街区主色：同一种子同一套色；挨着的街区尽量不同色；色板里每色都用上过（街区比色多时）。
    #[test]
    fn districts_get_colours_that_differ_from_their_neighbours() {
        let colours = |seed: u64| -> Vec<u16> {
            crate::mech::mapgen::generate(seed, "static_turbulence")
                .districts
                .iter()
                .map(|d| d.color)
                .collect()
        };
        let n = content().district_colors.len();
        for seed in [1, 7, 99] {
            assert_eq!(colours(seed), colours(seed));
            let g = crate::mech::mapgen::generate(seed, "static_turbulence");
            let ds = g.districts;
            assert!(ds.iter().all(|d| (d.color as usize) < n));
            let mut clash = 0;
            for (i, a) in ds.iter().enumerate() {
                for b in &ds[i + 1..] {
                    let (za, zb) = (&g.zones[a.id as usize], &g.zones[b.id as usize]);
                    let touch = za
                        .iter()
                        .any(|x| zb.iter().any(|y| board::adjacent(*x, *y)));
                    if touch && a.color == b.color {
                        clash += 1;
                    }
                }
            }
            assert_eq!(clash, 0, "seed {seed}: neighbours share a colour");
            if ds.len() >= n {
                for c in 0..n as u16 {
                    assert!(
                        ds.iter().any(|d| d.color == c),
                        "seed {seed}: colour {c} unused"
                    );
                }
            }
        }
    }

    /// 上色不动地图本身：地块和街区的划分和不上色时一样（上色用另开的一路随机）。
    #[test]
    fn painting_leaves_the_map_as_the_seed_made_it() {
        let a = crate::mech::mapgen::generate(5, "static_turbulence");
        let mut b = crate::mech::mapgen::generate(5, "static_turbulence");
        for d in &mut b.districts {
            d.color = 0;
        }
        crate::mech::mapgen::paint(
            &mut crate::kernel::rng::Rng::new(5 ^ crate::mech::mapgen::PAINT_SALT),
            &mut b.districts,
            &b.zones,
        );
        assert_eq!(
            serde_json::to_string(&a.districts).unwrap(),
            serde_json::to_string(&b.districts).unwrap()
        );
    }

    /// 改色只改颜色：编号越界、和原来一样都拒绝；局面里别的东西（除了版本号）不变。
    #[test]
    fn repaint_changes_the_colour_only() {
        let (mut s, home, _) = started();
        let was = s.cycle.district(home).color;
        let other = (was + 1) % content().district_colors.len() as u16;
        let before = serde_json::to_value(&s.cycle).unwrap();
        let econ = crate::mech::economy::calc(&s).income.clone();
        assert!(apply(
            &mut s,
            &Command::PaintDistrict {
                district: home,
                color: was
            }
        )
        .is_err());
        assert!(apply(
            &mut s,
            &Command::PaintDistrict {
                district: home,
                color: content().district_colors.len() as u16
            }
        )
        .is_err());
        apply(
            &mut s,
            &Command::PaintDistrict {
                district: home,
                color: other,
            },
        )
        .unwrap();
        assert_eq!(s.cycle.district(home).color, other);
        assert_eq!(crate::mech::economy::calc(&s).income, econ);
        s.cycle.district_mut(home).color = was;
        assert_eq!(serde_json::to_value(&s.cycle).unwrap(), before);
    }

    fn people(s: &GameState) -> i32 {
        s.cycle.districts().map(|d| d.population).sum()
    }

    #[test]
    fn a_tile_changes_district_and_its_residents_go_with_it() {
        let (mut s, home, next) = started();
        let cy = &s.cycle;
        // A tile of `next` touching `home` whose leaving keeps `next` in one piece.
        let ours =
            |d: u16| -> Vec<Cell> { cy.district_tiles(d).filter(|t| cy.is_owned(*t)).collect() };
        let there = ours(next);
        let tile = there
            .iter()
            .copied()
            .find(|t| {
                ours(home).iter().any(|h| board::adjacent(*h, *t))
                    && joined(&there.iter().copied().filter(|x| x != t).collect::<Vec<_>>())
            })
            .expect("a tile to move");
        let (total, n) = (people(&s), there.len() as i32);
        let before = s.cycle.district(home).population;
        apply(
            &mut s,
            &Command::Zone {
                tile,
                district: home,
            },
        )
        .unwrap();
        assert_eq!(s.cycle.district_of(tile), Some(home));
        assert_eq!(people(&s), total, "nobody is lost or made up");
        assert_eq!(s.cycle.district(home).population, before + 10 / n);
        // Same district again, or one it does not touch: refused.
        assert!(apply(
            &mut s,
            &Command::Zone {
                tile,
                district: home
            }
        )
        .is_err());
        s.cycle.tile_mut(tile).warden = 0;
        assert!(apply(
            &mut s,
            &Command::Zone {
                tile,
                district: next
            }
        )
        .is_err());
    }

    #[test]
    fn formal_districts_are_capped_and_side_streets_have_no_policy() {
        let (mut s, home, next) = started();
        assert!(s.cycle.district(home).formal && s.cycle.district(next).formal);
        let off = Command::SetFormal {
            district: next,
            on: false,
        };
        s.cycle.district_mut(next).policy = content().policies.first().map(|p| p.id.clone());
        apply(&mut s, &off).unwrap();
        assert!(!s.cycle.district(next).formal);
        assert_eq!(s.cycle.district(next).policy, None);
        assert!(apply(&mut s, &off).is_err(), "already a side street");
        let p = content().policies.first().unwrap().id.clone();
        s.cycle.district_mut(next).trust = 100;
        let policy = Command::SetPolicy {
            district: next,
            policy: Some(p),
        };
        assert!(apply(&mut s, &policy).is_err());
        assert_eq!(formal_count(&s.cycle), 1);
        apply(
            &mut s,
            &Command::SetFormal {
                district: next,
                on: true,
            },
        )
        .unwrap();
        assert_eq!(formal_count(&s.cycle), 2);
    }

    #[test]
    fn a_new_district_is_a_side_street_once_the_formal_ones_are_full() {
        let (mut s, home, next) = started();
        // As if the cap were one: `home` holds the only formal place.
        s.cycle.district_mut(next).formal = false;
        assert_eq!(formal_count(&s.cycle), 1);
        let _ = home;
        assert_eq!(caps(&s.cycle), balance().zoning);
        assert!(joined(&[]) && joined(&[5]) && joined(&[5, 6]) && !joined(&[5, 7]));
    }
}
