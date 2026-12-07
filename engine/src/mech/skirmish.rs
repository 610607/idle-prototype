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

use crate::data::skirmish::{Act, Ground, SkirmishDef};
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
            pos: Vec::new(),
            roused: Vec::new(),
            leg: Vec::new(),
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
    engaged_by(map, alive, |k| map.cell(k), cell)
}

/// [`engaged`]，各组站在这一趟它们现在的格子上（会走的组走过以后）。
pub fn contact(map: &SkirmishDef, sk: &Skirmish, cell: u16) -> Vec<u16> {
    engaged_by(map, &sk.alive, |k| group_at(map, sk, k), cell)
}

/// 第 `k` 组现在站的格子。
pub fn group_at(map: &SkirmishDef, sk: &Skirmish, k: usize) -> Option<u16> {
    sk.pos.get(k).copied().or_else(|| map.cell(k))
}

/// 第 `k` 组是不是被惊动了，正在追小队。
pub fn roused(sk: &Skirmish, k: usize) -> bool {
    sk.roused.get(k).copied().unwrap_or(false)
}

/// 这张图上有没有会走的组（全是守点的图和以前一样，可以一口气算完一段路）。
pub fn moving(map: &SkirmishDef) -> bool {
    map.groups.iter().any(|g| g.act != Act::Guard)
}

fn engaged_by(
    map: &SkirmishDef,
    alive: &[bool],
    at: impl Fn(usize) -> Option<u16>,
    cell: u16,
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
    near.sort();
    near.into_iter().map(|(_, k)| k).collect()
}

/// 小地图当作一张图：墙和站着敌人的格子走不进，别的一步花 1。
struct Floorplan<'a> {
    map: &'a SkirmishDef,
    sk: &'a Skirmish,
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
        let stood = (0..self.map.groups.len())
            .any(|k| self.sk.alive[k] && group_at(self.map, self.sk, k) == Some(v));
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
        let groups = contact(self.map, sk, to as u16);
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
        let fresh = foes_act(self.map, sk);
        let at = sk.at.unwrap_or_default();
        let groups = contact(self.map, sk, at);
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

/// 敌人的回合：小队站在 `sk.at`，还在的组按写的先后各按行为标签动一次。巡逻、追猎的组小队进了
/// 警戒范围就被惊动，从此每回合朝小队靠近一格（已经挨着就不动）；没惊动的巡逻组沿路线走一格。
/// 走的路是最短路（墙、别的组和小队站的格子走不进，同样短按格子编号挑第一步）。返回这一回合
/// 有没有组新被惊动。全是守点的图什么也不做、什么也不记（局面和以前逐字节一样）。
pub fn foes_act(map: &SkirmishDef, sk: &mut Skirmish) -> bool {
    if !moving(map) {
        return false;
    }
    let Some(party) = sk.at else { return false };
    let n = map.groups.len();
    if sk.pos.len() != n {
        sk.pos = (0..n).map(|k| map.cell(k).unwrap_or(0)).collect();
    }
    sk.roused.resize(n, false);
    sk.leg.resize(n, 0);
    let g = map.grid();
    let mut fresh = false;
    for k in 0..n {
        if !sk.alive[k] {
            continue;
        }
        let grp = &map.groups[k];
        let here = sk.pos[k];
        let d = g.manhattan(here, party);
        if grp.act != Act::Guard && !sk.roused[k] && d <= grp.alert {
            sk.roused[k] = true;
            fresh = true;
        }
        let next = if sk.roused[k] {
            if d <= 1 {
                None
            } else {
                first_step(map, sk, k, |c| g.manhattan(c, party) == 1)
            }
        } else if grp.act == Act::Patrol {
            let point = |i: usize| match grp.route.get(i) {
                Some(&[x, y]) => g.idx(x, y),
                None => map.cell(k),
            };
            let mut leg = sk.leg[k] as usize % (grp.route.len() + 1);
            if point(leg) == Some(here) {
                leg = (leg + 1) % (grp.route.len() + 1);
                sk.leg[k] = leg as u8;
            }
            point(leg).and_then(|p| first_step(map, sk, k, |c| c == p))
        } else {
            None
        };
        if let Some(c) = next {
            sk.pos[k] = c;
        }
    }
    fresh
}

/// 第 `k` 组朝 `goal` 成立的最近一格走的第一步（广度优先；墙、别的还在的组、小队站的格子走不进）。
/// 已经站在这样的格子上、或者走不到时是 `None`。
fn first_step(
    map: &SkirmishDef,
    sk: &Skirmish,
    k: usize,
    goal: impl Fn(u16) -> bool,
) -> Option<u16> {
    let g = map.grid();
    let from = sk.pos[k];
    if goal(from) {
        return None;
    }
    let blocked = |c: u16| {
        map.ground(c) == Ground::Wall
            || sk.at == Some(c)
            || (0..map.groups.len()).any(|j| j != k && sk.alive[j] && sk.pos[j] == c)
    };
    let mut prev: Vec<Option<u16>> = vec![None; g.tiles()];
    let mut seen = vec![false; g.tiles()];
    seen[from as usize] = true;
    let mut queue = std::collections::VecDeque::from([from]);
    while let Some(u) = queue.pop_front() {
        for v in g.neighbors(u) {
            if seen[v as usize] || blocked(v) {
                continue;
            }
            seen[v as usize] = true;
            prev[v as usize] = Some(u);
            if goal(v) {
                let mut c = v;
                while let Some(p) = prev[c as usize].filter(|&p| p != from) {
                    c = p;
                }
                return Some(c);
            }
            queue.push_back(v);
        }
    }
    None
}

impl Leap<Skirmish> for Walk<'_> {
    /// 路上没有一格挨着还在的敌人：谁也不会插手。
    fn quiet(&self, sk: &Skirmish, path: &[usize]) -> bool {
        !moving(self.map)
            && path
                .iter()
                .all(|&c| contact(self.map, sk, c as u16).is_empty())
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
    let g = Floorplan { map, sk };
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
    let p = plan(map, sk, target)?;
    Ok((p.path, p.fight_at))
}

/// 一趟走法的预演（[`plan`]）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// 走过的格子（不含脚下这一格；没进门时是入口那一格）。
    pub path: Vec<u16>,
    /// 在第几格（`path` 的下标）挨上敌人停下开打。
    pub fight_at: Option<usize>,
    /// 走到第几格时有组被惊动，停下来（没打）。
    pub roused_at: Option<usize>,
    /// 每走一格以后各组站的格子（按 `groups` 的先后；全是守点的图是空的）。
    pub foes: Vec<Vec<u16>>,
}

/// 没进门时从 `cell` 这个入口进门、进了门走到 `cell` 会怎样：一格一格和真走一样算敌人的回合，
/// 只是不打（停在要开打的那一格）。不改局面。
pub fn plan(map: &SkirmishDef, sk: &Skirmish, cell: u16) -> Result<Plan, Refused> {
    let path: Vec<u16> = if sk.at.is_none() {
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
            .map(|c| c as u16)
            .collect()
    };
    let mut sk = sk.clone();
    let mut out = Plan::default();
    let moves = moving(map);
    for (i, &c) in path.iter().enumerate() {
        out.path.push(c);
        sk.at = Some(c);
        if !contact(map, &sk, c).is_empty() {
            out.fight_at = Some(i);
        } else {
            let fresh = foes_act(map, &mut sk);
            if !contact(map, &sk, c).is_empty() {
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
pub fn approach(map: &SkirmishDef, sk: &Skirmish, group: usize) -> Option<(u16, usize)> {
    if !sk.alive.get(group).copied().unwrap_or(false) {
        return None;
    }
    let c = group_at(map, sk, group)?;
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
