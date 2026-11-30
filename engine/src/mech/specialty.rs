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
mod tests {
    use super::*;
    use crate::data::hooks;
    use crate::kernel::geom;
    use crate::mech::commands::{apply, Command};
    use crate::mech::state::{GameState, Terrain};

    /// A started game with four owned city plots in one district.
    fn started() -> (GameState, u16, Vec<u16>) {
        let mut s = crate::mech::sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        let home = geom::neighbors(geom::HQ)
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
