//! 固定地图（`maps.json`）铺成格子。随机地图删了（#453）。

use crate::data::board;
use crate::kernel::entity::ContainerId;
use crate::kernel::geom::Cell;
use crate::mech::state::{Terrain, Tile};

pub struct GeneratedMap {
    pub tiles: Vec<Tile>,
    /// The tiles owned from the start (the HQ).
    pub owned: Vec<Cell>,
}

impl GeneratedMap {
    /// Every generated tile with its board index, in board order (see `mech::query`).
    pub fn tiles(&self) -> impl Iterator<Item = (Cell, &Tile)> + '_ {
        self.tiles.iter().enumerate().map(|(i, t)| (i as Cell, t))
    }
}

fn blank_tile(terrain: Terrain) -> Tile {
    let mut marks = crate::mech::state::Marks::default();
    // Every tile starts under fog; scouting, claiming and sight take it off.
    marks.set(crate::mech::state::Mark::FOG, true);
    Tile {
        marks,
        terrain,
        site: ContainerId(u32::MAX),
        guard: ContainerId(u32::MAX),
        ever_owned: false,
        danger_bp: 0,
        rift: None,
        special: None,
        special_done: false,
        waves: vec![],
        skirmish: None,
        revisit: false,
        last_surge: None,
        level: None,
        former: None,
    }
}

/// One tile of a fixed map as its legend entry writes it.
fn lay(t: &mut Tile, d: &crate::data::maps::MapTileDef, map: &crate::data::maps::MapDef) {
    use crate::data::maps::MapTerrain;
    t.terrain = match d.terrain {
        MapTerrain::Hq => Terrain::Hq,
        MapTerrain::City => Terrain::City,
        MapTerrain::Barrier => Terrain::Barrier,
    };
    t.set_revealed(d.revealed);
    t.former = d.former.clone();
    match d.terrain {
        MapTerrain::Hq => {
            t.set_cleared(true);
            t.set_revealed(true);
            t.level = Some(d.level.unwrap_or(0));
            t.skirmish = d.skirmish.clone();
            t.revisit = d.revisit;
        }
        MapTerrain::Barrier => t.level = Some(d.level.unwrap_or(0)),
        MapTerrain::City => {
            t.level = Some(d.level.unwrap_or(map.level));
            t.danger_bp = d.danger_bp.unwrap_or(10_000);
            t.waves = d.waves.clone();
            t.skirmish = d.skirmish.clone();
            t.revisit = d.revisit;
        }
    }
}

/// The tiles of a fixed map that wait behind script entry `entry`: each is laid down now, shown,
/// Returns the tiles opened.
pub fn open(
    cy: &mut crate::mech::state::Cycle,
    map: &crate::data::maps::MapDef,
    entry: &str,
) -> Vec<Cell> {
    let mut opened = Vec::new();
    for i in 0..board::tiles() as Cell {
        let Some(d) = map.tile(i).filter(|d| d.behind.as_deref() == Some(entry)) else {
            continue;
        };
        let t = cy.tile_mut(i);
        lay(t, d, map);
        t.set_revealed(true);
        // The plot carries the tags of what it used to be from now on.
        cy.set_former(i, d.former.as_deref());
        opened.push(i);
    }
    opened
}

/// A fixed map (`maps.json`) laid on the board: its grid in the middle, barrier all around.
/// Every tile on it carries its own 难度档 (`Tile::level`); the HQ is owned.
pub fn fixed(map: &crate::data::maps::MapDef) -> GeneratedMap {
    use crate::data::maps::MapTerrain;
    let mut tiles: Vec<Tile> = (0..board::tiles())
        .map(|_| blank_tile(Terrain::Barrier))
        .collect();
    let mut owned = Vec::new();
    for i in 0..board::tiles() as Cell {
        let Some(d) = map.tile(i) else { continue };
        // A later chapter's tile: barrier until its script entry fires (`open`).
        if d.behind.is_some() {
            continue;
        }
        lay(&mut tiles[i as usize], d, map);
        if d.terrain == MapTerrain::Hq || d.owned {
            owned.push(i);
        }
        if d.owned {
            let t = &mut tiles[i as usize];
            t.set_cleared(true);
            t.set_revealed(true);
        }
    }
    GeneratedMap { tiles, owned }
}
