//! 足迹核对（#215 算子化）：开着时，句式的每一步执行前后各看一遍局面，记下它实际写了哪些量，
//! 和它登记的足迹（`data::footprint`）比。写了没登记的量就记一条。
//!
//! 一步里又引起别的句式（事件、反应表、溢出……）时，那些句式自己的步各算各的：进入里面那一步
//! 之前，外面这一步到此为止写的先记下；出来以后外面这一步从那时的局面接着比。所以一步的足迹
//! 只管它自己和引擎随之必然做的事。
//!
//! 只看玩法状态（血、护盾、反应点、防御、标签和反应牌、吸收存下的层数、行动次序、镇守度、
//! 站位）；战报和统计（造成的伤害、挂过几层……）不算量。关着时只多一次线程局部的读。

use super::Num;
use super::{Battle, Mode, Then};
use crate::data::condition::Qty;
use crate::data::footprint::Field;
use crate::data::grammar::Touches;
use crate::data::Tag;
use std::cell::{Cell, RefCell};

/// 一个单位的玩法状态。
#[derive(Clone, PartialEq)]
struct UnitState {
    hp: i32,
    alive: bool,
    shield: i32,
    pp: i32,
    def: i32,
    turn: (i32, i32, bool),
    tags: Vec<i32>,
    cards: Vec<i32>,
    charge: Vec<i32>,
    place: (u8, u16),
}

#[derive(Clone, PartialEq)]
struct State {
    units: Vec<UnitState>,
    warden: i32,
}

fn state(b: &Battle) -> State {
    State {
        units: b
            .units
            .iter()
            .map(|u| UnitState {
                hp: u.n[Num::Hp],
                alive: u.alive,
                shield: u.n[Num::Shield],
                pp: u.pp.now,
                def: u.n[Num::Def],
                turn: (u.ap.now, u.skip, u.resonance_used),
                tags: u.tags.as_slice().to_vec(),
                cards: u.card_until.as_slice().to_vec(),
                charge: u.charge.as_slice().to_vec(),
                place: (u.row as u8, u.column),
            })
            .collect(),
        warden: b.warden_gain,
    }
}

/// 两次之间写了什么。
fn written(a: &State, b: &State, out: &mut Vec<Field>) {
    let mut put = |f: Field| {
        if !out.contains(&f) {
            out.push(f);
        }
    };
    if a.warden != b.warden {
        put(Field::Q(Qty::Warden));
    }
    // 新入场的单位不算谁写的（入场由调度做）。
    for (x, y) in a.units.iter().zip(&b.units) {
        if x.hp != y.hp || x.alive != y.alive {
            put(Field::Q(Qty::Hp));
        }
        if x.shield != y.shield {
            put(Field::Q(Qty::Shield));
        }
        if x.pp != y.pp {
            put(Field::Q(Qty::Pp));
        }
        if x.def != y.def {
            put(Field::Q(Qty::Def));
        }
        if x.turn != y.turn {
            put(Field::Turn);
        }
        if x.cards != y.cards {
            put(Field::Q(Qty::Cards));
        }
        for (i, ((p, q), (c, d))) in x
            .tags
            .iter()
            .zip(&y.tags)
            .zip(x.charge.iter().zip(&y.charge))
            .enumerate()
        {
            if p != q || c != d {
                let t = Tag::held().find(|t| t.idx() == i).expect("a held tag");
                put(Field::of_tag(t));
            }
        }
        if x.place != y.place {
            put(Field::Q(Qty::Row));
        }
    }
}

struct Frame {
    at: State,
    wrote: Vec<Field>,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static FRAMES: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
    static FOUND: RefCell<Audit> = const { RefCell::new(Audit { misses: Vec::new(), seen: Vec::new() }) };
}

/// 核对的结果。
#[derive(Debug, Default)]
pub struct Audit {
    /// 写了没登记的量：每种（动词、场合、写了什么）一条。
    pub misses: Vec<String>,
    /// 每个动词跑了几步、实际写过哪些量（看覆盖面、找登记多了的）。
    pub seen: Vec<(&'static str, usize, Vec<Field>)>,
}

pub(super) fn on() -> bool {
    ON.with(|o| o.get())
}

/// 一步开始。
pub(super) fn enter(b: &Battle) {
    let now = state(b);
    FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        if let Some(outer) = f.last_mut() {
            written(&outer.at, &now, &mut outer.wrote);
        }
        f.push(Frame {
            at: now,
            wrote: Vec::new(),
        });
    });
}

/// 一步结束：比它写的和它登记的。
pub(super) fn leave(b: &Battle, mode: Mode, step: &Then) {
    let now = state(b);
    let mut wrote = FRAMES.with(|f| {
        let mut f = f.borrow_mut();
        let mut me = f.pop().expect("a step that started");
        written(&me.at, &now, &mut me.wrote);
        if let Some(outer) = f.last_mut() {
            outer.at = now;
        }
        me.wrote
    });
    let name = step.spec().name;
    let declared = step.footprint();
    FOUND.with(|a| {
        let mut a = a.borrow_mut();
        let k = match a.seen.iter().position(|s| s.0 == name) {
            Some(k) => k,
            None => {
                a.seen.push((name, 0, Vec::new()));
                a.seen.len() - 1
            }
        };
        a.seen[k].1 += 1;
        for w in &wrote {
            if !a.seen[k].2.contains(w) {
                a.seen[k].2.push(*w);
            }
        }
        wrote.retain(|w| !declared.writes(*w));
        if !wrote.is_empty() {
            let line = format!(
                "{name} ({mode:?}) wrote {wrote:?}, declared {:?}",
                declared.writes
            );
            if !a.misses.contains(&line) {
                a.misses.push(line);
            }
        }
    });
}

/// 不经过动词、由别处攒在一起算的一步（几条句式的同类步把万分比加起来做一次）：核对时当成
/// 一步看，足迹按 `step`（合起来的那一步）比。
pub(super) fn merged<'a, 'd, R>(
    b: &mut Battle<'a, 'd>,
    mode: Mode,
    step: &Then,
    f: impl FnOnce(&mut Battle<'a, 'd>) -> R,
) -> R {
    if !on() {
        return f(b);
    }
    enter(b);
    let r = f(b);
    leave(b, mode, step);
    r
}

/// 开着核对做 `f`，交回结果和核对到的。
pub fn audit_footprints<R>(f: impl FnOnce() -> R) -> (R, Audit) {
    let was = ON.with(|o| o.replace(true));
    let r = f();
    ON.with(|o| o.set(was));
    let found = FOUND.with(|a| std::mem::take(&mut *a.borrow_mut()));
    (r, found)
}
