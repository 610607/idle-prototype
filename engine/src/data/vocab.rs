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
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

/// 见闻里一句话的谓语（陈述的语法登记在 `claims.json`）。
#[derive(
    Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Pred {
    /// 主语身上有宾语这个标签。
    Has,
    /// 主语离开了这张图（被押走）。
    Left,
    /// 主语和宾语挨着发生了反应表“挨着”的第 `by` 行（打招呼、吵架、偷钱袋……）。
    Met,
    /// 主语的身份是宾语（身份族，排斥位：一个人只有一个身份）。
    Is,
    /// 场合（#560）：主语听到了和自己认定的不一样的说法。
    Doubt,
    /// 场合：主语在宾语（格子上、附近地上的东西）旁边开打。
    Ground,
    /// 场合：主语放下了宾语。
    Put,
    /// 场合：主语在宾语旁边待机。
    Rest,
    /// 场合：主语在附近看见宾语做了一件事（碰面行 id 或小队动手）。
    Saw,
    /// 场合：战斗里宾语这个状态标签挂到了主语身上。
    Landed,
    /// 场合：主语带着宾语这个标签（特质等一直带着的，#561）。
    Carry,
    /// 战斗里的时机（#560，句式的 `when`）：主语入场。
    Enter,
    /// 主语的回合开始。
    RoundStart,
    /// 主语（我方）被宾语瞄准。
    AllyTargeted,
    /// 主语（我方）挨了宾语的打。
    AllyHit,
    /// 主语（我方）血量掉到残血线下。
    AllyLowHp,
    /// 主语身上的宾语标签被用掉。
    Consumed,
    /// 主语身上的宾语标签跳了一下（回合开始按层数生效）。
    Tick,
    /// 主语打中了宾语。
    Hit,
    /// 主语被挂上了宾语标签。
    Tagged,
    /// 主语的护盾破了。
    ShieldBroken,
    /// 主语身上的宾语标签加过了上限。
    Overflow,
}

/// 陈述里的角色：主语 `s`、宾语 `o`、按哪一行 `by`。
#[derive(
    Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    S,
    O,
    By,
}

impl super::grammar::claim::Words for Game {
    /// 小地图上的组（行号）。
    type Thing = u32;
    type Verb = Pred;
    type Role = Role;
    type Label = Tag;

    fn within(l: Tag, family: Tag) -> bool {
        l.under(family)
    }

    fn family(l: Tag) -> Option<Tag> {
        l.parent()
    }
}

/// 这个游戏的一句陈述。
pub type Statement = super::grammar::claim::Statement<Game>;
