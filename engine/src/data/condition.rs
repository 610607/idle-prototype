//! 这个游戏的量的登记表（docs/design-v2-decouple.md“第二阶段”R5，“R5 记录”；R8 拆开）。
//!
//! 条件式的写法、组合、比较和进度是数据层的通用部分（`data::grammar::cond`，另一个游戏也能用）；
//! 这里是这个游戏登记的那一半：能读哪些量（[`Qty`]）、在哪里读（[`Scope`]）、对谁读
//! （[`Whom`]）、“眼前这件事”怎么写（[`EventFilter`]），以及每个量要什么参数。下面几个类型名是
//! 通用类型套上这个游戏的词汇（`data::vocab::Game`），游戏里的代码照旧用它们。
//!
//! 写法（见 `data::grammar::cond`）：`"always"`/`"never"`；`all`/`any`/`not`；
//! `{"read": "tiles_owned", "at_least": 4}`；`{"count": "dispatched", "at_least": 5}`（这一轮，
//! 事件总线记）；`{"event": {"tag": "shock"}}`、`{"event": {"reached": 3}}`（只在战斗里的句式）。
//! 量怎么读由游戏层写（地图上的在 `mech/measure.rs`，战斗里的在 `battle/effects.rs`）。

use super::grammar;
use super::vocab::Game;
use super::{Tag, TagFamily};
use serde::{Deserialize, Serialize};

pub use grammar::Cmp;

/// 条件式（套上这个游戏的词汇）。
pub type Condition = grammar::Condition<Game>;
/// 读一个量和一个数比。
pub type Reading = grammar::Reading<Game>;
/// 某种事件这一轮发生过几次，和一个数比。
pub type Counted = grammar::Counted<Game>;
/// 条件式最底下的一样。
pub type Leaf<'a> = grammar::Leaf<'a, Game>;

/// 量的登记表：内容里能读的数。一张封闭的清单（和事件种类一样），加一种量就是在这里加一项，
/// 在游戏层读它的地方加一支（`match` 没有兜底，编译器会提醒）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Qty {
    // ---- 数据定义的：按数据表里的 id 读 ----
    /// 标签层数（`tag`，不写是对象身上层数最高的那种可叠加标签）。战斗里，`of`：自己、对象、
    /// 我方、敌方；地图上 `of: roster`：花名册和小队里能出战的，身上留到下一仗的层数
    /// （`MapDef::carry_tags`）。
    Stacks,
    /// 身上有几张反应牌（几种反应留下的，牌不叠层）。战斗里，`of` 同上。
    Cards,
    /// 资源存量（`id` 是 `resources.json` 的 id）。
    Res,
    /// 经历计数（`id` 是计数的名字，`counters.json` 或标签定义的 `received_counter`），
    /// `of: roster`：花名册里的人。
    Counter,
    // ---- 游戏层登记的：战斗里 ----
    /// 血量百分比（向下取整）。战斗里 `of`：自己、对象、我方、敌方；地图上 `of: roster`，
    /// 倒下的人算 0。
    HpPct,
    /// 敌方还站着几个。
    Foes,
    /// 第几波。
    Wave,
    /// 第几回合。
    Round,
    /// 在守城（1）还是在进攻（0）。
    Defending,
    /// 对象的定义带不带这个类别标签（`id`），带是 1。局面里的实体（定时句式）和战斗里的单位
    /// 都读它们定义上的类别标签。
    Cat,
    /// 血量（R6，句式的 `add` 能改）。
    Hp,
    /// 反应点。
    Pp,
    /// 护盾。
    Shield,
    /// 防御（句式的 `add` 能按比例改，这一场里一直算）。
    Def,
    /// 这一场守城攒下的镇守度（一场一个数，不看 `of`）。
    Warden,
    /// 站在哪一排：前排 0，后排 1。
    Row,
    /// 站在哪一列：队员是在小队队列里的列（从 0 起，`mech::query::LINEUP`），别的单位是它在本方
    /// 这一排里的入场次序。
    Column,
    // ---- 游戏层登记的：地图上（这一轮的局面） ----
    /// 占着几格（总部不算）。
    TilesOwned,
    /// 这一格（`tile`）占着没有（1/0）。
    Owned,
    /// 这一格（`tile`）有没有地块标签 `id`（1/0）：事件留下的（占领、迷雾），或者别处常驻给来的
    /// （建筑往几格之内给的）。
    Plot,
    /// 这一格（`tile`）上打赢过一场出征战斗没有（1/0，只在有解锁状态的局里记）。
    Won,
    /// 有小队上一趟停在这一格（`tile`）前面没有（1/0）。
    StoppedAt,
    /// 占着的格子里有几座这种建筑（`id`：设施 id 或 `housing`；不写是任何设施，不算住房）。
    Built,
    /// 占着的格子里有几块原来是这种用途（`id`：设施 id 或 `housing`，只有固定地图有）。
    OwnedFormer,
    /// 这个部门（`id`）成立了没有（1/0）。
    Department,
    /// 这一轮出征打赢的场数。
    RouteWins,
    /// 这一轮守住的来潮次数。
    SurgesHeld,
    /// 这一轮抽过几次研究（自动研究也算）。
    ResearchDraws,
    /// 这一轮打出的标签反应次数（带 id 只数那一种，不带是各种加起来）。
    Reactions,
    /// 这一轮打出过几种标签反应。
    ReactionKinds,
    /// 这一轮占下的格数（规章占的也算）。
    TilesClaimed,
    /// 这一轮招了几个人。
    Hired,
    /// 这一轮反击赢了几次。
    CountersWon,
    /// 这一轮定制过几个人。
    Customized,
    /// 这一轮路线到过的最深的环。
    MaxRing,
    /// 有地的街区里最高的信任。
    MaxTrust,
    /// 驻守着几个人。
    Garrisons,
    /// 定了政策的街区数。
    Policies,
    /// 组织的反应图鉴里记了几种反应。
    Codex,
    /// 组织的档案里存了几个人。
    Archived,
    /// 组织收束过几轮。
    Cycles,
    /// 这一轮在进行中（1）还是在轮回之间（0）。
    Active,
    /// 有几支小队的路线走出了自己的地。
    RoutesOut,
    /// 这一轮有没有这样东西（`id`）：持有这张学说，或这件东西装在我方某个能出战的身上。
    Holds,
    /// 小队阵位里站着几个不是人的东西（建筑随队，按接口块算）。
    Marching,
    /// 有地的正式街区有几个（立区）。
    Formal,
    /// 有地的正式街区里，这一类建筑（`id`：设施的 `category`）到了第几档专精（取最高的）。
    Specialty,
    /// 有地的正式街区里最高的信任（政策槽看它）。
    FormalTrust,
    /// 占着的地上的建筑一共升过几级。
    Levels,
}

/// 在哪里读：战斗里（句式的条件），还是地图上（解锁、任务、编排……）。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Battle,
    Map,
}

/// 一个量要什么参数。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Param {
    None,
    OptTag,
    Tile,
    Id,
    OptId,
    /// 一格和一个 id。
    TileId,
}

impl Qty {
    /// 能在哪里读、要什么参数、`of` 能写什么（空：不写 `of`）。
    pub(super) fn shape(self) -> (&'static [Scope], Param, &'static [Whom]) {
        use Param as P;
        use Whom::*;
        const B: &[Scope] = &[Scope::Battle];
        const M: &[Scope] = &[Scope::Map];
        const BM: &[Scope] = &[Scope::Battle, Scope::Map];
        const UNITS: &[Whom] = &[Own, Target, Allies, Foes, SameColumn, Adjacent];
        match self {
            Qty::Stacks => (
                BM,
                P::OptTag,
                &[Own, Target, Allies, Foes, SameColumn, Adjacent, Roster],
            ),
            Qty::Cards => (B, P::None, UNITS),
            Qty::Res => (M, P::Id, &[]),
            Qty::Counter => (M, P::Id, &[Roster]),
            Qty::HpPct => (
                BM,
                P::None,
                &[Own, Target, Allies, Foes, SameColumn, Adjacent, Roster],
            ),
            Qty::Foes | Qty::Wave | Qty::Round | Qty::Defending => (B, P::None, &[]),
            Qty::Cat => (B, P::Id, &[Target]),
            Qty::Hp | Qty::Pp | Qty::Shield | Qty::Def | Qty::Row | Qty::Column => {
                (B, P::None, UNITS)
            }
            Qty::Warden => (B, P::None, &[]),
            Qty::Owned | Qty::Won | Qty::StoppedAt => (M, P::Tile, &[]),
            Qty::Plot => (M, P::TileId, &[]),
            Qty::Built | Qty::Reactions => (M, P::OptId, &[]),
            Qty::OwnedFormer | Qty::Department | Qty::Specialty | Qty::Holds => (M, P::Id, &[]),
            Qty::TilesOwned
            | Qty::RouteWins
            | Qty::SurgesHeld
            | Qty::ResearchDraws
            | Qty::ReactionKinds
            | Qty::TilesClaimed
            | Qty::Hired
            | Qty::CountersWon
            | Qty::Customized
            | Qty::MaxRing
            | Qty::MaxTrust
            | Qty::Garrisons
            | Qty::Policies
            | Qty::Codex
            | Qty::Archived
            | Qty::Cycles
            | Qty::Active
            | Qty::RoutesOut
            | Qty::Marching
            | Qty::Formal
            | Qty::FormalTrust
            | Qty::Levels => (M, P::None, &[]),
        }
    }

    /// 句式的通用动词 `add`/`set` 能不能改它（R6）：现在只有战斗里的这几样。
    pub fn writable(self) -> bool {
        matches!(
            self,
            Qty::Stacks | Qty::Hp | Qty::Pp | Qty::Shield | Qty::Def | Qty::Warden
        )
    }
}

/// 对谁读。读一群人时，“有人满足”就成立（比 `at_least`、`above` 取最大的，比 `at_most`、
/// `below` 取最小的）；一个人也没有就不成立。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Whom {
    /// 带着这条句式的单位自己。
    #[serde(rename = "self")]
    Own,
    /// 事件发生在的那个单位（挨打的、被挂标签的、标签落到的）。
    Target,
    /// 我方还站着的（含自己）。
    Allies,
    /// 敌方还站着的。
    Foes,
    /// 和自己站同一列的本方（前后排，不含自己），还站着的。
    SameColumn,
    /// 挨着自己站的本方（同一列的前后，或同一排的左右），还站着的。
    Adjacent,
    /// 花名册（这一轮的全部队员）。
    Roster,
}

impl Whom {
    /// 读的是一群人。
    pub fn group(self) -> bool {
        matches!(
            self,
            Whom::Allies | Whom::Foes | Whom::SameColumn | Whom::Adjacent | Whom::Roster
        )
    }
}

/// 眼前这件事（战斗里）：和这个标签有关；把对象身上某个标签推到了这么多层；说的标签是这一族
/// 的（`"family": "reaction"`：落下的是一张反应牌）。写了几样就要几样都对。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<Tag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reached: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<TagFamily>,
    /// 这件事发生在谁身上：句式持有者自己（`self`），或它的宿主（`host`：它装在谁的槽里）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<EventOn>,
}

/// [`EventFilter::on`]：事件发生在谁身上，从句式持有者看。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventOn {
    #[serde(rename = "self")]
    Own,
    /// 它装在谁的槽里，就是谁。
    Host,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<Condition, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }

    #[test]
    fn conditions_read_and_write_the_same() {
        crate::data::content();
        for s in [
            r#""always""#,
            r#""never""#,
            r#"{"read":"tiles_owned","at_least":4}"#,
            r#"{"read":"owned","tile":112,"at_least":1}"#,
            r#"{"read":"hp_pct","of":"roster","below":50}"#,
            r#"{"count":"dispatched","at_least":5}"#,
            r#"{"event":{"tag":"shock"}}"#,
            r#"{"all":[{"read":"active","at_least":1},{"not":{"read":"built","above":0}}]}"#,
        ] {
            let c = parse(s).unwrap();
            assert_eq!(serde_json::to_string(&c).unwrap(), s);
        }
        // Where a unit stands, and who stands next to it: read in a battle only.
        for s in [
            r#"{"read":"row","of":"self","at_most":0}"#,
            r#"{"read":"column","of":"target","at_least":1}"#,
            r#"{"read":"hp_pct","of":"same_column","below":50}"#,
            r#"{"read":"stacks","of":"adjacent","tag":"shock","at_least":1}"#,
        ] {
            let c = parse(s).unwrap();
            assert_eq!(serde_json::to_string(&c).unwrap(), s);
            assert!(c.problems(Scope::Battle).is_empty(), "{s}");
            assert!(!c.problems(Scope::Map).is_empty(), "{s}");
        }
        let label = parse(r#"{"read":"won","tile":"H7","at_least":1}"#).unwrap();
        assert!(matches!(
            label,
            Condition::Read(Reading { tile: Some(_), .. })
        ));
    }

    #[test]
    fn bad_conditions_are_refused() {
        crate::data::content();
        for s in [
            r#""sometimes""#,
            r#"{"read":"tiles_owned"}"#,
            r#"{"read":"tiles_owned","at_least":1,"below":3}"#,
            r#"{"read":"nothing","at_least":1}"#,
            r#"{"read":"tiles_owned","count":"dispatched","at_least":1}"#,
            r#"{"count":"dispatched","tag":"shock","at_least":1}"#,
            r#"{"all":[],"at_least":1}"#,
            r#"{"read":"tiles_owned","at_least":1,"extra":2}"#,
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
        let wrong_place = parse(r#"{"read":"tiles_owned","at_least":1}"#).unwrap();
        assert!(!wrong_place.problems(Scope::Battle).is_empty());
        assert!(wrong_place.problems(Scope::Map).is_empty());
        let no_tile = parse(r#"{"read":"owned","at_least":1}"#).unwrap();
        assert!(!no_tile.problems(Scope::Map).is_empty());
        let roster_in_battle = parse(r#"{"read":"hp_pct","of":"roster","below":5}"#).unwrap();
        assert!(!roster_in_battle.problems(Scope::Battle).is_empty());
    }

    #[test]
    fn progress_counts_up_or_flags() {
        let c = Condition::at_least(Qty::TilesOwned, 4);
        assert_eq!(c.progress(&mut |_| Some(2)), Some((2, 4)));
        assert_eq!(c.progress(&mut |_| Some(9)), Some((4, 4)));
        assert_eq!(Condition::Never.progress(&mut |_| None), None);
        assert_eq!(Condition::Always.progress(&mut |_| None), Some((1, 1)));
        let all = Condition::All(vec![
            Condition::at_least(Qty::Active, 1),
            Condition::at_least(Qty::Built, 1),
        ]);
        assert_eq!(all.progress(&mut |_| Some(1)), Some((2, 2)));
        assert_eq!(all.need(), 2);
        let any = Condition::Any(vec![Condition::at_least(Qty::RouteWins, 1)]);
        assert_eq!(any.progress(&mut |_| Some(0)), Some((0, 1)));
    }
}
