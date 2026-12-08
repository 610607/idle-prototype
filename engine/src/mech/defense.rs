//! Garrisons and surges. Every border tile takes a surge every 4 hours at a fixed, published time.
//! Holding keeps wardenship; losing costs 25. At 0 the tile is on alert: it stops producing but
//! never drops further and is never lost without the player.

use crate::data::board;
use crate::data::maps::Pace;
use crate::data::{balance, content};
use crate::kernel::geom::Cell;
use crate::mech::attrs::Scene;
use crate::mech::battle;
use crate::mech::battle::report::{BattleInput, BattleKind, UnitSpec};
use crate::mech::economy::{self, EconCalc};
use crate::mech::field::{self, Occasion};
use crate::mech::state::{Cycle, EventKind, GameState, Muster, Terrain, TideEntry};
use crate::{l10n, t, txt};

pub fn slot_of(pace: &Pace, i: Cell) -> i64 {
    let (x, y) = board::xy(i);
    ((x * 3 + y * 5) as i64).rem_euclid(pace.surge_slots.max(1))
}

/// First surge time strictly after `t` for tile `i` (`i64::MAX` on a map without surges).
pub fn next_surge_after(pace: &Pace, paused_secs: i64, i: Cell, t: i64) -> i64 {
    if pace.surge_interval <= 0 {
        return i64::MAX;
    }
    let phase = slot_of(pace, i) * pace.surge_interval / pace.surge_slots;
    let phase = phase + paused_secs;
    let k = (t - phase).div_euclid(pace.surge_interval) + 1;
    phase + k * pace.surge_interval
}

/// The first border surge strictly after `t` (the clock's `next`; the border is the instant's).
pub fn surge_next(f: &crate::mech::wiring::Frame, t: i64) -> Option<i64> {
    f.border
        .iter()
        .map(|&i| next_surge_after(&f.pace, f.paused_secs, i, t))
        .min()
}

/// Whether a border surge comes in exactly at `t`.
pub fn surge_due(f: &crate::mech::wiring::Frame, t: i64) -> bool {
    f.border
        .iter()
        .any(|i| next_surge_after(&f.pace, f.paused_secs, *i, t - 1) == t)
}

/// The border surges due at `t`, in tile order (the border is fixed for the instant).
pub fn surges(state: &mut GameState, calc: &EconCalc, f: &crate::mech::wiring::Frame, t: i64) {
    for &i in &f.border {
        if next_surge_after(&f.pace, f.paused_secs, i, t - 1) == t {
            resolve_surge(state, calc, i);
        }
    }
}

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

/// Resolve the surge on `tile` at the current time.
pub fn resolve_surge(state: &mut GameState, calc: &EconCalc, tile: Cell) {
    let b = balance();
    let warden_before = state.cycle.tile(tile).warden;
    if state.cycle.is_alert(tile) {
        if let Some(log) = state.tide_log.as_mut() {
            log.push(TideEntry {
                t: state.time,
                tile,
                held: false,
                lost_wave: None,
                total_waves: 0,
                warden_before,
                warden_after: warden_before,
                source: tile,
                skipped_alert: true,
                muster: vec![],
            });
        }
        return;
    }
    let Some(setup) = surge_setup(state, calc, tile, None, BattleKind::Surge) else {
        return;
    };
    let report = battle::simulate(&setup.input);
    crate::mech::doctrine::note(state, &report);
    let held = report.won();
    let trouble = report.trouble();
    let gain = report.warden_gain;
    {
        let t = state.cycle.tile_mut(tile);
        if held {
            t.warden = (t.warden + gain).min(b.warden_max);
        } else {
            t.warden = (t.warden - b.warden_surge_loss + gain).clamp(0, b.warden_max);
        }
    }
    let warden_after = state.cycle.tile(tile).warden;
    if let Some(log) = state.tide_log.as_mut() {
        log.push(TideEntry {
            t: state.time,
            tile,
            held,
            lost_wave: report.lost_wave,
            total_waves: report.total_waves,
            warden_before,
            warden_after,
            source: setup.source,
            skipped_alert: false,
            muster: setup.muster.clone(),
        });
    }
    state.cycle.tile_mut(tile).last_surge = Some(held);
    for m in &setup.muster {
        *state.cycle.rows_hit.entry(m.row.id.clone()).or_insert(0) += 1;
    }
    reveal_muster(state, &setup.muster);
    if let Some(tr) = state.trace.as_mut() {
        tr.push(crate::mech::state::Trace::Surge {
            t: state.time,
            tile,
            held,
            muster: muster_buildings(&setup.muster),
            muster_reactions: muster_reactions(&setup.muster, &report),
            marks: setup
                .muster
                .iter()
                .filter_map(|m| match &m.row.row {
                    crate::data::ReactionRow::Defend(p) => p.mark.as_deref(),
                    _ => None,
                })
                .collect(),
            trouble: trouble.as_ref().map(|t| t.kind()),
        });
    }

    // Experience for the operative who stood here, and the wounds they keep.
    if let Some(id) = setup.defender {
        crate::mech::operative::apply_battle_counters(
            state,
            id,
            &report,
            held,
            crate::data::event::Event::new(crate::data::event::EventKind::SurgeHeld),
        );
        crate::mech::medic::after_battle(state, &report);
    }
    let district = state.cycle.district_of(tile);
    if held {
        state.cycle.stats.surges_held += 1;
        let residue = if state.cycle.tile(tile).terrain == Terrain::Rift {
            &b.rift_residue
        } else {
            &b.surge_residue
        };
        state.gain(residue);
        // 守城入场的市集一类：守住的话多拿几份。
        for _ in 0..setup.muster.iter().map(|m| m.spoils()).sum::<i32>() {
            state.gain(residue);
        }
        if let Some(d) = district {
            let dd = state.cycle.district_mut(d);
            dd.trust = (dd.trust + 1).min(100);
        }
        if report.lost_bp() >= b.diagnose_hard_bp {
            let mut rec = setup.input.clone();
            rec.record = true;
            let rid = state.store_report(|| battle::simulate(&rec));
            state.event_with_trouble(
                EventKind::SurgeHeld,
                txt!("event.surge.held_hard", tile = board::mention(tile)),
                Some(tile),
                None,
                Some(rid),
                trouble,
            );
        }
    } else {
        state.cycle.stats.surges_lost += 1;
        if let Some(d) = district {
            let dd = state.cycle.district_mut(d);
            dd.trust = (dd.trust - balance().trust_lost_surge).max(0);
        }
        let mut rec = setup.input.clone();
        rec.record = true;
        let rid = state.store_report(|| battle::simulate(&rec));
        let label = board::mention(tile);
        let lost = report
            .lost_wave
            .map(|w| txt!("event.surge.lost_wave", wave = w))
            .unwrap_or_else(|| txt!("event.surge.lost"));
        if warden_after == 0 {
            state.event_with_trouble(
                EventKind::Alert,
                txt!("event.surge.alert", tile = label, lost = lost),
                Some(tile),
                None,
                Some(rid),
                trouble,
            );
        } else {
            state.event_with_trouble(
                EventKind::SurgeLost,
                txt!(
                    "event.surge.lost_warden",
                    tile = label,
                    lost = lost,
                    before = warden_before,
                    after = warden_after
                ),
                Some(tile),
                None,
                Some(rid),
                trouble,
            );
        }
    }
}

/// 入场的建筑有几座（一座碰上几行也算一座）。
pub fn muster_buildings(m: &[Muster]) -> u32 {
    let mut tiles: Vec<Cell> = m.iter().map(|x| x.tile).collect();
    tiles.sort_unstable();
    tiles.dedup();
    tiles.len() as u32
}

/// 藏名字的开局里（#267），守城入场的建筑碰上的行头一回亲眼看见：亮出来（`Org::revealed`），和战斗
/// 里的反应头一回打出来一样报一声。不藏名字的图什么也不做。
fn reveal_muster(state: &mut GameState, muster: &[Muster]) {
    let hidden = crate::mech::state::hidden_names(state);
    for m in muster {
        let id = &m.row.id;
        if !hidden.contains(&format!("reaction:{id}")) {
            continue;
        }
        if state.org.revealed.insert(id.clone()) {
            state.event(
                EventKind::Info,
                txt!("event.codex_lit", name = l10n::name("reaction", id)),
                None,
                None,
                None,
            );
        }
    }
}

/// 一场来潮里，读入场给的标签的反应打出了几次（反应表战斗里的基本行，两个标签里有一个是入场
/// 时给的）。
pub fn muster_reactions(m: &[Muster], report: &crate::mech::battle::report::BattleReport) -> u32 {
    let given: Vec<crate::data::Tag> = m.iter().filter_map(|x| x.gift()).map(|g| g.tag).collect();
    if given.is_empty() {
        return 0;
    }
    report
        .reactions
        .iter()
        .filter(|(id, _)| {
            content()
                .reaction(id)
                .and_then(|r| r.pair())
                .is_some_and(|(a, b)| given.contains(&a) || given.contains(&b))
        })
        .map(|(_, n)| *n)
        .sum()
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
        assert_eq!(muster_buildings(&setup.muster), cap.min(3) as u32);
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
