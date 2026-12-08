//! **旧玩法**（#392，2026-12-07）：守的是旧的大地图挂机和旧教学关，最小环（据点 + 小镇 + 地下城）跑通后再删；
//! 新功能别再往这里接。
//!
//! 难度：一格的进攻难度、研究池开到哪。
//!
//! 玩法里凡是要问“这里有多难”“研究开到哪”的，都问这里，不直接读几何上的环
//! （`data::board::ring`）。换实现时只改这个文件。
//!
//! 几何上的环仍然可以用来摆地图（障碍、裂隙、特殊格放在哪几环）和算视野，那些不是难度。

use crate::data::board::{self, ring};
use crate::kernel::geom::Cell;
use crate::mech::state::Cycle;

/// 一格的层级：0 是总部，越大越难。地图生成时用它定镇守度、原住民、敌人的波数和种类。
pub fn level_at(tile: Cell) -> i32 {
    ring(tile)
}

/// 这一局里一格的层级：固定地图的格子自带难度档（`Tile::level`），随机地图按 [`level_at`]
/// （以后会读局面里的异界源）。
pub fn depth(cy: &Cycle, tile: Cell) -> i32 {
    cy.depth(tile)
}

/// 进攻难度：路线上在这一格打的敌人按第几层算（至少 1）。掉落也按它算。
pub fn attack_level(cy: &Cycle, tile: Cell) -> i32 {
    depth(cy, tile).max(1)
}

/// 研究池开到第几层：占到的格子里最深的一层（总部是 0）。
pub fn research_level(cy: &Cycle) -> i32 {
    deepest_owned(cy)
}

/// 占到的格子里最深的一层（总部是 0）。
pub fn deepest_owned(cy: &Cycle) -> i32 {
    cy.deepest_owned()
}

/// 新局开始时就镇守满的格子：最近的一层（快反规章）。
pub fn starts_held(cy: &Cycle, tile: Cell) -> bool {
    let t = cy.tile(tile);
    t.level.unwrap_or_else(|| level_at(tile)) == 1 && t.claimable_kind()
}

/// 一组格子里最深的一层（路线统计用）。
pub fn deepest_of(cy: &Cycle, tiles: &[Cell]) -> i32 {
    tiles.iter().map(|i| depth(cy, *i)).max().unwrap_or(0)
}

/// 每一层有几格（显示和测试用）。
pub fn tiles_at_level(level: i32) -> usize {
    (0..board::tiles() as Cell)
        .filter(|i| level_at(*i) == level)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_rings_for_now() {
        assert_eq!(level_at(crate::data::board::hq()), 0);
        assert_eq!(tiles_at_level(1), 8);
        assert_eq!(tiles_at_level(7), 56);
    }
}
