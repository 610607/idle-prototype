//! 固定地图（`maps.json`）铺成格子和街区；街区主色随机给（`paint`）。随机地图删了（#453）。

use crate::data::board;
use crate::data::{balance, content};
use crate::kernel::entity::ContainerId;
use crate::kernel::geom::Cell;
use crate::kernel::rng::Rng;
use crate::l10n::Text;
use crate::mech::state::{District, Terrain, Tile};

/// Salt of the stream the district colours draw from (`paint`), apart from the map's.
pub const PAINT_SALT: u64 = 0x2545_f491_4f6c_dd1d;

pub struct GeneratedMap {
    pub tiles: Vec<Tile>,
    /// The tiles owned from the start (the HQ).
    pub owned: Vec<Cell>,
    pub districts: Vec<District>,
    /// Each district's tiles (`zones[k]` for `districts[k]`), in the order they go in its
    /// container (`Cycle::set_districts`).
    pub zones: Vec<Vec<Cell>>,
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
        warden: 0,
        natives: 0,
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
        staff: 0,
    }
}

/// 街区主色（docs/design-v2-ui.md 第十二节第 4 条）：按街区编号的先后，每个街区从色板里拿
/// 一色，先挑已经上色的邻街区（有一格挨着）用得最少的，再挑整张图用得最少的，一样少的按 `rng`
/// 打乱的先后。只在建立时调一次（随机地图用地图种子另开的一路随机，固定地图用局面随机的一份
/// 拷贝），所以不动别的随机。以后重划（`Zone`）不重新上色：颜色跟着街区走，挪过去的格子换成
/// 新街区的色；这样两个同色街区偶尔会挨上，玩家可以改（`PaintDistrict`）。
pub fn paint(rng: &mut Rng, districts: &mut [District], zones: &[Vec<Cell>]) {
    let n = content().district_colors.len().max(1);
    let mut order: Vec<u16> = (0..n as u16).collect();
    let mut used = vec![0usize; n];
    for k in 0..districts.len() {
        let near: Vec<u16> = districts[..k]
            .iter()
            .filter(|d| {
                zones[d.id as usize]
                    .iter()
                    .any(|a| zones[k].iter().any(|b| board::adjacent(*a, *b)))
            })
            .map(|d| d.color)
            .collect();
        rng.shuffle(&mut order);
        let pick = order
            .iter()
            .copied()
            .min_by_key(|c| (near.iter().filter(|x| *x == c).count(), used[*c as usize]))
            .unwrap_or(0);
        used[pick as usize] += 1;
        districts[k].color = pick;
    }
}

/// One tile of a fixed map as its legend entry writes it.
fn lay(t: &mut Tile, d: &crate::data::maps::MapTileDef, map: &crate::data::maps::MapDef) {
    use crate::data::maps::MapTerrain;
    let b = balance();
    t.terrain = match d.terrain {
        MapTerrain::Hq => Terrain::Hq,
        MapTerrain::City => Terrain::City,
        MapTerrain::Barrier => Terrain::Barrier,
    };
    t.set_revealed(d.revealed);
    t.former = d.former.clone();
    match d.terrain {
        MapTerrain::Hq => {
            t.warden = b.warden_max;
            t.set_revealed(true);
            t.level = Some(d.level.unwrap_or(0));
            t.skirmish = d.skirmish.clone();
            t.revisit = d.revisit;
        }
        MapTerrain::Barrier => t.level = Some(d.level.unwrap_or(0)),
        MapTerrain::City => {
            t.level = Some(d.level.unwrap_or(map.level));
            t.warden = d.warden.unwrap_or(map.warden);
            t.danger_bp = d.danger_bp.unwrap_or(10_000);
            t.natives = d.natives;
            t.waves = d.waves.clone();
            t.skirmish = d.skirmish.clone();
            t.revisit = d.revisit;
        }
    }
}

/// The tiles of a fixed map that wait behind script entry `entry`: each is laid down now, shown,
/// and joins its district. Returns the tiles opened.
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
        if let Some(k) = d.district {
            cy.join_tile(i, k);
        }
        opened.push(i);
    }
    opened
}

/// A fixed map (`maps.json`) laid on the board: its grid in the middle, barrier all around.
/// Every tile on it carries its own 难度档 (`Tile::level`); the HQ is owned.
pub fn fixed(map: &crate::data::maps::MapDef) -> GeneratedMap {
    use crate::data::maps::MapTerrain;
    let b = balance();
    let mut tiles: Vec<Tile> = (0..board::tiles())
        .map(|_| blank_tile(Terrain::Barrier))
        .collect();
    let mut owned = Vec::new();
    let mut zone: Vec<Option<u16>> = vec![None; board::tiles()];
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
            t.warden = b.warden_max;
            t.set_revealed(true);
        }
        if d.terrain == MapTerrain::City {
            zone[i as usize] = d.district;
        }
    }
    let professions: Vec<String> = content().professions.iter().map(|p| p.id.clone()).collect();
    let zones: Vec<Vec<Cell>> = (0..map.districts.len() as u16)
        .map(|id| {
            (0..board::tiles() as Cell)
                .filter(|i| zone[*i as usize] == Some(id))
                .collect()
        })
        .collect();
    let districts = map
        .districts
        .iter()
        .enumerate()
        .map(|(k, d)| {
            let id = k as u16;
            District {
                id,
                name: Text::item("names.district", d.name),
                zone: ContainerId(u32::MAX),
                trust: b.trust_start,
                population: 0,
                growth: 0,
                talent: Default::default(),
                instructors: Default::default(),
                priority: professions.clone(),
                policy: None,
                flavor: d.flavor.clone(),
                contiguous: false,
                ever_contiguous: false,
                // A map whose districts only become formal when the player says so.
                formal: map.zoning.is_none_or(|z| z.auto),
                color: 0,
            }
        })
        .collect();
    GeneratedMap {
        tiles,
        owned,
        districts,
        zones,
    }
}
