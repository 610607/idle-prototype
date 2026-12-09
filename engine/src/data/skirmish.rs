//! 小地图（#288）的定义：一格拉近以后的地形、入口和这一格的势力（`skirmish.json`）。
//!
//! 一张小地图是几行字：`.` 空地、`#` 墙、`E` 入口（只能在边上），别的字是地形（`terrains.json`
//! 里登记的一个字，走得进，在那一格打起来双方开场挂标签，[`TerrainDef`]）。势力是几组敌人，每组
//! 站在一格上，写着是哪些敌人（`foes`，敌人定义的 id）、警戒范围（`alert`，格数）和属于哪家
//! （`faction`，不同家的组挨上会互打）。敌人只在这里定义
//! 一份：大地图上的车轮战就是这些组按写的先后一波接一波（`mech::skirmish::gauntlet`）。
//!
//! 走和打由游戏层做（`mech/skirmish.rs`）；这里只有形状和自查。

use crate::data::{Resources, Tag};
use crate::kernel::geom::Cell;
use crate::kernel::geom::Grid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 一种地形（`terrains.json` 的一行，第三轮方案“地形标签和开场标签”）：地图里写一个字，走得进；
/// 在这一格或挨着它的格子上开打时，双方开场挂 `both`，站在它上面的一方再挂 `own`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TerrainDef {
    pub id: String,
    /// 地图里代表它的字（不能是 `.`、`#`、`E`）。
    pub glyph: char,
    /// 这一格带的标签（地面族：积水、毒雾、废墟、路灯；带数的是标签自己读的参数，例如路灯照几格）。
    /// 道具放出来的地面标签（毒瓶的毒雾）落到哪格，那格就按带这个标签的地形算。在这格开打时
    /// 给双方挂什么写在反应表“在这格开打”的行里（#483）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<(Tag, i32)>,
}

/// 小地图里用的一种道具（`kits.json` 的一行，第三轮方案“多种道具”）：家里花 `cost` 做一件，存成
/// 资源表里同名的那种资源；进门时挑进限格背包，在小地图里对人或对格子用（`use`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitDef {
    /// 资源表里的 id（做出来的道具就是这种资源）。
    pub id: String,
    pub cost: Resources,
    /// 对格子用的道具能扔多远（离小队几格以内）。
    #[serde(default)]
    pub reach: i32,
    /// 对格子用的道具放下以后留几回合（0 是一直在，例如雷、营地建筑）。
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub turns: u32,
    /// 营地建筑：放下以后一直在，占住那一格（放的时候那一格要空着）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub camp: bool,
    /// 放下的东西带的标签（发光、挡路、毒雾……，带数的是标签自己读的参数）：格子的标签从它来。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub puts: Vec<(Tag, i32)>,
    /// 还没改成标签的用法（对人用的回血、闪光晃人、诱饵、帐篷；#483 第 4d 步和第 5 步改成
    /// 反应行）。不写是只放下 `puts`。
    #[serde(rename = "use", default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<KitUse>,
}

impl KitDef {
    /// 对格子用（不是对人）。
    pub fn on_cell(&self) -> bool {
        !matches!(self.effect, Some(KitUse::Heal { .. }))
    }
}

/// 道具做什么（还没改成标签的部分；雷和瞭望台开打时给的标签在反应表“在这格开打”的行里）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum KitUse {
    /// 给一个还站着的人回 `hp` 生命（回满为止，不花步数）。
    Heal { hp: i32 },
    /// 诱饵：放着的回合里带“追猎”的组朝它走，不追小队。
    Decoy {},
}

/// 一格的地面。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Ground {
    Floor,
    Wall,
    Entrance,
}

/// 一组敌人：站在哪格、是谁、警戒几格。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupDef {
    /// 站的格子 `[x, y]`。
    pub at: [i32; 2],
    /// 这一组的敌人（敌人定义的 id），打起来是一波。
    pub foes: Vec<String>,
    /// 小队走到离它这么多格以内、而且和别的组接上了，它就作为后面一波加进来。
    #[serde(default)]
    pub alert: i32,
    /// 行为标签；不写是守点。
    #[serde(default, skip_serializing_if = "is_guard")]
    pub act: Act,
    /// 巡逻经过的点（起点 `at` 之后），走到最后一个再回 `at`。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub route: Vec<[i32; 2]>,
    /// 属于哪家（`tags.json` 里阵营类的标签，#378）；不写的组不和别的组互打，见小队就打。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faction: Option<super::Tag>,
    /// 改走法的标签（怕光、快、慢），叠在 `act` 上。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<Mod>,
    /// 小队打掉这一组掉的战利品（离开小地图时带回家）。别家打掉的不掉。
    #[serde(default, skip_serializing_if = "super::Resources::is_zero")]
    pub loot: super::Resources,
    /// 这一组是镇上的哪个人（`locales` 的 `person.<who>.name`，载入时填进 `name`）。不写就用
    /// 第一个敌人定义的名字。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
    #[serde(skip)]
    pub name: String,
    /// 这个人自己的角色标签（性格、爱好……），叠在定义的标签上。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Tag>,
    /// 朝哪些标签的人走（按先后，先找第一种；找不到再按行为标签走）：小偷找旅人，卫兵找通缉的人。
    /// 带的标签含定义的、组上的和这一趟里得到的（通缉、气头上）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seek: Vec<Tag>,
    /// 开局就认定的事（陈述，`claims.json` 的语法；主语、宾语里的人写这张图上的组号）：
    /// 记进见闻，算“听说的”。可以和真的不一样（认定乞丐是王子）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub believes: Vec<super::vocab::Statement>,
    /// 开的店（`town.json` 的 `shops`）：小队挨着他能交易。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shop: Option<String>,
    /// 住哪（`[x, y]`，落在某块地点里）：日程说“回家”时回这块，不去别人家。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<[i32; 2]>,
}

/// 叠在行为标签上、改走法的标签（第三轮方案“行为标签”）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mod {
    /// 怕光：不走进亮格；站在亮格上就先往暗处退一格。“怕光 + 追猎”会追你，但不追进灯下。
    Lightfear,
    /// 快：一回合动两次。
    Fast,
    /// 慢：隔一回合动一次。
    Slow,
    /// 性格·胆小：被发现后不追，往离你们远的方向跑；被堵住或挨上了照样打。
    Coward,
    /// 性格·好奇：没发现你们时，朝最近的地上的道具或建筑走过去看。
    Curious,
    /// 性格·跟随：没发现你们时，跟着最近的同阵营队伍走。
    Follower,
}

impl Mod {
    /// 习性标签（`tags.json` 的 `fam_habit`）对应的改法。
    pub fn of_tag(id: &str) -> Option<Mod> {
        Some(match id {
            "lightfear" => Mod::Lightfear,
            "fast" => Mod::Fast,
            "slow" => Mod::Slow,
            "coward" => Mod::Coward,
            "curious" => Mod::Curious,
            "follower" => Mod::Follower,
            _ => return None,
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            Mod::Lightfear => "lightfear",
            Mod::Fast => "fast",
            Mod::Slow => "slow",
            Mod::Coward => "coward",
            Mod::Curious => "curious",
            Mod::Follower => "follower",
        }
    }
}

impl GroupDef {
    pub fn has(&self, m: Mod) -> bool {
        self.mods.contains(&m)
    }

    /// 带着这个行为或习性标签（读入时从 `labels` 换成了 `act`、`mods`）。
    pub fn has_way(&self, t: Tag) -> bool {
        Act::of_tag(t.id()) == Some(self.act) || Mod::of_tag(t.id()).is_some_and(|m| self.has(m))
    }

    /// 和 `other` 是同一家的（都写了家、而且一样）。两家是敌是友看关系表（`mech::sides`）。
    pub fn kin(&self, other: &GroupDef) -> bool {
        self.faction.is_some() && self.faction == other.faction
    }
}

/// 一组敌人在小队走的时候做什么（行为标签，第三轮方案 12-07）。小队每走一格（或等一回合）算
/// 一回合，每组按自己的标签动一次。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    /// 守点：站着不动（以前的小地图都是这样）。
    #[default]
    Guard,
    /// 巡逻：沿 `route` 一格一格走，走到头再回起点；小队进了警戒范围就变成追猎。
    Patrol,
    /// 追猎：小队进了警戒范围就一直追，每回合靠近一格；附近打起来（声响）也会朝那一格走。
    Hunt,
    /// 掠食：朝最近的别家的组走，挨上就打；小队进了警戒范围就改追小队。
    Prey,
    /// 趋光：朝最近的亮格走，站到亮处就不动；小队进了警戒范围就改追小队。
    Lightseek,
    /// 群聚：朝警戒范围里同一家的组走，挨上以后两组算一伙（打其中一组，另一组一起上）；小队进了
    /// 警戒范围就改追小队。
    Swarm,
    /// 闲逛：每回合往旁边随便一格走一步（按步数和组号定，同一局重放一样）。镇上的人用。
    Wander,
}

impl Act {
    /// 行为标签（`tags.json` 的 `fam_act`）对应的走法；守点的标签叫 `hold`。
    pub fn of_tag(id: &str) -> Option<Act> {
        Some(match id {
            "hold" => Act::Guard,
            "patrol" => Act::Patrol,
            "hunt" => Act::Hunt,
            "prey" => Act::Prey,
            "lightseek" => Act::Lightseek,
            "swarm" => Act::Swarm,
            "wander" => Act::Wander,
            _ => return None,
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            Act::Guard => "guard",
            Act::Patrol => "patrol",
            Act::Hunt => "hunt",
            Act::Prey => "prey",
            Act::Lightseek => "lightseek",
            Act::Swarm => "swarm",
            Act::Wander => "wander",
        }
    }
}

fn is_guard(a: &Act) -> bool {
    *a == Act::Guard
}

/// 一张小地图。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkirmishDef {
    pub id: String,
    /// 地名（`locales/<语言>/content.json` 的 `area.<id>.name`，载入时填）。
    #[serde(skip)]
    pub name: String,
    /// 一行一个字符串，从上到下。
    pub rows: Vec<String>,
    pub groups: Vec<GroupDef>,
    /// 能反复进的地点（大地图格子的 `revisit`）里，打掉的组离开后每过这么多秒（墙钟）回来一组，
    /// 回来的组数封顶在打掉的组数。0 是不回来。
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub respawn_secs: i64,
    /// 能在这张图上盖房子（据点，`stronghold.json` 的建筑外壳）：外壳和摆在里面的营地道具离开后
    /// 留着，按 `stronghold.json` 的 `yields` 给家的账本入账。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub build: bool,
    /// 地图上的地点（酒馆、集市、家……）：一块长方形带一个地点标签，日程按它把人往那里赶。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<PlaceDef>,
    /// 分层的地图（`docs/map-layers.md`）：每格的地板（只给画图）。不写就没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<FloorLayer>,
    /// 格子边上的墙、窗、门（记在某格的北边或西边）：走路和视线按两格之间这条边判断。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeDef>,
    /// 格子里的物件（家具、摆设，`props.json`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<ObjectDef>,
    /// 挂在墙上的东西（只给画图）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mounts: Vec<MountDef>,
    /// 地图外画几圈只看不进的景。
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub border: u32,
    /// 铺面（地毯、门垫，只画）：`rect` 的按九宫格拼，`at` 的是单张。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<OverlayDef>,
    /// 散布小物（只画）：自动撒、手摆、不许撒的格子。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scatter: Option<ScatterDef>,
    /// 手摆的光圈（只画）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<LightDef>,
    /// 边的查表（载入时由 `edges` 填，[`index_edges`](Self::index_edges)）：`(w+1)×(h+1)` 格，
    /// 每格（北边，西边）。
    #[serde(skip)]
    pub edge_ix: Vec<(Option<EdgeKind>, Option<EdgeKind>)>,
    /// 每格是哪件物件占着（`objects` 的下标，大件占满它的每一格；载入时由
    /// [`index_objects`](Self::index_objects) 填）。
    #[serde(skip)]
    pub obj_ix: Vec<Option<u16>>,
    /// 每格有没有挡路的物件（载入时由 [`index_solid`](Self::index_solid) 填）。
    #[serde(skip)]
    pub solid_ix: Vec<bool>,
}

/// 每格一个地板 id：`rows` 里一个字一格，`legend` 说字是哪种地板。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FloorLayer {
    pub legend: BTreeMap<char, String>,
    pub rows: Vec<String>,
}

/// 格子的哪条边：北边（-y）或西边（-x）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    N,
    W,
}

/// 边上是什么：墙、亮窗、带花箱的窗、门（能过）、牢门（关着，挡路不挡视线）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Wall,
    Win,
    Flower,
    Door,
    Jail,
}

impl EdgeKind {
    /// 人能不能从这条边过去。
    pub fn passes(self) -> bool {
        self == EdgeKind::Door
    }
    /// 挡不挡视线。
    pub fn hides(self) -> bool {
        self != EdgeKind::Jail
    }
}

/// 一条边：`at` 那格的 `side` 边（地图最右一列的东墙、最下一行的南墙记在外面那一格上）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EdgeDef {
    pub at: [i32; 2],
    pub side: Side,
    /// 样式（美术 `wall-<样式>-*`）。
    pub style: String,
    pub kind: EdgeKind,
}

fn one_cell() -> [i32; 2] {
    [1, 1]
}

fn is_one_cell(s: &[i32; 2]) -> bool {
    *s == [1, 1]
}

impl ObjectDef {
    /// 占的格子（`at` 是 x、y 最小那格），`size` 是物件表里写的大小。
    pub fn footprint(&self, size: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
        let [w, h] = if self.face.as_deref() == Some("y") {
            [size[1], size[0]]
        } else {
            size
        };
        let [x0, y0] = self.at;
        (0..h).flat_map(move |dy| (0..w).map(move |dx| [x0 + dx, y0 + dy]))
    }
}

/// 格子里的一件东西：`props.json` 的 id、朝向（分朝向的东西）、格内偏移（1/8 格）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectDef {
    pub id: String,
    pub at: [i32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off: Option<[i32; 2]>,
}

/// 一块铺面（`docs/map-layers.md`）：`rect` 是 x、y、宽、高，`at` 是单张的那一格。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OverlayDef {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<[i32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[i32; 2]>,
}

/// 散布小物：`auto` 开着时网页按 `seed` 和素材目录的撒法自动撒；`items` 手摆，`clear` 不许撒。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScatterDef {
    #[serde(default)]
    pub seed: u32,
    #[serde(default)]
    pub auto: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ScatterItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clear: Vec<[i32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScatterItem {
    pub id: String,
    pub at: [i32; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off: Option<[i32; 2]>,
}

/// 手摆的一个光圈：`size` 是素材目录 `lights` 的档（`s`、`m`……）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LightDef {
    pub at: [i32; 2],
    pub size: String,
}

/// 挂在 `at` 那格 `side` 边的墙上的东西（美术 `mount-<id>-*`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MountDef {
    pub id: String,
    pub at: [i32; 2],
    pub side: Side,
}

/// 一种物件（`props.json` 的一行）：地图字（文字版画它）、挡不挡路。名字在 `prop.<id>.name`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropDef {
    pub id: String,
    pub glyph: char,
    /// 占几格（横、竖），摆成 `face: "y"` 时横竖对调。不写是一格。
    #[serde(default = "one_cell", skip_serializing_if = "is_one_cell")]
    pub size: [i32; 2],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub solid: bool,
}

/// 地图上的一块地点：从 `at` 到 `to`（含两头）的长方形，带一个地点族的标签。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceDef {
    pub tag: Tag,
    pub at: [i32; 2],
    pub to: [i32; 2],
}

impl PlaceDef {
    pub fn holds(&self, x: i32, y: i32) -> bool {
        (self.at[0]..=self.to[0]).contains(&x) && (self.at[1]..=self.to[1]).contains(&y)
    }
}

/// 据点的规矩（`stronghold.json`，12-07 方向丙第 5、6 步）：能盖的建筑外壳，和家具（带进来的
/// 营地道具）摆在哪种外壳里每小时给家的账本入账多少。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StrongholdFile {
    #[serde(default)]
    pub shells: Vec<ShellDef>,
    #[serde(default)]
    pub yields: Vec<YieldDef>,
}

/// 一种建筑外壳：占 `w`×`h` 格（从左上角那一格数），盖一次花家里的 `cost`。名字在 `locales` 的
/// `shell.<id>.name`。外壳里面照样能走，家具摆在外壳的格子上才算“屋里的”。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShellDef {
    pub id: String,
    #[serde(skip)]
    pub name: String,
    pub w: i32,
    pub h: i32,
    pub cost: Resources,
}

/// 一件 `item`（营地道具，`kits.json`）摆在 `shell` 外壳里，每小时给家的账本入账 `per_hour`。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct YieldDef {
    pub shell: String,
    pub item: String,
    pub per_hour: Resources,
}

fn is_zero_i64(x: &i64) -> bool {
    *x == 0
}

impl SkirmishDef {
    pub fn grid(&self) -> Grid {
        Grid {
            w: self.rows.first().map_or(0, |r| r.chars().count()) as i32,
            h: self.rows.len() as i32,
        }
    }

    pub fn ground(&self, i: Cell) -> Ground {
        match self.glyph(i) {
            '#' => Ground::Wall,
            'E' => Ground::Entrance,
            _ => Ground::Floor,
        }
    }

    /// 第 `i` 格写的字（`.` 空地，别的见 [`ground`](Self::ground) 和地形）。
    pub fn glyph(&self, i: Cell) -> char {
        let (x, y) = self.grid().xy(i);
        self.rows[y as usize].chars().nth(x as usize).unwrap_or('.')
    }

    /// 入口，按格子下标。
    pub fn entrances(&self) -> Vec<Cell> {
        self.grid()
            .all()
            .filter(|&i| self.ground(i) == Ground::Entrance)
            .collect()
    }

    /// 按 `edges` 填边的查表（载入时调一次）。
    pub fn index_edges(&mut self) {
        let g = self.grid();
        let (w, h) = (g.w + 1, g.h + 1);
        self.edge_ix = vec![(None, None); (w * h) as usize];
        for e in &self.edges {
            let [x, y] = e.at;
            if (0..w).contains(&x) && (0..h).contains(&y) {
                let slot = &mut self.edge_ix[(y * w + x) as usize];
                match e.side {
                    Side::N => slot.0 = Some(e.kind),
                    Side::W => slot.1 = Some(e.kind),
                }
            }
        }
    }

    /// 相邻（直的）两格之间那条边上是什么；不相邻或没东西是 `None`。
    pub fn edge(&self, a: Cell, b: Cell) -> Option<EdgeKind> {
        if self.edge_ix.is_empty() {
            return None;
        }
        let g = self.grid();
        let ((ax, ay), (bx, by)) = (g.xy(a), g.xy(b));
        let w = g.w + 1;
        let at = |x: i32, y: i32| self.edge_ix.get((y * w + x) as usize).copied();
        match (bx - ax, by - ay) {
            (1, 0) => at(bx, by)?.1,
            (-1, 0) => at(ax, ay)?.1,
            (0, 1) => at(bx, by)?.0,
            (0, -1) => at(ax, ay)?.0,
            _ => None,
        }
    }

    /// 第 (x, y) 格的（北边，西边）；x、y 可以到 w、h（最右、最下外面那一格），出界是空的。
    pub fn edge_at(&self, x: i32, y: i32) -> (Option<EdgeKind>, Option<EdgeKind>) {
        let g = self.grid();
        let w = g.w + 1;
        if x < 0 || y < 0 || x >= w || y > g.h {
            return (None, None);
        }
        self.edge_ix
            .get((y * w + x) as usize)
            .copied()
            .unwrap_or((None, None))
    }

    /// 人能不能从 `a` 走到相邻的 `b`：两格之间的边能过，`b` 上也没有挡路的物件。
    pub fn passable(&self, a: Cell, b: Cell) -> bool {
        self.edge(a, b).is_none_or(|k| k.passes()) && !self.blocked(b)
    }

    /// 第 `c` 格放着挡路的物件（桌子、柜台、树……），人站不上去。
    pub fn blocked(&self, c: Cell) -> bool {
        self.solid_ix.get(c as usize).copied().unwrap_or(false)
    }

    /// 按物件的 `solid` 填每格挡不挡路（在 [`index_objects`](Self::index_objects) 之后调）。
    pub fn index_solid(&mut self, solid: impl Fn(&str) -> bool) {
        self.solid_ix = self
            .obj_ix
            .iter()
            .map(|o| o.is_some_and(|i| solid(&self.objects[i as usize].id)))
            .collect();
    }

    /// `a`、`b` 之间那条边挡不挡视线。
    pub fn hides(&self, a: Cell, b: Cell) -> bool {
        self.edge(a, b).is_some_and(|k| k.hides())
    }

    /// 每格属于哪间房：从地图边上的格子出发、不穿过边上任何东西（门也算隔开）走得到的是屋外（0），
    /// 其余连成一片的一间房记 1、2……（按房里最小的格子编号排）。
    pub fn rooms(&self) -> Vec<u32> {
        let g = self.grid();
        let mut room = vec![u32::MAX; g.tiles() as usize];
        let fill = |start: Cell, id: u32, room: &mut Vec<u32>| {
            let mut stack = vec![start];
            room[start as usize] = id;
            while let Some(c) = stack.pop() {
                for n in g.neighbors(c) {
                    if room[n as usize] == u32::MAX && self.edge(c, n).is_none() {
                        room[n as usize] = id;
                        stack.push(n);
                    }
                }
            }
        };
        for c in g.all() {
            let (x, y) = g.xy(c);
            if (x == 0 || y == 0 || x == g.w - 1 || y == g.h - 1) && room[c as usize] == u32::MAX {
                fill(c, 0, &mut room);
            }
        }
        let mut next = 1;
        for c in g.all() {
            if room[c as usize] == u32::MAX {
                fill(c, next, &mut room);
                next += 1;
            }
        }
        room
    }

    /// 按物件表填每格的物件（载入时调一次）；返回出界、重叠的物件（下标）。
    pub fn index_objects(&mut self, size: impl Fn(&str) -> [i32; 2]) -> Vec<usize> {
        let g = self.grid();
        let mut ix = vec![None; g.tiles() as usize];
        let mut bad = Vec::new();
        for (i, o) in self.objects.iter().enumerate() {
            for [x, y] in o.footprint(size(&o.id)) {
                match g.idx(x, y) {
                    Some(c) if ix[c as usize].is_none() => ix[c as usize] = Some(i as u16),
                    _ => {
                        if !bad.contains(&i) {
                            bad.push(i);
                        }
                    }
                }
            }
        }
        self.obj_ix = ix;
        bad
    }

    /// 占着第 `c` 格的物件（大件占的每一格都算）。
    pub fn object(&self, c: Cell) -> Option<&ObjectDef> {
        let i = (*self.obj_ix.get(c as usize)?)?;
        self.objects.get(i as usize)
    }

    /// 带 `tag` 的地点里能站人的格子（不是墙），按地点的先后、再按格子编号。`within` 给了一格时
    /// 只算包着这一格的那几块。
    pub fn place_cells(&self, tag: Tag, within: Option<Cell>) -> Vec<Cell> {
        let g = self.grid();
        let inside = |p: &PlaceDef| {
            within.is_none_or(|c| {
                let (x, y) = g.xy(c);
                p.holds(x, y)
            })
        };
        let mut out = Vec::new();
        for p in self.places.iter().filter(|p| p.tag == tag && inside(p)) {
            for y in p.at[1]..=p.to[1] {
                for x in p.at[0]..=p.to[0] {
                    if let Some(c) = g.idx(x, y) {
                        if self.ground(c) != Ground::Wall && !self.blocked(c) && !out.contains(&c) {
                            out.push(c);
                        }
                    }
                }
            }
        }
        out
    }

    /// 第 `g` 组站的格子（写得不对时没有，`check` 报）。
    pub fn cell(&self, g: usize) -> Option<Cell> {
        let [x, y] = self.groups[g].at;
        self.grid().idx(x, y)
    }

    /// 自查：形状、入口在边上、组站在空地上且不重叠、敌人存在（`enemy` 回答 id 在不在）、
    /// 每一组都能从某个入口走到它旁边（别的组和墙挡路）。地形字不查（[`check_with`](Self::check_with)）。
    pub fn check(&self, enemy: impl Fn(&str) -> bool) -> Vec<String> {
        self.check_with(enemy, |_| true)
    }

    /// [`check`](Self::check)，再查地形字登记过（`terrain` 回答这个字是不是一种地形）。
    pub fn check_with(
        &self,
        enemy: impl Fn(&str) -> bool,
        terrain: impl Fn(char) -> bool,
    ) -> Vec<String> {
        let ctx = format!("skirmish.json {}", self.id);
        let mut errs = Vec::new();
        let g = self.grid();
        if g.w == 0 || g.h == 0 || self.rows.iter().any(|r| r.chars().count() != g.w as usize) {
            errs.push(format!("{ctx}: rows must be a non-empty rectangle"));
            return errs;
        }
        if let Some(bad) = self
            .rows
            .iter()
            .flat_map(|r| r.chars())
            .find(|&c| !matches!(c, '.' | '#' | 'E') && !terrain(c))
        {
            errs.push(format!("{ctx}: unknown ground {bad:?}"));
        }
        let entrances = self.entrances();
        if entrances.is_empty() {
            errs.push(format!("{ctx}: no entrance"));
        }
        for &e in &entrances {
            let (x, y) = g.xy(e);
            if x != 0 && y != 0 && x != g.w as i32 - 1 && y != g.h as i32 - 1 {
                errs.push(format!("{ctx}: entrance {} is not on the edge", g.label(e)));
            }
        }
        let mut taken: Vec<(usize, Cell)> = Vec::new();
        for (k, grp) in self.groups.iter().enumerate() {
            let Some(c) = self.cell(k) else {
                errs.push(format!("{ctx}: group {k} stands off the map"));
                continue;
            };
            if self.ground(c) != Ground::Floor {
                errs.push(format!("{ctx}: group {k} must stand on floor"));
            }
            if self.blocked(c) {
                errs.push(format!("{ctx}: group {k} stands on a solid object"));
            }
            if taken.iter().any(|t| t.1 == c) {
                errs.push(format!("{ctx}: two groups on {}", g.label(c)));
            }
            taken.push((k, c));
            if grp.foes.is_empty() {
                errs.push(format!("{ctx}: group {k} has no foes"));
            }
            for f in grp.foes.iter().filter(|f| !enemy(f)) {
                errs.push(format!("{ctx}: group {k}: no enemy {f}"));
            }
            if grp.alert < 0 {
                errs.push(format!("{ctx}: group {k}: alert must not be negative"));
            }
            for &[x, y] in &grp.route {
                if g.idx(x, y).is_none_or(|c| self.ground(c) == Ground::Wall) {
                    errs.push(format!(
                        "{ctx}: group {k}: route point ({x},{y}) is not floor"
                    ));
                }
            }
            if grp.act == Act::Patrol && grp.route.is_empty() {
                errs.push(format!("{ctx}: group {k}: a patrol needs a route"));
            }
        }
        // 从入口能走到的格子（墙、挡路的物件、组站的格子走不进，边上的墙过不去）。
        let open = |i: Cell| {
            self.ground(i) != Ground::Wall && !self.blocked(i) && !taken.iter().any(|t| t.1 == i)
        };
        let mut seen = vec![false; g.tiles()];
        let mut stack: Vec<Cell> = entrances.iter().copied().filter(|&e| open(e)).collect();
        while let Some(u) = stack.pop() {
            if std::mem::replace(&mut seen[u as usize], true) {
                continue;
            }
            stack.extend(
                g.neighbors(u)
                    .filter(|&v| open(v) && self.passable(u, v) && !seen[v as usize]),
            );
        }
        for &(k, c) in &taken {
            if !g
                .neighbors(c)
                .any(|v| seen[v as usize] && self.passable(v, c))
            {
                errs.push(format!(
                    "{ctx}: group {k} cannot be reached from an entrance"
                ));
            }
        }
        errs
    }
}

/// 小地图各组的行动优先表（`motives.json`，#560）：每回合按先后挑第一行条件成立、去处找得到
/// 的。条件看标签（组的行为、习性和人身上的标签）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MotiveFile {
    pub rows: Vec<MotiveRow>,
}

/// 优先表的一行：条件成立就往 `go` 那里走。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotiveRow {
    pub id: String,
    #[serde(rename = "if", default)]
    pub when: MotiveIf,
    pub go: Gait,
}

/// 一行的条件，写了几样就要几样都成立。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotiveIf {
    /// 带着这个标签（组的行为、习性，或人身上的）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has: Option<Tag>,
    /// 站的这一格带着这个标签（亮）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<Tag>,
    /// 被小队惊动了（`true`）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub roused: bool,
    /// 领头的人的参战条件说该打（`rules::sides::joins`，附近有敌对的）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joins: bool,
}

/// 往哪走（走法本身在 `mech::skirmish`）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gait {
    /// 站着不动。
    Stay,
    /// 往最近的暗格退一格。
    Dark,
    /// 朝地上的诱饵走。
    Decoy,
    /// 往离小队远的一格跑。
    Flee,
    /// 追小队。
    Chase,
    /// 朝听见打起来的那一格走。
    Noise,
    /// 去看最近的地上的道具或建筑。
    Look,
    /// 去挨着警戒范围里最近的同阵营的组。
    Follow,
    /// 去找带着要找的标签的人（组的 `seek`）。
    Seek,
    /// 照日程去这一段该去的地点，到了在里面走动。
    Routine,
    /// 往旁边随便一格走（按步数和组号定）。
    Wander,
    /// 朝最近的别家的组走。
    Prey,
    /// 朝最近的亮格走，到了站着。
    Light,
    /// 朝警戒范围里同一家的组走。
    Swarm,
    /// 沿路线走。
    Patrol,
}

/// 优先表里的第几行（存在角色的承诺里）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Motive(pub u8);

impl Motive {
    pub fn row(self) -> &'static MotiveRow {
        &super::content().motives[self.0 as usize]
    }
}

/// 镇上的规矩（`town.json`）：店里卖什么收什么。人和人碰上会怎样写在反应表里（场合
/// “挨着”，[`MetRow`]），载入时按表里的先后放进 `mingle`。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TownFile {
    #[serde(skip)]
    pub mingle: Vec<MingleDef>,
    #[serde(default)]
    pub shops: Vec<ShopDef>,
    /// 一天几步（小地图的回合）；0 是没有日夜，日程不起作用。
    #[serde(default)]
    pub day: u32,
    /// 一天分几段，按开始的步数从小到大（名字在 `locales` 的 `daypart.<id>.name`）。
    #[serde(default)]
    pub parts: Vec<DayPart>,
    /// 日程：哪一段、带哪个标签的人、去哪种地点。按先后取第一行对得上的。
    #[serde(default)]
    pub routines: Vec<Routine>,
    /// 镇上的人手里的钱和货：按先后取第一行对得上的（看人带的固定标签）。每天开头补到这个数。
    /// 没有一行对得上的人没有钱袋。
    #[serde(default)]
    pub purse: Vec<PurseDef>,
}

/// 带 `who` 的人一天开头有多少钱、多少货（货是做买卖的人卖的东西；起始没有货的人拿到货就用掉）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PurseDef {
    pub who: Tag,
    #[serde(default)]
    pub coin: i32,
    #[serde(default)]
    pub goods: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayPart {
    pub id: String,
    pub from: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    /// 哪一段；不写是整天。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub who: Tag,
    /// 去哪种地点；不写是照自己的行为标签过（巡逻的照样巡逻）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub go: Option<Tag>,
}

impl TownFile {
    /// 第 `step` 步是一天里的哪一段（没有日夜时没有）。
    pub fn part(&self, step: u32) -> Option<&DayPart> {
        if self.day == 0 {
            return None;
        }
        let t = step % self.day;
        self.parts.iter().rev().find(|p| p.from <= t)
    }
}

/// 两个不敌对的人挨上时的一种互动，小地图读的样子（由反应表的 [`MetRow`] 来）：一边带 `a`、
/// 另一边带 `b`（标签含定义的、组上的和这一趟得到的）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MingleDef {
    pub id: String,
    pub a: Tag,
    pub b: Tag,
    /// 带 `a` 的那边得到的标签（这一趟里）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub a_gets: Vec<Tag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub b_gets: Vec<Tag>,
    /// 去掉的标签（这一趟得到的才去得掉）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub a_loses: Vec<Tag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub b_loses: Vec<Tag>,
    /// 离开这张图（被押走）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub a_leaves: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub b_leaves: bool,
    /// 得到的标签几步后消失、押走的几步后回来（0 是一直）。
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub a_for: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub b_for: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub a_back: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub b_back: u32,
    /// 付给另一边多少钱、交给另一边多少货（手里不够就给剩下的）。
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub a_pays: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub b_pays: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub a_hands: i32,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub b_hands: i32,
    /// 另外要满足的条件、冷却（见 [`MetRow`]）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<MetIf>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub cd: u32,
    /// 旁观行（[`MetRow::seen`]）：只在看见别人出事时来。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Seen>,
}

/// 反应表里场合“挨着”的一行（#456 第 2 步）：两个不敌对的人挨上，一边带 `meet` 的第一个
/// 标签（甲），另一边带第二个（乙），就照 `do` 做。一对人挑第一条对得上的，同一对、同一条一趟
/// 只发生一次。文字在 `locales` 的 `mingle.<id>.text`（`{a}`、`{b}` 是甲、乙）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "MetRowIn")]
pub struct MetRow {
    /// 甲、乙：表里写成语法的角色 `s`、`o`（#560；旧写法 `meet: [甲, 乙]` 也认）。
    pub meet: [Tag; 2],
    /// 另外要满足的：甲、乙身上有（`has`）、没有（`lacks`）哪些标签（含这一趟得到的）。
    #[serde(rename = "if", default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<MetIf>,
    /// 冷却：同一对人隔这么多步才能再来一次；0 是一趟只一次。
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub cd: u32,
    #[serde(rename = "do", default, skip_serializing_if = "Vec::is_empty")]
    pub then: Vec<MetStep>,
    /// 旁观：写了就不是挨着时来，而是看见别人出了 `of` 那件事（反应表里碰面行的 id，或者
    /// `provoke`：小队对谁动手）时来。甲是看见的人（离出事的地方不超过 `near` 格、看得见），
    /// 乙是做事的人（小队动手时是挨打的人）。旁观行不再引出旁观。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Seen>,
}

/// 表里写的样子：角色写 `s`、`o`（语法 `claims.json` 里 `met` 的主语、宾语），或者旧的 `meet`。
#[derive(Deserialize)]
struct MetRowIn {
    #[serde(default)]
    meet: Option<[Tag; 2]>,
    #[serde(default)]
    s: Option<Tag>,
    #[serde(default)]
    o: Option<Tag>,
    #[serde(rename = "if", default)]
    when: Vec<MetIf>,
    #[serde(default)]
    cd: u32,
    #[serde(rename = "do", default)]
    then: Vec<MetStep>,
}

impl TryFrom<MetRowIn> for MetRow {
    type Error = String;
    fn try_from(r: MetRowIn) -> Result<Self, String> {
        let meet = match (r.meet, r.s, r.o) {
            (Some(m), None, None) => m,
            (None, Some(s), Some(o)) => [s, o],
            _ => return Err("a met row names its two sides: `s` and `o` (or `meet`)".into()),
        };
        Ok(MetRow {
            meet,
            when: r.when,
            cd: r.cd,
            then: r.then,
            seen: None,
        })
    }
}

/// 反应表里场合“看见”的一行（#560，原来是“挨着”的行带 `seen`）：`s` 是看见的人，`o` 是做事的
/// 人，`of` 是做的哪件事（碰面行 id，或 `provoke` 小队动手），`near` 是隔多远看得见。其余写法
/// 和“挨着”一样，小地图把两种行按表里的先后一起读。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "SawRowIn")]
pub struct SawRow(pub MetRow);

#[derive(Deserialize)]
struct SawRowIn {
    of: String,
    near: i32,
    s: Tag,
    o: Tag,
    #[serde(rename = "if", default)]
    when: Vec<MetIf>,
    #[serde(default)]
    cd: u32,
    #[serde(rename = "do", default)]
    then: Vec<MetStep>,
}

impl TryFrom<SawRowIn> for SawRow {
    type Error = String;
    fn try_from(r: SawRowIn) -> Result<Self, String> {
        Ok(SawRow(MetRow {
            meet: [r.s, r.o],
            when: r.when,
            cd: r.cd,
            then: r.then,
            seen: Some(Seen {
                of: r.of,
                near: r.near,
            }),
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub of: String,
    pub near: i32,
}

/// “挨着”这一行的一个条件：`who` 身上有 `has` 里每一个、没有 `lacks` 里任何一个。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MetIf {
    pub who: MetWho,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub has: Vec<Tag>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lacks: Vec<Tag>,
    /// `who` 知道（看见或听说）另一边做过这几件事里的一件（碰面行的 id，另一边是做事的甲）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub knows: Vec<String>,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

/// 反应表里场合“听到矛盾的说法”的一行（#462）：一个人对一件事已经有说法，又看见、听说了
/// 不一样的；带 `who` 的人照 `keep` 办（`true` 不改）。按表里的先后挑第一条对得上的；没有一条
/// 对得上就照常：改成新的，只是亲眼看见的不被听来的改掉。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DoubtRow {
    /// 听到的人（语法角色 `s`；旧写法 `who`）。
    #[serde(rename = "s", alias = "who")]
    pub who: Tag,
    #[serde(default)]
    pub keep: bool,
}

/// 反应表“在这格开打”的一行（#483）：小地图上开打时，带 `on` 的东西（地形、扔下的道具）离哪一方
/// 站的格子不超过 `near` 格（`by_count` 时按它带的数），按 `to` 给一方或双方每人开场挂 `give`；
/// `spend` 的东西用了就没了（雷）。地形只看两边站的那两格。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroundRow {
    /// 格子上、放下的东西带的标签（语法角色 `o`；旧写法 `on`）。
    #[serde(rename = "o", alias = "on")]
    pub on: Tag,
    #[serde(default)]
    pub to: GroundTo,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub near: i32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_count: bool,
    pub give: Vec<(Tag, i32)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spend: bool,
}

/// “放下”这一行（#483）：放下一件带 `on` 的东西时，那一格 `near` 格以内的敌人组怎么样。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PutRow {
    /// 格子上、放下的东西带的标签（语法角色 `o`；旧写法 `on`）。
    #[serde(rename = "o", alias = "on")]
    pub on: Tag,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub near: i32,
    #[serde(rename = "do")]
    pub does: PutDo,
}

/// [`PutRow`] 做的事。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PutDo {
    /// 晃一回合：这一回合不动（闪光）。
    Daze,
}

/// “待机”这一行（#483）：小队待机一回合时，离它 `near` 格以内有带 `on` 的东西（格子或放下的），
/// 还站着的人各回 `mend` 生命；几行都够得着取最多的一行。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RestRow {
    /// 格子上、放下的东西带的标签（语法角色 `o`；旧写法 `on`）。
    #[serde(rename = "o", alias = "on")]
    pub on: Tag,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub near: i32,
    pub mend: i32,
}

/// [`GroundRow`] 给谁。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroundTo {
    /// 够得着哪一方就给哪一方（站在废墟上的一方、踩到雷的一方）。
    #[default]
    Here,
    /// 够得着任何一方，双方都给（积水：两边都感电）；同一行只给一次。
    Both,
    /// 只看敌方：够得着敌方站的格子就给敌方（瞭望台）。
    Foe,
}

fn is_zero_i32(n: &i32) -> bool {
    *n == 0
}

/// “挨着”这一行做的一步。`who` 是甲（`a`）或乙（`b`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum MetStep {
    /// 得到这些标签（这一趟里）；`for` 步以后自己消失（0 是一直在）。
    Gain {
        who: MetWho,
        tags: Vec<Tag>,
        #[serde(rename = "for", default, skip_serializing_if = "is_zero_u32")]
        lasts: u32,
    },
    /// 去掉这些标签（这一趟得到的才去得掉）。
    Lose { who: MetWho, tags: Vec<Tag> },
    /// 离开这张图（被押走）；`for` 步以后回到原处（0 是不回来）。
    Leave {
        who: MetWho,
        #[serde(rename = "for", default, skip_serializing_if = "is_zero_u32")]
        lasts: u32,
    },
    /// 付给另一边 `n` 钱（手里不够就给剩下的；被偷、被罚也写成这个）。
    Pay { who: MetWho, n: i32 },
    /// 交给另一边 `n` 件货（另一边不做买卖就当场用掉）。
    Hand { who: MetWho, n: i32 },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetWho {
    /// 甲（语法里的主语 `s`）。
    #[serde(alias = "s")]
    A,
    /// 乙（宾语 `o`）。
    #[serde(alias = "o")]
    B,
}

impl MingleDef {
    /// 这一行什么也不改（打招呼、打牌……）。
    pub fn idle(&self) -> bool {
        self.a_gets.is_empty()
            && self.b_gets.is_empty()
            && self.a_loses.is_empty()
            && self.b_loses.is_empty()
            && !self.a_leaves
            && !self.b_leaves
            && self.a_pays == 0
            && self.b_pays == 0
            && self.a_hands == 0
            && self.b_hands == 0
    }
}

impl MetRow {
    /// 小地图读的样子。
    pub fn to_mingle(&self, id: &str) -> MingleDef {
        let mut m = MingleDef {
            id: id.to_string(),
            a: self.meet[0],
            b: self.meet[1],
            a_gets: vec![],
            b_gets: vec![],
            a_loses: vec![],
            b_loses: vec![],
            a_leaves: false,
            b_leaves: false,
            a_for: 0,
            b_for: 0,
            a_back: 0,
            b_back: 0,
            a_pays: 0,
            b_pays: 0,
            a_hands: 0,
            b_hands: 0,
            when: self.when.clone(),
            cd: self.cd,
            seen: self.seen.clone(),
        };
        for s in &self.then {
            match s {
                MetStep::Gain {
                    who: MetWho::A,
                    tags,
                    lasts,
                } => {
                    m.a_gets.extend(tags);
                    m.a_for = m.a_for.max(*lasts);
                }
                MetStep::Gain {
                    who: MetWho::B,
                    tags,
                    lasts,
                } => {
                    m.b_gets.extend(tags);
                    m.b_for = m.b_for.max(*lasts);
                }
                MetStep::Lose {
                    who: MetWho::A,
                    tags,
                } => m.a_loses.extend(tags),
                MetStep::Lose {
                    who: MetWho::B,
                    tags,
                } => m.b_loses.extend(tags),
                MetStep::Leave {
                    who: MetWho::A,
                    lasts,
                } => {
                    m.a_leaves = true;
                    m.a_back = *lasts;
                }
                MetStep::Leave {
                    who: MetWho::B,
                    lasts,
                } => {
                    m.b_leaves = true;
                    m.b_back = *lasts;
                }
                MetStep::Pay { who: MetWho::A, n } => m.a_pays += n,
                MetStep::Pay { who: MetWho::B, n } => m.b_pays += n,
                MetStep::Hand { who: MetWho::A, n } => m.a_hands += n,
                MetStep::Hand { who: MetWho::B, n } => m.b_hands += n,
            }
        }
        m
    }
}

/// 一家店：卖什么（资源 id，一件的价钱）、收什么（一件给多少）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShopDef {
    pub id: String,
    #[serde(default)]
    pub sells: Vec<Ware>,
    #[serde(default)]
    pub buys: Vec<Ware>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ware {
    /// 资源 id（血瓶、道具、材料都是资源）。
    pub item: String,
    pub price: Resources,
}
