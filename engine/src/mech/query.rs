//! Read access to the game state for code outside the mechanics layer (the views, the text client,
//! the evaluation kit) and for the mechanics' own readers of relations.
//!
//! The state is about to change shape (docs/design-v2-refactor.md, steps B and C): operatives,
//! squads, tiles and districts become entities in a store, and every relation that is stored twice
//! today (a squad's members and each operative's assignment; a district's tiles and each tile's
//! district) is kept once, in a container. Callers ask these queries instead of reading where things
//! are stored, so those steps only change the bodies here. Every iteration keeps today's order.
//!
//! Operatives and candidates are entities in the cycle's store since B2 (`Cycle::entities`, in
//! number order; the roster's hiring order is `Cycle::roster`, a candidate names its entity).
//!
//! Plain per-kind fields (`Tile::warden`, `Persona::stats`, `District::trust`, ...) are still
//! read through the structs these queries return; the relation fields (`State::garrison`,
//! `State::equipment`, `Tile::usage`, `Tile::frozen`,
//! `Tile::district`, `Tile::owned`, `District::tiles`) and the cycle's lists are not
//! (`tests/layers.rs` checks the clients and the evaluation kit).

use crate::data::defs::cat;
use crate::data::{balance, content, hooks, Row, Tag};
use crate::kernel::entity::{
    self, Container, ContainerId, Entity, EntityId, Place, Shape, Store, HIGH,
};
use crate::kernel::geom::{Cell, Grid};
use crate::mech::state::{Candidate, Cycle, District, Mark, Operative, Spot, Squad, State, Tile};
use crate::rules;
use serde::{Deserialize, Serialize};

/// Where an operative is posted. Serialized as the view's `assignment` (same shape as the saved
/// assignment: `{"t":"idle"}`, `{"t":"squad","squad":1}`, `{"t":"garrison","tile":7}`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Post {
    Idle,
    Squad {
        squad: u32,
    },
    Garrison {
        tile: Cell,
    },
    /// 装在另一名队员身上（在它的装备槽里），随它出征、守城。
    Fitted {
        host: u32,
    },
}

/// What stands on a tile.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Built<'a> {
    Empty,
    Housing,
    Facility(&'a str),
}

impl<'a> Built<'a> {
    /// A building by its definition id.
    fn of(def: &'a str) -> Self {
        let housing = content().def(def).is_some_and(|d| d.has_tag(cat::HOUSING));
        if housing {
            Built::Housing
        } else {
            Built::Facility(def)
        }
    }
    pub fn facility(self) -> Option<&'a str> {
        match self {
            Built::Facility(id) => Some(id),
            _ => None,
        }
    }
}

/// The bench: operatives on the roster who are in no squad and on no garrison.
pub const BENCH: ContainerId = ContainerId(0);
/// The candidate pool: people who have turned up and are not hired yet.
pub const POOL: ContainerId = ContainerId(1);
/// The stash: items nobody carries, in the order they came in (an item taken off someone goes
/// to the end).
pub const STASH: ContainerId = ContainerId(2);
/// The doctrine slots: doctrines held this cycle, in the order they were gained. They hang on the
/// faction once there is one (C4); doctrines are global today.
pub const SHELF: ContainerId = ContainerId(3);

/// The depot: buildings packed up off their tiles, in the order they went in. (The design's
/// stash holds both items and buildings; they are two containers here so the item list stays
/// exactly the items.)
pub const DEPOT: ContainerId = ContainerId(4);
/// The player's faction: it holds the doctrines and the territory.
/// This game's numbers for its own kinds of thing, each a band of the entity store
/// ([`entity::band`]; [`HIGH`] starts the last one). Board tiles are numbered
/// `TILE_BASE + board index`, so number order is board order.
pub const TILE_BASE: u32 = entity::band(1);
/// Districts are numbered `DISTRICT_BASE + district index`.
pub const DISTRICT_BASE: u32 = entity::band(2);
/// Factions are numbered from here (one today: the player's).
pub const FACTION_BASE: u32 = entity::band(2) + entity::band(1);

pub const FACTION: EntityId = EntityId(FACTION_BASE);
/// The territory: the faction's districts (each holds its tiles, role `ZONE`). Whether a tile is
/// ours is a mark on the tile (`Mark::OWNED`), not where it stands.
pub const LAND: ContainerId = ContainerId(5);
/// The faction's squads, in the order they were formed: the chain up from an operative in a
/// squad goes lineup → squad → here → the faction (`mech::carry`).
pub const SQUADS: ContainerId = ContainerId(6);
/// The map: the tiles in no district (headquarters, rifts, barrier…), in board order. The chain
/// up from a tile is tile → its district → the territory → the faction, or tile → here → the
/// faction.
pub const MAP: ContainerId = ContainerId(7);
/// Positions in a tile's building slots: the building in use, and one kept while the tile is
/// abandoned.
const IN_USE: u16 = 0;
const KEPT: u16 = 1;

/// What a container is for (`Container::role`): `Cycle::fits` decides by it.
pub mod role {
    pub const BENCH: u16 = 0;
    pub const POOL: u16 = 1;
    /// A squad's lineup.
    pub const LINEUP: u16 = 2;
    /// An operative's equipment slot.
    pub const GEAR: u16 = 3;
    pub const STASH: u16 = 4;
    pub const DOCTRINE: u16 = 5;
    /// A tile's building slots.
    pub const SITE: u16 = 6;
    /// A tile's garrison slot.
    pub const GUARD: u16 = 7;
    pub const DEPOT: u16 = 8;
    /// A faction's territory (its districts).
    pub const LAND: u16 = 9;
    /// A faction's squads.
    pub const SQUADS: u16 = 10;
    /// A district's tiles, in the order they joined.
    pub const ZONE: u16 = 11;
    /// The map's tiles in no district.
    pub const MAP: u16 = 12;
    /// 不在家的人和东西：出发去任务的、在信箱里等点收的（`mech::errand`，#257）。
    pub const ASIDE: u16 = MAP + 1;
}

/// A squad's lineup: two rows by three columns, numbered `column × 2 + row` (front 0, back 1).
/// As a grid (`kernel::geom::Grid`) the row is `x` and the column `y`, so its tile numbers are
/// the slot numbers. Members read in slot order are in lineup order.
pub const LINEUP: Grid = Grid { w: 2, h: 3 };

/// The lineup slot at `row`, `column` (none past the last column).
pub fn cell(row: Row, column: u16) -> Option<u16> {
    LINEUP.idx(row_index(row), column as i32).map(|c| c as u16)
}

/// The row and column of lineup slot `slot`.
pub fn row_column(slot: u16) -> (Row, u16) {
    let (x, y) = LINEUP.xy(slot as Cell);
    (if x == 0 { Row::Front } else { Row::Back }, y as u16)
}

/// Whether two lineup places touch (the battle's own rule, `battle::touching`).
pub use crate::mech::battle::touching;

/// The slot a newcomer of default row `row` takes among `taken` slots (its definition's row is
/// only this default; players move people anywhere after): in that row, the first free column
/// past everyone already there, so people stand in the order they joined; else the first free
/// column of that row; else of the other row. None when all six are taken.
pub fn default_slot(taken: &[u16], row: Row) -> Option<u16> {
    let other = match row {
        Row::Front => Row::Back,
        Row::Back => Row::Front,
    };
    let past = taken
        .iter()
        .map(|s| row_column(*s).1 + 1)
        .max()
        .unwrap_or(0);
    let free = |r: Row, from: u16| {
        (from..LINEUP.h as u16)
            .filter_map(move |c| cell(r, c))
            .find(|s| !taken.contains(s))
    };
    free(row, past)
        .or_else(|| free(row, 0))
        .or_else(|| free(other, 0))
}

/// The lineup `members` make out of `base`: whoever is in `base` keeps its slot, the others
/// (in `members` order) take default slots (`default_slot`, by `row_of`), and whoever is in
/// `base` but not in `members` is gone. In slot order; a member with no slot left is left out.
pub fn formation(base: &[Spot], members: &[u32], row_of: impl Fn(u32) -> Row) -> Vec<Spot> {
    let mut out: Vec<Spot> = base
        .iter()
        .filter(|s| members.contains(&s.op))
        .copied()
        .collect();
    for &m in members {
        if out.iter().any(|s| s.op == m) {
            continue;
        }
        let taken: Vec<u16> = out.iter().map(|s| s.slot).collect();
        if let Some(slot) = default_slot(&taken, row_of(m)) {
            out.push(Spot { op: m, slot });
        }
    }
    out.sort_by_key(|s| s.slot);
    out
}

/// `spots` with `op` moved to `slot`: whoever stood there takes `op`'s old slot (two people
/// change places). None when `op` is not in it or `slot` is past the lineup.
pub fn moved(spots: &[Spot], op: u32, slot: u16) -> Option<Vec<Spot>> {
    if slot as usize >= LINEUP.tiles() {
        return None;
    }
    let from = spots.iter().find(|s| s.op == op)?.slot;
    let mut out: Vec<Spot> = spots
        .iter()
        .map(|s| match s {
            s if s.op == op => Spot { op, slot },
            s if s.slot == slot => Spot {
                op: s.op,
                slot: from,
            },
            s => *s,
        })
        .collect();
    out.sort_by_key(|s| s.slot);
    Some(out)
}

fn row_index(row: Row) -> i32 {
    match row {
        Row::Front => 0,
        Row::Back => 1,
    }
}

/// A cycle's entity store as it starts: empty, with the bench and the candidate pool open.
pub fn fresh_store() -> Store<State> {
    let mut s = Store::default();
    assert_eq!(s.open(None, role::BENCH, Shape::Bag), BENCH);
    assert_eq!(s.open(None, role::POOL, Shape::Bag), POOL);
    assert_eq!(s.open(None, role::STASH, Shape::Rows(1)), STASH);
    assert_eq!(s.open(Some(FACTION), role::DOCTRINE, Shape::Rows(1)), SHELF);
    assert_eq!(s.open(None, role::DEPOT, Shape::Rows(1)), DEPOT);
    assert_eq!(s.open(Some(FACTION), role::LAND, Shape::Bag), LAND);
    assert_eq!(s.open(Some(FACTION), role::SQUADS, Shape::Bag), SQUADS);
    assert_eq!(s.open(Some(FACTION), role::MAP, Shape::Bag), MAP);
    s.insert(Entity::new(FACTION, hooks::KIND_FACTION, State::default()));
    s
}

/// A store with nothing but `doctrines` held (in that order): what the faction hands down when
/// a doctrine is measured with no game behind it (evalkit).
pub fn store_holding(doctrines: &[&str]) -> Store<State> {
    let mut s = fresh_store();
    for (k, d) in doctrines.iter().enumerate() {
        let id = EntityId(HIGH + k as u32);
        s.insert(Entity::new(id, *d, State::default()));
        s.place(
            id,
            Place {
                container: SHELF,
                slot: Some(k as u16),
            },
        );
    }
    s
}

/// Whether entity `id` may be put at `to` in this store: the position is free (`rules::place`),
/// nobody away has it kept for them ([`held_for`]) and the container takes that kind of thing
/// ([`takes`]).
fn fits_in(store: &Store<State>, id: EntityId, to: Place) -> bool {
    rules::place::fits(store, id, to, takes) && held_for(store, to).is_none_or(|h| h == id)
}

/// Who has position `to` kept for them while they are away (`State::home`): only a tile's
/// building slots keep places.
fn held_for(store: &Store<State>, to: Place) -> Option<EntityId> {
    if store.container(to.container)?.role != role::SITE {
        return None;
    }
    store
        .range(HIGH, u32::MAX)
        .find(|e| e.state.home == Some(to))
        .map(|e| e.id)
}

/// Whether entity `e` still belongs where it stands (its container would take it there now).
fn stands_where_it_is(store: &Store<State>, e: &Entity<State>) -> bool {
    e.at.and_then(|p| store.container(p.container))
        .is_none_or(|c| takes(store, e, c))
}

/// Why a change to what something carries does not go through (`Cycle::equip`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Refit {
    /// It does not fit that slot, or there is no such host or item.
    Refused,
    /// Taken off, the host could no longer stay where it stands (a lineup it marched into on
    /// what is being taken off).
    Strands,
}

/// Whether `item` fits a gear slot its owner's definition declares (`SlotDef::takes`), including
/// before the owner's slots are opened.
fn gear_fits(store: &Store<State>, item: &Entity<State>, owner: EntityId) -> bool {
    let c = content();
    let item = c.def(&item.def);
    let host = store.get(owner).and_then(|o| c.def(&o.def));
    item.zip(host)
        .is_some_and(|(item, host)| host.takes_gear(item))
}

/// What can fight and marches (its own category, or given it from below by what it carries:
/// `carry::admitted`) stands in a lineup or on a garrison.
fn marches(store: &Store<State>, e: &Entity<State>) -> bool {
    content().def(&e.def).is_some_and(|d| d.fighter.is_some())
        && crate::mech::carry::admitted(store, e.id, cat::MOBILE)
}

/// What each container role takes, by the interfaces the entity's definition declares: this
/// game's rule for `rules::place::fits`.
fn takes(store: &Store<State>, e: &Entity<State>, c: &Container) -> bool {
    let def = content().def(&e.def);
    // Something that can be fitted, of a category (its own, or given it from below: what is
    // given from above or beside never decides where it may go, `carry::admitted`).
    let fitting = |cat: &str| {
        def.is_some_and(|d| d.fitting.is_some()) && crate::mech::carry::admitted(store, e.id, cat)
    };
    let marches = || marches(store, e);
    match c.role {
        // The bench and the candidate pool take people.
        role::BENCH | role::POOL => e.state.persona.is_some(),
        // A squad's lineup takes what can fight and march.
        role::LINEUP => marches(),
        // An equipment slot takes what fits that slot on a host of its owner's category.
        role::GEAR => c.owner.is_some_and(|owner| gear_fits(store, e, owner)),
        // A territory takes districts; a district and the map take ground.
        role::LAND => e.state.district.is_some(),
        role::ZONE | role::MAP => e.state.ground.is_some(),
        // The faction's squads.
        role::SQUADS => e.state.squad.is_some(),
        role::STASH => fitting(cat::EQUIPMENT),
        role::DOCTRINE => fitting(cat::DOCTRINE),
        // A tile's building slots and the depot take what can be placed as a building.
        role::SITE | role::DEPOT => def
            .and_then(|d| d.placeable.as_ref())
            .is_some_and(|p| p.slot == cat::BUILDING),
        // A tile's garrison slot too.
        role::GUARD => marches(),
        // 出门在外、在信箱里的：人和随身的装备。
        role::ASIDE => e.state.persona.is_some() || fitting(cat::EQUIPMENT),
        _ => false,
    }
}

/// How far the content gives plot marks around (the largest `Space::Within` of a category tag
/// that names one; 0: nothing does).
fn given_reach() -> i32 {
    static R: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *R.get_or_init(|| {
        content()
            .defs
            .values()
            .flat_map(|d| &d.gives)
            .filter_map(|g| match (&g.give, &g.to) {
                (
                    crate::data::defs::Gift::Cat(name),
                    crate::data::defs::Toward::Space(crate::data::defs::Space::Within(n)),
                ) if content().plot_mark(name).is_some() => Some(*n as i32),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    })
}

/// The tags a plot carries for what it used to be: the origin tags of that building (none for
/// homes, which have none).
fn plot_tags(former: Option<&str>) -> Vec<String> {
    former
        .and_then(|f| content().def(f))
        .map(|d| d.origins.iter().map(|t| t.id().to_string()).collect())
        .unwrap_or_default()
}

impl Cycle {
    /// 这一局在家（`MapDef::home`，#263）：只增不减，没有收束、带走、离开。
    pub fn is_home(&self) -> bool {
        self.map
            .as_deref()
            .and_then(|m| content().map(m))
            .is_some_and(|m| m.home)
    }

    // ---- tiles ----

    /// The tile at board index `i` (panics off the board, or before a map is chosen).
    #[inline]
    pub fn tile(&self, i: Cell) -> &Tile {
        self.tile_opt(i)
            .unwrap_or_else(|| panic!("no tile {i} on this board"))
    }

    #[inline]
    pub fn tile_mut(&mut self, i: Cell) -> &mut Tile {
        self.entities
            .get_mut(EntityId(TILE_BASE + i as u32))
            .and_then(|e| e.state.ground.as_mut())
            .unwrap_or_else(|| panic!("no tile {i} on this board"))
    }

    pub fn tile_mut_opt(&mut self, i: Cell) -> Option<&mut Tile> {
        self.entities
            .get_mut(EntityId(TILE_BASE + i as u32))
            .and_then(|e| e.state.ground.as_mut())
    }

    /// The tile at board index `i`, if the board has one (none before a map is chosen).
    #[inline]
    pub fn tile_opt(&self, i: Cell) -> Option<&Tile> {
        self.entities
            .get(EntityId(TILE_BASE + i as u32))
            .and_then(|e| e.state.ground.as_ref())
    }

    /// How many tiles the board has (0 before a map is chosen).
    pub fn tile_count(&self) -> usize {
        self.entities.range(TILE_BASE, DISTRICT_BASE).count()
    }

    /// Every tile with its board index, in board order.
    pub fn tiles(&self) -> impl DoubleEndedIterator<Item = (Cell, &Tile)> + '_ {
        self.entities
            .range(TILE_BASE, DISTRICT_BASE)
            .filter_map(|e| Some(((e.id.0 - TILE_BASE) as Cell, e.state.ground.as_ref()?)))
    }

    pub fn tiles_mut(&mut self) -> impl DoubleEndedIterator<Item = (Cell, &mut Tile)> + '_ {
        self.entities
            .range_mut(TILE_BASE, DISTRICT_BASE)
            .filter_map(|e| Some(((e.id.0 - TILE_BASE) as Cell, e.state.ground.as_mut()?)))
    }

    /// Lay the board: one entity per tile, numbered by board index (replaces any earlier board).
    pub fn set_tiles(&mut self, tiles: Vec<Tile>, owned: &[Cell]) {
        let old: Vec<EntityId> = self
            .entities
            .range(TILE_BASE, DISTRICT_BASE)
            .map(|e| e.id)
            .collect();
        for id in old {
            self.entities.remove(id);
        }
        for (i, mut t) in tiles.into_iter().enumerate() {
            let id = EntityId(TILE_BASE + i as u32);
            t.site = self.entities.open(Some(id), role::SITE, Shape::Slots(2));
            t.guard = self.entities.open(Some(id), role::GUARD, Shape::Slots(1));
            let tags = plot_tags(t.former.as_deref());
            let mut e = Entity::new(
                id,
                hooks::KIND_TILE,
                State {
                    ground: Some(t),
                    ..Default::default()
                },
            );
            e.tags = tags;
            self.entities.insert(e);
            self.entities.place(
                id,
                Place {
                    container: MAP,
                    slot: None,
                },
            );
        }
        for &i in owned {
            self.annex(i);
        }
    }

    /// 曾经的用途: note what a plot used to be (a facility id or the homes, or nothing). The plot
    /// carries the origin tags of that building from then on (the tile entity's `tags`).
    pub fn set_former(&mut self, i: Cell, former: Option<&str>) {
        let id = EntityId(TILE_BASE + i as u32);
        let Some(e) = self.entities.get_mut(id) else {
            panic!("no tile {i} on this board")
        };
        e.tags = plot_tags(former);
        if let Some(t) = e.state.ground.as_mut() {
            t.former = former.map(str::to_string);
        }
    }

    /// The origin tags a plot carries (those of the building it used to be).
    pub fn plot_tags(&self, i: Cell) -> impl Iterator<Item = Tag> + '_ {
        self.entities
            .get(EntityId(TILE_BASE + i as u32))
            .into_iter()
            .flat_map(|e| e.tags.iter().filter_map(|t| Tag::named(t)))
    }

    /// The origin tags of the building in use on a tile (its definition's).
    pub fn building_tags(&self, i: Cell) -> &'static [Tag] {
        match self.in_site(i, IN_USE) {
            Some(e) => content()
                .def(self.def_of(e))
                .map_or(&[], |d| d.origins.as_slice()),
            None => &[],
        }
    }

    /// Owned: the tile carries the mark (`Mark::OWNED`).
    #[inline]
    pub fn is_owned(&self, i: Cell) -> bool {
        self.tile_opt(i).is_some_and(|t| t.marks.has(Mark::OWNED))
    }

    /// 一格的层级：固定地图的格子自带难度档（`Tile::level`），随机地图按到总部的环数
    /// （`pressure::depth` 读它）。
    pub fn depth(&self, tile: Cell) -> i32 {
        self.tile_opt(tile)
            .and_then(|t| t.level)
            .unwrap_or_else(|| crate::data::board::ring(tile))
    }

    /// 已占格子里最深的层级（没有占地是 0）。
    pub fn deepest_owned(&self) -> i32 {
        self.tiles()
            .filter(|(i, _)| self.is_owned(*i))
            .map(|(i, _)| self.depth(i))
            .max()
            .unwrap_or(0)
    }

    /// 这一局的价格曲线：固定地图自己的，或者 `balance.json` 的（`cost::of` 读它）。
    pub fn map_costs(&self) -> crate::data::maps::Costs {
        if let Some(c) = &self.costs {
            return c.clone();
        }
        self.map
            .as_deref()
            .and_then(|m| crate::data::content().map(m))
            .and_then(|m| m.costs.clone())
            .unwrap_or_else(|| crate::data::balance().costs.clone())
    }

    /// 仓库上限（#197）：`balance.json` 的 `storage_cap` 按已占最深的环乘价格曲线的
    /// `storage_ring_bp`（下标超出用最后一个，空表不乘）。
    pub fn storage_cap(&self) -> crate::data::Resources {
        let cap = &crate::data::balance().storage_cap;
        let table = self.map_costs().storage_ring_bp;
        let i = (self.deepest_owned().max(0) as usize).min(table.len().saturating_sub(1));
        match table.get(i) {
            Some(&bp) => cap.map(|v| v * bp / 10_000),
            None => cap.clone(),
        }
    }

    /// Take a tile into the territory.
    pub fn annex(&mut self, i: Cell) {
        self.tile_mut(i).marks.set(Mark::OWNED, true);
    }

    /// Let a tile go from the territory.
    pub fn cede(&mut self, i: Cell) {
        self.tile_mut(i).marks.set(Mark::OWNED, false);
        // A place kept on ground that is no longer ours is kept no more: what is away goes to
        // the depot when it stands down.
        if let Some(h) = self.held(i) {
            if let Some(e) = self.entities.get_mut(h) {
                e.state.home = None;
            }
        }
    }

    /// 范围光环: the plot marks given to tile `i` from around (`Space::Within`, a category tag that
    /// names a plot mark the content declares: `Content::plot_marks`), each with the tile of the
    /// building that gives it, nearest first, then in board order. Only buildings in use on tiles
    /// of ours not in alert give: built, it is there; pulled down or marched away, it is gone.
    pub fn given_marks(&self, i: Cell) -> Vec<(&'static str, Cell)> {
        let reach = given_reach();
        if reach == 0 {
            return Vec::new();
        }
        let mut out: Vec<(&'static str, Cell, i32)> = Vec::new();
        for (t, _) in self.tiles() {
            // 从建筑的外边缘量到这一格（空间模块；建筑现在都是一格大的地）。
            let d = crate::rules::lots::reach(
                crate::data::board::grid(),
                &crate::rules::lots::Lot::cell(t),
                i,
                crate::rules::lots::Metric::Manhattan,
            )
            .unwrap_or(i32::MAX);
            if d > reach || !self.is_owned(t) || self.is_alert(t) {
                continue;
            }
            let Some(def) = self.building_entity(t).and_then(|b| content().def(&b.def)) else {
                continue;
            };
            for g in &def.gives {
                if let (
                    crate::data::defs::Gift::Cat(name),
                    crate::data::defs::Toward::Space(crate::data::defs::Space::Within(n)),
                ) = (&g.give, &g.to)
                {
                    if d <= *n as i32 {
                        if let Some(m) = content().plot_mark(name) {
                            out.push((m.id.as_str(), t, d));
                        }
                    }
                }
            }
        }
        out.sort_by_key(|(_, t, d)| (*d, *t));
        out.into_iter().map(|(m, t, _)| (m, t)).collect()
    }

    /// Whether tile `i` carries the plot mark `name`: left on it (owned, fog: `Mark`) or given it
    /// from around ([`given_marks`](Self::given_marks)).
    pub fn has_mark(&self, i: Cell, name: &str) -> bool {
        match Mark::named(name) {
            Some(m) => self.tile(i).marks.has(m),
            None => self.given_marks(i).iter().any(|(x, _)| *x == name),
        }
    }

    /// Owned tiles in board order.
    pub fn owned_tiles(&self) -> impl Iterator<Item = Cell> + '_ {
        self.tiles()
            .filter(|(_, t)| t.marks.has(Mark::OWNED))
            .map(|(i, _)| i)
    }

    /// A tile and whether it is owned, in one lookup (panics off the board).
    #[inline]
    pub fn plot(&self, i: Cell) -> (&Tile, bool) {
        let t = self.tile(i);
        (t, t.marks.has(Mark::OWNED))
    }

    /// 告急: owned with no wardenship left.
    #[inline]
    pub fn is_alert(&self, i: Cell) -> bool {
        let (t, owned) = self.plot(i);
        owned && t.warden <= 0
    }

    /// Could be claimed now (wardenship full, not yet owned).
    pub fn is_claimable(&self, i: Cell) -> bool {
        let (t, owned) = self.plot(i);
        !owned && t.claimable_kind() && t.warden >= balance().warden_max
    }

    /// The building on a tile.
    #[inline]
    pub fn building(&self, i: Cell) -> Built<'_> {
        match self.in_site(i, IN_USE) {
            Some(e) => Built::of(self.def_of(e)),
            None => Built::Empty,
        }
    }

    /// The building in use on tile `i`, as an entity (with its fighter state, when it can fight).
    pub fn building_entity(&self, i: Cell) -> Option<&Operative> {
        self.entities.get(self.in_site(i, IN_USE)?)
    }

    /// What has tile `i`'s building place kept for it while it is away in a squad (`State::home`):
    /// nothing else goes there meanwhile.
    pub fn held(&self, i: Cell) -> Option<EntityId> {
        held_for(&self.entities, self.site_place(i))
    }

    /// The tile a container hangs on (its building slots, its garrison slot), if it is a tile's.
    pub fn tile_of(&self, c: ContainerId) -> Option<Cell> {
        let owner = self.entities.container(c)?.owner?;
        self.entities.get(owner)?.state.ground.as_ref()?;
        Some((owner.0 - TILE_BASE) as Cell)
    }

    /// Tile `i`'s place for the building in use.
    fn site_place(&self, i: Cell) -> Place {
        Place {
            container: self.tile(i).site,
            slot: Some(IN_USE),
        }
    }

    /// The building entity at position `k` of a tile's building slots.
    #[inline]
    fn in_site(&self, i: Cell, k: u16) -> Option<EntityId> {
        self.entities.in_slot(self.tile(i).site, k)
    }

    /// Put up a new building of definition `def` on a tile, in place of the one in use.
    pub fn build(&mut self, i: Cell, def: &str) {
        self.raze(i);
        let id = self.instance(def);
        let to = Place {
            container: self.tile(i).site,
            slot: Some(IN_USE),
        };
        debug_assert!(self.fits(id, to), "{def} is not a building");
        self.entities.place(id, to);
    }

    /// Pull down the building in use on a tile, if any.
    pub fn raze(&mut self, i: Cell) {
        if let Some(old) = self.in_site(i, IN_USE) {
            self.entities.remove(old);
        }
    }

    /// An abandoned tile keeps its building, out of use.
    pub fn mothball(&mut self, i: Cell) {
        if let Some(b) = self.in_site(i, IN_USE) {
            let to = Place {
                container: self.tile(i).site,
                slot: Some(KEPT),
            };
            self.entities.place(b, to);
        }
    }

    /// A retaken tile's kept building goes back into use; false when it kept none.
    pub fn reopen(&mut self, i: Cell) -> bool {
        let Some(b) = self.in_site(i, KEPT) else {
            return false;
        };
        self.raze(i);
        let to = Place {
            container: self.tile(i).site,
            slot: Some(IN_USE),
        };
        self.entities.place(b, to);
        true
    }

    /// Take the building in use off a tile and put it in the depot; the entity, if there was one.
    pub fn pack_up(&mut self, i: Cell) -> Option<EntityId> {
        let b = self.in_site(i, IN_USE)?;
        self.append(DEPOT, b);
        Some(b)
    }

    /// Set a building from the depot down on a tile; false (nothing moves) when it does not fit
    /// or the tile has a building in use.
    pub fn set_down(&mut self, b: EntityId, i: Cell) -> bool {
        let to = Place {
            container: self.tile(i).site,
            slot: Some(IN_USE),
        };
        self.place(b, to)
    }

    /// The buildings in use on two tiles change places.
    pub fn swap_buildings(&mut self, a: Cell, b: Cell) {
        let (x, y) = (self.in_site(a, IN_USE), self.in_site(b, IN_USE));
        let site = |cy: &Self, i: Cell| Place {
            container: cy.tile(i).site,
            slot: Some(IN_USE),
        };
        if let Some(x) = x {
            self.append(DEPOT, x);
        }
        if let Some(y) = y {
            let to = site(self, a);
            self.entities.place(y, to);
        }
        if let Some(x) = x {
            let to = site(self, b);
            self.entities.place(x, to);
        }
    }

    /// The level of the building in use on a tile (1 = as built; 0 when there is none).
    pub fn building_level(&self, i: Cell) -> i32 {
        self.in_site(i, IN_USE)
            .and_then(|e| self.entities.get(e))
            .map_or(0, |e| 1 + e.state.grade as i32)
    }

    /// The building in use on a tile gains a level.
    pub fn raise_building(&mut self, i: Cell) {
        if let Some(e) = self
            .in_site(i, IN_USE)
            .and_then(|e| self.entities.get_mut(e))
        {
            e.state.grade += 1;
        }
    }

    /// Whether the building in use on a tile carries a 钉子 (自动摆放 leaves it alone).
    pub fn building_pinned(&self, i: Cell) -> bool {
        self.in_site(i, IN_USE)
            .and_then(|e| self.entities.get(e))
            .is_some_and(|e| e.state.pinned)
    }

    /// Put a 钉子 on the building in use on a tile, or take it off; false when there is none.
    pub fn pin_building(&mut self, i: Cell, on: bool) -> bool {
        match self
            .in_site(i, IN_USE)
            .and_then(|e| self.entities.get_mut(e))
        {
            Some(e) => {
                e.state.pinned = on;
                true
            }
            None => false,
        }
    }

    /// A new building of this kind straight into the depot (a scripted gift).
    pub fn into_depot(&mut self, def: &str) {
        let id = self.instance(def);
        self.append(DEPOT, id);
    }

    /// Levels above the first over every building in use on our ground.
    pub fn building_grades(&self) -> i32 {
        self.owned_tiles()
            .map(|t| (self.building_level(t) - 1).max(0))
            .sum()
    }

    /// Buildings packed up in the depot (by definition id), in the order they went in.
    pub fn depot(&self) -> impl Iterator<Item = (EntityId, &str)> + '_ {
        self.entities
            .within(DEPOT)
            .map(|(_, e)| (e, self.def_of(e)))
    }

    /// The facility on a tile, if it has one.
    pub fn facility_on(&self, i: Cell) -> Option<&str> {
        self.building(i).facility()
    }

    pub fn is_housing(&self, i: Cell) -> bool {
        self.building(i) == Built::Housing
    }

    /// What an abandoned tile keeps for when it is retaken (`Some(Built::Empty)` when it had no
    /// building; `None` when nothing is kept).
    pub fn frozen(&self, i: Cell) -> Option<Built<'_>> {
        self.in_site(i, KEPT).map(|e| Built::of(self.def_of(e)))
    }

    /// The district a tile is in: the owner of the district container it stands in.
    pub fn district_of(&self, i: Cell) -> Option<u16> {
        let at = self.entities.get(EntityId(TILE_BASE + i as u32))?.at?;
        let c = self.entities.container(at.container)?;
        if c.role != role::ZONE {
            return None;
        }
        Some((c.owner?.0 - DISTRICT_BASE) as u16)
    }

    // ---- districts ----

    /// Every district, in id order.
    pub fn districts(&self) -> impl DoubleEndedIterator<Item = &District> + '_ {
        self.entities
            .range(DISTRICT_BASE, FACTION_BASE)
            .filter_map(|e| e.state.district.as_deref())
    }

    pub fn districts_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut District> + '_ {
        self.entities
            .range_mut(DISTRICT_BASE, FACTION_BASE)
            .filter_map(|e| e.state.district.as_deref_mut())
    }

    pub fn district_count(&self) -> usize {
        self.entities.range(DISTRICT_BASE, FACTION_BASE).count()
    }

    #[inline]
    pub fn district(&self, d: u16) -> &District {
        self.district_opt(d)
            .unwrap_or_else(|| panic!("no district {d}"))
    }

    #[inline]
    pub fn district_opt(&self, d: u16) -> Option<&District> {
        self.entities
            .get(EntityId(DISTRICT_BASE + d as u32))
            .and_then(|e| e.state.district.as_deref())
    }

    pub fn district_mut(&mut self, d: u16) -> &mut District {
        self.district_mut_opt(d)
            .unwrap_or_else(|| panic!("no district {d}"))
    }

    pub fn district_mut_opt(&mut self, d: u16) -> Option<&mut District> {
        self.entities
            .get_mut(EntityId(DISTRICT_BASE + d as u32))
            .and_then(|e| e.state.district.as_deref_mut())
    }

    /// A district's tiles, in the district's order (the order map generation gave them, then the
    /// order they joined in: `move_tile`, `join_tile`).
    pub fn district_tiles(&self, d: u16) -> impl Iterator<Item = Cell> + '_ {
        self.district_opt(d)
            .into_iter()
            .flat_map(|x| self.entities.within(x.zone))
            .map(|(_, e)| (e.0 - TILE_BASE) as Cell)
    }

    /// 重划: tile `i` leaves its district for district `to`, where it comes last.
    pub fn move_tile(&mut self, i: Cell, to: u16) {
        let zone = self.district(to).zone;
        self.append(zone, EntityId(TILE_BASE + i as u32));
    }

    /// A tile that opens on a fixed map joins its district, in board order among the district's
    /// tiles (a later chapter's plot). Nothing changes when it is in it already.
    pub fn join_tile(&mut self, i: Cell, d: u16) {
        let mut tiles: Vec<Cell> = self.district_tiles(d).collect();
        if tiles.contains(&i) {
            return;
        }
        tiles.push(i);
        tiles.sort_unstable();
        self.zone(d, &tiles);
    }

    /// Stand `tiles` in district `d`'s container in that order (out of wherever they were).
    fn zone(&mut self, d: u16, tiles: &[Cell]) {
        let zone = self.district(d).zone;
        for t in tiles {
            self.entities.take(EntityId(TILE_BASE + *t as u32));
        }
        for (k, t) in tiles.iter().enumerate() {
            let to = Place {
                container: zone,
                slot: Some(k as u16),
            };
            let placed = self.place(EntityId(TILE_BASE + *t as u32), to);
            debug_assert!(placed, "a tile goes in a district");
        }
    }

    /// Found the districts: one entity each, numbered by district index, in the territory, each
    /// with its tiles (`zones[k]`, in that order) in its container (replaces earlier ones; their
    /// tiles go back to the map first).
    pub fn set_districts(&mut self, districts: Vec<District>, zones: &[Vec<Cell>]) {
        let old: Vec<EntityId> = self
            .entities
            .range(DISTRICT_BASE, FACTION_BASE)
            .map(|e| e.id)
            .collect();
        for (i, _) in self
            .tiles()
            .map(|(i, t)| (i, t.terrain))
            .collect::<Vec<_>>()
        {
            if self.district_of(i).is_some() {
                let to = Place {
                    container: MAP,
                    slot: None,
                };
                self.entities.place(EntityId(TILE_BASE + i as u32), to);
            }
        }
        for id in old {
            self.entities.remove(id);
        }
        for (i, mut d) in districts.into_iter().enumerate() {
            let id = EntityId(DISTRICT_BASE + i as u32);
            d.zone = self.entities.open(Some(id), role::ZONE, Shape::Rows(1));
            self.entities.insert(Entity::new(
                id,
                hooks::KIND_DISTRICT,
                State {
                    district: Some(Box::new(d)),
                    ..Default::default()
                },
            ));
            let placed = self.place(
                id,
                Place {
                    container: LAND,
                    slot: None,
                },
            );
            debug_assert!(placed, "a district goes in the territory");
            if let Some(tiles) = zones.get(i) {
                self.zone(i as u16, tiles);
            }
        }
    }

    // ---- operatives ----

    /// The roster, in hiring order.
    pub fn operatives(&self) -> impl Iterator<Item = &Operative> + '_ {
        self.roster.iter().filter_map(|id| self.entities.get(*id))
    }

    /// An operative on the roster (a candidate's entity is not one).
    pub fn operative(&self, id: u32) -> Option<&Operative> {
        let id = EntityId(id);
        if self.roster.contains(&id) {
            self.entities.get(id)
        } else {
            None
        }
    }

    /// Something of ours that can fight (docs/design-v2-tag-flow-impl.md 5a): an entity with a
    /// fighter block that is on the roster, or stands in a lineup, a garrison slot or a gear slot.
    /// Its wounds, its trips and its heals go by this, whatever it is.
    pub fn fighter(&self, id: u32) -> Option<&Operative> {
        let e = self.entities.get(EntityId(id))?;
        e.state.fighter.as_ref()?;
        (self.roster.contains(&e.id) || self.fielded(e)).then_some(e)
    }

    pub fn fighter_mut(&mut self, id: u32) -> Option<&mut Operative> {
        self.fighter(id)?;
        self.entities.get_mut(EntityId(id))
    }

    /// Whether `e` stands where something of ours that can fight stands: a lineup, a garrison
    /// slot, a gear slot, or the building place of a tile of ours.
    fn fielded(&self, e: &Operative) -> bool {
        e.at.and_then(|p| self.entities.container(p.container))
            .is_some_and(|c| match c.role {
                role::LINEUP | role::GUARD | role::GEAR => true,
                role::SITE => c.owner.is_some_and(|t| {
                    self.is_owned((t.0 - TILE_BASE) as Cell)
                        && e.at.and_then(|p| p.slot) == Some(IN_USE)
                }),
                _ => false,
            })
    }

    /// Whether a squad's lineup would take `e` (it can fight and marches: [`takes`]).
    pub fn marches(&self, e: &Operative) -> bool {
        marches(&self.entities, e)
    }

    /// Whether `id` is ours: on the roster, or somewhere the chain of containers up from it reaches
    /// the faction (a squad, a tile of ours, a gear slot on either) without passing a tile that is
    /// not ours.
    pub fn ours(&self, id: u32) -> bool {
        let id = EntityId(id);
        if self.roster.contains(&id) {
            return true;
        }
        for (e, _) in rules::place::up(&self.entities, id, None) {
            if self.roster.contains(&e) || e == FACTION {
                return true;
            }
            let ground = self.entities.get(e).and_then(|x| x.state.ground.as_ref());
            if ground.is_some_and(|t| !t.marks.has(Mark::OWNED)) {
                return false;
            }
        }
        false
    }

    /// Everything of ours that can fight: the roster in hiring order, then whatever else stands in
    /// a squad's lineup, squad by squad.
    pub fn fighters(&self) -> impl Iterator<Item = &Operative> + '_ {
        let others = self.squads().flat_map(move |s| {
            self.entities
                .within(s.lineup)
                .filter(move |(_, e)| !self.roster.contains(e))
                .filter_map(move |(_, e)| self.fighter(e.0))
        });
        self.operatives()
            .filter(|o| o.state.fighter.is_some())
            .chain(others)
    }

    /// The ids of [`fighters`](Self::fighters) (a copy, for loops that change them).
    pub fn fighter_ids(&self) -> Vec<u32> {
        self.fighters().map(|e| e.id.0).collect()
    }

    /// What fights in a squad's lineup, in lineup order.
    pub fn squad_fighters(&self, squad: u32) -> impl Iterator<Item = &Operative> + '_ {
        self.members(squad).filter_map(|id| self.fighter(id))
    }

    pub fn operative_mut(&mut self, id: u32) -> Option<&mut Operative> {
        let id = EntityId(id);
        if self.roster.contains(&id) {
            self.entities.get_mut(id)
        } else {
            None
        }
    }

    /// The roster's operative ids, in hiring order (a copy, for loops that change operatives).
    pub fn roster_ids(&self) -> Vec<u32> {
        self.roster.iter().map(|id| id.0).collect()
    }

    pub fn roster_size(&self) -> usize {
        self.roster.len()
    }

    /// Where an operative is posted (a candidate or a special not on the roster reads `Idle`).
    pub fn post(&self, op: &Operative) -> Post {
        if let Some(tile) = self.guarding(op) {
            Post::Garrison { tile }
        } else if let Some(squad) = self.squad_of(op) {
            Post::Squad { squad }
        } else if let Some(host) = self.host_of(op) {
            Post::Fitted { host }
        } else {
            Post::Idle
        }
    }

    /// The operative whose gear slot `op` rides in, if it rides in one.
    pub fn host_of(&self, op: &Operative) -> Option<u32> {
        let c = self.entities.container(op.at?.container)?;
        if c.role != role::GEAR {
            return None;
        }
        self.fighter(c.owner?.0).map(|h| h.id.0)
    }

    /// `op` and whatever fights riding on it, level by level.
    pub fn carried_ops(&self, op: &Operative) -> Vec<u32> {
        let mut out = vec![op.id.0];
        for r in self.riders(op) {
            if let Some(o) = self.fighter(r) {
                out.extend(self.carried_ops(o));
            }
        }
        out
    }

    /// What fights riding in `op`'s gear slots, slot by slot (not what rides in theirs).
    pub fn riders(&self, op: &Operative) -> Vec<u32> {
        let Some(gear) = op.state.gear else {
            return vec![];
        };
        self.entities
            .within(gear)
            .filter_map(|(_, e)| self.fighter(e.0).map(|o| o.id.0))
            .collect()
    }

    /// Whether something of definition `def` is fitted in the gear slot of something of ours (a
    /// person, or a building on our ground or in a squad); in the stash it is not.
    pub fn fitted(&self, def: &str) -> bool {
        self.entities.iter().any(|e| {
            let Some(at) = e.at else { return false };
            self.def_of(e.id) == def
                && rules::place::up(&self.entities, e.id, Some(1))
                    .first()
                    .and_then(|(h, _)| self.entities.get(*h))
                    .is_some_and(|h| h.state.gear == Some(at.container) && self.ours(h.id.0))
        })
    }

    /// The equipment an operative carries (by item id).
    pub fn equipment(&self, op: &Operative) -> Option<&str> {
        self.worn(op).map(|id| self.def_of(id))
    }

    /// Operatives neither in a squad nor on a garrison, in roster order.
    pub fn idle_operatives(&self) -> impl Iterator<Item = &Operative> + '_ {
        self.operatives()
            .filter(|o| o.at.is_some_and(|p| p.container == BENCH))
    }

    /// The operative garrisoned on `tile` (the first in roster order).
    pub fn garrison_on(&self, tile: Cell) -> Option<u32> {
        self.entities
            .within(self.tile_opt(tile)?.guard)
            .next()
            .map(|(_, e)| e.0)
    }

    /// Every garrisoned operative with its tile, in roster order.
    pub fn garrisons(&self) -> impl Iterator<Item = (&Operative, Cell)> + '_ {
        self.operatives()
            .filter_map(|o| self.guarding(o).map(|tile| (o, tile)))
    }

    // ---- squads ----

    /// The squads' entities, in the order they were formed (which is id order): what is in the
    /// faction's squad container.
    fn squad_entities(&self) -> impl DoubleEndedIterator<Item = EntityId> + ExactSizeIterator + '_ {
        self.entities.within(SQUADS).map(|(_, e)| e)
    }

    /// Every squad, in the order they were formed (which is id order).
    pub fn squads(&self) -> impl DoubleEndedIterator<Item = &Squad> + '_ {
        self.squad_entities()
            .filter_map(|id| self.entities.get(id)?.state.squad.as_deref())
    }

    /// The entity a squad is (what it carries from elsewhere is asked of it: `received`).
    pub fn squad_entity(&self, id: u32) -> Option<EntityId> {
        self.squad_entities().find(|e| {
            self.entities
                .get(*e)
                .and_then(|x| x.state.squad.as_deref())
                .is_some_and(|s| s.id == id)
        })
    }

    pub fn squad(&self, id: u32) -> Option<&Squad> {
        self.squads().find(|s| s.id == id)
    }

    pub fn squad_mut(&mut self, id: u32) -> Option<&mut Squad> {
        let e = self.squad_entities().find(|e| {
            self.entities
                .get(*e)
                .and_then(|x| x.state.squad.as_deref())
                .map(|s| s.id)
                == Some(id)
        })?;
        self.entities.get_mut(e)?.state.squad.as_deref_mut()
    }

    /// The `i`-th squad in order (panics past the end).
    pub fn squad_at(&self, i: usize) -> &Squad {
        self.entities
            .get(self.squad_entities().nth(i).expect("a squad"))
            .and_then(|e| e.state.squad.as_deref())
            .expect("a squad entity")
    }

    pub fn squad_at_mut(&mut self, i: usize) -> &mut Squad {
        let id = self.squad_entities().nth(i).expect("a squad");
        self.entities
            .get_mut(id)
            .and_then(|e| e.state.squad.as_deref_mut())
            .expect("a squad entity")
    }

    /// Every squad, mutably, in order (squads are numbered in the order they were formed).
    pub fn squads_mut(&mut self) -> impl Iterator<Item = &mut Squad> + '_ {
        self.entities
            .range_mut(HIGH, u32::MAX)
            .filter_map(|e| e.state.squad.as_deref_mut())
    }

    /// The squads' ids, in order (a copy, for loops that change squads).
    pub fn squad_ids(&self) -> Vec<u32> {
        self.squads().map(|s| s.id).collect()
    }

    pub fn squad_count(&self) -> usize {
        self.squad_entities().len()
    }

    /// Form a squad: a new entity, last in order, with an empty lineup.
    pub fn add_squad(&mut self, mut squad: Squad) {
        let id = self.entities.alloc_high();
        squad.lineup =
            self.entities
                .open(Some(id), role::LINEUP, Shape::Slots(LINEUP.tiles() as u16));
        self.entities.insert(Entity::new(
            id,
            hooks::KIND_SQUAD,
            State {
                squad: Some(Box::new(squad)),
                ..Default::default()
            },
        ));
        let placed = self.place(
            id,
            Place {
                container: SQUADS,
                slot: None,
            },
        );
        debug_assert!(placed, "a squad goes in the faction's squads");
    }

    /// Replace every squad with `squads`, in that order.
    pub fn set_squads(&mut self, squads: Vec<Squad>) {
        let old: Vec<EntityId> = self.squad_entities().collect();
        for id in old {
            self.entities.remove(id);
        }
        for s in squads {
            self.add_squad(s);
        }
    }

    /// What entity `id` carries from elsewhere, with where each comes from (`mech::carry`).
    pub fn received(&self, id: EntityId) -> Vec<crate::mech::carry::Carried<'static>> {
        crate::mech::carry::received(&self.entities, id)
    }

    /// A squad's members with the slots they stand in, in slot order.
    pub fn spots(&self, squad: u32) -> Vec<Spot> {
        self.squad(squad)
            .into_iter()
            .flat_map(|s| self.entities.within(s.lineup))
            .map(|(slot, e)| Spot {
                op: e.0,
                slot: slot.unwrap_or(0),
            })
            .collect()
    }

    /// The row an operative (or candidate) stands in by default: its definition's
    /// (`FighterDef::row`).
    pub fn default_row(&self, op: u32) -> Row {
        self.entities
            .get(EntityId(op))
            .and_then(|o| content().def(&o.def))
            .and_then(|d| d.fighter.as_ref())
            .map_or(Row::Front, |f| f.row)
    }

    /// Stand a squad as `spots` say: whoever is in it and not in `spots` stands down
    /// ([`stand_down`](Self::stand_down)); each one in `spots` stands in its slot. One that does
    /// not fit stays where it stood down to. Something that comes out of a tile's building place
    /// keeps that place (`State::home`).
    pub fn set_formation(&mut self, squad: u32, spots: &[Spot]) {
        let Some(lineup) = self.squad(squad).map(|s| s.lineup) else {
            return;
        };
        for s in self.spots(squad) {
            self.stand_down(s.op);
        }
        for s in spots {
            self.stand_down(s.op);
        }
        for s in spots {
            let to = Place {
                container: lineup,
                slot: Some(s.slot),
            };
            let id = EntityId(s.op);
            let from = self.entities.get(id).and_then(|e| e.at);
            if self.place(id, to) {
                let kept = from.filter(|p| {
                    self.entities
                        .container(p.container)
                        .is_some_and(|c| c.role == role::SITE)
                });
                if kept.is_some() {
                    self.entities.get_mut(id).unwrap().state.home = kept;
                }
            }
        }
    }

    /// Out of any squad or garrison: a person to the bench; anything else that stands in a lineup
    /// back to the place kept for it (`State::home`), or to the depot when that place is gone (the
    /// ground is no longer ours) or no longer takes it.
    pub fn stand_down(&mut self, id: u32) {
        if self.operative(id).is_some() {
            self.bench(id);
            return;
        }
        let eid = EntityId(id);
        let Some(e) = self.entities.get(eid) else {
            return;
        };
        let in_lineup =
            e.at.and_then(|p| self.entities.container(p.container))
                .is_some_and(|c| c.role == role::LINEUP);
        if !in_lineup {
            return;
        }
        if let Some(h) = e.state.home {
            if self.place(eid, h) {
                self.entities.get_mut(eid).unwrap().state.home = None;
                return;
            }
        }
        self.entities.get_mut(eid).unwrap().state.home = None;
        if self
            .entities
            .get(eid)
            .and_then(|e| content().def(&e.def))
            .is_some_and(|d| d.placeable.is_some())
        {
            self.append(DEPOT, eid);
        }
    }

    /// A squad's members in lineup order (empty for an unknown squad).
    pub fn members(&self, squad: u32) -> impl Iterator<Item = u32> + '_ {
        self.squad(squad)
            .into_iter()
            .flat_map(|s| self.entities.within(s.lineup).map(|(_, e)| e.0))
    }

    /// A squad's members on the roster, in lineup order.
    pub fn member_ops(&self, squad: u32) -> impl Iterator<Item = &Operative> + '_ {
        self.members(squad).filter_map(|id| self.operative(id))
    }

    pub fn squad_size(&self, squad: u32) -> usize {
        self.squad(squad)
            .map_or(0, |s| self.entities.within(s.lineup).len())
    }

    /// Squads with at least one member, in id order.
    pub fn manned_squads(&self) -> impl Iterator<Item = &Squad> + '_ {
        self.squads()
            .filter(|s| self.entities.within(s.lineup).len() > 0)
    }

    // ---- places: who is in which container ----

    /// The tile an operative is garrisoned on: the tile whose garrison slot it is in.
    pub fn guarding(&self, op: &Operative) -> Option<Cell> {
        let c = self.entities.container(op.at?.container)?;
        if c.role != role::GUARD {
            return None;
        }
        Some((c.owner?.0 - TILE_BASE) as Cell)
    }

    /// The squad an operative is in.
    pub fn squad_of(&self, op: &Operative) -> Option<u32> {
        let c = self.entities.container(op.at?.container)?;
        if c.role != role::LINEUP {
            return None;
        }
        Some(self.entities.get(c.owner?)?.state.squad.as_deref()?.id)
    }

    /// The lineup slot an operative stands in (`column × 2 + row`), none outside a squad.
    pub fn cell(&self, op: &Operative) -> Option<u16> {
        let at = op.at?;
        (self.entities.container(at.container)?.role == role::LINEUP).then_some(at.slot?)
    }

    /// The row an operative stands in: read from its place in the lineup, none outside a squad.
    pub fn row(&self, op: &Operative) -> Option<Row> {
        self.cell(op).map(|s| row_column(s).0)
    }

    /// The column an operative stands in, none outside a squad.
    pub fn column(&self, op: &Operative) -> Option<u16> {
        self.cell(op).map(|s| row_column(s).1)
    }

    /// Whether two operatives stand in the same squad's lineup in places that touch.
    pub fn adjacent(&self, a: &Operative, b: &Operative) -> bool {
        self.same_lineup(a, b)
            && match (self.cell(a), self.cell(b)) {
                (Some(x), Some(y)) => touching(row_column(x), row_column(y)),
                _ => false,
            }
    }

    /// Whether two operatives (not the same one) stand one behind the other in a squad's lineup.
    pub fn same_column(&self, a: &Operative, b: &Operative) -> bool {
        a.id != b.id
            && self.same_lineup(a, b)
            && self.column(a).is_some()
            && self.column(a) == self.column(b)
    }

    fn same_lineup(&self, a: &Operative, b: &Operative) -> bool {
        matches!((a.at, b.at), (Some(x), Some(y)) if x.container == y.container)
    }

    /// Whether entity `id` may be put at `to`: the container takes that kind of thing (by the
    /// interfaces its definition declares) and the position is free (`rules::place`).
    pub fn fits(&self, id: EntityId, to: Place) -> bool {
        fits_in(&self.entities, id, to)
    }

    /// Put entity `id` at `to`, taking it out of wherever it was; false (and nothing moves) when
    /// it does not fit.
    pub fn place(&mut self, id: EntityId, to: Place) -> bool {
        rules::place::place(&mut self.entities, id, to, fits_in)
    }

    /// Exchange the places of `a` and `b`; only when each fits where the other is.
    pub fn swap(&mut self, a: EntityId, b: EntityId) -> bool {
        rules::place::swap(&mut self.entities, a, b, fits_in)
    }

    /// Send an operative to the bench: out of its squad, off its garrison.
    pub fn bench(&mut self, op: u32) {
        if self.operative(op).is_none() {
            return;
        }
        self.entities.place(
            EntityId(op),
            Place {
                container: BENCH,
                slot: None,
            },
        );
    }

    /// 仓库里的东西，按仓库里的顺序。
    pub fn stash_ids(&self) -> Vec<EntityId> {
        self.entities.within(STASH).map(|(_, e)| e).collect()
    }

    /// 把这些人（花名册上的编号）和东西（仓库里的实体）放到一边：新开一个“不在家”的容器
    /// （`role::ASIDE`），人从花名册上拿掉（家里的规则就看不见他们了），东西出仓库。返回那个
    /// 容器和按花名册顺序排好的人。
    pub fn set_aside(
        &mut self,
        people: &[u32],
        items: &[EntityId],
    ) -> (ContainerId, Vec<EntityId>) {
        let c = self.entities.open(None, role::ASIDE, Shape::Bag);
        let party: Vec<EntityId> = self
            .roster
            .iter()
            .copied()
            .filter(|id| people.contains(&id.0))
            .collect();
        self.roster.retain(|id| !party.contains(id));
        for id in party.iter().chain(items) {
            let placed = self.place(
                *id,
                Place {
                    container: c,
                    slot: None,
                },
            );
            debug_assert!(placed, "people and equipment fit aside");
        }
        (c, party)
    }

    /// 放在一边的容器 `c` 里：`people` 里还在的人（按它的顺序），和其余东西的定义 id。
    pub fn aside(&self, c: ContainerId, people: &[EntityId]) -> (Vec<&Operative>, Vec<&str>) {
        let inside: Vec<EntityId> = self.entities.within(c).map(|(_, e)| e).collect();
        let ops = people
            .iter()
            .filter(|id| inside.contains(id))
            .filter_map(|id| self.entities.get(*id))
            .collect();
        let things = inside
            .iter()
            .filter(|id| !people.contains(id))
            .filter_map(|id| self.entities.get(*id))
            .map(|e| e.def.as_str())
            .collect();
        (ops, things)
    }

    /// 放在一边（容器 `c`）的人 `id` 在外面打了一仗：留下 `damage` 的伤，`down` 是倒下了（起身
    /// 计时等回家点收才开始，`Fighter::up_at` 留 0）。
    pub fn hurt_aside(&mut self, c: ContainerId, id: EntityId, damage: i32, down: bool) {
        if !self.entities.within(c).any(|(_, e)| e == id) {
            return;
        }
        let Some(f) = self
            .entities
            .get_mut(id)
            .and_then(|e| e.state.fighter.as_mut())
        else {
            return;
        };
        f.damage = damage;
        f.down = down;
        f.up_at = 0;
        if down {
            f.tags.clear();
        }
    }

    /// 在外面救出来的人：直接放进放在一边的容器 `c`，跟着这一趟回家。
    pub fn rescue_into(&mut self, c: ContainerId, mut op: Operative) {
        op.at = Some(Place {
            container: c,
            slot: None,
        });
        self.entities.insert(op);
    }

    /// 把放在一边的人和东西接回家：人按 `people` 的顺序回到花名册末尾、坐板凳，东西进仓库。
    pub fn bring_home(&mut self, c: ContainerId, people: &[EntityId]) {
        let inside: Vec<EntityId> = self.entities.within(c).map(|(_, e)| e).collect();
        for id in people.iter().filter(|id| inside.contains(id)) {
            self.roster.push(*id);
            self.bench(id.0);
        }
        for id in inside.into_iter().filter(|id| !people.contains(id)) {
            self.append(STASH, id);
        }
    }

    /// Add an operative to a squad's lineup in its default slot (`default_slot`); nobody already
    /// there moves. One that finds no slot left stays on the bench.
    pub fn enlist(&mut self, squad: u32, op: u32) {
        self.bench(op);
        if self.operative(op).is_none() || self.squad(squad).is_none() {
            return;
        }
        let base = self.spots(squad);
        let mut members: Vec<u32> = base.iter().map(|s| s.op).collect();
        members.push(op);
        let spots = formation(&base, &members, |m| self.default_row(m));
        self.set_formation(squad, &spots);
    }

    /// Garrison an operative on a tile: into the tile's garrison slot, off the bench and out of
    /// any squad. Whoever held the slot is the caller's to send away first.
    pub fn post_garrison(&mut self, op: u32, tile: Cell) {
        if self.operative(op).is_none() {
            return;
        }
        let to = Place {
            container: self.tile(tile).guard,
            slot: Some(0),
        };
        let placed = self.place(EntityId(op), to);
        debug_assert!(placed, "an operative fits a garrison slot");
    }

    /// Start a cycle's roster: `ops` in hiring order, those in `first` in squad `squad` (in that
    /// order), the rest on the bench.
    pub fn muster(&mut self, ops: Vec<Operative>, squad: u32, first: &[u32]) {
        self.roster = ops.iter().map(|o| o.id).collect();
        for op in ops {
            self.entities.insert(op);
        }
        for id in self.roster_ids() {
            self.bench(id);
        }
        for id in first {
            self.enlist(squad, *id);
        }
    }

    /// Take in a candidate's entity: it waits in the pool until hired or turned away.
    pub fn admit(&mut self, mut op: Operative) {
        op.at = Some(Place {
            container: POOL,
            slot: None,
        });
        self.entities.insert(op);
    }

    /// Put `id` at the end of an ordered container (the stash, the doctrine slots).
    fn append(&mut self, c: ContainerId, id: EntityId) {
        self.entities.take(id);
        let last = self.entities.within(c).next_back().and_then(|(s, _)| s);
        if last == Some(u16::MAX) {
            // Out of order numbers: close the gaps.
            let all: Vec<EntityId> = self.entities.within(c).map(|(_, e)| e).collect();
            for (k, e) in all.into_iter().enumerate() {
                self.entities.place(
                    e,
                    Place {
                        container: c,
                        slot: Some(k as u16),
                    },
                );
            }
            return self.append(c, id);
        }
        let to = Place {
            container: c,
            slot: Some(last.map_or(0, |s| s + 1)),
        };
        debug_assert!(
            self.fits(id, to),
            "{} does not belong there",
            self.def_of(id)
        );
        self.entities.place(id, to);
    }

    /// The item entity an operative carries.
    pub fn worn(&self, op: &Operative) -> Option<EntityId> {
        self.entities.within(op.state.gear?).next().map(|(_, e)| e)
    }

    /// The first item of definition `def` in the stash.
    pub fn stashed(&self, def: &str) -> Option<EntityId> {
        self.entities
            .within(STASH)
            .map(|(_, e)| e)
            .find(|e| self.def_of(*e) == def)
    }

    /// Take an item out of the stash for good (拆掉): the first of that kind in stash order.
    /// Returns whether there was one.
    pub fn unstash(&mut self, def: &str) -> bool {
        match self.stashed(def) {
            Some(id) => {
                self.entities.remove(id);
                true
            }
            None => false,
        }
    }

    /// Something of ours that things can be fitted to (a gear slot declared on its definition).
    fn host(&self, id: u32) -> Option<&Operative> {
        let e = self.entities.get(EntityId(id))?;
        let slots = content().def(&e.def).map_or(0, |d| d.gear_slots());
        (slots > 0 && self.ours(id)).then_some(e)
    }

    /// Take off what `host` carries: an item goes to the end of the stash, someone who rode in
    /// the slot to the bench. Refused when the host could not stay where it stands without it.
    pub fn unequip(&mut self, host: u32) -> Result<(), Refit> {
        let Some(old) = self.host(host).and_then(|o| self.worn(o)) else {
            return Ok(());
        };
        self.refit(EntityId(host), |cy| {
            cy.put_aside(old);
            true
        })
    }

    /// Where something taken off goes: a person to the bench, a thing to the end of the stash.
    fn put_aside(&mut self, id: EntityId) {
        if self.operative(id.0).is_some() {
            self.bench(id.0);
        } else {
            self.append(STASH, id);
        }
    }

    /// Change what `host` carries with `change` (false: refused, nothing moved); then the host
    /// has to still belong where it stands ([`stands_where_it_is`]: what it lost may have been
    /// what let it into a lineup), or everything that moved goes back.
    fn refit(
        &mut self,
        host: EntityId,
        change: impl FnOnce(&mut Self) -> bool,
    ) -> Result<(), Refit> {
        let before: Vec<(EntityId, Option<Place>)> = self
            .entities
            .iter()
            .filter(|e| e.id.0 >= HIGH || self.roster.contains(&e.id))
            .map(|e| (e.id, e.at))
            .collect();
        if !change(self) {
            return Err(Refit::Refused);
        }
        let ok = self
            .entities
            .get(host)
            .is_some_and(|e| stands_where_it_is(&self.entities, e));
        if ok {
            return Ok(());
        }
        let moved: Vec<(EntityId, Option<Place>)> = before
            .into_iter()
            .filter(|(id, at)| self.entities.get(*id).is_some_and(|e| e.at != *at))
            .collect();
        for (id, _) in &moved {
            self.entities.take(*id);
        }
        for (id, at) in moved {
            if let Some(at) = at {
                self.entities.place(id, at);
            }
        }
        Err(Refit::Strands)
    }

    /// The gear container of `owner`, opened on first use if `item` fits it (`gear_fits`).
    fn gear_for(&mut self, owner: EntityId, item: EntityId) -> Option<ContainerId> {
        let o = self.entities.get(owner)?;
        if let Some(g) = o.state.gear {
            return Some(g);
        }
        let slots = content().def(&o.def).map_or(0, |d| d.gear_slots());
        if !gear_fits(&self.entities, self.entities.get(item)?, owner) {
            return None;
        }
        let gear = self
            .entities
            .open(Some(owner), role::GEAR, Shape::Slots(slots as u16));
        self.entities.get_mut(owner).unwrap().state.gear = Some(gear);
        Some(gear)
    }

    /// Put roster member `op` in `host`'s gear slot (it has to be something that can be fitted:
    /// `gear_fits`), out of its squad or garrison or off the bench; whatever was in the slot is
    /// taken off (`put_aside`). Never someone into their own slot or into something riding on
    /// them. A rejected move changes nothing.
    pub fn ride(&mut self, host: u32, op: u32) -> Result<(), Refit> {
        if self.host(host).is_none() || self.operative(op).is_none() {
            return Err(Refit::Refused);
        }
        // Not into itself, nor into what rides on it (the chain up from the host).
        let mut x = self.entities.get(EntityId(host));
        while let Some(o) = x {
            if o.id.0 == op {
                return Err(Refit::Refused);
            }
            x = self.host_of(o).and_then(|y| self.entities.get(EntityId(y)));
        }
        let (owner, rider) = (EntityId(host), EntityId(op));
        self.refit(owner, |cy| {
            let Some(gear) = cy.gear_for(owner, rider) else {
                return false;
            };
            let to = Place {
                container: gear,
                slot: Some(0),
            };
            let old = cy.entities.in_slot(gear, 0);
            // Already there: nothing to take off, and what comes off must not be what goes on.
            if old == Some(rider) {
                return true;
            }
            if let Some(old) = old {
                cy.entities.take(old);
            }
            if !cy.place(rider, to) {
                if let Some(old) = old {
                    cy.entities.place(old, to);
                }
                return false;
            }
            if let Some(old) = old {
                cy.put_aside(old);
            }
            true
        })
    }

    /// Put an item from the stash on `host` (anything of ours with a gear slot: someone on the
    /// roster, a building), the previous one going to the end of the stash; `None` takes off
    /// what it carries. An empty slot is allocated on the first successful equip. A rejected
    /// change moves nothing.
    pub fn equip(&mut self, host: u32, item: Option<EntityId>) -> Result<(), Refit> {
        let Some(h) = self.host(host) else {
            return Err(Refit::Refused);
        };
        let Some(item) = item else {
            return self.unequip(host);
        };
        let owner = h.id;
        let Some(e) = self.entities.get(item) else {
            return Err(Refit::Refused);
        };
        if !e.at.is_some_and(|at| at.container == STASH) {
            return Err(Refit::Refused);
        }
        self.refit(owner, |cy| {
            let Some(gear) = cy.gear_for(owner, item) else {
                return false;
            };
            if let Some(old) = cy.entities.in_slot(gear, 0) {
                if !cy.swap(old, item) {
                    return false;
                }
                cy.put_aside(old);
                return true;
            }
            cy.place(
                item,
                Place {
                    container: gear,
                    slot: Some(0),
                },
            )
        })
    }

    // ---- candidates, stash, doctrines ----

    /// Candidates: the pool first, then the queue beyond the pool cap, in arrival order.
    pub fn candidates(&self) -> impl Iterator<Item = &Candidate> + '_ {
        self.candidates.iter()
    }

    /// The recruit a candidate offers.
    pub fn candidate_op(&self, c: &Candidate) -> &Operative {
        self.entities
            .get(c.entity)
            .unwrap_or_else(|| panic!("candidate {} has no entity", c.id))
    }

    /// Candidates with their recruits, in `candidates` order.
    pub fn candidate_ops(&self) -> impl Iterator<Item = (&Candidate, &Operative)> + '_ {
        self.candidates.iter().map(|c| (c, self.candidate_op(c)))
    }

    /// The candidate with offer number `id`.
    pub fn candidate(&self, id: u32) -> Option<&Candidate> {
        self.candidates.iter().find(|c| c.id == id)
    }

    pub fn candidate_count(&self) -> usize {
        self.candidates.len()
    }

    /// The definition id of an entity of this cycle (empty for a number that names nothing).
    pub fn def_of(&self, id: EntityId) -> &str {
        self.entities.get(id).map(|e| e.def.as_str()).unwrap_or("")
    }

    /// Items in the stash (by item id), in stash order: the order they came in, an item taken
    /// off someone going to the end.
    pub fn inventory(&self) -> impl Iterator<Item = &str> + '_ {
        self.entities.within(STASH).map(|(_, e)| self.def_of(e))
    }

    pub fn inventory_len(&self) -> usize {
        self.entities.within(STASH).len()
    }

    /// Whether this cycle has the item: in the stash or carried by someone on the roster.
    pub fn has_item(&self, id: &str) -> bool {
        // 物 by interface: anything that can be fitted — in the stash, in someone's slot, or a
        // person of that kind on the roster (docs/design-v2-tag-flow.md 第 9 节).
        let fits = content().def(id).is_some_and(|d| d.fitting.is_some());
        self.inventory().any(|x| x == id)
            || self.operatives().any(|o| self.equipment(o) == Some(id))
            || (fits && self.operatives().any(|o| o.def == id))
    }

    /// Doctrines held this cycle (by doctrine id), in the order they were gained.
    pub fn doctrines(&self) -> impl Iterator<Item = &str> + '_ {
        self.entities.within(SHELF).map(|(_, e)| self.def_of(e))
    }

    /// The held doctrines as a list (for functions that take one).
    pub fn held_doctrines(&self) -> Vec<String> {
        self.doctrines().map(String::from).collect()
    }

    pub fn holds_doctrine(&self, id: &str) -> bool {
        self.doctrines().any(|d| d == id)
    }

    pub fn doctrine_count(&self) -> usize {
        self.entities.within(SHELF).len()
    }

    // ---- instances (B3): items and doctrines are entities ----

    /// Make an instance of definition `def` (an item, a doctrine, a building): an entity with no
    /// state but a fighter state when its definition can fight, numbered from the high range. It is
    /// nowhere until the caller files it.
    pub fn instance(&mut self, def: &str) -> EntityId {
        let id = self.entities.alloc_high();
        // What can fight carries its wounds (`state::Fighter`), whatever it is.
        let fighter = content()
            .def(def)
            .and_then(|d| d.fighter.as_ref())
            .map(|_| crate::mech::state::Fighter::default());
        let state = State {
            fighter,
            ..State::default()
        };
        self.entities.insert(Entity::new(id, def, state));
        id
    }

    /// A new item, at the end of the stash.
    pub fn stash(&mut self, def: &str) -> EntityId {
        let id = self.instance(def);
        self.append(STASH, id);
        id
    }

    /// A new doctrine, held from now on.
    pub fn hold_doctrine(&mut self, def: &str) -> EntityId {
        let id = self.instance(def);
        self.append(SHELF, id);
        id
    }

    /// What a cycle starts with: the stash is exactly the sealed items and the held doctrines exactly
    /// the filed ones. Instances are numbered in list order, items first.
    pub fn restock(&mut self, sealed: &[String], archive: &[String]) {
        let old: Vec<EntityId> = self.entities.within(STASH).map(|(_, e)| e).collect();
        for id in old {
            self.entities.remove(id);
        }
        // What can fight comes back as a person (`sim::sealed_people`), not into the stash.
        for d in sealed {
            if content().def(d).is_some_and(|x| x.fighter.is_none()) {
                self.stash(d);
            }
        }
        self.set_doctrines(archive.iter().map(String::as_str));
    }

    /// Replace the held doctrines with instances of `defs`, in that order (scratch copies and tests).
    pub fn set_doctrines<'a>(&mut self, defs: impl IntoIterator<Item = &'a str>) {
        let old: Vec<EntityId> = self.entities.within(SHELF).map(|(_, e)| e).collect();
        for id in old {
            self.entities.remove(id);
        }
        for d in defs {
            self.hold_doctrine(d);
        }
    }
}
