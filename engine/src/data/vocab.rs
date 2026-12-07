//! 这个游戏的词汇（docs/design-v2-decouple.md“R8 记录”）：把数据层通用部分（`data::grammar`）
//! 和规则层（`rules`）要的几样换成这个游戏的——量是 `condition::Qty`，事件种类是
//! `event::EventKind`，对谁读是 `condition::Whom`，标签是 `Tag`，眼前这件事是
//! `condition::EventFilter`，在哪里读是 `condition::Scope`。动词是 `verb::Outcome`（登记表
//! `verb::VERBS`）。

use super::condition::{EventFilter, Param, Qty, Scope, Whom};
use super::event::EventKind;
use super::grammar::{Counted, Reading, Vocab};
use super::Tag;
use serde::Deserializer;

/// 这个游戏。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Game;

impl Vocab for Game {
    type Qty = Qty;
    type Kind = EventKind;
    type Whom = Whom;
    type Tag = Tag;
    type Filter = EventFilter;
    type Scope = Scope;

    const STACKS: Option<Qty> = Some(Qty::Stacks);

    /// 下标，或者格子的标签（`"H7"`）。
    fn place<'de, D: Deserializer<'de>>(d: D) -> Result<crate::kernel::geom::Cell, D::Error> {
        super::unlocks::tile_ref(d)
    }

    fn read_problems(r: &Reading<Game>, scope: Scope, errs: &mut Vec<String>) {
        let (scopes, param, ofs) = r.q.shape();
        let name = format!("{:?}", r.q);
        if !scopes.contains(&scope) {
            errs.push(format!("{name} is not read in {scope:?}"));
        }
        let want = |b: bool, what: &str, errs: &mut Vec<String>| {
            if !b {
                errs.push(format!("{name}: {what}"));
            }
        };
        want(param == Param::OptTag || r.tag.is_none(), "tag", errs);
        want(
            matches!(param, Param::Tile | Param::TileId) == r.tile.is_some(),
            "tile",
            errs,
        );
        want(
            match param {
                Param::Id | Param::TileId => r.id.is_some(),
                Param::OptId => true,
                _ => r.id.is_none(),
            },
            "id",
            errs,
        );
        let of_ok = match r.of {
            None => ofs.is_empty(),
            Some(o) => {
                ofs.contains(&o)
                    && match scope {
                        Scope::Battle => o != Whom::Roster,
                        Scope::Map => o == Whom::Roster,
                    }
            }
        };
        want(of_ok, "of", errs);
    }

    fn count_problems(x: &Counted<Game>, scope: Scope, errs: &mut Vec<String>) {
        if scope != Scope::Map || !x.event.on_map() {
            errs.push(format!("{:?} is not counted in {scope:?}", x.event));
        }
    }

    fn filter_problems(e: &EventFilter, scope: Scope, errs: &mut Vec<String>) {
        if scope != Scope::Battle {
            errs.push("an event is only at hand in a battle".into());
        }
        if e.tag.is_none() && e.reached.is_none() && e.family.is_none() && e.on.is_none() {
            errs.push("event: names nothing".into());
        }
    }

    fn filter_tag(e: &EventFilter) -> Option<Tag> {
        e.tag
    }
}
