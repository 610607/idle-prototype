//! 棋盘：多大、总部在哪（`balance.json` 的 `board`）。几何本身在引擎层（`kernel::geom::Grid`），
//! 它不认识尺寸；机制层和客户端经这里取几何。
//!
//! 每张图带自己的棋盘（#245）：局面里存一份 [`Board`]（`Cycle::board`），推进、下命令、出画面
//! 这些入口用 [`within`] 声明“现在算的是哪张图”，这里的自由函数读当前这张图的棋盘；可以嵌套
//! （在一张图里打开另一张，出来还原）。不在任何一张图里调用时用 `balance.json` 的那块
//! （[`default_board`]）：内容数据载入、检查和只有一种棋盘的老代码都走这条。新写的模块显式
//! 收 `Grid`，不用这个作用域；规则层、引擎层本来就显式收。

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::kernel::geom::{Cell, Grid};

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
    pub fn hq(&self) -> Cell {
        self.grid()
            .idx(self.hq[0], self.hq[1])
            .expect("balance.json board: hq off the board")
    }

    /// 形状检查。
    pub fn check(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if self.w < 1
            || self.h < 1
            || self.w > 26
            || self.w as i64 * self.h as i64 > Cell::MAX as i64
        {
            errs.push("balance.json board: size out of range".into());
        }
        if self.grid().idx(self.hq[0], self.hq[1]).is_none() {
            errs.push("balance.json board: hq off the board".into());
        }
        errs
    }
}

static BOARD: OnceLock<Board> = OnceLock::new();

thread_local! {
    static HERE: std::cell::Cell<Option<Board>> = const { std::cell::Cell::new(None) };
}

/// 当前这张图的棋盘：在 [`within`] 里是那张图的，不在任何一张图里是 [`default_board`]。
#[inline]
pub fn board() -> Board {
    HERE.with(|h| h.get()).unwrap_or_else(|| *default_board())
}

/// 在这张图里：到返回的守卫被丢掉之前，这一线程的 [`board`] 和这里的自由函数都读 `b`；
/// 丢掉时还原成进来以前的那块（可以嵌套）。
#[must_use = "the board scope ends when the guard is dropped"]
pub fn within(b: Board) -> Within {
    Within(HERE.with(|h| h.replace(Some(b))))
}

/// 在这张图里算 `f`。
pub fn on<R>(b: Board, f: impl FnOnce() -> R) -> R {
    let _here = within(b);
    f()
}

/// [`within`] 的守卫。
pub struct Within(Option<Board>);

impl Drop for Within {
    fn drop(&mut self) {
        HERE.with(|h| h.set(self.0));
    }
}

/// `balance.json` 里的棋盘：新开的图默认用它。内容数据载入时就要用（地块标签 `"H7"` 要换成
/// 下标），所以单独读，不等 [`super::content`]。
pub fn default_board() -> &'static Board {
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

/// 是不是 `balance.json` 的那块（画面里省掉不写）。
pub fn is_default(b: &Board) -> bool {
    b == default_board()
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
pub fn all() -> std::ops::Range<Cell> {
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
pub fn hq() -> Cell {
    board().hq()
}

/// 离总部最远的一环。
#[inline]
pub fn max_ring() -> i32 {
    grid().max_ring(hq())
}

#[inline]
pub fn xy(i: Cell) -> (i32, i32) {
    grid().xy(i)
}

#[inline]
pub fn idx(x: i32, y: i32) -> Option<Cell> {
    grid().idx(x, y)
}

/// 离总部几环（切比雪夫距离）：总部是 0。
#[inline]
pub fn ring(i: Cell) -> i32 {
    grid().ring(hq(), i)
}

pub fn neighbors(i: Cell) -> impl Iterator<Item = Cell> {
    grid().neighbors(i)
}

pub fn adjacent(a: Cell, b: Cell) -> bool {
    grid().adjacent(a, b)
}

pub fn manhattan(a: Cell, b: Cell) -> i32 {
    grid().manhattan(a, b)
}

/// 短标签，比如 "E3"（列字母 + 行号），日志和界面用。
pub fn label(i: Cell) -> String {
    grid().label(i)
}

/// 标签写成对这一格的提及（docs/ref-contract.md）：句子里用。
pub fn said(i: Cell) -> String {
    super::refs::RefKind::Tile.mark(i, &label(i))
}

/// 存进事件（`Text`）的提及。
pub fn mention(i: Cell) -> crate::l10n::Arg {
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

    #[test]
    fn a_label_means_the_cell_of_the_board_it_is_read_on() {
        use crate::data::unlocks::parse_label;
        let small = Board {
            w: 9,
            h: 9,
            hq: [4, 4],
        };
        let d = *default_board();
        // C2：第三列、第二行。
        assert_eq!(parse_label("C2"), Some(d.w as Cell + 2));
        assert_eq!(on(small, || parse_label("C2")), Some(9 + 2));
        // 嵌套：出来还原成外面那张图。
        let big = Board {
            w: 21,
            h: 21,
            hq: [10, 10],
        };
        on(big, || {
            assert_eq!(on(small, || hq()), 4 * 9 + 4);
            assert_eq!(hq(), 10 * 21 + 10);
            assert_eq!(parse_label("U21"), Some(21 * 21 - 1));
        });
        assert_eq!(on(small, || parse_label("J1")), None);
        assert_eq!(board(), d);
    }
}
