//! 小地图（#288）的定义：一格拉近以后的地形、入口和这一格的势力（`skirmish.json`）。
//!
//! 一张小地图是几行字：`.` 空地、`#` 墙、`E` 入口（只能在边上）。势力是几组敌人，每组站在一格
//! 上，写着是哪些敌人（`foes`，敌人定义的 id）和警戒范围（`alert`，格数）。敌人只在这里定义
//! 一份：大地图上的车轮战就是这些组按写的先后一波接一波（`mech::skirmish::gauntlet`）。
//!
//! 走和打由游戏层做（`mech/skirmish.rs`）；这里只有形状和自查。

use crate::kernel::geom::Grid;
use serde::{Deserialize, Serialize};

/// 一格的地面。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Ground {
    Floor,
    Wall,
    Entrance,
}

/// 一组敌人：站在哪格、是谁、警戒几格。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupDef {
    /// 站的格子 `[x, y]`。
    pub at: [i32; 2],
    /// 这一组的敌人（敌人定义的 id），打起来是一波。
    pub foes: Vec<String>,
    /// 小队走到离它这么多格以内、而且和别的组接上了，它就作为后面一波加进来。
    #[serde(default)]
    pub alert: i32,
    /// 行为标签；不写是守点。
    #[serde(default, skip_serializing_if = "is_guard")]
    pub act: Act,
    /// 巡逻经过的点（起点 `at` 之后），走到最后一个再回 `at`。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub route: Vec<[i32; 2]>,
}

/// 一组敌人在小队走的时候做什么（行为标签，第三轮方案 12-07）。小队每走一格（或等一回合）算
/// 一回合，每组按自己的标签动一次。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// 守点：站着不动（以前的小地图都是这样）。
    #[default]
    Guard,
    /// 巡逻：沿 `route` 一格一格走，走到头再回起点；小队进了警戒范围就变成追猎。
    Patrol,
    /// 追猎：小队进了警戒范围就一直追，每回合靠近一格。
    Hunt,
}

impl Act {
    pub fn id(self) -> &'static str {
        match self {
            Act::Guard => "guard",
            Act::Patrol => "patrol",
            Act::Hunt => "hunt",
        }
    }
}

fn is_guard(a: &Act) -> bool {
    *a == Act::Guard
}

/// 一张小地图。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkirmishDef {
    pub id: String,
    /// 一行一个字符串，从上到下。
    pub rows: Vec<String>,
    pub groups: Vec<GroupDef>,
}

impl SkirmishDef {
    pub fn grid(&self) -> Grid {
        Grid {
            w: self.rows.first().map_or(0, |r| r.chars().count()) as i32,
            h: self.rows.len() as i32,
        }
    }

    pub fn ground(&self, i: u16) -> Ground {
        let (x, y) = self.grid().xy(i);
        match self.rows[y as usize].chars().nth(x as usize) {
            Some('#') => Ground::Wall,
            Some('E') => Ground::Entrance,
            _ => Ground::Floor,
        }
    }

    /// 入口，按格子下标。
    pub fn entrances(&self) -> Vec<u16> {
        self.grid()
            .all()
            .filter(|&i| self.ground(i) == Ground::Entrance)
            .collect()
    }

    /// 第 `g` 组站的格子（写得不对时没有，`check` 报）。
    pub fn cell(&self, g: usize) -> Option<u16> {
        let [x, y] = self.groups[g].at;
        self.grid().idx(x, y)
    }

    /// 自查：形状、入口在边上、组站在空地上且不重叠、敌人存在（`enemy` 回答 id 在不在）、
    /// 每一组都能从某个入口走到它旁边（别的组和墙挡路）。
    pub fn check(&self, enemy: impl Fn(&str) -> bool) -> Vec<String> {
        let ctx = format!("skirmish.json {}", self.id);
        let mut errs = Vec::new();
        let g = self.grid();
        if g.w == 0 || g.h == 0 || self.rows.iter().any(|r| r.chars().count() != g.w as usize) {
            errs.push(format!("{ctx}: rows must be a non-empty rectangle"));
            return errs;
        }
        if let Some(bad) = self
            .rows
            .iter()
            .flat_map(|r| r.chars())
            .find(|c| !matches!(c, '.' | '#' | 'E'))
        {
            errs.push(format!("{ctx}: unknown ground {bad:?}"));
        }
        let entrances = self.entrances();
        if entrances.is_empty() {
            errs.push(format!("{ctx}: no entrance"));
        }
        for &e in &entrances {
            let (x, y) = g.xy(e);
            if x != 0 && y != 0 && x != g.w as i32 - 1 && y != g.h as i32 - 1 {
                errs.push(format!("{ctx}: entrance {} is not on the edge", g.label(e)));
            }
        }
        let mut taken: Vec<(usize, u16)> = Vec::new();
        for (k, grp) in self.groups.iter().enumerate() {
            let Some(c) = self.cell(k) else {
                errs.push(format!("{ctx}: group {k} stands off the map"));
                continue;
            };
            if self.ground(c) != Ground::Floor {
                errs.push(format!("{ctx}: group {k} must stand on floor"));
            }
            if taken.iter().any(|t| t.1 == c) {
                errs.push(format!("{ctx}: two groups on {}", g.label(c)));
            }
            taken.push((k, c));
            if grp.foes.is_empty() {
                errs.push(format!("{ctx}: group {k} has no foes"));
            }
            for f in grp.foes.iter().filter(|f| !enemy(f)) {
                errs.push(format!("{ctx}: group {k}: no enemy {f}"));
            }
            if grp.alert < 0 {
                errs.push(format!("{ctx}: group {k}: alert must not be negative"));
            }
            for &[x, y] in &grp.route {
                if g.idx(x, y).is_none_or(|c| self.ground(c) == Ground::Wall) {
                    errs.push(format!(
                        "{ctx}: group {k}: route point ({x},{y}) is not floor"
                    ));
                }
            }
            if grp.act == Act::Patrol && grp.route.is_empty() {
                errs.push(format!("{ctx}: group {k}: a patrol needs a route"));
            }
        }
        // 从入口能走到的格子（墙和组站的格子走不进）。
        let open = |i: u16| self.ground(i) != Ground::Wall && !taken.iter().any(|t| t.1 == i);
        let mut seen = vec![false; g.tiles()];
        let mut stack: Vec<u16> = entrances.iter().copied().filter(|&e| open(e)).collect();
        while let Some(u) = stack.pop() {
            if std::mem::replace(&mut seen[u as usize], true) {
                continue;
            }
            stack.extend(g.neighbors(u).filter(|&v| open(v) && !seen[v as usize]));
        }
        for &(k, c) in &taken {
            if !g.neighbors(c).any(|v| seen[v as usize]) {
                errs.push(format!(
                    "{ctx}: group {k} cannot be reached from an entrance"
                ));
            }
        }
        errs
    }
}
