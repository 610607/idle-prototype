//! 玩家的意图：每个操作是一条可以序列化的命令（`{"cmd": …}`），网页、文字版、评估工具和
//! 存档里的命令记录用的是同一个样子。命令怎么执行在 `mech::commands`；这里只有类型和它归哪个
//! 解锁组，放在局面组（docs/design-v2-decouple.md 第 1 步）。

use crate::data::hooks;
use crate::data::unlocks::System;
use crate::data::Gambit;
use crate::mech::state::Dial;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    ChooseMap {
        index: usize,
    },
    SetRoute {
        squad: u32,
        route: Vec<u16>,
    },
    SetSquad {
        squad: u32,
        members: Vec<u32>,
    },
    /// Hard fight: the squad's next trip fights every tile on its route, even ones it would not
    /// surely win (normally it stops in front of those). A loss sends the whole squad to rest.
    Assault {
        squad: u32,
    },
    Garrison {
        op: u32,
        tile: Option<u16>,
    },
    /// Claim a tile; `garrison` also stations that operative there right away (the claim line
    /// names who holds it when nobody stationed would).
    Claim {
        tile: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        garrison: Option<u32>,
    },
    Build {
        tile: u16,
        facility: Option<String>,
    },
    Counter {
        tile: u16,
    },
    Abandon {
        tile: u16,
    },
    SetDial {
        tile: u16,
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
    Seal {
        item: String,
        on: bool,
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
    /// 用药线: switch the rule and set its two lines (heal below `below_pct` of max HP, keep at
    /// least `reserve` medicine).
    SetMedLine {
        on: bool,
        below_pct: i32,
        reserve: i64,
    },
    /// Send a squad to fight one tile once (validated like a one-tile route, previewed the same
    /// way); it comes back and is idle, with no route.
    Dispatch {
        squad: u32,
        tile: u16,
    },
    /// 推进: the squad pushes toward `tile` on its own, one trip per tile still to clear on the
    /// way (`mech::advance`), until it is cleared or a trip would not go well.
    Advance {
        squad: u32,
        tile: u16,
    },
    /// Drop a squad's advance order; a trip under way still comes back.
    StopAdvance {
        squad: u32,
    },
    /// 重摆 (`mech::layout`): the buildings in use on two tiles of ours change places, free.
    MoveBuilding {
        from: u16,
        to: u16,
    },
    /// 建筑升级: the building on a tile gains a level (`mech::layout::upgrade`).
    UpgradeBuilding {
        tile: u16,
    },
    /// The facility on a tile goes into the depot (it stops working and scores a fraction).
    StoreBuilding {
        tile: u16,
    },
    /// A building of this kind from the depot goes onto a plot of homes.
    PlaceBuilding {
        tile: u16,
        facility: String,
    },
    /// 立区 / 撤区 (`mech::zoning`): a district of ours becomes a formal district or a 边街.
    SetFormal {
        district: u16,
        on: bool,
    },
    /// 重划: a tile of ours goes over to the district next door, its residents with it.
    Zone {
        tile: u16,
        district: u16,
    },
    /// 自动摆放 (`mech::layout::auto`): the buildings of a district of ours, the pinned ones
    /// aside, change places (and come out of the depot) until no swap makes it better.
    AutoLayout {
        district: u16,
    },
    /// 钉子: 自动摆放 leaves the building on this tile where it is (or no longer does).
    PinBuilding {
        tile: u16,
        on: bool,
    },
    /// Found a department (`departments.json`): it stays with the organisation.
    FoundDepartment {
        department: String,
    },
    /// Leave a fixed map whose chapter is over (`MapDef::ending`) and choose a random map for
    /// the formal run (`ChooseMap`); founded departments are in place there for free.
    LeaveMap,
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
            Command::Dispatch { .. } => Some(System::Dispatch),
            // 推进 comes with the dispatch office, like standing routes (docs/unlocks.md).
            Command::Advance { .. } | Command::StopAdvance { .. } => Some(System::Routes),
            // Founding is always possible; each department's own `shown_after` gates it.
            Command::FoundDepartment { .. } => None,
            // Only possible once the map's chapter is over (`sim::leave_map` checks).
            Command::LeaveMap => None,
            Command::SetRoute { .. } | Command::Assault { .. } => Some(System::Routes),
            Command::SetSquad { .. } => Some(System::Squad),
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
            // Districts are managed as one block: policies, standing and borders.
            Command::SetPolicy { .. } | Command::SetFormal { .. } | Command::Zone { .. } => {
                Some(System::Policy)
            }
            Command::SetPriority { .. } => Some(System::Priority),
            // 用药线 belongs with the other medicine controls, not the general rules.
            Command::SetRule { rule, .. } if rule == hooks::RULE_AUTO_MEDICATE => {
                Some(System::MedLine)
            }
            Command::SetRule { .. } => Some(System::Rules),
            Command::SetGambits { .. } => Some(System::Gambits),
            Command::Equip { .. } => Some(System::Equipment),
            Command::Research
            | Command::Reroll
            | Command::PickDoctrine { .. }
            | Command::Archive { .. } => Some(System::Research),
            Command::ClaimTask { .. } => Some(System::Tasks),
            Command::Upgrade { .. } => Some(System::Armory),
            Command::Collapse | Command::Carry { .. } => Some(System::Collapse),
            Command::Heal { .. } => Some(System::Medicine),
            Command::SetMedLine { .. } => Some(System::MedLine),
        }
    }
}
