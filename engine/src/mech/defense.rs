//! 守城的队列：驻守的队员、民兵或总部守卫、范围内的守城建筑（`field::defenders`）。定时来潮已删
//! （#453）；这里只剩搭一场守城战斗要的东西，驻守预测（`mech::preview`）用。

#[cfg(test)]
use crate::data::board;
use crate::data::{balance, content};
use crate::kernel::geom::Cell;
use crate::mech::attrs::Scene;
#[cfg(test)]
use crate::mech::battle;
use crate::mech::battle::report::{BattleInput, BattleKind, UnitSpec};
use crate::mech::economy::{self, EconCalc};
use crate::mech::field::{self, Occasion};
use crate::mech::state::Terrain;
use crate::mech::state::{Cycle, GameState, Muster};
use crate::{l10n, t};

/// A defender straight from its definition (the HQ guard, a militia unit), measured in `scene`
/// (`unit::of_def`).
pub fn defender_unit(id: &str, name: &str, scene: &Scene) -> UnitSpec {
    crate::mech::unit::of_def(id, crate::mech::unit::Stand::new(id, name, scene.clone()))
}

/// The building on tile `i` as a unit supporting the defenders from where it stands: its
/// definition's fighter block (`unit::of_def`), with the wounds the building carries
/// (`state::Fighter`). None when it cannot fight or is down.
pub(crate) fn fixture_unit(cy: &Cycle, i: Cell) -> Option<UnitSpec> {
    use crate::mech::unit::{def_name, entering, of_def, Stand};
    let b = cy.building_entity(i)?;
    content().def(&b.def)?.fighter.as_ref()?;
    let scene = Scene {
        support: true,
        ..Scene::bare()
    };
    let stand = Stand {
        // What it carries gives it, wherever it stands.
        below: crate::mech::carry::Rig::of(&cy.entities, b.id, None).below,
        ..Stand::new(format!("fac:{}", b.def), def_name(&b.def), scene)
    };
    let unit = of_def(&b.def, stand);
    let hurt = b
        .state
        .fighter
        .as_ref()
        .map(|f| f.hurt())
        .unwrap_or_default();
    entering(&unit, &hurt)
}

/// The base defenders of a tile: HQ guard at HQ, otherwise the district militia.
pub fn base_defenders(state: &GameState, calc: &EconCalc, tile: Cell) -> Vec<UnitSpec> {
    let t = state.cycle.tile(tile);
    if t.terrain == Terrain::Hq {
        return vec![defender_unit(
            &crate::data::start::start().hq_guard,
            &t!("unit.hq_guard"),
            &Scene::bare(),
        )];
    }
    let district = state.cycle.district_of(tile);
    // 守备专精: the same militia stands as if there were more of them.
    let bp = district.map_or(0, |d| {
        crate::mech::reactions::militia_bp(&crate::mech::reactions::stacks(&state.cycle, d))
    });
    militia_units(economy::militia_of(calc, district), bp)
}

/// District militia: one squad unit per `militia_per_unit` workers (at least one, at most three),
/// the workers shared out between them.
pub fn militia_units(m: i32, bonus_bp: i32) -> Vec<UnitSpec> {
    let b = balance();
    let n = (1 + m / b.militia_per_unit.max(1)).min(b.militia_max_units);
    (0..n)
        .map(|k| {
            let share = m / n + if k < m % n { 1 } else { 0 };
            let mut u = militia_unit(share, bonus_bp);
            if n > 1 {
                u.key = format!("militia{}", k + 1);
                u.name = t!(
                    if m > 0 {
                        "unit.militia_squad"
                    } else {
                        "unit.neighbour_squad"
                    },
                    n = l10n::list("names.unit_index")[k as usize]
                );
            }
            u
        })
        .collect()
}

/// One militia unit backed by `m` militia workers, standing `bonus_bp` stronger than their
/// number (守备专精).
pub fn militia_unit(m: i32, bonus_bp: i32) -> UnitSpec {
    let name = if m > 0 {
        t!("unit.militia", n = m)
    } else {
        t!("unit.neighbours")
    };
    defender_unit(
        &crate::data::start::start().militia_unit,
        &name,
        &Scene {
            militia: m,
            militia_bp: bonus_bp,
            ..Scene::bare()
        },
    )
}

pub struct SurgeSetup {
    pub input: BattleInput,
    pub source: Cell,
    pub defender: Option<u32>,
    /// 守城入场的建筑和它们碰上的行（`field::muster`，已经拼进 `input`）。
    pub muster: Vec<Muster>,
}

/// Build the defence battle for `tile`: the defence lineup, the surge's waves and the occasion,
/// handed to the field (`mech::field`). `override_op` swaps in a different garrison (for previews).
pub fn surge_setup(
    state: &GameState,
    calc: &EconCalc,
    tile: Cell,
    override_op: Option<Option<u32>>,
    kind: BattleKind,
) -> Option<SurgeSetup> {
    let occasion = Occasion::Defence { tile, kind, calc };
    let (theirs, source) = field::foes(state, &occasion)?;
    let (ours, defender) = field::defenders(state, calc, tile, override_op);
    Some(SurgeSetup {
        input: field::stage(state, &occasion, ours, theirs, false),
        source: source?,
        defender,
        muster: field::muster(state, calc, tile),
    })
}

/// `surge_setup` without who comes in to the defence (`muster`): the battle input and the tile
/// the surge comes from, for callers that only fight it.
pub fn surge_input(
    state: &GameState,
    calc: &EconCalc,
    tile: Cell,
    override_op: Option<Option<u32>>,
    kind: BattleKind,
) -> Option<(crate::mech::battle::report::BattleInput, Cell)> {
    let occasion = Occasion::Defence { tile, kind, calc };
    let (theirs, source) = field::foes(state, &occasion)?;
    let (ours, _) = field::defenders(state, calc, tile, override_op);
    Some((field::stage(state, &occasion, ours, theirs, false), source?))
}

/// What the surges on a claimable tile would do once it is claimed (`preview::claim`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimForecast {
    /// Holds with nobody stationed there (or takes no surges).
    Holds,
    /// Holds only with someone stationed: this operative does (an idle one if any does, else a
    /// squad member).
    Guard(u32),
    /// Nobody at hand holds it: it would drift to alert.
    Falls,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staffed_facilities_stand_with_nearby_defenders() {
        let mut s = crate::mech::sim::new_game(2, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        crate::mech::sim::start_map(&mut s, "world").unwrap();
        s.cycle.unlocks = None;
        // Two owned city tiles of one district next to each other: a watchtower and a target.
        let cy = &s.cycle;
        let (a, b) = cy
            .districts()
            .flat_map(|d| cy.district_tiles(d.id).map(move |t| (d.id, t)))
            .filter(|(_, t)| cy.tile(*t).terrain == Terrain::City)
            .flat_map(|(d, t)| {
                board::neighbors(t)
                    .filter(move |n| {
                        cy.district_of(*n) == Some(d)
                            && cy.tile(*n).terrain == Terrain::City
                            && !cy.tile(*n).waves.is_empty()
                    })
                    .map(move |n| (t, n))
            })
            .next()
            .unwrap();
        let d = s.cycle.district_of(a).unwrap();
        for t in [a, b] {
            s.cycle.annex(t);
            let tt = s.cycle.tile_mut(t);
            tt.warden = 100;
        }
        s.cycle.build(a, "watchtower");
        s.cycle.district_mut(d).population = 20;
        let calc = economy::calc(&s);
        let setup = surge_setup(&s, &calc, b, None, BattleKind::Surge)
            .expect("a surge reaches this border tile");
        assert!(setup
            .input
            .allies
            .iter()
            .any(|u| u.support() && u.def_id == "watchtower"));
        // The building carries its own wounds and brings them in; downed, it stands nowhere.
        let tower = s.cycle.building_entity(a).unwrap().id;
        let set = |s: &mut GameState, damage: i32, down: bool| {
            let e = s.cycle.entities.get_mut(tower).unwrap();
            let f = e
                .state
                .fighter
                .as_mut()
                .expect("what can fight has a fighter state");
            f.damage = damage;
            f.down = down;
        };
        let tower_unit = |s: &GameState| {
            surge_setup(s, &calc, b, None, BattleKind::Surge)
                .unwrap()
                .input
                .allies
                .into_iter()
                .find(|u| u.def_id == "watchtower")
        };
        set(&mut s, 1, false);
        assert_eq!(tower_unit(&s).map(|u| u.damage), Some(1));
        set(&mut s, 0, true);
        assert!(tower_unit(&s).is_none());
        set(&mut s, 0, false);
        // It can fight but does not march: no lineup or garrison slot takes it.
        let sq = s.cycle.squad_at(0).id;
        let lineup = s.cycle.squad(sq).unwrap().lineup;
        let to = crate::kernel::entity::Place {
            container: lineup,
            slot: Some(5),
        };
        assert!(!s.cycle.fits(tower, to));
        // Clinics hand regen to the defenders instead of standing in line.
        s.cycle.build(a, "clinic");
        let calc = economy::calc(&s);
        let setup = surge_setup(&s, &calc, b, None, BattleKind::Surge).unwrap();
        assert!(!setup.input.allies.iter().any(|u| u.support()));
        assert!(setup.input.allies.iter().all(|u| u
            .effects
            .iter()
            .any(|(src, _)| *src == crate::mech::battle::report::Source::facility("clinic"))));
    }

    /// 守城入场：被打的那一格和四边己方格子上正在用的建筑带着类别标签入场，同一种最多算
    /// `defend_layers_max` 座（先算被打的那一格）；停工的不算；给的标签进战报，来源是建筑。
    #[test]
    fn buildings_next_to_a_surge_enter_with_their_tags() {
        use crate::data::{DefendTo, Occasion, ReactionRow, Tag};
        let mut s = crate::mech::sim::new_game(2, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        crate::mech::sim::start_map(&mut s, "world").unwrap();
        s.cycle.unlocks = None;
        let cy = &s.cycle;
        let city = |t: Cell| cy.tile(t).terrain == Terrain::City;
        // A city tile the surges can reach, with two city neighbours of the same district.
        let (b, near) = cy
            .districts()
            .flat_map(|d| cy.district_tiles(d.id).map(move |t| (d.id, t)))
            .filter(|(_, t)| city(*t) && !cy.tile(*t).waves.is_empty())
            .find_map(|(d, t)| {
                let n: Vec<Cell> = board::neighbors(t)
                    .filter(|n| cy.district_of(*n) == Some(d) && city(*n))
                    .take(2)
                    .collect();
                (n.len() == 2).then_some((t, n))
            })
            .unwrap();
        let d = s.cycle.district_of(b).unwrap();
        for t in [b, near[0], near[1]] {
            s.cycle.annex(t);
            s.cycle.tile_mut(t).warden = 100;
            s.cycle.set_former(t, None);
        }
        // The guard row and a guard building with few jobs.
        let row = content()
            .rows(Occasion::Defend)
            .find(|r| {
                matches!(&r.row, ReactionRow::Defend(p)
                    if p.give.is_some_and(|g| g.to == DefendTo::Defenders))
            })
            .unwrap();
        let ReactionRow::Defend(p) = &row.row else {
            unreachable!()
        };
        let gift = p.give.unwrap();
        let guard = content()
            .facilities
            .iter()
            // One with no defence of its own, so what it gives shows on its own.
            .filter(|f| {
                p.tag.is_some_and(|t| f.tags.contains(&t)) && f.jobs > 0 && f.defence.is_empty()
            })
            .min_by_key(|f| f.jobs)
            .unwrap();
        for t in [near[1], b, near[0]] {
            s.cycle.build(t, &guard.id);
        }
        s.cycle.district_mut(d).population = 30;
        let calc = economy::calc(&s);
        let m = field::muster(&s, &calc, b);
        let ours: Vec<Cell> = m
            .iter()
            .filter(|x| x.row.id == row.id)
            .map(|x| x.tile)
            .collect();
        let cap = balance().defend_layers_max as usize;
        assert_eq!(ours.len(), cap.min(3));
        assert_eq!(ours[0], b, "the tile the surge hits comes first");
        let setup = surge_setup(&s, &calc, b, None, BattleKind::Surge).unwrap();
        let mut fac: Vec<Cell> = setup.muster.iter().map(|x| x.tile).collect();
        fac.dedup();
        assert_eq!(fac.len(), cap.min(3));
        let mut input = setup.input.clone();
        input.record = true;
        let r = battle::simulate(&input);
        let fortify: Tag = gift.tag;
        assert!(r.log.iter().any(|l| {
            l.source.as_deref() == Some(&format!("fac:{}", guard.id)) && l.tags.contains(&fortify)
        }));
        // Nobody at work: nothing enters.
        s.cycle.district_mut(d).population = 0;
        let calc = economy::calc(&s);
        assert!(field::muster(&s, &calc, b)
            .iter()
            .all(|x| x.facility.jobs == 0));
    }
}
