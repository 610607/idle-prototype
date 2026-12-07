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
use crate::mech::battle::report::{BattleInput, BattleReport};
use crate::mech::field::{self, Lineup, Occasion};
use crate::mech::routes::{self, Member};
pub use crate::mech::state::{End, Fight, Site, Skirmish};
use crate::mech::state::{GameState, Hurt};
use crate::rules::space::{self, Graph};
use crate::rules::walk::{self, Flow, Leap, Walker};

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
    pub fn new(state: &GameState, map: &SkirmishDef, site: Site, party: &[EntityId]) -> Skirmish {
        let hurt = members(state, party, &[])
            .into_iter()
            .map(|m| (m.id, m.hurt))
            .collect();
        Skirmish {
            map: map.id.clone(),
            site,
            party: party.to_vec(),
            at: None,
            alive: vec![true; map.groups.len()],
            hurt,
            steps: 0,
            fights: Vec::new(),
            end: None,
            potions: 0,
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
        // 出门的人放在一边（`query::role::ASIDE`），不在花名册上：直接从实体表取。
        if let Some(o) = state
            .cycle
            .entities
            .get(*id)
            .filter(|e| e.state.fighter.is_some())
        {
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

/// 一组敌人打起来的一波：强弱按拉近的那一格算（和大地图上那一格的仗一样），任务按定义写的档。
fn wave(state: &GameState, site: Site, foes: &[String]) -> Lineup {
    Lineup::of(
        &foes
            .iter()
            .map(|id| foe_spec(state, site, id))
            .collect::<Vec<_>>(),
    )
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

/// 我方和这几组拼成一场仗（场合和大地图路线上打这一格一样）。
fn stage(
    state: &GameState,
    map: &SkirmishDef,
    site: Site,
    ours: &[UnitSpec],
    groups: &[u16],
) -> BattleInput {
    let theirs = groups
        .iter()
        .map(|&g| wave(state, site, &map.groups[g as usize].foes))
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
    stage(state, map, site, &ours, &all)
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
        let mut input = stage(self.state, self.map, sk.site, &ours, &groups);
        // 要战报（网页回放）时记下过程；记不记不改结果。
        input.record = self.reports.is_some();
        let report: BattleReport = battle::simulate(&input);
        if let Some(r) = self.reports.as_mut() {
            r.push(report.clone());
        }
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
    let mut w = Walk {
        state,
        map,
        reports: None,
    };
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
    cell: u16,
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

/// 走到 `target` 会经过哪几格（不含脚下这一格），和在第几格（下标）挨上敌人停下开打；
/// 不改局面（网页按它一格一格画小队走过去，再下 `walk_to` 的命令）。和 [`walk_to`] 走的路一样。
pub fn preview_walk(
    map: &SkirmishDef,
    sk: &Skirmish,
    target: u16,
) -> Result<(Vec<u16>, Option<usize>), Refused> {
    let path = path_to(map, sk, target)?;
    let stop = path
        .iter()
        .position(|&c| !engaged(map, &sk.alive, c as u16).is_empty());
    let walked = stop.map_or(path.len(), |k| k + 1);
    Ok((path[..walked].iter().map(|&c| c as u16).collect(), stop))
}

/// 走向第 `group` 组：挨着它、走得到的格子里路最短的一格（同样短按格子编号），和路有几步。
/// 这一组已经打掉、没进门或者走不到时是 `None`。
pub fn approach(map: &SkirmishDef, sk: &Skirmish, group: usize) -> Option<(u16, usize)> {
    if !sk.alive.get(group).copied().unwrap_or(false) {
        return None;
    }
    let c = map.cell(group)?;
    let mut best: Option<(usize, u16)> = None;
    for n in map.grid().neighbors(c) {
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
pub fn nearest(map: &SkirmishDef, sk: &Skirmish) -> Option<(usize, u16)> {
    (0..map.groups.len())
        .filter_map(|k| approach(map, sk, k).map(|(cell, len)| (len, k, cell)))
        .min()
        .map(|(_, k, cell)| (k, cell))
}

/// 家（或远征）每走一步过几秒：这一趟走到现在，父图该推进的时间。
pub fn parent_secs(sk: &Skirmish) -> i64 {
    sk.steps as i64 * balance().small_map_step_secs
}
