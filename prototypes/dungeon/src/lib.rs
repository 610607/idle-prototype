//! 地城（第三版）：标签带属性，反应写在属性上，载入时按属性展开成一行行；
//! 房间和家具都是卡，从卡包里抽，三选一，摆进地图。冒险者带着状态走过一串房间，
//! 活着出去的人把见到的属性告诉门口，门口的传闻决定下一个来谁、来人对什么有备。
//! 只做在线：页面开着时一拍一拍地走，不补算离线。

#![recursion_limit = "512"]

use idle_engine::kernel::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

// ---------- 内容 ----------

#[derive(Deserialize)]
struct RawGrid {
    cols: i32,
    rows: i32,
    entry: i32,
    zone_rows: i32,
    start: Vec<(i32, i32)>,
    dig_cost: (i64, i64),
}
#[derive(Deserialize)]
struct RawPack {
    id: String,
    attrs: Vec<String>,
    /// 起价和每包涨百分之几（每种包各算各的）。
    cost: (i64, i64),
    /// 只出稀有度不超过这一档的卡。
    #[serde(default)]
    max_rare: Option<usize>,
    /// 最后一张只出稀有以上。
    #[serde(default)]
    last_rare: bool,
    #[serde(default)]
    open: Option<String>,
    #[serde(default)]
    only: Option<String>,
}
#[derive(Deserialize)]
struct RawTown {
    facilities: Vec<(String, i32, i64)>,
    day_len: u64,
    lives: u32,
    #[serde(default)]
    grace_days: u32,
    /// 每天几支小队：(起始, 每几天多一支, 最多)。
    #[serde(default)]
    squads: (usize, u32, usize),
    /// 每队几人：(最少, 最多)。
    #[serde(default)]
    squad_size: (usize, usize),
    /// 讨伐队的体力：每间房几步。
    #[serde(default)]
    raid_steps: u32,
    power: (f64, f64, f64),
    raid_every: u32,
    dusk_max: u64,
    rumor_x: i64,
    gate: i32,
    party: (usize, usize),
    /// 讨伐队每几天多一人。
    #[serde(default)]
    party_every: usize,
    stock_cap: i64,
    restock_every: u64,
    expose_for: u64,
    heat_w: i32,
    heat_cap: i64,
    counter_from: u32,
    buyout_x: i64,
    fake_x: i64,
    bribe_x: i64,
    bribe_for: u64,
    grow: i64,
    raid_bounty: (i64, i64),
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "snake_case")]
pub enum UnlockRequirement {
    Reaction(String),
    HoldBigRaid,
}

#[derive(Deserialize, Clone)]
pub struct UnlockCard {
    pub id: String,
    pub requires: UnlockRequirement,
}

/// 局外：恶名买的东西（设施、门路）和每局结束解锁的卡。
#[derive(Deserialize, Clone)]
pub struct RawMeta {
    pub shop: Vec<(String, i64)>,
    pub cards: Vec<UnlockCard>,
    pub cards_per_run: usize,
    /// 第一局就有的卡包；其余流派包要在局外买（商店 id 是 pack_<包>）。
    pub start_packs: Vec<String>,
    /// 局外买的包跟着哪个开关一起开（不再等它自己的档）。
    #[serde(default)]
    pub bought_open: Option<String>,
    /// 恶名公式的 (k, 基数)。
    pub infamy: (i64, i64),
}
#[derive(Deserialize)]
struct RawGood {
    id: String,
    attr: String,
    #[serde(default)]
    fake: Option<String>,
    #[serde(default)]
    fake_st: BTreeMap<String, i64>,
}
#[derive(Deserialize)]
struct RawPlateau {
    window: u64,
    flat: usize,
    grow: i64,
}
#[derive(Deserialize)]
struct RawThing {
    id: String,
    tags: Vec<String>,
    #[serde(default)]
    slots: usize,
    #[serde(default)]
    rare: usize,
    #[serde(default)]
    block: bool,
    /// 小怪：几点，倒下多少拍复活。
    #[serde(default)]
    hp: i64,
    #[serde(default)]
    revive: u64,
}
/// 首领改的规则：关系表加或去条目，数字格加减。
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawChange {
    implies: Vec<(String, String)>,
    contact: Vec<(String, String)>,
    beats_off: Vec<(String, String)>,
    catching: Vec<String>,
    catching_off: Vec<String>,
    flee_rooms: i64,
    again: bool,
    tell: bool,
    revive: i64,
}
/// 首领罩住哪些房：相对格子、同一层、沿通道几步、朝入口几步、全图；都不写 = 本房。
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Range {
    pub cells: Vec<(i32, i32)>,
    pub row: bool,
    pub steps: usize,
    pub toward: usize,
    pub all: bool,
}
#[derive(Deserialize)]
struct RawBoss {
    id: String,
    tags: Vec<String>,
    hp: i64,
    #[serde(default)]
    change: RawChange,
    #[serde(default)]
    range: Range,
    #[serde(default)]
    cost: usize,
    #[serde(default)]
    packs: Vec<String>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawFoe {
    bounty: i64,
    start: BTreeMap<String, i64>,
    drop: Option<String>,
}
#[derive(Deserialize)]
struct RawKind {
    id: String,
    tags: Vec<String>,
    want: Vec<String>,
    avoid: Vec<String>,
    #[serde(default)]
    base: i32,
    #[serde(default)]
    per: BTreeMap<String, i32>,
    #[serde(default)]
    foe: Option<RawFoe>,
    #[serde(default)]
    rare: usize,
    /// 进门时身上带的状态（平常的来客也可以有）。
    #[serde(default)]
    start: BTreeMap<String, i64>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawRow {
    id: String,
    each: Option<String>,
    at: String,
    who: Vec<String>,
    not_who: Vec<String>,
    room: Vec<String>,
    not_room: Vec<String>,
    other: Vec<String>,
    other_not: Vec<String>,
    apply: Option<String>,
    other_apply: Option<String>,
    suppress: Option<String>,
    consume: Option<String>,
    ready_block: Option<String>,
    #[serde(rename = "for")]
    dur: u64,
    saw: Option<String>,
    take: bool,
    drop: bool,
    mult_x: i64,
    base: i64,
    flee: bool,
    die: bool,
    haunt: Option<String>,
    again: bool,
    /// 触发时回程。
    home: bool,
    /// 房里有这人怕的属性 / 爱的属性。
    fear_room: bool,
    love_room: bool,
}
/// 冒险者的随机身份：性格（成对互斥）、好恶、技能、外观、名字。
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawPair {
    a: String,
    b: String,
    open: usize,
    w: BTreeMap<String, BTreeMap<String, i32>>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawLike {
    fear: u32,
    love: u32,
    open: usize,
    attrs: Vec<String>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawSkills {
    chance: u32,
    list: BTreeMap<String, String>,
    by_kind: BTreeMap<String, Vec<String>>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawLook {
    n: u32,
    acc: Vec<Option<String>>,
    jobs: Vec<String>,
    female: BTreeMap<String, Vec<bool>>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawNames {
    m: u16,
    f: u16,
    sur: u16,
    full: u32,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct RawTraits {
    per: usize,
    pairs: Vec<RawPair>,
    w: BTreeMap<String, BTreeMap<String, i32>>,
    fixed: BTreeMap<String, Vec<String>>,
    raid_no: Vec<String>,
    like: RawLike,
    skills: RawSkills,
    look: RawLook,
    name: RawNames,
}
#[derive(Deserialize)]
struct RawTier {
    need: Option<String>,
    #[serde(default)]
    cards: Vec<String>,
    #[serde(default)]
    kinds: Vec<String>,
    #[serde(default)]
    open: Vec<String>,
    #[serde(default)]
    packs: u32,
}
#[derive(Deserialize)]
struct Raw {
    start_magic: i64,
    start_hand: Vec<String>,
    arrive_every: u64,
    max_inside: usize,
    refill_every: u64,
    pool_size: usize,
    ready_at: usize,
    slots: usize,
    stack_cap: i64,
    repeat_base_limit: u32,
    grave_at: i64,
    /// 结局倍率（改版甲）：(吓跑, 倒下, 拦下讨伐队员再乘)。
    #[serde(default)]
    end_x: (i64, i64, i64),
    /// (每多一种反应的加成百分比, 单趟加成上限百分比)。
    variety_bonus: (i64, i64),
    /// 第几天夜里保底送一次首领三选一（0 = 不送）。
    #[serde(default)]
    boss_gift_day: u32,
    adj_every: u64,
    pack_cost: (i64, i64),
    #[serde(default)]
    pack_each: i64,
    pack_base: Vec<i64>,
    pack_size: usize,
    relic_cost: (i64, i64),
    flee_status: String,
    stamina: usize,
    flee_rooms: i64,
    grid: RawGrid,
    packs: Vec<RawPack>,
    rare_w: [[i32; 4]; 2],
    plateau: RawPlateau,
    town: RawTown,
    meta: RawMeta,
    utils: Vec<String>,
    expand_max: u32,
    expand_cost: (i64, i64),
    rank_cost: (i64, i64),
    reroll: (i64, i64),
    rite_cost: (i64, i64, i64),
    /// 仪式起价不低于当天实收的几成（百分比）。
    #[serde(default)]
    rite_share: i64,
    feed_cost: (i64, i64),
    slot_cost: (i64, i64),
    goods: Vec<RawGood>,
    counters: BTreeMap<String, String>,
    implies: BTreeMap<String, Vec<String>>,
    attrs: Vec<String>,
    statuses: Vec<String>,
    contact: BTreeMap<String, String>,
    beats: Vec<(String, String)>,
    catching: Vec<String>,
    furniture: Vec<RawThing>,
    room_types: Vec<RawThing>,
    passes: Vec<RawThing>,
    kinds: Vec<RawKind>,
    rows: Vec<RawRow>,
    tiers: Vec<RawTier>,
    #[serde(default)]
    bosses: Vec<RawBoss>,
    /// 首领名额：(从第几档起, 几个)。
    #[serde(default)]
    boss_cap: Vec<(usize, usize)>,
    #[serde(default)]
    boss_offer: usize,
    #[serde(default)]
    traits: RawTraits,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At {
    Enter,
    Meet,
    Miss,
    Relic,
    Exit,
    Adj,
    /// 走过通道时。
    Pass,
}

pub struct Row {
    pub id: String,
    /// 从哪一行展开来的（图鉴按它分组）。
    pub family: String,
    pub at: At,
    who: u64,
    not_who: u64,
    room: u64,
    not_room: u64,
    other: u64,
    other_not: u64,
    apply: Option<u8>,
    other_apply: Option<u8>,
    suppress: Option<u8>,
    consume: Option<u8>,
    ready_block: Option<u8>,
    pub dur: u64,
    saw: Option<u8>,
    take: bool,
    drop: bool,
    pub mult_x: i64,
    pub base: i64,
    flee: bool,
    die: bool,
    haunt: Option<u8>,
    again: bool,
    /// 效果按房里哪个属性的卡等级放大。
    lvl_tag: Option<u8>,
    /// 这一行提到的属性（图鉴和解锁用）。
    pub attrs: u64,
    /// 首领加的行：只在这只首领活着、罩到的房里开着。
    pub on_by: Option<usize>,
    /// 哪些首领（按位）罩到时这一行关掉。
    pub off_by: u64,
    home: bool,
    fear_room: bool,
    love_room: bool,
}

/// 一对互斥的性格：(甲, 乙, 第几档开, 各职业取甲/乙的权重)。
pub struct Pair {
    pub a: u8,
    pub b: u8,
    pub open: usize,
    pub w: Vec<(i32, i32)>,
}
pub struct Traits {
    pub per: usize,
    pub pairs: Vec<Pair>,
    /// 所有性格标签（按位）。
    pub mask: u64,
    /// 各职业写死的性格。
    pub fixed: Vec<u64>,
    pub raid_no: u64,
    pub fear: u32,
    pub love: u32,
    pub like_open: usize,
    pub like_attrs: Vec<u8>,
    pub skill_chance: u32,
    /// 技能：(id, 属性)。
    pub skills: Vec<(String, u8)>,
    pub skill_by_kind: Vec<Vec<usize>>,
    pub looks: u32,
    /// 外观挂件：按先后挑第一个有的性格。
    pub acc: Vec<Option<u8>>,
    /// 各职业每种外观是不是女的。
    pub female: Vec<Vec<bool>>,
    pub names: (u16, u16, u16),
    pub full: u32,
}

pub struct Boss {
    pub id: String,
    pub tags: u64,
    pub hp: i64,
    /// 状态也算什么：(状态, 多算的标签连带)。
    pub implies: Vec<(u8, u64)>,
    pub flee_rooms: i64,
    pub again: bool,
    pub tell: bool,
    pub revive: i64,
    pub range: Range,
    pub cost: usize,
    pub packs: Vec<String>,
}

pub struct Thing {
    pub id: String,
    pub tags: u64,
    pub slots: usize,
    pub rare: usize,
    /// 通道卡：封死，人走不过去，火和亡灵也传不过去。
    pub block: bool,
    /// 小怪的点数（0 = 不是小怪）和复活拍数。
    pub hp: i64,
    pub revive: u64,
}
pub struct PackDef {
    pub id: String,
    /// 只出带这些属性的卡；空 = 什么都出。
    pub attrs: u64,
    pub cost: (i64, i64),
    pub max_rare: usize,
    pub last_rare: bool,
    pub open: Option<String>,
    /// 只出某一类卡（"pass" = 通道）；不写就不出通道。
    pub only: Option<String>,
}
pub struct Foe {
    pub bounty: i64,
    pub start: Vec<(u8, i64)>,
    pub drop: Option<String>,
}
pub struct Kind {
    pub id: String,
    pub tags: u64,
    pub want: u64,
    pub avoid: u64,
    pub base: i32,
    pub per: Vec<(u8, i32)>,
    pub foe: Option<Foe>,
    pub rare: usize,
    pub start: Vec<(u8, i64)>,
}
/// 铁匠铺卖的补给：买到的人对某个属性有备；掉包货给买的人加状态。
pub struct Good {
    pub id: String,
    pub attr: u8,
    pub fake: Option<String>,
    pub fake_st: Vec<(u8, i64)>,
}
pub struct Town {
    pub squads: (usize, u32, usize),
    pub squad_size: (usize, usize),
    pub raid_steps: u32,
    /// 地面上的设施：(id, 格子 x, 哪一档开)。
    pub facilities: Vec<(String, i32, i64)>,
    /// 一个白天多少拍；一局几天；每几天来一次讨伐；黄昏最多等几拍。
    pub day_len: u64,
    /// 没扛住几次讨伐，这一局结束。
    pub lives: u32,
    /// 前几天失守不算次数，只扣当天一半收益。
    pub grace_days: u32,
    /// 讨伐队的坚定：第 d 天 = 起点 × 涨幅^(d−1)，每隔 raid_every 天再乘大讨伐倍数，取整。
    pub power: (f64, f64, f64),
    pub raid_every: u32,
    pub dusk_max: u64,
    /// 放、压传闻的价（包价的百分之几）。
    pub rumor_x: i64,
    /// 冒险者从楼梯左边第几格的路口进出。
    pub gate: i32,
    pub party: (usize, usize),
    pub party_every: usize,
    pub stock_cap: i64,
    pub restock_every: u64,
    pub expose_for: u64,
    pub heat_w: i32,
    pub heat_cap: i64,
    pub counter_from: u32,
    pub buyout_x: i64,
    pub fake_x: i64,
    pub bribe_x: i64,
    pub bribe_for: u64,
    pub grow: i64,
    pub raid_bounty: (i64, i64),
}
impl Town {
    /// 第 d 天守住讨伐的魔力赏金：底数 × (涨幅/100)^(d−1)。
    pub fn raid_bounty(&self, day: u32) -> i64 {
        cost(self.raid_bounty, day.saturating_sub(1))
    }
}
pub struct Tier {
    pub need: Option<String>,
    pub cards: Vec<String>,
    pub kinds: Vec<String>,
    pub open: Vec<String>,
    /// 至少开过几包才升到这一档。
    pub packs: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardKind {
    Furn(usize),
    Room(usize),
    Foe(usize),
    Pass(usize),
    /// 功能卡：扩建、升级券、招揽。卡池不够三张时补进包里。
    Util(usize),
    /// 首领：占一间房的首领位，改罩到的房的规则。
    Boss(usize),
}

pub struct Content {
    pub tags: Vec<String>,
    /// 每个标签连带的标签（已闭包，含自己）。
    pub close: Vec<u64>,
    pub attr_mask: u64,
    pub status_mask: u64,
    pub start_magic: i64,
    pub start_hand: Vec<String>,
    pub arrive_every: u64,
    pub max_inside: usize,
    pub refill_every: u64,
    pub pool_size: usize,
    pub ready_at: usize,
    pub slots: usize,
    pub stack_cap: i64,
    pub repeat_base_limit: u32,
    pub grave_at: i64,
    pub end_x: (i64, i64, i64),
    pub variety_bonus: (i64, i64),
    pub boss_gift_day: u32,
    pub adj_every: u64,
    pub pack_cost: (i64, i64),
    pub pack_base: Vec<i64>,
    pub pack_each: i64,
    pub pack_size: usize,
    pub relic_cost: (i64, i64),
    pub w: i32,
    pub h: i32,
    /// 地图是 cols×rows 块地，每块 3×3，块之间隔一格走廊；最上面三行是地面，第四行是楼梯。
    pub cols: i32,
    pub grid_rows: i32,
    pub entry: i32,
    pub zone_rows: i32,
    pub start: Vec<(i32, i32)>,
    pub dig_cost: (i64, i64),
    pub packs: Vec<PackDef>,
    pub rare_w: [[i32; 4]; 2],
    pub window: u64,
    pub flat: usize,
    pub grow: i64,
    pub beats: Vec<(u8, u8)>,
    pub furniture: Vec<Thing>,
    pub room_types: Vec<Thing>,
    pub passes: Vec<Thing>,
    pub kinds: Vec<Kind>,
    pub rows: Vec<Row>,
    pub tiers: Vec<Tier>,
    pub t_gold: u8,
    pub t_laden: u8,
    pub t_doubt: u8,
    pub t_relic: u8,
    pub t_harm: u8,
    pub t_harm2: u8,
    pub t_flee: u8,
    pub t_resolve: u8,
    /// 一趟最多进几次房（来回合计）：进到一半就往回走。
    pub stamina: usize,
    pub flee_rooms: i64,
    pub town: Town,
    pub meta: RawMeta,
    pub utils: Vec<String>,
    /// 魔力的去处：扩建（每间房最多加几位）、招揽、卡包升阶的价 (起价, 每次涨百分之几)。
    pub expand_max: u32,
    pub expand_cost: (i64, i64),
    pub rank_cost: (i64, i64),
    pub reroll: (i64, i64),
    pub rite_cost: (i64, i64, i64),
    pub rite_share: i64,
    pub feed_cost: (i64, i64),
    pub slot_cost: (i64, i64),
    pub goods: Vec<Good>,
    /// 公会按告示的属性招谁：(属性, 冒险者种类)。
    pub counters: Vec<(u8, usize)>,
    /// 每条相克被哪些首领（按位）关掉。
    pub beats_off: Vec<u64>,
    pub bosses: Vec<Boss>,
    pub boss_cap: Vec<(usize, usize)>,
    pub boss_offer: usize,
    pub traits: Traits,
}

impl Content {
    pub fn tag(&self, name: &str) -> u8 {
        self.tags
            .iter()
            .position(|t| t == name)
            .unwrap_or_else(|| panic!("tag {name}")) as u8
    }
    pub fn name(&self, t: u8) -> &str {
        &self.tags[t as usize]
    }
    pub fn closure(&self, m: u64) -> u64 {
        let mut out = m;
        for t in 0..self.tags.len() {
            if m & (1 << t) != 0 {
                out |= self.close[t];
            }
        }
        out
    }
    pub fn card(&self, id: &str) -> CardKind {
        if let Some(i) = self.furniture.iter().position(|f| f.id == id) {
            return CardKind::Furn(i);
        }
        if let Some(i) = self.room_types.iter().position(|f| f.id == id) {
            return CardKind::Room(i);
        }
        if let Some(i) = self
            .kinds
            .iter()
            .position(|f| f.id == id && f.foe.is_some())
        {
            return CardKind::Foe(i);
        }
        if let Some(i) = self.passes.iter().position(|f| f.id == id) {
            return CardKind::Pass(i);
        }
        if let Some(i) = self.utils.iter().position(|f| f == id) {
            return CardKind::Util(i);
        }
        if let Some(i) = self.bosses.iter().position(|f| f.id == id) {
            return CardKind::Boss(i);
        }
        panic!("card {id}")
    }
    pub fn card_rare(&self, id: &str) -> usize {
        match self.card(id) {
            CardKind::Furn(i) => self.furniture[i].rare,
            CardKind::Room(i) => self.room_types[i].rare,
            CardKind::Foe(i) => self.kinds[i].rare,
            CardKind::Pass(i) => self.passes[i].rare,
            CardKind::Util(_) => 0,
            CardKind::Boss(_) => 3,
        }
    }
    pub fn lots(&self) -> usize {
        (self.cols * self.grid_rows) as usize
    }
    /// 第 r 块地左上角的格子。
    pub fn lot_xy(&self, r: usize) -> (i32, i32) {
        let (cx, cy) = (r as i32 % self.cols, r as i32 / self.cols);
        (cx * 4, 4 + cy * 4)
    }
    pub fn lot_of(&self, cx: i32, cy: i32) -> Option<usize> {
        (cx >= 0 && cy >= 0 && cx < self.cols && cy < self.grid_rows)
            .then(|| (cy * self.cols + cx) as usize)
    }
    pub fn zone(&self, r: usize) -> i32 {
        (r as i32 / self.cols) / self.zone_rows
    }
    pub fn zones(&self) -> i32 {
        self.grid_rows / self.zone_rows
    }
    /// 第几层（0 = 最上层）。
    pub fn depth(&self, r: usize) -> i32 {
        r as i32 / self.cols
    }
    /// 楼梯所在的列（格子 x）。
    pub fn stairs_x(&self) -> i32 {
        self.entry * 4 + 1
    }
    pub fn entry_lot(&self) -> usize {
        self.entry as usize
    }
    /// 上下左右相邻的地块。
    pub fn near(&self, r: usize) -> Vec<usize> {
        let (cx, cy) = (r as i32 % self.cols, r as i32 / self.cols);
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .filter_map(|(dx, dy)| self.lot_of(cx + dx, cy + dy))
            .collect()
    }
    pub fn card_tags(&self, id: &str) -> u64 {
        match self.card(id) {
            CardKind::Furn(i) => self.furniture[i].tags,
            CardKind::Room(i) => self.room_types[i].tags,
            CardKind::Foe(i) => self.kinds[i].tags,
            CardKind::Pass(i) => self.passes[i].tags,
            CardKind::Util(_) => 0,
            CardKind::Boss(i) => self.bosses[i].tags,
        }
    }
}

pub fn content() -> &'static Content {
    static C: OnceLock<Content> = OnceLock::new();
    C.get_or_init(|| load(include_str!("../content/dungeon.json")))
}

/// 按属性组展开一行：$a、$b 换成组里的每一项。
/// 首领表里提到的条目也展开（记上是哪只首领加的、哪些首领去掉）。
fn expand(raw: &Raw) -> Vec<(RawRow, String, Option<usize>, u64)> {
    let mut out = Vec::new();
    let off = |f: &dyn Fn(&RawChange) -> bool| -> u64 {
        raw.bosses
            .iter()
            .enumerate()
            .filter(|(_, b)| f(&b.change))
            .fold(0, |m, (k, _)| m | 1 << k)
    };
    for r in &raw.rows {
        let mut pairs: Vec<(String, String, Option<usize>, u64)> = match r.each.as_deref() {
            None => {
                out.push((r.clone(), r.id.clone(), None, 0));
                continue;
            }
            Some("beats") => raw
                .beats
                .iter()
                .map(|(a, b)| {
                    let o = off(&|c| c.beats_off.iter().any(|x| &x.0 == a && &x.1 == b));
                    (a.clone(), b.clone(), None, o)
                })
                .collect(),
            Some("contact") => raw
                .contact
                .iter()
                .map(|(a, b)| (a.clone(), b.clone(), None, 0))
                .collect(),
            Some("catching") => raw
                .catching
                .iter()
                .map(|a| {
                    let o = off(&|c| c.catching_off.contains(a));
                    (a.clone(), String::new(), None, o)
                })
                .collect(),
            Some(x) => panic!("each {x}"),
        };
        for (k, bs) in raw.bosses.iter().enumerate() {
            match r.each.as_deref() {
                Some("contact") => {
                    for (a, b) in &bs.change.contact {
                        pairs.push((a.clone(), b.clone(), Some(k), 0));
                    }
                }
                Some("catching") => {
                    for a in &bs.change.catching {
                        pairs.push((a.clone(), String::new(), Some(k), 0));
                    }
                }
                _ => {}
            }
        }
        for (a, b, on_by, off_by) in pairs {
            let s = |x: &str| x.replace("$a", &a).replace("$b", &b);
            let v = |xs: &[String]| xs.iter().map(|x| s(x)).collect::<Vec<_>>();
            let o = |x: &Option<String>| x.as_deref().map(s);
            let mut n = r.clone();
            n.id = s(&r.id);
            n.who = v(&r.who);
            n.not_who = v(&r.not_who);
            n.room = v(&r.room);
            n.not_room = v(&r.not_room);
            n.other = v(&r.other);
            n.other_not = v(&r.other_not);
            n.apply = o(&r.apply);
            n.other_apply = o(&r.other_apply);
            n.suppress = o(&r.suppress);
            n.consume = o(&r.consume);
            n.ready_block = o(&r.ready_block);
            n.haunt = o(&r.haunt);
            n.saw = o(&r.saw);
            // 首领加的条目和基础的同名：名字后面接上 $b。
            if on_by.is_some()
                && out
                    .iter()
                    .any(|x: &(RawRow, String, Option<usize>, u64)| x.0.id == n.id)
            {
                n.id = format!("{}_{}", n.id, b);
            }
            out.push((
                n,
                r.id.split('_').next().unwrap_or("").to_string(),
                on_by,
                off_by,
            ));
        }
    }
    out
}

fn load(src: &str) -> Content {
    let raw: Raw = serde_json::from_str(src).expect("dungeon.json");
    let rows_raw = expand(&raw);
    let mut tags: Vec<String> = Vec::new();
    let mut put = |t: &str| {
        if !t.is_empty() && !tags.iter().any(|x| x == t) {
            tags.push(t.to_string());
        }
    };
    for t in raw.attrs.iter().chain(&raw.statuses) {
        put(t);
    }
    for (k, v) in &raw.implies {
        put(k);
        for t in v {
            put(t);
        }
    }
    for k in &raw.kinds {
        for t in k
            .tags
            .iter()
            .chain(&k.want)
            .chain(&k.avoid)
            .chain(k.per.keys())
        {
            put(t);
        }
    }
    for (r, ..) in &rows_raw {
        for t in r
            .who
            .iter()
            .chain(&r.not_who)
            .chain(&r.room)
            .chain(&r.not_room)
            .chain(&r.other)
            .chain(&r.other_not)
        {
            put(t);
        }
    }
    for g in &raw.goods {
        put(&g.attr);
        for t in g.fake_st.keys() {
            put(t);
        }
    }
    for k in &raw.kinds {
        for t in k.start.keys() {
            put(t);
        }
    }
    for t in ["harm", "harm2", "relic", &raw.flee_status] {
        put(t);
    }
    for p in &raw.traits.pairs {
        put(&p.a);
        put(&p.b);
    }
    assert!(tags.len() <= 64, "too many tags {}", tags.len());
    let ix = |t: &str| {
        tags.iter()
            .position(|x| x == t)
            .unwrap_or_else(|| panic!("tag {t}")) as u8
    };
    let mask = |v: &[String]| v.iter().fold(0u64, |m, t| m | 1 << ix(t));
    // 连带：反复展开到不再变。
    let mut close: Vec<u64> = (0..tags.len()).map(|t| 1u64 << t).collect();
    loop {
        let mut changed = false;
        for (k, v) in &raw.implies {
            let a = ix(k) as usize;
            let mut m = close[a];
            for t in v {
                m |= close[ix(t) as usize];
            }
            if m != close[a] {
                close[a] = m;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let attr_mask = mask(&raw.attrs);
    let status_mask = mask(&raw.statuses);
    let at = |s: &str| match s {
        "enter" => At::Enter,
        "meet" => At::Meet,
        "miss" => At::Miss,
        "relic" => At::Relic,
        "exit" => At::Exit,
        "adj" => At::Adj,
        "pass" => At::Pass,
        x => panic!("at {x}"),
    };
    let rows = rows_raw
        .iter()
        .map(|(r, fam, on_by, off_by)| {
            let o = |x: &Option<String>| x.as_deref().map(ix);
            let mentioned = mask(&r.who)
                | mask(&r.room)
                | mask(&r.other)
                | r.apply.as_deref().map_or(0, |t| 1 << ix(t));
            Row {
                id: r.id.clone(),
                family: fam.clone(),
                at: at(&r.at),
                who: mask(&r.who),
                not_who: mask(&r.not_who),
                room: mask(&r.room),
                not_room: mask(&r.not_room),
                other: mask(&r.other),
                other_not: mask(&r.other_not),
                apply: o(&r.apply),
                other_apply: o(&r.other_apply),
                suppress: o(&r.suppress),
                consume: o(&r.consume),
                ready_block: o(&r.ready_block),
                dur: r.dur,
                saw: o(&r.saw),
                take: r.take,
                drop: r.drop,
                mult_x: r.mult_x,
                base: r.base,
                flee: r.flee,
                die: r.die,
                haunt: o(&r.haunt),
                again: r.again,
                lvl_tag: r
                    .room
                    .iter()
                    .map(|t| ix(t))
                    .find(|&t| attr_mask & (1 << t) != 0),
                attrs: {
                    let mut m = 0;
                    for t in 0..tags.len() {
                        if mentioned & (1 << t) != 0 {
                            m |= close[t];
                        }
                    }
                    m & attr_mask
                },
                on_by: *on_by,
                off_by: *off_by,
                home: r.home,
                fear_room: r.fear_room,
                love_room: r.love_room,
            }
        })
        .collect();
    let rt = &raw.traits;
    let kix = |k: &str| raw.kinds.iter().position(|x| x.id == k);
    let traits = Traits {
        per: rt.per,
        pairs: rt
            .pairs
            .iter()
            .map(|p| Pair {
                a: ix(&p.a),
                b: ix(&p.b),
                open: p.open,
                w: raw
                    .kinds
                    .iter()
                    .map(|k| {
                        let get = |t: &str| {
                            [k.id.as_str(), "*"]
                                .iter()
                                .find_map(|j| {
                                    p.w.get(*j)
                                        .and_then(|m| m.get(t))
                                        .or_else(|| rt.w.get(*j).and_then(|m| m.get(t)))
                                })
                                .copied()
                                .unwrap_or(1)
                        };
                        (get(&p.a), get(&p.b))
                    })
                    .collect(),
            })
            .collect(),
        mask: rt
            .pairs
            .iter()
            .fold(0, |m, p| m | 1 << ix(&p.a) | 1 << ix(&p.b)),
        fixed: raw
            .kinds
            .iter()
            .map(|k| rt.fixed.get(&k.id).map_or(0, |v| mask(v)))
            .collect(),
        raid_no: mask(&rt.raid_no),
        fear: rt.like.fear,
        love: rt.like.love,
        like_open: rt.like.open,
        like_attrs: rt.like.attrs.iter().map(|t| ix(t)).collect(),
        skill_chance: rt.skills.chance,
        skills: rt
            .skills
            .list
            .iter()
            .map(|(k, t)| (k.clone(), ix(t)))
            .collect(),
        skill_by_kind: raw
            .kinds
            .iter()
            .map(|k| {
                rt.skills.by_kind.get(&k.id).map_or(vec![], |v| {
                    v.iter()
                        .map(|s| {
                            rt.skills
                                .list
                                .keys()
                                .position(|x| x == s)
                                .unwrap_or_else(|| panic!("skill {s}"))
                        })
                        .collect()
                })
            })
            .collect(),
        looks: rt.look.n.max(1),
        acc: rt.look.acc.iter().map(|a| a.as_deref().map(ix)).collect(),
        female: raw
            .kinds
            .iter()
            .map(|k| rt.look.female.get(&k.id).cloned().unwrap_or_default())
            .collect(),
        names: (rt.name.m.max(1), rt.name.f.max(1), rt.name.sur.max(1)),
        full: rt.name.full,
    };
    let _ = kix;
    let thing = |t: &RawThing| Thing {
        id: t.id.clone(),
        tags: mask(&t.tags),
        slots: t.slots,
        rare: t.rare,
        block: t.block,
        hp: t.hp,
        revive: t.revive,
    };
    Content {
        close: close.clone(),
        attr_mask,
        status_mask,
        start_magic: raw.start_magic,
        start_hand: raw.start_hand.clone(),
        arrive_every: raw.arrive_every,
        max_inside: raw.max_inside,
        refill_every: raw.refill_every,
        pool_size: raw.pool_size,
        ready_at: raw.ready_at,
        slots: raw.slots,
        stack_cap: raw.stack_cap,
        repeat_base_limit: raw.repeat_base_limit,
        grave_at: raw.grave_at,
        end_x: if raw.end_x.0 > 0 {
            raw.end_x
        } else {
            (1, 1, 1)
        },
        variety_bonus: raw.variety_bonus,
        boss_gift_day: raw.boss_gift_day,
        adj_every: raw.adj_every,
        pack_cost: raw.pack_cost,
        pack_each: if raw.pack_each > 0 {
            raw.pack_each
        } else {
            110
        },
        pack_base: raw.pack_base.clone(),
        pack_size: raw.pack_size,
        relic_cost: raw.relic_cost,
        w: raw.grid.cols * 4 - 1,
        h: raw.grid.rows * 4 + 3,
        cols: raw.grid.cols,
        grid_rows: raw.grid.rows,
        entry: raw.grid.entry,
        zone_rows: raw.grid.zone_rows,
        start: raw.grid.start.clone(),
        dig_cost: raw.grid.dig_cost,
        packs: raw
            .packs
            .iter()
            .map(|p| PackDef {
                id: p.id.clone(),
                attrs: mask(&p.attrs),
                cost: p.cost,
                max_rare: p.max_rare.unwrap_or(9),
                last_rare: p.last_rare,
                open: p.open.clone(),
                only: p.only.clone(),
            })
            .collect(),
        rare_w: raw.rare_w,
        window: raw.plateau.window,
        flat: raw.plateau.flat,
        grow: raw.plateau.grow,
        beats: raw.beats.iter().map(|(a, b)| (ix(a), ix(b))).collect(),
        beats_off: raw
            .beats
            .iter()
            .map(|(a, b)| {
                raw.bosses
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| x.change.beats_off.iter().any(|y| &y.0 == a && &y.1 == b))
                    .fold(0u64, |m, (k, _)| m | 1 << k)
            })
            .collect(),
        bosses: raw
            .bosses
            .iter()
            .map(|b| Boss {
                id: b.id.clone(),
                tags: mask(&b.tags),
                hp: b.hp,
                implies: b
                    .change
                    .implies
                    .iter()
                    .map(|(s, t)| (ix(s), close[ix(t) as usize]))
                    .collect(),
                flee_rooms: b.change.flee_rooms,
                again: b.change.again,
                tell: b.change.tell,
                revive: b.change.revive,
                range: b.range.clone(),
                cost: b.cost,
                packs: b.packs.clone(),
            })
            .collect(),
        boss_cap: raw.boss_cap.clone(),
        boss_offer: raw.boss_offer.max(1),
        traits,
        furniture: raw.furniture.iter().map(thing).collect(),
        room_types: raw.room_types.iter().map(thing).collect(),
        passes: raw.passes.iter().map(thing).collect(),
        kinds: raw
            .kinds
            .iter()
            .map(|k| Kind {
                id: k.id.clone(),
                tags: mask(&k.tags),
                want: mask(&k.want),
                avoid: mask(&k.avoid),
                base: k.base,
                per: k.per.iter().map(|(t, w)| (ix(t), *w)).collect(),
                foe: k.foe.as_ref().map(|f| Foe {
                    bounty: f.bounty,
                    start: f.start.iter().map(|(t, n)| (ix(t), *n)).collect(),
                    drop: f.drop.clone(),
                }),
                rare: k.rare,
                start: k.start.iter().map(|(t, n)| (ix(t), *n)).collect(),
            })
            .collect(),
        rows,
        tiers: raw
            .tiers
            .iter()
            .map(|t| Tier {
                need: t.need.clone(),
                cards: t.cards.clone(),
                kinds: t.kinds.clone(),
                open: t.open.clone(),
                packs: t.packs,
            })
            .collect(),
        t_gold: ix("gold"),
        t_laden: ix("laden"),
        t_doubt: ix("doubt"),
        t_relic: ix("relic"),
        t_harm: ix("harm"),
        t_harm2: ix("harm2"),
        t_flee: ix(&raw.flee_status),
        t_resolve: ix("resolve"),
        stamina: raw.stamina,
        flee_rooms: raw.flee_rooms,
        town: {
            let t = &raw.town;
            Town {
                facilities: t.facilities.clone(),
                day_len: t.day_len,
                lives: t.lives,
                grace_days: t.grace_days,
                power: t.power,
                raid_every: t.raid_every,
                dusk_max: t.dusk_max,
                squads: t.squads,
                squad_size: t.squad_size,
                raid_steps: t.raid_steps,
                rumor_x: t.rumor_x,
                gate: t.gate,
                party: t.party,
                party_every: t.party_every.max(1),
                stock_cap: t.stock_cap,
                restock_every: t.restock_every,
                expose_for: t.expose_for,
                heat_w: t.heat_w,
                heat_cap: t.heat_cap,
                counter_from: t.counter_from,
                buyout_x: t.buyout_x,
                fake_x: t.fake_x,
                bribe_x: t.bribe_x,
                bribe_for: t.bribe_for,
                grow: t.grow,
                raid_bounty: t.raid_bounty,
            }
        },
        meta: raw.meta.clone(),
        utils: raw.utils.clone(),
        expand_max: raw.expand_max,
        expand_cost: raw.expand_cost,
        rank_cost: raw.rank_cost,
        reroll: raw.reroll,
        rite_cost: raw.rite_cost,
        rite_share: raw.rite_share,
        feed_cost: raw.feed_cost,
        slot_cost: raw.slot_cost,
        goods: raw
            .goods
            .iter()
            .map(|g| Good {
                id: g.id.clone(),
                attr: ix(&g.attr),
                fake: g.fake.clone(),
                fake_st: g.fake_st.iter().map(|(t, n)| (ix(t), *n)).collect(),
            })
            .collect(),
        counters: raw
            .counters
            .iter()
            .map(|(a, k)| {
                (
                    ix(a),
                    raw.kinds
                        .iter()
                        .position(|x| &x.id == k)
                        .unwrap_or_else(|| panic!("counter {k}")),
                )
            })
            .collect(),
        tags,
    }
}

// ---------- 局面 ----------

/// 一条见闻：某房有没有某个属性。`relic` = 从遗物上读来的。
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct Claim {
    pub room: usize,
    pub tag: u8,
    pub holds: bool,
    pub relic: bool,
    /// 城主夜里在酒馆放的。
    #[serde(default)]
    pub planted: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Card {
    pub id: String,
    pub lv: u32,
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Room {
    /// 房型（房型表下标）和它的等级；没有就是空壳。
    pub rtype: Option<(usize, u32)>,
    /// 摆的家具（家具表下标，等级）。
    pub furn: Vec<(usize, u32)>,
    pub stock: i64,
    /// 暂时失效的属性和到期的拍数。
    pub off: Vec<(u8, u64)>,
    /// 暂时多出来的属性和到期的拍数（着火、闹鬼）。
    pub on: Vec<(u8, u64)>,
    pub relic: Option<(usize, u8)>,
    pub dug: bool,
    /// 挖开的先后，用来起房名。
    pub no: u32,
    /// 扩建加的家具位。
    #[serde(default)]
    pub extra: u32,
    /// 小怪：(家具表下标, 已扣几点, 倒下到哪一拍)。同名的几只合算点数。
    #[serde(default)]
    pub mobs: Vec<(usize, i64, u64)>,
    #[serde(default)]
    pub boss: Option<BossAt>,
    /// 夜里做的仪式：明天一整天多带的属性、压掉的属性（入夜清掉）。
    #[serde(default)]
    pub rite_on: u64,
    #[serde(default)]
    pub rite_off: u64,
}

/// 摆在房里的首领。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct BossAt {
    pub def: usize,
    pub lv: u32,
    /// 已扣几点；扣光倒下到天亮。
    pub dmg: i64,
    pub down: bool,
    /// 能力失效到天亮（魅魔被拆穿）。
    pub quiet: bool,
    /// 魅魔：把见过的甲属性说成乙属性。
    pub tell: Option<(u8, u8)>,
}

impl BossAt {
    pub fn hp(&self) -> i64 {
        content().bosses[self.def].hp + self.lv as i64 - 1
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Adv {
    pub id: u32,
    pub kind: usize,
    pub route: Vec<(i32, i32)>,
    pub pos: usize,
    pub back: bool,
    /// 走过（或正要去）的房间，按先后。
    pub visited: Vec<usize>,
    /// 这一趟进过几次房（含回头），到体力上限就出门。
    #[serde(default)]
    pub steps: u32,
    pub st: Vec<(u8, i64)>,
    /// 有备的属性：进门时传闻里说得多的。
    pub ready: u64,
    pub beliefs: Vec<Claim>,
    pub mem: Vec<Claim>,
    pub base: i64,
    pub mult: i64,
    pub fired: Vec<usize>,
    /// 这趟计在本人身上的反应：(房间、规则、触发次数)。
    #[serde(default)]
    pub reaction_hits: Vec<(usize, usize, u32)>,
    /// 旧存档里已经进门的人没有完整的触发记录，这一趟继续按进门时的规则结算。
    #[serde(default)]
    pub limit_repeat_base: bool,
    pub room: Option<usize>,
    pub gone: bool,
    pub dead: bool,
    pub doubled: bool,
    /// 这一趟被二重身多结算过一遍了。
    #[serde(default)]
    pub echoed: bool,
    /// 在回程：原路最短回到楼梯，上地面离开。
    #[serde(default)]
    pub home: bool,
    /// 讨伐队员。
    #[serde(default)]
    pub raid: bool,
    /// 身上的补给：(补给下标, 是不是掉包货)。
    #[serde(default)]
    pub goods: Vec<(usize, bool)>,
    /// 这一趟拿过宝的房。
    #[serde(default)]
    pub took: Vec<usize>,
    /// 起过“再来一遍”的房（每间房每人一次）。
    #[serde(default)]
    pub agained: Vec<usize>,
    /// 已经完整结算过的房：每人每间房只结算一次（改版甲：不再折返刷分）。
    #[serde(default)]
    pub settled: Vec<usize>,
    /// 讨伐队员被吓退过一次（第二次就逃出去）。
    #[serde(default)]
    pub shaken: bool,
    /// 属于今天第几支小队（叫来的稀客没有）。
    #[serde(default)]
    pub squad: Option<u32>,
    /// 已经记过一次“被吓退或倒下”。
    #[serde(default)]
    pub lost: bool,
    /// 随机身份：名字 (写法 0=名 1=名·姓, 名下标, 姓下标)，名按外观分男女。
    #[serde(default)]
    pub name: (u8, u16, u16),
    #[serde(default)]
    pub female: bool,
    /// 外观 (第几种, 挂件序号)。
    #[serde(default)]
    pub look: (u8, u8),
    /// 性格（标签按位）。
    #[serde(default)]
    pub traits: u64,
    /// 怕的属性、爱的属性。
    #[serde(default)]
    pub fear: Option<u8>,
    #[serde(default)]
    pub love: Option<u8>,
    /// 技能（traits.skills 的序号）。
    #[serde(default)]
    pub skill: Option<u8>,
}

impl Adv {
    /// 根据路线与行进方向取朝向。等待时保持，受惊开始逆行时转身，初进城门时面向第一步。
    fn heading(&self) -> Option<(i32, i32)> {
        let &here = self.route.get(self.pos)?;
        let earlier = self.route[..self.pos]
            .iter()
            .rev()
            .copied()
            .find(|p| *p != here);
        let later = self.route[self.pos + 1..]
            .iter()
            .copied()
            .find(|p| *p != here);
        // 通常的回城路线是新接到队尾的；受惊逃跑则把同一条路线倒着走。
        let (from, to) = if self.back && !self.home {
            (later, earlier)
        } else {
            (earlier, later)
        };
        let (start, end) = from.map(|p| (p, here)).or_else(|| to.map(|p| (here, p)))?;
        Some(((end.0 - start.0).signum(), (end.1 - start.1).signum()))
    }
}

/// 跨局存下来的东西：恶名、买过的设施和门路、解锁的卡。网页另存一份，开新局时传进来。
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Meta {
    pub runs: u32,
    pub infamy: i64,
    pub owned: Vec<String>,
    pub cards: Vec<String>,
    pub best_days: u32,
}

impl Meta {
    pub fn has(&self, id: &str) -> bool {
        self.owned.iter().any(|x| x == id)
    }
    /// 局外解锁：花恶名买一样。
    pub fn buy(&mut self, id: &str) -> Result<(), String> {
        let c = content();
        let (_, k) = c.meta.shop.iter().find(|x| x.0 == id).ok_or("bad")?;
        if self.has(id) {
            return Err("bad".into());
        }
        if self.infamy < *k {
            return Err("poor".into());
        }
        self.infamy -= k;
        self.owned.push(id.into());
        Ok(())
    }
    pub fn shop(&self) -> Value {
        let c = content();
        json!({
            "runs": self.runs, "infamy": self.infamy, "best_days": self.best_days,
            "shop": c.meta.shop.iter().map(|(id, k)| json!({"id": id, "cost": k, "owned": self.has(id)})).collect::<Vec<_>>(),
            "cards_per_run": c.meta.cards_per_run,
            "cards": c.meta.cards.iter().map(|card| json!({"id": card.id, "open": self.cards.contains(&card.id), "requires": card.requires})).collect::<Vec<_>>(),
        })
    }
}

/// 一天里的三段：白天来人；黄昏不再来人，等里面的人走完；夜里时间停住，城主整理。
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Phase {
    Day,
    Dusk,
    Night,
}

/// 一件补给在铁匠铺的库存。
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Shelf {
    pub real: i64,
    pub fake: i64,
    /// 掉包被拆穿，到这一拍前没人买。
    pub exposed: u64,
}

/// 正在打的一波讨伐。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Raid {
    pub attr: Option<u8>,
    pub target: usize,
    pub reached: bool,
    pub earned: i64,
    /// 目标是走遍所有房间并活着离开（设计者 12-09）。
    #[serde(default)]
    pub sweep: bool,
    /// 战报：每个讨伐队员走了哪几间房、触发了什么、怎么收场。
    #[serde(default)]
    pub report: Vec<Value>,
}

/// 一天里的一支小队（设计者 12-09 方向二）：名单按这一局的种子定，一队一队进，相遇只在队内。
#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Squad {
    pub kinds: Vec<usize>,
    pub raid: bool,
    /// 0 等着 1 在里面 2 走完了。
    pub state: u8,
    pub ids: Vec<u32>,
    /// 目标：(房, 属性)，进门时按听到的传闻和队员想要的定；没有就随便逛。
    pub goal: Option<(usize, u8)>,
    pub goal_done: bool,
    /// 全队走过的房。
    pub visited: Vec<usize>,
    /// 被吓退或倒下的人数；过半全队撤。
    pub lost: u32,
    pub retreat: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Log {
    pub at: u64,
    pub key: String,
    pub args: Value,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DayReceipt {
    pub day: u32,
    pub earned: i64,
    pub raid_bounty: i64,
    pub top: Option<VisitReceipt>,
    /// 仅记录本日实际离场；旧档没有整日明细时由日志补足。
    #[serde(default)]
    pub visits: Option<Vec<VisitReceipt>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisitReceipt {
    pub name: (u8, u16, u16),
    pub look: (u8, u8),
    pub kind: String,
    pub raid: bool,
    pub base: i64,
    pub mult: i64,
    #[serde(default)]
    pub end_x: Option<i64>,
    #[serde(default)]
    pub variety_pct: Option<i64>,
    pub total: i64,
    pub bounty: i64,
    pub hits: Vec<ReactionCount>,
    #[serde(default)]
    pub end: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReactionCount {
    pub room: usize,
    pub row: String,
    pub n: u32,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Game {
    pub rng: Rng,
    /// 这局的种子。每样随机都从它派生自己的一串（第几包、第几天、第几号人），
    /// 玩家怎么操作都不会改别处的随机（设计者 12-09：像 roguelike 一样整局固定）。
    #[serde(default)]
    pub seed: u64,
    pub beats: u64,
    pub magic: i64,
    pub earned: i64,
    pub best: i64,
    pub walks: u32,
    pub rooms: Vec<Room>,
    pub advs: Vec<Adv>,
    pub next_id: u32,
    pub pool: Vec<Claim>,
    pub hand: Vec<Card>,
    /// 开着的卡包：三选一。
    pub offer: Vec<Card>,
    pub packs: u32,
    /// 每种包这一局买过几包（各涨各的价）。
    #[serde(default)]
    pub pbought: Vec<u32>,
    /// 开着的三选一出自哪种包（首领三选一 = None）。
    #[serde(default)]
    pub offer_pack: Option<usize>,
    /// 重抽：这一局一共几次（定种子用）、今天几次（定价用）。
    #[serde(default)]
    pub rerolls: (u32, u32),
    /// 今晚做过几次仪式。
    #[serde(default)]
    pub rites: u32,
    /// 今天门口的权重、明天门口的权重（入夜时按当时的传闻定，夜里摆放不改它）。
    #[serde(default)]
    pub day_w: Vec<i32>,
    #[serde(default)]
    pub next_w: Vec<i32>,
    /// 明天讨伐盯的热属性（入夜时定）；今天的讨伐：(属性, 目标房)，天亮按夜里摆好的局面定。
    #[serde(default)]
    pub next_hot: Option<u8>,
    #[serde(default)]
    pub raid_lock: Option<(Option<u8>, usize)>,
    /// 花魔力加的首领名额。
    #[serde(default)]
    pub slots_bought: u32,
    /// 今天的小队（最后一支是讨伐队）。
    #[serde(default)]
    pub squads: Vec<Squad>,
    /// 城主在哪间房（玩家夜里摆）；讨伐队要走到这里再活着出去（设计者 12-09）。
    #[serde(default)]
    pub lord: Option<usize>,
    pub tier: usize,
    /// 今天来过的人用过的名（男女分开）：同一天不重名。
    #[serde(default)]
    pub day_names: Vec<(bool, u16)>,
    /// 新一档的卡还没在包里出现过。
    pub fresh: bool,
    pub relics: u32,
    pub deaths: u32,
    /// 挖过几块地（不算开局的）。
    pub digs: u32,
    /// 这一档里买过几包。
    #[serde(default)]
    pub tier_packs: u32,
    /// 改建过的通道：(小的房号, 大的房号, 通道卡, 等级)。没写的通道默认通着。
    #[serde(default)]
    pub edges: Vec<(usize, usize, usize, u32)>,
    /// 每段时间的收成，看收益有没有放缓。
    pub rates: Vec<i64>,
    pub win_earned: i64,
    /// 开天时玩家所见的预计日收入，日结时用来核对实际收入。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dawn_estimate: Option<i64>,
    /// 从开天开始收集。旧档在半天恢复时没有完整的逐人记录。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_receipt: Option<DayReceipt>,
    /// 升到这一档时 rates 的长度。
    pub tier_win: usize,
    pub seen: Vec<String>,
    pub log: Vec<Log>,
    #[serde(skip)]
    pub fx: Vec<Value>,
    /// 仅在客户端正在推进的这批拍里，记录此人的主动转向。
    #[serde(skip)]
    watched_visitor: Option<u32>,
    /// 铁匠铺每件补给的库存，按补给表的顺序。
    pub shelves: Vec<Shelf>,
    /// 公会告示的热度，按标签下标。
    pub heat: Vec<i64>,
    /// 公会被收买，到这一拍前不贴这个属性的告示。
    pub bribed: Vec<u64>,
    /// 买断、掉包、收买各做过几次（越做越贵）。
    pub deals: (u32, u32, u32),
    /// 已经来过几波讨伐队；扛住几波。
    pub wave_no: u32,
    pub held: u32,
    #[serde(default)]
    pub held_big_raid: bool,
    /// 第几天（0 = 开局前的夜里）；这一天走了几拍；现在是白天、黄昏还是夜里。
    pub day: u32,
    pub day_beat: u64,
    pub phase: Phase,
    /// 夜里放、压过几次传闻（越做越贵）。
    pub rumors: u32,
    /// 没扛住过几次讨伐。
    #[serde(default)]
    pub losses: u32,
    #[serde(default)]
    pub meta: Meta,
    /// 扩建过几次；招揽几级；各卡包升了几阶。
    #[serde(default)]
    pub expands: u32,
    #[serde(default)]
    pub rank: Vec<u32>,
    /// 下一波的名单（冒险者种类），提前一波亮出来。
    pub roster: Vec<usize>,
    pub raid: Option<Raid>,
    pub fail_until: u64,
    /// 收手以后的结算；有了就不再走拍。
    pub over: Option<Value>,
    /// 来人轮转的累计权重（不靠随机时用）。
    #[serde(default)]
    pub arr_acc: Vec<i64>,
    /// 夜里预演明天时才有：记下谁改了局面、谁走了哪条路。
    #[serde(skip)]
    pub shadow: Option<Box<Shadow>>,
    /// 每间房被哪些首领（所在房）罩着；每拍开头、每个命令后重算。
    #[serde(skip)]
    pub cover: Vec<Vec<usize>>,
    /// 等着开的首领三选一（手上还有没选完的包时排队）。
    #[serde(default)]
    pub boss_due: u32,
}

pub struct Persona {
    pub name: (u8, u16, u16),
    pub female: bool,
    pub look: (u8, u8),
    pub traits: u64,
    pub fear: Option<u8>,
    pub love: Option<u8>,
    pub skill: Option<u8>,
}

/// 给网页的身份：名字下标（网页按 locales 的 names 拼）、外观、性格 id、好恶属性、技能 id。
pub fn persona_json(a: &Adv) -> Value {
    let c = content();
    let t = &c.traits;
    let traits: Vec<&str> = (0..c.tags.len())
        .filter(|&k| a.traits & (1 << k) != 0)
        .map(|k| c.tags[k].as_str())
        .collect();
    json!({
        "name": [a.name.0, a.name.1, a.name.2],
        "look": [a.look.0, a.look.1],
        "traits": traits,
        "fear": a.fear.map(|x| c.tags[x as usize].clone()),
        "love": a.love.map(|x| c.tags[x as usize].clone()),
        "skill": a.skill.map(|k| t.skills[k as usize].0.clone()),
    })
}

/// 预演明天的记录。
#[derive(Clone, Debug, Default)]
pub struct Shadow {
    /// 预演开始时的拍数（天亮前），换算成当天第几拍用。
    pub start: u64,
    /// 来人的先后：(id, 当天第几拍, 种类, 讨伐队)。
    pub arrive: Vec<(u32, u64, usize, bool)>,
    /// 改变局面的事：(第几拍, 谁, 房, 标签, 到第几拍, 失效还是多出来)。
    pub marks: Vec<(u64, u32, usize, u8, u64, bool)>,
    /// 谁的经历被前面的人改了（只记第一次）。
    pub changed: BTreeMap<u32, Value>,
    pub paths: BTreeMap<u32, Vec<usize>>,
    /// 预演中实际接续的家具反应：(房、规则、给出状态的槽、用到状态的槽)。
    links: BTreeSet<(usize, usize, usize, usize)>,
    /// 完成一趟时的主动选路和所在房间；回程经过的房不算改道。
    pub exits: Option<BTreeMap<u32, (Vec<usize>, Option<usize>)>>,
    /// 讨伐队走到目标房的那个人（没扛住）。
    pub reached: Option<u32>,
    /// 当天有没有带目标的讨伐。
    pub target: Option<usize>,
    /// 出门时的收成和结局（home / fled / dead）。
    pub ends: BTreeMap<u32, (i64, &'static str)>,
    /// 每人的身份（persona_json）。
    pub who: BTreeMap<u32, Value>,
    /// 每人因为性格、好恶起过的反应：{tag, room, row}。
    pub fired: BTreeMap<u32, Vec<Value>>,
}

/// 试验开关：来人和岔路不靠随机。
fn det() -> bool {
    static D: OnceLock<bool> = OnceLock::new();
    // 设计者 12-09 同意压低相邻两天的波动：默认不靠随机；RAND 环境变量用回随机（调数对照用）。
    *D.get_or_init(|| std::env::var("RAND").is_err())
}

fn cost(c: (i64, i64), n: u32) -> i64 {
    let mut v = c.0;
    for _ in 0..n {
        v = v * c.1 / 100;
    }
    v
}

impl Game {
    pub fn new(seed: u64) -> Game {
        let c = content();
        let mut g = Game {
            rng: Rng::new(seed),
            seed,
            beats: 0,
            magic: c.start_magic,
            earned: 0,
            best: 0,
            walks: 0,
            rooms: vec![Room::default(); c.lots()],
            advs: Vec::new(),
            next_id: 0,
            pool: Vec::new(),
            hand: c
                .start_hand
                .iter()
                .map(|id| Card {
                    id: id.clone(),
                    lv: 1,
                })
                .collect(),
            offer: Vec::new(),
            packs: 0,
            pbought: vec![0; c.packs.len()],
            offer_pack: None,
            rerolls: (0, 0),
            rites: 0,
            day_w: Vec::new(),
            next_w: Vec::new(),
            next_hot: None,
            raid_lock: None,
            slots_bought: 0,
            squads: Vec::new(),
            lord: None,
            tier: 0,
            day_names: Vec::new(),
            fresh: false,
            relics: 0,
            deaths: 0,
            digs: 0,
            tier_packs: 0,
            edges: Vec::new(),
            rates: Vec::new(),
            win_earned: 0,
            dawn_estimate: None,
            day_receipt: None,
            tier_win: 0,
            seen: Vec::new(),
            log: Vec::new(),
            fx: Vec::new(),
            shelves: vec![Shelf::default(); c.goods.len()],
            heat: vec![0; c.tags.len()],
            bribed: vec![0; c.tags.len()],
            deals: (0, 0, 0),
            wave_no: 0,
            held: 0,
            held_big_raid: false,
            day: 0,
            day_beat: 0,
            phase: Phase::Night,
            rumors: 0,
            losses: 0,
            meta: Meta::default(),
            expands: 0,
            rank: vec![0; c.packs.len()],
            roster: Vec::new(),
            raid: None,
            fail_until: 0,
            over: None,
            shadow: None,
            watched_visitor: None,
            cover: Vec::new(),
            boss_due: 0,
            arr_acc: Vec::new(),
        };
        for (k, &(x, y)) in c.start.iter().enumerate() {
            let r = c.lot_of(x, y).unwrap();
            g.rooms[r].dug = true;
            g.rooms[r].no = k as u32 + 1;
        }
        g.climb();
        g.next_w = g.weights();
        g
    }

    fn note(&mut self, key: &str, args: Value) {
        self.log.push(Log {
            at: self.beats,
            key: key.into(),
            args,
        });
        if self.log.len() > 200 {
            self.log.remove(0);
        }
    }

    /// 某样东西（卡、冒险者、功能）解锁了没有。
    pub fn open(&self, key: &str) -> bool {
        content().tiers[..=self.tier].iter().any(|t| {
            t.cards
                .iter()
                .chain(&t.kinds)
                .chain(&t.open)
                .any(|x| x == key)
        })
    }

    fn tier_for_day(&self, day: u32) -> usize {
        self.tier
            .max((day.saturating_sub(1) as usize).min(content().tiers.len() - 1))
    }

    /// 第几天开放第几档。
    fn climb(&mut self) {
        let c = content();
        while self.tier < self.tier_for_day(self.day) {
            // 按天升档：第 d 天是第 d 档（设计者 12-09：不要条件，直接按天提升）。
            let need = c.tiers[self.tier + 1].need.as_deref();
            let met = need.is_none_or(|n| self.seen.iter().any(|x| x == n));
            self.tier += 1;
            self.tier_packs = 0;
            self.tier_win = self.rates.len();
            self.fresh = true;
            let t = &c.tiers[self.tier];
            self.note(
                "tier",
                json!({"tier": self.tier, "cards": t.cards, "kinds": t.kinds, "open": t.open, "need": t.need, "met": met}),
            );
            self.fx
                .push(json!({"tier": self.tier, "need": t.need, "met": met}));
        }
    }

    /// 收益放缓了没有：这一档以来最近几段的收成都没比之前最好的一段高出多少。
    /// 第一档（开局）不用等。
    pub fn flat(&self) -> bool {
        if self.tier == 0 {
            return true;
        }
        self.flat_count() >= content().flat
    }

    /// 这一档以来，连着几段收成没涨。
    pub fn flat_count(&self) -> usize {
        let c = content();
        let r = &self.rates[self.tier_win.min(self.rates.len())..];
        if r.is_empty() {
            return 0;
        }
        let mut n = 0;
        for k in (1..r.len()).rev() {
            let before = r[..k].iter().copied().max().unwrap_or(0);
            if r[k] * 100 <= before * c.grow {
                n += 1;
            } else {
                break;
            }
        }
        n
    }

    fn saw_row(&mut self, r: usize) {
        let id = &content().rows[r].id;
        if !self.seen.iter().any(|x| x == id) {
            self.seen.push(id.clone());
            self.note("rule", json!({"rule": id}));
            self.climb();
        }
    }

    pub fn room_at(&self, x: i32, y: i32) -> Option<usize> {
        let c = content();
        if x < 0 || y < 4 || x % 4 == 3 || (y - 4) % 4 == 3 {
            return None;
        }
        c.lot_of(x / 4, (y - 4) / 4).filter(|&r| self.usable(r))
    }

    pub fn usable(&self, r: usize) -> bool {
        self.rooms.get(r).is_some_and(|x| x.dug)
    }

    /// 往下挖不按档位限制（设计者 12-09：和左右没有区别），每层都开。
    pub fn zone_open(&self, _z: i32) -> bool {
        true
    }

    /// 这块地现在能不能挖：分区开了，挨着挖开的房。
    pub fn can_dig(&self, r: usize) -> bool {
        let c = content();
        r < self.rooms.len()
            && !self.rooms[r].dug
            && self.zone_open(c.zone(r))
            && c.near(r).iter().any(|&n| self.rooms[n].dug)
    }

    pub fn dig_cost(&self) -> i64 {
        cost(content().dig_cost, self.digs)
    }

    pub fn edge(&self, a: usize, b: usize) -> Option<(usize, u32)> {
        let (a, b) = (a.min(b), a.max(b));
        self.edges
            .iter()
            .find(|e| e.0 == a && e.1 == b)
            .map(|e| (e.2, e.3))
    }

    /// 两间房之间走得通（相邻、都挖开、没封死）。
    pub fn open_way(&self, a: usize, b: usize) -> bool {
        self.usable(a)
            && self.usable(b)
            && content().near(a).contains(&b)
            && self
                .edge(a, b)
                .is_none_or(|(p, _)| !content().passes[p].block)
    }

    fn center(r: usize) -> (i32, i32) {
        let (x, y) = content().lot_xy(r);
        (x + 1, y + 1)
    }

    pub fn slots(&self, r: usize) -> usize {
        let c = content();
        self.rooms[r]
            .rtype
            .map_or(c.slots, |(t, lv)| c.room_types[t].slots + lv as usize - 1)
            + self.rooms[r].extra as usize
    }

    /// 房里能放几件财宝：带财的卡按等级算。
    pub fn chests(&self, r: usize) -> i64 {
        let c = content();
        let g = 1u64 << c.t_gold;
        let room = &self.rooms[r];
        let mut n: i64 = room
            .furn
            .iter()
            .filter(|(f, _)| c.furniture[*f].tags & g != 0)
            .map(|&(_, lv)| lv as i64)
            .sum();
        if let Some((t, lv)) = room.rtype {
            if c.room_types[t].tags & g != 0 {
                n += lv as i64;
            }
        }
        n
    }

    /// 房里带某属性的卡里最高的等级（没有算 1）。
    pub fn level(&self, r: usize, t: u8) -> i64 {
        let c = content();
        let room = &self.rooms[r];
        let b = 1u64 << t;
        let f = room
            .furn
            .iter()
            .filter(|(f, _)| c.closure(c.furniture[*f].tags) & b != 0)
            .map(|&(_, lv)| lv);
        let k = room
            .rtype
            .filter(|(t, _)| c.closure(c.room_types[*t].tags) & b != 0)
            .map(|(_, lv)| lv);
        let s = room
            .boss
            .as_ref()
            .filter(|x| !x.down && c.closure(c.bosses[x.def].tags) & b != 0)
            .map(|x| x.lv);
        f.chain(k).chain(s).max().unwrap_or(1) as i64
    }

    /// 房里带某属性、等级最高的那张卡在第几位（房型 = 99）。
    pub fn source_slot(&self, r: usize, t: u8) -> Option<usize> {
        let c = content();
        let room = &self.rooms[r];
        let b = 1u64 << t;
        let f = room
            .furn
            .iter()
            .enumerate()
            .filter(|(_, (f, _))| !self.mob_down(r, *f) && c.closure(c.furniture[*f].tags) & b != 0)
            .map(|(k, &(_, lv))| (lv, k));
        let k = room
            .rtype
            .filter(|(x, _)| c.closure(c.room_types[*x].tags) & b != 0)
            .map(|(_, lv)| (lv, 99));
        let (lv, slot) = f.chain(k).max_by_key(|x| x.0)?;
        let stronger_boss = room.boss.as_ref().is_some_and(|boss| {
            !boss.down && boss.lv > lv && c.closure(c.bosses[boss.def].tags) & b != 0
        });
        (!stronger_boss).then_some(slot)
    }

    /// 房间带的属性（不含连带）。
    fn room_raw(&self, r: usize, extra: u64) -> u64 {
        let c = content();
        let room = &self.rooms[r];
        let mut m = extra;
        for &(f, _) in &room.furn {
            if !self.mob_down(r, f) {
                m |= c.furniture[f].tags;
            }
        }
        if let Some((t, _)) = room.rtype {
            m |= c.room_types[t].tags;
        }
        if let Some(b) = room.boss.as_ref().filter(|b| !b.down) {
            m |= c.bosses[b.def].tags;
        }
        m &= !(1u64 << c.t_gold);
        if room.stock > 0 || extra & (1u64 << c.t_gold) != 0 {
            m |= 1 << c.t_gold;
        }
        for &(t, until) in &room.on {
            if until > self.beats {
                m |= 1u64 << t;
            }
        }
        for &(t, until) in &room.off {
            if until > self.beats {
                m &= !(1u64 << t);
            }
        }
        // 改版甲：同房的敌对属性不再悄悄抵消，两样都在；相克只在带着状态的人进门时起反应。
        (m | room.rite_on) & !room.rite_off
    }

    /// 这间房里某种小怪是不是倒着。
    pub fn mob_down(&self, r: usize, f: usize) -> bool {
        content().furniture[f].hp > 0
            && self.rooms[r]
                .mobs
                .iter()
                .any(|m| m.0 == f && m.2 > self.beats)
    }

    /// 房里某种小怪合起来几点（同名每只按等级加）。
    pub fn mob_hp(&self, r: usize, f: usize) -> i64 {
        let c = content();
        self.rooms[r]
            .furn
            .iter()
            .filter(|x| x.0 == f)
            .map(|x| c.furniture[f].hp + x.1 as i64 - 1)
            .sum()
    }

    /// 压制打在房里带这属性的活小怪身上：扣一点，扣光就倒下。打到了返回 true。
    fn hit_mob(&mut self, i: usize, room: usize, t: u8) -> bool {
        let c = content();
        let Some(f) = self.rooms[room].furn.iter().map(|x| x.0).find(|&f| {
            c.furniture[f].hp > 0 && c.furniture[f].tags & (1 << t) != 0 && !self.mob_down(room, f)
        }) else {
            return self.hit_boss(i, room, t);
        };
        let revive =
            (c.furniture[f].revive as i64 + self.boss_sum(room, |b| b.revive)).max(10) as u64;
        let hp = self.mob_hp(room, f);
        let now = self.beats;
        let mobs = &mut self.rooms[room].mobs;
        mobs.retain(|m| m.0 != f || m.1 > 0);
        let k = match mobs.iter().position(|m| m.0 == f) {
            Some(k) => k,
            None => {
                mobs.push((f, 0, 0));
                mobs.len() - 1
            }
        };
        mobs[k].1 += 1;
        let left = (hp - mobs[k].1).max(0);
        if left == 0 {
            mobs[k] = (f, 0, now + revive);
            self.heat[t as usize] = (self.heat[t as usize] + 1).min(c.town.heat_cap);
            self.mark(i, room, t, now + revive, true);
        }
        let who = self.advs[i].id;
        self.fx.push(
            json!({"mob": c.furniture[f].id, "who": who, "room": room, "left": left, "hp": hp}),
        );
        true
    }

    /// 压制打在房里带这属性的首领身上：扣一点，扣光倒下到天亮。
    fn hit_boss(&mut self, i: usize, room: usize, t: u8) -> bool {
        let c = content();
        let Some(b) = self.rooms[room]
            .boss
            .as_mut()
            .filter(|b| !b.down && c.bosses[b.def].tags & (1 << t) != 0)
        else {
            return false;
        };
        b.dmg += 1;
        let hp = b.hp();
        let left = (hp - b.dmg).max(0);
        let id = c.bosses[b.def].id.clone();
        if left == 0 {
            b.down = true;
            self.heat[t as usize] = (self.heat[t as usize] + 1).min(c.town.heat_cap);
            self.mark(i, room, t, self.beats + 100_000, true);
            self.note(
                "boss_down",
                json!({"boss": id, "room": self.rooms[room].no}),
            );
        }
        let who = self.advs[i].id;
        self.fx
            .push(json!({"boss": id, "who": who, "room": room, "left": left, "hp": hp}));
        true
    }

    /// 从这局的种子派生一串随机数：kind 是哪一类（包、掉卡、首领、名单、人、来人、岔路），n 是第几个。
    pub fn stream(&self, kind: u64, n: u64) -> Rng {
        let mut x = self.seed
            ^ kind.wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ n.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 31)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng::new(x ^ (x >> 29))
    }

    /// 首领摆在 r 时罩住哪些房（含不含本房按范围那句话）。
    pub fn boss_range(&self, r: usize, d: usize) -> Vec<usize> {
        let c = content();
        let rg = &c.bosses[d].range;
        if rg.all {
            return (0..self.rooms.len()).filter(|&x| self.usable(x)).collect();
        }
        let mut out = Vec::new();
        let (cx, cy) = (r as i32 % c.cols, r as i32 / c.cols);
        if rg.cells.is_empty() && !rg.row && rg.steps == 0 && rg.toward == 0 {
            out.push(r);
        }
        for &(dx, dy) in &rg.cells {
            if let Some(x) = c.lot_of(cx + dx, cy + dy).filter(|&x| self.usable(x)) {
                out.push(x);
            }
        }
        if rg.row {
            out.extend(
                (0..self.rooms.len()).filter(|&x| self.usable(x) && x as i32 / c.cols == cy),
            );
        }
        if rg.steps > 0 {
            let mut d = vec![usize::MAX; self.rooms.len()];
            d[r] = 0;
            let mut q = std::collections::VecDeque::from([r]);
            while let Some(a) = q.pop_front() {
                out.push(a);
                if d[a] >= rg.steps {
                    continue;
                }
                for b in c.near(a) {
                    if d[b] == usize::MAX && self.open_way(a, b) {
                        d[b] = d[a] + 1;
                        q.push_back(b);
                    }
                }
            }
        }
        if rg.toward > 0 {
            let d = self.dist_from_entry();
            let mut cur = r;
            for _ in 0..rg.toward {
                let Some(n) = c
                    .near(cur)
                    .into_iter()
                    .filter(|&n| self.open_way(cur, n) && d[n] < d[cur])
                    .min_by_key(|&n| (d[n], n))
                else {
                    break;
                };
                out.push(n);
                cur = n;
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// 重算每间房被哪些首领罩着。
    pub fn recover(&mut self) {
        let mut cover = vec![Vec::new(); self.rooms.len()];
        for b in 0..self.rooms.len() {
            if let Some(x) = &self.rooms[b].boss {
                if self.usable(b) {
                    for r in self.boss_range(b, x.def) {
                        cover[r].push(b);
                    }
                }
            }
        }
        self.cover = cover;
    }

    /// 罩着这间房、能力开着的首领（按首领表下标的位）。
    pub fn live_defs(&self, r: usize) -> u64 {
        let mut m = 0;
        for &b in self.cover.get(r).map_or(&[][..], |v| &v[..]) {
            if let Some(x) = &self.rooms[b].boss {
                if !x.down && !x.quiet {
                    m |= 1 << x.def;
                }
            }
        }
        m
    }

    /// 罩着这间房、能力开着的首领，某个数字格加起来多少。
    fn boss_sum(&self, r: usize, f: impl Fn(&Boss) -> i64) -> i64 {
        let c = content();
        let live = self.live_defs(r);
        (0..c.bosses.len())
            .filter(|&d| live & (1 << d) != 0)
            .map(|d| f(&c.bosses[d]))
            .sum()
    }

    /// 首领摆在 r 占几个名额：按罩住几间房（1–2 间 1 个，3–5 间 2 个，更多 3 个），表里写了就按表。
    pub fn boss_cost(&self, r: usize, d: usize) -> usize {
        let b = &content().bosses[d];
        if b.cost > 0 {
            return b.cost;
        }
        match self.boss_range(r, d).len() {
            0..=2 => 1,
            3..=5 => 2,
            _ => 3,
        }
    }

    /// 现在的首领名额。
    pub fn boss_cap(&self) -> usize {
        content()
            .boss_cap
            .iter()
            .filter(|x| x.0 <= self.tier)
            .map(|x| x.1)
            .max()
            .unwrap_or(0)
            + self.slots_bought as usize
    }

    /// 花魔力多一个首领名额的价钱。
    pub fn slot_cost(&self) -> i64 {
        cost(content().slot_cost, self.slots_bought)
    }

    /// 夜里多买一个首领名额。
    pub fn buy_slot(&mut self) -> Result<(), String> {
        if self.phase != Phase::Night {
            return Err("bad".into());
        }
        let k = self.slot_cost();
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.slots_bought += 1;
        Ok(())
    }

    /// 喂首领升一级的价钱。
    pub fn feed_cost(&self, r: usize) -> Option<i64> {
        let b = self.rooms.get(r)?.boss.as_ref()?;
        Some(cost(content().feed_cost, b.lv.saturating_sub(1)))
    }

    /// 夜里喂首领：升一级（生命多一点）。
    pub fn feed(&mut self, r: usize) -> Result<(), String> {
        let Some(k) = self.feed_cost(r).filter(|_| self.phase == Phase::Night) else {
            return Err("bad".into());
        };
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        if let Some(b) = self.rooms[r].boss.as_mut() {
            b.lv += 1;
        }
        Ok(())
    }

    /// 今晚下一次仪式的价钱：起价按天涨，且不低于今天实收的几成；当晚每做一次翻倍。
    pub fn rite_cost(&self) -> i64 {
        let c = content();
        let (a, each, daily) = c.rite_cost;
        let got = self
            .day_receipt
            .as_ref()
            .filter(|_| self.phase == Phase::Night)
            .map_or(0, |r| r.earned);
        let base = cost((a, daily), self.day.saturating_sub(1)).max(got * c.rite_share / 100);
        cost((base, each), self.rites)
    }

    /// 夜里做仪式：这间房明天一整天多带一个属性（on）或压掉一个属性。只能用已解锁的属性。
    pub fn rite(&mut self, r: usize, attr: u8, on: bool) -> Result<(), String> {
        let c = content();
        if self.phase != Phase::Night
            || !self.usable(r)
            || c.attr_mask & (1 << attr) == 0
            || self.open_attrs() & (1 << attr) == 0
        {
            return Err("bad".into());
        }
        let bit = 1u64 << attr;
        let room = &self.rooms[r];
        if (on && room.rite_on & bit != 0) || (!on && room.rite_off & bit != 0) {
            return Err("bad".into());
        }
        let k = self.rite_cost();
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.rites += 1;
        let room = &mut self.rooms[r];
        if on {
            room.rite_on |= bit;
            room.rite_off &= !bit;
        } else {
            room.rite_off |= bit;
            room.rite_on &= !bit;
        }
        self.note(
            "rite",
            json!({"room": self.rooms[r].no, "attr": c.name(attr), "on": on}),
        );
        Ok(())
    }

    /// 已用的名额（skip = 不算这间房的首领）。
    pub fn boss_used(&self, skip: Option<usize>) -> usize {
        (0..self.rooms.len())
            .filter(|&r| Some(r) != skip)
            .filter_map(|r| {
                self.rooms[r]
                    .boss
                    .as_ref()
                    .map(|x| self.boss_cost(r, x.def))
            })
            .sum()
    }

    /// 某人在某房里的标签：首领可以让一种状态也算另一种（只走一步）。
    pub fn adv_mask_at(&self, i: usize, r: usize) -> u64 {
        let c = content();
        let mut m = self.adv_mask(i);
        let live = self.live_defs(r);
        if live != 0 {
            let base = m;
            for d in 0..c.bosses.len() {
                if live & (1 << d) != 0 {
                    for &(st, add) in &c.bosses[d].implies {
                        if base & (1 << st) != 0 {
                            m |= add;
                        }
                    }
                }
            }
        }
        m
    }

    /// 这一行在这间房开着没有（首领加的、去掉的）。
    fn row_on(&self, row: &Row, r: usize) -> bool {
        if row.on_by.is_none() && row.off_by == 0 {
            return true;
        }
        let live = self.live_defs(r);
        row.on_by.is_none_or(|b| live & (1 << b) != 0) && row.off_by & live == 0
    }

    pub fn room_mask(&self, r: usize) -> u64 {
        content().closure(self.room_raw(r, 0))
    }

    pub fn adv_mask(&self, i: usize) -> u64 {
        let c = content();
        let a = &self.advs[i];
        let mut m = c.kinds[a.kind].tags | a.traits;
        // 重伤：伤害类状态有两种以上，层数加起来够数。
        let (mut kinds, mut layers) = (0, 0);
        for &(t, n) in &a.st {
            if n > 0 {
                m |= 1 << t;
                if c.close[t as usize] & (1 << c.t_harm) != 0 {
                    kinds += 1;
                    layers += n;
                }
            }
        }
        if kinds >= 2 && layers >= c.grave_at {
            m |= 1 << c.t_harm2;
        }
        c.closure(m)
    }

    fn layers(&self, i: usize, t: u8) -> i64 {
        self.advs[i].st.iter().find(|s| s.0 == t).map_or(0, |s| s.1)
    }

    /// 施加状态：成功叠一层加一点倍率，叠到上限后不再加。
    fn apply(&mut self, i: usize, t: u8, cap: i64) {
        let c = content();
        let flee = c.flee_rooms
            + self.advs[i]
                .room
                .map_or(0, |r| self.boss_sum(r, |b| b.flee_rooms).clamp(-2, 2));
        let a = &mut self.advs[i];
        if let Some(s) = a.st.iter_mut().find(|s| s.0 == t) {
            if s.1 < cap {
                s.1 += 1;
                a.mult += 1;
            }
        } else if t == c.t_flee {
            // 吓坏：顺着来路退几间房，退到门外就离开。
            a.st.push((t, flee.max(1)));
        } else {
            a.st.push((t, 1));
        }
        if t == c.t_flee {
            a.back = true;
        }
    }

    /// 门口来人的权重：各种人的底数，加上门口传闻里每条“某房有某属性”的加减；
    /// 公会贴了告示，克制那个属性的人按热度多来。
    pub fn weights(&self) -> Vec<i32> {
        let c = content();
        c.kinds
            .iter()
            .enumerate()
            .map(|(k, kind)| {
                if kind.foe.is_some() {
                    return 0;
                }
                let mut w = 0;
                if self.open(&kind.id) {
                    w = kind.base;
                    for &(t, p) in &kind.per {
                        w += p * self
                            .pool
                            .iter()
                            .filter(|x| x.tag == t && x.holds && !x.relic)
                            .count() as i32;
                    }
                }
                if k == 0 {
                    w.max(1)
                } else {
                    w.max(0)
                }
            })
            .collect()
    }

    /// 酒馆里说得多的属性：传闻条数够数，且占酒馆传闻的四分之一。
    pub fn talked(&self, t: u8) -> bool {
        let c = content();
        if c.attr_mask & (1 << t) == 0 || t == c.t_gold {
            return false;
        }
        let n = self
            .pool
            .iter()
            .filter(|x| x.tag == t && x.holds && !x.relic)
            .count();
        n >= c.ready_at && n * 4 >= self.pool.len()
    }

    /// 地面设施一直在，照常帮冒险者（设计者 12-09）。
    pub fn facility_open(&self, id: &str) -> bool {
        content().town.facilities.iter().any(|f| f.0 == id)
    }

    /// 玩家在设施里的操作：不在局外商店里的设施（如酒馆）首局就能用，其余要局外解锁。
    pub fn op_open(&self, id: &str) -> bool {
        self.facility_open(id)
            && (!content().meta.shop.iter().any(|x| x.0 == id) || self.meta.has(id))
    }

    /// 这张卡局外解锁了没有（不在局外表里的卡一直算解锁）。
    pub fn card_unlocked(&self, id: &str) -> bool {
        !content().meta.cards.iter().any(|x| x.id == id) || self.meta.cards.iter().any(|x| x == id)
    }

    /// 公会贴着这个属性的告示。
    pub fn notice(&self, t: u8) -> bool {
        // 克制者一直会来；买了公会只多一个“收买”。
        self.talked(t) && self.bribed[t as usize] <= self.beats
    }

    /// 铁匠铺进不进这件货。
    pub fn stocked(&self, g: usize) -> bool {
        self.facility_open("smithy") && self.talked(content().goods[g].attr)
    }

    /// 这件货现在买得到。
    fn on_sale(&self, g: usize) -> bool {
        let s = &self.shelves[g];
        s.real + s.fake > 0 && s.exposed <= self.beats
    }

    /// 买一件：先卖架上的掉包货。
    fn buy_good(&mut self, i: usize, g: usize) {
        let c = content();
        let good = &c.goods[g];
        let s = &mut self.shelves[g];
        let fake = s.fake > 0;
        if fake {
            s.fake -= 1;
        } else {
            s.real -= 1;
        }
        let a = &mut self.advs[i];
        a.goods.push((g, fake));
        if fake {
            for &(t, n) in &good.fake_st {
                if let Some(x) = a.st.iter_mut().find(|x| x.0 == t) {
                    x.1 += n;
                } else {
                    a.st.push((t, n));
                }
            }
        } else {
            a.ready |= 1 << good.attr;
        }
        let id = a.id;
        self.fx
            .push(json!({"bought": id, "good": good.id, "fake": fake}));
    }

    /// 主流派：热度最高的告示；没有告示就是场上卡最多的属性。
    pub fn main_attr(&self) -> Option<u8> {
        self.hot_attr().or_else(|| self.card_attr())
    }

    /// 公会告示上最热的属性。
    fn hot_attr(&self) -> Option<u8> {
        let c = content();
        (0..c.tags.len() as u8)
            .filter(|&t| self.notice(t) && self.heat[t as usize] > 0)
            .max_by_key(|&t| (self.heat[t as usize], t))
    }

    /// 地城里卡最多的属性。
    fn card_attr(&self) -> Option<u8> {
        let c = content();
        (0..c.tags.len() as u8)
            .filter(|&t| c.attr_mask & (1 << t) != 0 && t != c.t_gold)
            .map(|t| (self.cards_with(None, t), t))
            .filter(|x| x.0 > 0)
            .max()
            .map(|x| x.1)
    }

    /// 带某属性的卡有几张（r = None 是全城）。
    pub fn cards_with(&self, r: Option<usize>, t: u8) -> usize {
        let c = content();
        let b = 1u64 << t;
        let one = |room: &Room| {
            room.furn
                .iter()
                .filter(|(f, _)| c.closure(c.furniture[*f].tags) & b != 0)
                .count()
                + usize::from(
                    room.rtype
                        .is_some_and(|(x, _)| c.closure(c.room_types[x].tags) & b != 0),
                )
        };
        match r {
            Some(r) => one(&self.rooms[r]),
            None => self.rooms.iter().filter(|x| x.dug).map(one).sum(),
        }
    }

    /// 讨伐队的目标房：主流派属性的卡最多的房；一样多取深的。没有就取最深的房。
    pub fn raid_target(&self, attr: Option<u8>) -> usize {
        let c = content();
        let dist = self.dist_from_entry();
        // 有活着的首领：去点数最多的首领房（一样多取深的）。
        if let Some(r) = (0..self.rooms.len())
            .filter(|&r| self.usable(r) && dist[r] < usize::MAX)
            .filter_map(|r| {
                self.rooms[r]
                    .boss
                    .as_ref()
                    .filter(|b| !b.down)
                    .map(|b| (b.hp() - b.dmg, c.depth(r), r))
            })
            .max()
        {
            return r.2;
        }
        (0..self.rooms.len())
            .filter(|&r| self.usable(r) && dist[r] < usize::MAX)
            .max_by_key(|&r| {
                (
                    attr.map_or(0, |t| self.cards_with(Some(r), t)),
                    dist[r],
                    c.depth(r),
                    r,
                )
            })
            .unwrap_or(c.entry_lot())
    }

    /// 从入口房走过去要几间（走不到 = MAX）。
    pub fn dist_from_entry(&self) -> Vec<usize> {
        let c = content();
        let mut d = vec![usize::MAX; self.rooms.len()];
        let e = c.entry_lot();
        if !self.usable(e) {
            return d;
        }
        d[e] = 0;
        let mut q = std::collections::VecDeque::from([e]);
        while let Some(r) = q.pop_front() {
            for n in c.near(r) {
                if d[n] == usize::MAX && self.open_way(r, n) {
                    d[n] = d[r] + 1;
                    q.push_back(n);
                }
            }
        }
        d
    }

    /// 从 a 走到 b 的房间序列（不含 a）；走不到 = None。
    pub fn path(&self, a: usize, b: usize) -> Option<Vec<usize>> {
        let c = content();
        let mut prev = vec![usize::MAX; self.rooms.len()];
        prev[a] = a;
        let mut q = std::collections::VecDeque::from([a]);
        while let Some(r) = q.pop_front() {
            if r == b {
                break;
            }
            for n in c.near(r) {
                if prev[n] == usize::MAX && self.open_way(r, n) {
                    prev[n] = r;
                    q.push_back(n);
                }
            }
        }
        if prev[b] == usize::MAX {
            return None;
        }
        let mut v = vec![b];
        let mut r = b;
        while prev[r] != a {
            r = prev[r];
            v.push(r);
        }
        if a == b {
            return Some(vec![]);
        }
        v.reverse();
        Some(v)
    }

    fn spawn(&mut self, kind: usize, raid: bool) {
        let c = content();
        let mut beliefs: Vec<Claim> = Vec::new();
        let mut doubt = false;
        for cl in &self.pool {
            if cl.tag == c.t_relic {
                doubt = true;
                continue;
            }
            beliefs.retain(|b| !(b.room == cl.room && b.tag == cl.tag));
            beliefs.push(*cl);
        }
        let id = self.next_id;
        self.next_id += 1;
        let p = self.persona(id, kind, raid);
        // 轻信的人不因遗物传闻多疑；性格里抽到多疑的开局就多疑。
        if p.traits & (1 << c.tag("credulous")) != 0 {
            doubt = false;
        }
        if p.traits & (1 << c.t_doubt) != 0 {
            doubt = true;
        }
        let mut st = Vec::new();
        if doubt {
            st.push((c.t_doubt, 1));
        }
        st.extend(c.kinds[kind].start.iter().copied());
        if let Some(f) = &c.kinds[kind].foe {
            st.extend(f.start.iter().copied());
        }
        // 从地面左边走到楼梯，下楼进入口房。
        let sx = c.stairs_x();
        let mut route: Vec<(i32, i32)> = (sx - c.town.gate..=sx).map(|x| (x, 1)).collect();
        route.extend((2..=5).map(|y| (sx, y)));
        self.advs.push(Adv {
            id,
            kind,
            route,
            pos: 0,
            back: false,
            visited: vec![c.entry_lot()],
            steps: 0,
            st,
            ready: 0,
            beliefs,
            mem: Vec::new(),
            base: 0,
            mult: 1,
            fired: Vec::new(),
            reaction_hits: Vec::new(),
            limit_repeat_base: true,
            room: None,
            gone: false,
            dead: false,
            doubled: false,
            echoed: false,
            home: false,
            raid,
            goods: Vec::new(),
            took: Vec::new(),
            agained: Vec::new(),
            settled: Vec::new(),
            shaken: false,
            squad: None,
            lost: false,
            name: p.name,
            female: p.female,
            look: p.look,
            traits: p.traits,
            fear: p.fear,
            love: p.love,
            skill: p.skill,
        });
        let i = self.advs.len() - 1;
        if let Some(k) = p.skill {
            self.advs[i].ready |= 1 << c.traits.skills[k as usize].1;
        }
        self.day_names.push((p.female, p.name.1));
        let at = self.day_beat;
        let pj = persona_json(&self.advs[i]);
        if let Some(sh) = self.shadow.as_mut() {
            sh.arrive.push((id, at, kind, raid));
            sh.who.insert(id, pj);
        }
        // 进门前去铁匠铺。平常的人买一件（热度最高的那种）。
        // 讨伐队看酒馆传闻：传得多的属性先买对口补给，钱够几件买几件，每种一件；架上没货就买不到。
        let mut sale: Vec<usize> = (0..c.goods.len()).filter(|&g| self.on_sale(g)).collect();
        if raid {
            let heard = |t: u8| {
                self.advs[i]
                    .beliefs
                    .iter()
                    .filter(|b| b.holds && !b.relic && b.tag == t)
                    .count()
            };
            sale.retain(|&g| heard(c.goods[g].attr) > 0);
            sale.sort_by_key(|&g| std::cmp::Reverse((heard(c.goods[g].attr), g)));
            sale.truncate(Self::raid_kit(self.day) as usize);
        } else {
            sale.sort_by_key(|&g| std::cmp::Reverse((self.heat[c.goods[g].attr as usize], g)));
            sale.truncate(1);
        }
        let bought = sale.len() as i64;
        for g in sale {
            self.buy_good(i, g);
        }
        // 讨伐队还自带补给（改版甲：大讨伐带补给、精英讨伐双克制）：
        // 架上买不够的，按听来的传闻从多到少自己补上对口的属性。
        if raid {
            let mut left = Self::raid_kit(self.day) - bought;
            let mut heard: Vec<(usize, u8)> = (0..c.tags.len() as u8)
                .filter(|&t| c.attr_mask & (1 << t) != 0 && t != c.t_gold)
                .map(|t| {
                    let n = self.advs[i]
                        .beliefs
                        .iter()
                        .filter(|b| b.holds && !b.relic && b.tag == t)
                        .count();
                    (n, t)
                })
                .filter(|x| x.0 > 0)
                .collect();
            heard.sort_by_key(|x| std::cmp::Reverse(*x));
            for (_, t) in heard {
                if left <= 0 {
                    break;
                }
                if self.advs[i].ready & (1 << t) == 0 {
                    self.advs[i].ready |= 1 << t;
                    left -= 1;
                }
            }
        }
        let who = persona_json(&self.advs[i]);
        self.note(
            "arrive",
            json!({"kind": c.kinds[kind].id, "id": id, "raid": raid, "name": who["name"]}),
        );
    }

    /// 抽随机身份：性格 → 好恶 → 技能 → 外观 → 名字。用局面随机数派生的一串，不动局面的随机数，
    /// 预演和第二天真来的人一样。
    fn persona(&self, id: u32, kind: usize, raid: bool) -> Persona {
        let c = content();
        let t = &c.traits;
        let mut r = self.stream(5, id as u64);
        let ktags = c.kinds[kind].tags | t.fixed[kind];
        let mut traits = t.fixed[kind];
        let mut pairs: Vec<usize> = (0..t.pairs.len())
            .filter(|&k| {
                let p = &t.pairs[k];
                p.open <= self.tier && ktags & (1 << p.a | 1 << p.b) == 0
            })
            .collect();
        r.shuffle(&mut pairs);
        for &k in pairs.iter().take(t.per) {
            let p = &t.pairs[k];
            let (mut wa, mut wb) = p.w[kind];
            if raid {
                if t.raid_no & (1 << p.a) != 0 {
                    wa = 0;
                }
                if t.raid_no & (1 << p.b) != 0 {
                    wb = 0;
                }
            }
            let side = match r.pick_weighted(&[wa.max(0), wb.max(0)]) {
                Some(0) => p.a,
                Some(_) => p.b,
                None => continue,
            };
            traits |= 1 << side;
        }
        let (mut fear, mut love) = (None, None);
        if self.tier >= t.like_open {
            let open = self.open_attrs();
            let kd = &c.kinds[kind];
            let roll = r.below(100);
            let pick = |r: &mut Rng, bad: u64| {
                let v: Vec<u8> = t
                    .like_attrs
                    .iter()
                    .copied()
                    .filter(|&a| open & (1 << a) != 0 && bad & (1 << a) == 0)
                    .collect();
                r.pick(&v).copied()
            };
            if roll < t.fear {
                fear = pick(&mut r, kd.want | kd.tags);
            } else if roll < t.fear + t.love {
                love = pick(&mut r, kd.avoid);
            }
        }
        let mut skill = None;
        let pool = &t.skill_by_kind[kind];
        if !pool.is_empty() && r.below(100) < t.skill_chance {
            let k = pool[r.below(pool.len() as u32) as usize];
            if fear != Some(t.skills[k].1) {
                skill = Some(k as u8);
            }
        }
        let n = r.below(t.looks) as u8;
        let acc = t
            .acc
            .iter()
            .position(|a| a.is_some_and(|a| traits & (1 << a) != 0))
            .unwrap_or(0) as u8;
        let female = t
            .female
            .get(kind)
            .and_then(|v| v.get(n as usize))
            .copied()
            .unwrap_or(false);
        let total = if female { t.names.1 } else { t.names.0 };
        let mut given = r.below(total as u32) as u16;
        for _ in 0..total {
            if !self.day_names.contains(&(female, given)) {
                break;
            }
            given = (given + 1) % total;
        }
        let form = u8::from(r.below(100) < t.full);
        let sur = r.below(t.names.2 as u32) as u16;
        Persona {
            name: (form, given, sur),
            female,
            look: (n, acc),
            traits,
            fear,
            love,
            skill,
        }
    }

    #[allow(dead_code)]
    fn arrive(&mut self) {
        // 今天来谁按昨晚定下的权重（传闻隔夜生效，夜里摆放不改明天来谁）。
        let w = if self.day_w.is_empty() {
            self.weights()
        } else {
            self.day_w.clone()
        };
        if det() {
            // 不靠随机：按权重轮流来（平滑加权轮转），权重大的来得多。
            self.arr_acc.resize(w.len(), 0);
            let sum: i64 = w.iter().map(|&x| x as i64).sum();
            if sum <= 0 {
                return;
            }
            for (a, &x) in self.arr_acc.iter_mut().zip(&w) {
                *a += x as i64;
            }
            let k = (0..w.len())
                .filter(|&k| w[k] > 0)
                .max_by_key(|&k| (self.arr_acc[k], std::cmp::Reverse(k)))
                .unwrap();
            self.arr_acc[k] -= sum;
            self.spawn(k, false);
            return;
        }
        if let Some(kind) = self.stream(6, self.beats).pick_weighted(&w) {
            self.spawn(kind, false);
        }
    }

    /// 掉头回地面：从脚下一格走最短的路回入口房，上楼，走回地面左边。
    fn go_home(&mut self, i: usize) {
        let c = content();
        let hw = c.tag("homeward");
        let a = &mut self.advs[i];
        a.home = true;
        a.back = false;
        // 回程：身上挂“回程”，不再拿财宝（行表里按它挡）。
        if !a.st.iter().any(|s| s.0 == hw) {
            a.st.push((hw, 1));
        }
        a.route.truncate(a.pos + 1);
        let here = a
            .room
            .or(a.visited.last().copied())
            .unwrap_or(c.entry_lot());
        let mut rooms = self.path(here, c.entry_lot()).unwrap_or_default();
        rooms.insert(0, here);
        let sx = c.stairs_x();
        let mut pts: Vec<(i32, i32)> = rooms.iter().map(|&r| Game::center(r)).collect();
        pts.push((sx, 1));
        pts.push((sx - c.town.gate, 1));
        let a = &mut self.advs[i];
        for (x1, y1) in pts {
            let (mut x, mut y) = *a.route.last().unwrap();
            while (x, y) != (x1, y1) {
                // 先横后竖，走在走廊上。
                if y >= 4 && x != x1 && (y - 4) % 4 != 1 {
                    y += (5 + (y - 4) / 4 * 4 - y).signum();
                } else if x != x1 {
                    x += (x1 - x).signum();
                } else {
                    y += (y1 - y).signum();
                }
                a.route.push((x, y));
            }
        }
    }

    /// 这一趟走过几间不同的房。
    pub fn distinct(&self, i: usize) -> usize {
        let v = &self.advs[i].visited;
        v.iter()
            .enumerate()
            .filter(|(k, r)| !v[..*k].contains(r))
            .count()
            .max(1)
    }

    /// 下一间去哪：挨着的、还没去过的房，按看法打分（想要的 +2，怕的 −3，往下走 +1），
    /// 分最高的里随机。返回候选（同分最高的几间）。讨伐队只走去目标房的最短路。
    pub fn choices(&self, i: usize) -> Vec<usize> {
        let c = content();
        let a = &self.advs[i];
        let Some(&cur) = a.visited.last() else {
            return vec![];
        };
        // 小队同时进门，各走各的（设计者 12-09）：目标只是往那边拉一把，性格和格子照常起作用。
        let pull: Option<Vec<usize>> = a.squad.map(|s| s as usize).and_then(|s| {
            let sq = &self.squads[s];
            if a.raid && self.raid.as_ref().is_some_and(|x| x.sweep) {
                // 讨伐队：往最深的那间房靠。
                let t = self.raid.as_ref().unwrap().target;
                let _ = sq;
                (t < self.rooms.len() && !a.visited.contains(&t)).then(|| vec![t])
            } else {
                sq.goal
                    .filter(|g| !a.visited.contains(&g.0))
                    .map(|g| vec![g.0])
            }
        });
        let toward = |n: usize| -> bool {
            pull.as_ref().is_some_and(|ts| {
                ts.iter().any(|&t| {
                    t == n || self.path(n, t).map(|p| p.len()) < self.path(cur, t).map(|p| p.len())
                })
            })
        };
        // 讨伐队可以穿过走过的房；没有路就回。
        if a.raid && self.raid.as_ref().is_some_and(|x| x.sweep) {
            let Some(ts) = pull.as_ref() else {
                return vec![];
            };
            let k = &c.kinds[a.kind];
            let cand: Vec<(usize, i32)> = c
                .near(cur)
                .into_iter()
                .filter(|&n| self.open_way(cur, n) && self.usable(n) && toward(n))
                .map(|n| {
                    let mut s = 0;
                    for cl in a.beliefs.iter().filter(|cl| cl.room == n && cl.holds) {
                        if k.avoid & (1 << cl.tag) != 0 && a.ready & (1 << cl.tag) == 0 {
                            s -= 3;
                        }
                    }
                    (n, s + i32::from(ts.contains(&n)))
                })
                .collect();
            let best = cand.iter().map(|x| x.1).max();
            return cand
                .into_iter()
                .filter(|x| Some(x.1) == best)
                .map(|x| x.0)
                .collect();
        }
        if a.raid && self.raid.as_ref().is_some_and(|x| x.target != usize::MAX) {
            let Some(raid) = &self.raid else {
                return vec![];
            };
            if raid.reached || cur == raid.target {
                return vec![];
            }
            return self
                .path(cur, raid.target)
                .and_then(|p| p.first().copied())
                .into_iter()
                .collect();
        }
        let k = &c.kinds[a.kind];
        let want = k.want | a.love.map_or(0, |t| 1 << t);
        // 好奇：不看传闻，先进没听说过的房。
        let curious = a.traits & (1 << c.tag("curious")) != 0;
        let score = |room: usize| -> i32 {
            let mut s = i32::from(c.depth(room) > c.depth(cur)) + 2 * i32::from(toward(room));
            if curious {
                return s + i32::from(!a.beliefs.iter().any(|cl| cl.room == room));
            }
            for cl in a.beliefs.iter().filter(|cl| cl.room == room && cl.holds) {
                if want & (1 << cl.tag) != 0 {
                    s += 2;
                }
                if k.avoid & (1 << cl.tag) != 0 && a.ready & (1 << cl.tag) == 0 {
                    s -= 3;
                }
            }
            s
        };
        let cand: Vec<(usize, i32)> = c
            .near(cur)
            .into_iter()
            .filter(|&n| self.open_way(cur, n) && !a.visited.contains(&n))
            .map(|n| (n, score(n)))
            .collect();
        let best = cand.iter().map(|x| x.1).max();
        cand.into_iter()
            .filter(|x| Some(x.1) == best)
            .map(|x| x.0)
            .collect()
    }

    fn fire(&mut self, r: usize, i: usize, q: Option<usize>, room: usize) -> Option<usize> {
        let c = content();
        let row = &c.rows[r];
        let source = row.lvl_tag.or_else(|| {
            if row.fear_room {
                self.advs[i].fear
            } else if row.love_room {
                self.advs[i].love
            } else if row.room.count_ones() == 1 {
                Some(row.room.trailing_zeros() as u8)
            } else {
                None
            }
        });
        // 通道和碰面也会在房间边触发；不把它们的功劳算给房内同属性家具。
        let slot = source
            .filter(|_| row.at == At::Enter)
            .and_then(|t| self.source_slot(room, t));
        let tgt = q.unwrap_or(i);
        if tgt != i {
            let (by, me) = (self.advs[i].id, self.advs[tgt].id);
            let who = c.kinds[self.advs[i].kind].id.clone();
            self.touched(
                me,
                by,
                json!({"key": "met", "args": {"who": who, "row": row.id, "room": room}}),
            );
        }
        let hits = &mut self.advs[tgt].reaction_hits;
        let count = if let Some(entry) = hits
            .iter_mut()
            .find(|(at, rule, _)| *at == room && *rule == r)
        {
            entry.2 += 1;
            entry.2
        } else {
            hits.push((room, r, 1));
            1
        };
        let lv = row.lvl_tag.map_or(1, |t| self.level(room, t));
        let cap = c.stack_cap + lv - 1;
        // 乘倍率的行每人只起一次；吓跑、倒下的倍率改到出门时按结局算。
        if row.mult_x > 0 && !row.flee && !row.die && !self.advs[tgt].doubled {
            self.advs[tgt].mult *= row.mult_x;
            self.advs[tgt].doubled = true;
        }
        // 逐行只记卡牌等级对应的底数，花样加成整趟只算一次。
        let base_gain = if self.advs[tgt].limit_repeat_base && count > c.repeat_base_limit {
            0
        } else {
            row.base * lv
        };
        self.advs[tgt].base += base_gain;
        if let Some(t) = row.consume {
            let a = &mut self.advs[i];
            a.st.retain(|s| c.close[s.0 as usize] & (1 << t) == 0);
        }
        if let Some(t) = row.apply {
            self.apply(i, t, cap);
        }
        if let (Some(q), Some(t)) = (q, row.other_apply) {
            self.apply(q, t, cap);
        }
        if row.take {
            self.advs[i].took.push(room);
            // 一次拿走的件数 = 宝箱等级，每件一层负重。
            let n = self.rooms[room].stock.min(lv).max(1);
            self.rooms[room].stock -= n;
            let lt = c.t_laden;
            let a = &mut self.advs[i];
            if let Some(s) = a.st.iter_mut().find(|s| s.0 == lt) {
                s.1 += n;
            } else {
                a.st.push((lt, n));
            }
        }
        if row.drop {
            // 失手只掉一件，每次加一点倍率。
            self.advs[i].mult += 1;
            self.rooms[room].stock += 1;
            let lt = c.t_laden;
            let a = &mut self.advs[i];
            if let Some(s) = a.st.iter_mut().find(|s| s.0 == lt) {
                s.1 -= 1;
            }
            a.st.retain(|s| s.0 != lt || s.1 > 0);
        }
        if row.flee {
            self.advs[i].back = true;
        }
        if row.home && !self.advs[i].dead {
            self.go_home(i);
        }
        if let Some(t) = row.suppress.filter(|&t| !self.hit_mob(i, room, t)) {
            let until = self.beats + row.dur;
            self.rooms[room].off.retain(|o| o.0 != t);
            self.rooms[room].off.push((t, until));
            self.mark(i, room, t, until, true);
        }
        if let Some(t) = row.haunt {
            let until = self.beats + row.dur;
            self.rooms[room].on.retain(|o| o.0 != t);
            self.rooms[room].on.push((t, until));
            self.mark(i, room, t, until, false);
        }
        if row.die {
            let n = self.layers(i, c.t_laden);
            self.rooms[room].stock += n;
            self.advs[i].dead = true;
            self.deaths += 1;
        }
        if let Some(t) = row.saw {
            self.advs[i].mem.push(Claim {
                room,
                tag: t,
                holds: false,
                relic: false,
                planted: false,
            });
        }
        self.advs[tgt].fired.push(r);
        if self.shadow.is_some() {
            let mine = row.who & self.advs[i].traits;
            for k in 0..c.tags.len() {
                if mine & (1 << k) != 0 {
                    self.trait_hit(i, &c.tags[k], Some(room), &row.id);
                }
            }
            if row.fear_room {
                self.trait_hit(i, "fear", Some(room), &row.id);
            }
            if row.love_room {
                self.trait_hit(i, "love", Some(room), &row.id);
            }
        }
        let (who, other) = (self.advs[i].id, q.map(|q| self.advs[q].id));
        let mut event = json!({"row": row.id, "who": who, "other": other, "recipient": self.advs[tgt].id, "room": room, "slot": slot, "count": count, "base_gain": base_gain, "base": self.advs[tgt].base, "mult": self.advs[tgt].mult});
        if self.shadow.is_none() {
            let a = &self.advs[tgt];
            event["position"] = json!(a.route[a.pos]);
        }
        let recipient_status = if tgt == i {
            row.apply.or(row.take.then_some(c.t_laden))
        } else {
            row.other_apply
        };
        if let Some(tag) = recipient_status {
            event["status"] = json!(c.name(tag));
        }
        self.fx.push(event);
        self.saw_row(r);
        slot
    }

    /// 某人眼里的房间：他有备的属性不算。
    fn room_for(&self, r: usize, i: usize) -> u64 {
        content().closure(self.room_raw(r, 0) & !self.advs[i].ready)
    }

    fn row_ok(&self, row: &Row, i: usize, rm: u64, r: usize) -> bool {
        if !self.row_on(row, r) {
            return false;
        }
        let m = self.adv_mask_at(i, r);
        if m & row.who != row.who || m & row.not_who != 0 {
            return false;
        }
        if rm & row.room != row.room || rm & row.not_room != 0 {
            return false;
        }
        if let Some(t) = row.ready_block {
            if self.advs[i].ready & (1 << t) != 0 {
                return false;
            }
        }
        let a = &self.advs[i];
        if row.fear_room && !a.fear.is_some_and(|t| rm & (1 << t) != 0) {
            return false;
        }
        if row.love_room && !a.love.is_some_and(|t| rm & (1 << t) != 0) {
            return false;
        }
        true
    }

    /// 进房：每行看当时的标签按表的先后结算一遍；缠住的人再结算一遍。
    fn settle(&mut self, i: usize, r: usize) {
        let c = content();
        let trace = self.rooms[r].furn.len() > 1
            && self.shadow.as_ref().is_some_and(|sh| sh.exits.is_some());
        let mut previous_grant: Option<(usize, u64)> = None;
        let mut pass = 0;
        loop {
            let mut again = false;
            for (k, row) in c.rows.iter().enumerate() {
                if row.at != At::Enter {
                    continue;
                }
                if self.advs[i].dead {
                    return;
                }
                if row.again && (pass > 0 || self.advs[i].agained.contains(&r)) {
                    continue;
                }
                // 同一趟每间房只拿一次（吓退折回不再拿）。
                if row.take && self.advs[i].took.contains(&r) {
                    continue;
                }
                if self.row_ok(row, i, self.room_for(r, i), r) {
                    // 只在同一人同次进房时取证。若下一行需要的属性在上一件触发前还不存在，
                    // 且两行都归属于确定的家具槽，才记录这条连接。
                    let before = (trace && (row.apply.is_some() || row.take))
                        .then(|| self.adv_mask_at(i, r));
                    let slot = self
                        .fire(k, i, None, r)
                        .filter(|&s| s < self.rooms[r].furn.len());
                    if let (Some((source, mask)), Some(target)) = (previous_grant, slot) {
                        if source != target && row.who & !mask != 0 {
                            self.shadow
                                .as_mut()
                                .unwrap()
                                .links
                                .insert((r, k, source, target));
                        }
                    }
                    previous_grant = slot.zip(before);
                    if row.again {
                        again = true;
                        self.advs[i].agained.push(r);
                    }
                }
            }
            pass += 1;
            if !again || pass > 1 {
                break;
            }
        }
        // 二重身：罩到的房多结算一遍，一趟一次。
        let c = content();
        let echo = self.live_defs(r);
        if !self.advs[i].dead
            && !self.advs[i].echoed
            && (0..c.bosses.len()).any(|d| echo & (1 << d) != 0 && c.bosses[d].again)
        {
            self.advs[i].echoed = true;
            let who = self.advs[i].id;
            self.fx.push(json!({"echo": who, "room": r}));
            self.settle(i, r);
        }
    }

    /// 预演时记下这人的性格、好恶在哪起了作用。
    fn trait_hit(&mut self, i: usize, tag: &str, room: Option<usize>, row: &str) {
        let id = self.advs[i].id;
        if let Some(sh) = self.shadow.as_mut() {
            let v = sh.fired.entry(id).or_default();
            if !v
                .iter()
                .any(|x| x["tag"] == tag && x["room"] == json!(room) && x["row"] == row)
            {
                v.push(json!({"tag": tag, "room": room, "row": row}));
            }
        }
    }

    /// 预演时记一件改变局面的事。
    fn mark(&mut self, i: usize, room: usize, tag: u8, until: u64, off: bool) {
        let (now, who) = (self.beats, self.advs[i].id);
        if let Some(sh) = self.shadow.as_mut() {
            sh.marks.push((now, who, room, tag, until, off));
        }
    }

    /// 预演时记下 me 的经历被 by 改了（只记第一次）。
    fn touched(&mut self, me: u32, by: u32, why: Value) {
        if let Some(sh) = self.shadow.as_mut() {
            sh.changed
                .entry(me)
                .or_insert_with(|| json!({"by": by, "why": why}));
        }
    }

    /// 从现在的局面预演明天一整天：天亮、走到入夜（或收手）。h 是天亮就叫来的特殊冒险者卡。
    fn rehearse(&self, h: Option<usize>, record_routes: bool) -> (Game, Vec<Value>, Option<u32>) {
        let c = content();
        let mut g = self.clone();
        let night = g.phase == Phase::Night;
        let mut sh = Shadow {
            exits: record_routes.then(BTreeMap::new),
            start: if night { g.beats } else { g.beats - g.day_beat },
            ..Default::default()
        };
        // 白天预演：已经在里面的人先记上（到达时刻不知道）。
        for a in &g.advs {
            sh.arrive.push((a.id, u64::MAX, a.kind, a.raid));
            sh.who.insert(a.id, persona_json(a));
            sh.paths
                .insert(a.id, a.visited.iter().skip(1).copied().collect());
        }
        g.shadow = Some(Box::new(sh));
        g.day_receipt = None;
        g.fx.clear();
        if night {
            let _ = g.dawn();
        }
        let mut called = None;
        if let Some(h) = h {
            let id = g.next_id;
            if g.play(h, 0).is_ok() {
                called = Some(id);
            }
        }
        let mut fx = Vec::new();
        let mut target = g
            .raid
            .as_ref()
            .and_then(|r| (r.target != usize::MAX).then_some(r.target));
        let limit = c.town.day_len * 4 + c.town.dusk_max + 10;
        while g.phase != Phase::Night && g.over.is_none() && g.day_beat < limit {
            g.beat();
            fx.append(&mut g.fx);
            if let Some(r) = g.raid.as_ref() {
                if r.sweep || r.target != usize::MAX {
                    target = Some(r.target);
                }
            }
        }
        g.shadow.as_mut().unwrap().target = target;
        (g, fx, called)
    }

    /// 调数用：从现在（夜里）走完明天，换一个随机种子（None 就用局面里的），返回 (明天收成, 讨伐扛住没有)。
    pub fn tomorrow(&self, seed: Option<u64>) -> (i64, Option<bool>) {
        let mut t = self.clone();
        if let Some(s) = seed {
            t.rng = Rng::new(s);
        }
        let (g, _, _) = t.rehearse(None, false);
        let sh = g.shadow.as_ref().unwrap();
        (g.earned - t.earned, sh.target.map(|_| sh.reached.is_none()))
    }

    /// 调数用：明天的讨伐被挡了几次（坚定挡下的吓退/倒下次数，加真被吓退、倒下的人数）。
    pub fn tomorrow_defense(&self) -> (i64, i64) {
        let c = content();
        let (g, fx, _) = self.rehearse(None, false);
        let sh = g.shadow.as_ref().unwrap();
        let raiders: Vec<u32> = sh.arrive.iter().filter(|a| a.3).map(|a| a.0).collect();
        let steel = fx
            .iter()
            .filter(|f| {
                f.get("steel")
                    .is_some_and(|w| raiders.iter().any(|&r| w.as_u64() == Some(r as u64)))
            })
            .count() as i64;
        let stops = raiders
            .iter()
            .filter(|r| sh.ends.get(r).is_some_and(|e| e.1 != "home"))
            .count() as i64;
        let _ = c;
        (steel, stops)
    }

    /// 夜里预演明天：按到达先后列出每个人的路线、触发的行、收成、结局，被前面的人改了经历的标出是谁、为什么；
    /// 手上的特殊冒险者天亮就叫来的话怎么走，另列。
    pub fn forecast(&self) -> Value {
        let c = content();
        if self.over.is_some() {
            return Value::Null;
        }
        let night = self.phase == Phase::Night;
        let entry = |g: &Game, fx: &[Value], id: u32| -> Value {
            let sh = g.shadow.as_ref().unwrap();
            let order = |x: u32| sh.arrive.iter().position(|a| a.0 == x);
            let Some(k) = order(id) else {
                return Value::Null;
            };
            let (_, at, kind, raid) = sh.arrive[k];
            let at = (at != u64::MAX).then_some(at);
            let steps: Vec<Value> = fx
                .iter()
                .filter(|f| f["recipient"].as_u64() == Some(id as u64) && f.get("row").is_some())
                .map(|f| json!({"room": f["room"], "row": f["row"], "base": f["base"], "mult": f["mult"]}))
                .collect();
            let (total, end) = sh.ends.get(&id).copied().unwrap_or((0, "inside"));
            let changed = sh.changed.get(&id).map(|v| {
                let by = v["by"].as_u64().unwrap_or(0) as u32;
                let mut w = v["why"].clone();
                w["by"] = json!(order(by));
                w
            });
            let squad = g.squads.iter().position(|s| s.ids.contains(&id));
            let exit = sh.exits.as_ref().and_then(|routes| routes.get(&id));
            json!({"i": k, "id": id, "outward": exit.map(|e| &e.0), "endRoom": exit.and_then(|e| e.1), "squad": squad, "at": at, "kind": c.kinds[kind].id, "raid": raid, "path": sh.paths.get(&id).cloned().unwrap_or_default(),
                "steps": steps, "total": total, "end": end, "changed": changed,
                "who": sh.who.get(&id).cloned().unwrap_or(Value::Null), "fired": sh.fired.get(&id).cloned().unwrap_or_default()})
        };
        let (g, fx, _) = self.rehearse(None, true);
        let sh = g.shadow.as_ref().unwrap();
        let raid = fx.iter().find(|f| f.get("held").is_some()).map(|f| {
            json!({"target": sh.target, "friendly": sh.target.is_none(), "held": f["held"],
                "counted": f["counted"].as_bool().unwrap_or(false), "bounty": f["bounty"].as_i64().unwrap_or(0),
                "by": sh.reached.and_then(|id| sh.arrive.iter().position(|a| a.0 == id))})
        });
        let list: Vec<Value> = sh.arrive.iter().map(|a| entry(&g, &fx, a.0)).collect();
        // 每间房明天会起哪些反应、各几次（标签碰上的地方）。
        let mut per: BTreeMap<usize, BTreeMap<String, u32>> = BTreeMap::new();
        for f in &fx {
            if let (Some(row), Some(r)) = (f["row"].as_str(), f["room"].as_u64()) {
                *per.entry(r as usize)
                    .or_default()
                    .entry(row.to_string())
                    .or_default() += 1;
            }
        }
        let rooms: Value = per
            .iter()
            .map(|(r, m)| (r.to_string(), json!(m)))
            .collect::<serde_json::Map<String, Value>>()
            .into();
        let marks: Vec<Value> = sh
            .marks
            .iter()
            .map(|m| json!({"at": m.0 - sh.start, "by": sh.arrive.iter().position(|a| a.0 == m.1), "room": m.2, "tag": c.tags[m.3 as usize], "until": m.4 - sh.start, "off": m.5}))
            .collect();
        let mut seen: Vec<&str> = Vec::new();
        let mut called = Vec::new();
        for (h, card) in self.hand.iter().enumerate() {
            if !matches!(c.card(&card.id), CardKind::Foe(_)) || seen.contains(&card.id.as_str()) {
                continue;
            }
            seen.push(&card.id);
            let (g2, fx2, id) = self.rehearse(Some(h), false);
            if let Some(id) = id {
                let mut e = entry(&g2, &fx2, id);
                e["hand"] = json!(h);
                called.push(e);
            }
        }
        json!({"day": self.day + u32::from(night), "night": night, "from": if night { 0 } else { self.day_beat }, "list": list, "marks": marks,
            "raid": raid, "called": called, "earned": g.earned - self.earned,
            "squads": squads_json(&g, Some(&sh.ends)),
            "rooms": rooms, "links": sh.links.iter().map(|&(room, row, from, to)|
                json!({"room":room,"row":c.rows[row].id,"from":from,"to":to})).collect::<Vec<_>>()})
    }

    fn enter(&mut self, i: usize, r: usize) {
        let c = content();
        if self.shadow.is_some() {
            let me = self.advs[i].id;
            let now = self.beats;
            let sh = self.shadow.as_mut().unwrap();
            sh.paths.entry(me).or_default().push(r);
            let hit = sh
                .marks
                .iter()
                .rev()
                .find(|m| m.2 == r && m.1 != me && m.0 <= now && m.4 > now)
                .copied();
            if let Some((_, by, _, tag, until, off)) = hit {
                let who = sh
                    .arrive
                    .iter()
                    .find(|x| x.0 == by)
                    .map(|x| c.kinds[x.2].id.clone());
                let key = if off { "disarmed" } else { "haunted" };
                let until = until - sh.start;
                self.touched(me, by, json!({"key": key, "args": {"who": who, "tag": c.tags[tag as usize], "room": r, "until": until}}));
            }
        }
        if self.shadow.is_some()
            && self.advs[i].traits & (1 << c.tag("curious")) != 0
            && !self.advs[i].beliefs.iter().any(|b| b.room == r)
            && self.advs[i].visited.len() > 1
        {
            self.trait_hit(i, "curious", Some(r), "route");
        }
        let kind = &c.kinds[self.advs[i].kind];
        let rm0 = self.room_mask(r);
        let missed: Vec<Claim> = self.advs[i]
            .beliefs
            .iter()
            .filter(|b| {
                b.room == r && b.holds && kind.want & (1 << b.tag) != 0 && rm0 & (1 << b.tag) == 0
            })
            .copied()
            .collect();
        if !missed.is_empty() {
            // 魅魔的说法被拆穿：能力失效到天亮。
            for b in self.cover.get(r).cloned().unwrap_or_default() {
                let hit = self.rooms[b].boss.as_ref().is_some_and(|x| {
                    !x.quiet
                        && x.tell
                            .is_some_and(|tt| missed.iter().any(|m| m.tag == tt.1))
                });
                if hit {
                    let x = self.rooms[b].boss.as_mut().unwrap();
                    x.quiet = true;
                    let id = c.bosses[x.def].id.clone();
                    self.fx.push(json!({"boss_exposed": id, "room": b}));
                    self.note(
                        "boss_exposed",
                        json!({"boss": id, "room": self.rooms[b].no}),
                    );
                }
            }
            self.advs[i].beliefs.retain(|b| b.room != r);
            for m in &missed {
                self.advs[i].mem.push(Claim {
                    room: r,
                    tag: m.tag,
                    holds: false,
                    relic: false,
                    planted: false,
                });
            }
            for (k, row) in c.rows.iter().enumerate() {
                if row.at == At::Miss && self.row_ok(row, i, rm0, r) {
                    self.fire(k, i, None, r);
                }
            }
        }
        if let Some((tr, tt)) = self.rooms[r].relic {
            for (k, row) in c.rows.iter().enumerate() {
                if row.at == At::Relic && self.row_ok(row, i, rm0, r) {
                    let a = &mut self.advs[i];
                    a.beliefs.retain(|b| !(b.room == tr && b.tag == tt));
                    a.beliefs.push(Claim {
                        room: tr,
                        tag: tt,
                        holds: true,
                        relic: true,
                        planted: false,
                    });
                    self.fire(k, i, None, r);
                }
            }
        }
        // 进门看到的属性。
        let seen = self.room_raw(r, 0) & c.attr_mask;
        for t in 0..c.tags.len() as u8 {
            if seen & (1 << t) != 0 {
                self.advs[i].mem.push(Claim {
                    room: r,
                    tag: t,
                    holds: true,
                    relic: false,
                    planted: false,
                });
            }
        }
        // 每人每间房只完整结算一次；逃跑路上经过的旧房不再起反应。
        // 怨灵罩住的房例外：吓跑的人逃出去时沿途再结算一遍。
        let fleeing = self.advs[i].back && !self.advs[i].home;
        let fresh = !self.advs[i].settled.contains(&r);
        if !fresh && !(fleeing && self.boss_sum(r, |b| b.flee_rooms) > 0) {
            return;
        }
        if fresh {
            self.advs[i].settled.push(r);
        }
        self.settle(i, r);
        // 同房的人碰面。
        // 相遇只在队内。
        let sq = self.advs[i].squad;
        let others: Vec<usize> = (0..self.advs.len())
            .filter(|&j| {
                j != i
                    && !self.advs[j].gone
                    && self.advs[j].room == Some(r)
                    && self.advs[j].squad == sq
            })
            .collect();
        if let Some(s) = sq {
            let v = &mut self.squads[s as usize].visited;
            if !v.contains(&r) {
                v.push(r);
            }
        }
        for j in others {
            if self.advs[i].dead || self.advs[j].dead {
                continue;
            }
            for (a, b) in [(i, j), (j, i)] {
                for (k, row) in c.rows.iter().enumerate() {
                    if row.at != At::Meet {
                        continue;
                    }
                    // 讨伐队员之间不传恐惧（其余相遇照常）。
                    if self.advs[a].raid && row.other_apply.is_some_and(|t| t == c.t_flee) {
                        continue;
                    }
                    let mb = self.adv_mask_at(b, r);
                    if self.row_ok(row, a, self.room_mask(r), r)
                        && mb & row.other == row.other
                        && mb & row.other_not == 0
                    {
                        self.fire(k, a, Some(b), r);
                    }
                }
            }
        }
    }

    fn exit(&mut self, i: usize) {
        let c = content();
        let dead = self.advs[i].dead;
        // 讨伐队：走到最深的房、活着走出去，这一波就没扛住（设计者 12-09）。
        if !dead && self.advs[i].raid && !(self.advs[i].back && !self.advs[i].home) {
            if let (Some(sq), Some(raid)) = (self.advs[i].squad, self.raid.as_ref()) {
                if raid.sweep && !raid.reached {
                    let _ = sq;
                    if self.advs[i].visited.contains(&raid.target) {
                        self.raid.as_mut().unwrap().reached = true;
                        let who = self.advs[i].id;
                        if let Some(sh) = self.shadow.as_mut() {
                            sh.reached.get_or_insert(who);
                        }
                        self.fx.push(json!({"reached": true, "who": who}));
                    }
                }
            }
        }
        let quiet = self.advs[i].traits & (1 << c.tag("quiet")) != 0;
        let chatty = self.advs[i].traits & (1 << c.tag("chatty")) != 0;
        if !dead && (quiet || chatty) {
            self.trait_hit(i, if quiet { "quiet" } else { "chatty" }, None, "tell");
        }
        if !dead && !quiet {
            let mut told: Vec<Claim> = Vec::new();
            // 嘴碎：听来的传闻也再说一遍（还没被他自己见闻推翻的）。
            if chatty {
                for cl in &self.advs[i].beliefs {
                    if !cl.relic {
                        told.retain(|x| !(x.room == cl.room && x.tag == cl.tag));
                        told.push(*cl);
                    }
                }
            }
            for cl in &self.advs[i].mem {
                told.retain(|x| !(x.room == cl.room && x.tag == cl.tag));
                told.push(*cl);
            }
            if self.advs[i].st.iter().any(|s| s.0 == c.tag("let_down")) {
                told.push(Claim {
                    room: 0,
                    tag: c.t_relic,
                    holds: false,
                    relic: false,
                    planted: false,
                });
            }
            // 魅魔：罩到的房里见过的甲属性，出门说成乙属性。
            for cl in told.iter_mut() {
                if !cl.holds || cl.relic {
                    continue;
                }
                for &b in self.cover.get(cl.room).map_or(&[][..], |v| &v[..]) {
                    if let Some(x) = self.rooms[b].boss.as_ref() {
                        if !x.down
                            && !x.quiet
                            && c.bosses[x.def].tell
                            && x.tell.is_some_and(|tt| tt.0 == cl.tag)
                        {
                            cl.tag = x.tell.unwrap().1;
                            break;
                        }
                    }
                }
            }
            // 公会：带着告示属性的见闻出去，热度 +1。
            let mut hot = 0u64;
            for cl in &told {
                if cl.holds && !cl.relic && self.notice(cl.tag) {
                    hot |= 1 << cl.tag;
                }
            }
            for t in 0..c.tags.len() {
                if hot & (1 << t) != 0 {
                    self.heat[t] = (self.heat[t] + 1).min(c.town.heat_cap);
                }
            }
            // 吃了掉包货的亏，活着出去：这件货被拆穿，一阵没人买。
            let fakes: Vec<usize> = self.advs[i]
                .goods
                .iter()
                .filter(|x| x.1)
                .map(|x| x.0)
                .collect();
            for g in fakes {
                if self.shelves[g].exposed <= self.beats {
                    self.note("exposed", json!({"good": c.goods[g].id}));
                    self.fx.push(json!({"exposed": c.goods[g].id}));
                }
                self.shelves[g].exposed = self.beats + c.town.expose_for;
            }
            for cl in told {
                self.pool
                    .retain(|x| !(x.room == cl.room && x.tag == cl.tag));
                self.pool.push(cl);
            }
            while self.pool.len() > c.pool_size {
                self.pool.remove(0);
            }
            if let Some(k) = c.rows.iter().position(|r| r.at == At::Exit) {
                self.saw_row(k);
            }
        }
        let a = &self.advs[i];
        // 结局倍率只在离场计入，同一次吓跑或倒下不在反应行内另计。
        let fled = !dead && a.back && !a.home;
        let mut end_x = if dead {
            c.end_x.1
        } else if fled {
            c.end_x.0
        } else {
            1
        };
        if a.raid && (dead || fled) {
            end_x *= c.end_x.2;
        }
        // 同一种反应即使从不同房触发，整趟的花样加成也只算一种。
        let kinds = a
            .fired
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let (per_kind, cap) = c.variety_bonus;
        let variety_pct = 100 + (kinds.saturating_sub(1) as i64 * per_kind).min(cap);
        let mut total = a.base * a.mult * end_x * variety_pct / 100;
        let kind = &c.kinds[a.kind];
        let mut bounty = 0;
        let mut drop = None;
        if let Some(f) = &kind.foe {
            bounty = total * f.bounty;
            total += bounty;
            if dead {
                drop = f.drop.clone();
            }
        }
        let end = if dead {
            "dead"
        } else if a.back && !a.home {
            "fled"
        } else {
            "home"
        };
        if let Some(shadow) = self.shadow.as_mut() {
            if let Some(routes) = &mut shadow.exits {
                routes.insert(a.id, (a.visited.clone(), a.room));
            }
            shadow.ends.insert(a.id, (total, end));
        }
        if let Some(receipt) = self.day_receipt.as_mut() {
            let visit = VisitReceipt {
                name: a.name,
                look: a.look,
                kind: kind.id.clone(),
                raid: a.raid,
                base: a.base,
                mult: a.mult,
                end_x: Some(end_x),
                variety_pct: Some(variety_pct),
                total,
                bounty,
                hits: a
                    .reaction_hits
                    .iter()
                    .map(|&(room, row, n)| ReactionCount {
                        room,
                        row: c.rows[row].id.clone(),
                        n,
                    })
                    .collect(),
                end: Some(end.to_owned()),
            };
            if receipt.top.as_ref().is_none_or(|top| total > top.total) {
                receipt.top = Some(visit.clone());
            }
            if let Some(visits) = &mut receipt.visits {
                visits.push(visit);
            }
        }
        if a.raid {
            let rooms: Vec<Value> = a.visited.iter().map(|&r| json!(self.rooms[r].no)).collect();
            let mut rows: Vec<String> = Vec::new();
            for &k in &a.fired {
                let id = &c.rows[k].id;
                if !rows.contains(id) {
                    rows.push(id.clone());
                }
            }
            let last = a
                .room
                .or(a.visited.last().copied())
                .map(|r| self.rooms[r].no);
            if let Some(r) = self.raid.as_mut() {
                r.earned += total;
                let lord = r.target != usize::MAX && a.visited.contains(&r.target);
                r.report.push(
                    json!({"name": a.name, "look": a.look, "kind": kind.id, "end": end,
                    "rooms": rooms, "rows": rows, "lord": lord, "last": last}),
                );
            }
        }
        self.magic += total;
        self.earned += total;
        self.walks += 1;
        let record = total > self.best;
        if record {
            self.best = total;
        }
        let rows: Vec<&str> = a.fired.iter().map(|&r| c.rows[r].id.as_str()).collect();
        let (kid, id, base, mult) = (kind.id.clone(), a.id, a.base, a.mult);
        let raid = a.raid;
        let name = json!([a.name.0, a.name.1, a.name.2]);
        let ev = json!({"kind": kid, "id": id, "base": base, "mult": mult, "end_x": end_x, "variety_pct": variety_pct, "total": total, "bounty": bounty, "rows": rows, "dead": dead, "drop": drop, "raid": raid, "name": name});
        self.fx.push(json!({"exit": id, "end": end, "room": a.room, "position": a.route[a.pos], "record": record, "total": total, "kind": kid, "rows": rows, "base": base, "mult": mult, "end_x": end_x, "variety_pct": variety_pct, "dead": dead, "bounty": bounty, "drop": drop, "raid": raid, "name": name}));
        self.note("walk", ev);
        if let Some(d) = drop {
            self.gain(Card { id: d, lv: 1 });
        }
        self.advs[i].gone = true;
    }

    fn adjacent_tags_match(row: &Row, from: u64, to: u64) -> bool {
        from & row.room == row.room && to & row.other == row.other && to & row.other_not == 0
    }

    fn adjacent(&mut self) {
        let c = content();
        for (k, row) in c.rows.iter().enumerate() {
            if row.at != At::Adj {
                continue;
            }
            let mut hits = Vec::new();
            for s in 0..self.rooms.len() {
                for t in c.near(s) {
                    if !self.open_way(s, t) {
                        continue;
                    }
                    let (ms, mt) = (self.room_mask(s), self.room_mask(t));
                    if Self::adjacent_tags_match(row, ms, mt) {
                        hits.push((s, t));
                    }
                }
            }
            for (from, t) in hits {
                if let Some(h) = row.haunt {
                    let until = self.beats + row.dur;
                    self.rooms[t].on.retain(|o| o.0 != h);
                    self.rooms[t].on.push((h, until));
                }
                self.fx.push(
                    json!({"row": row.id, "room": t, "from": from, "slot": null, "who": null}),
                );
                self.saw_row(k);
            }
        }
    }

    /// 往相邻的房 n 走：接上路线，记进走过的房，走过改建的通道。
    fn walk_to(&mut self, i: usize, n: usize) {
        let c = content();
        let (x0, y0) = *self.advs[i].route.last().unwrap();
        let (x1, y1) = Game::center(n);
        let (dx, dy) = ((x1 - x0).signum(), (y1 - y0).signum());
        let steps = (x1 - x0).abs().max((y1 - y0).abs());
        for s in 1..=steps {
            self.advs[i].route.push((x0 + dx * s, y0 + dy * s));
        }
        if self.watched_visitor == Some(self.advs[i].id) {
            if let Some(&from) = self.advs[i].visited.last() {
                self.fx
                    .push(json!({"turn": self.advs[i].id, "from": from, "to": n}));
            }
        }
        self.advs[i].visited.push(n);
        self.advs[i].pos += 1;
        if let Some(&prev) = self.advs[i].visited.iter().rev().nth(1) {
            if let Some((p, _)) = self.edge(prev, n) {
                let pm = c.closure(c.passes[p].tags);
                for (k, row) in c.rows.iter().enumerate() {
                    if row.at == At::Pass && self.row_ok(row, i, pm, n) {
                        self.fire(k, i, None, n);
                    }
                }
            }
        }
    }

    /// 小队里带路的人：第一个还在往前走的。
    pub fn leader(&self, s: usize) -> Option<usize> {
        self.advs
            .iter()
            .position(|a| a.squad == Some(s as u32) && !a.gone && !a.dead && !a.back && !a.home)
    }

    /// 从 a 走到每间房要几间（走不到 = MAX）。
    pub fn dist_all(&self, a: usize) -> Vec<usize> {
        let c = content();
        let mut d = vec![usize::MAX; self.rooms.len()];
        d[a] = 0;
        let mut q = std::collections::VecDeque::from([a]);
        while let Some(r) = q.pop_front() {
            for n in c.near(r) {
                if d[n] == usize::MAX && self.open_way(r, n) {
                    d[n] = d[r] + 1;
                    q.push_back(n);
                }
            }
        }
        d
    }

    /// 城主所在的房：摆过且走得到就用它，不然是离入口最远的房。
    pub fn lord_room(&self) -> usize {
        let c = content();
        let reach = self.reachable();
        if let Some(r) = self.lord.filter(|r| reach.contains(r)) {
            return r;
        }
        let dist = self.dist_from_entry();
        reach
            .into_iter()
            .max_by_key(|&r| (dist[r], c.depth(r), r))
            .unwrap_or(c.entry_lot())
    }

    /// 夜里把城主挪到一间房。
    pub fn place_lord(&mut self, r: usize) -> Result<(), String> {
        if self.phase != Phase::Night || !self.reachable().contains(&r) {
            return Err("bad".into());
        }
        self.lord = Some(r);
        Ok(())
    }

    /// 从入口走得到的房。
    pub fn reachable(&self) -> Vec<usize> {
        let d = self.dist_from_entry();
        (0..self.rooms.len())
            .filter(|&r| self.usable(r) && d[r] < usize::MAX)
            .collect()
    }

    /// 天亮排好今天的小队：几支、每队几人、什么人，都按这一局的种子定（摆放和传闻不改来谁）。
    fn planned_squads(&self, day: u32) -> Vec<Squad> {
        let c = content();
        let t = &c.town;
        let n = (t.squads.0 + (day.saturating_sub(1) / t.squads.1.max(1)) as usize)
            .min(t.squads.2.max(t.squads.0));
        let mut rng = self.stream(4, day as u64);
        let tiers = &c.tiers[..=self.tier_for_day(day)];
        let w: Vec<i32> = c
            .kinds
            .iter()
            .map(|k| {
                if k.foe.is_none() && tiers.iter().any(|t| t.kinds.contains(&k.id)) {
                    k.base.max(1)
                } else {
                    0
                }
            })
            .collect();
        let mut v = Vec::new();
        let (lo, hi) = (
            t.squad_size.0.max(1),
            t.squad_size.1.max(t.squad_size.0.max(1)),
        );
        for _ in 0..n {
            let size = lo + rng.below((hi - lo + 1) as u32) as usize;
            let kinds = (0..size)
                .map(|_| rng.pick_weighted(&w).unwrap_or(0))
                .collect();
            v.push(Squad {
                kinds,
                ..Default::default()
            });
        }
        let (rn, _) = Self::raid_strength(day, self.wave_no + 1);
        let kinds = (0..rn)
            .map(|_| rng.pick_weighted(&w).unwrap_or(0))
            .collect();
        v.push(Squad {
            kinds,
            raid: true,
            ..Default::default()
        });
        v
    }

    /// 放一支小队进门；目标按领头的听到的传闻和全队想要的定。
    fn send_squad(&mut self, k: usize) {
        let c = content();
        let kinds = self.squads[k].kinds.clone();
        let raid = self.squads[k].raid;
        let mut ids = Vec::new();
        for &kd in &kinds {
            self.spawn(kd, raid);
            let a = self.advs.last_mut().unwrap();
            a.squad = Some(k as u32);
            ids.push(a.id);
        }
        let first = self.advs.len() - kinds.len();
        let want = (first..self.advs.len()).fold(0u64, |m, i| {
            m | c.kinds[self.advs[i].kind].want | self.advs[i].love.map_or(0, |t| 1 << t)
        });
        let dist = self.dist_from_entry();
        let goal = if raid {
            None
        } else {
            self.advs[first]
                .beliefs
                .iter()
                .filter(|b| {
                    b.holds
                        && want & (1 << b.tag) != 0
                        && b.room < self.rooms.len()
                        && self.usable(b.room)
                        && dist[b.room] < usize::MAX
                })
                .map(|b| (b.room, b.tag))
                .max_by_key(|&(r, _)| (c.depth(r), r))
        };
        let sq = &mut self.squads[k];
        sq.state = 1;
        sq.ids = ids;
        sq.goal = goal;
        self.fx.push(json!({"squad": k, "goal": goal.map(|g| json!({"room": g.0, "tag": c.tags[g.1 as usize]}))}));
    }

    /// 小队过半被吓退或倒下，全队撤；领头的回了，跟队的也回。小队的人都走了，这队算走完。
    fn squad_check(&mut self) {
        for i in 0..self.advs.len() {
            let a = &self.advs[i];
            if let Some(s) = a.squad {
                if !a.lost && (a.dead || (a.back && !a.home)) {
                    self.advs[i].lost = true;
                    self.squads[s as usize].lost += 1;
                }
            }
        }
        for s in 0..self.squads.len() {
            if self.squads[s].state != 1 {
                continue;
            }
            let n = self.squads[s].kinds.len() as u32;
            // 讨伐队不撤：剩下的人接着走遍。
            if !self.squads[s].raid && !self.squads[s].retreat && self.squads[s].lost * 2 >= n {
                self.squads[s].retreat = true;
                for i in 0..self.advs.len() {
                    let a = &self.advs[i];
                    if a.squad == Some(s as u32) && !a.gone && !a.dead && !a.home && !a.back {
                        self.go_home(i);
                    }
                }
            }
            if !self
                .advs
                .iter()
                .any(|a| a.squad == Some(s as u32) && !a.gone)
            {
                self.squads[s].state = 2;
            }
        }
    }

    /// 主动快进。只推进正式时钟，保留停下的这一拍供界面播放。
    fn advance_to_event(&mut self) -> Result<Vec<Value>, String> {
        if self.phase == Phase::Night || self.over.is_some() || !self.offer.is_empty() {
            return Err("bad".into());
        }
        let phase = self.phase;
        let seen = self.seen.len();
        let best = self.best;
        let mut watched = Vec::new();
        loop {
            // 下一拍会替换普通动效，只留下所关注来客已经发生的转向或结算。
            if let Some(id) = self.watched_visitor.map(u64::from) {
                watched.extend(
                    self.fx
                        .iter()
                        .filter(|f| {
                            f["turn"].as_u64() == Some(id) || f["exit"].as_u64() == Some(id)
                        })
                        .cloned(),
                );
            }
            self.fx.clear();
            self.beat();
            if self.phase != phase || self.over.is_some() || !self.offer.is_empty() {
                return Ok(watched);
            }
            if let Some(row) = self.seen[seen..].iter().find(|id| {
                self.fx
                    .iter()
                    .any(|event| event["row"].as_str() == Some(id.as_str()))
            }) {
                self.fx.push(json!({"discovery": row}));
                return Ok(watched);
            }
            if self.best > best {
                return Ok(watched);
            }
        }
    }

    pub fn beat(&mut self) {
        let c = content();
        if self.over.is_some() || self.phase == Phase::Night {
            return;
        }
        self.beats += 1;
        self.day_beat += 1;
        self.recover();
        if self.phase == Phase::Day {
            // 小队一队一队进：里面没有小队了就放下一支；都走完了，讨伐队进门。
            let busy = self.advs.iter().any(|a| a.squad.is_some());
            if !busy {
                if let Some(k) = self.squads.iter().position(|s| s.state == 0 && !s.raid) {
                    self.send_squad(k);
                } else {
                    self.phase = Phase::Dusk;
                    self.fx.push(json!({"dusk": self.day}));
                    self.start_raid();
                }
            }
        }
        let now = self.beats;
        for room in self.rooms.iter_mut() {
            room.off.retain(|o| o.1 > now);
            room.on.retain(|o| o.1 > now);
        }
        if self.beats % c.refill_every == 0 {
            for r in 0..self.rooms.len() {
                if !self.usable(r) {
                    continue;
                }
                let cap = self.chests(r);
                if self.rooms[r].stock < cap {
                    self.rooms[r].stock += 1;
                }
            }
        }
        if self.beats % c.adj_every == 0 {
            self.adjacent();
        }
        if self.beats % c.town.restock_every == 0 {
            for g in 0..c.goods.len() {
                let sh = &self.shelves[g];
                if self.stocked(g)
                    && sh.exposed <= now
                    && sh.real + sh.fake < c.town.stock_cap + Self::raid_kit(self.day)
                {
                    self.shelves[g].real += 1;
                }
            }
        }
        self.waves();
        for i in 0..self.advs.len() {
            if self.advs[i].gone {
                continue;
            }
            let a = &self.advs[i];
            if a.back && !a.home {
                if a.pos == 0 {
                    self.exit(i);
                    continue;
                }
                self.advs[i].pos -= 1;
            } else if a.pos + 1 < a.route.len() {
                self.advs[i].pos += 1;
            } else if a.home {
                self.exit(i);
                continue;
            } else {
                let ch = self.choices(i);
                if ch.is_empty() {
                    self.go_home(i);
                    if self.advs[i].pos + 1 < self.advs[i].route.len() {
                        self.advs[i].pos += 1;
                    } else {
                        self.exit(i);
                        continue;
                    }
                } else {
                    let n = if det() {
                        ch[self.advs[i].id as usize % ch.len()]
                    } else {
                        ch[self
                            .stream(7, self.beats << 16 | self.advs[i].id as u64)
                            .below(ch.len() as u32) as usize]
                    };
                    self.walk_to(i, n);
                }
            }
            // 往外走的人踏上楼梯就结算（设计者 12-10：结算演出留在地下层）。
            let a = &self.advs[i];
            if (a.home || a.back) && a.route[a.pos].1 <= 3 {
                self.exit(i);
                continue;
            }
            let (x, y) = self.advs[i].route[self.advs[i].pos];
            let r = self.room_at(x, y);
            if r != self.advs[i].room {
                let a = &mut self.advs[i];
                // 首次受惊退房后还会折返，原陷阱届时应再次生效。
                if a.raid && a.back && !a.home && !a.shaken {
                    if let Some(left) = a.room {
                        a.settled.retain(|&room| room != left);
                    }
                }
                self.advs[i].room = r;
                if let Some(r) = r {
                    self.advs[i].steps += 1;
                    // 吓坏的人一路逃出地城，不再掉头（改版甲）。
                    // 讨伐队员胆子大：第一次被吓只退一间房，再往前走；第二次才逃。
                    if self.advs[i].back
                        && !self.advs[i].home
                        && self.advs[i].raid
                        && !self.advs[i].shaken
                    {
                        let f = c.t_flee;
                        let a = &mut self.advs[i];
                        a.st.retain(|s| s.0 != f);
                        a.back = false;
                        a.shaken = true;
                    }
                    self.enter(i, r);
                    let a = &self.advs[i];
                    if !a.dead
                        && !a.back
                        && a.raid
                        && self
                            .raid
                            .as_ref()
                            .is_some_and(|x| x.target == r && !x.reached)
                    {
                        // 讨伐队走到目标房：房里的首领倒下到天亮，掉头回去；要活着出门才算没扛住。
                        let sweep = self.raid.as_ref().is_some_and(|x| x.sweep);
                        if !sweep {
                            self.raid.as_mut().unwrap().reached = true;
                        }
                        if let Some(b) = self.rooms[r].boss.as_mut().filter(|b| !b.down) {
                            b.down = true;
                            let id = c.bosses[b.def].id.clone();
                            self.fx.push(json!({"boss_down": id, "room": r}));
                        }
                        let who = a.id;
                        if !sweep {
                            if let Some(sh) = self.shadow.as_mut() {
                                sh.reached.get_or_insert(who);
                            }
                        }
                        self.fx.push(json!({"reached": r, "who": who}));
                        self.go_home(i);
                    } else if !a.dead
                        && !a.home
                        && ({
                            // 平常人走一半体力就回；讨伐队冲着目标去，走满体力才回（防来回被吓、一趟走上百间房）。
                            let aimed = a.raid
                                && self.raid.as_ref().is_some_and(|x| x.target != usize::MAX);
                            let follower = false;
                            let sweep = a.raid && self.raid.as_ref().is_some_and(|x| x.sweep);
                            let limit = if sweep {
                                (self
                                    .dist_from_entry()
                                    .get(self.raid.as_ref().map_or(0, |x| x.target))
                                    .copied()
                                    .unwrap_or(1)
                                    + 1)
                                    * 2
                                    * c.town.raid_steps.max(1) as usize
                            } else {
                                c.stamina
                            };
                            // 恋家的人再减半。
                            let home = if a.traits & (1 << c.tag("homebody")) != 0 {
                                2
                            } else {
                                1
                            };
                            !follower
                                && a.steps as usize * if aimed || sweep { 1 } else { 2 } * home
                                    >= limit
                        } || (a.raid
                            && self.raid.as_ref().is_some_and(|x| x.reached && !x.sweep)))
                    {
                        // 走累了（或讨伐队已经得手），回地面。
                        if self.advs[i].traits & (1 << c.tag("homebody")) != 0 && !self.advs[i].raid
                        {
                            self.trait_hit(i, "homebody", Some(r), "home");
                        }
                        self.go_home(i);
                    }
                }
            }
            if self.advs[i].dead && !self.advs[i].gone {
                self.exit(i);
            }
        }
        self.squad_check();
        self.advs.retain(|a| !a.gone);
        if self.phase == Phase::Dusk {
            // 黄昏等太久：里面的人直接出门。
            if self.day_beat >= c.town.day_len * 4 + c.town.dusk_max {
                for i in 0..self.advs.len() {
                    self.exit(i);
                }
                self.advs.clear();
                self.waves();
            }
            if self.advs.is_empty() && self.raid.is_none() {
                self.nightfall();
            }
        }
    }

    fn nightfall(&mut self) {
        let c = content();
        self.phase = Phase::Night;
        for room in &mut self.rooms {
            room.rite_on = 0;
            room.rite_off = 0;
        }
        // 明天来谁、讨伐盯哪个属性，入夜就定。
        self.next_w = self.weights();
        self.next_hot = self.hot_attr();
        // 一天的收成记一段；收益走平就在夜里升档。
        let earned = self.earned - self.win_earned;
        self.rates.push(earned);
        if let Some(receipt) = self.day_receipt.as_mut() {
            receipt.earned = earned;
        }
        self.win_earned = self.earned;
        if self.rates.len() > 400 {
            self.rates.remove(0);
            self.tier_win = self.tier_win.saturating_sub(1);
        }
        self.climb();
        // 改版甲：第 boss_gift_day 天夜里保底送一次首领三选一。
        if c.boss_gift_day > 0 && self.day == c.boss_gift_day {
            self.boss_due += 1;
            self.open_bosses();
        }
        self.note(
            "night",
            json!({"day": self.day, "earned": self.rates.last(), "estimate": self.dawn_estimate}),
        );
        self.fx.push(json!({"night": self.day}));
        if self.losses >= c.town.lives {
            self.retire_now();
        }
    }

    /// 天亮：开始下一天。讨伐日一开门讨伐队就进来。
    pub fn dawn(&mut self) -> Result<(), String> {
        if self.phase != Phase::Night || self.over.is_some() {
            return Err("bad".into());
        }
        self.day += 1;
        self.day_receipt = self.shadow.is_none().then(|| DayReceipt {
            day: self.day,
            visits: Some(Vec::new()),
            ..DayReceipt::default()
        });
        self.day_beat = 0;
        self.phase = Phase::Day;
        // 今天的计数回落：重抽、仪式、城里操作。
        self.rerolls.1 = 0;
        self.rites = 0;
        self.rumors = 0;
        self.deals = (0, 0, 0);
        self.day_w = std::mem::take(&mut self.next_w);
        self.climb();
        self.squads = self.planned_squads(self.day);
        self.roster = self.squads.last().unwrap().kinds.clone();
        // 讨伐的目标天亮按夜里摆好的局面定，白天不再变。
        let attr = self.next_hot.or_else(|| self.card_attr());
        self.raid_lock = self.wave_target(self.day).map(|target| (attr, target));
        self.day_names.clear();
        // 夜里过去，宝箱补满，小怪爬起来。
        for r in 0..self.rooms.len() {
            self.rooms[r].mobs.clear();
            if let Some(b) = self.rooms[r].boss.as_mut() {
                b.down = false;
                b.quiet = false;
                b.dmg = 0;
            }
            if self.usable(r) {
                let cap = self.chests(r);
                self.rooms[r].stock = self.rooms[r].stock.max(cap);
            }
        }
        self.note("dawn", json!({"day": self.day}));
        self.fx.push(json!({"dawn": self.day}));
        Ok(())
    }

    /// 第 d 天是不是大讨伐（每隔 raid_every 天）。
    pub fn big_raid(d: u32) -> bool {
        d > 0 && d % content().town.raid_every == 0
    }

    /// 第 d 天的讨伐小队：(几个人, 几个克制者)。每 party_every 天多一人；大讨伐再多一人、多一个克制者。
    pub fn raid_strength(d: u32, _w: u32) -> (usize, usize) {
        let t = &content().town;
        let big = usize::from(Self::big_raid(d));
        let n = (t.party.0 + (d as usize).saturating_sub(1) / t.party_every + big).min(t.party.1);
        let k = if d < t.counter_from {
            0
        } else {
            1 + d as usize / 9 + big
        };
        (n, k.min(n))
    }

    /// 第 d 天的讨伐队员每人带的钱够买几件补给，按天指数涨，大讨伐再高一截（设计者 12-09：去掉坚定，讨伐队看地表信息买装备）。
    pub fn raid_kit(d: u32) -> i64 {
        let t = &content().town;
        if d < t.counter_from {
            return 0;
        }
        // 第 counter_from 天起每次讨伐都算数；带的钱按天指数涨，前期买不起补给。
        let (a, g, b) = t.power;
        let mut p = a * g.powi(d.saturating_sub(1) as i32);
        if Self::big_raid(d) {
            p *= b;
        }
        p.min(1e9) as i64
    }

    fn wave_target(&self, day: u32) -> Option<usize> {
        if let Some(raid) = &self.raid {
            return (raid.target != usize::MAX).then_some(raid.target);
        }
        (day >= content().town.counter_from).then(|| self.lord_room())
    }

    fn loss_counts(day: u32) -> bool {
        day > content().town.grace_days
    }

    /// 下一次（或正在打的这一次）讨伐几个人。
    pub fn party_size(&self) -> usize {
        let d = self.next_raid_day().unwrap_or(self.day);
        let w = if self.raid.is_some() {
            self.wave_no
        } else {
            self.wave_no + 1
        };
        Self::raid_strength(d, w).0
    }

    /// 夜里收手：结算这一局。
    pub fn retire(&mut self) -> Result<(), String> {
        if self.phase != Phase::Night || self.over.is_some() || self.day == 0 {
            return Err("bad".into());
        }
        self.retire_now();
        Ok(())
    }

    /// 下一次讨伐是第几天（这一局没有了 = None）。
    pub fn next_raid_day(&self) -> Option<u32> {
        let t = &content().town;
        let _ = t;
        let d = if self.phase == Phase::Night {
            self.day + 1
        } else {
            self.day
        };
        Some(d)
    }

    pub fn rumor_cost(&self) -> i64 {
        self.deal_cost(content().town.rumor_x, self.rumors)
    }

    /// 夜里在酒馆放一条传闻：某房有某属性（可以是假的）。
    pub fn plant(&mut self, room: usize, attr: u8) -> Result<(), String> {
        let c = content();
        if self.phase != Phase::Night
            || !self.op_open("tavern")
            || !self.usable(room)
            || c.attr_mask & (1 << attr) == 0
        {
            return Err("bad".into());
        }
        let k = self.rumor_cost();
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.rumors += 1;
        self.pool.retain(|x| !(x.room == room && x.tag == attr));
        self.pool.push(Claim {
            room,
            tag: attr,
            holds: true,
            relic: false,
            planted: true,
        });
        while self.pool.len() > c.pool_size {
            self.pool.remove(0);
        }
        self.note(
            "plant",
            json!({"room": self.rooms[room].no, "attr": c.name(attr)}),
        );
        Ok(())
    }

    /// 夜里压掉酒馆里的一条传闻。
    pub fn hush(&mut self, k: usize) -> Result<(), String> {
        if self.phase != Phase::Night || !self.op_open("tavern") || k >= self.pool.len() {
            return Err("bad".into());
        }
        let cost = self.rumor_cost();
        if self.magic < cost {
            return Err("poor".into());
        }
        self.magic -= cost;
        self.rumors += 1;
        let cl = self.pool.remove(k);
        let c = content();
        self.note(
            "hush",
            json!({"room": self.rooms.get(cl.room).map(|r| r.no), "attr": c.name(cl.tag)}),
        );
        Ok(())
    }

    /// 讨伐波：到点进门；全队走完就结算。
    fn waves(&mut self) {
        let c = content();
        let t = &c.town;
        if let Some(raid) = &self.raid {
            if self.advs.iter().any(|a| a.raid && !a.gone) {
                return;
            }
            let raid = raid.clone();
            self.raid = None;
            let wave = self.wave_no;
            if raid.reached {
                let counted = Self::loss_counts(self.day);
                if counted {
                    self.losses += 1;
                }
                let result = json!({"wave": wave, "held": false, "counted": counted, "losses": self.losses, "report": raid.report});
                self.note("wave_lost", result.clone());
                self.fx.push(result);
            } else {
                self.held += 1;
                let bounty = t.raid_bounty(self.day);
                self.magic += bounty;
                self.earned += bounty;
                if let Some(receipt) = self.day_receipt.as_mut() {
                    receipt.raid_bounty += bounty;
                }
                let pool = self.card_pool(0);
                let w: Vec<i32> = pool
                    .iter()
                    .map(|x| x.1 * (1 + c.card_rare(&x.0) as i32))
                    .collect();
                let drop = self
                    .stream(2, self.wave_no as u64)
                    .pick_weighted(&w)
                    .map(|k| pool[k].0.clone());
                if let Some(d) = &drop {
                    self.gain(Card {
                        id: d.clone(),
                        lv: 1,
                    });
                }
                self.note(
                    "wave_held",
                    json!({"wave": wave, "bounty": bounty, "drop": drop}),
                );
                self.fx.push(json!({"wave": wave, "held": true, "target": (raid.target != usize::MAX).then_some(raid.target), "friendly": raid.target == usize::MAX, "bounty": bounty, "drop": drop, "report": raid.report}));
                if Self::big_raid(self.day) {
                    self.held_big_raid |= raid.target != usize::MAX;
                    self.boss_due += 1;
                    self.open_bosses();
                }
            }
        }
    }

    fn start_raid(&mut self) {
        let c = content();
        self.wave_no += 1;
        let target = self.wave_target(self.day);
        let attr = self.raid_lock.take().and_then(|(attr, _)| attr);
        self.raid = Some(Raid {
            attr,
            target: target.unwrap_or(usize::MAX),
            reached: false,
            earned: 0,
            sweep: target.is_some(),
            report: Vec::new(),
        });
        if !self.squads.last().is_some_and(|s| s.raid) {
            self.squads = self.planned_squads(self.day);
        }
        let k = self.squads.len() - 1;
        let roster = self.squads[k].kinds.clone();
        self.send_squad(k);
        let names: Vec<&str> = roster.iter().map(|&k| c.kinds[k].id.as_str()).collect();
        self.note("wave", json!({"wave": self.wave_no, "roster": names, "target": target.map(|r| self.rooms[r].no), "friendly": target.is_none()}));
        self.fx.push(json!({"wave": self.wave_no, "start": true, "roster": names, "target": target, "friendly": target.is_none()}));
    }

    /// 下一波（还没来）按哪个属性找房；结伴的波没有。
    pub fn next_attr(&self) -> Option<u8> {
        if self.wave_no + 1 < content().town.counter_from {
            return None;
        }
        self.main_attr()
    }

    fn retire_now(&mut self) {
        let c = content();
        let seen = self
            .seen
            .iter()
            .filter(|id| {
                c.rows.iter().any(|r| {
                    &r.id == *id && matches!(r.at, At::Enter | At::Meet | At::Adj | At::Pass)
                })
            })
            .count();
        // 恶名：见过的反应 + 扛住的讨伐 + 撑过的天数。
        // 恶名 = k × √(本局累计 ÷ 基数)：多赚 4 倍恶名翻倍（设计者 12-09 定平方根）。
        let (k, base) = c.meta.infamy;
        let infamy = (k as f64 * (self.earned.max(0) as f64 / base as f64).sqrt()).round() as i64;
        let _ = seen;
        let m = &mut self.meta;
        m.runs += 1;
        m.infamy += infamy;
        m.best_days = m.best_days.max(self.day);
        let mut unlocked = Vec::new();
        for card in &c.meta.cards {
            if unlocked.len() >= c.meta.cards_per_run {
                break;
            }
            let qualified = match &card.requires {
                UnlockRequirement::Reaction(row) => self.seen.contains(row),
                UnlockRequirement::HoldBigRaid => self.held_big_raid,
            };
            if qualified && !m.cards.contains(&card.id) {
                m.cards.push(card.id.clone());
                unlocked.push(card.id.clone());
            }
        }
        let v = json!({"seed": self.seed.to_string(), "waves": self.wave_no, "held": self.held, "days": self.day, "losses": self.losses, "seen": seen, "best": self.best, "earned": self.earned,
            "infamy": infamy, "beats": self.beats, "unlocked": unlocked, "meta": self.meta.shop(), "save": self.meta.clone()});
        self.note("retire", v.clone());
        self.fx.push(json!({"over": v.clone()}));
        self.over = Some(v);
    }

    /// 城里操作按天计价（fable 魔力评审 §4）：底价每天涨，今天每用一次再涨。
    fn deal_cost(&self, x: i64, n: u32) -> i64 {
        let c = content();
        cost((x, c.town.grow), self.day.saturating_sub(1) + n).max(1)
    }
    pub fn buyout_cost(&self, g: usize) -> i64 {
        let s = &self.shelves[g];
        self.deal_cost(content().town.buyout_x, self.deals.0) * (s.real + s.fake).max(1)
    }
    pub fn fake_cost(&self) -> i64 {
        self.deal_cost(content().town.fake_x, self.deals.1)
    }
    pub fn bribe_cost(&self) -> i64 {
        self.deal_cost(content().town.bribe_x, self.deals.2)
    }
    fn good_of(&self, attr: u8) -> Option<usize> {
        content().goods.iter().position(|g| g.attr == attr)
    }

    /// 买断铁匠铺里某属性的补给。
    pub fn buyout(&mut self, attr: u8) -> Result<(), String> {
        let g = self.good_of(attr).ok_or("bad")?;
        if !self.op_open("smithy") || self.shelves[g].real + self.shelves[g].fake == 0 {
            return Err("empty".into());
        }
        let k = self.buyout_cost(g);
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.deals.0 += 1;
        self.shelves[g].real = 0;
        self.shelves[g].fake = 0;
        self.note("buyout", json!({"good": content().goods[g].id}));
        Ok(())
    }

    /// 把架上的货全换成掉包货。
    pub fn fake(&mut self, attr: u8) -> Result<(), String> {
        let c = content();
        let g = self.good_of(attr).ok_or("bad")?;
        if !self.meta.has("fake") || c.goods[g].fake.is_none() || self.shelves[g].real == 0 {
            return Err("empty".into());
        }
        let k = self.fake_cost();
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.deals.1 += 1;
        let s = &mut self.shelves[g];
        s.fake += s.real;
        s.real = 0;
        self.note(
            "fake",
            json!({"good": c.goods[g].id, "fake": c.goods[g].fake}),
        );
        Ok(())
    }

    /// 收买公会：撕掉某属性的告示，热度清零，一阵不贴。
    pub fn bribe(&mut self, attr: u8) -> Result<(), String> {
        let c = content();
        if !self.op_open("guild") || (attr as usize) >= c.tags.len() || !self.notice(attr) {
            return Err("bad".into());
        }
        let k = self.bribe_cost();
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.deals.2 += 1;
        self.heat[attr as usize] = 0;
        self.bribed[attr as usize] = self.beats + c.town.bribe_for;
        self.note("bribe", json!({"attr": c.name(attr)}));
        Ok(())
    }

    // ---------- 卡 ----------

    /// 拿到的卡都进仓库。
    fn gain(&mut self, card: Card) {
        self.hand.push(card);
    }

    /// 包价：每档一个起价（按档位翻倍），这一档里每买一包涨一点；升档后从新起价算。
    /// 基础包现价（界面顶栏用）。
    pub fn pack_cost(&self) -> i64 {
        self.pack_price(0)
    }

    /// 每种包各涨各的价（fable 魔力评审 §3）：起价、每买一包涨几成都写在包上。
    pub fn pack_price(&self, p: usize) -> i64 {
        let c = content();
        let _ = (&c.pack_base, c.pack_cost, c.pack_each);
        cost(c.packs[p].cost, self.pbought.get(p).copied().unwrap_or(0))
    }

    /// 重抽这一组的价钱：该包现价的几成，今天每重抽一次再涨。
    pub fn reroll_cost(&self) -> Option<i64> {
        let c = content();
        let p = self.offer_pack?;
        Some(
            cost(
                (self.pack_price(p) * c.reroll.0 / 100, c.reroll.1),
                self.rerolls.1,
            )
            .max(1),
        )
    }

    // 第一夜即可试用初始流派包和第二档的入门卡；下一档卡仍按天开放。
    fn starter_theme(&self, p: usize) -> bool {
        let c = content();
        let pack = &c.packs[p];
        pack.attrs != 0
            && c.meta.start_packs.contains(&pack.id)
            && (self.day > 1 || self.day == 1 && self.phase == Phase::Night)
    }

    pub fn pack_open(&self, p: usize) -> bool {
        self.pack_owned(p)
            && (self.starter_theme(p)
                || self.pack_bought(p)
                || content().packs[p]
                    .open
                    .as_deref()
                    .is_none_or(|k| self.open(k)))
    }

    /// 局外买来的流派包：跟着 bought_open 一起开，卡池不受档位限制。
    fn pack_bought(&self, p: usize) -> bool {
        let c = content();
        !c.meta.start_packs.contains(&c.packs[p].id)
            && self.meta.has(&format!("pack_{}", c.packs[p].id))
            && c.meta.bought_open.as_deref().is_some_and(|k| self.open(k))
    }

    /// 这种包局外有了没有：开局就有的，或者在局外商店买过。
    pub fn pack_owned(&self, p: usize) -> bool {
        let c = content();
        let id = &c.packs[p].id;
        c.meta.start_packs.contains(id) || self.meta.has(&format!("pack_{id}"))
    }

    /// 这张卡能不能进卡池：前三档的基础卡一直能；之后的卡只要有一种收它的流派包局外有了就能，
    /// 不属于任何流派包的（比如带奖励的冒险者）也能。
    fn card_in_reach(&self, id: &str) -> bool {
        let c = content();
        // 普通卡人人有，稀有以上才跟局外的流派包走（fable 魔力评审 §2）。
        if c.card_rare(id) == 0 {
            return true;
        }
        if c.tiers
            .iter()
            .take(3)
            .any(|t| t.cards.iter().any(|x| x == id))
        {
            return true;
        }
        // 流派包＝有主题属性或只出通道的包（杂项包什么都收，不算）。
        let takers: Vec<usize> = (0..c.packs.len())
            .filter(|&p| c.packs[p].attrs != 0 || c.packs[p].only.is_some())
            .filter(|&p| self.pack_takes(p, id))
            .collect();
        takers.is_empty() || takers.iter().any(|&p| self.pack_owned(p))
    }

    fn pack_takes(&self, p: usize, id: &str) -> bool {
        let c = content();
        let pk = &c.packs[p];
        let pass = matches!(c.card(id), CardKind::Pass(_));
        if pk.only.as_deref() == Some("pass") {
            return pass;
        }
        if pass {
            return false;
        }
        let a = pk.attrs;
        a == 0 || (c.closure(c.card_tags(id)) & a != 0 && !matches!(c.card(id), CardKind::Foe(_)))
    }

    /// 能从这种包里抽到的卡：已解锁的各档里合这个包主题的。
    pub fn card_pool(&self, p: usize) -> Vec<(String, i32)> {
        let c = content();
        let mut v = Vec::new();
        let all = if self.pack_bought(p) {
            c.tiers.len()
        } else if self.starter_theme(p) {
            (self.tier + 1).max(2).min(c.tiers.len())
        } else {
            self.tier + 1
        };
        for (k, t) in c.tiers[..all].iter().enumerate() {
            for id in &t.cards {
                if !self.pack_takes(p, id)
                    || !self.card_unlocked(id)
                    || !self.card_in_reach(id)
                    || c.card_rare(id) > c.packs[p].max_rare
                {
                    continue;
                }
                let w = if k == self.tier { 3 } else { 2 };
                let w = if matches!(c.card(id), CardKind::Foe(_)) {
                    1
                } else {
                    w
                };
                v.push((id.clone(), w));
            }
        }
        v
    }

    /// 买一包：前几张按普通的权重抽，最后一张只出稀有以上（没有就照常抽）。
    pub fn buy_pack(&mut self, p: usize) -> Result<(), String> {
        let c = content();
        if !self.offer.is_empty() {
            return Err("offer".into());
        }
        if p >= c.packs.len() || !self.pack_open(p) {
            return Err("bad".into());
        }
        let k = self.pack_price(p);
        if self.magic < k {
            return Err("poor".into());
        }
        let pool = self.card_pool(p);
        if pool.is_empty() {
            return Err("bad".into());
        }
        self.magic -= k;
        let deck = self.stream(1, self.packs as u64);
        self.packs += 1;
        if let Some(n) = self.pbought.get_mut(p) {
            *n += 1;
        } else {
            self.pbought.resize(c.packs.len(), 0);
            self.pbought[p] += 1;
        }
        self.tier_packs += 1;
        self.roll_offer(p, deck);
        Ok(())
    }

    /// 重抽：三张都不要，花钱换一组（不算买包）。
    pub fn reroll(&mut self) -> Result<(), String> {
        let Some(p) = self.offer_pack.filter(|_| !self.offer.is_empty()) else {
            return Err("bad".into());
        };
        let k = self.reroll_cost().unwrap_or(0);
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        let deck = self.stream(8, self.rerolls.0 as u64);
        self.rerolls.0 += 1;
        self.rerolls.1 += 1;
        self.offer.clear();
        self.roll_offer(p, deck);
        Ok(())
    }

    fn roll_offer(&mut self, p: usize, mut deck: Rng) {
        let c = content();
        let pool = self.card_pool(p);
        let mut offer: Vec<Card> = Vec::new();
        if self.fresh {
            let t = &c.tiers[self.tier];
            let fresh: Vec<&String> = t
                .cards
                .iter()
                .filter(|id| self.pack_takes(p, id) && self.card_unlocked(id))
                .collect();
            if let Some(id) = deck.pick(&fresh) {
                offer.push(Card {
                    id: (*id).clone(),
                    lv: 1,
                });
                self.fresh = false;
            }
        }
        // 三张不重复；卡池不够三种，空位补功能卡。
        let mut kinds: Vec<&String> = pool.iter().map(|x| &x.0).collect();
        kinds.sort();
        kinds.dedup();
        let target = c.pack_size.min(kinds.len().max(offer.len()));
        let mut tries = 0;
        while offer.len() < target && tries < 60 {
            let last = offer.len() + 1 == c.pack_size && c.packs[p].last_rare;
            let rw = c.rare_w[usize::from(last)];
            let rk = self.rank.get(p).copied().unwrap_or(0) as i32;
            let mut w: Vec<i32> = pool
                .iter()
                .map(|x| {
                    let r = c.card_rare(&x.0).min(3);
                    x.1 * rw[r] * (1 + rk * r as i32)
                })
                .collect();
            if w.iter().all(|&x| x == 0) {
                w = pool
                    .iter()
                    .map(|x| x.1 * c.rare_w[0][c.card_rare(&x.0).min(3)])
                    .collect();
            }
            let Some(i) = deck.pick_weighted(&w) else {
                break;
            };
            tries += 1;
            if offer.iter().any(|x| x.id == pool[i].0) {
                continue;
            }
            offer.push(Card {
                id: pool[i].0.clone(),
                lv: 1,
            });
        }
        let mut utils: Vec<&String> = c.utils.iter().collect();
        deck.shuffle(&mut utils);
        for u in utils {
            if offer.len() >= c.pack_size {
                break;
            }
            offer.push(Card {
                id: u.clone(),
                lv: 1,
            });
        }
        deck.shuffle(&mut offer);
        self.offer = offer;
        self.offer_pack = Some(p);
    }

    pub fn pick(&mut self, k: usize) -> Result<(), String> {
        let c = content();
        if k >= self.offer.len() {
            return Err("bad".into());
        }
        // 只拿选中的那张，另外几张丢掉（设计者 12-09）。
        let offer = std::mem::take(&mut self.offer);
        let card = offer[k].clone();
        self.offer_pack = None;
        if let CardKind::Boss(d) = c.card(&card.id) {
            // 已有这只首领：升一级。
            if let Some(b) = self
                .rooms
                .iter_mut()
                .filter_map(|r| r.boss.as_mut())
                .find(|b| b.def == d)
            {
                b.lv += 1;
            } else if let Some(h) = self.hand.iter_mut().find(|x| x.id == card.id) {
                h.lv += 1;
            } else {
                self.gain(card);
            }
        } else {
            self.gain(card);
        }
        self.fx.push(json!({"kept": Vec::<String>::new()}));
        self.climb();
        self.open_bosses();
        Ok(())
    }

    /// 首领池：不属于哪一派的，加已解锁的流派包里的。
    pub fn boss_pool(&self) -> Vec<usize> {
        let c = content();
        (0..c.bosses.len())
            .filter(|&d| {
                let ps = &c.bosses[d].packs;
                ps.is_empty()
                    || ps.iter().any(|id| {
                        c.packs
                            .iter()
                            .position(|p| &p.id == id)
                            .is_some_and(|p| self.pack_owned(p))
                    })
            })
            .collect()
    }

    /// 排着的首领三选一（兽栏四选一），手上没有别的要选时开。
    fn open_bosses(&mut self) {
        let c = content();
        if self.boss_due == 0 || !self.offer.is_empty() {
            return;
        }
        let mut pool = self.boss_pool();
        if pool.is_empty() {
            self.boss_due = 0;
            return;
        }
        self.boss_due -= 1;
        self.stream(3, (self.day as u64) << 8 | self.boss_due as u64)
            .shuffle(&mut pool);
        let n = c.boss_offer + usize::from(self.meta.has("pen"));
        self.offer_pack = None;
        self.offer = pool
            .iter()
            .take(n)
            .map(|&d| Card {
                id: c.bosses[d].id.clone(),
                lv: 1,
            })
            .collect();
        self.fx.push(
            json!({"boss_offer": self.offer.iter().map(|x| x.id.clone()).collect::<Vec<_>>()}),
        );
    }

    /// 首领从一间房挪到另一间（目标房没有首领），名额按新位置算。
    pub fn boss_move(&mut self, a: usize, b: usize) -> Result<(), String> {
        if a == b
            || !self.usable(b)
            || self.rooms.get(a).is_none_or(|x| x.boss.is_none())
            || self.rooms[b].boss.is_some()
        {
            return Err("bad".into());
        }
        let d = self.rooms[a].boss.as_ref().unwrap().def;
        if self.boss_used(Some(a)) + self.boss_cost(b, d) > self.boss_cap() {
            return Err("cap".into());
        }
        self.rooms[b].boss = self.rooms[a].boss.take();
        self.default_tell(b);
        self.recover();
        Ok(())
    }

    /// 首领收回仓库。
    pub fn boss_back(&mut self, r: usize) -> Result<(), String> {
        let Some(b) = self.rooms.get_mut(r).and_then(|x| x.boss.take()) else {
            return Err("bad".into());
        };
        self.gain(Card {
            id: content().bosses[b.def].id.clone(),
            lv: b.lv,
        });
        self.recover();
        Ok(())
    }

    /// 魅魔夜里改说法：罩到的房里见过的 a 说成 b。
    pub fn charm(&mut self, r: usize, a: u8, b: u8) -> Result<(), String> {
        let c = content();
        if self.phase != Phase::Night
            || a == b
            || c.attr_mask & (1 << a) == 0
            || c.attr_mask & (1 << b) == 0
        {
            return Err("bad".into());
        }
        let Some(x) = self
            .rooms
            .get_mut(r)
            .and_then(|x| x.boss.as_mut())
            .filter(|x| c.bosses[x.def].tell)
        else {
            return Err("bad".into());
        };
        x.tell = Some((a, b));
        Ok(())
    }

    /// 魅魔摆下时默认的说法：罩到的房里最多的属性说成财宝。
    fn default_tell(&mut self, r: usize) {
        let c = content();
        let Some(d) = self.rooms[r]
            .boss
            .as_ref()
            .filter(|x| c.bosses[x.def].tell && x.tell.is_none())
            .map(|x| x.def)
        else {
            return;
        };
        let rooms = self.boss_range(r, d);
        let a = (0..c.tags.len() as u8)
            .filter(|&t| c.attr_mask & (1 << t) != 0 && t != c.t_gold)
            .map(|t| {
                (
                    rooms
                        .iter()
                        .map(|&x| self.cards_with(Some(x), t))
                        .sum::<usize>(),
                    t,
                )
            })
            .filter(|x| x.0 > 0)
            .max()
            .map(|x| x.1);
        if let Some(a) = a {
            self.rooms[r].boss.as_mut().unwrap().tell = Some((a, c.t_gold));
        }
    }

    /// 仓库里两张同名同级的叠成高一级的一张。
    pub fn merge(&mut self, h: usize) -> Result<(), String> {
        let Some(card) = self.hand.get(h).cloned() else {
            return Err("bad".into());
        };
        let Some(o) = (0..self.hand.len()).find(|&j| j != h && self.hand[j] == card) else {
            return Err("pair".into());
        };
        let (a, b) = (h.max(o), h.min(o));
        self.hand.remove(a);
        self.hand.remove(b);
        let lv = card.lv + 1;
        self.hand.push(Card {
            id: card.id.clone(),
            lv,
        });
        self.note("merge", json!({"card": card.id, "lv": lv}));
        self.fx.push(json!({"merge": card.id, "lv": lv}));
        Ok(())
    }

    /// 把仓库里一张卡叠到房里同名同级的那张上（slot = 99 是房型），那张升一级。
    pub fn stack(&mut self, h: usize, r: usize, slot: usize) -> Result<(), String> {
        let c = content();
        let Some(card) = self.hand.get(h).cloned() else {
            return Err("bad".into());
        };
        if r >= self.rooms.len() {
            return Err("bad".into());
        }
        let on = if slot == 99 {
            self.rooms[r]
                .rtype
                .map(|(t, lv)| (c.room_types[t].id.clone(), lv))
        } else {
            self.rooms[r]
                .furn
                .get(slot)
                .map(|&(f, lv)| (c.furniture[f].id.clone(), lv))
        };
        if on != Some((card.id.clone(), card.lv)) {
            return Err("pair".into());
        }
        self.hand.remove(h);
        let lv = card.lv + 1;
        if slot == 99 {
            let t = self.rooms[r].rtype.unwrap().0;
            self.rooms[r].rtype = Some((t, lv));
        } else {
            self.rooms[r].furn[slot].1 = lv;
            if c.furniture[self.rooms[r].furn[slot].0].tags & (1 << c.t_gold) != 0 {
                self.rooms[r].stock += 1;
            }
        }
        self.note("merge", json!({"card": card.id, "lv": lv}));
        self.fx.push(json!({"merge": card.id, "lv": lv, "room": r}));
        Ok(())
    }

    /// 把通道卡铺在两间相邻的房之间；原来的通道卡退回仓库。
    pub fn lay(&mut self, h: usize, a: usize, b: usize) -> Result<(), String> {
        let c = content();
        let Some(card) = self.hand.get(h).cloned() else {
            return Err("bad".into());
        };
        let CardKind::Pass(p) = c.card(&card.id) else {
            return Err("bad".into());
        };
        if a >= self.rooms.len()
            || b >= self.rooms.len()
            || !c.near(a).contains(&b)
            || !self.usable(a)
            || !self.usable(b)
        {
            return Err("bad".into());
        }
        let (a, b) = (a.min(b), a.max(b));
        self.hand.remove(h);
        self.unlay(a, b);
        self.edges.push((a, b, p, card.lv));
        Ok(())
    }

    /// 把两间房之间的通道改回原样，通道卡退回仓库。
    pub fn unlay(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (a.min(b), a.max(b));
        if let Some(k) = self.edges.iter().position(|e| e.0 == a && e.1 == b) {
            let e = self.edges.remove(k);
            self.gain(Card {
                id: content().passes[e.2].id.clone(),
                lv: e.3,
            });
            return true;
        }
        false
    }

    /// 打出仓库里一张卡：家具进房间的空位，房型换掉房间外壳，奖励敌人马上进门。
    pub fn play(&mut self, h: usize, r: usize) -> Result<(), String> {
        let c = content();
        if h >= self.hand.len() {
            return Err("bad".into());
        }
        let card = self.hand[h].clone();
        match c.card(&card.id) {
            CardKind::Foe(k) => {
                if self.advs.len() >= c.max_inside + 2 {
                    return Err("crowd".into());
                }
                self.hand.remove(h);
                self.spawn(k, false);
                self.note("call", json!({"kind": card.id}));
            }
            CardKind::Pass(_) => return Err("way".into()),
            CardKind::Boss(d) => {
                if r >= self.rooms.len() || !self.usable(r) || self.rooms[r].boss.is_some() {
                    return Err("bad".into());
                }
                if self.boss_used(None) + self.boss_cost(r, d) > self.boss_cap() {
                    return Err("cap".into());
                }
                self.hand.remove(h);
                self.rooms[r].boss = Some(BossAt {
                    def: d,
                    lv: card.lv,
                    dmg: 0,
                    down: false,
                    quiet: false,
                    tell: None,
                });
                self.default_tell(r);
                self.recover();
                self.fx.push(json!({"boss_placed": card.id, "room": r}));
            }
            CardKind::Util(u) => {
                match c.utils[u].as_str() {
                    "expand" => {
                        if !self.usable(r) || self.rooms[r].extra >= c.expand_max {
                            return Err("bad".into());
                        }
                        self.rooms[r].extra += 1;
                    }
                    "upgrade" => {
                        if !self.usable(r) {
                            return Err("bad".into());
                        }
                        // 升房里等级最低的一张。
                        let room = &mut self.rooms[r];
                        let low = room
                            .furn
                            .iter_mut()
                            .map(|f| &mut f.1)
                            .chain(room.rtype.as_mut().map(|t| &mut t.1))
                            .min_by_key(|x| **x);
                        let Some(lv) = low else {
                            return Err("bad".into());
                        };
                        *lv += 1;
                    }
                    _ => return Err("bad".into()),
                }
                self.hand.remove(h);
                self.fx.push(json!({"util": c.utils[u], "room": r}));
                return Ok(());
            }
            CardKind::Furn(f) => {
                if r >= self.rooms.len() || !self.usable(r) {
                    return Err("bad".into());
                }
                if self.rooms[r].furn.len() >= self.slots(r) {
                    return Err(format!("full:{}", self.slots(r)));
                }
                self.hand.remove(h);
                self.rooms[r].furn.push((f, card.lv));
                if c.furniture[f].tags & (1 << c.t_gold) != 0 {
                    self.rooms[r].stock += card.lv as i64;
                }
            }
            CardKind::Room(t) => {
                if r >= self.rooms.len() || !self.usable(r) {
                    return Err("bad".into());
                }
                self.hand.remove(h);
                if let Some((old, lv)) = self.rooms[r].rtype.take() {
                    self.gain(Card {
                        id: c.room_types[old].id.clone(),
                        lv,
                    });
                }
                self.rooms[r].rtype = Some((t, card.lv));
                while self.rooms[r].furn.len() > self.slots(r) {
                    let (f, lv) = self.rooms[r].furn.pop().unwrap();
                    self.gain(Card {
                        id: c.furniture[f].id.clone(),
                        lv,
                    });
                }
                let cap = self.chests(r);
                self.rooms[r].stock = self.rooms[r].stock.min(cap);
            }
        }
        Ok(())
    }

    /// 用手牌替换指定家具。先检查全部条件，退回原件后保持槽位顺序。
    fn replace_furniture(&mut self, h: usize, r: usize, slot: usize) -> Result<(), String> {
        let c = content();
        let card = self.hand.get(h).ok_or("bad")?;
        let CardKind::Furn(f) = c.card(&card.id) else {
            return Err("bad".into());
        };
        if r >= self.rooms.len() || !self.usable(r) || slot >= self.rooms[r].furn.len() {
            return Err("bad".into());
        }
        let new = (f, card.lv);
        self.take_back(r, slot)?;
        self.hand.remove(h);
        self.rooms[r].furn.insert(slot, new);
        if c.furniture[f].tags & (1 << c.t_gold) != 0 {
            self.rooms[r].stock += i64::from(new.1);
        }
        Ok(())
    }

    /// 把房里的一件家具收回手里（slot = 99 收回房型）。
    pub fn take_back(&mut self, r: usize, slot: usize) -> Result<(), String> {
        let c = content();
        if r >= self.rooms.len() {
            return Err("bad".into());
        }
        if slot == 99 {
            let Some((t, lv)) = self.rooms[r].rtype.take() else {
                return Err("bad".into());
            };
            self.gain(Card {
                id: c.room_types[t].id.clone(),
                lv,
            });
            while self.rooms[r].furn.len() > self.slots(r) {
                let (f, lv) = self.rooms[r].furn.pop().unwrap();
                self.gain(Card {
                    id: c.furniture[f].id.clone(),
                    lv,
                });
            }
        } else {
            if slot >= self.rooms[r].furn.len() {
                return Err("bad".into());
            }
            let (f, lv) = self.rooms[r].furn.remove(slot);
            self.gain(Card {
                id: c.furniture[f].id.clone(),
                lv,
            });
        }
        let cap = self.chests(r);
        self.rooms[r].stock = self.rooms[r].stock.min(cap);
        Ok(())
    }

    /// 打出这张卡后，这间房会多出哪些见过的进房反应（预览用）。
    pub fn preview(&self, h: usize, r: usize) -> Vec<String> {
        let c = content();
        let Some(card) = self.hand.get(h) else {
            return vec![];
        };
        if r >= self.rooms.len() || !self.usable(r) {
            return vec![];
        }
        let add = match c.card(&card.id) {
            CardKind::Foe(_) | CardKind::Pass(_) | CardKind::Util(_) => return vec![],
            CardKind::Boss(d) => c.bosses[d].tags,
            CardKind::Furn(f) => c.furniture[f].tags,
            CardKind::Room(t) if self.rooms[r].rtype == Some((t, card.lv)) => return vec![],
            CardKind::Room(t) => c.room_types[t].tags,
        };
        let before = self.room_mask(r);
        let after = c.closure(self.room_raw(r, add));
        c.rows
            .iter()
            .filter(|row| row.at == At::Enter && row.room != 0)
            .filter(|row| {
                after & row.room == row.room
                    && after & row.not_room == 0
                    && !(before & row.room == row.room && before & row.not_room == 0)
            })
            .map(|row| row.id.clone())
            .collect()
    }

    fn offered_upgrade(&self, card: &Card) -> Option<u32> {
        let c = content();
        if let CardKind::Boss(def) = c.card(&card.id) {
            // 和 pick 一样，首领优先升级已摆放的同名首领，不要求同级。
            return self
                .rooms
                .iter()
                .filter_map(|r| r.boss.as_ref())
                .find(|b| b.def == def)
                .map(|b| b.lv + 1)
                .or_else(|| self.hand.iter().find(|h| h.id == card.id).map(|h| h.lv + 1));
        }
        let placed_pair = self.rooms.iter().any(|r| match c.card(&card.id) {
            CardKind::Furn(f) => r.furn.contains(&(f, card.lv)),
            CardKind::Room(t) => r.rtype == Some((t, card.lv)),
            _ => false,
        });
        (self.hand.contains(card) || placed_pair).then_some(card.lv + 1)
    }

    /// 用同一种来客试进一间房，沿用正常通道和进房反应；不预演一整天。
    fn offer_reactions(&self, r: usize, from: Option<usize>, kind: usize) -> Vec<usize> {
        let mut g = self.clone();
        g.spawn(kind, false);
        let i = g.advs.len() - 1;
        if let Some(from) = from {
            g.advs[i].visited = vec![from];
            g.advs[i].route = vec![Self::center(from)];
            g.walk_to(i, r);
        } else {
            g.advs[i].visited = vec![r];
            g.advs[i].route = vec![Self::center(r)];
        }
        g.advs[i].pos = g.advs[i].route.len() - 1;
        g.advs[i].room = Some(r);
        g.advs[i].steps = 1;
        g.settle(i, r);
        g.advs[i].fired.clone()
    }

    /// 只有合摆后真正触发、原布局及单放此卡均没有的反应才给角标。
    /// 只在三选一期间调用，不改变库存、随机流或实际来客。
    fn offer_synergy(&self, card: &Card) -> Option<(&'static str, usize)> {
        let c = content();
        let kind = c.card(&card.id);
        if !matches!(
            kind,
            CardKind::Furn(_) | CardKind::Room(_) | CardKind::Boss(_) | CardKind::Pass(_)
        ) {
            return None;
        }
        if matches!(kind, CardKind::Boss(_)) && self.offered_upgrade(card).is_some() {
            return None;
        }
        for (r, room) in self.rooms.iter().enumerate() {
            if !self.usable(r) {
                continue;
            }
            let has_cards =
                |room: &Room| !room.furn.is_empty() || room.rtype.is_some() || room.boss.is_some();
            let neighbors: Vec<_> = c
                .near(r)
                .into_iter()
                .filter(|&n| self.open_way(r, n) && has_cards(&self.rooms[n]))
                .collect();
            if !has_cards(room) && neighbors.is_empty() {
                continue;
            }
            let approaches = if matches!(kind, CardKind::Pass(_)) {
                c.near(r)
                    .into_iter()
                    .filter(|&n| self.usable(n))
                    .map(Some)
                    .collect()
            } else {
                vec![None]
            };
            // 满房可换走一个槽位；同种同级的家具只需试一次。
            let slots: Vec<_> =
                if matches!(kind, CardKind::Furn(_)) && room.furn.len() >= self.slots(r) {
                    room.furn
                        .iter()
                        .enumerate()
                        .filter(|(slot, item)| !room.furn[..*slot].contains(item))
                        .map(|(slot, _)| Some(slot))
                        .collect()
                } else {
                    vec![None]
                };
            for (from, slot) in approaches
                .into_iter()
                .flat_map(|from| slots.iter().map(move |&slot| (from, slot)))
            {
                // 三组对照都先移除被换走的卡，避免把拆卡本身触发的变化算为联动。
                let mut cleared;
                let baseline = if let Some(slot) = slot {
                    cleared = self.clone();
                    if cleared.take_back(r, slot).is_err() {
                        continue;
                    }
                    &cleared
                } else {
                    self
                };
                let place = |g: &mut Game| {
                    let h = g.hand.len();
                    g.gain(card.clone());
                    match from {
                        Some(n) => g.lay(h, n, r),
                        None => g.play(h, r),
                    }
                };
                let mut combined = baseline.clone();
                if place(&mut combined).is_err() || from.is_some_and(|n| !combined.open_way(n, r)) {
                    continue;
                }
                let before_mask = baseline.room_mask(r);
                let after_mask = combined.room_mask(r);
                for &n in &neighbors {
                    let other = self.room_mask(n);
                    for row in c.rows.iter().filter(|row| row.at == At::Adj) {
                        let matches = |mask| {
                            Self::adjacent_tags_match(row, mask, other)
                                || Self::adjacent_tags_match(row, other, mask)
                        };
                        if matches(after_mask) && !matches(before_mask) {
                            return Some((&row.id, r));
                        }
                    }
                }
                if !has_cards(room) {
                    continue;
                }
                let mut solo = baseline.clone();
                let bare = &mut solo.rooms[r];
                bare.furn.clear();
                bare.rtype = None;
                bare.boss = None;
                bare.stock = 0;
                bare.mobs.clear();
                solo.recover();
                if place(&mut solo).is_err() {
                    continue;
                }
                for (k, visitor) in c.kinds.iter().enumerate() {
                    if visitor.foe.is_some()
                        || !c.tiers[..=self.tier]
                            .iter()
                            .any(|t| t.kinds.contains(&visitor.id))
                    {
                        continue;
                    }
                    let after = combined.offer_reactions(r, from, k);
                    if after.is_empty() {
                        continue;
                    }
                    let before = baseline.offer_reactions(r, from, k);
                    if after.iter().all(|row| before.contains(row)) {
                        continue;
                    }
                    let alone = solo.offer_reactions(r, from, k);
                    if let Some(&row) = after
                        .iter()
                        .find(|row| !before.contains(row) && !alone.contains(row))
                    {
                        return Some((&c.rows[row].id, r));
                    }
                }
            }
        }
        None
    }

    /// 这张手牌摆进每间房，明天收成比现在多多少、讨伐守不守得住（夜里用；摆不进的房 = null）。
    pub fn gain_map(&self, h: usize) -> Vec<Value> {
        if self.phase != Phase::Night || h >= self.hand.len() {
            return vec![];
        }
        let card = &self.hand[h];
        let kind = content().card(&card.id);
        let furniture = matches!(kind, CardKind::Furn(_));
        let mut baseline = None;
        (0..self.rooms.len())
            .map(|r| {
                if !self.usable(r) || (furniture && self.rooms[r].furn.len() >= self.slots(r)) {
                    return Value::Null;
                }
                let mut t = self.clone();
                t.fx.clear();
                let placed = match kind {
                    CardKind::Room(id) if t.rooms[r].rtype == Some((id, card.lv)) => {
                        t.stack(h, r, 99)
                    }
                    _ => t.play(h, r),
                };
                if placed.is_err() {
                    return Value::Null;
                }
                t.recover();
                let (now, held) = *baseline.get_or_insert_with(|| self.tomorrow(None));
                let (v, hd) = t.tomorrow(None);
                json!({"delta": v - now, "held": hd, "was": held})
            })
            .collect()
    }

    pub fn relic_cost(&self) -> i64 {
        cost(content().relic_cost, self.relics)
    }

    pub fn relic(&mut self, r: usize, target: usize, tag: u8) -> Result<(), String> {
        let c = content();
        if !self.open("relic")
            || r >= self.rooms.len()
            || target >= self.rooms.len()
            || c.attr_mask & (1 << tag) == 0
        {
            return Err("bad".into());
        }
        let k = self.relic_cost();
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.relics += 1;
        self.rooms[r].relic = Some((target, tag));
        Ok(())
    }

    pub fn clear_relic(&mut self, r: usize) -> Result<(), String> {
        if r >= self.rooms.len() {
            return Err("bad".into());
        }
        self.rooms[r].relic = None;
        Ok(())
    }

    pub fn dig(&mut self, r: usize) -> Result<(), String> {
        if !self.can_dig(r) {
            return Err("bad".into());
        }
        let k = self.dig_cost();
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.digs += 1;
        let no = self.rooms.iter().map(|x| x.no).max().unwrap_or(0) + 1;
        self.rooms[r].dug = true;
        self.rooms[r].no = no;
        self.note("dug", json!({"no": no}));
        Ok(())
    }

    /// 两间房整间对调（房型、家具、财宝、遗物都跟着走，传闻里说的房也跟着换）。通道留在原地。
    pub fn swap_room(&mut self, a: usize, b: usize) -> Result<(), String> {
        if !true || a == b || !self.usable(a) || !self.usable(b) {
            return Err("bad".into());
        }
        self.rooms.swap(a, b);
        let m = |r: usize| {
            if r == a {
                b
            } else if r == b {
                a
            } else {
                r
            }
        };
        for room in self.rooms.iter_mut() {
            if let Some((t, tag)) = room.relic {
                room.relic = Some((m(t), tag));
            }
        }
        let fix = |v: &mut Vec<Claim>| {
            for cl in v.iter_mut() {
                cl.room = m(cl.room);
            }
        };
        fix(&mut self.pool);
        for x in self.advs.iter_mut() {
            fix(&mut x.beliefs);
            fix(&mut x.mem);
        }
        if let Some(r) = self.raid.as_mut() {
            r.target = m(r.target);
        }
        self.lord = self.lord.map(m);
        self.note(
            "swap",
            json!({"a": self.rooms[b].no, "b": self.rooms[a].no}),
        );
        Ok(())
    }

    /// 两条通道上的卡对调（没铺卡的通道算通着的空位）。
    pub fn swap_edge(&mut self, e1: (usize, usize), e2: (usize, usize)) -> Result<(), String> {
        let c = content();
        let ok = |(a, b): (usize, usize)| {
            a < self.rooms.len()
                && b < self.rooms.len()
                && c.near(a).contains(&b)
                && self.usable(a)
                && self.usable(b)
        };
        let k1 = (e1.0.min(e1.1), e1.0.max(e1.1));
        let k2 = (e2.0.min(e2.1), e2.0.max(e2.1));
        if !ok(k1) || !ok(k2) || k1 == k2 {
            return Err("bad".into());
        }
        for e in self.edges.iter_mut() {
            if (e.0, e.1) == k1 {
                (e.0, e.1) = k2;
            } else if (e.0, e.1) == k2 {
                (e.0, e.1) = k1;
            }
        }
        Ok(())
    }

    /// 挪卡：房 a 第 sa 位的卡挪到房 b 第 sb 位（99 = 房型）。那一位有卡就对换，是空位就放进去。
    pub fn move_card(&mut self, a: usize, sa: usize, b: usize, sb: usize) -> Result<(), String> {
        let c = content();
        if !self.usable(a) || !self.usable(b) {
            return Err("bad".into());
        }
        let caps = (self.chests(a), self.chests(b));
        if sa == 99 || sb == 99 {
            if sa != sb || self.rooms[a].rtype.is_none() || a == b {
                return Err("bad".into());
            }
            let ta = self.rooms[a].rtype.take();
            let tb = self.rooms[b].rtype.take();
            self.rooms[a].rtype = tb;
            self.rooms[b].rtype = ta;
            for r in [a, b] {
                while self.rooms[r].furn.len() > self.slots(r) {
                    let (f, lv) = self.rooms[r].furn.pop().unwrap();
                    self.gain(Card {
                        id: c.furniture[f].id.clone(),
                        lv,
                    });
                }
            }
        } else {
            if sa >= self.rooms[a].furn.len() {
                return Err("bad".into());
            }
            if a == b {
                let n = self.rooms[a].furn.len();
                if sb < n {
                    self.rooms[a].furn.swap(sa, sb);
                } else {
                    let x = self.rooms[a].furn.remove(sa);
                    self.rooms[a].furn.push(x);
                }
                return Ok(());
            }
            if sb < self.rooms[b].furn.len() {
                let x = self.rooms[a].furn[sa];
                self.rooms[a].furn[sa] = self.rooms[b].furn[sb];
                self.rooms[b].furn[sb] = x;
            } else {
                if self.rooms[b].furn.len() >= self.slots(b) {
                    return Err(format!("full:{}", self.slots(b)));
                }
                let x = self.rooms[a].furn.remove(sa);
                self.rooms[b].furn.push(x);
            }
        }
        // 财宝跟着宝箱走：少了的房扣到上限，多了的房补上。
        for (r, before) in [(a, caps.0), (b, caps.1)] {
            let cap = self.chests(r);
            let room = &mut self.rooms[r];
            room.stock = (room.stock + (cap - before).max(0)).min(cap);
        }
        Ok(())
    }

    /// 白天每隔几拍来一个人（招揽去掉了，设计者 12-09：以后并进地面建筑）。
    pub fn arrive_every(&self) -> u64 {
        content().arrive_every.max(1)
    }
    pub fn expand_cost(&self) -> i64 {
        cost(content().expand_cost, self.expands)
    }
    pub fn rank_cost(&self, p: usize) -> i64 {
        let _ = p;
        cost(content().rank_cost, self.rank.get(p).copied().unwrap_or(0))
    }
    /// 花魔力扩建：这间房多一个家具位。
    pub fn expand(&mut self, r: usize) -> Result<(), String> {
        let c = content();
        if !self.usable(r) || self.rooms[r].extra >= c.expand_max {
            return Err("bad".into());
        }
        let k = self.expand_cost();
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.expands += 1;
        self.rooms[r].extra += 1;
        Ok(())
    }
    /// 招揽降一级（不退魔力），来人太密反而亏时用；之后再升按原价。
    /// 花魔力给某种卡包升一阶：稀有的卡更常出。
    pub fn rank_up(&mut self, p: usize) -> Result<(), String> {
        if p >= content().packs.len() || !self.pack_open(p) || self.rank[p] >= 3 {
            return Err("bad".into());
        }
        let k = self.rank_cost(p);
        if self.magic < k {
            return Err("poor".into());
        }
        self.magic -= k;
        self.rank[p] += 1;
        Ok(())
    }

    /// 已解锁的属性：已解锁的卡和冒险者身上带的。
    pub fn open_attrs(&self) -> u64 {
        let c = content();
        let mut m = 0;
        for t in &c.tiers[..=self.tier] {
            for id in &t.cards {
                m |= c.closure(c.card_tags(id));
            }
            for k in &t.kinds {
                if let Some(kind) = c.kinds.iter().find(|x| &x.id == k) {
                    m |= c.closure(kind.tags);
                }
            }
        }
        m & c.attr_mask
    }
}

// ---------- 画面 ----------

/// 今天（或预演里明天）的小队：成员、目标、状态；预演时带每队收成。
fn squads_json(g: &Game, ends: Option<&BTreeMap<u32, (i64, &'static str)>>) -> Value {
    let c = content();
    json!(g.squads.iter().enumerate().map(|(k, s)| {
        let total: i64 = ends.map_or(0, |e| s.ids.iter().filter_map(|id| e.get(id)).map(|x| x.0).sum());
        json!({"i": k, "raid": s.raid, "kinds": s.kinds.iter().map(|&x| c.kinds[x].id.clone()).collect::<Vec<_>>(),
            "ids": s.ids, "state": s.state, "goal": s.goal.map(|x| json!({"room": x.0, "tag": c.tags[x.1 as usize]})),
            "lost": s.lost, "retreat": s.retreat, "visited": s.visited, "total": total})
    }).collect::<Vec<_>>())
}

pub fn view(g: &Game) -> Value {
    render_view(g, None)
}

// 快进的连续 step 只补已挖房间和新增日志。所有玩家操作仍返回完整局面。
fn render_view(g: &Game, since_beat: Option<u64>) -> Value {
    let c = content();
    let tn = |t: u8| c.name(t).to_string();
    let tl = |m: u64| {
        (0..c.tags.len() as u8)
            .filter(|t| m & (1 << t) != 0)
            .map(tn)
            .collect::<Vec<_>>()
    };
    let rooms: Vec<Value> = (0..g.rooms.len())
        .map(|r| {
            let room = &g.rooms[r];
            if since_beat.is_some() && !room.dug {
                return Value::Null;
            }
            let raw = g.room_raw(r, 0);
            json!({
                "no": room.no, "x": c.lot_xy(r).0, "y": c.lot_xy(r).1, "zone": c.zone(r),
                "rtype": room.rtype.map(|(t, lv)| json!({"id": c.room_types[t].id, "lv": lv})),
                "furn": room.furn.iter().map(|&(f, lv)| json!({"id": c.furniture[f].id, "lv": lv})).collect::<Vec<_>>(),
                "attrs": tl(raw & c.attr_mask),
                "tags": tl(c.closure(raw)),
                "stock": room.stock, "cap": g.chests(r),
                "off": room.off.iter().map(|o| json!({"tag": tn(o.0), "left": o.1 - g.beats})).collect::<Vec<_>>(),
                "on": room.on.iter().map(|o| json!({"tag": tn(o.0), "left": o.1 - g.beats})).collect::<Vec<_>>(),
                "relic": room.relic.map(|(t, tag)| json!({"room": t, "tag": tn(tag)})),
                "slots": g.slots(r), "extra": room.extra, "usable": g.usable(r), "can_dig": g.can_dig(r), "depth": c.depth(r),
                "mobs": room.furn.iter().map(|&(f, _)| (c.furniture[f].hp > 0).then(|| {
                    let hp = g.mob_hp(r, f);
                    let m = room.mobs.iter().find(|m| m.0 == f);
                    json!({"hp": hp, "dmg": m.map_or(0, |m| m.1), "down": m.filter(|m| m.2 > g.beats).map(|m| m.2 - g.beats)})
                })).collect::<Vec<_>>(),
                "boss": room.boss.as_ref().map(|b| json!({"id": c.bosses[b.def].id, "lv": b.lv, "hp": if b.down { 0 } else { (b.hp() - b.dmg).max(0) }, "max_hp": b.hp(), "dmg": b.dmg, "down": b.down, "quiet": b.quiet,
                    "tell": b.tell.map(|(x, y)| [tn(x), tn(y)]), "range": g.boss_range(r, b.def), "cost": g.boss_cost(r, b.def), "attrs": tl(c.bosses[b.def].tags)})),
                "rite": {"on": tl(room.rite_on), "off": tl(room.rite_off)},
                "feed_cost": g.feed_cost(r),
                "under": g.cover.get(r).map(|v| v.iter().filter(|&&b| g.rooms[b].boss.as_ref().is_some_and(|x| !x.down && !x.quiet)).copied().collect::<Vec<_>>()).unwrap_or_default(),
            })
        })
        .collect();
    let claim = |cl: &Claim| json!({"room": cl.room, "tag": tn(cl.tag), "holds": cl.holds, "relic": cl.relic, "planted": cl.planted});
    let advs: Vec<Value> = (0..g.advs.len())
        .map(|i| {
            let a = &g.advs[i];
            let (x, y) = a.route[a.pos];
            json!({
                "id": a.id, "kind": c.kinds[a.kind].id, "x": x, "y": y, "heading": a.heading(), "back": a.back,
                "st": a.st.iter().map(|s| json!([tn(s.0), s.1])).collect::<Vec<_>>(),
                "ready": tl(a.ready),
                "beliefs": a.beliefs.iter().map(claim).collect::<Vec<_>>(),
                "next": if a.back { vec![] } else { g.choices(i) }, "visited": a.visited,
                "base": a.base, "mult": a.mult, "room": a.room,
                "rows": a.fired.iter().map(|&r| c.rows[r].id.clone()).collect::<Vec<_>>(),
                "foe": c.kinds[a.kind].foe.is_some(),
                "home": a.home, "raid": a.raid, "steps": a.steps, "who": persona_json(a), "squad": a.squad,
                "goods": a.goods.iter().map(|&(k, f)| if f { c.goods[k].fake.clone().unwrap_or_default() } else { c.goods[k].id.clone() }).collect::<Vec<_>>(),
            })
        })
        .collect();
    let day = g.next_raid_day().unwrap_or(g.day);
    let planned;
    let squads = if g.phase == Phase::Night {
        planned = g.planned_squads(day);
        &planned
    } else {
        &g.squads
    };
    let kinds = |s: &Squad| {
        s.kinds
            .iter()
            .map(|&k| c.kinds[k].id.as_str())
            .collect::<Vec<_>>()
    };
    let roster = squads
        .iter()
        .find(|s| s.raid)
        .map(kinds)
        .unwrap_or_default();
    let target = g.wave_target(day);

    let open = g.open_attrs();
    let codex: Vec<Value> = c
        .rows
        .iter()
        .filter(|r| matches!(r.at, At::Enter | At::Meet | At::Adj | At::Pass))
        .filter(|r| r.attrs & !open == 0 && (r.attrs != 0 || g.seen.contains(&r.id)))
        .filter(|r| r.at != At::Pass || c.passes.iter().any(|p| g.open(&p.id) && c.closure(p.tags) & r.room == r.room))
        .map(|r| json!({"id": r.id, "seen": g.seen.contains(&r.id), "attrs": tl(r.attrs), "dur": r.dur, "x": if r.die {c.end_x.1} else if r.flee {c.end_x.0} else {r.mult_x}}))
        .collect();
    let card = |x: &Card| {
        let kind = match c.card(&x.id) {
            CardKind::Furn(_) => "furn",
            CardKind::Room(_) => "room",
            CardKind::Foe(_) => "foe",
            CardKind::Pass(_) => "pass",
            CardKind::Util(_) => "util",
            CardKind::Boss(_) => "boss",
        };
        let slots = match c.card(&x.id) {
            CardKind::Room(t) => c.room_types[t].slots + x.lv as usize - 1,
            _ => 0,
        };
        // 这张卡的标签能接上哪些反应（房里要有它的行）。
        let m = c.closure(c.card_tags(&x.id));
        let reacts: Vec<String> = c
            .rows
            .iter()
            .filter(|r| {
                matches!(r.at, At::Enter | At::Pass | At::Adj | At::Meet)
                    && r.on_by.is_none()
                    && r.room != 0
                    && r.room & m != 0
            })
            .map(|r| r.id.clone())
            .collect();
        json!({"id": x.id, "lv": x.lv, "kind": kind, "rare": c.card_rare(&x.id), "attrs": tl(c.closure(c.card_tags(&x.id)) & (c.attr_mask | 1 << c.tag("greedy") | 1 << c.tag("wary") | 1 << c.tag("brave") | 1 << c.tag("timid"))), "slots": slots, "reacts": reacts})
    };
    let catalog: Vec<Value> = {
        let mut ids: Vec<String> = Vec::new();
        for t in &c.tiers {
            ids.extend(t.cards.iter().cloned());
        }
        ids.iter().map(|id| {
                let kind = match c.card(id) { CardKind::Furn(_) => "furn", CardKind::Room(_) => "room", CardKind::Foe(_) => "foe", CardKind::Pass(_) => "pass", CardKind::Util(_) => "util", CardKind::Boss(_) => "boss" };
                let placed = g.rooms.iter().map(|r| r.furn.iter().filter(|f| &c.furniture[f.0].id == id).count() + usize::from(r.rtype.is_some_and(|t| &c.room_types[t.0].id == id))).sum::<usize>()
                    + g.edges.iter().filter(|e| &c.passes[e.2].id == id).count();
                json!({"id": id, "kind": kind, "rare": c.card_rare(id), "open": g.open(id), "owned": g.hand.iter().filter(|x| &x.id == id).count(), "placed": placed,
                    "packs": (0..c.packs.len()).filter(|&p| g.pack_open(p) && g.open(id) && g.pack_takes(p, id)).map(|p| c.packs[p].id.clone()).collect::<Vec<_>>()})
            }).collect::<Vec<_>>()
    };
    let next = c.tiers.get(g.tier + 1).and_then(|t| t.need.clone());
    json!({
        "w": c.w, "h": c.h, "cols": c.cols, "rows": c.grid_rows, "entry": c.entry, "zone_rows": c.zone_rows, "stairs_x": c.stairs_x(),
        "zones": (0..c.zones()).map(|z| g.zone_open(z)).collect::<Vec<_>>(),
        "zone_tier": (0..c.zones()).map(|_| Some(0)).collect::<Vec<_>>(),
        "swap_open": g.open("swap"),
        "edges": g.edges.iter().map(|e| json!({"a": e.0, "b": e.1, "id": c.passes[e.2].id, "lv": e.3, "block": c.passes[e.2].block, "attrs": tl(c.passes[e.2].tags)})).collect::<Vec<_>>(), "dig_cost": g.dig_cost(),
        "adj": (0..g.rooms.len()).flat_map(|a| c.near(a).into_iter().filter(move |&b| b > a).map(move |b| (a, b))).filter(|&(a, b)| g.usable(a) && g.usable(b)).collect::<Vec<_>>(),
        "packs": (0..c.packs.len()).map(|p| json!({"id": c.packs[p].id, "price": g.pack_price(p), "rank": g.rank.get(p).copied().unwrap_or(0), "rank_cost": g.rank_cost(p), "open": g.pack_open(p), "attrs": tl(c.packs[p].attrs), "cards": g.card_pool(p).iter().map(|x| x.0.clone()).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "catalog": catalog,
        "variety_bonus": c.variety_bonus, "raid_bounty": c.town.raid_bounty(g.day),
        "repeat_base_limit": c.repeat_base_limit, "grave_at": c.grave_at, "end_x": [c.end_x.0, c.end_x.1, c.end_x.2], "grace_days": c.town.grace_days, "boss_cap": g.boss_cap(), "boss_used": g.boss_used(None), "boss_due": g.boss_due, "boss_pool": g.boss_pool().iter().map(|&d| c.bosses[d].id.clone()).collect::<Vec<_>>(),
        "flat": g.flat_count(), "flat_need": c.flat, "need_seen": next.as_ref().is_none_or(|n| g.seen.contains(n)),
        "beats": g.beats, "magic": g.magic, "earned": g.earned, "best": g.best, "walks": g.walks,
        "rooms": rooms, "advs": advs,
        "pool": g.pool.iter().map(claim).collect::<Vec<_>>(),
        "town": {
            "facilities": c.town.facilities.iter().map(|f| json!({"id": f.0, "x": f.1, "open": g.facility_open(&f.0), "ops": g.op_open(&f.0)})).collect::<Vec<_>>(),
            "gate_x": c.stairs_x() - c.town.gate,
            "fake_open": g.meta.has("fake"),
        },
        "goods": (0..c.goods.len()).filter(|&k| g.stocked(k) || g.shelves[k].real + g.shelves[k].fake > 0).map(|k| {
            let gd = &c.goods[k];
            let sh = &g.shelves[k];
            json!({"id": gd.id, "attr": tn(gd.attr), "stock": sh.real + sh.fake, "fake": sh.fake, "fake_id": gd.fake,
                "exposed_left": sh.exposed.saturating_sub(g.beats), "buyout_cost": g.buyout_cost(k), "fake_cost": g.fake_cost()})
        }).collect::<Vec<_>>(),
        "notices": (0..c.tags.len() as u8).filter(|&t| g.notice(t) || g.bribed[t as usize] > g.beats).map(|t| json!({
            "attr": tn(t), "heat": g.heat[t as usize], "up": g.notice(t),
            "counter": c.counters.iter().find(|x| x.0 == t).map(|x| c.kinds[x.1].id.clone()),
            "bribed_left": g.bribed[t as usize].saturating_sub(g.beats)})).collect::<Vec<_>>(),
        "bribe_cost": g.bribe_cost(),
        "wave": {
            "no": g.wave_no, "lives": c.town.lives, "losses": g.losses, "next_day": g.next_raid_day(),
            "active": g.raid.is_some(),
            "roster": roster, "target": target, "friendly": target.is_none(),
            "loss_counts": Game::loss_counts(day),
            "reached": g.raid.as_ref().is_some_and(|r| r.reached),
            "held": g.held, "fail_left": g.fail_until.saturating_sub(g.beats),
            "size": roster.len(),
            "big": Game::big_raid(g.next_raid_day().unwrap_or(g.day)), "every": c.town.raid_every,
            "kit": Game::raid_kit(g.next_raid_day().unwrap_or(g.day)),
        },
        "over": g.over,
        "squads": squads_json(g, None),
        "lord": g.lord_room(),
        "can_retire": g.phase == Phase::Night && g.over.is_none() && g.day > 0,
        "next_squad": squads.iter().find(|s| s.state == 0).map(|s| json!({"raid": s.raid, "kinds": kinds(s)})),
        "day": {"no": g.day, "last": g.day_receipt.as_ref().filter(|_| g.phase == Phase::Night),
            "last_earned": g.rates.last().filter(|_| g.phase == Phase::Night && g.day_receipt.is_none()),
            "squads_in": g.squads.iter().filter(|s| !s.raid && s.state != 0).count(),
            "squads_total": g.squads.iter().filter(|s| !s.raid).count(),
            "phase": match g.phase { Phase::Day => "day", Phase::Dusk => "dusk", Phase::Night => "night" }},
        "rumor_cost": g.rumor_cost(),
        "rite_cost": g.rite_cost(), "reroll_cost": g.reroll_cost(), "slot_cost": g.slot_cost(), "offer_pack": g.offer_pack.map(|p| c.packs[p].id.clone()),
        "meta": g.meta.shop(),
        "expand_cost": g.expand_cost(), "expand_max": c.expand_max, "arrive_every": g.arrive_every(),
        "hand": g.hand.iter().map(card).collect::<Vec<_>>(),
        "offer": g.offer.iter().map(|x| {
            let mut view = card(x);
            view["upgrade"] = json!(g.offered_upgrade(x));
            view["synergy"] = g.offer_synergy(x).map(|(row, room)| json!({"row": row, "room": room})).unwrap_or(Value::Null);
            view
        }).collect::<Vec<_>>(),
        "pack_cost": g.pack_cost(), "tier": g.tier, "tiers": c.tiers.len(), "next": next, "packs_bought": g.packs,
        "relic_open": g.open("relic"), "dig_open": g.open("dig"), "relic_cost": g.relic_cost(),
        "open_attrs": tl(open),
        "deaths": g.deaths,
        "kinds": c.kinds.iter().map(|k| json!({"id": k.id, "open": g.open(&k.id), "foe": k.foe.as_ref().map(|f| f.bounty), "tags": tl(k.tags)})).collect::<Vec<_>>(),
        "codex": codex,
        "log": g.log.iter().rev().take_while(|entry| since_beat.is_none_or(|b| entry.at > b)).take(80).collect::<Vec<_>>(),
        "fx": g.fx,
    })
}

// ---------- 网页接口 ----------

thread_local! {
    /// 夜里预演明天的结果；夜里每个命令后重算，view 直接用。
    static FORECAST: RefCell<Value> = const { RefCell::new(Value::Null) };
    static GAME: RefCell<Option<Game>> = const { RefCell::new(None) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static INP: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

// 浏览器以字符串传递整份存档，避免 JS Number 舍入随机状态、标签位和种子。
fn read_snapshot(state: &Value) -> Result<Game, String> {
    let g: Game = match state {
        Value::String(raw) => serde_json::from_str(raw),
        value => serde_json::from_value(value.clone()),
    }
    .map_err(|e| e.to_string())?;
    // 改版前的地图尺寸和内容表下标不同；让网页保留原槽并走既有恢复流程。
    let c = content();
    if g.rooms.len() != (c.grid_rows * c.cols) as usize {
        return Err("incompatible dungeon map".into());
    }
    Ok(g)
}

pub fn command(v: &Value) -> Value {
    let op = v["op"].as_str().unwrap_or("");
    let u = |k: &str| v[k].as_u64().unwrap_or(u64::MAX) as usize;
    GAME.with(|cell| {
        let mut cell = cell.borrow_mut();
        let r: Result<Value, String> = (|| {
            match op {
                "new" => {
                    let seed = match v["seed"].as_str() {
                        Some(s) => s.parse::<u64>().map_err(|_| "bad seed")?,
                        None => v["seed"].as_u64().unwrap_or(1),
                    };
                    let mut g = Game::new(seed);
                    if let Ok(m) = serde_json::from_value::<Meta>(v["meta"].clone()) {
                        g.meta = m;
                    }
                    *cell = Some(g);
                }
                "meta" | "meta_buy" => {
                    // 局外：不需要正在玩的局。传进 meta，买完传回新的 meta。
                    let mut m: Meta = serde_json::from_value(v["meta"].clone()).unwrap_or_default();
                    if op == "meta_buy" {
                        m.buy(v["id"].as_str().unwrap_or(""))?;
                    }
                    return Ok(json!({"meta": m.shop(), "save": m}));
                }
                "load" => {
                    let mut g = read_snapshot(&v["state"])?;
                    if let Some(over) = &mut g.over {
                        over["seed"] = json!(g.seed.to_string());
                    }
                    *cell = Some(g);
                }
                "save_json" => {
                    let g = cell.as_ref().ok_or("no game")?;
                    return serde_json::to_string(g)
                        .map(Value::String)
                        .map_err(|e| e.to_string());
                }
                "save" => {
                    let g = cell.as_ref().ok_or("no game")?;
                    return Ok(serde_json::to_value(g).unwrap());
                }
                "gain" => {
                    // 选中一张手牌：摆进每间房，明天收成各变多少、讨伐守不守得住。
                    let g = cell.as_ref().ok_or("no game")?;
                    return Ok(json!(g.gain_map(u("hand"))));
                }
                "gain_snapshot" => {
                    // 预演线程拥有独立的 WASM 实例，存档不含派生出来的首领覆盖表。
                    let mut g: Game = read_snapshot(&v["state"])?;
                    g.recover();
                    return Ok(json!(g.gain_map(u("hand"))));
                }
                "slot_preview" | "slot_snapshot" => {
                    let mut trial = if op == "slot_snapshot" {
                        read_snapshot(&v["state"])?
                    } else {
                        cell.as_ref().ok_or("no game")?.clone()
                    };
                    trial.recover();
                    let r = u("room");
                    let slot = u("slot");
                    if trial.phase != Phase::Night
                        || trial.rooms.get(r).and_then(|r| r.furn.get(slot)).is_none()
                    {
                        return Err("bad".into());
                    }
                    if let Some(from) = v["from"].as_u64() {
                        let from = from as usize;
                        if trial
                            .rooms
                            .get(from)
                            .and_then(|r| r.furn.get(u("fslot")))
                            .is_none()
                        {
                            return Err("bad".into());
                        }
                        trial.move_card(from, u("fslot"), r, slot)?;
                    } else {
                        trial.replace_furniture(u("hand"), r, slot)?;
                    }
                    trial.recover();
                    // 重放指定替换后的一天，只返回这一间的实际反应、总收成与讨伐结果。
                    let (end, events, _) = trial.rehearse(None, false);
                    let mut rows = BTreeMap::<&str, usize>::new();
                    for event in &events {
                        if event["room"].as_u64() == Some(r as u64) {
                            if let Some(row) = event["row"].as_str() {
                                *rows.entry(row).or_default() += 1;
                            }
                        }
                    }
                    let held = events.iter().find_map(|event| event["held"].as_bool());
                    return Ok(
                        json!({"earned": end.earned - trial.earned, "held": held, "rows": rows}),
                    );
                }
                "preview" => {
                    let g = cell.as_ref().ok_or("no game")?;
                    let rooms: Vec<Value> = (0..g.rooms.len())
                        .map(|r| json!(g.preview(u("hand"), r)))
                        .collect();
                    return Ok(json!(rooms));
                }
                _ => {}
            }
            let g = cell.as_mut().ok_or("no game")?;
            let compact = op == "step" && v["compact"] == true;
            let since_beat = compact.then_some(g.beats);
            let mut watched = Vec::new();
            g.watched_visitor = v["watch"].as_u64().and_then(|id| u32::try_from(id).ok());
            g.fx.clear();
            match op {
                "new" | "load" | "view" => {}
                "step" => {
                    let phase = g.phase;
                    // 有敌意的讨伐队进门时也停下，网页好降速看这一仗。
                    let hostile =
                        |g: &Game| g.raid.as_ref().is_some_and(|r| r.target != usize::MAX);
                    let raiding = hostile(g);
                    for _ in 0..v["n"].as_u64().unwrap_or(1).min(100000) {
                        g.beat();
                        if compact
                            && (g.phase != phase
                                || !g.offer.is_empty()
                                || g.over.is_some()
                                || hostile(g) != raiding)
                        {
                            break;
                        }
                    }
                }
                "pack" => g.buy_pack(v["pack"].as_u64().unwrap_or(0) as usize)?,
                "merge" => g.merge(u("hand"))?,
                "replace_furn" => g.replace_furniture(u("hand"), u("room"), u("slot"))?,
                "stack" => g.stack(u("hand"), u("room"), u("slot"))?,
                "lay" => g.lay(u("hand"), u("a"), u("b"))?,
                "unlay" => {
                    g.unlay(u("a"), u("b"));
                }
                "swap_room" => g.swap_room(u("a"), u("b"))?,
                "swap_edge" => g.swap_edge((u("a"), u("b")), (u("c"), u("d")))?,
                "move" => g.move_card(u("from"), u("fslot"), u("to"), u("tslot"))?,
                "dawn" => {
                    g.dawn()?;
                    g.dawn_estimate = FORECAST.with(|fc| fc.borrow()["earned"].as_i64());
                }
                "next_event" => watched = g.advance_to_event()?,
                "expand" => g.expand(u("room"))?,
                "rank" => g.rank_up(u("pack"))?,
                "reroll" => g.reroll()?,
                "feed" => g.feed(u("room"))?,
                "lord" => g.place_lord(u("room"))?,
                "buy_slot" => g.buy_slot()?,
                "rite" => {
                    let c = content();
                    let tag = c
                        .tags
                        .iter()
                        .position(|t| Some(t.as_str()) == v["attr"].as_str())
                        .ok_or("tag")? as u8;
                    g.rite(u("room"), tag, v["on"].as_bool().unwrap_or(true))?
                }
                "retire" => g.retire()?,
                "plant" => {
                    let c = content();
                    let tag = c
                        .tags
                        .iter()
                        .position(|t| Some(t.as_str()) == v["attr"].as_str())
                        .ok_or("tag")? as u8;
                    g.plant(u("room"), tag)?
                }
                "hush" => g.hush(u("k"))?,
                "buyout" | "fake" | "bribe" => {
                    let c = content();
                    let tag = c
                        .tags
                        .iter()
                        .position(|t| Some(t.as_str()) == v["attr"].as_str())
                        .ok_or("tag")? as u8;
                    match op {
                        "buyout" => g.buyout(tag)?,
                        "fake" => g.fake(tag)?,
                        _ => g.bribe(tag)?,
                    }
                }
                "pick" => g.pick(u("k"))?,
                "play" => g.play(u("hand"), u("room"))?,
                "back" => g.take_back(u("room"), u("slot"))?,
                "relic" => {
                    let c = content();
                    let tag = c
                        .tags
                        .iter()
                        .position(|t| Some(t.as_str()) == v["tag"].as_str())
                        .ok_or("tag")? as u8;
                    g.relic(u("room"), u("target"), tag)?
                }
                "clear_relic" => g.clear_relic(u("room"))?,
                "dig" => g.dig(u("room"))?,
                "boss_move" => g.boss_move(u("from"), u("to"))?,
                "boss_back" => g.boss_back(u("room"))?,
                "charm" => {
                    let c = content();
                    let t = |k: &str| {
                        c.tags
                            .iter()
                            .position(|t| Some(t.as_str()) == v[k].as_str())
                            .map(|x| x as u8)
                    };
                    g.charm(u("room"), t("a").ok_or("tag")?, t("b").ok_or("tag")?)?
                }
                x => return Err(format!("unknown op {x}")),
            }
            g.watched_visitor = None;
            g.recover();
            let mut out = render_view(g, since_beat);
            if !watched.is_empty() {
                out["watched_fx"] = Value::Array(watched);
            }
            // 夜里每个命令后重算明天；白天玩家动手（不是走拍、不是看）后从当时重算今天剩下的；入夜时换成明天的。
            let fc = FORECAST.with(|f| {
                let mut f = f.borrow_mut();
                let night = g.phase == Phase::Night;
                let stale = f.is_null()
                    || f["night"] != json!(night)
                    || f["day"] != json!(g.day + u32::from(night));
                if g.over.is_some() {
                    *f = Value::Null;
                } else if stale || !matches!(op, "view" | "step" | "next_event") {
                    *f = g.forecast();
                }
                if compact && !stale && g.over.is_none() {
                    None
                } else {
                    Some(f.clone())
                }
            });
            if let Some(fc) = fc {
                out["forecast"] = fc;
            }
            Ok(out)
        })();
        match r {
            Ok(x) => json!({"ok": true, "r": x}),
            Err(e) => json!({"ok": false, "err": e}),
        }
    })
}

#[no_mangle]
pub extern "C" fn inp(len: usize) -> *mut u8 {
    INP.with(|b| {
        let mut b = b.borrow_mut();
        b.resize(len, 0);
        b.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn run() -> usize {
    let v: Value = INP.with(|b| serde_json::from_slice(&b.borrow()).unwrap_or(Value::Null));
    let out = command(&v);
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        *o = serde_json::to_vec(&out).unwrap();
        o.len()
    })
}

#[no_mangle]
pub extern "C" fn out() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

#[cfg(test)]
mod monster_tests {
    use super::*;

    fn furn(id: &str) -> usize {
        content().furniture.iter().position(|f| f.id == id).unwrap()
    }
    fn kind(id: &str) -> usize {
        content().kinds.iter().position(|k| k.id == id).unwrap()
    }
    #[test]
    fn visitor_heading_follows_the_last_step_through_turns_waits_and_loads() {
        let mut g = Game::new(1);
        g.spawn(kind("novice"), false);
        let a = &mut g.advs[0];
        a.route = vec![(2, 1), (3, 1), (3, 2), (3, 2), (3, 1), (2, 1)];
        for (pos, direction) in [(1, 0), (1, 0), (0, 1), (0, 1), (0, -1), (-1, 0)]
            .into_iter()
            .enumerate()
        {
            a.pos = pos;
            assert_eq!(a.heading(), Some(direction));
        }
        a.back = true;
        for (pos, direction) in [
            (4, (1, 0)),
            (3, (0, 1)),
            (2, (0, 1)),
            (1, (0, -1)),
            (0, (-1, 0)),
        ] {
            a.pos = pos;
            assert_eq!(a.heading(), Some(direction));
        }
        let saved = serde_json::to_string(&g).unwrap();
        let loaded: Game = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            render_view(&loaded, Some(0))["advs"][0]["heading"],
            json!([-1, 0])
        );
        assert!(!saved.contains("\"heading\""));
    }

    #[test]
    fn full_room_replacement_returns_old_card_and_preserves_other_slots() {
        let mut g = Game::new(1);
        let r = content().entry_lot();
        g.rooms[r].furn = vec![(furn("chest"), 2), (furn("torch"), 1)];
        g.rooms[r].stock = 2;
        g.hand = vec![Card {
            id: "spikes".into(),
            lv: 3,
        }];
        let before = serde_json::to_string(&g).unwrap();
        assert!(g.replace_furniture(0, r, 99).is_err());
        assert_eq!(before, serde_json::to_string(&g).unwrap());
        g.replace_furniture(0, r, 0).unwrap();
        assert_eq!(g.rooms[r].furn, [(furn("spikes"), 3), (furn("torch"), 1)]);
        assert_eq!(g.rooms[r].stock, 0);
        assert_eq!(
            g.hand,
            [Card {
                id: "chest".into(),
                lv: 2
            }]
        );
    }

    #[test]
    fn offer_badges_require_a_partner_and_do_not_change_the_game() {
        let mut g = Game::new(1);
        let r = content().entry_lot();
        let card = Card {
            id: "pool".into(),
            lv: 1,
        };
        assert!(g.offer_synergy(&card).is_none());
        g.rooms[r].furn = vec![(furn("barrel"), 1)];
        let before = serde_json::to_string(&g).unwrap();
        let (row, room) = g
            .offer_synergy(&card)
            .expect("water and a burnable furnishing can react");
        assert_eq!((row, room), ("soggy", r));
        assert_eq!(before, serde_json::to_string(&g).unwrap());
        assert_eq!(g.offered_upgrade(&card), None);
        let capacity = g.slots(r);
        g.rooms[r].furn.resize(capacity, (furn("chest"), 1));
        assert!(
            g.offer_synergy(&card).is_some(),
            "a swap can keep the barrel"
        );
        g.rooms[r].furn = vec![(furn("pool"), 1); g.slots(r)];
        assert_eq!(g.offered_upgrade(&card), Some(2));
        assert!(g.offer_synergy(&card).is_none());
    }

    fn boss(id: &str) -> usize {
        content().bosses.iter().position(|b| b.id == id).unwrap()
    }
    /// 一局：只有入口房，人刚生成、站在门外。
    fn setup(furns: &[&str]) -> (Game, usize) {
        let mut g = Game::new(1);
        let e = content().entry_lot();
        g.rooms[e].furn = furns.iter().map(|f| (furn(f), 1)).collect();
        g.rooms[e].extra = 5;
        (g, e)
    }
    fn walk_in(g: &mut Game, k: &str, e: usize) -> usize {
        g.spawn(kind(k), false);
        let i = g.advs.len() - 1;
        g.advs[i].room = Some(e);
        g.advs[i].steps = 1;
        g.recover();
        g.enter(i, e);
        i
    }
    fn fired(g: &Game, i: usize) -> Vec<&str> {
        g.advs[i]
            .fired
            .iter()
            .map(|&r| content().rows[r].id.as_str())
            .collect()
    }

    #[test]
    fn skipping_keeps_the_same_day_and_stops_at_discoveries() {
        let (mut skip, _) = setup(&["chest", "spikes"]);
        skip.dawn().unwrap();
        let mut manual = skip.clone();
        skip.advance_to_event().unwrap();
        assert!(skip.fx.iter().any(|f| f.get("discovery").is_some()));
        while skip.phase != Phase::Night {
            skip.advance_to_event().unwrap();
        }
        for _ in manual.beats..skip.beats {
            manual.beat();
        }
        assert_eq!(
            serde_json::to_value(skip.clone()).unwrap(),
            serde_json::to_value(manual).unwrap()
        );
        assert!(skip.advance_to_event().is_err());
    }

    #[test]
    fn rows_from_bosses() {
        let c = content();
        let get = |id: &str| c.rows.iter().find(|r| r.id == id).unwrap();
        assert_eq!(get("touch_blade_poisoned").on_by, Some(boss("manticore")));
        assert_eq!(get("spread_burning").on_by, Some(boss("ratking")));
        assert_ne!(get("spread_poisoned").off_by & 1 << boss("ratking"), 0);
        assert_ne!(get("beat_water_fire").off_by & 1 << boss("salamander"), 0);
        assert_eq!(get("touch_blade").on_by, None);
    }

    #[test]
    fn hunter_hits_skeleton_not_spikes() {
        let (mut g, e) = setup(&["spikes", "skeleton"]);
        let i = walk_in(&mut g, "hunter", e);
        assert!(fired(&g, i).contains(&"wary_blade"));
        // 骷髅 2 点扣了 1 点，钉板的刃没失效。
        assert_eq!(g.rooms[e].mobs, vec![(furn("skeleton"), 1, 0)]);
        assert!(g.rooms[e].off.is_empty());
        assert_ne!(g.room_mask(e) & 1 << content().tag("blade"), 0);
    }

    #[test]
    fn skeleton_goes_down_then_spikes() {
        let (mut g, e) = setup(&["spikes", "skeleton"]);
        g.rooms[e].mobs = vec![(furn("skeleton"), 1, 0)];
        let i = walk_in(&mut g, "hunter", e);
        assert!(fired(&g, i).contains(&"wary_blade"));
        assert!(g.mob_down(e, furn("skeleton")));
        // 下一个猎人：骷髅倒着，拆的是钉板。
        let j = walk_in(&mut g, "hunter", e);
        assert!(fired(&g, j).contains(&"wary_blade"));
        assert!(!g.rooms[e].off.is_empty());
    }

    #[test]
    fn shade_scares_laden() {
        let (mut g, e) = setup(&["chest"]);
        g.rooms[e].stock = 3;
        let i = walk_in(&mut g, "novice", e);
        assert!(!fired(&g, i).contains(&"scare"));
        let (mut g, e) = setup(&["chest"]);
        g.rooms[e].stock = 3;
        g.rooms[e].boss = Some(BossAt {
            def: boss("shade"),
            lv: 1,
            dmg: 0,
            down: false,
            quiet: false,
            tell: None,
        });
        let i = walk_in(&mut g, "novice", e);
        let f = fired(&g, i);
        assert!(f.contains(&"take") && f.contains(&"scare"), "{f:?}");
        // 首领倒下以后不再起作用。
        let (mut g, e) = setup(&["chest"]);
        g.rooms[e].stock = 3;
        g.rooms[e].boss = Some(BossAt {
            def: boss("shade"),
            lv: 1,
            dmg: 3,
            down: true,
            quiet: false,
            tell: None,
        });
        let i = walk_in(&mut g, "novice", e);
        assert!(!fired(&g, i).contains(&"scare"));
    }

    #[test]
    fn manticore_poisons_on_blade() {
        let (mut g, e) = setup(&["spikes"]);
        g.rooms[e].boss = Some(BossAt {
            def: boss("manticore"),
            lv: 1,
            dmg: 0,
            down: false,
            quiet: false,
            tell: None,
        });
        let i = walk_in(&mut g, "novice", e);
        let f = fired(&g, i);
        assert!(f.contains(&"touch_blade_poisoned"), "{f:?}");
    }

    #[test]
    fn doppel_echoes_room_toward_entry() {
        let c = content();
        let (mut g, e) = setup(&["spikes"]);
        // 入口房旁边挖一间，二重身摆在那里，罩的是入口房。
        let n = c.near(e).into_iter().find(|&n| n > e).unwrap();
        g.rooms[n].dug = true;
        g.rooms[n].boss = Some(BossAt {
            def: boss("doppel"),
            lv: 1,
            dmg: 0,
            down: false,
            quiet: false,
            tell: None,
        });
        g.recover();
        assert_eq!(g.boss_range(n, boss("doppel")), vec![e]);
        let i = walk_in(&mut g, "novice", e);
        let f = fired(&g, i);
        assert_eq!(
            f.iter().filter(|x| **x == "touch_blade").count(),
            2,
            "{f:?}"
        );
    }

    #[test]
    fn first_night_has_a_boss_choice_and_affordable_starter_themes() {
        let c = content();
        let mut g = Game::new(17);
        let themes: Vec<_> = ["fire", "water"]
            .iter()
            .map(|id| c.packs.iter().position(|p| p.id == *id).unwrap())
            .collect();
        assert!(themes.iter().all(|&p| !g.pack_open(p)));
        g.dawn().unwrap();
        assert!(themes.iter().all(|&p| !g.pack_open(p)));
        while g.phase != Phase::Night {
            g.beat();
        }
        assert_eq!(g.day, 1);
        assert_eq!(g.offer.len(), 3);
        assert!(g
            .offer
            .iter()
            .all(|x| matches!(c.card(&x.id), CardKind::Boss(_))));
        g.pick(0).unwrap();
        for p in themes {
            let mut trial = g.clone();
            assert_eq!(trial.pack_price(p), 25);
            assert!(trial.pack_open(p));
            trial.buy_pack(p).unwrap();
            assert!(!trial.offer.is_empty());
        }
    }

    #[test]
    fn raid_retreat_rearms_the_room_that_caused_the_first_scare() {
        let (mut g, entrance) = setup(&[]);
        let trap = entrance + 1;
        g.dig(trap).unwrap();
        g.rooms[trap].furn = vec![(furn("spikes"), 1)];
        g.phase = Phase::Dusk;
        g.day = 1;
        g.spawn(kind("novice"), true);
        let a = g.advs.last_mut().unwrap();
        let id = a.id;
        let (x, y) = Game::center(entrance);
        a.route = (x..=Game::center(trap).0).map(|x| (x, y)).collect();
        a.pos = a.route.len() - 1;
        a.room = Some(trap);
        a.visited = vec![entrance, trap];
        a.settled = vec![entrance, trap];
        a.back = true;
        a.ready = 0;
        a.traits = 0;
        a.st = vec![(content().t_flee, 1)];
        let mut reentered = false;
        for _ in 0..12 {
            g.fx.clear();
            g.beat();
            if g.fx
                .iter()
                .any(|f| f["recipient"] == id && f["room"] == trap && f.get("row").is_some())
            {
                reentered = true;
                break;
            }
        }
        assert!(
            reentered,
            "the returning raider must trigger the spikes again"
        );
        let a = g.advs.iter().find(|a| a.id == id).unwrap();
        assert!(a.shaken);
        assert!(a.settled.contains(&entrance) && a.settled.contains(&trap));
    }

    #[test]
    fn boss_offer_after_big_raid() {
        let mut g = Game::new(1);
        g.boss_due = 1;
        g.open_bosses();
        assert_eq!(g.offer.len(), 3);
        let id = g.offer[0].id.clone();
        g.pick(0).unwrap();
        assert!(g.hand.iter().any(|x| x.id == id));
        // 首局（杂项 + 财刃 + 烈火 + 水毒，改版甲）：影魔、蝎尾狮、火蜥蜴、鼠王、二重身、魅魔。
        let pool: Vec<&str> = g
            .boss_pool()
            .iter()
            .map(|&d| content().bosses[d].id.as_str())
            .collect();
        assert_eq!(
            pool,
            vec![
                "shade",
                "manticore",
                "salamander",
                "ratking",
                "doppel",
                "succubus"
            ]
        );
    }

    #[test]
    fn squad_preview_matches_arrivals_and_raid_result() {
        let c = content();
        // Check a friendly party, an exempt loss and the first counted loss.
        for day in [1, c.town.counter_from, c.town.grace_days + 1] {
            let mut g = Game::new(17);
            g.day = day - 1;
            g.wave_no = day - 1;
            g.tier = c.tiers.len() - 1;
            let other = c.near(c.entry_lot())[0];
            g.rooms[other].dug = true;
            g.rooms[other].no = 2;
            g.place_lord(other).unwrap();

            let before = view(&g);
            let forecast = g.forecast();
            let wave = &before["wave"];
            let friendly = day < c.town.counter_from;
            assert_eq!(wave["friendly"], friendly);
            assert_eq!(wave["target"], json!((!friendly).then_some(other)));
            assert_eq!(forecast["raid"]["target"], wave["target"]);
            assert_eq!(forecast["raid"]["friendly"], wave["friendly"]);
            let projected = forecast["squads"].as_array().unwrap();
            assert_eq!(wave["roster"], projected.last().unwrap()["kinds"]);
            assert_eq!(before["next_squad"]["kinds"], projected[0]["kinds"]);

            g.dawn().unwrap();
            assert_eq!(view(&g)["day"]["squads_in"], 0);
            g.beat();
            let after_entry = view(&g);
            assert_eq!(after_entry["day"]["squads_in"], 1);
            assert_eq!(after_entry["next_squad"]["kinds"], projected[1]["kinds"]);
            for _ in 0..(c.town.day_len * 4 + c.town.dusk_max + 10) {
                if g.phase == Phase::Night {
                    break;
                }
                g.beat();
            }
            assert_eq!(g.phase, Phase::Night);
            let start = g.fx.iter().find(|f| f["start"] == true).unwrap();
            assert_eq!(start["roster"], wave["roster"]);
            assert_eq!(start["target"], wave["target"]);
            assert_eq!(start["friendly"], wave["friendly"]);
            let result = g.fx.iter().find(|f| f.get("held").is_some()).unwrap();
            assert_eq!(result["held"], forecast["raid"]["held"]);
            assert_eq!(result["held"], friendly);
            if !friendly {
                assert_eq!(result["counted"], day > c.town.grace_days);
                assert_eq!(result["counted"], forecast["raid"]["counted"]);
                assert_eq!(result["losses"], g.losses);
            }
        }
    }

    #[test]
    fn repeated_empty_first_days_do_not_unlock_cards() {
        let mut meta = Meta::default();
        for seed in 1..=4 {
            let mut g = Game::new(seed);
            g.meta = meta;
            g.dawn().unwrap();
            while g.phase != Phase::Night {
                g.beat();
            }
            g.retire().unwrap();
            meta = g.meta;
        }
        assert!(meta.cards.is_empty());

        let mut g = Game::new(2);
        // Previously earned cards remain available even when this run has no qualifying reaction.
        g.meta.cards.push("chapel".to_string());
        g.seen = vec!["take".to_string(), "drop".to_string(), "ignite".to_string()];
        g.retire_now();
        assert_eq!(
            g.over.as_ref().unwrap()["unlocked"],
            json!(["shroom", "web"])
        );
        assert!(g.meta.cards.iter().any(|id| id == "chapel"));
        assert!(!g.card_unlocked("bounty"));

        let mut g = Game::new(2);
        g.day = content().town.raid_every;
        g.raid = Some(Raid {
            attr: None,
            target: g.lord_room(),
            reached: false,
            earned: 0,
            sweep: true,
            report: Vec::new(),
        });
        g.waves();
        g.retire_now();
        assert_eq!(g.over.as_ref().unwrap()["unlocked"], json!(["bounty"]));
    }

    #[test]
    fn newly_unlocked_visitors_join_the_projected_day() {
        let c = content();
        let tier = c
            .tiers
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, t)| !t.kinds.is_empty())
            .unwrap()
            .0;
        let mut g = Game::new(2);
        g.day = tier as u32;
        g.tier = tier - 1;
        let predicted = g.forecast();
        g.dawn().unwrap();
        assert_eq!(g.tier, tier);
        let actual = squads_json(&g, None);
        for (plan, arrived) in predicted["squads"]
            .as_array()
            .unwrap()
            .iter()
            .zip(actual.as_array().unwrap())
        {
            assert_eq!(plan["kinds"], arrived["kinds"]);
        }
        assert!(g
            .squads
            .iter()
            .flat_map(|s| &s.kinds)
            .any(|&k| c.tiers[tier].kinds.contains(&c.kinds[k].id)));
    }

    #[test]
    fn repeat_base_count_follows_recipient_room_and_reaction_across_saves() {
        let (mut g, room) = setup(&["spikes"]);
        g.spawn(kind("novice"), false);
        g.spawn(kind("novice"), false);
        let c = content();
        let blade = c.rows.iter().position(|r| r.id == "touch_blade").unwrap();
        let other = c.near(room)[0];
        // 双人事件记在受益者，发起者的账另算。
        for _ in 0..c.repeat_base_limit {
            g.fire(blade, 0, Some(1), room);
            assert!(g.fx.last().unwrap()["base_gain"].as_i64().unwrap() > 0);
        }
        let saved = serde_json::to_value(&g).unwrap();
        let mut restored: Game = serde_json::from_value(saved.clone()).unwrap();
        let hurt = c.tag("hurt");
        let layers = restored.layers(0, hurt);
        restored.fire(blade, 0, Some(1), room);
        assert_eq!(restored.fx.last().unwrap()["base_gain"], 0);
        assert_eq!(restored.layers(0, hurt), layers + 1);
        assert_eq!(
            restored.fx.last().unwrap()["recipient"],
            restored.advs[1].id
        );
        assert!(restored.advs[1].fired.len() > c.repeat_base_limit as usize);
        restored.fire(blade, 0, None, room);
        assert!(restored.fx.last().unwrap()["base_gain"].as_i64().unwrap() > 0);
        restored.fire(blade, 0, Some(1), other);
        assert!(restored.fx.last().unwrap()["base_gain"].as_i64().unwrap() > 0);

        let water = c.rows.iter().position(|r| r.id == "touch_water").unwrap();
        restored.fire(water, 0, Some(1), room);
        assert!(restored.fx.last().unwrap()["base_gain"].as_i64().unwrap() > 0);

        let mut legacy = saved;
        let adv = legacy["advs"][1].as_object_mut().unwrap();
        adv.remove("reaction_hits");
        adv.remove("limit_repeat_base");
        let mut restored: Game = serde_json::from_value(legacy).unwrap();
        for _ in 0..=c.repeat_base_limit {
            restored.fire(blade, 0, Some(1), room);
            assert!(restored.fx.last().unwrap()["base_gain"].as_i64().unwrap() > 0);
        }
    }

    #[test]
    fn boss_view_shows_remaining_life_and_revives_at_dawn() {
        let (mut g, room) = setup(&[]);
        g.rooms[room].boss = Some(BossAt {
            def: boss("manticore"),
            lv: 2,
            dmg: 1,
            down: false,
            quiet: false,
            tell: None,
        });
        let live = view(&g)["rooms"][room]["boss"].clone();
        assert_eq!(live["down"], false);
        assert_eq!(
            live["hp"].as_i64().unwrap(),
            live["max_hp"].as_i64().unwrap() - 1
        );
        g.rooms[room].boss.as_mut().unwrap().down = true;
        assert_eq!(view(&g)["rooms"][room]["boss"]["hp"], 0);
        g.dawn().unwrap();
        let revived = view(&g)["rooms"][room]["boss"].clone();
        assert_eq!(revived["down"], false);
        assert_eq!(revived["hp"], revived["max_hp"]);
    }

    #[test]
    fn raid_goes_to_boss_room() {
        let c = content();
        let (mut g, e) = setup(&["spikes"]);
        let n = c.near(e).into_iter().find(|&n| n > e).unwrap();
        g.rooms[n].dug = true;
        assert_eq!(g.raid_target(None), n);
        g.rooms[e].boss = Some(BossAt {
            def: boss("shade"),
            lv: 1,
            dmg: 0,
            down: false,
            quiet: false,
            tell: None,
        });
        assert_eq!(g.raid_target(None), e);
        g.rooms[e].boss.as_mut().unwrap().down = true;
        assert_eq!(g.raid_target(None), n);
    }

    #[test]
    fn salamander_keeps_fire_by_water() {
        let c = content();
        let (mut g, e) = setup(&["pool", "brazier"]);
        g.recover();
        // 改版甲：同房的水和火都在，不再悄悄抵消。
        assert_ne!(g.room_mask(e) & 1 << c.tag("fire"), 0);
        assert_ne!(g.room_mask(e) & 1 << c.tag("water"), 0);
        g.rooms[e].boss = Some(BossAt {
            def: boss("salamander"),
            lv: 1,
            dmg: 0,
            down: false,
            quiet: false,
            tell: None,
        });
        g.recover();
        assert_ne!(g.room_mask(e) & 1 << c.tag("fire"), 0);
    }

    #[test]
    fn suppress_hits_boss_before_room() {
        let c = content();
        let (mut g, e) = setup(&["spikes"]);
        g.rooms[e].boss = Some(BossAt {
            def: boss("manticore"),
            lv: 1,
            dmg: 0,
            down: false,
            quiet: false,
            tell: None,
        });
        for k in 0..3 {
            let i = walk_in(&mut g, "hunter", e);
            assert!(fired(&g, i).contains(&"wary_blade"));
            assert_eq!(g.rooms[e].boss.as_ref().unwrap().dmg, k + 1);
        }
        assert!(g.rooms[e].boss.as_ref().unwrap().down);
        assert!(g.rooms[e].off.is_empty());
        g.phase = Phase::Night;
        g.dawn().unwrap();
        assert!(!g.rooms[e].boss.as_ref().unwrap().down);
        let _ = c;
    }

    #[test]
    fn cross_pack_rows() {
        // 镜子：财 + 光，贪财的人晃眼缠住。
        let (mut g, e) = setup(&["mirror"]);
        g.rooms[e].stock = 3;
        let i = walk_in(&mut g, "novice", e);
        assert!(fired(&g, i).contains(&"dazzle"), "{:?}", fired(&g, i));
        // 捕兽夹：刃 + 黏，缠住后挣扎。
        let (mut g, e) = setup(&["trap"]);
        let i = walk_in(&mut g, "novice", e);
        assert!(fired(&g, i).contains(&"struggle"), "{:?}", fired(&g, i));
    }

    #[test]
    fn tavern_ops_open_on_first_run_while_smithy_and_guild_stay_locked() {
        let mut g = Game::new(5);
        assert!(g.op_open("tavern"));
        assert!(!g.op_open("smithy"));
        assert!(!g.op_open("guild"));
        let room = (0..g.rooms.len()).find(|&r| g.usable(r)).unwrap();
        g.magic = g.rumor_cost();
        let gold = content().tag("gold");
        g.plant(room, gold).unwrap();
        assert!(g
            .pool
            .iter()
            .any(|c| c.room == room && c.tag == gold && c.planted));
    }

    #[test]
    fn raid_bounty_and_infamy_scale_with_deflated_economy() {
        let c = content();
        assert_eq!(c.town.raid_bounty(1), 20);
        assert!(c.town.raid_bounty(5) >= 90 && c.town.raid_bounty(5) <= 150);
        assert!(c.town.raid_bounty(10) >= 600 && c.town.raid_bounty(10) <= 1200);
        let mut g = Game::new(9);
        g.earned = 5000;
        g.retire_now();
        let infamy = g.over.as_ref().unwrap()["infamy"].as_i64().unwrap();
        let cheapest = c.meta.shop.iter().map(|x| x.1).min().unwrap();
        assert!(
            infamy >= cheapest,
            "5000 earned should afford first meta unlock: infamy={infamy}, cheapest={cheapest}"
        );
    }
}
