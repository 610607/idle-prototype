//! 街区专精: every facility has a category (`FacilityDef::category`); a formal district with
//! enough buildings of one category reaches a tier of it, and the tier pays the buildings of
//! that category (output) or the whole district (trust). A building on a plot that used to be
//! one counts twice. 边街 have no specialty. Numbers: `balance.json` `specialty`.

use crate::data::{balance, content, FacilityDef};
use crate::mech::state::Cycle;

/// One category in one district.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub category: String,
    /// Buildings counted (old-plot matches twice).
    pub count: i32,
    /// 0 = none yet; 1.. = the tier reached.
    pub tier: usize,
    /// The count the next tier asks for, if there is one.
    pub next: Option<i32>,
    pub output_bp: i32,
    pub trust: i32,
    pub militia_bp: i32,
}

fn at(v: &[i32], tier: usize) -> i32 {
    if tier == 0 {
        0
    } else {
        v.get(tier - 1).or(v.last()).copied().unwrap_or(0)
    }
}

/// The categories present in a district, in the order of `balance.json`.
pub fn of(cy: &Cycle, district: u16) -> Vec<Line> {
    let (b, c) = (balance(), content());
    if !cy.district(district).formal {
        return Vec::new();
    }
    let mut counts: std::collections::BTreeMap<&str, i32> = Default::default();
    for t in cy.district_tiles(district) {
        if !cy.is_owned(t) || cy.is_alert(t) {
            continue;
        }
        let Some(def) = cy.facility_on(t).and_then(|f| c.facility(f)) else {
            continue;
        };
        let Some(cat) = def.category.as_deref() else {
            continue;
        };
        let twice = cy.tile(t).former.as_deref() == Some(def.id.as_str());
        *counts.entry(cat).or_default() += if twice { 2 } else { 1 };
    }
    let sp = &b.specialty;
    sp.categories
        .iter()
        .filter_map(|(id, def)| {
            let count = *counts.get(id.as_str())?;
            let tier = sp.tiers.iter().filter(|n| count >= **n).count();
            Some(Line {
                category: id.clone(),
                count,
                tier,
                next: sp.tiers.get(tier).copied(),
                output_bp: at(&def.output_bp, tier),
                trust: at(&def.trust, tier),
                militia_bp: at(&def.militia_bp, tier),
            })
        })
        .collect()
}

/// Output bonus (basis points) a district's specialty gives this kind of building.
pub fn output_bp(lines: &[Line], def: &FacilityDef) -> i32 {
    let Some(cat) = def.category.as_deref() else {
        return 0;
    };
    lines
        .iter()
        .find(|l| l.category == cat)
        .map_or(0, |l| l.output_bp)
}

/// One 邻格联动 in force: the neighbour that causes it and what it does to the output.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub near: u16,
    pub category: String,
    pub output_bp: i32,
}

/// The category of the building working on a tile of ours (none on a tile in alert).
fn category_on(cy: &Cycle, tile: u16) -> Option<&'static str> {
    if cy.tile_opt(tile).is_none() || !cy.is_owned(tile) || cy.is_alert(tile) {
        return None;
    }
    let def = content().facility(cy.facility_on(tile)?)?;
    def.category.as_deref()
}

/// The 邻格联动 rules of this cycle: the fixed map's own, or `balance.json`'s.
pub fn rules(cy: &Cycle) -> &'static [crate::data::Adjacency] {
    cy.map
        .as_deref()
        .and_then(|m| content().map(m))
        .and_then(|m| m.adjacency.as_deref())
        .unwrap_or(&balance().adjacency)
}

/// 邻格联动: what a building of definition `def` gets on `tile` from the buildings on its four
/// sides (`balance.json` `adjacency`), one link per rule.
pub fn links(cy: &Cycle, tile: u16, def: &FacilityDef) -> Vec<Link> {
    let Some(cat) = def.category.as_deref() else {
        return Vec::new();
    };
    rules(cy)
        .iter()
        .filter(|r| r.of == cat)
        .filter_map(|r| {
            let near = crate::data::board::neighbors(tile)
                .find(|n| category_on(cy, *n) == Some(r.near.as_str()))?;
            Some(Link {
                near,
                category: r.near.clone(),
                output_bp: r.output_bp,
            })
        })
        .collect()
}

/// How much stronger a district's militia stands for its specialties (basis points).
pub fn militia_bp(lines: &[Line]) -> i32 {
    lines.iter().map(|l| l.militia_bp).sum()
}

/// Trust a district's specialties add up to.
pub fn trust(lines: &[Line]) -> i32 {
    lines.iter().map(|l| l.trust).sum()
}

/// Tiers reached over all districts (evaluation: how specialised the city is).
pub fn tiers(cy: &Cycle) -> usize {
    cy.districts()
        .map(|d| of(cy, d.id).iter().map(|l| l.tier).sum::<usize>())
        .sum()
}

#[cfg(test)]
mod link_tests {
    use super::*;
    use crate::data::board;
    use crate::mech::state::Terrain;
    use crate::mech::{commands::apply, intent::Command};

    #[test]
    fn a_neighbour_of_the_right_category_links_once() {
        let mut s = crate::mech::sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        // Two city tiles side by side, ours.
        let city = |s: &crate::mech::state::GameState, i: u16| {
            s.cycle
                .tile_opt(i)
                .is_some_and(|t| t.terrain == Terrain::City)
        };
        let (a, b) = (0..s.cycle.tile_count() as u16)
            .filter(|i| city(&s, *i))
            .find_map(|i| board::neighbors(i).find(|n| city(&s, *n)).map(|n| (i, n)))
            .unwrap();
        for i in [a, b] {
            s.cycle.annex(i);
            s.cycle.tile_mut(i).warden = balance().warden_max;
        }
        let rule = balance()
            .adjacency
            .iter()
            .find(|r| r.output_bp > 0)
            .unwrap();
        let kind = |cat: &str| {
            content()
                .facilities
                .iter()
                .find(|f| f.category.as_deref() == Some(cat))
                .unwrap()
        };
        let (of, near) = (kind(&rule.of), kind(&rule.near));
        s.cycle.build(a, &of.id);
        assert!(links(&s.cycle, a, of).is_empty());
        s.cycle.build(b, &near.id);
        let got = links(&s.cycle, a, of);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].near, got[0].output_bp), (b, rule.output_bp));
        // A neighbour in alert does nothing.
        s.cycle.tile_mut(b).warden = 0;
        assert!(links(&s.cycle, a, of).is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::board;
    use crate::data::hooks;
    use crate::mech::state::{GameState, Terrain};
    use crate::mech::{commands::apply, intent::Command};

    /// A started game with four owned city plots in one district.
    fn started() -> (GameState, u16, Vec<u16>) {
        let mut s = crate::mech::sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        let home = board::neighbors(board::hq())
            .find_map(|i| s.cycle.district_of(i))
            .unwrap();
        let mine: Vec<u16> = s
            .cycle
            .district_tiles(home)
            .filter(|i| s.cycle.tile(*i).terrain == Terrain::City)
            .take(4)
            .collect();
        assert_eq!(mine.len(), 4);
        for &i in &mine {
            s.cycle.annex(i);
            s.cycle.tile_mut(i).warden = balance().warden_max;
            s.cycle.tile_mut(i).former = None;
            s.cycle.build(i, hooks::HOUSING);
        }
        (s, home, mine)
    }

    #[test]
    fn guard_buildings_make_the_militia_stand_stronger() {
        let (mut s, home, mine) = started();
        s.cycle.district_mut(home).formal = true;
        let guard: Vec<_> = content()
            .facilities
            .iter()
            .filter(|f| f.category.as_deref() == Some("guard"))
            .collect();
        s.cycle.build(mine[0], &guard[0].id);
        assert_eq!(militia_bp(&of(&s.cycle, home)), 0);
        s.cycle.build(mine[1], &guard[0].id);
        let bp = balance().specialty.categories["guard"].militia_bp[0];
        assert!(bp > 0);
        assert_eq!(militia_bp(&of(&s.cycle, home)), bp);
        // The same militia fights as more heads.
        let calc = crate::mech::economy::calc(&s);
        let plain = crate::mech::defense::militia_units(10, 0);
        let raised = crate::mech::defense::militia_units(10, bp);
        assert!(raised[0].max_hp > plain[0].max_hp || raised[0].atk > plain[0].atk);
        let _ = calc;
    }

    #[test]
    fn enough_of_one_category_reaches_a_tier_and_an_old_plot_counts_twice() {
        let (mut s, home, mine) = started();
        let sp = &balance().specialty;
        s.cycle.build(mine[0], "scrapyard");
        let l = of(&s.cycle, home);
        assert_eq!(
            (l[0].count, l[0].tier, l[0].next),
            (1, 0, Some(sp.tiers[0]))
        );
        // The same building on a plot that used to be one counts twice: the first tier.
        s.cycle.tile_mut(mine[0]).former = Some("scrapyard".into());
        let l = of(&s.cycle, home);
        assert_eq!((l[0].count, l[0].tier), (2, 1));
        assert_eq!(l[0].output_bp, sp.categories["works"].output_bp[0]);
        // 边街 have no specialty; a tile in alert does not count.
        s.cycle.district_mut(home).formal = false;
        assert!(of(&s.cycle, home).is_empty());
        s.cycle.district_mut(home).formal = true;
        s.cycle.tile_mut(mine[0]).warden = 0;
        assert!(of(&s.cycle, home).is_empty());
    }
}
