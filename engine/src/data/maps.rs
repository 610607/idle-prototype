//! 地图的节奏（`Pace`）：一局里时间怎么走。随机地图用 `balance.json` 里的那组数
//! （[`Balance::pace`](super::Balance::pace)），固定地图在 `maps.json` 里自带一组。
//!
//! 产出仍按“每小时”写。节奏里的“一小时”是 `3600 / output_mult` 秒（随机地图就是一小时），
//! 资源按每小时的速率连续累积（账本，`mech::ledger`）。

use serde::{Deserialize, Serialize};

/// 一局的节奏：行军、战斗、休整、经济结算和来潮的时间，都是秒。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pace {
    /// 走过一格自己的地。
    pub travel_owned: i64,
    /// 走过一格别人的地（要打的格子）。
    pub travel_unowned: i64,
    /// 战斗按回合计时：每回合几秒（`battle_secs` 为 0 时用）。
    pub battle_round_secs: i64,
    /// 大于 0 时一场战斗固定算这么多秒，不看回合数。
    #[serde(default)]
    pub battle_secs: i64,
    /// 一趟最短几秒。
    pub min_trip_secs: i64,
    /// 产出倍数：一小时的产出在 `3600 / output_mult` 秒里出完。必须整除 3600。
    pub output_mult: i64,
    /// 倒下的队员回到家以后多久站起来（读条）。
    pub get_up_secs: i64,
    /// 在家休养：没出门、没倒下的队员每过节奏上的一小时回这么多血（生命上限的万分比）。
    /// 随机地图读 `balance.json` 的 `rest_bp`。0 是不回。只是兜底，免得没药又打不动的时候卡死。
    #[serde(default)]
    pub rest_bp: i64,
    /// 每格多久来一次潮；0 是不来潮。
    pub surge_interval: i64,
    /// 来潮错开成几个时段（各格的相位是 `surge_interval / surge_slots` 的整数倍）。
    pub surge_slots: i64,
    /// 潮汐表往前算多久。
    pub tide_horizon: i64,
}

impl Pace {
    /// 这张地图上的“一小时”有几秒：产出、信任、人才、人口这些按小时写的东西，在这么多秒里
    /// 走完一小时的量。
    pub fn hour_secs(&self) -> i64 {
        3600 / self.output_mult.max(1)
    }

    /// 一趟的时长：来回的路，加上打的那几场。
    pub fn trip_secs(&self, travel: i64, battles: i64, rounds: i64) -> i64 {
        let fight = if self.battle_secs > 0 {
            battles * self.battle_secs
        } else {
            rounds * self.battle_round_secs
        };
        (travel * 2 + fight).max(self.min_trip_secs)
    }

    /// 环线一圈的时长：路只走一遍（`travel` 含回到起点的那一步），加上打的那几场。
    pub fn loop_secs(&self, travel: i64, battles: i64, rounds: i64) -> i64 {
        (self.trip_secs(0, battles, rounds) + travel).max(self.min_trip_secs)
    }

    /// 自查：倍数要整除 3600，来潮要有时段。
    pub fn check(&self, ctx: &str) -> Vec<String> {
        let mut errs = Vec::new();
        if self.output_mult <= 0 || 3600 % self.output_mult != 0 {
            errs.push(format!("{ctx}: output_mult must divide 3600"));
        }
        if self.surge_interval < 0 || (self.surge_interval > 0 && self.surge_slots <= 0) {
            errs.push(format!("{ctx}: surges need slots"));
        }
        if !(0..=10_000).contains(&self.rest_bp) {
            errs.push(format!("{ctx}: rest_bp must be 0..=10000"));
        }
        if self.get_up_secs < 1 {
            errs.push(format!("{ctx}: get_up_secs must be positive"));
        }
        if self.travel_owned < 0 || self.travel_unowned < 0 || self.min_trip_secs < 1 {
            errs.push(format!("{ctx}: travel and trip times must be positive"));
        }
        errs
    }
}

// ---------------------------------------------------------------------------
// Fixed maps (`maps.json`)
// ---------------------------------------------------------------------------

/// Terrain a fixed map can lay down.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapTerrain {
    Hq,
    City,
    Barrier,
}

/// What one legend letter of a fixed map stands for.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapTileDef {
    pub terrain: MapTerrain,
    /// Index into the map's `districts`.
    #[serde(default)]
    pub district: Option<u16>,
    /// 难度档: the level its enemies and loot count as (in place of the ring). Default: the
    /// map's `level` (city tiles) or 0.
    #[serde(default)]
    pub level: Option<i32>,
    /// Starting wardenship; default: the map's `warden`.
    #[serde(default)]
    pub warden: Option<i32>,
    /// 巢穴强度 in basis points; default 10000.
    #[serde(default)]
    pub danger_bp: Option<i32>,
    #[serde(default)]
    pub natives: i32,
    /// 曾经的用途: the facility id (or `housing`) this plot suits.
    #[serde(default)]
    pub former: Option<String>,
    /// Revealed from the start (the tiles next to the HQ always are).
    #[serde(default)]
    pub revealed: bool,
    /// Enemy ids per wave.
    #[serde(default)]
    pub waves: Vec<Vec<String>>,
    /// 这一格的小地图（`skirmish.json` 的 id，#288）：小队能进去逐个击破，全部组打掉这一格就
    /// 能占（`Command::Sweep`）。写了就不用写 `waves`：大地图车轮战打的就是它的全部组。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skirmish: Option<String>,
    /// A `script` entry of the map: until it fires the tile is barrier (and hidden); when it
    /// fires the tile is laid down as written here and shown. A chapter's part of the map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapDistrictDef {
    /// Index into the `names.district` list.
    pub name: u16,
    /// District flavour trait.
    pub flavor: String,
}

/// A fixed map: a `size` grid in the middle of the board (everything around it is barrier),
/// drawn as `rows` of legend letters, with its own starting crew, resources and pace.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MapDef {
    pub id: String,
    /// 这张图自己的棋盘（#245）。不写就用 `balance.json` 的那块。这张图里写的格子标签
    /// （`"H7"`）按它换成下标（载入时在它里面读，`super::parse_maps`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<super::board::Board>,
    /// Width and height.
    pub size: [i32; 2],
    /// One string per row, one legend letter per tile.
    pub rows: Vec<String>,
    pub legend: std::collections::BTreeMap<String, MapTileDef>,
    /// Default 难度档 of city tiles.
    pub level: i32,
    /// Default starting wardenship of city tiles.
    pub warden: i32,
    pub districts: Vec<MapDistrictDef>,
    /// Classes of the starting crew; all of them make up the first squad.
    pub crew: Vec<String>,
    pub resources: super::Resources,
    pub pace: Pace,
    /// The unlock profile a game on this map starts with (`unlocks.json`, `profiles`).
    /// Left out: `start.json`'s `profile` (filled in when the content loads).
    #[serde(default)]
    pub unlocks: String,
    /// Claim and building prices on this map, in place of `balance.json`'s `costs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub costs: Option<Costs>,
    /// 正式街区的上限 on this map, in place of `balance.json`'s `zoning`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zoning: Option<Zoning>,
    /// Rows of the reaction table that are off by default (`dormant`) and on on this map.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<String>,
    /// 建筑升级 prices and gains on this map, in place of `balance.json`'s `building_upgrade`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub building_upgrade: Option<super::BuildingUpgrade>,
    /// The policies a district on this map may choose from (empty: all of them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub policies: Vec<String>,
    /// The trust a formal district needs for a policy, in place of `balance.json`'s
    /// `trust_policy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_policy: Option<i32>,
    /// 编排好的赠送和提示 (`mech::script`): each entry fires once, in this order, when its
    /// condition holds.
    #[serde(default)]
    pub script: Vec<ScriptEntry>,
    /// False: districts grow no talent, so no candidate comes by itself (only the script's).
    #[serde(default = "yes")]
    pub talent: bool,
    /// Routes walk through a tile that is claimable but not claimed yet instead of fighting it
    /// again, and a manual dispatch to one is refused (claim it instead).
    #[serde(default)]
    pub pass_claimable: bool,
    /// The starting crew and the script's walk-ins come out the same on every seed: rarity 1,
    /// every attribute at the middle of its roll, the first traits of the class's pool
    /// (`mech::operative::steady`). Only names still differ. A scripted fight such as the
    /// tutorial's gate is then tuned once, not against the spread of the rolls.
    #[serde(default)]
    pub steady_crew: bool,
    /// Once this script entry has fired, tags that linger (`TagDef::lingers`) stay on an operative
    /// from one route fight to the next until a medical building on the route, a heal or going
    /// down clears them (the tutorial teaches it in chapter two). None: they never do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry_tags: Option<String>,
    /// Most seconds of absence one catch-up simulates (0: no bound); the rest of a longer absence
    /// is skipped as if the game had been paused (`mech::sim::advance`).
    #[serde(default)]
    pub offline_cap_secs: i64,
    /// Whether the stock on hand counts toward the surge threat on this map (in place of
    /// `balance.json`'s `threat_reads_stock`; #275: a setting of each big map).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threat_reads_stock: Option<bool>,
    /// The 用药线's reserve a game on this map starts with (`Org::med_line`), in place of
    /// `balance.json`'s `med_line_reserve`: a map with a small medicine stock wants a small one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub med_reserve: Option<i64>,
    /// The first research draw of a game on this map offers exactly these doctrines (those not
    /// held yet), in place of a random three (`mech::doctrine`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub first_draw: Vec<String>,
    /// How the map ends (`mech::script`): once the condition holds the chapter is over, the
    /// organisation keeps the record and the player may leave for a formal run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<Ending>,
    /// 家（#263，家与远征骨架第 3 步）：一张一直玩下去的大地图，只增不减。没有收束、带走一人、
    /// 离开这张图，也不写 `ending`。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub home: bool,
    /// 编排照哪张图的走（`maps.json` 里另一张图的 id）：载入时先抄那张图的编排（文字也用那张图
    /// 的），这张图自己写的同 id 条目替换它，其余的接在后面（`super::parse_maps`）。家开局照搬
    /// 旧教学关的四章就是这样接的。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
    #[serde(skip)]
    pub name: String,
}

impl ScriptEntry {
    /// 这一条的文字在哪张图的 key 下：抄来的用来源图的，自己的用 `map`。
    pub fn text_map<'a>(&'a self, map: &'a str) -> &'a str {
        self.text_of.as_deref().unwrap_or(map)
    }
}

fn yes() -> bool {
    true
}

/// One scripted step of a fixed map: when `when` holds (and the entry `after` names has fired),
/// it gives `give` and, with `hint`, shows the one-line hint `event.hint.<map>.<id>`
/// (`locales/<lang>/events.json`). Fired entries are kept in the save (`Cycle::script`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScriptEntry {
    pub id: String,
    pub when: super::unlocks::Condition,
    /// 抄来的条目（`MapDef::follows`）：文字用这张图的 key。载入时填，不写在数据里。
    #[serde(skip)]
    pub text_of: Option<String>,
    /// An earlier entry that must have fired first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default)]
    pub give: Gift,
    /// Shows its hint line (and logs it) when it fires.
    #[serde(default)]
    pub hint: bool,
    /// 提示许诺的结果：提示出现的那一刻照它说的去打，应当打出这些（[`Promise`]）。游戏里不读，
    /// 标准走法重放时核对（`eval tutorial --check`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub promise: Vec<Promise>,
    /// 目标（`mech::script::goal`）：这一条还没满足、它的 `after` 已经送过时，它是一个开着的
    /// 目标；开着的目标里表上最靠前的那个是“当前目标”，文字是 `map.<地图>.goal.<条目>`
    /// （`locales/<lang>/content.json`，目标不进事件日志）。没有这一块的条目不当目标。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Goal>,
}

/// 编排条目的目标块：卡住时在地图上指哪一格，卡多久算卡住（不写读 `balance.json` 的
/// `goal_stall_secs`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Goal {
    #[serde(
        default,
        deserialize_with = "tile_opt",
        skip_serializing_if = "Option::is_none"
    )]
    pub tile: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stall_secs: Option<i64>,
}

/// 一句提示（编排条目）或一个场景许诺的结果：出击打 `fight`，或在当前布防下试看 `surge`。
/// 出击用第一支有人的小队，满血，可先换装、沿指定路线走。这一仗应当打赢（`won`）、我方至少
/// 打出 `reactions` 次反应、至少 `kinds` 种、`reaction` 里的每一种至少一次、战报诊断是
/// `diagnosis` 那一类。游戏规则不读它；
/// 测试照着走一遍核对（`mech::promise`），许诺落空就失败。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Promise {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fight: Option<super::scene::TileRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surge: Option<super::scene::TileRef>,
    /// 出击时先经过的锚点，最后一个锚点是 `fight`。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub via: Vec<super::scene::TileRef>,
    /// 指定锚点要触发的路过反应（反应表 id）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equip: Option<PromiseEquip>,
    /// 先让一座随队的建筑顶替小队里这一职阶的人（建筑得已经能随队）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand_in: Option<PromiseStandIn>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub won: bool,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub reactions: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub kinds: u32,
    /// 反应表的 id。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reaction: Vec<String>,
    /// `reaction` 里的每一种要碰在这个敌人（敌人 id）身上：提示说“核心盾一破就碰出锁定”，
    /// 碰在别的敌人身上不算。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reaction_on: Option<String>,
    /// 这一仗的战报诊断应当是这一类（`blocked`、`foe_reaction`、`unused`；提示里说“看诊断：
    /// 护盾没人处理”时写 `blocked`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnosis: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseEquip {
    pub class: String,
    pub item: String,
    /// 这名队员应先于我方其他人行动。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first: bool,
}

/// 许诺里的“让塔顶替观测手”：`building` 是设施 id，`out` 是被顶替的职阶。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromiseStandIn {
    pub building: String,
    pub out: String,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

/// What a scripted entry gives (any combination).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Gift {
    #[serde(default)]
    pub resources: super::Resources,
    /// The tile `facility` stands on and whose district gets the `residents`.
    #[serde(
        default,
        deserialize_with = "tile_opt",
        skip_serializing_if = "Option::is_none"
    )]
    pub tile: Option<u16>,
    /// A building put on `tile`, ready (no cost), with `staff` workers of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facility: Option<String>,
    /// Workers who come with the building: they fill its jobs first and need no housing
    /// (`Tile::staff`).
    #[serde(default)]
    pub staff: i32,
    /// Residents joining the district of `tile`.
    #[serde(default)]
    pub residents: i32,
    /// Trust the district of `tile` gains at once (it drifts back toward its target as usual).
    #[serde(default)]
    pub trust: i32,
    /// A candidate who walks in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub candidate: Option<GiftCandidate>,
    /// Unlock ids opened.
    #[serde(default)]
    pub unlock: Vec<String>,
    /// A doctrine held from now on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doctrine: Option<String>,
    /// A piece of equipment put in the stash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// 一组研究三选一（条令 id），马上摆出来等玩家挑，不花情报；已经持有的不摆（第四章的
    /// 超频供电就是这样给的）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draw: Vec<String>,
    /// A building (facility id) put in the depot, ready to be placed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depot: Option<String>,
    /// A 来潮 on this tile `secs` from now (`mech::script`); one that is not held comes again
    /// `secs` later, until one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tide: Option<GiftTide>,
    /// 从这一刻起这张图的来潮读不读库存（`mech::pressure::reads_stock`，#263）：在地图设定
    /// （`MapDef::threat_reads_stock`）之上改一次，以后解锁远征时家切到“只打产出”就是这样切的。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threat_reads_stock: Option<bool>,
    /// 从这一刻起这张图的占格和建筑价格（`mech::cost`）换成这一份（#266）：家开局（旧四章）照教学关
    /// 的价格走，走完以后外圈和以后的成长换一条自己的价格曲线。占格价接着按这一局已占的格数涨。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub costs: Option<Costs>,
}

/// A scripted 来潮: on `tile`, `secs` after the entry fires.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GiftTide {
    #[serde(deserialize_with = "super::unlocks::tile_ref")]
    pub tile: u16,
    pub secs: i64,
}

/// A scripted candidate: a class, hired for nothing when `free`, straight into the first squad
/// with room when `joins`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GiftCandidate {
    pub class: String,
    #[serde(default)]
    pub free: bool,
    #[serde(default)]
    pub joins: bool,
}

/// The end of a fixed map's chapter.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ending {
    pub when: super::unlocks::Condition,
    /// The organisation's record it writes (`unlocks.json`, `records`).
    pub record: String,
}

fn tile_opt<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u16>, D::Error> {
    super::unlocks::tile_ref(d).map(Some)
}

/// Claim and building prices (`mech::cost`): the n-th claim of a cycle costs
/// `claim_base × claim_mult^n`, the n-th building of a kind its base cost × `build_mult^n`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Costs {
    /// Empty: claims are free.
    #[serde(default)]
    pub claim_base: super::Resources,
    /// Basis points (13500 = ×1.35 per claim).
    pub claim_mult_bp: i64,
    /// 占格价格按进度（#197）：再乘这个万分比，下标是已占最深的环（超出用最后一个；空表示不乘）。
    /// 进一环贵一截，墙落在环与环之间。
    #[serde(default)]
    pub claim_ring_bp: Vec<i64>,
    /// 收入按环成倍涨（#197）：路线战利品按格子的难度档再乘这个万分比（下标是档，超出用最后
    /// 一个；空表示不乘）。
    #[serde(default)]
    pub loot_level_bp: Vec<i64>,
    /// 收入按环成倍涨（#197）：建筑产出按它所在格子的难度档再乘这个万分比（同上）。
    #[serde(default)]
    pub output_level_bp: Vec<i64>,
    /// 仓库按进度扩容（#197）：`storage_cap` 按已占最深的环再乘这个万分比（下标是环，同上）。
    #[serde(default)]
    pub storage_ring_bp: Vec<i64>,
    /// Basis points (15000 = ×1.5 per building of the same kind).
    pub build_mult_bp: i64,
    /// 飞地 (a claim with no ground of ours next to it): basis points added to the price per step
    /// of distance from the HQ.
    pub enclave_hq_bp: i64,
    /// 飞地: basis points added per step of gap to the nearest ground of ours, beyond the first.
    pub enclave_gap_bp: i64,
}

/// 正式街区的上限 (`mech::zoning`): how many, and how many tiles of ours each.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zoning {
    pub formal_max: usize,
    pub size_max: usize,
    /// True: the first claim into a district makes it formal while there is room. False: no
    /// district is formal until the player says so (`SetFormal`).
    #[serde(default = "yes")]
    pub auto: bool,
}

/// The text key of a scripted hint (`locales/<lang>/events.json`).
pub fn hint_key(map: &str, entry: &str) -> String {
    format!("event.hint.{map}.{entry}")
}

/// The text key of a scripted goal (`locales/<lang>/content.json`; a goal is never logged).
pub fn goal_key(map: &str, entry: &str) -> String {
    format!("map.{map}.goal.{entry}")
}

impl MapDef {
    /// 这张图的棋盘：自己写的，或 `balance.json` 的。
    pub fn board(&self) -> super::board::Board {
        self.board.unwrap_or_else(|| *super::board::default_board())
    }

    /// The board column and row of the map's top-left tile: the map sits in the middle.
    pub fn origin(&self) -> (i32, i32) {
        let b = super::board();
        ((b.w - self.size[0]) / 2, (b.h - self.size[1]) / 2)
    }

    /// Whether board index `i` lies on the map.
    pub fn contains(&self, i: u16) -> bool {
        self.cell_of(i).is_some()
    }

    /// The map cell (column, row) of board index `i`, if it lies on the map.
    pub fn cell_of(&self, i: u16) -> Option<(i32, i32)> {
        let (x, y) = crate::data::board::xy(i);
        let (ox, oy) = self.origin();
        let (cx, cy) = (x - ox, y - oy);
        ((0..self.size[0]).contains(&cx) && (0..self.size[1]).contains(&cy)).then_some((cx, cy))
    }

    /// The legend entry of board index `i` (`None` off the map).
    pub fn tile(&self, i: u16) -> Option<&MapTileDef> {
        let (cx, cy) = self.cell_of(i)?;
        let ch = self.rows.get(cy as usize)?.chars().nth(cx as usize)?;
        self.legend.get(ch.encode_utf8(&mut [0; 4]) as &str)
    }

    /// The board index of the HQ.
    pub fn hq(&self) -> Option<u16> {
        (0..crate::data::board::tiles() as u16)
            .find(|i| self.tile(*i).is_some_and(|t| t.terrain == MapTerrain::Hq))
    }

    /// Shape and reference check (ids against `c`).
    pub fn check(&self, c: &super::Content) -> Vec<String> {
        let ctx = format!("maps.json {}", self.id);
        let mut errs = self.pace.check(&ctx);
        let b = self.board();
        errs.extend(b.check().into_iter().map(|e| format!("{ctx}: {e}")));
        if self.size[0] < 1 || self.size[1] < 1 || self.size[0] > b.w || self.size[1] > b.h {
            errs.push(format!("{ctx}: size must fit the board"));
        }
        if self.rows.len() != self.size[1] as usize
            || self
                .rows
                .iter()
                .any(|r| r.chars().count() != self.size[0] as usize)
        {
            errs.push(format!("{ctx}: rows must match the size"));
        }
        for r in &self.rows {
            for ch in r.chars() {
                if !self
                    .legend
                    .contains_key(ch.encode_utf8(&mut [0; 4]) as &str)
                {
                    errs.push(format!("{ctx}: letter {ch} is not in the legend"));
                }
            }
        }
        let hqs = (0..crate::data::board::tiles() as u16)
            .filter(|i| self.tile(*i).is_some_and(|t| t.terrain == MapTerrain::Hq))
            .count();
        if hqs != 1 {
            errs.push(format!("{ctx}: needs exactly one hq, has {hqs}"));
        }
        for (k, t) in &self.legend {
            for id in t.waves.iter().flatten() {
                if !c.enemies.contains_key(id) {
                    errs.push(format!("{ctx} {k}: unknown enemy {id}"));
                }
            }
            if let Some(x) = &t.skirmish {
                if c.skirmish(x).is_none() {
                    errs.push(format!("{ctx} {k}: unknown small map {x}"));
                }
            }
            if let Some(f) = &t.former {
                if f != "housing" && c.facility(f).is_none() {
                    errs.push(format!("{ctx} {k}: unknown former use {f}"));
                }
            }
            if t.district
                .is_some_and(|d| d as usize >= self.districts.len())
            {
                errs.push(format!("{ctx} {k}: no such district"));
            }
            if t.terrain == MapTerrain::City && t.district.is_none() {
                errs.push(format!("{ctx} {k}: city tiles need a district"));
            }
            if let Some(b) = &t.behind {
                if !self.script.iter().any(|e| &e.id == b) {
                    errs.push(format!("{ctx} {k}: behind {b} is not a script entry"));
                }
                if t.terrain != MapTerrain::City {
                    errs.push(format!("{ctx} {k}: only city tiles can be behind an entry"));
                }
            }
        }
        for d in &self.districts {
            if !c.district_traits.contains(&d.flavor) {
                errs.push(format!("{ctx}: unknown district trait {}", d.flavor));
            }
        }
        for cl in &self.crew {
            if !c.classes.contains_key(cl) {
                errs.push(format!("{ctx}: unknown class {cl}"));
            }
        }
        if c.unlocks.profile(&self.unlocks).is_none() {
            errs.push(format!("{ctx}: unknown unlock profile {}", self.unlocks));
        }
        if self.crew.is_empty() {
            errs.push(format!("{ctx}: needs a crew"));
        }
        for (k, e) in self.script.iter().enumerate() {
            let at = format!("{ctx} script {}", e.id);
            if self.script[..k].iter().any(|x| x.id == e.id) {
                errs.push(format!("{at}: duplicate id"));
            }
            if let Some(a) = &e.after {
                if !self.script[..k].iter().any(|x| &x.id == a) {
                    errs.push(format!("{at}: after {a} is not an earlier entry"));
                }
            }
            if matches!(e.when, super::unlocks::Condition::Never) {
                errs.push(format!("{at}: never fires"));
            }
            let g = &e.give;
            if let Some(f) = &g.facility {
                if c.facility(f).is_none() {
                    errs.push(format!("{at}: unknown facility {f}"));
                }
                if g.tile.is_none() {
                    errs.push(format!("{at}: a facility needs a tile"));
                }
            }
            if let Some(t) = g.tile {
                if self.tile(t).is_none_or(|d| d.terrain != MapTerrain::City) {
                    errs.push(format!("{at}: tile {t} is not a city tile of the map"));
                }
            }
            if (g.residents > 0 || g.trust != 0) && g.tile.is_none() {
                errs.push(format!("{at}: residents need a tile (its district)"));
            }
            if let Some(cand) = &g.candidate {
                if !c.classes.contains_key(&cand.class) {
                    errs.push(format!("{at}: unknown class {}", cand.class));
                }
            }
            for u in &g.unlock {
                if c.unlocks.get(u).is_none() {
                    errs.push(format!("{at}: unknown unlock {u}"));
                }
            }
            if g.doctrine.as_ref().is_some_and(|d| c.doctrine(d).is_none()) {
                errs.push(format!("{at}: unknown doctrine"));
            }
            if g.draw.iter().any(|d| c.doctrine(d).is_none()) {
                errs.push(format!("{at}: draw has an unknown doctrine"));
            }
            if g.item.as_ref().is_some_and(|x| c.equip(x).is_none()) {
                errs.push(format!("{at}: unknown item"));
            }
            if g.depot.as_ref().is_some_and(|f| c.facility(f).is_none()) {
                errs.push(format!("{at}: unknown depot facility"));
            }
            if let Some(td) = &g.tide {
                if self
                    .tile(td.tile)
                    .is_none_or(|d| d.terrain != MapTerrain::City)
                {
                    errs.push(format!("{at}: tide tile is not a city tile of the map"));
                }
                if td.secs < 1 {
                    errs.push(format!("{at}: a tide needs a delay"));
                }
            }
            if e.hint {
                let key = hint_key(e.text_map(&self.id), &e.id);
                if !crate::l10n::has(&key) {
                    errs.push(format!("{at}: no text {key}"));
                }
            }
            if let Some(g) = &e.goal {
                let key = goal_key(e.text_map(&self.id), &e.id);
                if !crate::l10n::has(&key) {
                    errs.push(format!("{at}: no text {key}"));
                }
                if let Some(t) = g.tile {
                    if self.tile(t).is_none() {
                        errs.push(format!("{at}: goal tile {t} is not on the map"));
                    }
                }
                if g.stall_secs.is_some_and(|x| x < 1) {
                    errs.push(format!("{at}: goal stall_secs must be positive"));
                }
            }
        }
        if self.home && self.ending.is_some() {
            errs.push(format!("{ctx}: a home map has no ending"));
        }
        if let Some(f) = &self.follows {
            if c.map(f).is_none() {
                errs.push(format!("{ctx}: follows unknown map {f}"));
            }
        }
        if let Some(end) = &self.ending {
            if c.unlocks.record(&end.record).is_none() {
                errs.push(format!(
                    "{ctx}: ending records unknown record {}",
                    end.record
                ));
            }
            let key = format!("event.ending.{}", self.id);
            if !crate::l10n::has(&key) {
                errs.push(format!("{ctx}: no text {key}"));
            }
        }
        if let Some(id) = &self.carry_tags {
            if !self.script.iter().any(|e| &e.id == id) {
                errs.push(format!("{ctx}: carry_tags names unknown script entry {id}"));
            }
        }
        for p in &self.policies {
            if c.policy(p).is_none() {
                errs.push(format!("{ctx}: unknown policy {p}"));
            }
        }
        for id in &self.reactions {
            if !c.reaction(id).is_some_and(|r| {
                r.dormant && matches!(r.row, crate::data::ReactionRow::Adjacent(_))
            }) {
                errs.push(format!(
                    "{ctx}: {id} is not a reaction row waiting to be switched on"
                ));
            }
        }
        if let Some(u) = &self.building_upgrade {
            if u.costs.is_empty() || u.output_bp.is_empty() {
                errs.push(format!("{ctx}: building_upgrade needs costs and gains"));
            }
        }
        for d in &self.first_draw {
            if c.doctrine(d).is_none() {
                errs.push(format!("{ctx}: first_draw has unknown doctrine {d}"));
            }
        }
        if self.offline_cap_secs < 0 {
            errs.push(format!("{ctx}: offline_cap_secs must not be negative"));
        }
        errs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_maps_keep_the_old_numbers() {
        let p = crate::data::balance().pace();
        assert!(p.check("balance").is_empty());
        assert_eq!(p.hour_secs(), 3600);
        // Two unowned tiles out and back, 7 rounds; a short patrol is the floor (#197 fast pace).
        assert_eq!(p.trip_secs(2 * p.travel_unowned, 2, 7), 4 * 40 + 7 * 2);
        assert_eq!(p.trip_secs(p.travel_owned / 4, 0, 0), 60);
        let fast = Pace {
            battle_secs: 3,
            output_mult: 120,
            min_trip_secs: 2,
            ..p
        };
        assert_eq!(
            p.rest_bp,
            crate::data::balance().rest_bp,
            "random maps rest by balance.json"
        );
        assert!(fast.check("fast").is_empty());
        assert_eq!(fast.hour_secs(), 30);
        assert_eq!(fast.trip_secs(1, 1, 9), 5);
    }
}
