//! Readings of the game state that several parts of the kit share (probes, calibration, the
//! strength series).
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle::report::UnitSpec;
use idle_engine::mech::state::{GameState, Terrain};
use idle_engine::mech::unit;

/// Deepest level with an owned tile (0: only the HQ); see `mech::pressure`.
pub fn deepest_owned(st: &GameState) -> i32 {
    idle_engine::mech::pressure::deepest_owned(&st.cycle)
}

/// Tiles a route could fight on: unowned, with enemies, not barrier or HQ.
pub fn fightable(st: &GameState) -> impl Iterator<Item = Cell> + '_ {
    st.cycle
        .tiles()
        .filter(|&(i, t)| {
            !st.cycle.is_owned(i)
                && !t.waves.is_empty()
                && !matches!(t.terrain, Terrain::Barrier | Terrain::Hq)
        })
        .map(|(i, _)| i)
}

/// The resources the stock metrics follow (`stock_h.<id>`, `eval/metrics.json`). Named here,
/// not read from the resource table: each one is a registered metric.
pub const SPENDABLE: [&str; 3] = ["scrap", "parts", "intel"];

/// The `SPENDABLE` resources in stock.
pub fn spendable(st: &GameState) -> [i64; 3] {
    let r = &st.cycle.resources;
    SPENDABLE.map(|id| r[idle_engine::data::Res::get(id)])
}

/// Members of every non-empty squad as battle units (before doctrines; `route_battle` adds them).
/// `bare`: traits and equipment taken off (for the on/off comparison in `calibrate`).
pub fn squad_units(st: &GameState, bare: bool) -> Vec<Vec<UnitSpec>> {
    st.cycle
        .manned_squads()
        .map(|s| {
            st.cycle
                .member_ops(s.id)
                .map(|op| {
                    if bare {
                        let mut op = op.clone();
                        op.persona_mut().traits.clear();
                        unit::person(&op, None)
                    } else {
                        unit::spec(&st.cycle, op)
                    }
                })
                .collect()
        })
        .collect()
}
