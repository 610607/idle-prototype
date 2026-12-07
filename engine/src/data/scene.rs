//! 调试场景（docs/debug.md）：用数据描述一个局面，机制层（`mech/scene.rs`）从新局开始把它搭出来。
//!
//! 一个场景是“新局 + 一张改动清单”（[`Patch`]）。没写的字段就是新局的样子，所以一个场景可以
//! 只有三五行。运行中的调试命令（`mech::scene::DebugCmd`）用的是同一张改动清单，场景能写的东西
//! 调试命令都能改。
//!
//! 这里只放格式和读入，不做任何规则；内容 id 有没有、格子在不在棋盘上，由机制层搭的时候检查，
//! 报清楚哪个字段的哪个 id 不对。资源和属性一律写成“名字 → 数值”的表。

use crate::data::board;
use crate::data::event::EventKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 一格：棋盘标签（`"H7"`）或格子编号。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TileRef {
    Index(u16),
    Label(String),
}

impl TileRef {
    /// 这一格的编号；标签读不懂或不在棋盘上时是 None。
    pub fn index(&self) -> Option<u16> {
        match self {
            TileRef::Index(i) => ((*i as usize) < board::tiles()).then_some(*i),
            TileRef::Label(s) => parse_label(s),
        }
    }

    pub fn of(i: u16) -> Self {
        TileRef::Label(board::label(i))
    }
}

/// `"G7"` → 格子编号（`board::label` 的反过来）。
pub fn parse_label(s: &str) -> Option<u16> {
    let s = s.trim();
    let mut ch = s.chars();
    let col = ch.next()?.to_ascii_uppercase();
    if !col.is_ascii_uppercase() {
        return None;
    }
    let row: i32 = ch.as_str().parse().ok()?;
    board::idx(col as i32 - 'A' as i32, row - 1)
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// 一名队员：场景里新建的（`class` 必填），或调试命令改的某个人（`class` 不填）。没写的字段
/// 按生成的样子（新建的）或原样（改的）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpSpec {
    /// 职业（`characters.json` 的 id）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// 稀有度：0 = N，1 = R，2 = SR，3 = SSR。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<u8>,
    /// 特质（`traits.json`），整张换掉。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traits: Option<Vec<String>>,
    /// 经历长出的特质（`exp_traits.json`），整张换掉。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exp_traits: Option<Vec<String>>,
    /// 属性，名字 → 数值（`str`、`con`……）；没写的不动。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stats: BTreeMap<String, i32>,
    /// 经历计数，名字 → 数值；没写的不动。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, i32>,
    /// 身上的装备（物品 id），空字符串是卸下。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// 当前血量，占最大血量的百分比（1～100）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hp_pct: Option<i32>,
    /// 倒下（血量 0，到点自己起身）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub down: bool,
    /// 带进下一仗的标签（标签 id → 层数），整张换掉。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<BTreeMap<String, i32>>,
    /// 编进第几支小队（从 0 数，按小队的顺序；不够的会补上）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub squad: Option<usize>,
    /// 装到名单上第几个人身上（从 0 数，按名单顺序：`crew` 在前、`recruits` 在后；那个人
    /// 要先放好），和玩家的“装到别人身上”同一个入口。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rides: Option<usize>,
    /// 在小队队列里站哪一格（`{"row": "back", "column": 0}`，列从 0 数）；不写就是默认摆法
    /// （职业的排）。格上已经有人就两人换位。要在小队里。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<CellRef>,
    /// 驻守哪一格（要是己方的格子）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<TileRef>,
    /// 下场，回到板凳（调试命令用）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub bench: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
}

/// 小队队列里的一格。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellRef {
    pub row: super::Row,
    pub column: u16,
}

/// 场景里随队的一座建筑（`Patch::march`）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarchSpec {
    pub tile: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default)]
    pub squad: usize,
    pub slot: u16,
}

/// 场景最后出发做的任务（`Patch::mission`，#288）：带名单上第几个人（从 0 数），从第
/// `enter` 个入口进门（不写就不进），再按顺序走向这几组（小地图 `groups` 的编号）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionSpec {
    pub id: String,
    #[serde(default)]
    pub people: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enter: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub toward: Vec<usize>,
    /// 带几瓶血瓶进去（家里得有这么多）。
    #[serde(default, skip_serializing_if = "is_zero")]
    pub potions: u32,
    /// 带进去的道具（`kits.json` 的 id 和件数，家里得有这么多）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kit: Vec<(String, u32)>,
    /// 换一张小地图（`skirmish.json` 的 id）：调试场景拿任务的人和档，在别的图上试玩法。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// 一支小队：循环出击的锚点（按走的顺序，中间的格子由引擎补，`Command::Sortie`）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SquadSpec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<TileRef>,
    /// 换人（`Command::SetSquad`）：名单上第几个人（从 0 数，按名单顺序：`crew` 在前、`recruits`
    /// 在后），在设好路线以后发。小队这时在外，就排成“回来后生效”（`Squad::pending`）；在家就是
    /// 直接换。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<Vec<usize>>,
}

/// 用药线。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MedLineSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below_pct: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve: Option<i64>,
}

/// 一张改动清单：场景搭局面和调试命令改局面都用它。字段按下面的顺序生效（先开系统和占格，
/// 再盖建筑、排人、给东西，最后定资源和威胁），每一项走机制层的正规入口。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    /// 组织经验（跨轮的，决定组织等级）。场景里在开局之前生效，所以开局的小队数、开局加成照算。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_exp: Option<i64>,
    /// 已经收束过几轮。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycles: Option<u32>,
    /// 固定地图的编排走到哪一条（含这一条）：在占格之后，前面每一条都按顺序送出（建筑、候选人、学说……），
    /// 不看条件。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// 打开这些解锁（`unlocks.json` 的 id）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unlock: Vec<String>,
    /// 打开全部解锁（固定地图也一样）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub unlock_all: bool,
    /// 建立这些部门（`departments.json`），免费，照常开它给的解锁和规章。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub departments: Vec<String>,
    /// 这一轮各种事件发生过几次（条件式的 `count` 读它），事件种类 → 次数。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub done: BTreeMap<EventKind, u32>,
    /// 规章开关，规章 id → 开不开。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub med_line: Option<MedLineSpec>,
    /// 整张地图翻开。
    #[serde(default, skip_serializing_if = "is_false")]
    pub reveal_all: bool,
    /// 占下这些格子（按顺序，免费，和玩家占格走同一个入口）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<TileRef>,
    /// 这些格子算打下过（固定地图的解锁、编排和章末读“打下过哪一格”；比如教学关的章末要
    /// 打下核心）。只在有解锁进度的固定地图上有用。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub won: Vec<TileRef>,
    /// 把这些格子的镇守度打满（清掉，能占了，但还没占）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clear: Vec<TileRef>,
    /// 直接定镇守度（格子 → 0～上限）；己方格子定成 0 就是告急。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub warden: BTreeMap<String, i32>,
    /// 盖建筑：格子 → 设施 id（`facilities.json`，住宅也算），免费，和玩家建造走同一个入口。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub build: BTreeMap<String, String>,
    /// 从库房摆出来：格子 → 设施 id（库房里要有这一种），和玩家摆回走同一个入口。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub place: BTreeMap<String, String>,
    /// 立为正式街区的街区编号（和玩家立区走同一个入口）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formal: Vec<u16>,
    /// 建筑等级：格子 → 等级（2 是升过一次），不花钱，不看专精。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub levels: BTreeMap<String, i32>,
    /// 打了钉子的建筑所在的格子。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<TileRef>,
    /// 街区政策：街区编号 → 政策 id（不看信任）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub policies: BTreeMap<u16, String>,
    /// 队员名单：写了就整张换掉开局的队员（场景用）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crew: Option<Vec<OpSpec>>,
    /// 再加几名队员（加在名单后面）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recruits: Vec<OpSpec>,
    /// 小队：第几支走什么路线（不够的小队会补上）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub squads: Vec<SquadSpec>,
    /// 候选池里再来几个人（只看职业和稀有度）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<OpSpec>,
    /// 把候选池里的人全部招进来（免费）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub hire_all: bool,
    /// 驻守：格子 → 职业，名单上这个职业的第一个人（先找板凳上的）去驻守这一格；在
    /// `hire_all` 之后，所以编排送来的人也能派。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub guards: BTreeMap<String, String>,
    /// 手里的学说（`doctrines.json`），加在已有的后面。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doctrines: Vec<String>,
    /// 仓库里的装备（物品 id），加在后面。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// 建筑随队：格子上的建筑先装上 `item`（有的话），再摆进第 `squad` 支小队的第 `slot` 格，
    /// 和玩家的装备、摆位置走同一个入口；在 `items` 之后。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub march: Vec<MarchSpec>,
    /// 最后出发做一个任务（在资源、威胁之后）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mission: Option<MissionSpec>,
    /// 军械等级：军械 id → 等级。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub armory: BTreeMap<String, i32>,
    /// 资源，名字 → 数量（定成这个数，不受仓库上限）。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub resources: BTreeMap<String, i64>,
    /// 威胁值：威胁按分数算，这里定的是让威胁正好等于这个数的偏移，之后照常随分数涨落。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threat: Option<i64>,
    /// 反应图鉴：反应 id → 碰出过几次（组织的图鉴，跨轮；定成这个数，0 是删掉）。名字揭晓、
    /// 预演里的已知反应、图鉴计数都读它。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub codex: BTreeMap<String, u32>,
    /// 弹出研究三选一（免费抽一次）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub research_offer: bool,
}

/// 一个场景文件（`engine/scenes/<id>.json`）：开头几个字段说从哪一局开始（[`Head`]），
/// 其余都是改动清单（[`Patch`]），写在同一层。
#[derive(Clone, Debug, Default)]
pub struct SceneDef {
    pub head: Head,
    pub patch: Patch,
}

/// 场景从哪一局开始、时间怎么走。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Head {
    /// 说明（给人看的，不进游戏）。
    #[serde(default, rename = "_doc", skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    /// 新局的种子（开局队员、地图三选一都从它来）。
    #[serde(default)]
    pub seed: u64,
    /// 固定地图（`maps.json` 的 id）；不写是随机地图。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    /// 随机地图：开局三张图里选第几张。
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub pick: u8,
    /// 随机地图：直接用这个地图种子和气候（导出的场景用，和 `pick` 二选一）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map_seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier: Option<String>,
    /// 这一轮已经开了多久（不模拟，只把开局时间往前挪）：小时和秒，合起来算。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_hours: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_secs: Option<i64>,
    /// 搭好以后照常往后玩多久（真模拟：出征、来潮、结算都会发生），小时和秒，合起来算。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_hours: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_secs: Option<i64>,
    /// 最后再照常玩到这一格下一次来潮前 `secs` 秒（来潮按绝对时间排，所以搭好的局面时间会
    /// 比 `now` 晚一些，网页用时间偏移对上）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surge_soon: Option<SurgeSoon>,
    /// 这个场景许诺的结果（说明里写的“往东打就能打出第一次反应”这类），测试搭好以后照着打一遍
    /// 核对（`tests/scenes.rs`、`mech::promise`）。不改局面。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub promise: Vec<super::maps::Promise>,
}

/// 玩到某一格来潮之前。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurgeSoon {
    pub tile: TileRef,
    #[serde(default)]
    pub secs: i64,
}

impl Default for TileRef {
    fn default() -> Self {
        TileRef::Index(0)
    }
}

/// `Head` 的字段名：读场景时，这些归开头，其余归改动清单。
const HEAD_KEYS: &[&str] = &[
    "_doc",
    "seed",
    "map",
    "pick",
    "map_seed",
    "modifier",
    "elapsed_hours",
    "elapsed_secs",
    "run_hours",
    "run_secs",
    "surge_soon",
    "promise",
];

impl SceneDef {
    pub fn elapsed(&self) -> i64 {
        self.head.elapsed_hours.unwrap_or(0) * 3600 + self.head.elapsed_secs.unwrap_or(0)
    }
    pub fn run(&self) -> i64 {
        self.head.run_hours.unwrap_or(0) * 3600 + self.head.run_secs.unwrap_or(0)
    }

    /// 写成场景文件的样子（开头和改动清单在同一层）。
    pub fn to_json(&self) -> String {
        let mut o = serde_json::Map::new();
        for v in [
            serde_json::to_value(&self.head).unwrap(),
            serde_json::to_value(&self.patch).unwrap(),
        ] {
            if let serde_json::Value::Object(m) = v {
                o.extend(m);
            }
        }
        serde_json::to_string_pretty(&serde_json::Value::Object(o)).unwrap()
    }
}

/// 内置的场景，按名字排。加一个场景：在 `engine/scenes/` 放一个文件，再在这里加一行
/// （`tests/scenes.rs` 会查两边对得上）。
const FILES: &[(&str, &str)] = &[
    (
        "chapter2_reaction",
        include_str!("../../scenes/chapter2_reaction.json"),
    ),
    (
        "chapter3_eve",
        include_str!("../../scenes/chapter3_eve.json"),
    ),
    (
        "chapter3_start",
        include_str!("../../scenes/chapter3_start.json"),
    ),
    (
        "chapter4_heart",
        include_str!("../../scenes/chapter4_heart.json"),
    ),
    (
        "collapse_eve",
        include_str!("../../scenes/collapse_eve.json"),
    ),
    ("field_door", include_str!("../../scenes/field_door.json")),
    ("home_board", include_str!("../../scenes/home_board.json")),
    (
        "home_mission",
        include_str!("../../scenes/home_mission.json"),
    ),
    (
        "home_recruit",
        include_str!("../../scenes/home_recruit.json"),
    ),
    ("home_start", include_str!("../../scenes/home_start.json")),
    (
        "low_medicine",
        include_str!("../../scenes/low_medicine.json"),
    ),
    ("midgame", include_str!("../../scenes/midgame.json")),
    ("moth_rider", include_str!("../../scenes/moth_rider.json")),
    (
        "reaction_squad",
        include_str!("../../scenes/reaction_squad.json"),
    ),
    ("rescue_door", include_str!("../../scenes/rescue_door.json")),
    (
        "research_pick",
        include_str!("../../scenes/research_pick.json"),
    ),
    (
        "squad_places",
        include_str!("../../scenes/squad_places.json"),
    ),
    ("squad_swap", include_str!("../../scenes/squad_swap.json")),
    ("street_door", include_str!("../../scenes/street_door.json")),
    ("surge_eve", include_str!("../../scenes/surge_eve.json")),
    ("tide_entry", include_str!("../../scenes/tide_entry.json")),
    ("tower_squad", include_str!("../../scenes/tower_squad.json")),
    (
        "workshop_stock",
        include_str!("../../scenes/workshop_stock.json"),
    ),
    ("world_start", include_str!("../../scenes/world_start.json")),
];

/// 内置场景的名字，按名字排。
pub fn names() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|f| f.0)
}

/// 读一个场景的 JSON（内置的或者外面给的）。
pub fn parse(json: &str) -> Result<SceneDef, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let serde_json::Value::Object(all) = v else {
        return Err("a scene is a JSON object".into());
    };
    let (head, patch): (serde_json::Map<_, _>, serde_json::Map<_, _>) = all
        .into_iter()
        .partition(|(k, _)| HEAD_KEYS.contains(&k.as_str()));
    Ok(SceneDef {
        head: serde_json::from_value(serde_json::Value::Object(head)).map_err(|e| e.to_string())?,
        patch: serde_json::from_value(serde_json::Value::Object(patch))
            .map_err(|e| e.to_string())?,
    })
}

/// 按名字取内置场景。
pub fn get(name: &str) -> Option<Result<SceneDef, String>> {
    FILES.iter().find(|f| f.0 == name).map(|f| parse(f.1))
}
