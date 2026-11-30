//! Garrisons and surges. Every border tile takes a surge every 4 hours at a fixed, published time.
//! Holding keeps wardenship; losing costs 25. At 0 the tile is on alert: it stops producing but
//! never drops further and is never lost without the player.

use crate::data::board;
use crate::data::defs::Deploy;
use crate::data::defs::Orders;
use crate::data::hooks;
use crate::data::maps::Pace;
use crate::data::{balance, content, FacilityDef, FixtureDef, Row};
use crate::mech::attrs::{attrs_of, Probe, Scene};
use crate::mech::battle::{self, BattleInput, BattleKind, UnitSpec};
use crate::mech::economy::{self, EconCalc};
use crate::mech::field::{self, Occasion};
use crate::mech::state::{EventKind, GameState, Terrain, TideEntry};
use crate::{l10n, t, txt};

pub fn slot_of(pace: &Pace, i: u16) -> i64 {
    let (x, y) = board::xy(i);
    ((x * 3 + y * 5) as i64).rem_euclid(pace.surge_slots.max(1))
}

/// First surge time strictly after `t` for tile `i` (`i64::MAX` on a map without surges).
pub fn next_surge_after(pace: &Pace, i: u16, t: i64) -> i64 {
    if pace.surge_interval <= 0 {
        return i64::MAX;
    }
    let phase = slot_of(pace, i) * pace.surge_interval / pace.surge_slots;
    let k = (t - phase).div_euclid(pace.surge_interval) + 1;
    phase + k * pace.surge_interval
}

/// A unit straight from a definition that can fight, with no person behind it (the HQ guard, a
/// militia unit; any other definition with a fighter block works the same): row, skills, default
/// orders, and the numbers the attribute pipeline gives it in `scene` (`mech::attrs`).
pub fn defender_unit(id: &str, name: &str, scene: &Scene) -> UnitSpec {
    let d = content()
        .def(id)
        .unwrap_or_else(|| panic!("defender {id} has no definition"));
    let f = d.fighter();
    let orders = match &f.orders {
        Orders::Listed(g) => crate::data::sentence::orders_of(g),
        Orders::Auto => vec![],
    };
    let a = attrs_of(&Probe::plain(id), scene);
    UnitSpec {
        key: d.id.clone(),
        def_id: d.id.clone(),
        name: name.into(),
        icon: d.icon.clone(),
        row: f.row,
        max_hp: a.hp,
        atk: a.atk,
        def: a.def,
        spd: a.spd,
        ap: a.ap,
        pp: a.pp,
        stats: a.stats,
        skills: f.skills.clone(),
        orders,
        effects: vec![],
        start_tags: vec![],
        deploy: f.deploy,
        entity: None,
        damage: 0,
    }
}

/// A facility standing with the defenders (see `FixtureDef`).
pub(crate) fn fixture_unit(f: &FacilityDef, fx: &FixtureDef) -> UnitSpec {
    let a = attrs_of(&Probe::plain(&f.id), &Scene::bare());
    UnitSpec {
        key: format!("fac:{}", f.id),
        def_id: f.id.clone(),
        name: f.name.clone(),
        icon: f.icon.clone(),
        row: Row::Back,
        max_hp: a.hp,
        atk: a.atk,
        def: a.def,
        spd: a.spd,
        ap: a.ap,
        pp: a.pp,
        stats: a.stats,
        skills: fx.skills.clone(),
        orders: vec![],
        effects: fx
            .effects
            .iter()
            .map(|e| (battle::Source::facility(&f.id), e.clone()))
            .collect(),
        start_tags: vec![],
        deploy: Deploy::Support,
        entity: None,
        damage: 0,
    }
}

/// The base defenders of a tile: HQ guard at HQ, otherwise the district militia.
pub fn base_defenders(state: &GameState, calc: &EconCalc, tile: u16) -> Vec<UnitSpec> {
    let t = state.cycle.tile(tile);
    if t.terrain == Terrain::Hq {
        return vec![defender_unit(
            hooks::HQ_GUARD,
            &t!("unit.hq_guard"),
            &Scene::bare(),
        )];
    }
    let district = state.cycle.district_of(tile);
    // 守备专精: the same militia stands as if there were more of them.
    let bp = district.map_or(0, |d| {
        crate::mech::specialty::militia_bp(&crate::mech::specialty::of(&state.cycle, d))
    });
    militia_units(economy::militia_of(calc, district), bp)
}

/// District militia: one squad unit per `militia_per_unit` workers (at least one, at most three),
/// the workers shared out between them.
pub fn militia_units(m: i32, bonus_bp: i32) -> Vec<UnitSpec> {
    let b = balance();
    let n = (1 + m / b.militia_per_unit.max(1)).min(3);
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
        hooks::MILITIA_UNIT,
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
    pub source: u16,
    pub defender: Option<u32>,
}

/// Build the defence battle for `tile`: the defence lineup, the surge's waves and the occasion,
/// handed to the field (`mech::field`). `override_op` swaps in a different garrison (for previews).
pub fn surge_setup(
    state: &GameState,
    calc: &EconCalc,
    tile: u16,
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
    })
}

/// What the surges on a claimable tile would do once it is claimed (`field::preview`).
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
pub fn resolve_surge(state: &mut GameState, calc: &EconCalc, tile: u16) {
    let b = balance();
    let forecasting = state.tide_log.is_some();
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
        });
    }
    state.cycle.tile_mut(tile).last_surge = Some(held);
    if let Some(tr) = state.trace.as_mut() {
        tr.push(crate::mech::state::Trace::Surge {
            t: state.time,
            tile,
            held,
        });
    }

    // Experience for the operative who stood here, and the wounds they keep.
    if let Some(id) = setup.defender {
        crate::mech::operative::apply_battle_counters(state, id, &report, held, "surges_held");
        crate::mech::medic::after_battle(state, &report);
    }
    let district = state.cycle.district_of(tile);
    if held {
        state.cycle.stats.surges_held += 1;
        let residue = if state.cycle.tile(tile).terrain == Terrain::Rift {
            crate::data::Resources {
                crystal: b.rift_residue_crystal,
                ..Default::default()
            }
        } else {
            crate::data::Resources {
                intel: b.surge_residue_intel,
                ..Default::default()
            }
        };
        state.gain(&residue);
        if let Some(d) = district {
            let dd = state.cycle.district_mut(d);
            dd.trust = (dd.trust + 1).min(100);
        }
    } else {
        state.cycle.stats.surges_lost += 1;
        if let Some(d) = district {
            let dd = state.cycle.district_mut(d);
            dd.trust = (dd.trust - 3).max(0);
        }
        if !forecasting {
            let mut rec = setup.input.clone();
            rec.record = true;
            let full = battle::simulate(&rec);
            let rid = state.store_report(full);
            let label = board::label(tile);
            let lost = report
                .lost_wave
                .map(|w| txt!("event.surge.lost_wave", wave = w))
                .unwrap_or_else(|| txt!("event.surge.lost"));
            if warden_after == 0 {
                state.event(
                    EventKind::Alert,
                    txt!("event.surge.alert", tile = label, lost = lost),
                    Some(tile),
                    None,
                    Some(rid),
                );
            } else {
                state.event(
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
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_claim_forecast_names_who_holds_and_they_do() {
        use crate::mech::{actions, sim};
        for seed in 0..4u64 {
            let mut s = sim::new_game(seed, 1_000_000_000 - 1_000_000_000 % 3600, "test");
            sim::choose_map(&mut s, 0).unwrap();
            for tile in actions::claimable_tiles(&s) {
                let f = field::preview(&s, field::Ask::Claim { tile }).claim();
                let mut c = s.clone();
                let guard = match f {
                    ClaimForecast::Guard(op) => Some(op),
                    _ => None,
                };
                actions::claim_with(&mut c, tile, guard).unwrap();
                let ask = field::Ask::Defence {
                    tile,
                    op: None,
                    record: false,
                };
                let held = field::preview(&c, ask).defence().map(|(r, _)| r.won());
                match f {
                    ClaimForecast::Falls => assert_eq!(held, Some(false), "{seed}/{tile}"),
                    _ => assert_ne!(held, Some(false), "{seed}/{tile}: {f:?}"),
                }
            }
        }
    }

    use super::*;

    #[test]
    fn staffed_facilities_stand_with_nearby_defenders() {
        let mut s = crate::mech::sim::new_game(2, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        crate::mech::sim::choose_map(&mut s, 0).unwrap();
        // Two owned city tiles of one district next to each other: a watchtower and a target.
        let cy = &s.cycle;
        let (a, b) = cy
            .districts()
            .flat_map(|d| d.tiles.iter().map(move |t| (d.id, *t)))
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
        // Clinics hand regen to the defenders instead of standing in line.
        s.cycle.build(a, "clinic");
        let calc = economy::calc(&s);
        let setup = surge_setup(&s, &calc, b, None, BattleKind::Surge).unwrap();
        assert!(!setup.input.allies.iter().any(|u| u.support()));
        assert!(setup.input.allies.iter().all(|u| u
            .effects
            .iter()
            .any(|(src, _)| *src == battle::Source::facility("clinic"))));
    }
}
