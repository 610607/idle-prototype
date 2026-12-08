//! 玩家的意图：每个操作是一条可以序列化的命令（`{"cmd": …}`），网页、文字版、评估工具和
//! 存档里的命令记录用的是同一个样子。命令怎么执行在 `mech::commands`；这里只有类型和它归哪个
//! 解锁组，放在局面组（docs/design-v2-decouple.md 第 1 步）。

use crate::data::hooks;
use crate::data::unlocks::System;
use crate::data::Gambit;
use crate::kernel::geom::Cell;
use crate::mech::state::Dial;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    ChooseMap {
        index: usize,
    },
    /// 出击 (docs/design-v2-routes.md 八): the squad walks the route through `anchors` (the way
    /// between them filled in, `mech::routes::fill`) out from the territory and back. `repeat`:
    /// 循环出击, the standing route it keeps walking (taken up when the trip under way is back; no
    /// anchors clears it); else 出击 1 趟, a one-off that goes next, the standing route staying.
    Sortie {
        squad: u32,
        anchors: Vec<Cell>,
        #[serde(default)]
        repeat: bool,
    },
    /// 召回: the trip under way still comes back, then the squad stays home with no route.
    Recall {
        squad: u32,
    },
    /// Who is in a squad: whoever stays keeps their place, newcomers take default places.
    SetSquad {
        squad: u32,
        members: Vec<u32>,
    },
    /// 摆位置: stand a member of the squad in lineup slot `slot` (`column × 2 + row`, front row 0;
    /// `mech::query::LINEUP`); whoever stood there changes places with them. While the squad is
    /// out, held for when it is back.
    Arrange {
        squad: u32,
        op: u32,
        slot: u16,
    },
    /// Hard fight: the squad's next trip fights every tile on its route, even ones it would not
    /// surely win (normally it stops in front of those). A loss sends the whole squad to rest.
    Assault {
        squad: u32,
    },
    Garrison {
        op: u32,
        tile: Option<Cell>,
    },
    /// Claim a tile; `garrison` also stations that operative there right away (the claim line
    /// names who holds it when nobody stationed would).
    Claim {
        tile: Cell,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        garrison: Option<u32>,
    },
    Build {
        tile: Cell,
        facility: Option<String>,
    },
    Counter {
        tile: Cell,
    },
    Abandon {
        tile: Cell,
    },
    SetDial {
        tile: Cell,
        dial: Dial,
    },
    Hire {
        candidate: u32,
    },
    Dismiss {
        candidate: u32,
    },
    /// Raise a candidate on purpose from a district's residents (mid-cycle or after a cycle).
    Customize {
        district: u16,
        profession: String,
        #[serde(default)]
        class: Option<String>,
        #[serde(default)]
        lock: Option<String>,
        #[serde(default)]
        rarity: Option<u8>,
    },
    Retire {
        op: u32,
    },
    SetPolicy {
        district: u16,
        policy: Option<String>,
    },
    SetPriority {
        district: u16,
        priority: Vec<String>,
    },
    SetRule {
        rule: String,
        on: bool,
    },
    SetGambits {
        op: u32,
        gambits: Vec<Gambit>,
    },
    Equip {
        op: u32,
        item: Option<String>,
    },
    /// 装到别人身上：把花名册上能装配的队员 `op` 装进 `host` 的装备槽（原来装着的卸下：物品回
    /// 库房，人回板凳）。卸下用 `equip` 不带 `item`。
    Fit {
        host: u32,
        op: u32,
    },
    Seal {
        item: String,
        on: bool,
    },
    /// 造一件装备（自己地上有一座能造它的建筑，付它的价钱），放进仓库。
    Craft {
        item: String,
    },
    /// 拆掉仓库里的一件装备，换成零件（自己地上要有一座能造装备的建筑）。
    Dismantle {
        item: String,
    },
    Lock {
        op: u32,
        locked: bool,
    },
    /// Spend intel on a research draw of three doctrines.
    Research,
    /// Swap the pending draw for three others (scrap).
    Reroll,
    /// Keep one doctrine from the pending draw.
    PickDoctrine {
        doctrine: String,
    },
    /// File a held doctrine in the 知识库 (or take it out).
    Archive {
        doctrine: String,
        on: bool,
    },
    /// Claim the reward of a finished 见习任务.
    ClaimTask {
        task: String,
    },
    /// Next step on a 军械 track: a level (scrap), or the breakthrough it waits for.
    Upgrade {
        track: String,
    },
    Collapse,
    /// 带走: mark the operative who goes into the next cycle and the traits they keep (no `op`
    /// clears the mark). Takes effect at `Collapse`.
    Carry {
        #[serde(default)]
        op: Option<u32>,
        #[serde(default)]
        traits: Vec<String>,
    },
    /// Heal an operative with medicine to `hp` (full when absent); with too little medicine it
    /// heals as far as the medicine goes (`mech::medic::heal`).
    Heal {
        op: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hp: Option<i32>,
    },
    /// 一键治疗: heal everyone hurt and at home (only squad `squad`'s when given), the downed first,
    /// then the lowest share of HP, each to full or as far as the medicine goes
    /// (`mech::medic::heal_all`).
    HealAll {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        squad: Option<u32>,
    },
    /// 用药线: switch the rule and set its two lines (heal below `below_pct` of max HP, keep at
    /// least `reserve` medicine).
    SetMedLine {
        on: bool,
        below_pct: i32,
        reserve: i64,
    },
    /// 重摆 (`mech::layout`): the buildings in use on two tiles of ours change places, free.
    MoveBuilding {
        from: Cell,
        to: Cell,
    },
    /// 建筑升级: the building on a tile gains a level (`mech::layout::upgrade`).
    UpgradeBuilding {
        tile: Cell,
    },
    /// The facility on a tile goes into the depot (it stops working and scores a fraction).
    StoreBuilding {
        tile: Cell,
    },
    /// A building of this kind from the depot goes onto a plot of homes.
    PlaceBuilding {
        tile: Cell,
        facility: String,
    },
    /// 立区 / 撤区 (`mech::zoning`): a district of ours becomes a formal district or a 边街.
    SetFormal {
        district: u16,
        on: bool,
    },
    /// 重划: a tile of ours goes over to the district next door, its residents with it.
    Zone {
        tile: Cell,
        district: u16,
    },
    /// 街区换主色 (`mech::zoning::repaint`): `color` is an index into the district palette
    /// (`Content::district_colors`). Looks only; changes no number.
    PaintDistrict {
        district: u16,
        color: u16,
    },
    /// 自动摆放 (`mech::layout::auto`): the buildings of a district of ours, the pinned ones
    /// aside, change places (and come out of the depot) until no swap makes it better.
    AutoLayout {
        district: u16,
    },
    /// 钉子: 自动摆放 leaves the building on this tile where it is (or no longer does).
    PinBuilding {
        tile: Cell,
        on: bool,
    },
    /// Found a department (`departments.json`): it stays with the organisation.
    FoundDepartment {
        department: String,
    },
    /// 暂停这张图（时间模型，#273）：图内时间不动，到点的事等恢复后再发生。
    Pause,
    /// 恢复这张图。
    Resume,
    /// 点收信箱里的一件（#260）：人回花名册，东西进仓库，资源进账本。
    ClaimParcel {
        parcel: u32,
    },
    /// 从任务板出发做任务 `mission`（#259）：带 `people`（花名册上闲着的人）和 `items`（仓库里的
    /// 装备，实体编号）。
    StartMission {
        mission: String,
        #[serde(default)]
        people: Vec<u32>,
        #[serde(default)]
        items: Vec<u32>,
        /// 带几瓶血瓶进小地图（从家里的库存扣，#288）。
        #[serde(default, skip_serializing_if = "is_zero")]
        potions: u32,
        /// 带进小地图的道具（`kits.json` 的 id 和件数，从家里的库存扣；和血瓶一起至多占
        /// `bag_slots` 格）。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        kit: Vec<(String, u32)>,
    },
    /// 自动打完正在做的任务：有小地图就从第一个入口进门、一直走向最近的一组，直到打完、打输或
    /// 走不到（撤出）；没有小地图的任务一次打完整趟。
    MissionFight,
    /// 任务的小地图：从第 `entrance` 个入口进门（#288）。
    MissionEnter {
        #[serde(default)]
        entrance: usize,
    },
    /// 任务的小地图：走到 `cell`（格子编号，按最短路走，挨着敌人就停下打）。
    MissionWalk {
        cell: Cell,
    },
    /// 任务的小地图：撤出来，没做成，人带伤回家的信箱。
    MissionLeave,
    /// 小队 `squad` 进家地图上 `tile` 这一格的小地图清剿（这一格写了小地图，#288）。进去以后和任务
    /// 的小地图一样用 `MissionEnter` / `MissionWalk` / `MissionLeave` / `MissionFight`；所有组打掉
    /// 这一格就能占。
    Sweep {
        squad: u32,
        tile: Cell,
        /// 带几瓶血瓶进去（从家里的库存扣）。
        #[serde(default, skip_serializing_if = "is_zero")]
        potions: u32,
        /// 带进去的道具（同 `StartMission::kit`）。
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        kit: Vec<(String, u32)>,
    },
    /// 小队 `squad` 在世界地图上走到 `tile`（按最短路一格一格走，天险走不进，`mech::travel`，#447）。
    /// 走到一半再下一次，从走进的那一格重新找路。
    Travel {
        squad: u32,
        tile: Cell,
    },
    /// 用家里的医疗资源做 `n` 瓶血瓶（每瓶 `balance.json` 的 `potion_medicine`，#288）。
    Brew {
        n: u32,
    },
    /// 小地图里两仗之间喝一瓶带进来的血瓶：`op` 给这个人喝，不写就给还站着、伤最重的。回
    /// `potion_heal` 的血，不花步数；倒下的人喝不了。
    MissionHeal {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        op: Option<u32>,
    },
    /// 小地图里原地等一回合：算一步，会走的敌人走一回合（走过来挨上了就打）。
    MissionWait,
    /// 小地图里和挨着的第 `group` 组说话（他不和小队敌对）：他答一句，记进镇上的事；不花步数。
    MissionTalk {
        group: u16,
    },
    /// 小地图里在挨着的第 `group` 组的店里买（`buy`）或卖一件 `item`（`town.json` 的店）。
    MissionTrade {
        group: u16,
        item: String,
        #[serde(default)]
        buy: bool,
    },
    /// 小地图里从小队站的格子用远程先打第 `group` 组（它在小队的射程里、中间没墙挡）：算一步，
    /// 开打时按路程算它还差几回合贴身，贴身前双方只能用远程和支援技能。
    MissionShoot {
        group: u16,
    },
    /// 据点的小地图里盖一个建筑外壳 `shell`（`stronghold.json`），左上角在 `cell`；钱从家里扣，
    /// 不花步数。营地道具摆进外壳里当家具，离开据点时按摆法给家的账本入账。
    MissionBuild {
        shell: String,
        cell: Cell,
    },
    /// 在家用资源做 `n` 件小地图道具 `item`（`kits.json`）。
    MakeKit {
        item: String,
        n: u32,
    },
    /// 小地图里用一件带进来的道具 `item`：对人的（绷带）给 `op`（不写给伤最重的），不花步数；
    /// 对格子的扔到 `cell`（离小队不超过道具的 `reach`），算一步，敌人走一回合。
    MissionUse {
        item: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        op: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cell: Option<Cell>,
    },
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Command {
    /// Commands that change the board's shape are the irreversible ones the design keeps for the player.
    pub fn changes_shape(&self) -> bool {
        matches!(self, Command::Claim { .. } | Command::Abandon { .. })
    }
}

impl Command {
    /// The command group (unlock registry, `data::unlocks::System`) this command belongs to;
    /// `None` is never gated. No catch-all arm: a new command does not compile until classified.
    pub fn system(&self) -> Option<System> {
        match self {
            Command::ChooseMap { .. } => None,
            Command::Pause | Command::Resume => Some(System::Pause),
            Command::ClaimParcel { .. } => Some(System::Mailbox),
            Command::StartMission { .. } => Some(System::Missions),
            // 小地图里的走法只在一趟小地图开着时有用，开这一趟的命令（任务、清剿）已经管着。
            Command::MissionFight
            | Command::MissionEnter { .. }
            | Command::MissionWalk { .. }
            | Command::MissionLeave
            | Command::MissionHeal { .. }
            | Command::MissionUse { .. }
            | Command::MissionWait
            | Command::MissionTalk { .. }
            | Command::MissionTrade { .. }
            | Command::MissionBuild { .. }
            | Command::MissionShoot { .. } => None,
            // 做血瓶开局就能做（开局送的、自己做的血瓶带进小地图）；别的道具也一样。
            Command::Brew { .. } | Command::MakeKit { .. } => None,
            // 出击 1 趟 is there from the start; 循环出击 comes with the dispatch office, like the
            // hard fight (docs/unlocks.md). Calling a squad home is always possible. 进一格的小地图
            // 清剿（#288）也是派一支小队出门，跟着它。
            Command::Sortie { repeat: false, .. }
            | Command::Recall { .. }
            | Command::Sweep { .. }
            | Command::Travel { .. } => Some(System::Dispatch),
            Command::Sortie { repeat: true, .. } => Some(System::Routes),
            // Founding is always possible; each department's own `shown_after` gates it.
            Command::FoundDepartment { .. } => None,
            // Looks only: open from the start.
            Command::PaintDistrict { .. } => None,
            Command::Assault { .. } => Some(System::Routes),
            Command::SetSquad { .. } | Command::Arrange { .. } => Some(System::Squad),
            Command::Garrison { .. } => Some(System::Garrison),
            Command::Claim { .. } => Some(System::Claim),
            Command::Build { .. } | Command::UpgradeBuilding { .. } => Some(System::Build),
            // Rearranging comes with the planning office (docs/unlocks.md).
            Command::MoveBuilding { .. }
            | Command::StoreBuilding { .. }
            | Command::PlaceBuilding { .. }
            | Command::AutoLayout { .. }
            | Command::PinBuilding { .. } => Some(System::Layout),
            Command::Counter { .. } | Command::Abandon { .. } => Some(System::Counter),
            Command::SetDial { .. } => Some(System::Dial),
            Command::Hire { .. } | Command::Dismiss { .. } => Some(System::Hire),
            Command::Customize { .. } => Some(System::Customize),
            Command::Retire { .. } | Command::Lock { .. } | Command::Seal { .. } => {
                Some(System::Retire)
            }
            // A district's standing and borders; its policy is a block of its own.
            Command::SetFormal { .. } | Command::Zone { .. } => Some(System::District),
            Command::SetPolicy { .. } => Some(System::Policy),
            Command::SetPriority { .. } => Some(System::Priority),
            // 用药线 belongs with the other medicine controls, not the general rules.
            Command::SetRule { rule, .. } if rule == hooks::RULE_AUTO_MEDICATE => {
                Some(System::MedLine)
            }
            Command::SetRule { .. } => Some(System::Rules),
            Command::SetGambits { .. } => Some(System::Gambits),
            Command::Equip { .. } | Command::Fit { .. } => Some(System::Equipment),
            Command::Craft { .. } | Command::Dismantle { .. } => Some(System::Craft),
            Command::Research
            | Command::Reroll
            | Command::PickDoctrine { .. }
            | Command::Archive { .. } => Some(System::Research),
            Command::ClaimTask { .. } => Some(System::Tasks),
            Command::Upgrade { .. } => Some(System::Armory),
            Command::Collapse | Command::Carry { .. } => Some(System::Collapse),
            Command::Heal { .. } | Command::HealAll { .. } => Some(System::Medicine),
            Command::SetMedLine { .. } => Some(System::MedLine),
        }
    }
}
