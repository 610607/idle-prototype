//! Board generation: a fresh 15x15 map every cycle, always the same size.
//! Barriers (rivers, viaducts, walls), rifts out toward the edge, a few special tiles,
//! the cycle's otherworld core on the edge, and city tiles grouped into named districts.

use crate::data::board::{self, ring};
use crate::data::{balance, content, Tag};
use crate::kernel::entity::ContainerId;
use crate::kernel::geom::Cell;
use crate::kernel::rng::Rng;
use crate::l10n::{self, Text};
use crate::mech::pressure;
use crate::mech::state::{Dial, District, MapPreview, RiftState, SpecialKind, Terrain, Tile};
use crate::txt;
use std::collections::VecDeque;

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

/// Every passable tile reachable from HQ?
fn connected(tiles: &[Tile]) -> bool {
    let mut seen = vec![false; board::tiles()];
    let mut q = VecDeque::new();
    seen[board::hq() as usize] = true;
    q.push_back(board::hq());
    while let Some(i) = q.pop_front() {
        for n in board::neighbors(i) {
            if !seen[n as usize] && tiles[n as usize].passable() {
                seen[n as usize] = true;
                q.push_back(n);
            }
        }
    }
    (0..board::tiles()).all(|i| seen[i] || !tiles[i].passable())
}

fn place_barriers(rng: &mut Rng, tiles: &mut [Tile]) {
    let lines = rng.range(2, 3);
    for _ in 0..lines {
        // Start on an edge and wander inward, like a river or an elevated road.
        let side = rng.below(4) as i32;
        let (w, h) = (board::w(), board::h());
        // Top and bottom edges run along a row, left and right along a column.
        let pos = rng.range(1, if side % 2 == 0 { w } else { h } - 2);
        let (mut x, mut y, dx, dy) = match side {
            0 => (pos, 0, 0, 1),
            1 => (w - 1, pos, -1, 0),
            2 => (pos, h - 1, 0, -1),
            _ => (0, pos, 1, 0),
        };
        let len = rng.range(5, 9);
        for _ in 0..len {
            if let Some(i) = board::idx(x, y) {
                if ring(i) >= 2 && tiles[i as usize].terrain == Terrain::City {
                    tiles[i as usize].terrain = Terrain::Barrier;
                    if !connected(tiles) {
                        tiles[i as usize].terrain = Terrain::City;
                    }
                }
            }
            // Mostly forward, sometimes sideways.
            match rng.below(5) {
                0 => {
                    x += dy;
                    y += dx;
                }
                1 => {
                    x -= dy;
                    y -= dx;
                }
                _ => {
                    x += dx;
                    y += dy;
                }
            }
            if ring(board::idx(x.clamp(0, w - 1), y.clamp(0, h - 1)).unwrap()) < 2 {
                break;
            }
        }
    }
}

fn place_rifts(rng: &mut Rng, tiles: &mut [Tile]) {
    let c = content();
    let count = rng.range(9, 12);
    let mut placed = 0;
    let mut guard = 0;
    while placed < count && guard < 2000 {
        guard += 1;
        let i = rng.below(board::tiles() as u32) as Cell;
        let r = ring(i);
        if r < 2 || tiles[i as usize].terrain != Terrain::City {
            continue;
        }
        // The first one is close in (ring 2 or 3): crystal, which the first armory breakthrough
        // needs, is within reach on every map. After it, outer rings are likelier.
        if placed == 0 {
            if r > 3 {
                continue;
            }
        } else if !rng.chance_bp(1500 * r) {
            continue;
        }
        if board::neighbors(i).any(|n| tiles[n as usize].terrain == Terrain::Rift) {
            continue;
        }
        let kind = rng.pick(&c.rift_kinds).unwrap();
        let residents = rng.range(kind.residents[0], kind.residents[1]);
        let t = &mut tiles[i as usize];
        t.terrain = Terrain::Rift;
        t.rift = Some(RiftState {
            kind: kind.id.clone(),
            dial: Dial::Balance,
            residents,
            talent: 0,
        });
        placed += 1;
    }
}

fn place_special(rng: &mut Rng, tiles: &mut [Tile], kind: SpecialKind, rings: (i32, i32)) {
    for _ in 0..500 {
        let i = rng.below(board::tiles() as u32) as Cell;
        let r = ring(i);
        if r < rings.0 || r > rings.1 || tiles[i as usize].terrain != Terrain::City {
            continue;
        }
        if board::neighbors(i).any(|n| tiles[n as usize].terrain == Terrain::Special) {
            continue;
        }
        tiles[i as usize].terrain = Terrain::Special;
        tiles[i as usize].special = Some(kind);
        return;
    }
}

fn build_districts(rng: &mut Rng, tiles: &mut [Tile]) -> (Vec<District>, Vec<Vec<Cell>>) {
    let c = content();
    let mut order: Vec<Cell> = (0..board::tiles() as Cell)
        .filter(|i| tiles[*i as usize].terrain == Terrain::City)
        .collect();
    rng.shuffle(&mut order);
    let mut groups: Vec<Vec<Cell>> = Vec::new();
    let mut owner: Vec<Option<usize>> = vec![None; board::tiles()];
    for &start in &order {
        if owner[start as usize].is_some() {
            continue;
        }
        let target = rng.range(3, 5) as usize;
        let gi = groups.len();
        let mut group = vec![start];
        owner[start as usize] = Some(gi);
        let mut frontier = vec![start];
        while group.len() < target && !frontier.is_empty() {
            let pick = rng.below(frontier.len() as u32) as usize;
            let from = frontier[pick];
            let mut opts: Vec<Cell> = board::neighbors(from)
                .filter(|n| {
                    tiles[*n as usize].terrain == Terrain::City && owner[*n as usize].is_none()
                })
                .collect();
            if opts.is_empty() {
                frontier.swap_remove(pick);
                continue;
            }
            rng.shuffle(&mut opts);
            let n = opts[0];
            owner[n as usize] = Some(gi);
            group.push(n);
            frontier.push(n);
        }
        groups.push(group);
    }
    // Merge tiny leftovers into a neighbouring district when there is room.
    for gi in 0..groups.len() {
        if groups[gi].len() >= 3 || groups[gi].is_empty() {
            continue;
        }
        let mut best: Option<usize> = None;
        for &t in &groups[gi] {
            for n in board::neighbors(t) {
                if let Some(o) = owner[n as usize] {
                    if o != gi
                        && groups[o].len() + groups[gi].len() <= 6
                        && best.is_none_or(|b| groups[o].len() < groups[b].len())
                    {
                        best = Some(o);
                    }
                }
            }
        }
        if let Some(o) = best {
            let moved = std::mem::take(&mut groups[gi]);
            for &t in &moved {
                owner[t as usize] = Some(o);
            }
            groups[o].extend(moved);
        }
    }
    let mut names: Vec<u16> = (0..l10n::list_len("names.district") as u16).collect();
    rng.shuffle(&mut names);
    let professions: Vec<String> = c.professions.iter().map(|p| p.id.clone()).collect();
    let mut out = Vec::new();
    let mut zones = Vec::new();
    for g in groups.into_iter().filter(|g| !g.is_empty()) {
        let id = out.len() as u16;
        let mut tiles_sorted = g.clone();
        tiles_sorted.sort();
        let name = names
            .get(id as usize)
            .map(|&i| Text::item("names.district", i))
            .unwrap_or_else(|| txt!("district.unnamed", n = id + 1));
        let flavor = rng.pick(&c.district_traits).cloned().unwrap_or_default();
        zones.push(tiles_sorted);
        out.push(District {
            id,
            name,
            zone: ContainerId(u32::MAX),
            trust: balance().trust_start,
            population: 0,
            growth: 0,
            talent: Default::default(),
            instructors: Default::default(),
            priority: professions.clone(),
            policy: None,
            flavor,
            contiguous: false,
            ever_contiguous: false,
            formal: true,
            color: 0,
        });
    }
    (out, zones)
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

/// Pick enemy ids for one wave on a tile.
fn roll_wave(rng: &mut Rng, terrain: &str, r: i32, favored: Tag, count: usize) -> Vec<String> {
    let c = content();
    // 比内容写到的环还远的格子（更大的图，#245）按写到的最远一环挑，和按环的表超出用最后一档一样。
    let top = c
        .enemies
        .values()
        .filter(|e| e.terrain == terrain)
        .map(|e| e.rings[1])
        .max()
        .unwrap_or(r);
    let r = r.min(top);
    let pool: Vec<&crate::data::EnemyDef> = c
        .enemies
        .values()
        .filter(|e| e.terrain == terrain && e.rings[0] <= r && r <= e.rings[1])
        .collect();
    let weights: Vec<i32> = pool
        .iter()
        .map(|e| {
            if e.writes().contains(&favored) {
                20
            } else {
                10
            }
        })
        .collect();
    let front = |e: &crate::data::EnemyDef| {
        c.def(&e.id).and_then(|d| d.fighter.as_ref()).map(|f| f.row)
            == Some(crate::data::Row::Front)
    };
    let mut wave = Vec::new();
    let mut has_front = false;
    for k in 0..count {
        let mut i = rng.pick_weighted(&weights).unwrap_or(0);
        // Make sure each wave has someone in front.
        if k + 1 == count && !has_front {
            if let Some(f) = pool.iter().position(|e| front(e)) {
                i = f;
            }
        }
        if front(pool[i]) {
            has_front = true;
        }
        wave.push(pool[i].id.clone());
    }
    wave
}

pub fn generate(seed: u64, modifier: &str) -> GeneratedMap {
    let c = content();
    let b = balance();
    let m = c.modifier(modifier).unwrap_or(&c.modifiers[0]);
    let mut rng = Rng::new(seed);
    let mut tiles: Vec<Tile> = (0..board::tiles())
        .map(|_| blank_tile(Terrain::City))
        .collect();
    tiles[board::hq() as usize].terrain = Terrain::Hq;

    place_barriers(&mut rng, &mut tiles);
    place_rifts(&mut rng, &mut tiles);
    // The core sits on the outermost ring.
    place_special(&mut rng, &mut tiles, SpecialKind::Core, (7, 7));
    for _ in 0..2 {
        place_special(&mut rng, &mut tiles, SpecialKind::Landmark, (2, 5));
    }
    for _ in 0..2 {
        place_special(&mut rng, &mut tiles, SpecialKind::Cache, (2, 6));
    }
    place_special(&mut rng, &mut tiles, SpecialKind::Clue, (3, 6));
    let (mut districts, zones) = build_districts(&mut rng, &mut tiles);
    // 街区主色 draws from its own stream: the rest of the map stays as the seed made it.
    paint(&mut Rng::new(seed ^ PAINT_SALT), &mut districts, &zones);
    // 巢穴强度 draws from its own stream so the rest of the map stays as the seed made it.
    let mut danger_rng = Rng::new(seed ^ 0x9e37_79b9_7f4a_7c15);
    let [danger_lo, danger_hi] = b.tile_danger_bp;

    // 旧址 (former uses) draw from their own stream too: some city plots used to be a building
    // that makes something, and that kind of building does better there (`mech::economy`).
    let mut former_rng = Rng::new(seed ^ 0x5bd1_e995_c2b2_ae35);
    let makers: Vec<&str> = c
        .facilities
        .iter()
        .filter(|f| !f.output.is_empty())
        .map(|f| f.id.as_str())
        .collect();
    for t in tiles.iter_mut().filter(|t| t.terrain == Terrain::City) {
        let pick = former_rng.below(makers.len().max(1) as u32) as usize;
        if former_rng.chance_bp(b.former_share_bp) && !makers.is_empty() {
            t.former = Some(makers[pick].to_string());
        }
    }

    let mut owned = Vec::new();
    for i in 0..board::tiles() as Cell {
        let r = pressure::level_at(i);
        let t = &mut tiles[i as usize];
        t.set_revealed(ring(i) <= 1);
        match t.terrain {
            Terrain::Hq => {
                owned.push(i);
                t.warden = balance().warden_max;
                t.set_revealed(true);
            }
            Terrain::Barrier => {}
            Terrain::City | Terrain::Special | Terrain::Rift => {
                // 比表长的图（#245）：超出的环按最后一档，和别的按环的表一样。
                let table = &b.start_warden_by_ring;
                t.warden = table.get(r as usize).or(table.last()).copied().unwrap_or(0);
                t.danger_bp = danger_rng.range(danger_lo, danger_hi);
                if t.terrain == Terrain::City {
                    t.natives =
                        b.natives_base + r * b.natives_per_ring + rng.range(0, b.natives_rand);
                }
                let terrain = if t.terrain == Terrain::Rift {
                    "rift"
                } else {
                    "city"
                };
                let by_level = |t: &Vec<i32>| *t.get(r as usize).or(t.last()).unwrap_or(&1);
                let waves = by_level(&b.waves_by_level).max(1);
                let count = by_level(&b.wave_size_by_level).max(1) as usize;
                if t.special == Some(SpecialKind::Core) {
                    t.warden = 0;
                    let (lv, [a, c, g]) = (b.core_level, b.core_wave_sizes);
                    let mut guards = roll_wave(&mut rng, "rift", lv, m.favored_tag, g as usize);
                    guards.push(m.core_enemy.clone());
                    t.waves = vec![
                        roll_wave(&mut rng, "rift", lv, m.favored_tag, a as usize),
                        roll_wave(&mut rng, "city", lv, m.favored_tag, c as usize),
                        guards,
                    ];
                } else {
                    t.waves = (0..waves)
                        .map(|_| roll_wave(&mut rng, terrain, r, m.favored_tag, count))
                        .collect();
                }
            }
        }
    }
    GeneratedMap {
        tiles,
        owned,
        districts,
        zones,
    }
}

pub fn preview(seed: u64, modifier: &str) -> MapPreview {
    let g = generate(seed, modifier);
    MapPreview {
        seed,
        modifier: modifier.to_string(),
        barriers: (0..board::tiles() as Cell)
            .filter(|i| g.tiles[*i as usize].terrain == Terrain::Barrier)
            .collect(),
        rifts: g
            .tiles
            .iter()
            .filter(|t| t.terrain == Terrain::Rift)
            .count() as i32,
        specials: g
            .tiles
            .iter()
            .filter(|t| t.terrain == Terrain::Special)
            .count() as i32,
        districts: g.districts.len() as i32,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_city_plots_have_a_former_use_that_makes_something() {
        let m = generate(99, "static_turbulence");
        let c = content();
        let former: Vec<&str> = m.tiles.iter().filter_map(|t| t.former.as_deref()).collect();
        assert!(!former.is_empty());
        for id in former {
            assert!(!c.facility(id).unwrap().output.is_empty(), "{id}");
        }
    }

    #[test]
    fn same_seed_same_map() {
        let a = generate(99, "static_turbulence");
        let b = generate(99, "static_turbulence");
        assert_eq!(
            serde_json::to_string(&a.tiles).unwrap(),
            serde_json::to_string(&b.tiles).unwrap()
        );
    }

    #[test]
    fn maps_are_connected_and_sane() {
        for seed in 0..40u64 {
            let g = generate(seed, "dense_fog");
            assert!(connected(&g.tiles), "seed {seed} disconnected");
            let rifts = g
                .tiles
                .iter()
                .filter(|t| t.terrain == Terrain::Rift)
                .count();
            assert!((6..=12).contains(&rifts), "seed {seed}: {rifts} rifts");
            let near = g
                .tiles
                .iter()
                .enumerate()
                .any(|(i, t)| t.terrain == Terrain::Rift && ring(i as Cell) <= 3);
            assert!(near, "seed {seed}: no rift within ring 3");
            assert_eq!(
                g.tiles
                    .iter()
                    .filter(|t| t.special == Some(SpecialKind::Core))
                    .count(),
                1,
                "seed {seed}"
            );
            for z in &g.zones {
                assert!(!z.is_empty());
                assert!(z.len() <= 6, "seed {seed}: district of {}", z.len());
            }
            for (i, t) in g.tiles.iter().enumerate() {
                if t.terrain == Terrain::City {
                    assert!(
                        g.zones.iter().any(|z| z.contains(&(i as Cell))),
                        "seed {seed}: city tile {i} without district"
                    );
                }
                if t.claimable_kind() || t.special == Some(SpecialKind::Core) {
                    assert!(!t.waves.is_empty(), "seed {seed}: tile {i} has no enemies");
                }
            }
            assert_eq!(g.owned, [board::hq()]);
        }
    }

    #[test]
    fn districts_are_mostly_three_to_five() {
        let g = generate(5, "static_turbulence");
        let ok = g
            .zones
            .iter()
            .filter(|z| (3..=5).contains(&z.len()))
            .count();
        assert!(
            ok * 10 >= g.districts.len() * 7,
            "{ok}/{}",
            g.districts.len()
        );
    }
}
