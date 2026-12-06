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
//! 这一步只有小地图自己的局面（[`Skirmish`]），不动 `GameState`；进出、每步让家走
//! `small_map_step_secs`、结束进信箱（`mech::errand`）、塔、多队、战利品在后面几步接。

use crate::data::skirmish::{Ground, SkirmishDef};
use crate::data::{balance, content};
use crate::kernel::entity::EntityId;
use crate::mech::battle;
use crate::mech::battle::report::UnitSpec;
use crate::mech::battle::report::{BattleInput, BattleReport, Outcome};
use crate::mech::field::{self, Lineup, Occasion};
use crate::mech::routes::{self, Member};
use crate::mech::state::{GameState, Hurt};
use crate::rules::space::{self, Graph};
use crate::rules::walk::{self, Flow, Leap, Walker};
use serde::{Deserialize, Serialize};

/// 小地图打到哪儿了。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    /// 所有组都打掉了：清剿完成。
    Cleared,
    /// 打输了，或者没人站得起来：带伤出来。
    Lost,
}

/// 打过的一仗：在哪一格、第几步、接上了哪几组（按波的先后）、结果。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    pub at: u16,
    pub step: u32,
    pub groups: Vec<u16>,
    pub outcome: Outcome,
}

/// 一队在一张小地图里的局面。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skirmish {
    /// 小地图（`skirmish.json` 的 id）。
    pub map: String,
    /// 拉近的是大地图的哪一格（敌人的强弱、战斗的场合按它）。
    pub tile: u16,
    /// 进来的人（花名册上的编号，按进来时的顺序；骑在别人身上的跟着宿主）。
    pub party: Vec<EntityId>,
    /// 小队站在哪一格；还没进门时没有。
    pub at: Option<u16>,
    /// 每一组还在不在，按 `groups` 的先后。
    pub alive: Vec<bool>,
    /// 每个人这一趟到现在的伤（含骑在别人身上的），按编号。
    pub hurt: Vec<(u32, Hurt)>,
    /// 走了几步（进门那一步算一步）。
    pub steps: u32,
    pub fights: Vec<Fight>,
    pub end: Option<End>,
}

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
}

impl Skirmish {
    /// 还没进门的一趟：`party` 带着他们现在的伤。
    pub fn new(state: &GameState, map: &SkirmishDef, tile: u16, party: &[EntityId]) -> Skirmish {
        let hurt = members(state, party, &[])
            .into_iter()
            .map(|m| (m.id, m.hurt))
            .collect();
        Skirmish {
            map: map.id.clone(),
            tile,
            party: party.to_vec(),
            at: None,
            alive: vec![true; map.groups.len()],
            hurt,
            steps: 0,
            fights: Vec::new(),
            end: None,
        }
    }

    /// 这张小地图的定义。
    pub fn def(&self) -> Option<&'static SkirmishDef> {
        content().skirmish(&self.map)
    }
}

/// 这一趟的人（和骑在他们身上的），按 `party` 的先后；`hurt` 里有的换成这一趟记下的伤。
fn members(state: &GameState, party: &[EntityId], hurt: &[(u32, Hurt)]) -> Vec<Member> {
    let mut out = Vec::new();
    for id in party {
        if let Some(o) = state.cycle.fighter(id.0) {
            routes::join(state, o, None, &mut out);
        }
    }
    for m in &mut out {
        if let Some((_, h)) = hurt.iter().find(|(id, _)| *id == m.id) {
            m.hurt = h.clone();
        }
    }
    out
}

/// 一组敌人打起来的一波：强弱按拉近的那一格算，和大地图上那一格的仗一样。
fn wave(state: &GameState, tile: u16, foes: &[String]) -> Lineup {
    let ring = crate::mech::pressure::attack_level(&state.cycle, tile);
    let mult = state.cycle.tile(tile).danger();
    Lineup::of(
        &foes
            .iter()
            .map(|id| crate::mech::unit::enemy_spec(id, ring, mult))
            .collect::<Vec<_>>(),
    )
}

/// 我方和这几组拼成一场仗（场合和大地图路线上打这一格一样）。
fn stage(
    state: &GameState,
    map: &SkirmishDef,
    tile: u16,
    ours: &[UnitSpec],
    groups: &[u16],
) -> BattleInput {
    let theirs = groups
        .iter()
        .map(|&g| wave(state, tile, &map.groups[g as usize].foes))
        .collect();
    field::stage(
        state,
        &Occasion::Route { tile },
        Lineup::of(ours),
        theirs,
        false,
    )
}

/// 车轮战：大地图上清剿这一格，所有组按写的先后一波接一波，`party` 带着现在的伤。
pub fn gauntlet(
    state: &GameState,
    map: &SkirmishDef,
    tile: u16,
    party: &[EntityId],
) -> BattleInput {
    let party = members(state, party, &[]);
    let ours = standing(&party);
    let all: Vec<u16> = (0..map.groups.len() as u16).collect();
    stage(state, map, tile, &ours, &all)
}

/// 还站得起来的人（骑在别人身上的跟着宿主进场）。
fn standing(party: &[Member]) -> Vec<UnitSpec> {
    party
        .iter()
        .filter(|m| m.host.is_none())
        .filter_map(|m| routes::unit_of(party, m))
        .collect()
}

/// 小队站在 `cell` 时接上的组，按波的先后：挨着的组里离得最近（再按写的先后）的打头，然后是
/// 挨着的其余组和警戒范围罩着这一格的组，按（距离、写的先后）。没有挨着的组就是空的。
pub fn engaged(map: &SkirmishDef, alive: &[bool], cell: u16) -> Vec<u16> {
    let g = map.grid();
    let mut near: Vec<(i32, u16)> = Vec::new();
    let mut touching = false;
    for (k, grp) in map.groups.iter().enumerate() {
        if !alive[k] {
            continue;
        }
        let Some(c) = map.cell(k) else { continue };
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
    near.sort();
    near.into_iter().map(|(_, k)| k).collect()
}

/// 小地图当作一张图：墙和站着敌人的格子走不进，别的一步花 1。
struct Floorplan<'a> {
    map: &'a SkirmishDef,
    alive: &'a [bool],
}

impl Graph for Floorplan<'_> {
    type Cost = u32;
    fn size(&self) -> usize {
        self.map.grid().tiles()
    }
    fn neighbors(&self, u: usize) -> impl Iterator<Item = usize> {
        self.map.grid().neighbors(u as u16).map(usize::from)
    }
    fn enter(&self, v: usize) -> Option<u32> {
        let v = v as u16;
        if self.map.ground(v) == Ground::Wall {
            return None;
        }
        let stood =
            (0..self.map.groups.len()).any(|k| self.alive[k] && self.map.cell(k) == Some(v));
        (!stood).then_some(1)
    }
}

/// 逐步走：走进一格，挨着敌人就打一仗并停下。
#[derive(Clone)]
pub struct Walk<'a> {
    pub state: &'a GameState,
    pub map: &'a SkirmishDef,
}

impl Walk<'_> {
    /// 小队在 `sk.at` 和接上的组打一仗，记下伤和结果。
    fn fight(&self, sk: &mut Skirmish, groups: Vec<u16>) {
        let mut party = members(self.state, &sk.party, &sk.hurt);
        let ours = standing(&party);
        let at = sk.at.unwrap_or_default();
        if ours.is_empty() {
            sk.end = Some(End::Lost);
            return;
        }
        let input = stage(self.state, self.map, sk.tile, &ours, &groups);
        let report: BattleReport = battle::simulate(&input);
        routes::wound(&mut party, &report, routes::carries_tags(self.state));
        sk.hurt = party.into_iter().map(|m| (m.id, m.hurt)).collect();
        let gone = if report.won() {
            groups.len()
        } else {
            report.waves_cleared as usize
        };
        for &g in groups.iter().take(gone) {
            sk.alive[g as usize] = false;
        }
        sk.fights.push(Fight {
            at,
            step: sk.steps,
            groups,
            outcome: report.outcome,
        });
        if !report.won() {
            sk.end = Some(End::Lost);
        } else if sk.alive.iter().all(|a| !a) {
            sk.end = Some(End::Cleared);
        }
    }
}

impl Walker<Skirmish> for Walk<'_> {
    fn enter(&mut self, sk: &mut Skirmish, to: usize) -> Flow {
        sk.at = Some(to as u16);
        sk.steps += 1;
        let groups = engaged(self.map, &sk.alive, to as u16);
        if groups.is_empty() {
            return Flow::Go;
        }
        self.fight(sk, groups);
        Flow::Halt
    }
}

impl Leap<Skirmish> for Walk<'_> {
    /// 路上没有一格挨着还在的敌人：谁也不会插手。
    fn quiet(&self, sk: &Skirmish, path: &[usize]) -> bool {
        path.iter()
            .all(|&c| engaged(self.map, &sk.alive, c as u16).is_empty())
    }

    fn leap(&mut self, sk: &mut Skirmish, path: &[usize]) -> usize {
        if let Some(&last) = path.last() {
            sk.at = Some(last as u16);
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
    let mut w = Walk { state, map };
    walk::step(&mut w, sk, door as usize);
    Ok(())
}

/// 走到 `target`：按最短路走，挨着敌人就停下打（打完停在那一格）。返回走了几格。
pub fn walk_to(state: &GameState, sk: &mut Skirmish, target: u16) -> Result<usize, Refused> {
    let map = sk.def().ok_or(Refused::NoMap)?;
    walk_to_on(state, map, sk, target)
}

/// [`walk_to`]，小地图的定义直接给。
pub fn walk_to_on(
    state: &GameState,
    map: &SkirmishDef,
    sk: &mut Skirmish,
    target: u16,
) -> Result<usize, Refused> {
    let path = path_to(map, sk, target)?;
    let mut w = Walk { state, map };
    Ok(walk::advance(&mut w, sk, &path))
}

/// 从小队站的格子到 `target` 的最短路（不含脚下这一格）。
pub fn path_to(map: &SkirmishDef, sk: &Skirmish, target: u16) -> Result<Vec<usize>, Refused> {
    if sk.end.is_some() {
        return Err(Refused::Over);
    }
    let at = sk.at.ok_or(Refused::NotEntered)?;
    if target as usize >= map.grid().tiles() || target == at {
        return Err(Refused::NoWay);
    }
    let g = Floorplan {
        map,
        alive: &sk.alive,
    };
    let mut path = space::shortest(&g, &[at as usize], target as usize).ok_or(Refused::NoWay)?;
    path.remove(0);
    Ok(path)
}

/// 家（或远征）每走一步过几秒：这一趟走到现在，父图该推进的时间。
pub fn parent_secs(sk: &Skirmish) -> i64 {
    sk.steps as i64 * balance().small_map_step_secs
}
