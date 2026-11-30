//! 事件（docs/design-v2-decouple.md“第二阶段”，R4）。
//!
//! 事件是“某件事发生了”：哪一种（[`EventKind`]）、发生在谁身上、谁引起的、和哪个标签有关、
//! 多少。句式的时机（`sentence::When`）和经历计数表（`counters.json`）的 `on` 都是事件种类的
//! 名字。游戏层在事情发生的地方发事件；规则层（`mech/bus.rs`，战斗里是 `mech/listen.rs`）找出
//! 订阅它的句式和计数，按固定的顺序检查条件、交给执行的地方。
//!
//! 事件不进存档：战斗是纯函数，地图上的事件当场分发完。

use super::condition::Qty;
use super::sentence::When;
use super::Tag;
use serde::{Deserialize, Serialize};

/// 事件种类。前十一种发生在一场战斗里，`Clock` 是地图上的时钟，接着七种是队员的经历（战斗打完、
/// 出征回城、守城、驻守时报给经历计数），最后几种是玩家亲手做的事（命令被接受以后，R5：解锁、
/// 任务、编排的“做过几次”数的就是它们）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// 入场。发生在入场的单位身上。
    Enter,
    /// 回合开始。发生在每个还站着的上场单位身上。
    RoundStart,
    /// 一个单位被对方的攻击选中。发生在被选中的单位身上，攻击者引起。
    AllyTargeted,
    /// 一个单位挨了打。
    AllyHit,
    /// 一个单位挨打后血量低于残血线（`balance.json` 的 `battle_low_hp_pct`）。
    AllyLowHp,
    /// 标签落到了对方身上。
    TagLanded,
    /// 对方身上的标签被消耗了。
    TagConsumed,
    /// 标签跳动（回合开始时按层数生效的那一下）。
    TagTick,
    /// 攻击命中。攻击者引起。
    OwnHit,
    /// 一个单位被挂上了标签。
    Tagged,
    /// 一个单位的护盾破了。
    ShieldBroken,
    /// 地图上的时钟走到了某一刻（数：这一刻）。“每隔多久”的句式听它。
    Clock,
    /// 一场战斗里被挂上了标签（数：层数）。标签定义的 `received_counter` 也听它。
    TagReceived,
    /// 一场战斗里消耗了对方的标签（数：层数）。
    TagsConsumed,
    /// 一场战斗打完时还站着，但血在残血线以下（数：1）。
    SurvivedLowHp,
    /// 出征打赢了一场（数：1）。
    RouteFightWon,
    /// 驻守的格子守住了一次来潮（数：1）。
    SurgeHeld,
    /// 出征回城，这一趟揭开了迷雾（数：格数）。
    TilesRevealed,
    /// 驻守在裂隙格上过了一小时（数：1）。
    RiftGarrisonHour,
    /// 玩家亲手派遣了一次（派遣、推进令）。
    Dispatched,
    /// 玩家设了一条不空的路线。
    RouteSet,
    /// 玩家占了一格。
    Claimed,
    /// 玩家建了一座建筑（住房也算）。
    Built,
    /// 玩家招了一个人。
    Hired,
    /// 玩家亲手治疗了一次（用药线的不算）。
    Healed,
    /// 玩家给人穿上了一件装备。
    Equipped,
    /// 玩家挪了一座建筑，或从库房摆出一座（重摆）。
    Rearranged,
    /// 玩家让一个街区自动摆放了一次。
    AutoLaidOut,
}

impl EventKind {
    /// 全部种类，按上面的顺序。
    pub const ALL: [EventKind; 28] = [
        EventKind::Enter,
        EventKind::RoundStart,
        EventKind::AllyTargeted,
        EventKind::AllyHit,
        EventKind::AllyLowHp,
        EventKind::TagLanded,
        EventKind::TagConsumed,
        EventKind::TagTick,
        EventKind::OwnHit,
        EventKind::Tagged,
        EventKind::ShieldBroken,
        EventKind::Clock,
        EventKind::TagReceived,
        EventKind::TagsConsumed,
        EventKind::SurvivedLowHp,
        EventKind::RouteFightWon,
        EventKind::SurgeHeld,
        EventKind::TilesRevealed,
        EventKind::RiftGarrisonHour,
        EventKind::Dispatched,
        EventKind::RouteSet,
        EventKind::Claimed,
        EventKind::Built,
        EventKind::Hired,
        EventKind::Healed,
        EventKind::Equipped,
        EventKind::Rearranged,
        EventKind::AutoLaidOut,
    ];
    /// 种类数（订阅表按它开格）。
    pub const N: usize = Self::ALL.len();

    /// 在 [`EventKind::ALL`] 里的位置。
    pub fn idx(self) -> usize {
        self as usize
    }

    /// 发生在一场战斗里（只有战斗里的句式听得到）。
    pub fn in_battle(self) -> bool {
        self.idx() < EventKind::Clock.idx()
    }

    /// 队员的经历：经历计数表能听的只有这些。
    pub fn experience(self) -> bool {
        self.idx() > EventKind::Clock.idx() && self.idx() <= EventKind::RiftGarrisonHour.idx()
    }

    /// 地图上发生、能按“这一轮几次”数的（条件式的 `count`）：经历和玩家做的事，不含时钟。
    pub fn on_map(self) -> bool {
        self.idx() > EventKind::Clock.idx()
    }
}

impl When {
    /// 这个时机听的事件。常驻（`always`）和主动技能（`ordered`，由指令挑）不是事件。
    pub fn event(self) -> Option<EventKind> {
        Some(match self {
            When::Always | When::Ordered => return None,
            When::Enter => EventKind::Enter,
            When::RoundStart => EventKind::RoundStart,
            When::AllyTargeted => EventKind::AllyTargeted,
            When::AllyHit => EventKind::AllyHit,
            When::AllyLowHp => EventKind::AllyLowHp,
            When::TagLanded => EventKind::TagLanded,
            When::TagConsumed => EventKind::TagConsumed,
            When::TagTick => EventKind::TagTick,
            When::OwnHit => EventKind::OwnHit,
            When::Tagged => EventKind::Tagged,
            When::ShieldBroken => EventKind::ShieldBroken,
            When::Every { .. } => EventKind::Clock,
        })
    }
}

/// 一件发生了的事。`U` 是游戏层给“谁”的编号：战斗里是单位的下标，地图上是队员的编号。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Event<U> {
    pub kind: EventKind,
    /// 发生在谁身上（挨打的、被挂标签的、入场的、记经历的队员）。
    pub on: Option<U>,
    /// 谁引起的（攻击者、挂标签的、消耗标签的）。
    pub by: Option<U>,
    /// 和哪个标签有关。
    pub tag: Option<Tag>,
    /// 和哪个量有关（R6）：`n` 数的是什么。说到标签的事件是 `stacks`，护盾破裂是 `shield`。
    pub q: Option<Qty>,
    /// 多少（层数、格数、次数；时钟是这一刻）。
    pub n: i64,
}

impl<U> Event<U> {
    pub fn new(kind: EventKind) -> Event<U> {
        Event {
            kind,
            on: None,
            by: None,
            tag: None,
            q: None,
            n: 0,
        }
    }
    pub fn on(self, u: U) -> Event<U> {
        Event {
            on: Some(u),
            ..self
        }
    }
    pub fn by(self, u: U) -> Event<U> {
        Event {
            by: Some(u),
            ..self
        }
    }
    pub fn tag(self, t: Tag) -> Event<U> {
        Event {
            tag: Some(t),
            q: Some(Qty::Stacks),
            ..self
        }
    }
    /// 和哪个量有关，有多少。
    pub fn about(self, q: Qty, n: i64) -> Event<U> {
        Event {
            q: Some(q),
            n,
            ..self
        }
    }
    pub fn n(self, n: i64) -> Event<U> {
        Event { n, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_listed_in_order() {
        for (i, k) in EventKind::ALL.iter().enumerate() {
            assert_eq!(k.idx(), i, "{k:?}");
        }
    }

    #[test]
    fn every_moment_but_standing_and_ordered_is_an_event() {
        assert_eq!(When::Always.event(), None);
        assert_eq!(When::Ordered.event(), None);
        assert_eq!(When::Every { secs: 60 }.event(), Some(EventKind::Clock));
        assert!(When::TagLanded.event().is_some_and(EventKind::in_battle));
    }
}
