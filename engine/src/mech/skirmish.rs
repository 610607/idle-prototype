//! 小地图战斗（#288，方案页 https://claude.ai/artifact/K15yGpZrPGdFFFtDi8T5L9 第 2 步）：一队在
//! 一格拉近的小地图上逐格走，碰上敌人就打一场和大地图一样的自动战斗。
//!
//! 已定的规矩（设计者 2026-12-06）：全队一起走，是一个棋子；技能和站位只有大地图那一套前后排。
//! 敌人只在小地图里定义一份（`data::skirmish`）：
//!
//! - **接触**：走进一组敌人旁边的格子就停下开打。这一组打头，离小队不超过自己警戒范围的别的组
//!   按（距离、写的先后）排在后面，一组一波。两仗之间不回血。
//! - **车轮战**（大地图上清剿这一格）：所有组按写的先后一波接一波（[`gauntlet`]）。一进门就和
//!   所有组接上的那一仗与它逐字节相同（`tests/skirmish.rs` 钉着）。
//! - 打赢，接上的组都没了；打输，打掉的那几波（`waves_cleared`）没了，其余的留着，小队带伤
//!   出来（打掉的组不复活）。全清了就是清剿完成。
//!
//! 走法用规则层的 `rules::space`（墙和站着敌人的格子走不进）和 `rules::walk`：路上没有一格挨着
//! 敌人时一口气算完，否则一格一格走；两者结果一样（性质测试）。
//!
//! 墙和路障挡视线、挡光、挡声音：隔着墙看不见小队就不会被惊动，光照不过墙，打斗的声音要绕路
//! 传（重构第 7 步，设计者同意）。
//!
//! 这一步只有小地图自己的局面（[`Skirmish`]），不动 `GameState`；进出、结束进信箱
//! （`mech::errand`）、塔、多队、战利品在后面几步接。小地图走步不推进大地图（12-07 方向丙）。

use crate::data::grammar::claim::Term;
use crate::data::grammar::sides::Stance;
use crate::data::hooks;
use crate::data::skirmish::{
    Act, Gait, Ground, KitDef, KitUse, MetWho, Mod, Motive, SkirmishDef, TerrainDef,
};
use crate::data::vocab::{Pred, Role, Statement};
use crate::data::Tag;
use crate::data::{balance, content};
use crate::kernel::cols::Row;
use crate::kernel::entity::EntityId;
use crate::kernel::geom::Cell;
use crate::mech::battle;
use crate::mech::battle::report::UnitSpec;
use crate::mech::battle::report::{BattleInput, BattleReport};
use crate::mech::field::{self, Lineup, Occasion};
use crate::mech::party::{self, Member};
pub use crate::mech::state::{Brawl, Crew, Dropped, End, Fight, Folk, Site, Skirmish};
use crate::mech::state::{Fact, GameState, Hurt};
use crate::rules::actor::{self, Cast, Life};
use crate::rules::agenda::Commit;
use crate::rules::agenda::{self, Urgent};
use crate::rules::react;
use crate::rules::reveal::{self, Face};
use crate::rules::space::floor::{Floor, Steps};
use crate::rules::space::{self, sight};
use crate::rules::walk::{self, Flow, Leap, Walker};
use crate::t;

/// 走不了的原因。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 这一趟已经结束了。
    Over,
    /// 已经进门了 / 还没进门。
    Entered,
    NotEntered,
    /// 没有这个入口、这一格，或者走不到。
    NoWay,
    /// 没有这张小地图。
    NoMap,
    /// 背包里没有这件道具（或者不是对格子用的）。
    NoItem,
    /// 扔不到这一格（墙、太远）。
    OutOfReach,
    /// 营地建筑要放在空格上：那一格有人、有敌人或者已经有建筑。
    Taken,
    /// 要和人说话、交易得先挨着他（他还得在、不和小队敌对）。
    NotBeside,
}

impl Skirmish {
    /// 还没进门的一趟：`party` 带着他们现在的伤。
    pub fn new(state: &GameState, map: &SkirmishDef, site: Site, party: &[EntityId]) -> Skirmish {
        let hurt = members(state, party, &[])
            .into_iter()
            .map(|m| (m.id, m.hurt))
            .collect();
        let mut sk = Skirmish {
            map: map.id.clone(),
            site,
            party: party.to_vec(),
            at: None,
            hurt,
            steps: 0,
            crew: Crew::new(
                map.grid(),
                (0..map.groups.len()).map(|k| {
                    let grp = &map.groups[k];
                    let people = grp
                        .foes
                        .iter()
                        .map(|f| (f.as_str(), grp.faction.or(crate::mech::sides::faction(f))))
                        .collect();
                    (map.cell(k), people)
                }),
            ),
            fights: Vec::new(),
            end: None,
            potions: 0,
            brawls: Vec::new(),
            kit: Vec::new(),
            marks: Vec::new(),
            loot: crate::data::Resources::default(),
            side: party
                .iter()
                .filter_map(|id| state.cycle.entities.get(*id))
                .find_map(|e| crate::mech::sides::faction(e.def.as_str())),
            met: Default::default(),
            chatter: Vec::new(),
            gave: Vec::new(),
            timers: Default::default(),
            claims: Default::default(),
            purse: Vec::new(),
            shells: Vec::new(),
        };
        sk.seed_beliefs(map);
        sk
    }

    /// 开局就认定的事（`GroupDef::believes`）记进各组的见闻，算“听说的”。
    fn seed_beliefs(&mut self, map: &SkirmishDef) {
        for (k, grp) in map.groups.iter().enumerate() {
            for st in &grp.believes {
                let (what, about) = self.claims.said(&content().claims, st.clone());
                self.crew.cast.lore.learn(
                    Row(k as u32),
                    crate::rules::lore::Heard {
                        fact: Fact {
                            what,
                            about,
                            holds: true,
                        },
                        from: None,
                        at: 0,
                        how: crate::rules::lore::How::Told,
                    },
                );
            }
        }
    }

    /// 这张小地图的定义。
    pub fn def(&self) -> Option<&'static SkirmishDef> {
        content().skirmish(&self.map)
    }

    /// 第 `k` 组还在不在（没有这一组算不在）。
    pub fn alive(&self, k: usize) -> bool {
        k < self.crew.len() && self.crew.alive.get(Row(k as u32))
    }

    /// 第 `k` 组里的人（`crew.folk` 的行号），按组里的先后。
    pub fn people(&self, k: usize) -> impl Iterator<Item = Row> + '_ {
        let rows: &[u32] = if k < self.crew.len() {
            self.crew.members.get(Row(k as u32))
        } else {
            &[]
        };
        rows.iter().map(|&r| Row(r))
    }

    /// 第 `k` 组的阵营：领头的（第一个）人的。
    pub fn faction(&self, k: usize) -> Option<Tag> {
        self.people(k)
            .next()
            .and_then(|p| self.crew.folk.faction.get(p))
    }

    /// 第 `k` 组没了。
    pub fn kill(&mut self, k: usize) {
        self.crew.alive.set(Row(k as u32), false);
        self.stir(k);
    }

    /// 第 `k` 组变了（挪了、标签变了、知道了新事、没了）：下次人和人互动要看它。
    pub fn stir(&mut self, k: usize) {
        if let Some(d) = self.crew.stir.as_mut() {
            d.mark(k as u32);
        }
    }

    /// 每组还在不在，按组号（存进冻结的地块）。
    pub fn alive_all(&self) -> Vec<bool> {
        self.crew.alive.as_slice().to_vec()
    }

    /// 按组号设每组还在不在（多出来的组不管）。
    pub fn set_alive_all(&mut self, alive: &[bool]) {
        for (k, &a) in alive.iter().enumerate().take(self.crew.len()) {
            self.crew.alive.set(Row(k as u32), a);
        }
        self.crew.stir = None;
    }

    /// 第 `k` 组站的格子（会走的组按走到的算）。
    pub fn pos(&self, k: usize) -> Cell {
        self.crew.cast.at(Row(k as u32)).unwrap_or(0)
    }

    /// 第 `k` 组走到 `c`。
    pub fn set_pos(&mut self, k: usize, c: Cell) {
        self.crew.cast.put(Row(k as u32), Some(c));
        self.stir(k);
    }

    /// 第 `k` 组听见哪一格打起来了。
    pub fn heard(&self, k: usize) -> Option<Cell> {
        if k < self.crew.len() {
            self.crew.heard.get(Row(k as u32))
        } else {
            None
        }
    }
}

/// 这一趟的人（和骑在他们身上的），按 `party` 的先后；`hurt` 里有的换成这一趟记下的伤。
fn members(state: &GameState, party: &[EntityId], hurt: &[(u32, Hurt)]) -> Vec<Member> {
    let mut out = Vec::new();
    for id in party {
        // 出门的人放在一边（`query::role::ASIDE`），不在花名册上：直接从实体表取。
        if let Some(o) = state
            .cycle
            .entities
            .get(*id)
            .filter(|e| e.state.fighter.is_some())
        {
            party::join(state, o, None, &mut out);
        }
    }
    for m in &mut out {
        if let Some((_, h)) = hurt.iter().find(|(id, _)| *id == m.id) {
            m.hurt = h.clone();
        }
    }
    out
}

/// 一组敌人打起来的一波：强弱按拉近的那一格算（和大地图上那一格的仗一样），任务按定义写的档。
/// `hurt` 是这一组每个敌人掉的生命（和别家互打留下的，`-1` 是没了的那个）。
fn wave(state: &GameState, site: Site, foes: &[String], hurt: &[i32]) -> Lineup {
    Lineup::of(&foe_units(state, site, foes, hurt))
}

/// 一组里还在的敌人，带着伤。
fn foe_units(state: &GameState, site: Site, foes: &[String], hurt: &[i32]) -> Vec<UnitSpec> {
    foes.iter()
        .enumerate()
        .filter_map(|(i, id)| {
            let d = hurt.get(i).copied().unwrap_or(0);
            (d >= 0).then(|| UnitSpec {
                damage: d,
                ..foe_spec(state, site, id)
            })
        })
        .collect()
}

/// 第 `k` 组每个人掉的生命（-1 是倒下了），按组里的先后。
pub fn foe_hurt(sk: &Skirmish, k: usize) -> Vec<i32> {
    sk.people(k).map(|p| sk.crew.folk.hurt.get(p)).collect()
}

/// 第 `k` 组的阵营：在这一趟里的按领头的人，别的按定义（`group_faction`）。
pub fn faction_of(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Option<Tag> {
    if k < sk.crew.len() {
        sk.faction(k)
    } else {
        group_faction(map, k)
    }
}

/// 第 `k` 组里的人的定义 id，按组里的先后（倒下的也在）。
pub fn foe_defs(sk: &Skirmish, k: usize) -> Vec<String> {
    sk.people(k)
        .map(|p| sk.crew.folk.def[p.idx()].clone())
        .collect()
}

/// 第 `k` 组的阵营：组上写的为准，没写看第一个人的定义（开局前、冻结的地块读它）。
pub fn group_faction(map: &SkirmishDef, k: usize) -> Option<Tag> {
    let grp = &map.groups[k];
    grp.faction.or_else(|| {
        grp.foes
            .first()
            .and_then(|f| crate::mech::sides::faction(f))
    })
}

/// 第 `c` 格现在是什么地形：扔下的东西往这格给的地面标签（毒瓶的毒雾）先算，按带这个标签的
/// 地形；再按地图写的字。
pub fn terrain_at(map: &SkirmishDef, sk: &Skirmish, c: Cell) -> Option<&'static TerrainDef> {
    let cn = content();
    for t in dropped_gives(map, sk, c) {
        if let Some(d) = cn
            .terrains
            .iter()
            .find(|d| d.tags.iter().any(|(x, _)| *x == t))
        {
            return Some(d);
        }
    }
    cn.terrain(map.glyph(c))
}

/// 地上的东西和它带的标签（#483）：地图写的地形（按字），再是还在起作用的扔下的道具（`puts`），
/// 按扔下的先后。
pub fn things<'a>(
    map: &'a SkirmishDef,
    sk: &'a Skirmish,
) -> impl Iterator<Item = (Cell, &'static [(Tag, i32)])> + 'a {
    let cn = content();
    let ground = map.grid().all().filter_map(move |c| {
        cn.terrain(map.glyph(c))
            .filter(|t| !t.tags.is_empty())
            .map(|t| (c, t.tags.as_slice()))
    });
    ground.chain(dropped(sk))
}

/// 还在起作用的扔下的道具和它们带的标签，按扔下的先后。
fn dropped(sk: &Skirmish) -> impl Iterator<Item = (Cell, &'static [(Tag, i32)])> + '_ {
    let cn = content();
    sk.marks
        .iter()
        .filter(|m| active(sk, m.until))
        .filter_map(move |m| cn.kit(&m.item).map(|k| (m.cell, k.puts.as_slice())))
        .filter(|(_, t)| !t.is_empty())
}

/// 带着 `t`（`n` 层）的东西在 `from`，它的光环（[`crate::data::Aura`]）给不给得到 `to`。
fn reaches(map: &SkirmishDef, sk: &Skirmish, t: Tag, n: i32, from: Cell, to: Cell) -> Option<Tag> {
    let a = t.def().aura.as_ref()?;
    let r = a.reach.unwrap_or(n);
    (map.grid().manhattan(from, to) <= r && (!a.sight || clear_line(map, sk, from, to)))
        .then_some(a.give)
}

/// 扔下的东西的光环给第 `c` 格的标签，按扔下的先后。
fn dropped_gives(map: &SkirmishDef, sk: &Skirmish, c: Cell) -> Vec<Tag> {
    dropped(sk)
        .flat_map(|(at, tags)| {
            tags.iter()
                .filter_map(move |&(t, n)| reaches(map, sk, t, n, at, c))
        })
        .collect()
}

/// 带着 `tags` 的东西照亮几格（光环给“亮”的标签；0 是不亮）。
pub fn light_of(tags: &[(Tag, i32)]) -> i32 {
    tags.iter()
        .filter_map(|&(t, n)| {
            let a = t.def().aura.as_ref()?;
            (a.give.id() == hooks::TAG_LIT).then(|| a.reach.unwrap_or(n))
        })
        .max()
        .unwrap_or(0)
}

/// 带着 `tags` 的东西放下后管多大一片（曼哈顿距离）：光环照到的（[`light_of`]）和放下行
/// （`at: put`，晃人）够得着的，取大的；0 是只管那一格。给界面画范围用。
pub fn area_of(tags: &[(Tag, i32)]) -> i32 {
    let put = tags
        .iter()
        .flat_map(|&(t, _)| {
            content()
                .reactions
                .iter()
                .filter_map(move |r| match &r.row {
                    crate::data::ReactionRow::Put(p) if p.on == t => Some(p.near),
                    _ => None,
                })
        })
        .max()
        .unwrap_or(0);
    put.max(light_of(tags))
}

/// 每一格带不带 `tag`（按行）：地上的东西自己带着，或者它的光环给得到（#483）。
pub fn given(map: &SkirmishDef, sk: &Skirmish, tag: Tag) -> Vec<bool> {
    let g = map.grid();
    let mut out = vec![false; g.tiles()];
    let src: Vec<(Cell, Tag, i32)> = things(map, sk)
        .flat_map(|(c, tags)| tags.iter().map(move |&(t, n)| (c, t, n)))
        .collect();
    for (c, t, _) in &src {
        if *t == tag {
            out[*c as usize] = true;
        }
    }
    let auras: Vec<&(Cell, Tag, i32)> = src
        .iter()
        .filter(|(_, t, _)| t.def().aura.as_ref().is_some_and(|a| a.give == tag))
        .collect();
    if auras.is_empty() {
        return out;
    }
    for i in g.all() {
        if !out[i as usize] {
            out[i as usize] = auras
                .iter()
                .any(|&&(c, t, n)| reaches(map, sk, t, n, c, i).is_some());
        }
    }
    out
}

/// 第 `k` 组这一回合被闪光弹晃住了，不动。
pub fn stunned(sk: &Skirmish, k: usize) -> bool {
    k < sk.crew.len()
        && sk
            .crew
            .stun
            .get(Row(k as u32))
            .is_some_and(|u| sk.steps <= u)
}

/// 扔在地上的这件道具还在起作用。
pub fn mark_on(sk: &Skirmish, m: &Dropped) -> bool {
    active(sk, m.until)
}

/// 这一格上的营地建筑（路障、篝火、瞭望台、医疗帐篷）。
pub fn camp_at(sk: &Skirmish, c: Cell) -> Option<&'static KitDef> {
    let cn = content();
    sk.marks
        .iter()
        .filter(|m| m.cell == c)
        .filter_map(|m| cn.kit(&m.item))
        .find(|k| k.camp)
}

/// 这一格放了挡路的东西（带 `solid` 的标签，路障），谁也走不过去，也挡光。
pub fn barred(sk: &Skirmish, c: Cell) -> bool {
    !sk.marks.is_empty()
        && dropped(sk).any(|(at, tags)| at == c && tags.iter().any(|(t, _)| t.def().solid))
}

/// 到第 `until` 步为止的东西现在还在不在（0 是一直在）。
fn active(sk: &Skirmish, until: u32) -> bool {
    until == 0 || sk.steps <= until
}

/// 在这种地形上开打时（反应表“在这格开打”的行）：双方都挂的、站在上面的一方挂的标签。
pub fn terrain_gives(t: &TerrainDef) -> (Vec<(Tag, i32)>, Vec<(Tag, i32)>) {
    use crate::data::skirmish::GroundTo;
    let (mut both, mut own) = (Vec::new(), Vec::new());
    for r in content().reactions.iter() {
        if let crate::data::ReactionRow::Ground(g) = &r.row {
            if t.tags.iter().any(|(x, _)| *x == g.on) {
                match g.to {
                    GroundTo::Both => both.extend(g.give.iter().copied()),
                    GroundTo::Here => own.extend(g.give.iter().copied()),
                    GroundTo::Foe => {}
                }
            }
        }
    }
    (both, own)
}

/// 在 `ours` 这一格和 `theirs` 这一格之间开打时双方开场挂的标签（反应表“在这格开打”的行，
/// [`GroundRow`](crate::data::skirmish::GroundRow)）：先是两边站的格子的地面（扔下的毒雾也算），
/// “双方”的行同一种地形只算一次；再是扔下的道具，先“只看敌方”的行、再“够得着哪方给哪方”的行，
/// `spend` 的用了就从地上拿掉。
pub fn ground_tags(
    map: &SkirmishDef,
    sk: &mut Skirmish,
    ours: Cell,
    theirs: Cell,
) -> (Vec<(Tag, i32)>, Vec<(Tag, i32)>) {
    use crate::data::skirmish::{GroundRow, GroundTo};
    let rows: Vec<&GroundRow> = content()
        .reactions
        .iter()
        .filter_map(|r| match &r.row {
            crate::data::ReactionRow::Ground(g) => Some(g),
            _ => None,
        })
        .collect();
    let (mut ally, mut enemy) = (Vec::new(), Vec::new());
    if rows.is_empty() {
        return (ally, enemy);
    }
    let on = |t: Tag, to: GroundTo| rows.iter().filter(move |g| g.on == t && g.to == to);
    // 两边站的格子的地面。
    let a = terrain_at(map, sk, ours);
    let b = terrain_at(map, sk, theirs);
    let b2 = b.filter(|t| a.is_none_or(|a| a.id != t.id));
    for t in a.iter().chain(b2.iter()).flat_map(|t| t.tags.iter()) {
        for g in on(t.0, GroundTo::Both) {
            ally.extend(g.give.iter().copied());
            enemy.extend(g.give.iter().copied());
        }
    }
    for (side, cell) in [(&mut ally, a), (&mut enemy, b)] {
        for t in cell.iter().flat_map(|t| t.tags.iter()) {
            for g in on(t.0, GroundTo::Here) {
                side.extend(g.give.iter().copied());
            }
        }
    }
    if let Some(t) = b {
        for t in &t.tags {
            for g in on(t.0, GroundTo::Foe) {
                enemy.extend(g.give.iter().copied());
            }
        }
    }
    // 扔下的道具。
    let grid = map.grid();
    let cn = content();
    let reach = |g: &GroundRow, n: i32| if g.by_count { n } else { g.near };
    let puts = |m: &Dropped| cn.kit(&m.item).map_or(&[][..], |k| k.puts.as_slice());
    for m in sk.marks.iter().filter(|m| active(sk, m.until)) {
        for &(t, n) in puts(m) {
            for g in on(t, GroundTo::Foe) {
                if grid.manhattan(m.cell, theirs) <= reach(g, n) {
                    enemy.extend(g.give.iter().copied());
                }
            }
            for g in on(t, GroundTo::Both) {
                if grid.manhattan(m.cell, ours) <= reach(g, n)
                    || grid.manhattan(m.cell, theirs) <= reach(g, n)
                {
                    ally.extend(g.give.iter().copied());
                    enemy.extend(g.give.iter().copied());
                }
            }
        }
    }
    let steps = sk.steps;
    sk.marks.retain(|m| {
        if !(m.until == 0 || steps <= m.until) {
            return true;
        }
        let mut spent = false;
        for &(t, n) in puts(m) {
            for g in on(t, GroundTo::Here) {
                let (x, y) = (
                    grid.manhattan(m.cell, ours) <= reach(g, n),
                    grid.manhattan(m.cell, theirs) <= reach(g, n),
                );
                if x {
                    ally.extend(g.give.iter().copied());
                }
                if y {
                    enemy.extend(g.give.iter().copied());
                }
                spent |= g.spend && (x || y);
            }
        }
        !spent
    });
    (ally, enemy)
}

/// 小地图上的一个敌人打起来是什么样（[`wave`] 里的一个）：给界面写它的生命和攻击。
pub fn foe_spec(state: &GameState, site: Site, id: &str) -> UnitSpec {
    let (ring, mult) = match site {
        Site::Tile(tile) => (
            crate::mech::pressure::attack_level(&state.cycle, tile),
            state.cycle.tile(tile).danger(),
        ),
        Site::Away { level, danger_bp } => (level, danger_bp),
    };
    crate::mech::unit::enemy_spec(id, ring, mult)
}

/// 我方和这几组拼成一场仗（场合和大地图路线上打这一格一样）。`hurt` 是各组敌人带的伤（空的
/// 是都没伤）。
fn stage(
    state: &GameState,
    map: &SkirmishDef,
    site: Site,
    ours: &[UnitSpec],
    groups: &[u16],
    sk: Option<&Skirmish>,
) -> BattleInput {
    let theirs = groups
        .iter()
        .map(|&g| match sk {
            Some(sk) if (g as usize) < sk.crew.len() => wave(
                state,
                site,
                &foe_defs(sk, g as usize),
                &foe_hurt(sk, g as usize),
            ),
            _ => wave(state, site, &map.groups[g as usize].foes, &[]),
        })
        .collect();
    let occasion = match site {
        Site::Tile(tile) => Occasion::Route { tile },
        Site::Away { .. } => Occasion::Away,
    };
    field::stage(state, &occasion, Lineup::of(ours), theirs, false)
}

/// 车轮战：大地图上清剿这一格，所有组按写的先后一波接一波，`party` 带着现在的伤。
pub fn gauntlet(
    state: &GameState,
    map: &SkirmishDef,
    site: Site,
    party: &[EntityId],
) -> BattleInput {
    let party = members(state, party, &[]);
    let ours = standing(&party);
    let all: Vec<u16> = (0..map.groups.len() as u16).collect();
    stage(state, map, site, &ours, &all, None)
}

/// 还站得起来的人（骑在别人身上的跟着宿主进场）。
fn standing(party: &[Member]) -> Vec<UnitSpec> {
    party
        .iter()
        .filter(|m| m.host.is_none())
        .filter_map(|m| party::unit_of(party, m))
        .collect()
}

/// 小队站在 `cell` 时接上的组，按波的先后：挨着的组里离得最近（再按写的先后）的打头，然后是
/// 挨着的其余组和警戒范围罩着这一格的组，按（距离、写的先后）。没有挨着的组就是空的。
pub fn engaged(map: &SkirmishDef, alive: &[bool], cell: Cell) -> Vec<u16> {
    engaged_by(map, alive, |k| map.cell(k), cell)
}

/// [`engaged`]，各组站在这一趟它们现在的格子上（会走的组走过以后）；和小队不敌对的组
/// （阵营关系表里友好或中立，比如镇上的人）不算。
pub fn contact(map: &SkirmishDef, sk: &Skirmish, cell: Cell) -> Vec<u16> {
    let live: Vec<bool> = (0..map.groups.len())
        .map(|k| sk.alive(k) && foe(map, sk, k))
        .collect();
    engaged_by(map, &live, |k| group_at(map, sk, k), cell)
}

/// 第 `k` 组和小队敌对（按两边的阵营标签和关系表，`mech::sides`）。
pub fn foe(map: &SkirmishDef, sk: &Skirmish, k: usize) -> bool {
    crate::mech::sides::between(sk.side, faction_of(map, sk, k)) == Stance::Hostile
        || (k < sk.crew.len()
            && sk
                .crew
                .status
                .get(Row(k as u32))
                .iter()
                .any(|t| t.id() == hooks::TAG_FEUD))
}

/// 对第 `k` 组强行动手（[`Command::MissionProvoke`](crate::mech::intent::Command::MissionProvoke)）：
/// 他挂上“结仇”，从此和小队敌对，可以走过去打。不花步数。
pub fn provoke(map: &SkirmishDef, sk: &mut Skirmish, k: usize) -> Result<(), Refused> {
    if k >= map.groups.len() || k >= sk.crew.len() || !sk.alive(k) || sk.end.is_some() {
        return Err(Refused::NoWay);
    }
    if foe(map, sk, k) {
        return Ok(());
    }
    let feud = Tag::named(hooks::TAG_FEUD).ok_or(Refused::NoWay)?;
    sk.crew.status.get_mut(Row(k as u32)).push(feud);
    // 旁边看见的人：反应表里旁观“动手”的行（卫兵冲过来、镇上的人气头上……）。
    witness(map, sk, "provoke", k, sk.pos(k), None);
    Ok(())
}

/// 这些技能里有没有远程的。
fn shoots(skills: &[String]) -> bool {
    skills.iter().any(|s| {
        content()
            .skills
            .get(s)
            .is_some_and(|d| d.range == crate::data::Range::Ranged)
    })
}

/// 小队的远程打几格：站着的人里有远程技能就是 `balance.ranged_reach`，没有是 0。
pub fn party_reach(state: &GameState, sk: &Skirmish) -> i32 {
    let party = members(state, &sk.party, &sk.hurt);
    if standing(&party).iter().any(|u| shoots(&u.skills)) {
        crate::data::balance().ranged_reach
    } else {
        0
    }
}

/// 第 `k` 组的远程打几格：组里有人有远程技能就是 `balance.ranged_reach`，没有是 0。
pub fn group_reach(state: &GameState, map: &SkirmishDef, sk: &Skirmish, k: usize) -> i32 {
    if map.groups[k]
        .foes
        .iter()
        .any(|f| shoots(&foe_spec(state, sk.site, f).skills))
    {
        crate::data::balance().ranged_reach
    } else {
        0
    }
}

/// 从 `a` 到 `b` 的直线上（不算两头）没有墙和路障挡着，经过的格子边上也没有墙、窗、门
/// （`rules::space::sight`，两头换过来一样）。
pub fn clear_line(map: &SkirmishDef, sk: &Skirmish, a: Cell, b: Cell) -> bool {
    struct Sight<'a> {
        map: &'a SkirmishDef,
        sk: &'a Skirmish,
    }
    impl sight::Opaque for Sight<'_> {
        fn blocks(&self, c: Cell) -> bool {
            self.map.ground(c) == Ground::Wall || barred(self.sk, c)
        }
        fn between(&self, a: Cell, b: Cell) -> bool {
            self.map.hides(a, b)
        }
    }
    sight::clear(map.grid(), a, b, &Sight { map, sk })
}

/// 两格挨着：上下左右相邻，中间那条边过得去（隔着墙不算挨着）。
pub fn touch(map: &SkirmishDef, a: Cell, b: Cell) -> bool {
    map.grid().manhattan(a, b) == 1 && map.passable(a, b)
}

/// 同一格或者挨着（[`touch`]）。
fn near1(map: &SkirmishDef, a: Cell, b: Cell) -> bool {
    a == b || touch(map, a, b)
}

/// 射得到小队站的 `cell` 的敌对组（有远程、在射程里、中间没墙挡），按（距离、写的先后）。
pub fn shot(state: &GameState, map: &SkirmishDef, sk: &Skirmish, cell: Cell) -> Vec<u16> {
    let g = map.grid();
    let mut out: Vec<(i32, u16)> = (0..map.groups.len())
        .filter(|&k| sk.alive(k) && foe(map, sk, k) && !stunned(sk, k))
        .filter_map(|k| {
            let at = group_at(map, sk, k)?;
            let d = g.manhattan(at, cell);
            (d <= group_reach(state, map, sk, k) && clear_line(map, sk, at, cell))
                .then_some((d, k as u16))
        })
        .collect();
    out.sort();
    out.into_iter().map(|(_, k)| k).collect()
}

/// 小队站在 `cell` 时要打的组：挨上的（[`contact`]），没挨上就是射得到这一格的（[`shot`]）。
pub fn engage(state: &GameState, map: &SkirmishDef, sk: &Skirmish, cell: Cell) -> Vec<u16> {
    let groups = contact(map, sk, cell);
    if groups.is_empty() {
        shot(state, map, sk, cell)
    } else {
        groups
    }
}

/// 小队现在能不能射第 `k` 组：进门了、它还在、和小队敌对、在小队的射程里、中间没墙挡。
pub fn can_shoot(state: &GameState, map: &SkirmishDef, sk: &Skirmish, k: usize) -> bool {
    let (Some(at), Some(there)) = (sk.at, group_at(map, sk, k)) else {
        return false;
    };
    sk.end.is_none()
        && sk.alive(k)
        && foe(map, sk, k)
        && map.grid().manhattan(at, there) <= party_reach(state, sk)
        && clear_line(map, sk, at, there)
}

/// 第 `k` 组走到小队 `at` 旁边要几回合（开打时还差几回合贴身）：最短路（墙、路障走不进），快的一
/// 回合两格、慢的两回合一格；已经挨着是 0，走不到或太远按 `balance.closing_max`。
fn closing(map: &SkirmishDef, sk: &Skirmish, at: Cell, k: usize) -> u8 {
    let g = map.grid();
    let max = crate::data::balance().closing_max;
    let Some(from) = group_at(map, sk, k) else {
        return max;
    };
    // 隔着墙走过来要几步（`rules::space::breadth`；小队站的格子走不进）。
    let floor = Floor::new(g, Steps::Four, |c| {
        (map.ground(c) != Ground::Wall && !barred(sk, c) && c != at).then_some(1)
    })
    .with_edges(|a, b| map.passable(a, b));
    let steps = if near1(map, from, at) {
        Some(0)
    } else {
        let (tree, hit) = space::breadth(&floor, from as usize, |v, _| near1(map, v as Cell, at));
        hit.and_then(|v| tree.depth(v)).map(|d| d as usize)
    };
    let Some(d) = steps else { return max };
    let rounds = crate::rules::queue::rounds_for(d as u32, speed(&map.groups[k]));
    rounds.min(max as u32) as u8
}

/// 小队离第 `k` 组不超过 `talk_reach` 格、他还在、不和小队敌对：能说话、能交易。
pub fn beside(map: &SkirmishDef, sk: &Skirmish, k: usize) -> bool {
    let (Some(at), Some(there)) = (sk.at, group_at(map, sk, k)) else {
        return false;
    };
    k < map.groups.len()
        && sk.alive(k)
        && !foe(map, sk, k)
        && sk.end.is_none()
        && (1..=crate::data::balance().talk_reach.max(1)).contains(&map.grid().manhattan(at, there))
}

/// 和第 `k` 组说话（[`Command::MissionTalk`](crate::mech::intent::Command::MissionTalk)）：
/// 他知道小队还不知道的事，先说最早知道的那件（小队记进见闻）；没有的话按身上一个有话说的标签
/// （`talk.<标签>.text`）答话，说过几次就换下一个；不花步数。
pub fn talk(map: &SkirmishDef, sk: &mut Skirmish, k: usize) -> Result<(), Refused> {
    if !beside(map, sk, k) {
        return Err(Refused::NotBeside);
    }
    let party = Row(map.groups.len() as u32);
    let l = &sk.crew.cast.lore;
    let news = l
        .of(Row(k as u32))
        .iter()
        .map(|h| h.fact)
        .find(|&f| l.knows(party, f).is_none());
    if let Some(fact) = news {
        let at = sk.steps as i64;
        sk.crew.cast.lore.learn(
            party,
            crate::rules::lore::Heard {
                fact,
                from: Some(Row(k as u32)),
                at,
                how: crate::rules::lore::How::Told,
            },
        );
        sk.chatter.push(crate::mech::state::Chat {
            step: sk.steps,
            cause: None,
            at: None,
            what: crate::mech::state::ChatKind::Rumor {
                group: k as u16,
                fact,
            },
        });
        return Ok(());
    }
    let said: Vec<Tag> = tags_of(map, sk, k)
        .into_iter()
        .filter(|t| crate::l10n::has(&format!("talk.{}.text", t.id())))
        .collect();
    let Some(_) = said.first() else {
        return Err(Refused::NotBeside);
    };
    let before = sk
        .chatter
        .iter()
        .filter(|c| matches!(c.what, crate::mech::state::ChatKind::Talk { group, .. } if group as usize == k))
        .count();
    sk.chatter.push(crate::mech::state::Chat {
        step: sk.steps,
        cause: None,
        at: None,
        what: crate::mech::state::ChatKind::Talk {
            group: k as u16,
            tag: said[before % said.len()],
        },
    });
    Ok(())
}

/// 第 `k` 组的名字：镇上的人有自己的名字，别的组是第一个敌人的名字。
pub fn group_name(map: &SkirmishDef, k: usize) -> String {
    let grp = &map.groups[k];
    if !grp.name.is_empty() {
        return grp.name.clone();
    }
    grp.foes
        .first()
        .map(|id| t!(&format!("enemy.{id}.name")))
        .unwrap_or_default()
}

/// 能对第 `k` 组做的事，头一个是主要的：开店的是交易，敌对的是攻击，别的人是说话；后面是其余能做的。
pub fn acts(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Vec<&'static str> {
    if !sk.alive(k) {
        return Vec::new();
    }
    if foe(map, sk, k) {
        return vec!["attack"];
    }
    let mut out = Vec::new();
    if map.groups[k].shop.is_some() {
        out.push("trade");
    }
    out.push("talk");
    out.push("fight");
    out
}

/// 一件镇上的事写成句子。
pub fn chat_text(
    map: &SkirmishDef,
    claims: &crate::mech::state::Claims,
    c: &crate::mech::state::Chat,
) -> String {
    use crate::mech::state::ChatKind;
    let who = |k: u16| {
        if (k as usize) < map.groups.len() {
            group_name(map, k as usize)
        } else {
            String::new()
        }
    };
    match &c.what {
        ChatKind::Mingle { rule, a, b } => content()
            .town
            .mingle
            .get(*rule as usize)
            .map(|m| t!(&format!("mingle.{}.text", m.id), a = who(*a), b = who(*b)))
            .unwrap_or_default(),
        ChatKind::Talk { group, tag } => {
            t!(&format!("talk.{}.text", tag.id()), who = who(*group))
        }
        ChatKind::Rumor { group, fact } => {
            let what = claim_text(map, claims, *fact);
            t!("chat.rumor", who = who(*group), what = what)
        }
        ChatKind::Doubt {
            group,
            held,
            seen,
            kept,
        } => {
            let key = if *kept {
                "chat.doubt_kept"
            } else {
                "chat.doubt_changed"
            };
            t!(
                key,
                who = who(*group),
                seen = claim_text(map, claims, *seen),
                held = claim_text(map, claims, *held)
            )
        }
        ChatKind::Trade { group, item, buy } => {
            let item = crate::data::Res::get(item).name();
            if *buy {
                t!("chat.trade_buy", who = who(*group), item = item)
            } else {
                t!("chat.trade_sell", who = who(*group), item = item)
            }
        }
    }
}

/// 建筑外壳 `sh` 占的格子（从左上角数 `w`×`h`）；定义没了或出了图是空的。
pub fn shell_cells(map: &SkirmishDef, sh: &crate::mech::state::Shell) -> Vec<Cell> {
    let Some(def) = content().stronghold.shells.iter().find(|d| d.id == sh.id) else {
        return Vec::new();
    };
    let g = map.grid();
    let (x0, y0) = (sh.at as i32 % g.w, sh.at as i32 / g.w);
    if x0 + def.w > g.w || y0 + def.h > g.h {
        return Vec::new();
    }
    (0..def.h)
        .flat_map(|dy| (0..def.w).map(move |dx| ((y0 + dy) * g.w + x0 + dx) as Cell))
        .collect()
}

/// 在左上角 `cell` 盖一个 `id` 外壳（[`Command::MissionBuild`](crate::mech::intent::Command::MissionBuild)，
/// 只在能盖房子的图上）：占的格子都得是空地（不是墙和入口），没有人、敌人、营地道具，也不和别的外壳
/// 重叠。不花步数；花的钱由调用的一方扣。
pub fn build(map: &SkirmishDef, sk: &mut Skirmish, id: &str, cell: Cell) -> Result<(), Refused> {
    if sk.end.is_some() {
        return Err(Refused::Over);
    }
    if !map.build {
        return Err(Refused::NoWay);
    }
    let sh = crate::mech::state::Shell {
        id: id.to_string(),
        at: cell,
    };
    let cells = shell_cells(map, &sh);
    if cells.is_empty() {
        return Err(Refused::NoWay);
    }
    let taken: Vec<Cell> = sk.shells.iter().flat_map(|s| shell_cells(map, s)).collect();
    for &c in &cells {
        if map.ground(c) != Ground::Floor
            || sk.at == Some(c)
            || (0..map.groups.len()).any(|k| sk.alive(k) && group_at(map, sk, k) == Some(c))
            || camp_at(sk, c).is_some()
            || taken.contains(&c)
        {
            return Err(Refused::Taken);
        }
    }
    sk.shells.push(sh);
    Ok(())
}

/// 每个外壳里摆着的营地道具（家具），按外壳的先后。
pub fn furnished(map: &SkirmishDef, sk: &Skirmish) -> Vec<Vec<String>> {
    sk.shells
        .iter()
        .map(|sh| {
            let cells = shell_cells(map, sh);
            sk.marks
                .iter()
                .filter(|m| cells.contains(&m.cell))
                .filter(|m| content().kit(&m.item).is_some_and(|k| k.camp))
                .map(|m| m.item.clone())
                .collect()
        })
        .collect()
}

/// 据点现在的摆法每小时给家的账本入账多少：每个外壳里的每件家具按 `stronghold.json` 的 `yields`。
pub fn keep_yield(map: &SkirmishDef, sk: &Skirmish) -> crate::data::Resources {
    let mut out = crate::data::Resources::default();
    for (sh, items) in sk.shells.iter().zip(furnished(map, sk)) {
        for item in items {
            for y in content()
                .stronghold
                .yields
                .iter()
                .filter(|y| y.shell == sh.id && y.item == item)
            {
                out.add(&y.per_hour);
            }
        }
    }
    out
}

/// 第 `k` 组现在站的格子。
pub fn group_at(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Option<Cell> {
    if k < sk.crew.len() {
        sk.crew.cast.at(Row(k as u32))
    } else {
        map.cell(k)
    }
}

/// 第 `k` 组是不是被惊动了，正在追小队。
pub fn roused(sk: &Skirmish, k: usize) -> bool {
    k < sk.crew.len() && sk.crew.roused.get(Row(k as u32))
}

/// 这张图上有没有会走的组（全是守点的图和以前一样，可以一口气算完一段路）。
pub fn moving(map: &SkirmishDef) -> bool {
    map.groups.iter().any(|g| g.act != Act::Guard)
}

fn engaged_by(
    map: &SkirmishDef,
    alive: &[bool],
    at: impl Fn(usize) -> Option<Cell>,
    cell: Cell,
) -> Vec<u16> {
    let g = map.grid();
    let mut near: Vec<(i32, u16)> = Vec::new();
    let mut touching = false;
    for (k, grp) in map.groups.iter().enumerate() {
        if !alive[k] {
            continue;
        }
        let Some(c) = at(k) else { continue };
        let d = g.manhattan(cell, c);
        if d == 1 {
            touching = true;
        }
        if d == 1 || d <= grp.alert {
            near.push((d, k as u16));
        }
    }
    if !touching {
        return Vec::new();
    }
    // 群聚的组和挨着它的同一家的组算一伙：接上其中一组，另一组也一起上（排在后面）。
    let mut k = 0;
    while k < near.len() {
        let (_, a) = near[k];
        let ca = at(a as usize);
        for (b, grp) in map.groups.iter().enumerate() {
            let (ga, gb) = (&map.groups[a as usize], grp);
            if !alive[b]
                || near.iter().any(|&(_, x)| x as usize == b)
                || !(ga.act == Act::Swarm || gb.act == Act::Swarm)
                || !ga.kin(gb)
            {
                continue;
            }
            if let (Some(ca), Some(cb)) = (ca, at(b)) {
                if touch(map, ca, cb) {
                    near.push((g.manhattan(cell, cb), b as u16));
                }
            }
        }
        k += 1;
    }
    near.sort();
    near.into_iter().map(|(_, k)| k).collect()
}

/// 小地图当作一张图（`rules::space::floor`，四方向）：墙、路障和站着敌人的格子走不进，别的一步花 1。
fn floorplan<'a>(
    map: &'a SkirmishDef,
    sk: &'a Skirmish,
) -> Floor<impl Fn(Cell) -> Option<u32> + 'a, impl Fn(Cell, Cell) -> bool + 'a> {
    Floor::new(map.grid(), Steps::Four, move |v| {
        if map.ground(v) == Ground::Wall || barred(sk, v) {
            return None;
        }
        let stood = (0..map.groups.len()).any(|k| sk.alive(k) && group_at(map, sk, k) == Some(v));
        (!stood).then_some(1)
    })
    .with_edges(move |a, b| map.passable(a, b))
}

/// 逐步走：走进一格，挨着敌人就打一仗并停下。
#[derive(Clone)]
pub struct Walk<'a> {
    pub state: &'a GameState,
    pub map: &'a SkirmishDef,
    /// 要留下打过的仗的战报时给 `Some`（网页播放战斗用，见 [`go_reporting`]）；平常 `None`，不留。
    pub reports: Option<Vec<BattleReport>>,
}

impl Walk<'_> {
    /// 小队在 `sk.at` 和接上的组打一仗，记下伤和结果。
    fn fight(&mut self, sk: &mut Skirmish, groups: Vec<u16>) {
        let mut party = members(self.state, &sk.party, &sk.hurt);
        let ours = standing(&party);
        let at = sk.at.unwrap_or_default();
        if ours.is_empty() {
            sk.end = Some(End::Lost);
            return;
        }
        let mut input = stage(self.state, self.map, sk.site, &ours, &groups, Some(sk));
        // 脚下和打头那一组站的地形给双方开场挂标签。
        let lead = groups
            .first()
            .and_then(|&k| group_at(self.map, sk, k as usize))
            .unwrap_or(at);
        let (ally, enemy) = ground_tags(self.map, sk, at, lead);
        input.ally_tags.extend(ally);
        input.enemy_tags.extend(enemy);
        // 隔着路开打：每一波还差几回合贴身（都挨着时不写，和以前逐字节一样）。
        let gaps: Vec<u8> = groups
            .iter()
            .map(|&k| closing(self.map, sk, at, k as usize))
            .collect();
        if gaps.iter().any(|&n| n > 0) {
            input.setting.closing = gaps;
        }
        // 要战报（网页回放）时记下过程；记不记不改结果。
        input.record = self.reports.is_some();
        let report: BattleReport = battle::simulate(&input);
        if let Some(r) = self.reports.as_mut() {
            r.push(report.clone());
        }
        party::wound(&mut party, &report, party::carries_tags(self.state));
        sk.hurt = party.into_iter().map(|m| (m.id, m.hurt)).collect();
        let gone = if report.won() {
            groups.len()
        } else {
            report.waves_cleared as usize
        };
        let back = crate::data::balance().knocked_back;
        for &g in groups.iter().take(gone) {
            sk.kill(g as usize);
            sk.loot.add(&self.map.groups[g as usize].loot);
            // 本不敌对的人（镇上的人）只是被打倒：过一阵醒过来，回原地。
            let calm = crate::mech::sides::between(sk.side, faction_of(self.map, sk, g as usize))
                != Stance::Hostile;
            if calm && back > 0 {
                sk.timers.back.push((g, sk.steps + back));
            }
        }
        noise(self.map, sk, at, &groups);
        sk.fights.push(Fight {
            at,
            step: sk.steps,
            groups,
            outcome: report.outcome,
        });
        if !report.won() {
            sk.end = Some(End::Lost);
        } else if sk.crew.alive.iter().all(|(_, a)| !a) {
            sk.end = Some(End::Cleared);
        }
    }
}

impl Walker<Skirmish> for Walk<'_> {
    fn enter(&mut self, sk: &mut Skirmish, to: usize) -> Flow {
        sk.at = Some(to as Cell);
        sk.steps += 1;
        let groups = engage(self.state, self.map, sk, to as Cell);
        if !groups.is_empty() {
            self.fight(sk, groups);
            return Flow::Halt;
        }
        self.round(sk)
    }
}

impl Walk<'_> {
    /// 小队走完一格（或等了一回合）没挨上谁：敌人的回合（[`foes_act`]），走过来挨上了就打；
    /// 有组新被惊动就停下，把手交还给玩家。
    fn round(&mut self, sk: &mut Skirmish) -> Flow {
        let fresh = foes_act(self.state, self.map, sk);
        let at = sk.at.unwrap_or_default();
        let groups = engage(self.state, self.map, sk, at);
        if !groups.is_empty() {
            self.fight(sk, groups);
            return Flow::Halt;
        }
        if fresh {
            Flow::Halt
        } else {
            Flow::Go
        }
    }
}

/// 敌人的回合：小队站在 `sk.at`，还在的组按写的先后各按行为标签动一次。巡逻、追猎、掠食的组
/// 小队进了警戒范围就被惊动，从此每回合朝小队靠近一格（已经挨着就不动）；没惊动的组听见了哪里
/// 打起来（声响）就朝那一格走，掠食的组朝最近的别家的组走，巡逻的组沿路线走一格。走的路是最短路
/// （墙、别的组和小队站的格子走不进，同样短按格子编号挑第一步）。都动完以后，挨上了的别家的两组
/// 互打（[`brawl`]）。返回这一回合有没有组新被惊动。全是守点的图什么也不做、什么也不记（局面和
/// 以前逐字节一样）。
pub fn foes_act(state: &GameState, map: &SkirmishDef, sk: &mut Skirmish) -> bool {
    expire(sk);
    if !moving(map) {
        return false;
    }
    let Some(party) = sk.at else { return false };
    groups_act(state, map, sk, Some(party))
}

/// 各组走一回合、互打、碰面（[`foes_act`] 的身子）。`party` 是小队站的格子，在外面看着时没有。
fn groups_act(
    state: &GameState,
    map: &SkirmishDef,
    sk: &mut Skirmish,
    party: Option<Cell>,
) -> bool {
    let n = map.groups.len();
    let lit = light_mask(map, sk);
    let mut fresh = false;
    // 行动队列（`rules::queue`）：按速度先后、同速按组号；快的半回合再动一次，慢的隔一回合动一次。
    // 被闪光弹晃到的组这几步不动。小队也在队列里（编号排在所有组前面），它的那一下就是玩家这一步：
    // 这里接着做这一回合排在小队后面的，再做下一回合排在小队前面的（比小队快的），然后把手交回
    // 玩家。在外面看着时没有小队，整回合一起做。
    let who: Vec<(Option<usize>, u32)> = (0..n)
        .map(|k| {
            let s = if stunned(sk, k) {
                0
            } else {
                speed(&map.groups[k])
            };
            (Some(k), s)
        })
        .collect();
    let queue: Vec<usize> = if party.is_some() {
        let me = (None, party_speed());
        let now = crate::rules::queue::order(sk.steps, who.iter().copied().chain([me]));
        let next = crate::rules::queue::order(sk.steps + 1, who.iter().copied().chain([me]));
        let mine = |q: &[Option<usize>]| q.iter().position(|w| w.is_none()).unwrap_or(q.len());
        now[mine(&now)..]
            .iter()
            .chain(&next[..mine(&next)])
            .flatten()
            .copied()
            .collect()
    } else {
        crate::rules::queue::order(sk.steps, who)
            .into_iter()
            .flatten()
            .collect()
    };
    for k in queue {
        if sk.alive(k) {
            fresh |= act_once(map, sk, &lit, k, party);
        }
    }
    for a in 0..n {
        for b in a + 1..n {
            if sk.alive(a)
                && sk.alive(b)
                && crate::mech::sides::feud(sk.faction(a), sk.faction(b))
                && touch(map, sk.pos(a), sk.pos(b))
            {
                brawl(state, map, sk, a, b);
            }
        }
    }
    mingle(map, sk);
    fresh
}

/// 小队每回合攒多少行动值（`rules::queue`）：现在都是一般快（小队还没有带“快”“慢”的来处）。
fn party_speed() -> u32 {
    balance().small_map_speed.normal
}

/// 一组每回合攒多少行动值（`rules::queue`）：带“快”“慢”的按 `balance.small_map_speed`。
fn speed(grp: &crate::data::skirmish::GroupDef) -> u32 {
    let s = &balance().small_map_speed;
    if grp.has(Mod::Fast) {
        s.fast
    } else if grp.has(Mod::Slow) {
        s.slow
    } else {
        s.normal
    }
}

/// 存续条件到了的人倒下（衍生物、召唤物，`rules::lasts`）：宿主是同一张表里的人，容器是组号；
/// 一组的人都倒下了，这一组没了。普通的人一直在，不用扫。
fn expire(sk: &mut Skirmish) {
    let f = &sk.crew.folk;
    if f.lasts.as_slice().iter().all(|l| l.is_always()) {
        return;
    }
    let gone = crate::rules::lasts::expired(
        f.lasts.as_slice(),
        sk.steps,
        |i| {
            let r = Row(i as u32);
            f.hurt.get(r) < 0 || !sk.alive(f.band.get(r) as usize)
        },
        |i, c| f.band.get(Row(i as u32)) == c,
    );
    let mut bands: Vec<usize> = Vec::new();
    for i in gone {
        let r = Row(i as u32);
        sk.crew.folk.hurt.set(r, -1);
        bands.push(sk.crew.folk.band.get(r) as usize);
    }
    for k in bands {
        if sk.alive(k) && foe_hurt(sk, k).iter().all(|&d| d < 0) {
            sk.kill(k);
        }
    }
}

/// 第 `k` 组带的标签：第一个人的定义上的角色标签、组上写的标签、阵营，加上这一趟里得到的。
pub fn tags_of(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Vec<Tag> {
    let grp = &map.groups[k];
    let mut out: Vec<Tag> = grp
        .foes
        .first()
        .and_then(|id| content().def(id))
        .and_then(|d| d.character.as_ref())
        .map(|c| {
            // 特质也是标签（#561，特质组）。
            let traits = c.traits.iter().filter_map(|t| Tag::named(t));
            c.labels.iter().copied().chain(traits).collect()
        })
        .unwrap_or_default();
    out.extend(grp.labels.iter().copied());
    out.extend(faction_of(map, sk, k));
    if k < sk.crew.len() {
        out.extend(sk.crew.status.get(Row(k as u32)).iter().copied());
    }
    // 钱袋空了带“没钱”，做买卖的人货卖完了带“卖光”（按钱袋算，不存）。
    if let Some(start) = purse_start(map, k) {
        let [coin, goods] = purse_of(map, sk, k);
        if coin <= 0 {
            out.extend(Tag::named(hooks::TAG_BROKE));
        }
        if start[1] > 0 && goods <= 0 {
            out.extend(Tag::named(hooks::TAG_SOLD_OUT));
        }
    }
    let mut seen = Vec::with_capacity(out.len());
    out.retain(|t| {
        let fresh = !seen.contains(t);
        seen.push(*t);
        fresh
    });
    out
}

/// 第 `k` 组一天开头的钱和货（`town.json` 的 `purse`，按他带的固定标签取第一行）；没有钱袋是 `None`。
pub fn purse_start(map: &SkirmishDef, k: usize) -> Option<[i32; 2]> {
    let rows = &content().town.purse;
    if rows.is_empty() {
        return None;
    }
    let grp = &map.groups[k];
    let mut fixed: Vec<Tag> = grp
        .foes
        .first()
        .and_then(|id| content().def(id))
        .and_then(|d| d.character.as_ref())
        .map(|c| c.labels.clone())
        .unwrap_or_default();
    fixed.extend(grp.labels.iter().copied());
    fixed.extend(grp.faction);
    rows.iter()
        .find(|r| fixed.iter().any(|t| *t == r.who || t.under(r.who)))
        .map(|r| [r.coin, r.goods])
}

/// 第 `k` 组现在手里的钱和货（还没碰过面的按起始数；没有钱袋是 0）。
pub fn purse_of(map: &SkirmishDef, sk: &Skirmish, k: usize) -> [i32; 2] {
    sk.purse
        .get(k)
        .copied()
        .or_else(|| purse_start(map, k))
        .unwrap_or([0, 0])
}

/// 钱袋按起始数填上（第一次用到时）。
fn fill_purse(map: &SkirmishDef, sk: &mut Skirmish) {
    let n = map.groups.len();
    if sk.purse.len() < n {
        for k in sk.purse.len()..n {
            sk.purse.push(purse_start(map, k).unwrap_or([0, 0]));
        }
    }
}

/// 小队在第 `k` 组的店里买（`buy`）或卖了一件：店主少一件货多一钱，或者多一件货少一钱。
pub fn trade_purse(map: &SkirmishDef, sk: &mut Skirmish, k: usize, buy: bool) {
    fill_purse(map, sk);
    let d = if buy { 1 } else { -1 };
    sk.purse[k][0] += d;
    sk.purse[k][1] -= d;
    sk.stir(k);
}

/// 一天开头：每人的钱和货补到起始数（多的不收）。
fn refill_purse(map: &SkirmishDef, sk: &mut Skirmish) {
    fill_purse(map, sk);
    for k in 0..map.groups.len() {
        let Some(start) = purse_start(map, k) else {
            continue;
        };
        let p = sk.purse[k];
        let up = [p[0].max(start[0]), p[1].max(start[1])];
        if up != p {
            sk.purse[k] = up;
            sk.stir(k);
        }
    }
}

/// 第 `k` 组想去挨着的人（`GroupDef::seek`，按先后取第一种找得到的）：在警戒范围里、或者听说过
/// 他得了这个标签（见闻，多远都去），现在还带着、还在的组站的格子；或者认定他是这个身份的
/// （认错了也去）。没写或没找到是 `None`。
fn sought(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Option<Vec<Cell>> {
    let grp = &map.groups[k];
    let g = map.grid();
    grp.seek.iter().find_map(|want| {
        let cells: Vec<Cell> = (0..map.groups.len())
            .filter(|&j| {
                j != k
                    && sk.alive(j)
                    && (((g.manhattan(sk.pos(k), sk.pos(j)) <= grp.alert
                        || heard_of(sk, k, j, *want))
                        && known_tag(sk, k, j, *want, &tags_of(map, sk, j)))
                        || believes_is(sk, k, j, *want))
            })
            .map(|j| sk.pos(j))
            .collect();
        (!cells.is_empty()).then_some(cells)
    })
}

/// 这张图现在是一天里的哪一段，翻好的名字（`daypart.<id>.name`）。图上没有地点的不算日夜。
pub fn day_part(map: &SkirmishDef, sk: &Skirmish) -> Option<String> {
    if map.places.is_empty() {
        return None;
    }
    let p = content().town.part(sk.steps)?;
    Some(t!(&format!("daypart.{}.name", p.id)))
}

/// 第 `k` 组照日程这一段该去的地点里能站的格子（`town.json` 的 `routines`，按先后取第一行
/// 对得上的）；回家只回自己家（`home`）。没有日夜、没有对得上的行、地图上没这种地点是 `None`。
fn routine(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Option<Vec<Cell>> {
    let town = &content().town;
    let part = town.part(sk.steps)?;
    let tags = tags_of(map, sk, k);
    let grid = map.grid();
    let home = map.groups[k].home.and_then(|[x, y]| grid.idx(x, y));
    let row = town.routines.iter().find(|r| {
        r.part.as_ref().is_none_or(|p| *p == part.id)
            && tags.iter().any(|t| *t == r.who || t.under(r.who))
    })?;
    let go = row.go?;
    let cells = match home.map(|h| map.place_cells(go, Some(h))) {
        Some(c) if !c.is_empty() => c,
        _ => map.place_cells(go, None),
    };
    (!cells.is_empty()).then_some(cells)
}

/// 小队看得到的第 `j` 组的标签：看不出来的那些（`hidden`）要小队听说过才有。
pub fn shown_tags(map: &SkirmishDef, sk: &Skirmish, j: usize) -> Vec<Tag> {
    let all = tags_of(map, sk, j);
    let party = map.groups.len();
    all.iter()
        .copied()
        .filter(|&t| known_tag(sk, party, j, t, &all))
        .collect()
}

/// 第 `k` 组知道的镇上的事，按知道的先后，每条一句：自己看见的，或者从谁那里听说的。
/// 见闻里的一条说成一句话：发生了什么（那一行的 `mingle.<id>.text`）、“谁成了什么”“谁不再是
/// 什么”“谁被押走了”（`claim.<谓语>`）。
pub fn claim_text(map: &SkirmishDef, claims: &crate::mech::state::Claims, f: Fact) -> String {
    let Some(st) = claims.get(f.what) else {
        return String::new();
    };
    let name = |r: Role| match st.part(r) {
        Some(Term::Noun(k)) if (*k as usize) < map.groups.len() => group_name(map, *k as usize),
        _ => String::new(),
    };
    let who = name(Role::S);
    if st.verb == Pred::Met {
        let row = match st.part(Role::By) {
            Some(Term::N(r)) => content().town.mingle.get(*r as usize),
            _ => None,
        };
        return row
            .map(|m| t!(&format!("mingle.{}.text", m.id), a = who, b = name(Role::O)))
            .unwrap_or_default();
    }
    let what = match st.part(Role::O) {
        Some(Term::Sign(t)) => t.name(),
        _ => String::new(),
    };
    let verb = match st.verb {
        Pred::Has => "has",
        Pred::Left => "left",
        Pred::Is => "is",
        Pred::Met => unreachable!(),
        // 场合（#560）：还不进见闻。
        Pred::Doubt
        | Pred::Ground
        | Pred::Put
        | Pred::Rest
        | Pred::Saw
        | Pred::Landed
        | Pred::Carry
        | Pred::Enter
        | Pred::RoundStart
        | Pred::AllyTargeted
        | Pred::AllyHit
        | Pred::AllyLowHp
        | Pred::Consumed
        | Pred::Tick
        | Pred::Hit
        | Pred::Tagged
        | Pred::ShieldBroken
        | Pred::Overflow => return String::new(),
    };
    let not = if f.holds { "" } else { "_not" };
    t!(&format!("claim.{verb}{not}"), s = who, o = what)
}

pub fn lore_lines(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Vec<String> {
    lore_split(map, sk, k).1
}

/// 第 `k` 组认定的事（见闻里落在语法排斥位上的那些：谁是什么身份……），每条一句，带着怎么
/// 知道的。别人说起他自己的，不算他认定的，留在 [`lore_lines`] 里。
pub fn belief_lines(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Vec<String> {
    lore_split(map, sk, k).0
}

/// 见闻分两份：认定的事、其余知道的事，各按知道的先后。
fn lore_split(map: &SkirmishDef, sk: &Skirmish, k: usize) -> (Vec<String>, Vec<String>) {
    let grammar = &content().claims;
    let mut beliefs = Vec::new();
    let mut rest = Vec::new();
    for h in sk.crew.cast.lore.of(Row(k as u32)) {
        let st = sk.claims.get(h.fact.what);
        let nouns: Vec<u32> = st
            .map(|st| {
                st.roles
                    .values()
                    .filter_map(|t| match t {
                        Term::Noun(n) => Some(*n),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let exclusive = st.is_some_and(|st| {
            grammar
                .verbs
                .get(&st.verb)
                .is_some_and(|slots| slots.iter().any(|sl| sl.only))
        });
        let about_me = nouns.contains(&(k as u32));
        let what = claim_text(map, &sk.claims, h.fact);
        // 说的人就是这件事里的人：不写“听某某说某某……”，只写听说。
        let from = h
            .from
            .filter(|Row(f)| (*f as usize) < map.groups.len() && !nouns.contains(f));
        let how = match from {
            Some(Row(f)) => t!(
                "chat.heard_from",
                what = what,
                from = group_name(map, f as usize)
            ),
            None if h.how == crate::rules::lore::How::Told => t!("chat.heard", what = what),
            None => t!("chat.heard_saw", what = what),
        };
        if exclusive && !about_me {
            beliefs.push(how);
        } else {
            rest.push(how);
        }
    }
    (beliefs, rest)
}

/// 第 `k` 组认不认得出第 `j` 组身上的 `tag`（`j` 的标签是 `tags`），按 `rules::reveal` 读：看得出来
/// 的标签带着就认得出；看不出来的（`town.json` 的 `hidden`）还要听说过他是怎么得的。领头的人盖着
/// （伪装）时只露盖面上的，现在的内容没有盖着的人。
fn known_tag(sk: &Skirmish, k: usize, j: usize, tag: Tag, tags: &[Tag]) -> bool {
    let face = sk
        .people(j)
        .next()
        .map_or(Face::Up, |p| sk.crew.folk.face.get(p));
    tags.contains(&tag) && reveal::shows(tag, face, &Looker { sk, k, j })
}

/// 第 `k` 组看第 `j` 组。
struct Looker<'a> {
    sk: &'a Skirmish,
    k: usize,
    j: usize,
}

impl reveal::Sight<Tag> for Looker<'_> {
    fn cover(&self, _tag: Tag) -> bool {
        false
    }
    fn secret(&self, tag: Tag) -> bool {
        tag.is_hidden()
    }
    fn knows_what(&self) -> bool {
        self.k == self.j
    }
    fn knows_tag(&self, tag: Tag) -> bool {
        heard_of(self.sk, self.k, self.j, tag)
    }
}

/// 第 `k` 组知不知道第 `j` 组在镇上的哪件事里得了 `tag`（自己看见的、听人说的都算）。
fn heard_of(sk: &Skirmish, k: usize, j: usize, tag: Tag) -> bool {
    let Some(what) = sk.claims.find(&has(j, tag)) else {
        return false;
    };
    // 后知道的算数（先看见得了、后看见去掉）。
    sk.crew
        .cast
        .lore
        .of(Row(k as u32))
        .iter()
        .rev()
        .find(|h| h.fact.what == what)
        .is_some_and(|h| h.fact.holds)
}

/// 挨着的两组不敌对的人按反应表里“挨着”的行来一下（一对人挑第一条对得上的、这一趟还没发生过
/// 的；一边带 `a`、另一边带 `b`）：得到、去掉标签，被押走的离开这张图；记进 `chatter`。
fn mingle(map: &SkirmishDef, sk: &mut Skirmish) {
    let rules = &content().town.mingle;
    if rules.is_empty() {
        return;
    }
    tick_timers(map, sk);
    let n = map.groups.len();
    // 只看至少一边变了的那几对：两边都没变的，结果和上次看它时一样（没碰上新的，也没有新事可说）。
    // 这一轮里变了的记进下一轮，也让这一轮后面的对子看它。
    let hot: Option<Vec<u32>> = sk
        .crew
        .stir
        .replace(Default::default())
        .map(|mut d| d.take());
    let was = |k: usize| {
        hot.as_ref()
            .is_none_or(|h| h.binary_search(&(k as u32)).is_ok())
    };
    for x in 0..n {
        for y in x + 1..n {
            let now = |sk: &Skirmish, k: usize| {
                was(k) || sk.crew.stir.as_ref().is_some_and(|d| d.is_marked(k as u32))
            };
            if !(now(sk, x) || now(sk, y))
                || !sk.alive(x)
                || !sk.alive(y)
                || !touch(map, sk.pos(x), sk.pos(y))
                || crate::mech::sides::between(sk.faction(x), sk.faction(y)) == Stance::Hostile
            {
                continue;
            }
            let (tx, ty) = (tags_of(map, sk, x), tags_of(map, sk, y));
            // 这一对人碰上的第一条：行是反应表里“挨着”的行，碰面的那一边只有 `y`；哪边带 `a`
            // 由标签定，同一对人同一条只发生一次。
            let hit = {
                let met = &sk.met;
                let scene = react::scene(
                    || rules.iter().enumerate(),
                    |_, _| true,
                    |_| std::iter::once(y),
                    |(r, m), x, y| {
                        if m.seen.is_some() {
                            return None;
                        }
                        let pair = if known_tag(sk, y, x, m.a, &tx) && known_tag(sk, x, y, m.b, &ty)
                        {
                            (x, y)
                        } else if known_tag(sk, x, y, m.a, &ty) && known_tag(sk, y, x, m.b, &tx) {
                            (y, x)
                        } else {
                            return None;
                        };
                        let key = (pair.0 as u16, pair.1 as u16);
                        let (ta, tb) = if pair.0 == x { (&tx, &ty) } else { (&ty, &tx) };
                        if !m.when.iter().all(|c| met_if(sk, c, pair.0, pair.1, ta, tb)) {
                            return None;
                        }
                        let fresh = if m.cd == 0 {
                            met.count(key, r as u16, ()) == 0
                        } else {
                            sk.timers
                                .last
                                .iter()
                                .find(|l| (l.0, l.1, l.2) == (key.0, key.1, r as u16))
                                .is_none_or(|l| sk.steps >= l.3 + m.cd)
                        };
                        fresh.then_some(pair)
                    },
                );
                let first = react::read(&scene, x, react::Count::First)
                    .next()
                    .map(|h| (h.row.0, h.with));
                first
            };
            if let Some((r, (a, b))) = hit {
                happen(map, sk, r, a, b, None);
            }
            // 挨着的两个人看见对方的身份（排斥位上看得出的标签），再互相说自己知道的事。
            if sk.alive(x) && sk.alive(y) {
                observe(map, sk, x, y);
                observe(map, sk, y, x);
                let at = sk.steps as i64;
                let woke = actor::meet(&mut Mind::idle(sk), at, Row(x as u32), Row(y as u32));
                for r in woke {
                    sk.stir(r.idx());
                }
            }
        }
    }
}

/// 第 `k` 组挨着第 `j` 组，看见他身上认得出的、落在某个排斥位上的标签（身份……），记成
/// “`j` 是这个”：和自己认定的不一样就是听到矛盾的说法（[`Mind::revises`]）。
fn observe(map: &SkirmishDef, sk: &mut Skirmish, k: usize, j: usize) {
    let tags = tags_of(map, sk, j);
    let mut seen = Vec::new();
    for (&verb, slots) in &content().claims.verbs {
        for sl in slots.iter().filter(|sl| sl.only) {
            let Some(fam) = sl.of else { continue };
            for &t in &tags {
                if t.under(fam) && known_tag(sk, k, j, t, &tags) {
                    seen.push(
                        Statement::new(verb)
                            .with(Role::S, Term::Noun(j as u32))
                            .with(sl.role, Term::Sign(t)),
                    );
                }
            }
        }
    }
    let at = sk.steps as i64;
    for st in seen {
        let (what, about) = sk.claims.said(&content().claims, st);
        let fact = Fact {
            what,
            about,
            holds: true,
        };
        let held = sk
            .crew
            .cast
            .lore
            .on(Row(k as u32), about)
            .map(|h| h.fact)
            .filter(|f| *f != fact);
        let changed = actor::see(&mut Mind::idle(sk), at, Row(k as u32), fact);
        if changed {
            sk.stir(k);
        }
        // 看见的和认定的对不上：改了记一条；没改的同一件事只记一次（挨着每回合都会再看见）。
        if let Some(held) = held {
            let what = crate::mech::state::ChatKind::Doubt {
                group: k as u16,
                held,
                seen: fact,
                kept: !changed,
            };
            if changed || !sk.chatter.iter().any(|c| c.what == what) {
                sk.chatter.push(crate::mech::state::Chat {
                    step: sk.steps,
                    cause: None,
                    at: None,
                    what,
                });
            }
        }
    }
}

/// 碰面行的一条条件（[`crate::data::skirmish::MetIf`]）：甲是 `a`、乙是 `b`，标签是 `ta`、`tb`。
fn met_if(
    sk: &Skirmish,
    c: &crate::data::skirmish::MetIf,
    a: usize,
    b: usize,
    ta: &[Tag],
    tb: &[Tag],
) -> bool {
    let (me, other, tags) = match c.who {
        MetWho::A => (a, b, ta),
        MetWho::B => (b, a, tb),
    };
    c.has.iter().all(|t| tags.contains(t))
        && !c.lacks.iter().any(|t| tags.contains(t))
        && (c.knows.is_empty() || knows_did(sk, me, other, &c.knows))
}

/// 第 `k` 组知道（看见或听说）第 `j` 组做过 `rows` 里的某件事（碰面行的 id，`j` 是做事的甲）。
pub fn knows_did(sk: &Skirmish, k: usize, j: usize, rows: &[String]) -> bool {
    let mingle = &content().town.mingle;
    sk.crew
        .cast
        .lore
        .of(Row(k as u32))
        .iter()
        .filter(|h| h.fact.holds)
        .filter_map(|h| sk.claims.get(h.fact.what))
        .any(|st| {
            st.verb == Pred::Met
                && st.part(Role::S) == Some(&Term::Noun(j as u32))
                && matches!(st.part(Role::By), Some(Term::N(r))
                    if mingle.get(*r as usize).is_some_and(|m| rows.contains(&m.id)))
        })
}

/// 第 `k` 组认定第 `j` 组是 `tag`（见闻里“`j` 是 `tag`”成立；对不对不管）。
fn believes_is(sk: &Skirmish, k: usize, j: usize, tag: Tag) -> bool {
    let st = Statement::new(Pred::Is)
        .with(Role::S, Term::Noun(j as u32))
        .with(Role::O, Term::Sign(tag));
    let Some(what) = sk.claims.find(&st) else {
        return false;
    };
    sk.crew
        .cast
        .lore
        .of(Row(k as u32))
        .iter()
        .any(|h| h.fact.what == what && h.fact.holds)
}

/// “第 `who` 组带着 `tag`”。
fn has(who: usize, tag: Tag) -> Statement {
    Statement::new(Pred::Has)
        .with(Role::S, Term::Noun(who as u32))
        .with(Role::O, Term::Sign(tag))
}

/// 到点的事：到期的标签去掉（这一趟得到的）、押走的人到期回到原处（原处有人就等下一步）。
fn tick_timers(map: &SkirmishDef, sk: &mut Skirmish) {
    let now = sk.steps;
    let day = content().town.day;
    if day > 0 && now > 0 && now % day == 0 {
        refill_purse(map, sk);
    }
    let due: Vec<(u16, Tag)> = sk
        .timers
        .until
        .iter()
        .filter(|u| u.2 <= now)
        .map(|u| (u.0, u.1))
        .collect();
    sk.timers.until.retain(|u| u.2 > now);
    for (k, t) in due {
        sk.crew.status.get_mut(Row(k as u32)).retain(|x| *x != t);
        sk.gave.retain(|&(g, x, _)| !(g == k && x == t));
        sk.stir(k as usize);
    }
    let n = map.groups.len();
    let mut keep = Vec::new();
    for (k, at) in std::mem::take(&mut sk.timers.back) {
        let Some(home) = map.cell(k as usize) else {
            continue;
        };
        let taken = (0..n).any(|j| sk.alive(j) && sk.pos(j) == home) || sk.at == Some(home);
        if at > now || taken {
            keep.push((k, at));
            continue;
        }
        sk.crew.alive.set(Row(k as u32), true);
        sk.set_pos(k as usize, home);
        // 醒过来、放回来的人不再记仇。
        sk.crew
            .status
            .get_mut(Row(k as u32))
            .retain(|t| t.id() != hooks::TAG_FEUD);
        sk.stir(k as usize);
    }
    sk.timers.back = keep;
}

/// 反应表“挨着”的第 `r` 行在带 `a` 的组和带 `b` 的组之间发生：改标签、押走，记进 `chatter`；
/// 两个当事人和离得近的人（`lore_sight`，含小队）都看见了，各记下这件事说明的几句话（谁有了、
/// 没了哪个标签，谁被押走了）。
/// `by` 给了就是起因（旁观行：看见的那件事），不给按两边身上前面的事给的标签找。
fn happen(map: &SkirmishDef, sk: &mut Skirmish, r: usize, a: usize, b: usize, by: Option<u32>) {
    let m = &content().town.mingle[r];
    let (pa, pb) = (sk.pos(a), sk.pos(b));
    sk.met.note((a as u16, b as u16), r as u16, ());
    // 起因：哪一边对上这一行的标签是前面哪件事给的（取最近的一件）。
    let fits = |t: Tag, want: Tag| t == want || t.under(want);
    let cause = sk
        .gave
        .iter()
        .filter(|&&(k, t, _)| {
            (k as usize == a && fits(t, m.a)) || (k as usize == b && fits(t, m.b))
        })
        .map(|&(_, _, i)| i)
        .max();
    // 按“知道”来的：起因是知道的那件事（最近的一件）。
    let known = m
        .when
        .iter()
        .filter(|w| !w.knows.is_empty())
        .filter_map(|w| {
            let doer = match w.who {
                MetWho::A => b,
                MetWho::B => a,
            };
            sk.chatter.iter().rposition(|c| {
                matches!(c.what, crate::mech::state::ChatKind::Mingle { rule, a: x, .. }
                    if x as usize == doer
                        && content().town.mingle.get(rule as usize).is_some_and(|k| w.knows.contains(&k.id)))
            })
        })
        .max()
        .map(|i| i as u32);
    let cause = by.or(cause.max(known));
    let me = sk.chatter.len() as u32;
    let now = sk.steps;
    for (who, gets, lasts) in [(a, &m.a_gets, m.a_for), (b, &m.b_gets, m.b_for)] {
        for &t in gets {
            sk.gave.retain(|&(k, x, _)| !(k as usize == who && x == t));
            sk.gave.push((who as u16, t, me));
            sk.timers
                .until
                .retain(|&(k, x, _)| !(k as usize == who && x == t));
            if lasts > 0 {
                sk.timers.until.push((who as u16, t, now + lasts));
            }
        }
    }
    if m.cd > 0 {
        let key = (a as u16, b as u16, r as u16);
        sk.timers.last.retain(|l| (l.0, l.1, l.2) != key);
        sk.timers.last.push((key.0, key.1, key.2, now));
    }
    for (who, leaves, back) in [(a, m.a_leaves, m.a_back), (b, m.b_leaves, m.b_back)] {
        if leaves && back > 0 {
            sk.timers.back.push((who as u16, now + back));
        }
    }
    for (who, gets) in [(a, &m.a_gets), (b, &m.b_gets)] {
        for t in gets {
            let held = sk.crew.status.get_mut(Row(who as u32));
            // 只能一个的组（#558）：换掉同组的旧标签。
            held.retain(|x| !t.rivals(*x));
            if !held.contains(t) {
                held.push(*t);
            }
        }
    }
    sk.crew
        .status
        .get_mut(Row(a as u32))
        .retain(|t| !m.a_loses.contains(t));
    sk.crew
        .status
        .get_mut(Row(b as u32))
        .retain(|t| !m.b_loses.contains(t));
    // 钱和货：手里不够就给剩下的；不做买卖的人拿到货当场用掉。钱袋刚空的记下是这件事弄空的。
    if m.a_pays != 0 || m.b_pays != 0 || m.a_hands != 0 || m.b_hands != 0 {
        fill_purse(map, sk);
        for (from, to, pays, hands) in [(a, b, m.a_pays, m.a_hands), (b, a, m.b_pays, m.b_hands)] {
            for (slot, n) in [(0, pays), (1, hands)] {
                let moved = n.min(sk.purse[from][slot]).max(0);
                if moved == 0 {
                    continue;
                }
                sk.purse[from][slot] -= moved;
                let keeps = slot == 0 || purse_start(map, to).is_some_and(|p| p[1] > 0);
                if keeps {
                    sk.purse[to][slot] += moved;
                }
                if sk.purse[from][slot] == 0 {
                    let tag = if slot == 0 {
                        hooks::TAG_BROKE
                    } else {
                        hooks::TAG_SOLD_OUT
                    };
                    if let Some(t) = Tag::named(tag) {
                        sk.gave.retain(|&(k, x, _)| !(k as usize == from && x == t));
                        sk.gave.push((from as u16, t, me));
                    }
                }
            }
        }
    }
    sk.stir(a);
    sk.stir(b);
    if m.a_leaves {
        sk.kill(a);
    }
    if m.b_leaves {
        sk.kill(b);
    }
    sk.chatter.push(crate::mech::state::Chat {
        step: sk.steps,
        cause,
        at: Some(pa),
        what: crate::mech::state::ChatKind::Mingle {
            rule: r as u16,
            a: a as u16,
            b: b as u16,
        },
    });
    // 看见的人记下这件事，和它让谁有了、没了哪个标签，谁被押走了（一件事几句话）。
    // 没有结果的事（打招呼、打牌……）不记：记了会把要紧的见闻挤掉，传出去也只是复读。
    let mut facts: Vec<Fact> = Vec::new();
    let mut say = |sk: &mut Skirmish, s: Statement, holds: bool| {
        let (what, about) = sk.claims.said(&content().claims, s);
        facts.push(Fact { what, about, holds });
    };
    if !m.idle() {
        say(
            sk,
            Statement::new(Pred::Met)
                .with(Role::S, Term::Noun(a as u32))
                .with(Role::O, Term::Noun(b as u32))
                .with(Role::By, Term::N(r as i32)),
            true,
        );
    }
    for (who, gets, loses, leaves) in [
        (a, &m.a_gets, &m.a_loses, m.a_leaves),
        (b, &m.b_gets, &m.b_loses, m.b_leaves),
    ] {
        for &t in gets {
            say(sk, has(who, t), true);
        }
        for &t in loses {
            say(sk, has(who, t), false);
        }
        if leaves {
            say(
                sk,
                Statement::new(Pred::Left).with(Role::S, Term::Noun(who as u32)),
                true,
            );
        }
    }
    let n = map.groups.len();
    let g = map.grid();
    let sight = crate::data::balance().lore_sight;
    let near = |c: Cell| g.manhattan(c, pa) <= sight || g.manhattan(c, pb) <= sight;
    let saw: Vec<bool> = (0..n)
        .map(|k| k == a || k == b || (sk.alive(k) && near(sk.pos(k))))
        .collect();
    let party = sk.at.is_some_and(near);
    let at = sk.steps as i64;
    let mut mind = Mind::idle(sk);
    let mut learned = Vec::new();
    for &fact in &facts {
        for k in 0..n {
            if saw[k] && actor::see(&mut mind, at, Row(k as u32), fact) && !learned.contains(&k) {
                learned.push(k);
            }
        }
        if party {
            actor::see(&mut mind, at, Row(n as u32), fact);
        }
    }
    for k in learned {
        sk.stir(k);
    }
    if m.seen.is_none() && sk.alive(a) {
        witness(map, sk, &m.id, a, pa, Some(me));
    }
}

/// 有人看见第 `doer` 组在 `at` 做了 `of` 那件事（碰面行的 id，或者 `provoke`）：反应表里旁观的
/// 行（[`crate::data::skirmish::MetRow::seen`]），按表里的先后，每个离得够近、看得见的人对上第一条
/// 就来一次（甲是看见的人，乙是做事的人）。`cause` 是看见的那件事。
fn witness(
    map: &SkirmishDef,
    sk: &mut Skirmish,
    of: &str,
    doer: usize,
    at: Cell,
    cause: Option<u32>,
) {
    let rules = &content().town.mingle;
    let g = map.grid();
    let fits = |tags: &[Tag], want: Tag| tags.iter().any(|&t| t == want || t.under(want));
    for c in 0..map.groups.len() {
        if c == doer || !sk.alive(c) || !sk.alive(doer) {
            continue;
        }
        let pc = sk.pos(c);
        let (tc, td) = (tags_of(map, sk, c), tags_of(map, sk, doer));
        let hit = rules.iter().enumerate().find(|(r, m)| {
            let Some(s) = &m.seen else { return false };
            s.of == of
                && g.manhattan(pc, at) <= s.near
                && fits(&tc, m.a)
                && fits(&td, m.b)
                && known_tag(sk, c, doer, m.b, &td)
                && m.when.iter().all(|w| met_if(sk, w, c, doer, &tc, &td))
                && sk
                    .timers
                    .last
                    .iter()
                    .find(|l| (l.0, l.1, l.2) == (c as u16, doer as u16, *r as u16))
                    .is_none_or(|l| m.cd > 0 && sk.steps >= l.3 + m.cd)
                && (m.cd > 0 || sk.met.count((c as u16, doer as u16), *r as u16, ()) == 0)
                && clear_line(map, sk, pc, at)
        });
        if let Some((r, _)) = hit {
            happen(map, sk, r, c, doer, cause);
        }
    }
}

/// 每一格亮不亮（按行）：带“亮”（[`hooks::TAG_LIT`]）的格子，路灯、篝火、闪光的光环给的
/// （[`given`]；到期的道具不算，墙和路障挡光）。
pub fn light_mask(map: &SkirmishDef, sk: &Skirmish) -> Vec<bool> {
    match Tag::named(hooks::TAG_LIT) {
        Some(lit) => given(map, sk, lit),
        None => vec![false; map.grid().tiles()],
    }
}

/// 优先表的一行：多急（表里越靠前越急）和想做的事。
#[derive(Copy, Clone)]
struct Line(u8, Motive);

impl Urgent for Line {
    fn urgency(&self) -> u8 {
        self.0
    }
}

/// 挑这一回合想做的事要看的：地图、哪些格亮、地上的诱饵。
struct Ctx<'a> {
    map: &'a SkirmishDef,
    lit: &'a [bool],
    decoys: Vec<Cell>,
}

impl Ctx<'_> {
    /// 第 `k` 组眼下做不做得成优先表的第 `m` 行：条件都成立、去处找得到的话朝哪几格（空的是不用
    /// 走向哪里）。
    fn goals(&self, sk: &Skirmish, k: usize, m: Motive) -> Option<Vec<Cell>> {
        let grp = &self.map.groups[k];
        let here = sk.pos(k);
        let roused = sk.crew.roused.get(Row(k as u32));
        let row = m.row();
        let w = &row.when;
        if let Some(t) = w.has {
            if !grp.has_way(t) && !tags_of(self.map, sk, k).contains(&t) {
                return None;
            }
        }
        if let Some(t) = w.on {
            let lit = Tag::named(crate::data::hooks::TAG_LIT) == Some(t) && self.lit[here as usize];
            let ground =
                terrain_at(self.map, sk, here).is_some_and(|d| d.tags.iter().any(|(x, _)| *x == t));
            if !lit && !ground {
                return None;
            }
        }
        if w.roused && !roused {
            return None;
        }
        // 参战条件当优先表的一行（`rules::sides::joins`）：被惊动就是“附近有敌对的”，领头的人
        // 的参战条件说该打才追。
        if w.joins
            && !sk.people(k).next().is_some_and(|p| {
                crate::mech::sides::joins(
                    &sk.crew.folk.def[p.idx()],
                    &crate::rules::sides::Seen {
                        hostile_near: true,
                        ..Default::default()
                    },
                )
            })
        {
            return None;
        }
        match row.go {
            Gait::Decoy => (!self.decoys.is_empty()).then(|| self.decoys.clone()),
            Gait::Noise => sk.heard(k).map(|x| vec![x]),
            Gait::Look => look(self.map, sk, k),
            Gait::Follow => follow(self.map, sk, k),
            Gait::Seek => sought(self.map, sk, k),
            Gait::Routine => routine(self.map, sk, k),
            Gait::Stay
            | Gait::Dark
            | Gait::Flee
            | Gait::Chase
            | Gait::Wander
            | Gait::Prey
            | Gait::Light
            | Gait::Swarm
            | Gait::Patrol => Some(Vec::new()),
        }
    }
}

/// 小地图上的人怎么过日子（`rules::actor::Life`）：见闻和碰面照规则层的走，挑事按 `motives.json`
/// 的优先表。`ctx` 是空的时候只看见、碰面，不挑事。
struct Mind<'a> {
    sk: &'a mut Skirmish,
    ctx: Option<&'a Ctx<'a>>,
}

impl<'a> Mind<'a> {
    fn idle(sk: &'a mut Skirmish) -> Self {
        Mind { sk, ctx: None }
    }
}

impl Life for Mind<'_> {
    type Fact = Fact;
    type Act = Motive;
    type Target = Cell;

    fn cast(&self) -> &Cast<Fact, Motive, Cell> {
        &self.sk.crew.cast
    }

    fn cast_mut(&mut self) -> &mut Cast<Fact, Motive, Cell> {
        &mut self.sk.crew.cast
    }

    /// 反应表“听到矛盾的说法”的行（按先后，第一条对得上听的人身上标签的）说改不改；没有
    /// 对得上的：亲眼看见的不信别人说的，其余换成后知道的。
    fn revises(
        &self,
        who: Row,
        old: &crate::rules::lore::Heard<Fact>,
        new: &crate::rules::lore::Heard<Fact>,
    ) -> bool {
        use crate::rules::lore::How;
        let k = who.idx();
        if let Some(map) = self.sk.def().filter(|m| k < m.groups.len()) {
            let tags = tags_of(map, self.sk, k);
            let row = content().reactions.iter().find_map(|r| match &r.row {
                crate::data::ReactionRow::Doubt(d)
                    if d.who.held_in().chain([d.who]).any(|t| tags.contains(&t)) =>
                {
                    Some(d)
                }
                _ => None,
            });
            if let Some(d) = row {
                return !d.keep;
            }
        }
        !(old.how == How::Saw && new.how == How::Told)
    }

    fn choose(&self, t: i64, who: Row, current: Option<u8>) -> Option<Commit<Motive, Cell>> {
        let ctx = self.ctx?;
        let k = who.idx();
        let table = &content().motives;
        let scene = react::scene(
            || {
                table
                    .iter()
                    .enumerate()
                    .map(|(i, _)| Line((table.len() - i) as u8, Motive(i as u8)))
            },
            |_, _| true,
            |_| std::iter::once(k),
            |Line(_, m), _, _| ctx.goals(self.sk, k, m),
        );
        let first = agenda::pick(&scene, k, current).map(|h| Commit {
            act: h.row.1,
            target: h.with.first().copied().unwrap_or(Cell::MAX),
            urgency: h.row.0,
            since: t,
        });
        first
    }
}

/// 第 `k` 组动一次（[`foes_act`] 里每组每回合一到两次）。返回它是不是这一下新被惊动。
/// `party` 是小队站的格子；在外面看着（[`observe`]）时没有，谁也不会被小队惊动。
fn act_once(
    map: &SkirmishDef,
    sk: &mut Skirmish,
    lit_all: &[bool],
    k: usize,
    party: Option<Cell>,
) -> bool {
    let lit = |c: Cell| lit_all[c as usize];
    let g = map.grid();
    let n = map.groups.len();
    let grp = &map.groups[k];
    let here = sk.pos(k);
    let d = party.map_or(i32::MAX, |p| g.manhattan(here, p));
    let mut fresh = false;
    // 隔着墙看不见小队，不会被惊动。
    if party.is_some_and(|party| {
        grp.act != Act::Guard
            && !sk.crew.roused.get(Row(k as u32))
            && d <= grp.alert
            && foe(map, sk, k)
            && clear_line(map, sk, here, party)
    }) {
        sk.crew.roused.set(Row(k as u32), true);
        fresh = true;
        sk.crew.heard.set(Row(k as u32), None);
    }
    // 地上还在的诱饵（优先表 `go: decoy` 的去处）。
    let decoys: Vec<Cell> = {
        sk.marks
            .iter()
            .filter(|m| {
                active(sk, m.until)
                    && matches!(
                        content().kit(&m.item).and_then(|k| k.effect.as_ref()),
                        Some(KitUse::Decoy { .. })
                    )
            })
            .map(|m| m.cell)
            .collect()
    };
    // 这一回合想做的事：`motives.json` 的优先表按先后挑第一件做得成的（`rules::actor` 的挑法，
    // 每回合重挑，手上不留承诺）。开打、远程、贴身不在表里（`engage`）。
    let ctx = Ctx {
        map,
        lit: lit_all,
        decoys,
    };
    let who = Row(k as u32);
    sk.crew.cast.agenda.clear(who);
    let t = sk.steps as i64;
    actor::rethink(
        &mut Mind {
            sk,
            ctx: Some(&ctx),
        },
        t,
        who,
    );
    let chosen = sk
        .crew
        .cast
        .agenda
        .of(who)
        .map(|c| (c.act, ctx.goals(sk, k, c.act).unwrap_or_default()));
    let chosen = chosen.map(|(m, at)| (m.row().go, at));
    let next = match chosen {
        None | Some((Gait::Stay, _)) => None,
        // 怕光的站在亮处：先往最近的暗格退一格。
        Some((Gait::Dark, _)) => first_step(map, sk, lit, k, |c| !lit(c)),
        Some((Gait::Decoy, decoys)) => {
            if decoys.iter().any(|&c| near1(map, here, c)) {
                None
            } else {
                first_step(map, sk, lit, k, |c| {
                    decoys.iter().any(|&p| near1(map, c, p))
                })
            }
        }
        // 胆小：往离小队更远的一格跑（没有就站着）。
        Some((Gait::Flee, _)) => match party {
            Some(party) if d > 1 => first_step(map, sk, lit, k, |c| g.manhattan(c, party) > d),
            _ => None,
        },
        Some((Gait::Chase, _)) => match party {
            Some(party) if d > 1 => {
                step_toward(map, sk, lit, k, |c| touch(map, c, party), Some(party))
            }
            _ => None,
        },
        Some((Gait::Noise, at)) => {
            let x = at[0];
            if near1(map, here, x) {
                sk.crew.heard.set(Row(k as u32), None);
                None
            } else {
                first_step(map, sk, lit, k, |c| near1(map, c, x))
            }
        }
        Some((Gait::Look | Gait::Follow, goals)) => {
            if goals.iter().any(|&c| near1(map, here, c)) {
                None
            } else {
                first_step(map, sk, lit, k, |c| goals.iter().any(|&p| near1(map, c, p)))
            }
        }
        Some((Gait::Seek, goals)) => {
            if goals.iter().any(|&c| touch(map, here, c)) {
                None
            } else {
                first_step(map, sk, lit, k, |c| goals.iter().any(|&p| touch(map, c, p)))
            }
        }
        // 日程：没到就往那块地点走，到了在里面走动（同闲逛的挑法，不出这块）。
        Some((Gait::Routine, goals)) => {
            if goals.contains(&here) {
                let open: Vec<Cell> = g
                    .neighbors(here)
                    .filter(|&c| {
                        goals.contains(&c)
                            && map.passable(here, c)
                            && !barred(sk, c)
                            && sk.at != Some(c)
                            && !(0..n).any(|j| j != k && sk.alive(j) && sk.pos(j) == c)
                    })
                    .collect();
                let pick = (sk.steps as usize).wrapping_add(k * k) % (open.len() + 1);
                open.get(pick).copied()
            } else {
                first_step(map, sk, lit, k, |c| goals.contains(&c))
            }
        }
        Some((Gait::Wander, _)) => {
            let open: Vec<Cell> = g
                .neighbors(here)
                .filter(|&c| {
                    map.ground(c) != Ground::Wall
                        && map.passable(here, c)
                        && !barred(sk, c)
                        && sk.at != Some(c)
                        && !(0..n).any(|j| j != k && sk.alive(j) && sk.pos(j) == c)
                })
                .collect();
            // 按步数和组号挑一格（同一局重放一样）；有一份机会站着不动。
            let pick = (sk.steps as usize).wrapping_add(k * k) % (open.len() + 1);
            open.get(pick).copied()
        }
        Some((Gait::Prey, _)) => {
            let prey: Vec<Cell> = (0..n)
                .filter(|&j| {
                    j != k && sk.alive(j) && crate::mech::sides::feud(sk.faction(k), sk.faction(j))
                })
                .map(|j| sk.pos(j))
                .collect();
            if prey.iter().any(|&c| touch(map, here, c)) {
                None
            } else {
                first_step(map, sk, lit, k, |c| prey.iter().any(|&p| touch(map, c, p)))
            }
        }
        Some((Gait::Light, _)) => {
            if lit(here) {
                None
            } else {
                first_step(map, sk, lit, k, |c| lit(c))
            }
        }
        Some((Gait::Swarm, _)) => {
            let kin: Vec<Cell> = (0..n)
                .filter(|&j| {
                    j != k
                        && sk.alive(j)
                        && grp.kin(&map.groups[j])
                        && g.manhattan(here, sk.pos(j)) <= grp.alert
                })
                .map(|j| sk.pos(j))
                .collect();
            if kin.is_empty() || kin.iter().any(|&c| touch(map, here, c)) {
                None
            } else {
                first_step(map, sk, lit, k, |c| kin.iter().any(|&p| touch(map, c, p)))
            }
        }
        Some((Gait::Patrol, _)) => {
            let point = |i: usize| match grp.route.get(i) {
                Some(&[x, y]) => g.idx(x, y),
                None => map.cell(k),
            };
            let mut leg = sk.crew.leg.get(Row(k as u32)) as usize % (grp.route.len() + 1);
            if point(leg) == Some(here) {
                leg = (leg + 1) % (grp.route.len() + 1);
                sk.crew.leg.set(Row(k as u32), leg as u8);
            }
            point(leg).and_then(|p| first_step(map, sk, lit, k, |c| c == p))
        }
    };
    if let Some(c) = next {
        sk.set_pos(k, c);
    }
    fresh
}

/// 好奇的去处：最近的地上的道具或建筑。没有是 `None`。
fn look(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Option<Vec<Cell>> {
    let g = map.grid();
    let here = sk.pos(k);
    sk.marks
        .iter()
        .filter(|m| active(sk, m.until))
        .map(|m| m.cell)
        .min_by_key(|&c| (g.manhattan(here, c), c))
        .map(|c| vec![c])
}

/// 跟随的去处：警戒范围里最近的同阵营的组。没有是 `None`。
fn follow(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Option<Vec<Cell>> {
    let grp = &map.groups[k];
    let g = map.grid();
    let here = sk.pos(k);
    (0..map.groups.len())
        .filter(|&j| j != k && sk.alive(j) && grp.kin(&map.groups[j]))
        .map(|j| sk.pos(j))
        .filter(|&c| g.manhattan(here, c) <= grp.alert)
        .min_by_key(|&c| (g.manhattan(here, c), c))
        .map(|c| vec![c])
}

/// 在 `at` 打起来了：没被惊动、带“追猎”或“掠食”的组，声音绕过墙和路障传到它那里不超过警戒范围
/// 加 `small_map_noise_reach` 步的，下一回合起朝这一格走（`except` 是打的那几组）。声音按
/// `rules::space::reach` 在“墙进不去”的图上扩散，所以隔着墙要绕路，绕不过去就听不见。
fn noise(map: &SkirmishDef, sk: &mut Skirmish, at: Cell, except: &[u16]) {
    let g = map.grid();
    let reach = balance().small_map_noise_reach;
    let far = map.groups.iter().map(|grp| grp.alert).max().unwrap_or(0) + reach;
    let air = Floor::new(g, Steps::Four, |c| {
        (map.ground(c) != Ground::Wall && !barred(sk, c)).then_some(1)
    })
    .with_edges(|a, b| map.passable(a, b));
    let mut heard_at = vec![None; g.tiles()];
    for (c, d) in space::reach(&air, &[at as usize], far.max(0) as u32) {
        heard_at[c] = Some(d as i32);
    }
    for k in 0..map.groups.len() {
        let grp = &map.groups[k];
        if !sk.alive(k)
            || roused(sk, k)
            || except.contains(&(k as u16))
            || !matches!(grp.act, Act::Hunt | Act::Prey)
        {
            continue;
        }
        let Some(here) = group_at(map, sk, k) else {
            continue;
        };
        if heard_at[here as usize].is_some_and(|d| d <= grp.alert + reach) {
            sk.crew.heard.set(Row(k as u32), Some(at));
        }
    }
}

/// 第 `a` 组和第 `b` 组（别家的、挨着）互打一场：`a` 当“我方”摆上去，`b` 当敌人，用同一套战斗；
/// 两组都带着之前的伤，脚下的地形照样给开场标签，大地图周期给敌人的标签双方都挂，家里建筑的
/// 话不算。输的一组没了，赢的一组带着伤留在原地。不掉战利品，也不算小队打的。
pub fn brawl(state: &GameState, map: &SkirmishDef, sk: &mut Skirmish, a: usize, b: usize) {
    let site = sk.site;
    let ours = foe_units(state, site, &foe_defs(sk, a), &foe_hurt(sk, a));
    let theirs = foe_units(state, site, &foe_defs(sk, b), &foe_hurt(sk, b));
    let occasion = match site {
        Site::Tile(tile) => Occasion::Route { tile },
        Site::Away { .. } => Occasion::Away,
    };
    let mut input = field::stage(
        state,
        &occasion,
        Lineup::of(&ours),
        vec![Lineup::of(&theirs)],
        false,
    );
    input.scene.clear();
    input.ally_tags = input.enemy_tags.clone();
    let (pa, pb) = (sk.pos(a), sk.pos(b));
    let (ally, enemy) = ground_tags(map, sk, pa, pb);
    input.ally_tags.extend(ally);
    input.enemy_tags.extend(enemy);
    input.record = false;
    let report = battle::simulate(&input);
    let (winner, loser) = if report.won() { (a, b) } else { (b, a) };
    // 赢的一方每个还在的敌人打完还剩的生命，按 `foe_units` 的先后。
    let left: Vec<(i32, bool)> = if winner == a {
        report
            .units
            .iter()
            .filter(|u| u.host.is_none())
            .map(|u| (u.hp, u.alive))
            .collect()
    } else {
        report.foes_hp.iter().map(|&hp| (hp, hp > 0)).collect()
    };
    let specs = if winner == a { &ours } else { &theirs };
    sk.kill(loser);
    let mut hurt = foe_hurt(sk, winner);
    let mut units = left.iter().zip(specs);
    for d in hurt.iter_mut().filter(|d| **d >= 0) {
        let Some((&(hp, alive), spec)) = units.next() else {
            break;
        };
        // 伤按定义的生命记（`UnitSpec::damage` 的读法），打完还在的至少留 1 点。
        *d = if alive {
            (spec.max_hp - hp).clamp(0, spec.max_hp - 1)
        } else {
            -1
        };
    }
    let rows: Vec<Row> = sk.people(winner).collect();
    for (p, d) in rows.into_iter().zip(hurt) {
        sk.crew.folk.hurt.set(p, d);
    }
    sk.brawls.push(Brawl {
        step: sk.steps,
        at: a as u16,
        with: b as u16,
        winner: winner as u16,
    });
    let at = sk.pos(a);
    noise(map, sk, at, &[a as u16, b as u16]);
}

/// 第 `k` 组朝 `goal` 成立的最近一格走的第一步（广度优先；墙、别的还在的组、小队站的格子走不进）。
/// 已经站在这样的格子上、或者走不到时是 `None`。
fn first_step(
    map: &SkirmishDef,
    sk: &Skirmish,
    lit: impl Fn(Cell) -> bool,
    k: usize,
    goal: impl Fn(Cell) -> bool,
) -> Option<Cell> {
    step_toward(map, sk, lit, k, goal, None)
}

/// [`first_step`]；走不到 `goal` 时，如果给了 `toward`，就朝走得到的格子里离 `toward` 最近的那一格
/// 走（同样近按路短、再按格子编号），比站着的地方近才走（怕光的追猎追到灯边停下）。
fn step_toward(
    map: &SkirmishDef,
    sk: &Skirmish,
    lit: impl Fn(Cell) -> bool,
    k: usize,
    goal: impl Fn(Cell) -> bool,
    toward: Option<Cell>,
) -> Option<Cell> {
    let g = map.grid();
    let from = sk.pos(k);
    if goal(from) {
        return None;
    }
    // 怕光的组不走进亮格（站在亮处往外退时除外：那时找的就是暗格）。
    let fear = map.groups[k].has(Mod::Lightfear) && !lit(from);
    let blocked = |c: Cell| {
        map.ground(c) == Ground::Wall
            || barred(sk, c)
            || sk.at == Some(c)
            || (0..map.groups.len()).any(|j| j != k && sk.alive(j) && sk.pos(j) == c)
            || (fear && lit(c))
    };
    let floor = Floor::new(g, Steps::Four, |c| (!blocked(c)).then_some(1))
        .with_edges(|a, b| map.passable(a, b));
    // 走不到时退而求其次的那一格：（离 `toward` 多远，第几层，格子编号）最小的。
    let mut best: Option<(i32, u32, Cell)> = toward.map(|t| (g.manhattan(from, t), 0, from));
    let (tree, hit) = space::breadth(&floor, from as usize, |v, depth| {
        let v = v as Cell;
        if goal(v) {
            return true;
        }
        if let (Some(t), Some(b)) = (toward, best.as_mut()) {
            let key = (g.manhattan(v, t), depth, v);
            if key < *b {
                *b = key;
            }
        }
        false
    });
    let first = |v: Cell| tree.first_step(v as usize).map(|c| c as Cell);
    match hit {
        Some(v) => first(v as Cell),
        None => best.filter(|b| b.2 != from).and_then(|b| first(b.2)),
    }
}

impl Leap<Skirmish> for Walk<'_> {
    /// 路上没有一格挨着还在的敌人：谁也不会插手。
    fn quiet(&self, sk: &Skirmish, path: &[usize]) -> bool {
        !moving(self.map)
            && path
                .iter()
                .all(|&c| engage(self.state, self.map, sk, c as Cell).is_empty())
    }

    fn leap(&mut self, sk: &mut Skirmish, path: &[usize]) -> usize {
        if let Some(&last) = path.last() {
            sk.at = Some(last as Cell);
            sk.steps += path.len() as u32;
        }
        path.len()
    }
}

/// 从第 `entrance` 个入口进门（进门算一步；门口就挨着敌人时当场开打）。
pub fn enter(state: &GameState, sk: &mut Skirmish, entrance: usize) -> Result<(), Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    enter_on(state, map, sk, entrance)
}

/// [`enter`]，小地图的定义直接给（测试和预演用，不必登记在 `skirmish.json`）。
pub fn enter_on(
    state: &GameState,
    map: &SkirmishDef,
    sk: &mut Skirmish,
    entrance: usize,
) -> Result<(), Refused> {
    if sk.end.is_some() {
        return Err(Refused::Over);
    }
    if sk.at.is_some() {
        return Err(Refused::Entered);
    }
    let door = *map.entrances().get(entrance).ok_or(Refused::NoWay)?;
    let mut w = Walk {
        state,
        map,
        reports: None,
    };
    walk::step(&mut w, sk, door as usize);
    Ok(())
}

/// 走到 `target`：按最短路走，挨着敌人就停下打（打完停在那一格）。返回走了几格。
pub fn walk_to(state: &GameState, sk: &mut Skirmish, target: Cell) -> Result<usize, Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    walk_to_on(state, map, sk, target)
}

/// [`walk_to`]，小地图的定义直接给。
pub fn walk_to_on(
    state: &GameState,
    map: &SkirmishDef,
    sk: &mut Skirmish,
    target: Cell,
) -> Result<usize, Refused> {
    let path = path_to(map, sk, target)?;
    let mut w = Walk {
        state,
        map,
        reports: None,
    };
    Ok(walk::advance(&mut w, sk, &path))
}

/// 没进门时从 `cell` 这个入口进门，进了门走到 `cell`，并留下路上打的每一仗的战报（顺序和
/// `sk.fights` 新添的一样）。和 [`enter`] / [`walk_to`] 走的一模一样，只是多留战报：网页在动手前
/// 拿它播放这一趟的仗。
pub fn go_reporting(
    state: &GameState,
    sk: &mut Skirmish,
    cell: Cell,
) -> Result<Vec<BattleReport>, Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    let mut w = Walk {
        state,
        map,
        reports: Some(Vec::new()),
    };
    if sk.at.is_none() {
        if sk.end.is_some() {
            return Err(Refused::Over);
        }
        if !map.entrances().contains(&cell) {
            return Err(Refused::NoWay);
        }
        walk::step(&mut w, sk, cell as usize);
    } else {
        let path = path_to(map, sk, cell)?;
        walk::advance(&mut w, sk, &path);
    }
    Ok(w.reports.unwrap_or_default())
}

/// 从小队站的格子到 `target` 的最短路（不含脚下这一格）。
pub fn path_to(map: &SkirmishDef, sk: &Skirmish, target: Cell) -> Result<Vec<usize>, Refused> {
    if sk.end.is_some() {
        return Err(Refused::Over);
    }
    let at = sk.at.ok_or(Refused::NotEntered)?;
    if target as usize >= map.grid().tiles() || target == at {
        return Err(Refused::NoWay);
    }
    let g = floorplan(map, sk);
    let mut path = space::shortest(&g, &[at as usize], target as usize).ok_or(Refused::NoWay)?;
    path.remove(0);
    Ok(path)
}

/// 走到 `target` 会经过哪几格（不含脚下这一格），和在第几格（下标）挨上敌人停下开打；
/// 不改局面（网页按它一格一格画小队走过去，再下 `walk_to` 的命令）。和 [`walk_to`] 走的路一样。
pub fn preview_walk(
    state: &GameState,
    map: &SkirmishDef,
    sk: &Skirmish,
    target: Cell,
) -> Result<(Vec<Cell>, Option<usize>), Refused> {
    let p = plan(state, map, sk, target)?;
    Ok((p.path, p.fight_at))
}

/// 一趟走法的预演（[`plan`]）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// 走过的格子（不含脚下这一格；没进门时是入口那一格）。
    pub path: Vec<Cell>,
    /// 在第几格（`path` 的下标）挨上敌人停下开打。
    pub fight_at: Option<usize>,
    /// 走到第几格时有组被惊动，停下来（没打）。
    pub roused_at: Option<usize>,
    /// 每走一格以后各组站的格子（按 `groups` 的先后；全是守点的图是空的）。
    pub foes: Vec<Vec<Cell>>,
}

/// 没进门时从 `cell` 这个入口进门、进了门走到 `cell` 会怎样：一格一格和真走一样算敌人的回合，
/// 只是不打（停在要开打的那一格）。不改局面。
pub fn plan(
    state: &GameState,
    map: &SkirmishDef,
    sk: &Skirmish,
    cell: Cell,
) -> Result<Plan, Refused> {
    let path: Vec<Cell> = if sk.at.is_none() {
        if sk.end.is_some() {
            return Err(Refused::Over);
        }
        if !map.entrances().contains(&cell) {
            return Err(Refused::NoWay);
        }
        vec![cell]
    } else {
        path_to(map, sk, cell)?
            .into_iter()
            .map(|c| c as Cell)
            .collect()
    };
    let mut sk = sk.clone();
    let mut out = Plan::default();
    let moves = moving(map);
    for (i, &c) in path.iter().enumerate() {
        out.path.push(c);
        sk.at = Some(c);
        // 和真走（[`Walk::enter`]）一样每一格算一步：慢的组、反应的先后、碰面的时刻都按步数。
        sk.steps += 1;
        if !engage(state, map, &sk, c).is_empty() {
            out.fight_at = Some(i);
        } else {
            let fresh = foes_act(state, map, &mut sk);
            if !engage(state, map, &sk, c).is_empty() {
                out.fight_at = Some(i);
            } else if fresh {
                out.roused_at = Some(i);
            }
        }
        if moves {
            out.foes.push(
                (0..map.groups.len())
                    .map(|k| group_at(map, &sk, k).unwrap_or(0))
                    .collect(),
            );
        }
        if out.fight_at.is_some() || out.roused_at.is_some() {
            break;
        }
    }
    Ok(out)
}

/// 从小队站的格子用远程先打第 `k` 组（[`Command::MissionShoot`]）：它得在小队的射程里、中间没墙
/// 挡（[`can_shoot`]）。算一步；开打时按路程算它还差几回合贴身。
pub fn shoot(state: &GameState, sk: &mut Skirmish, k: usize) -> Result<Vec<BattleReport>, Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    shoot_on(state, map, sk, k)
}

/// [`shoot`]，小地图的定义直接给。
pub fn shoot_on(
    state: &GameState,
    map: &SkirmishDef,
    sk: &mut Skirmish,
    k: usize,
) -> Result<Vec<BattleReport>, Refused> {
    if sk.end.is_some() {
        return Err(Refused::Over);
    }
    if sk.at.is_none() {
        return Err(Refused::NotEntered);
    }
    if !can_shoot(state, map, sk, k) {
        return Err(Refused::OutOfReach);
    }
    sk.steps += 1;
    let mut w = Walk {
        state,
        map,
        reports: Some(Vec::new()),
    };
    w.fight(sk, vec![k as u16]);
    Ok(w.reports.unwrap_or_default())
}

/// 还没进门，在外面看着过一回合（[`Command::MissionObserve`]）：算一步，镇上的人照常走动、互打、
/// 碰面，小队不在图上。只有带地点的地图（小镇）能看。
pub fn watch(state: &GameState, sk: &mut Skirmish) -> Result<(), Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    if sk.end.is_some() {
        return Err(Refused::Over);
    }
    if sk.at.is_some() {
        return Err(Refused::Entered);
    }
    if map.places.is_empty() {
        return Err(Refused::NoWay);
    }
    sk.steps += 1;
    expire(sk);
    groups_act(state, map, sk, None);
    Ok(())
}

/// 原地等一回合（[`Command::MissionWait`]）：算一步，敌人走一回合，走过来挨上了就打。
pub fn wait(state: &GameState, sk: &mut Skirmish) -> Result<(), Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    wait_on(state, map, sk)
}

/// [`wait`]，小地图的定义直接给。
pub fn wait_on(state: &GameState, map: &SkirmishDef, sk: &mut Skirmish) -> Result<(), Refused> {
    wait_with(state, map, sk, None).map(|_| ())
}

/// [`wait`]，并留下这一回合打的仗的战报（网页播放用；和 [`go_reporting`] 一样，记不记不改结果）。
pub fn wait_reporting(state: &GameState, sk: &mut Skirmish) -> Result<Vec<BattleReport>, Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    wait_with(state, map, sk, Some(Vec::new()))
}

fn wait_with(
    state: &GameState,
    map: &SkirmishDef,
    sk: &mut Skirmish,
    reports: Option<Vec<BattleReport>>,
) -> Result<Vec<BattleReport>, Refused> {
    if sk.end.is_some() {
        return Err(Refused::Over);
    }
    let Some(at) = sk.at else {
        return Err(Refused::NotEntered);
    };
    sk.steps += 1;
    // 待机行（`at: rest`）：附近有带某标签的东西，还站着的人各回几点生命，取最多的一行。
    let g = map.grid();
    let mend: i32 = things(map, sk)
        .flat_map(|(c, tags)| tags.iter().map(move |&(t, _)| (c, t)))
        .flat_map(|(c, t)| {
            content()
                .reactions
                .iter()
                .filter_map(move |r| match &r.row {
                    crate::data::ReactionRow::Rest(w)
                        if w.on == t && g.manhattan(c, at) <= w.near =>
                    {
                        Some(w.mend)
                    }
                    _ => None,
                })
        })
        .max()
        .unwrap_or(0);
    if mend > 0 {
        for (_, h) in sk.hurt.iter_mut().filter(|(_, h)| !h.down) {
            h.damage = (h.damage - mend).max(0);
        }
    }
    let mut w = Walk {
        state,
        map,
        reports,
    };
    let groups = contact(map, sk, at);
    if !groups.is_empty() {
        w.fight(sk, groups);
    } else {
        w.round(sk);
    }
    Ok(w.reports.unwrap_or_default())
}

/// 对格子用一件带进来的道具（[`Command::MissionUse`]）：算一步，道具落地（闪光、诱饵、雷、毒雾），
/// 然后敌人走一回合，走过来挨上了就打。`reports` 给 `Some` 时留下这一回合打的仗的战报。
pub fn use_kit(
    state: &GameState,
    sk: &mut Skirmish,
    item: &str,
    cell: Cell,
    reports: Option<Vec<BattleReport>>,
) -> Result<Vec<BattleReport>, Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    use_kit_on(state, map, sk, item, cell, reports)
}

/// [`use_kit`] on a given map (tests build their own).
pub fn use_kit_on(
    state: &GameState,
    map: &SkirmishDef,
    sk: &mut Skirmish,
    item: &str,
    cell: Cell,
    reports: Option<Vec<BattleReport>>,
) -> Result<Vec<BattleReport>, Refused> {
    if sk.end.is_some() {
        return Err(Refused::Over);
    }
    let at = sk.at.ok_or(Refused::NotEntered)?;
    let def = content().kit(item).ok_or(Refused::NoItem)?;
    if !def.on_cell() || !sk.kit.iter().any(|(i, n)| i == item && *n > 0) {
        return Err(Refused::NoItem);
    }
    let g = map.grid();
    if cell as usize >= g.tiles()
        || map.ground(cell) == Ground::Wall
        || g.manhattan(at, cell) > def.reach
    {
        return Err(Refused::OutOfReach);
    }
    if def.camp
        && (cell == at
            || (0..map.groups.len()).any(|k| sk.alive(k) && group_at(map, sk, k) == Some(cell))
            || camp_at(sk, cell).is_some())
    {
        return Err(Refused::Taken);
    }
    if let Some(slot) = sk.kit.iter_mut().find(|(i, _)| i == item) {
        slot.1 -= 1;
    }
    sk.kit.retain(|(_, n)| *n > 0);
    sk.steps += 1;
    let n = map.groups.len();
    // 放下一件带标签的东西（营地建筑一直在，别的到 `turns` 回合为止）。
    let until = if def.turns == 0 {
        0
    } else {
        sk.steps + def.turns
    };
    sk.marks.push(Dropped {
        item: item.to_string(),
        cell,
        until,
    });
    // 放下行（`at: put`）：放下的东西带的标签，附近的组晃一回合（这一回合不动）。
    for &(t, _) in &def.puts {
        for r in &content().reactions {
            let crate::data::ReactionRow::Put(p) = &r.row else {
                continue;
            };
            if p.on != t {
                continue;
            }
            match p.does {
                crate::data::skirmish::PutDo::Daze => {
                    for k in 0..n {
                        if sk.alive(k)
                            && group_at(map, sk, k).is_some_and(|c| g.manhattan(c, cell) <= p.near)
                        {
                            sk.crew.stun.set(Row(k as u32), Some(sk.steps));
                        }
                    }
                }
            }
        }
    }
    let mut w = Walk {
        state,
        map,
        reports,
    };
    let groups = contact(map, sk, at);
    if !groups.is_empty() {
        w.fight(sk, groups);
    } else {
        w.round(sk);
    }
    Ok(w.reports.unwrap_or_default())
}

/// 走向第 `group` 组：挨着它、走得到的格子里路最短的一格（同样短按格子编号），和路有几步。
/// 这一组已经打掉、没进门或者走不到时是 `None`。
pub fn approach(map: &SkirmishDef, sk: &Skirmish, group: usize) -> Option<(Cell, usize)> {
    if !sk.alive(group) {
        return None;
    }
    let c = group_at(map, sk, group)?;
    let mut best: Option<(usize, Cell)> = None;
    for n in map.grid().neighbors(c).filter(|&n| map.passable(n, c)) {
        let Ok(path) = path_to(map, sk, n) else {
            continue;
        };
        if best.is_none_or(|b| (path.len(), n) < b) {
            best = Some((path.len(), n));
        }
    }
    best.map(|(len, n)| (n, len))
}

/// 自动走：还在的组里路最近的那一组（同样近按写的先后）。
pub fn nearest(map: &SkirmishDef, sk: &Skirmish) -> Option<(usize, Cell)> {
    (0..map.groups.len())
        .filter_map(|k| approach(map, sk, k).map(|(cell, len)| (len, k, cell)))
        .min()
        .map(|(_, k, cell)| (k, cell))
}
