//! 条件式和量的登记表（docs/design-v2-decouple.md“第二阶段”R5，“R5 记录”）。
//!
//! 内容里所有“什么时候算成立”都写成同一种条件式（[`Condition`]）：
//!
//! - 常量：`"always"`、`"never"`；
//! - 组合：`{"all": [...]}`、`{"any": [...]}`、`{"not": {...}}`；
//! - 读一个量和一个数比：`{"read": "tiles_owned", "at_least": 4}`，量的名字是 [`Qty`]，参数
//!   （`of` 对谁读、`tag`、`tile`、`id`）看量要什么，比较是 `at_least`、`at_most`、`below`、
//!   `above` 里的一个；
//! - 某种事件发生过几次（这一轮）：`{"count": "dispatched", "at_least": 5}`，事件种类是
//!   `data::event::EventKind`，计数由事件总线（`mech/bus.rs`）按订阅记；
//! - 眼前这件事（只在战斗里的句式）：`{"event": {"tag": "shock"}}`、`{"event": {"reached": 3}}`。
//!
//! 句式的条件（`sentence::Sentence` 的 `if`）、解锁、部门、固定地图的编排和结局、见习任务、
//! 特别队员的出现，都用它。量怎么读由游戏层写（地图上的在 `mech/measure.rs`，战斗里的在
//! `mech/effects.rs`）；这里只管写法、组合和进度，不认识任何一个量的意思。

use super::event::EventKind;
use super::Tag;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 量的登记表：内容里能读的数。一张封闭的清单（和事件种类一样），加一种量就是在这里加一项，
/// 在游戏层读它的地方加一支（`match` 没有兜底，编译器会提醒）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Qty {
    // ---- 数据定义的：按数据表里的 id 读 ----
    /// 标签层数（`tag`，不写是对象身上层数最高的那种可叠加标签）。战斗里，`of`：自己、对象、
    /// 我方、敌方。
    Stacks,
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
    /// 对象的定义带不带这个类别标签（`id`），带是 1。局面里的实体才有类别（定时句式），
    /// 战斗里的单位读出来总是 0。
    Cat,
    /// 血量（R6，句式的 `add` 能改）。
    Hp,
    /// 反应点。
    Pp,
    /// 护盾。
    Shield,
    /// 这一场守城攒下的镇守度（一场一个数，不看 `of`）。
    Warden,
    // ---- 游戏层登记的：地图上（这一轮的局面） ----
    /// 占着几格（总部不算）。
    TilesOwned,
    /// 这一格（`tile`）占着没有（1/0）。
    Owned,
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
    /// 这一轮打出的标签反应次数（各种加起来）。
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
enum Param {
    None,
    OptTag,
    Tile,
    Id,
    OptId,
}

impl Qty {
    /// 能在哪里读、要什么参数、`of` 能写什么（空：不写 `of`）。
    fn shape(self) -> (&'static [Scope], Param, &'static [Whom]) {
        use Param as P;
        use Whom::*;
        const B: &[Scope] = &[Scope::Battle];
        const M: &[Scope] = &[Scope::Map];
        const BM: &[Scope] = &[Scope::Battle, Scope::Map];
        const UNITS: &[Whom] = &[Own, Target, Allies, Foes];
        match self {
            Qty::Stacks => (B, P::OptTag, UNITS),
            Qty::Res => (M, P::Id, &[]),
            Qty::Counter => (M, P::Id, &[Roster]),
            Qty::HpPct => (BM, P::None, &[Own, Target, Allies, Foes, Roster]),
            Qty::Foes | Qty::Wave | Qty::Round | Qty::Defending => (B, P::None, &[]),
            Qty::Cat => (B, P::Id, &[Target]),
            Qty::Hp | Qty::Pp | Qty::Shield => (B, P::None, UNITS),
            Qty::Warden => (B, P::None, &[]),
            Qty::Owned | Qty::Won | Qty::StoppedAt => (M, P::Tile, &[]),
            Qty::Built => (M, P::OptId, &[]),
            Qty::OwnedFormer | Qty::Department | Qty::Specialty => (M, P::Id, &[]),
            Qty::TilesOwned
            | Qty::RouteWins
            | Qty::SurgesHeld
            | Qty::ResearchDraws
            | Qty::Reactions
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
            | Qty::Formal
            | Qty::FormalTrust
            | Qty::Levels => (M, P::None, &[]),
        }
    }
}

impl Qty {
    /// 句式的通用动词 `add`/`set` 能不能改它（R6）：现在只有战斗里的这几样。
    pub fn writable(self) -> bool {
        matches!(
            self,
            Qty::Stacks | Qty::Hp | Qty::Pp | Qty::Shield | Qty::Warden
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
    /// 花名册（这一轮的全部队员）。
    Roster,
}

impl Whom {
    /// 读的是一群人。
    pub fn group(self) -> bool {
        matches!(self, Whom::Allies | Whom::Foes | Whom::Roster)
    }
}

/// 和一个数怎么比。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Cmp {
    /// ≥
    AtLeast,
    /// ≤
    AtMost,
    /// <
    Below,
    /// >
    Above,
}

impl Cmp {
    pub fn test(self, v: i32, n: i32) -> bool {
        match self {
            Cmp::AtLeast => v >= n,
            Cmp::AtMost => v <= n,
            Cmp::Below => v < n,
            Cmp::Above => v > n,
        }
    }

    /// 一群人里拿谁来比：往上比取最大的，往下比取最小的（“有人满足”）。
    pub fn pick(self, vs: impl Iterator<Item = i32>) -> Option<i32> {
        match self {
            Cmp::AtLeast | Cmp::Above => vs.max(),
            Cmp::AtMost | Cmp::Below => vs.min(),
        }
    }
}

/// 读一个量和一个数比。
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub q: Qty,
    pub of: Option<Whom>,
    pub tag: Option<Tag>,
    pub tile: Option<u16>,
    pub id: Option<String>,
    pub cmp: Cmp,
    pub n: i32,
}

/// 某种事件这一轮发生过几次，和一个数比。
#[derive(Clone, Debug, PartialEq)]
pub struct Counted {
    pub event: EventKind,
    pub cmp: Cmp,
    pub n: i32,
}

/// 眼前这件事（战斗里）：和这个标签有关；把对象身上某个标签推到了这么多层。写了几样就要
/// 几样都对。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<Tag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reached: Option<i32>,
}

/// 条件式。
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    Always,
    Never,
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
    Read(Reading),
    Count(Counted),
    Event(EventFilter),
}

/// 条件式最底下的一样：读出来的数交给 [`Condition::holds`] 和 [`Condition::progress`] 去比。
#[derive(Clone, Copy, Debug)]
pub enum Leaf<'a> {
    Read(&'a Reading),
    Count(&'a Counted),
    /// 读出来是 1（是这件事）或 0。
    Event(&'a EventFilter),
}

impl Condition {
    /// 成立没有。`value` 给每一样底下的读数（`None`：没有可读的，比如一个人也没有）。
    pub fn holds(&self, value: &mut dyn FnMut(Leaf) -> Option<i32>) -> bool {
        match self {
            Condition::Always => true,
            Condition::Never => false,
            Condition::All(xs) => xs.iter().all(|x| x.holds(value)),
            Condition::Any(xs) => xs.iter().any(|x| x.holds(value)),
            Condition::Not(x) => !x.holds(value),
            Condition::Read(r) => value(Leaf::Read(r)).is_some_and(|v| r.cmp.test(v, r.n)),
            Condition::Count(c) => value(Leaf::Count(c)).is_some_and(|v| c.cmp.test(v, c.n)),
            Condition::Event(e) => value(Leaf::Event(e)).is_some_and(|v| v >= 1),
        }
    }

    /// 进度 (有, 要)，“有”不超过“要”；`never` 是 None。往上数的读数和计数（`at_least`）给
    /// 读数和门槛；别的比法、事件和“不”只给成立没有（1/1 或 0/1）；`all` 给成立了几项、一共
    /// 几项；`any` 给成立没有。
    pub fn progress(&self, value: &mut dyn FnMut(Leaf) -> Option<i32>) -> Option<(i32, i32)> {
        let flag = |b: bool| Some((b as i32, 1));
        match self {
            Condition::Never => None,
            Condition::Always => flag(true),
            Condition::Read(r) if r.cmp == Cmp::AtLeast => {
                let v = value(Leaf::Read(r)).unwrap_or(0);
                Some((v.min(r.n), r.n))
            }
            Condition::Count(c) if c.cmp == Cmp::AtLeast => {
                let v = value(Leaf::Count(c)).unwrap_or(0);
                Some((v.min(c.n), c.n))
            }
            Condition::All(xs) => {
                let have = xs.iter().filter(|x| x.holds(value)).count() as i32;
                Some((have, xs.len() as i32))
            }
            _ => flag(self.holds(value)),
        }
    }

    /// 要多少（和 [`Condition::progress`] 的“要”一样），不读局面。
    pub fn need(&self) -> i32 {
        match self {
            Condition::Read(r) if r.cmp == Cmp::AtLeast => r.n,
            Condition::Count(c) if c.cmp == Cmp::AtLeast => c.n,
            Condition::All(xs) => xs.len() as i32,
            _ => 1,
        }
    }

    /// 自己和底下的每一项，先根后子。
    pub fn walk(&self) -> Vec<&Condition> {
        let mut out = vec![self];
        let mut k = 0;
        while k < out.len() {
            match out[k] {
                Condition::All(xs) | Condition::Any(xs) => out.extend(xs.iter()),
                Condition::Not(x) => out.push(x),
                _ => {}
            }
            k += 1;
        }
        out
    }

    /// 底下数的事件（事件总线按它订阅计数）。
    pub fn counts(&self) -> impl Iterator<Item = EventKind> + '_ {
        self.walk().into_iter().filter_map(|c| match c {
            Condition::Count(x) => Some(x.event),
            _ => None,
        })
    }

    /// 底下点名的标签。
    pub fn tags(&self) -> Vec<Tag> {
        self.walk()
            .into_iter()
            .filter_map(|c| match c {
                Condition::Read(r) => r.tag,
                Condition::Event(e) => e.tag,
                _ => None,
            })
            .collect()
    }

    /// 写法上的问题：量放错了地方（战斗里读地图上的量）、参数缺了或多了、`of` 写错。
    pub fn problems(&self, scope: Scope) -> Vec<String> {
        let mut errs = Vec::new();
        for c in self.walk() {
            match c {
                Condition::Read(r) => {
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
                    want(param == Param::OptTag || r.tag.is_none(), "tag", &mut errs);
                    want(
                        (param == Param::Tile) == r.tile.is_some(),
                        "tile",
                        &mut errs,
                    );
                    want(
                        match param {
                            Param::Id => r.id.is_some(),
                            Param::OptId => true,
                            _ => r.id.is_none(),
                        },
                        "id",
                        &mut errs,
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
                    want(of_ok, "of", &mut errs);
                }
                Condition::Count(x) => {
                    if scope != Scope::Map || !x.event.on_map() {
                        errs.push(format!("{:?} is not counted in {scope:?}", x.event));
                    }
                }
                Condition::Event(e) => {
                    if scope != Scope::Battle {
                        errs.push("an event is only at hand in a battle".into());
                    }
                    if e.tag.is_none() && e.reached.is_none() {
                        errs.push("event: names nothing".into());
                    }
                }
                _ => {}
            }
        }
        errs
    }

    /// `n` 以上（一个量）。
    pub fn at_least(q: Qty, n: i32) -> Condition {
        Condition::Read(Reading {
            q,
            of: None,
            tag: None,
            tile: None,
            id: None,
            cmp: Cmp::AtLeast,
            n,
        })
    }
}

// ---------------------------------------------------------------------------
// 写法（JSON）

/// 内容里的一个条件式：一个词（`always`、`never`），或者一个对象。
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read: Option<Qty>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<EventKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    event: Option<EventFilter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    all: Option<Vec<Condition>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    any: Option<Vec<Condition>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    not: Option<Box<Condition>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    of: Option<Whom>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tag: Option<Tag>,
    #[serde(
        default,
        deserialize_with = "tile_opt",
        skip_serializing_if = "Option::is_none"
    )]
    tile: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at_least: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at_most: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    below: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    above: Option<i32>,
}

fn tile_opt<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u16>, D::Error> {
    super::unlocks::tile_ref(d).map(Some)
}

impl Raw {
    fn into_condition(self) -> Result<Condition, String> {
        let heads = self.read.is_some() as u8
            + self.count.is_some() as u8
            + self.event.is_some() as u8
            + self.all.is_some() as u8
            + self.any.is_some() as u8
            + self.not.is_some() as u8;
        if heads != 1 {
            return Err(
                "a condition is exactly one of read, count, event, all, any, not".to_string(),
            );
        }
        let cmps: Vec<(Cmp, i32)> = [
            (Cmp::AtLeast, self.at_least),
            (Cmp::AtMost, self.at_most),
            (Cmp::Below, self.below),
            (Cmp::Above, self.above),
        ]
        .into_iter()
        .filter_map(|(c, n)| Some((c, n?)))
        .collect();
        let compares = self.read.is_some() || self.count.is_some();
        let params = self.of.is_some() || self.tag.is_some() || self.tile.is_some();
        if !compares && (!cmps.is_empty() || params || self.id.is_some()) {
            return Err("only read and count take of, tag, tile, id or a comparison".into());
        }
        if self.count.is_some() && (params || self.id.is_some()) {
            return Err("count takes only a comparison".into());
        }
        let cmp = || -> Result<(Cmp, i32), String> {
            match cmps.as_slice() {
                [c] => Ok(*c),
                _ => {
                    Err("read and count take exactly one of at_least, at_most, below, above".into())
                }
            }
        };
        Ok(if let Some(q) = self.read {
            let (cmp, n) = cmp()?;
            Condition::Read(Reading {
                q,
                of: self.of,
                tag: self.tag,
                tile: self.tile,
                id: self.id,
                cmp,
                n,
            })
        } else if let Some(event) = self.count {
            let (cmp, n) = cmp()?;
            Condition::Count(Counted { event, cmp, n })
        } else if let Some(e) = self.event {
            Condition::Event(e)
        } else if let Some(xs) = self.all {
            Condition::All(xs)
        } else if let Some(xs) = self.any {
            Condition::Any(xs)
        } else {
            Condition::Not(self.not.unwrap())
        })
    }

    fn of(c: &Condition) -> Raw {
        let with = |cmp: Cmp, n: i32, mut r: Raw| {
            match cmp {
                Cmp::AtLeast => r.at_least = Some(n),
                Cmp::AtMost => r.at_most = Some(n),
                Cmp::Below => r.below = Some(n),
                Cmp::Above => r.above = Some(n),
            }
            r
        };
        match c {
            Condition::Always | Condition::Never => unreachable!("words"),
            Condition::All(xs) => Raw {
                all: Some(xs.clone()),
                ..Raw::default()
            },
            Condition::Any(xs) => Raw {
                any: Some(xs.clone()),
                ..Raw::default()
            },
            Condition::Not(x) => Raw {
                not: Some(x.clone()),
                ..Raw::default()
            },
            Condition::Event(e) => Raw {
                event: Some(e.clone()),
                ..Raw::default()
            },
            Condition::Count(x) => with(
                x.cmp,
                x.n,
                Raw {
                    count: Some(x.event),
                    ..Raw::default()
                },
            ),
            Condition::Read(r) => with(
                r.cmp,
                r.n,
                Raw {
                    read: Some(r.q),
                    of: r.of,
                    tag: r.tag,
                    tile: r.tile,
                    id: r.id.clone(),
                    ..Raw::default()
                },
            ),
        }
    }
}

impl Serialize for Condition {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Condition::Always => s.serialize_str("always"),
            Condition::Never => s.serialize_str("never"),
            c => Raw::of(c).serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Condition {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::String(w) => match w.as_str() {
                "always" => Ok(Condition::Always),
                "never" => Ok(Condition::Never),
                _ => Err(D::Error::custom(format!(
                    "condition: unknown word {w:?} (always, never, or an object)"
                ))),
            },
            v => {
                let raw: Raw = serde_json::from_value(v).map_err(D::Error::custom)?;
                raw.into_condition().map_err(D::Error::custom)
            }
        }
    }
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
