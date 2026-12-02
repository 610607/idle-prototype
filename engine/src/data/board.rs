//! 棋盘：多大、总部在哪（`balance.json` 的 `board`）。几何本身在引擎层（`kernel::geom::Grid`），
//! 它不认识尺寸；机制层和客户端经这里取几何。
//!
//! 现在全局只有一块棋盘；固定地图（`maps.json`）摆在它正中。以后要按地图给尺寸，就让局面
//! 带一份 [`Board`]，这里的自由函数改成从局面取。

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::kernel::geom::Grid;

/// 棋盘尺寸和总部位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub w: i32,
    pub h: i32,
    /// 总部的列和行（从 0 数）。
    pub hq: [i32; 2],
}

impl Board {
    pub fn grid(&self) -> Grid {
        Grid {
            w: self.w,
            h: self.h,
        }
    }

    /// 总部的格子下标。
    pub fn hq(&self) -> u16 {
        self.grid()
            .idx(self.hq[0], self.hq[1])
            .expect("balance.json board: hq off the board")
    }

    /// 形状检查。
    pub fn check(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if self.w < 1 || self.h < 1 || self.w > 26 || self.w * self.h > u16::MAX as i32 {
            errs.push("balance.json board: size out of range".into());
        }
        if self.grid().idx(self.hq[0], self.hq[1]).is_none() {
            errs.push("balance.json board: hq off the board".into());
        }
        errs
    }
}

static BOARD: OnceLock<Board> = OnceLock::new();

/// 这一局的棋盘。内容数据载入时就要用（地块标签 `"H7"` 要换成下标），所以单独读，不等
/// [`super::content`]。
pub fn board() -> &'static Board {
    BOARD.get_or_init(|| {
        #[derive(Deserialize)]
        struct File {
            board: Board,
        }
        let f: File = serde_json::from_value(super::balance_value())
            .unwrap_or_else(|e| panic!("content/balance.json board: {e}"));
        f.board
    })
}

#[inline]
pub fn grid() -> Grid {
    board().grid()
}

/// 一共几格。
#[inline]
pub fn tiles() -> usize {
    grid().tiles()
}

/// 每一格的下标，按顺序。
#[inline]
pub fn all() -> std::ops::Range<u16> {
    grid().all()
}

/// 棋盘宽（列数）。
#[inline]
pub fn w() -> i32 {
    board().w
}

/// 棋盘高（行数）。
#[inline]
pub fn h() -> i32 {
    board().h
}

/// 总部的格子下标。
#[inline]
pub fn hq() -> u16 {
    board().hq()
}

/// 离总部最远的一环。
#[inline]
pub fn max_ring() -> i32 {
    grid().max_ring(hq())
}

#[inline]
pub fn xy(i: u16) -> (i32, i32) {
    grid().xy(i)
}

#[inline]
pub fn idx(x: i32, y: i32) -> Option<u16> {
    grid().idx(x, y)
}

/// 离总部几环（切比雪夫距离）：总部是 0。
#[inline]
pub fn ring(i: u16) -> i32 {
    grid().ring(hq(), i)
}

pub fn neighbors(i: u16) -> impl Iterator<Item = u16> {
    grid().neighbors(i)
}

pub fn adjacent(a: u16, b: u16) -> bool {
    grid().adjacent(a, b)
}

pub fn manhattan(a: u16, b: u16) -> i32 {
    grid().manhattan(a, b)
}

/// 短标签，比如 "E3"（列字母 + 行号），日志和界面用。
pub fn label(i: u16) -> String {
    grid().label(i)
}

/// 标签写成对这一格的提及（docs/ref-contract.md）：句子里用。
pub fn said(i: u16) -> String {
    super::refs::RefKind::Tile.mark(i, &label(i))
}

/// 存进事件（`Text`）的提及。
pub fn mention(i: u16) -> crate::l10n::Arg {
    super::refs::RefKind::Tile.kept(i, label(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hq_and_rings() {
        let b = board();
        assert!(b.check().is_empty());
        assert_eq!(ring(hq()), 0);
        assert_eq!(xy(hq()), (b.hq[0], b.hq[1]));
        assert_eq!(neighbors(hq()).count(), 4);
        assert_eq!(neighbors(0).count(), 2);
        assert_eq!(label(0), "A1");
        assert!(all().all(|i| ring(i) <= max_ring()));
        assert!(all().any(|i| ring(i) == max_ring()));
    }
}
