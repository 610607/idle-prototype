//! 反应表在城市里的读法（`reactions.json`，docs/design-v2-one-vocabulary.md）。战斗里的行
//! （同一目标身上）是句式，标签落到单位身上时由事件总线执行（`mech::listen`）；这里读其余
//! 三种场合的行，它们的结果都是常驻的修正（`modify`），算产出、信任、民兵的地方来问：
//!
//! - 同格：建筑和脚下的地块。“给”的行让地块把它带的标签给建筑一层（算进街区的层数），
//!   “碰”的行给建筑产出。
//! - 相邻：建筑和四边的建筑，一行算一次。
//! - 叠到门槛：正式街区里一个标签的层数到了哪一档，这一档给带这个标签的建筑（产出）或者
//!   整个街区（信任、民兵）。边街不叠。
//!
//! 警戒中的地块上的建筑不算数。

use crate::data::defs::{EntityDef, Gift, Space, Toward};
use crate::data::sentence::{Modifier, Outcome, Switch};
use crate::data::{
    content, CatMeet, FacilityDef, Meet, Occasion, ReactionDef, ReactionRow, Tag, Touch,
};
use crate::kernel::geom::Cell;
use crate::mech::state::Cycle;
use crate::rules::lots::{self, Lot};
use crate::rules::react::{self, Count, Scene};

/// What a row's standing modifiers add up to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Gain {
    output_bp: i32,
    trust: i32,
    militia_bp: i32,
}

fn gain(then: &[Outcome]) -> Gain {
    let mut g = Gain::default();
    for o in then {
        match o {
            Outcome::Modify(Modifier::Output { bp, res: None }) => g.output_bp += bp,
            Outcome::Modify(Modifier::Trust { n }) => g.trust += n,
            Outcome::Modify(Modifier::Militia { bp }) => g.militia_bp += bp,
            _ => {}
        }
    }
    g
}

/// The rows of one occasion that are in force this cycle: every row that is not `dormant`, and
/// the dormant ones the fixed map switches on. The battle rows research adds (第二段反应) are all
/// listed: whether one goes off is the holder side's switch (`switch open_row`), fight by fight.
pub fn rows(cy: &Cycle, at: Occasion) -> impl Iterator<Item = &'static ReactionDef> + '_ {
    let on: &'static [String] = cy
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .map_or(&[], |m| m.reactions.as_slice());
    content()
        .rows(at)
        .filter(move |r| !r.dormant || r.in_battle().is_some() || on.contains(&r.id))
}

/// The origin tags of the building working on a tile of ours (none on a tile in alert).
fn tags_on(cy: &Cycle, tile: Cell) -> &'static [Tag] {
    if cy.tile_opt(tile).is_none() || !cy.is_owned(tile) || cy.is_alert(tile) {
        return &[];
    }
    cy.building_tags(tile)
}

/// The definition of the building working on a tile of ours (none on a tile in alert): what
/// gives to the tiles around it from there.
fn working_on(cy: &Cycle, tile: Cell) -> Option<&'static EntityDef> {
    if cy.tile_opt(tile).is_none() || !cy.is_owned(tile) || cy.is_alert(tile) {
        return None;
    }
    let b = cy.building_entity(tile)?;
    content().def(&b.def)
}

/// [`working_on`] for every tile of the board, by tile index.
pub fn working(cy: &Cycle) -> Vec<Option<&'static EntityDef>> {
    cy.tiles().map(|(i, _)| working_on(cy, i)).collect()
}

/// 路过的来源：the tags the building working on a tile of ours gives those who pass it
/// (`Space::Passing`); none on ground not ours or in alert.
fn passing(cy: &Cycle, tile: Cell) -> Vec<Tag> {
    working_on(cy, tile).map_or_else(Vec::new, |d| {
        d.gives
            .iter()
            .filter_map(|g| match (&g.give, &g.to) {
                (Gift::Cat(name), Toward::Space(Space::Passing)) => Tag::named(name),
                _ => None,
            })
            .collect()
    })
}

/// 挨着这座建筑的格，问空间模块（`rules::lots`）：建筑现在都是一格大的地，绕外面一圈的
/// 顺序就是上、右、下、左。
fn next_to(tile: Cell) -> impl Iterator<Item = Cell> {
    lots::ring(crate::data::board::grid(), &Lot::cell(tile)).into_iter()
}

/// 邻格联动的来源：a building's gives to the tiles next to it (`Space::Adjacent`), the tags
/// among them (`Gift::Cat` naming a tag).
pub fn around(d: &EntityDef) -> impl Iterator<Item = Tag> + '_ {
    d.gives.iter().filter_map(|g| match (&g.give, &g.to) {
        (Gift::Cat(name), Toward::Space(Space::Adjacent)) => Tag::named(name),
        _ => None,
    })
}

// ---- 同格 ----

/// The tile rows a building of `def` meets on `tile`, with the plot's tag each one meets.
fn on_plot<'a>(
    cy: &'a Cycle,
    tile: Cell,
    def: &'a FacilityDef,
) -> impl Iterator<Item = (&'static Touch, Tag)> + 'a {
    plot_rows(cy, tile, def).map(|(_, t, tag)| (t, tag))
}

fn plot_rows<'a>(
    cy: &'a Cycle,
    tile: Cell,
    def: &'a FacilityDef,
) -> impl Iterator<Item = (&'static ReactionDef, &'static Touch, Tag)> + 'a {
    // 这一边是建筑，那一边是它脚下的地块（同一格）。
    let s = react::scene(
        move || {
            rows(cy, Occasion::Tile).filter_map(|r| match &r.row {
                ReactionRow::Tile(t) => Some((r, t)),
                _ => None,
            })
        },
        move |(_, t): (_, &Touch), _| {
            !t.was_this || cy.tile(tile).former.as_deref() == Some(def.id.as_str())
        },
        |at: Cell| std::iter::once(at),
        move |(_, t): (_, &Touch), _, plot| {
            t.meet
                .met(&def.tags, |x| cy.plot_tags(plot).any(|p| p == x))
        },
    );
    react::read(&s, tile, Count::Every)
        .map(|h| (h.row.0, h.row.1, h.with))
        .collect::<Vec<_>>()
        .into_iter()
}

/// 相邻（甲乙、同一个）这个场合：这一边是 `def`，那一边是四边的建筑（`near` 说哪一格上是什么），
/// 碰的是那一边给邻格的标签（[`around`]）。读的时候一行只算第一个碰上的邻格。
fn next_door<'c, 'e, F>(
    cy: &'c Cycle,
    def: &'c FacilityDef,
    near: F,
) -> impl Scene<Who = Cell, Row = (&'static ReactionDef, &'static Touch), With = Tag> + use<'c, 'e, F>
where
    F: Fn(Cell) -> Option<&'e EntityDef>,
{
    react::scene(
        move || {
            rows(cy, Occasion::Adjacent).filter_map(|r| match &r.row {
                ReactionRow::Adjacent(t) => Some((r, t)),
                _ => None,
            })
        },
        |_, _| true,
        next_to,
        move |(_, t): (_, &Touch), _, n| {
            let d = near(n)?;
            t.meet.met(&def.tags, |x| around(d).any(|y| y == x))
        },
    )
}

/// 同格: output (basis points) a building of `def` gets from the plot under it.
pub fn plot_bp(cy: &Cycle, tile: Cell, def: &FacilityDef) -> i32 {
    on_plot(cy, tile, def)
        .map(|(t, _)| gain(&t.then).output_bp)
        .sum()
}

// ---- 相邻 ----

/// One 邻格联动 in force: the neighbour that causes it and what it does to the output.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub near: Cell,
    /// The neighbour's tag that does it.
    pub tag: Tag,
    pub output_bp: i32,
}

/// 相邻: what a building of `def` gets on `tile` from the tags given it from its four sides, when
/// `near` says which building stands on each (its gives to the tiles next to it: [`around`]), one
/// link per row.
pub fn links_with<'a, F>(cy: &Cycle, tile: Cell, def: &FacilityDef, near: F) -> Vec<Link>
where
    F: Fn(Cell) -> Option<&'a EntityDef>,
{
    react::read(&next_door(cy, def, near), tile, Count::First)
        .map(|h| Link {
            near: h.other,
            tag: h.with,
            output_bp: gain(&h.row.1.then).output_bp,
        })
        .collect()
}

/// 相邻: what a building of `def` gets on `tile` from the buildings on its four sides now.
pub fn links(cy: &Cycle, tile: Cell, def: &FacilityDef) -> Vec<Link> {
    links_with(cy, tile, def, |n| working_on(cy, n))
}

/// 一份从邻格得到的信任（[`trust_around`]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Near {
    /// 给它的那一格。
    pub from: Cell,
    pub trust: i32,
    /// 按那一格的建筑的等级放大（`layout::graded`，由算信任的一方做）。
    pub by_level: bool,
}

/// 相邻、读类别标签的行（[`Meet::Cat`]，例：住宅读四边给来的标签）：`tile` 上正在用的东西
/// （自己的、没告急的）从四边得到的信任，按行、再按四边的先后。每一行、四边每一个给它这个标签
/// 的都算一份。
pub fn trust_around(cy: &Cycle, tile: Cell) -> Vec<Near> {
    trust_around_with(cy, tile, |n| working_on(cy, n))
}

/// [`trust_around`] with `near` saying which building works on each tile (callers that ask about
/// many tiles look them up once: [`working`]).
pub fn trust_around_with<'a, F>(cy: &Cycle, tile: Cell, near: F) -> Vec<Near>
where
    F: Fn(Cell) -> Option<&'a EntityDef>,
{
    let Some(me) = near(tile) else {
        return Vec::new();
    };
    // 相邻、读类别的行：这一边是定义上带类别 `cat` 的东西，那一边是四边给了 `tag` 的，每份各算。
    let s = react::scene(
        || {
            rows(cy, Occasion::Adjacent).filter_map(|r| match &r.row {
                ReactionRow::Adjacent(t) => match &t.meet {
                    Meet::Cat(m) => Some((t, m)),
                    _ => None,
                },
                _ => None,
            })
        },
        |(_, m): (&Touch, &CatMeet), _| me.tags.iter().any(|c| *c == m.cat),
        next_to,
        |(_, m): (&Touch, &CatMeet), _, from| {
            near(from)
                .is_some_and(|d| around(d).any(|x| x == m.tag))
                .then_some(())
        },
    );
    react::read(&s, tile, Count::Every)
        .map(|h| Near {
            from: h.other,
            trust: gain(&h.row.0.then).trust,
            by_level: h.row.0.by_level,
        })
        .collect()
}

/// 一座建筑升级会不会改它给别处的东西：它给邻格、给本街区的有 `by_level` 的行读。
pub fn levelled(d: &EntityDef) -> bool {
    let c = content();
    c.rows(Occasion::Adjacent).any(|r| match &r.row {
        ReactionRow::Adjacent(t) => {
            t.by_level
                && match &t.meet {
                    Meet::Cat(m) => around(d).any(|x| x == m.tag),
                    Meet::Pair(_, b) => around(d).any(|x| x == *b),
                    Meet::Any(_) => false,
                }
        }
        _ => false,
    }) || c.rows(Occasion::District).any(|r| match &r.row {
        ReactionRow::District(p) => p.by_level && to_district(d).any(|x| x == p.tag),
        _ => false,
    })
}

// ---- 本街区 ----

/// 一个定义给本街区的名字（`Space::District`）。
fn to_district(d: &EntityDef) -> impl Iterator<Item = &str> + '_ {
    d.gives.iter().filter_map(|g| match (&g.give, &g.to) {
        (Gift::Cat(name), Toward::Space(Space::District)) => Some(name.as_str()),
        _ => None,
    })
}

/// 这个定义给本街区 `name`。
pub fn gives_district(d: &EntityDef, name: &str) -> bool {
    to_district(d).any(|x| x == name)
}

/// 街区里给全街区的每一份：给的那一格（建筑在哪；街区自己的政策是 `None`）和名字。先是建筑，
/// 按街区格子的先后，自己的、没告急的格子上正在用的才给；再是街区的政策。
fn district_gifts(cy: &Cycle, district: u16) -> Vec<(Option<Cell>, &'static str)> {
    let mut out = Vec::new();
    for t in cy.district_tiles(district) {
        if let Some(d) = working_on(cy, t) {
            out.extend(to_district(d).map(|n| (Some(t), n)));
        }
    }
    let policy = cy.district(district).policy.as_deref();
    if let Some(d) = policy.and_then(|p| content().def(p)) {
        out.extend(to_district(d).map(|n| (None, n)));
    }
    out
}

/// 本街区的行里读 `name` 的。
fn reading<'a>(
    cy: &'a Cycle,
    name: &'a str,
) -> impl Iterator<Item = &'static crate::data::DistrictRow> + 'a {
    rows(cy, Occasion::District).filter_map(move |r| match &r.row {
        ReactionRow::District(p) if p.tag == name => Some(p),
        _ => None,
    })
}

/// 本街区给的一份产出修正（[`district_output`]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Share {
    /// 给的那一格（政策给的没有）。
    pub from: Option<Cell>,
    pub bp: i32,
    /// 按那一格的建筑的等级放大（`layout::graded`，由算产出的一方做）。
    pub by_level: bool,
}

/// 本街区：`district` 里一座 `facility` 产出 `res` 时从“本街区”的行得到的修正，按给的先后、
/// 再按行。
pub fn district_output(
    cy: &Cycle,
    district: u16,
    facility: &str,
    res: crate::data::Res,
) -> Vec<Share> {
    let mut out = Vec::new();
    for (from, name) in district_gifts(cy, district) {
        for p in reading(cy, name) {
            if p.on.as_deref().is_some_and(|f| f != facility) {
                continue;
            }
            for o in &p.then {
                if let Outcome::Modify(Modifier::Output { bp, res: on }) = o {
                    if on.is_none_or(|x| x == res) {
                        out.push(Share {
                            from,
                            bp: *bp,
                            by_level: p.by_level,
                        });
                    }
                }
            }
        }
    }
    out
}

/// 本街区：`district` 的人才积累修正（万分比）。
pub fn district_talent_bp(cy: &Cycle, district: u16) -> i32 {
    let mut n = 0;
    for (_, name) in district_gifts(cy, district) {
        for p in reading(cy, name) {
            for o in &p.then {
                if let Outcome::Modify(Modifier::Talent { bp }) = o {
                    n += bp;
                }
            }
        }
    }
    n
}

/// 本街区：`district` 开着这个规则开关（`switch`）。
pub fn district_switch(cy: &Cycle, district: u16, rule: Switch) -> bool {
    district_gifts(cy, district)
        .into_iter()
        .any(|(_, name)| reading(cy, name).any(|p| p.then.contains(&Outcome::Switch(rule))))
}

/// 一样东西（政策）给到街区以后会开这个规则开关：它给本街区的名字有行写了这个开关。
pub fn opens(d: &EntityDef, rule: Switch) -> bool {
    content().rows(Occasion::District).any(|r| match &r.row {
        ReactionRow::District(p) => {
            p.then.contains(&Outcome::Switch(rule)) && to_district(d).any(|x| x == p.tag)
        }
        _ => false,
    })
}

/// 本街区：`district` 里眼下有东西给、因而生效的行（词条的“生效几处”）。
pub fn district_rows(cy: &Cycle, district: u16) -> Vec<&'static ReactionDef> {
    let names: Vec<&str> = district_gifts(cy, district)
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    rows(cy, Occasion::District)
        .filter(|r| matches!(&r.row, ReactionRow::District(p) if names.contains(&p.tag.as_str())))
        .collect()
}

// ---- 叠到门槛 ----

/// One origin tag stacked in one district.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub tag: Tag,
    /// Layers counted: one per building carrying the tag, and what its plot gives it.
    pub count: i32,
    /// 0 = none yet; 1.. = the tier reached.
    pub tier: usize,
    /// The count the next tier asks for, if there is one.
    pub next: Option<i32>,
    pub output_bp: i32,
    pub trust: i32,
    pub militia_bp: i32,
}

/// The origin tags stacked in a district, in the order of the reaction table.
pub fn stacks(cy: &Cycle, district: u16) -> Vec<Line> {
    let c = content();
    if !cy.district(district).formal {
        return Vec::new();
    }
    let mut counts: std::collections::BTreeMap<Tag, i32> = Default::default();
    for t in cy.district_tiles(district) {
        if !cy.is_owned(t) || cy.is_alert(t) {
            continue;
        }
        let Some(def) = cy.facility_on(t).and_then(|f| c.facility(f)) else {
            continue;
        };
        for &tag in &def.tags {
            *counts.entry(tag).or_default() += 1;
        }
        // What the plot gives the building.
        for (row, tag) in on_plot(cy, t, def) {
            if row.give > 0 {
                *counts.entry(tag).or_default() += row.give;
            }
        }
    }
    c.piles()
        .filter_map(|(tag, tiers)| {
            let count = *counts.get(&tag)?;
            let mut line = Line {
                tag,
                count,
                tier: 0,
                next: None,
                output_bp: 0,
                trust: 0,
                militia_bp: 0,
            };
            for r in tiers {
                let ReactionRow::Stacked(p) = &r.row else {
                    continue;
                };
                if count < p.reach {
                    line.next = Some(p.reach);
                    break;
                }
                // Only the highest tier reached pays.
                let g = gain(&p.then);
                line.tier += 1;
                (line.output_bp, line.trust, line.militia_bp) =
                    (g.output_bp, g.trust, g.militia_bp);
            }
            Some(line)
        })
        .collect()
}

/// Output bonus (basis points) a district's stacks give this kind of building.
pub fn output_bp(lines: &[Line], def: &FacilityDef) -> i32 {
    lines
        .iter()
        .filter(|l| def.tags.contains(&l.tag))
        .map(|l| l.output_bp)
        .sum()
}

/// How much stronger a district's militia stands for its stacks (basis points).
pub fn militia_bp(lines: &[Line]) -> i32 {
    lines.iter().map(|l| l.militia_bp).sum()
}

/// Trust a district's stacks add up to.
pub fn trust(lines: &[Line]) -> i32 {
    lines.iter().map(|l| l.trust).sum()
}

/// 一行城市里的反应和一格有关时，是和谁一起碰出来的。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum With {
    /// 同格：脚下的地块。
    Plot,
    /// 相邻：这一格的建筑因为挨着 `tile` 得到效果（`gets`），或者让 `tile` 上的建筑得到。
    Near { tile: Cell, gets: bool },
    /// 叠到门槛：这一格所在的街区里，这个标签叠到了 `count` 层。
    District { district: u16, count: i32 },
    /// 路过：小队路过这一格的建筑时（不在 `in_force` 里：路过的时候才碰）。
    Pass,
    /// 守城：来潮打到这一格或相邻的边界格时（不在 `in_force` 里：守城的时候才碰）。
    Defend,
}

/// 这一格眼下正在生效、和它有关的城市里的行（地块详情，docs/design-v2-one-vocabulary.md）：
/// 同格（建筑和脚下的地块）、相邻（它得到的，和它让四边的建筑得到的）、叠到门槛（它所在的
/// 街区里它带的标签到了的那一档）。按场合、表里的先后。不是自己的地、警戒中、没有建筑的格子
/// 没有。只读。
pub fn in_force(cy: &Cycle, tile: Cell) -> Vec<(&'static ReactionDef, With)> {
    let c = content();
    let mut out = Vec::new();
    if tags_on(cy, tile).is_empty() {
        return out;
    }
    let Some(def) = cy.facility_on(tile).and_then(|f| c.facility(f)) else {
        return out;
    };
    out.extend(plot_rows(cy, tile, def).map(|(r, ..)| (r, With::Plot)));
    // 相邻：这一座从哪一格得到（一行一个，同 `links`），和四边哪几座的那一行是从这一座得到的
    // （同一个读法，从那一座读）。
    let near = |n| working_on(cy, n);
    let mine: Vec<_> = react::read(&next_door(cy, def, near), tile, Count::First).collect();
    let theirs: Vec<(Cell, Vec<&str>)> = next_to(tile)
        .filter(|&n| !tags_on(cy, n).is_empty())
        .filter_map(|n| {
            let ndef = cy.facility_on(n).and_then(|f| c.facility(f))?;
            let got = react::read(&next_door(cy, ndef, near), n, Count::First)
                .filter(|h| h.other == tile)
                .map(|h| h.row.0.id.as_str())
                .collect();
            Some((n, got))
        })
        .collect();
    for r in rows(cy, Occasion::Adjacent) {
        if let Some(h) = mine.iter().find(|h| std::ptr::eq(h.row.0, r)) {
            out.push((
                r,
                With::Near {
                    tile: h.other,
                    gets: true,
                },
            ));
        }
        for (n, got) in &theirs {
            if got.contains(&r.id.as_str()) {
                out.push((
                    r,
                    With::Near {
                        tile: *n,
                        gets: false,
                    },
                ));
            }
        }
    }
    if let Some(d) = cy.district_of(tile) {
        for line in stacks(cy, d) {
            if line.tier == 0 || !def.tags.contains(&line.tag) {
                continue;
            }
            if let Some(r) = c
                .piles()
                .find(|(t, _)| *t == line.tag)
                .and_then(|(_, mut tiers)| tiers.nth(line.tier - 1))
            {
                out.push((
                    r,
                    With::District {
                        district: d,
                        count: line.count,
                    },
                ));
            }
        }
    }
    out
}

// ---- 路过 ----

/// 路过: the pass rows a squad would meet on `tile` if it walks by (the tags the building there
/// gives those passing: [`passing`]), before the once-a-trip rule (`passes`). None on ground not
/// ours or in alert.
pub fn pass_rows(cy: &Cycle, tile: Cell) -> impl Iterator<Item = &'static ReactionDef> + '_ {
    // 这一边是路过的队伍，那一边是这一格上的建筑（带着给路过的人的标签）。
    let tags = passing(cy, tile);
    let s = react::scene(
        || rows(cy, Occasion::Pass),
        |_, _| true,
        |at: Cell| std::iter::once(at),
        |r: &ReactionDef, _, _| {
            matches!(&r.row, ReactionRow::Pass(p) if tags.contains(&p.tag)).then_some(())
        },
    );
    react::read(&s, tile, Count::Every)
        .map(|h| h.row)
        .collect::<Vec<_>>()
        .into_iter()
}

/// 路过: where on `route` each pass row goes off, in walking order. Each origin tag meets the
/// squad once a trip (a lap of a standing route): at its highest-level building on the route,
/// the first one walked to of those as high.
pub fn passes(cy: &Cycle, route: &[Cell]) -> Vec<(Cell, &'static ReactionDef)> {
    // Per tag: the tile chosen and its level.
    let mut best: Vec<(Tag, Cell, i32)> = Vec::new();
    for &tile in route {
        let level = cy.building_level(tile);
        for tag in passing(cy, tile) {
            match best.iter_mut().find(|(t, ..)| *t == tag) {
                Some(b) if level > b.2 => *b = (tag, tile, level),
                Some(_) => {}
                None => best.push((tag, tile, level)),
            }
        }
    }
    let mut out = Vec::new();
    for &tile in route {
        for r in rows(cy, Occasion::Pass) {
            let ReactionRow::Pass(p) = &r.row else {
                continue;
            };
            if best.iter().any(|&(t, at, _)| t == p.tag && at == tile) {
                out.push((tile, r));
            }
        }
    }
    out
}

// ---- 守城 ----

/// 守城: the defend rows the building on `tile` enters a defence with (its origin tags), before
/// the cap on layers (`mech::field::muster` picks who enters). None on ground not ours or in alert.
pub fn defend_rows(cy: &Cycle, tile: Cell) -> impl Iterator<Item = &'static ReactionDef> + '_ {
    // 这一边是守城的一方，那一边是这一格上入场的建筑（带着归属类标签）。
    let tags = tags_on(cy, tile);
    let s = react::scene(
        || rows(cy, Occasion::Defend),
        |_, _| true,
        |at: Cell| std::iter::once(at),
        |r: &ReactionDef, _, _| {
            matches!(&r.row, ReactionRow::Defend(p) if p.tag.is_some_and(|t| tags.contains(&t)))
                .then_some(())
        },
    );
    react::read(&s, tile, Count::Every)
        .map(|h| h.row)
        .collect::<Vec<_>>()
        .into_iter()
}

/// 守城, 范围光环读的一方: the defend rows that read a plot mark (`DefendRow::mark`) which `tile`
/// carries, given it from around (`Cycle::given_marks`), each with the tile of the nearest
/// building that gives it. Once a row, however many give the mark.
pub fn marked_rows(cy: &Cycle, tile: Cell) -> Vec<(&'static ReactionDef, Cell)> {
    let mut reading = rows(cy, Occasion::Defend)
        .filter(|r| matches!(&r.row, ReactionRow::Defend(p) if p.mark.is_some()))
        .peekable();
    if reading.peek().is_none() {
        return Vec::new();
    }
    let given = cy.given_marks(tile);
    reading
        .filter_map(|r| {
            let ReactionRow::Defend(p) = &r.row else {
                return None;
            };
            let mark = p.mark.as_deref()?;
            given
                .iter()
                .find(|(m, _)| *m == mark)
                .map(|(_, from)| (r, *from))
        })
        .collect()
}

/// Tiers reached over all districts (evaluation: how specialised the city is).
pub fn tiers(cy: &Cycle) -> usize {
    cy.districts()
        .map(|d| stacks(cy, d.id).iter().map(|l| l.tier).sum::<usize>())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::board;
    use crate::data::hooks;
    use crate::mech::state::{GameState, Terrain};
    use crate::mech::{commands::apply, intent::Command};

    fn tag(id: &str) -> Tag {
        Tag::named(id).unwrap()
    }

    /// The first row of an occasion that is on everywhere.
    fn row(at: Occasion) -> &'static ReactionDef {
        content().rows(at).find(|r| !r.dormant).unwrap()
    }

    /// What the stacked rows of a tag pay at a tier (1..).
    fn tier(id: &str, n: usize) -> (i32, Gain) {
        let (_, mut rows) = content().piles().find(|(t, _)| *t == tag(id)).unwrap();
        match &rows.nth(n - 1).unwrap().row {
            ReactionRow::Stacked(p) => (p.reach, gain(&p.then)),
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_neighbour_with_the_right_tag_links_once() {
        let mut s = crate::mech::sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        // Two city tiles side by side, ours.
        let city = |s: &GameState, i: Cell| {
            s.cycle
                .tile_opt(i)
                .is_some_and(|t| t.terrain == Terrain::City)
        };
        let (a, b) = (0..s.cycle.tile_count() as Cell)
            .filter(|i| city(&s, *i))
            .find_map(|i| board::neighbors(i).find(|n| city(&s, *n)).map(|n| (i, n)))
            .unwrap();
        for i in [a, b] {
            s.cycle.annex(i);
            s.cycle.tile_mut(i).warden = crate::data::balance().warden_max;
            s.cycle.set_former(i, None);
        }
        let ReactionRow::Adjacent(rule) = &row(Occasion::Adjacent).row else {
            unreachable!()
        };
        let Meet::Pair(mine, theirs) = rule.meet.clone() else {
            unreachable!()
        };
        let bp = gain(&rule.then).output_bp;
        assert!(bp != 0);
        let kind = |tag: Tag| {
            content()
                .facilities
                .iter()
                .find(|f| f.tags.contains(&tag))
                .unwrap()
        };
        let (of, near) = (kind(mine), kind(theirs));
        s.cycle.build(a, &of.id);
        assert!(links(&s.cycle, a, of).is_empty());
        s.cycle.build(b, &near.id);
        let got = links(&s.cycle, a, of);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].near, got[0].tag, got[0].output_bp), (b, theirs, bp));
        // A neighbour in alert does nothing.
        s.cycle.tile_mut(b).warden = 0;
        assert!(links(&s.cycle, a, of).is_empty());
    }

    #[test]
    fn homes_read_the_tags_given_next_door_for_trust() {
        let mut s = crate::mech::sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        let city = |s: &GameState, i: Cell| {
            s.cycle
                .tile_opt(i)
                .is_some_and(|t| t.terrain == Terrain::City)
        };
        let (a, b) = (0..s.cycle.tile_count() as Cell)
            .filter(|i| city(&s, *i))
            .find_map(|i| board::neighbors(i).find(|n| city(&s, *n)).map(|n| (i, n)))
            .unwrap();
        for i in [a, b] {
            s.cycle.annex(i);
            s.cycle.tile_mut(i).warden = crate::data::balance().warden_max;
        }
        s.cycle.build(a, hooks::HOUSING);
        assert!(trust_around(&s.cycle, a).is_empty());
        // A service building next door gives its trust, scaled by its level.
        s.cycle.build(b, "market");
        let near = |trust, by_level| Near {
            from: b,
            trust,
            by_level,
        };
        assert_eq!(trust_around(&s.cycle, a), vec![near(3, true)]);
        // A production building takes some away, whatever its level.
        s.cycle.build(b, "workshop");
        assert_eq!(trust_around(&s.cycle, a), vec![near(-3, false)]);
        // Only homes read it; a building next door in alert gives nothing.
        assert!(trust_around(&s.cycle, b).is_empty());
        s.cycle.tile_mut(b).warden = 0;
        assert!(trust_around(&s.cycle, a).is_empty());
    }

    #[test]
    fn a_dormant_row_waits_for_a_map_to_name_it() {
        let c = content();
        let asleep: Vec<_> = c.reactions.iter().filter(|r| r.dormant).collect();
        assert!(!asleep.is_empty());
        let mut s = crate::mech::sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        assert!(rows(&s.cycle, Occasion::Adjacent).all(|r| !r.dormant));
        let map = c.maps.iter().find(|m| !m.reactions.is_empty()).unwrap();
        s.cycle.map = Some(map.id.clone());
        let on: Vec<_> = rows(&s.cycle, Occasion::Adjacent)
            .filter(|r| r.dormant)
            .map(|r| r.id.clone())
            .collect();
        assert_eq!(on, map.reactions);
    }

    /// A started game with four owned city plots in one district.
    fn started() -> (GameState, u16, Vec<Cell>) {
        let mut s = crate::mech::sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        let home = board::neighbors(board::hq())
            .find_map(|i| s.cycle.district_of(i))
            .unwrap();
        let mine: Vec<Cell> = s
            .cycle
            .district_tiles(home)
            .filter(|i| s.cycle.tile(*i).terrain == Terrain::City)
            .take(4)
            .collect();
        assert_eq!(mine.len(), 4);
        for &i in &mine {
            s.cycle.annex(i);
            s.cycle.tile_mut(i).warden = crate::data::balance().warden_max;
            s.cycle.set_former(i, None);
            s.cycle.build(i, hooks::HOUSING);
        }
        (s, home, mine)
    }

    #[test]
    fn a_market_gives_its_district_more_scrap() {
        let (mut s, home, mine) = started();
        let scrap = crate::data::Res::get("scrap");
        assert!(district_output(&s.cycle, home, "scrapyard", scrap).is_empty());
        s.cycle.build(mine[0], "market");
        let share = Share {
            from: Some(mine[0]),
            bp: 1500,
            by_level: true,
        };
        assert_eq!(
            district_output(&s.cycle, home, "scrapyard", scrap),
            vec![share]
        );
        assert_eq!(district_rows(&s.cycle, home).len(), 1);
        // Only scrap; a market in alert gives nothing.
        let parts = crate::data::Res::get("parts");
        assert!(district_output(&s.cycle, home, "workshop", parts).is_empty());
        s.cycle.tile_mut(mine[0]).warden = 0;
        assert!(district_output(&s.cycle, home, "scrapyard", scrap).is_empty());
    }

    #[test]
    fn a_policy_gives_its_district_a_name_the_district_rows_read() {
        let (mut s, home, _) = started();
        let scrap = crate::data::Res::get("scrap");
        let parts = crate::data::Res::get("parts");
        let set = |s: &mut GameState, p: &str| s.cycle.district_mut(home).policy = Some(p.into());
        let plain = |bp| Share {
            from: None,
            bp,
            by_level: false,
        };
        set(&mut s, "market_day");
        assert_eq!(
            district_output(&s.cycle, home, "scrapyard", scrap),
            vec![plain(2000)]
        );
        assert!(district_output(&s.cycle, home, "workshop", parts).is_empty());
        // Only the building the row names.
        set(&mut s, "night_watch_society");
        assert_eq!(
            district_output(&s.cycle, home, "workshop", parts),
            vec![plain(-5000)]
        );
        assert!(district_output(&s.cycle, home, "scrapyard", scrap).is_empty());
        set(&mut s, "apprenticeship");
        assert_eq!(district_talent_bp(&s.cycle, home), -2500);
        assert!(!district_switch(&s.cycle, home, Switch::Cohabit));
        set(&mut s, "cohabitation");
        assert_eq!(district_talent_bp(&s.cycle, home), 0);
        assert!(district_switch(&s.cycle, home, Switch::Cohabit));
        assert!(opens(
            content().def("cohabitation").unwrap(),
            Switch::Cohabit
        ));
        assert!(!opens(
            content().def("market_day").unwrap(),
            Switch::Cohabit
        ));
        assert_eq!(district_rows(&s.cycle, home).len(), 1);
    }

    #[test]
    fn guard_buildings_make_the_militia_stand_stronger() {
        let (mut s, home, mine) = started();
        s.cycle.district_mut(home).formal = true;
        let guard: Vec<_> = content()
            .facilities
            .iter()
            .filter(|f| f.tags.contains(&tag("guard")))
            .collect();
        let (reach, pays) = tier("guard", 1);
        assert!(pays.militia_bp > 0);
        for &t in mine.iter().take(reach as usize - 1) {
            s.cycle.build(t, &guard[0].id);
        }
        assert_eq!(militia_bp(&stacks(&s.cycle, home)), 0);
        s.cycle.build(mine[reach as usize - 1], &guard[0].id);
        assert_eq!(militia_bp(&stacks(&s.cycle, home)), pays.militia_bp);
        // The same militia fights as more heads.
        let plain = crate::mech::defense::militia_units(10, 0);
        let raised = crate::mech::defense::militia_units(10, pays.militia_bp);
        assert!(raised[0].max_hp > plain[0].max_hp || raised[0].atk > plain[0].atk);
    }

    #[test]
    fn a_plot_carries_the_tags_of_what_it_used_to_be() {
        let (mut s, _, mine) = started();
        // As the map was laid: every plot with a former use carries that building's tags.
        let mut seen = 0;
        for (i, t) in s.cycle.tiles() {
            let want: Vec<Tag> = t
                .former
                .as_deref()
                .and_then(|f| content().facility(f))
                .map(|f| f.tags.clone())
                .unwrap_or_default();
            assert_eq!(s.cycle.plot_tags(i).collect::<Vec<_>>(), want, "tile {i}");
            seen += want.len();
        }
        assert!(seen > 0);
        let works = tag("works");
        s.cycle.set_former(mine[0], Some("scrapyard"));
        assert_eq!(s.cycle.plot_tags(mine[0]).collect::<Vec<_>>(), vec![works]);
        // Homes have no tag to leave behind.
        s.cycle.set_former(mine[0], Some(hooks::HOUSING));
        assert_eq!(s.cycle.plot_tags(mine[0]).count(), 0);
        // The tags survive a save.
        s.cycle.set_former(mine[0], Some("scrapyard"));
        let json = serde_json::to_string(&s).unwrap();
        let back: GameState = serde_json::from_str(&json).unwrap();
        assert_eq!(
            back.cycle.plot_tags(mine[0]).collect::<Vec<_>>(),
            vec![works]
        );
    }

    #[test]
    fn a_building_meets_the_plot_it_used_to_stand_on() {
        let (mut s, _, mine) = started();
        let c = content();
        let (yard, shop) = (
            c.facility("scrapyard").unwrap(),
            c.facility("workshop").unwrap(),
        );
        assert_eq!(plot_bp(&s.cycle, mine[0], yard), 0);
        s.cycle.set_former(mine[0], Some("scrapyard"));
        assert_eq!(
            plot_bp(&s.cycle, mine[0], yard),
            crate::data::balance().former_bonus_bp
        );
        // Another building with the same tag is not what the plot used to be.
        assert!(shop.tags.contains(&tag("works")));
        assert_eq!(plot_bp(&s.cycle, mine[0], shop), 0);
    }

    #[test]
    fn enough_of_one_tag_reaches_a_tier_and_an_old_plot_gives_one_more_layer() {
        let (mut s, home, mine) = started();
        let (reach, pays) = tier("works", 1);
        assert_eq!(reach, 2);
        s.cycle.build(mine[0], "scrapyard");
        let l = stacks(&s.cycle, home);
        assert_eq!((l[0].count, l[0].tier, l[0].next), (1, 0, Some(reach)));
        // The same building on a plot that used to be one: the plot gives its layer too.
        s.cycle.set_former(mine[0], Some("scrapyard"));
        let l = stacks(&s.cycle, home);
        assert_eq!((l[0].count, l[0].tier), (2, 1));
        assert_eq!(l[0].next, Some(tier("works", 2).0));
        assert_eq!(l[0].output_bp, pays.output_bp);
        // 边街 do not stack; a tile in alert does not count.
        s.cycle.district_mut(home).formal = false;
        assert!(stacks(&s.cycle, home).is_empty());
        s.cycle.district_mut(home).formal = true;
        s.cycle.tile_mut(mine[0]).warden = 0;
        assert!(stacks(&s.cycle, home).is_empty());
    }
}
