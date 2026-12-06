//! 解锁登记表（`content/unlocks.json`，docs/unlocks.md）：游戏里的每个系统挂在一个解锁 id 上，
//! 每个解锁写明它管哪些命令组（[`System`]）、哪些建筑、哪些规章，开放的条件（[`Condition`]，
//! 封闭的清单）和排在哪个解锁之后。哪些解锁开局就开由开局配置的“档案”（[`Profile`]）决定：
//! 随机地图的局用 `default`，全部开放。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A command group / view block that an unlock can gate. Every `Command` maps to at most one of
/// these (`mech::intent::Command::system`, an exhaustive match).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum System {
    /// Sending a squad to fight one tile once (`Command::Dispatch`).
    Dispatch,
    /// Routes of several tiles and hard fights.
    Routes,
    /// Who is in which squad.
    Squad,
    Claim,
    Build,
    Hire,
    Customize,
    Garrison,
    Policy,
    Priority,
    Rules,
    Gambits,
    Equipment,
    Research,
    Tasks,
    Armory,
    Dial,
    /// Counter-attacks and abandoning tiles.
    Counter,
    /// Retiring, locking operatives, sealing items.
    Retire,
    Collapse,
    /// Healing operatives with medicine.
    Medicine,
    /// 用药线: the automatic heal and its two lines.
    MedLine,
    /// View block: 威胁 (the threat reading) and the 来潮 forecast (the forecast also shows with
    /// `Garrison`).
    Threat,
    /// View block: 本轮成果 (the cycle's results and their breakdown).
    Score,
    /// View block: 电力 (supply and demand).
    Power,
    /// View block: 组织等级 (the organisation's level and its perks).
    OrgLevel,
    /// View block: 反应图鉴 (the reaction codex, part of the 研究 block): open on its own before
    /// research is.
    Codex,
    /// 重摆: moving buildings between tiles, the depot, 自动摆放 and 钉子 (the planning office).
    Layout,
    /// 工坊造装备、拆装备（`Command::Craft`、`Command::Dismantle`）。
    Craft,
    /// 街区的地位和边界：立区、撤区、划格（`Command::SetFormal`、`Command::Zone`）。政策另算
    /// （`Policy`），教学关只开这一块。
    District,
    /// 暂停这张图（`Command::Pause`、`Command::Resume`，#257）。
    Pause,
    /// 家的信箱：点收带回来的东西（`Command::ClaimParcel`，#260）。
    Mailbox,
    /// 任务板：出发去做任务、打任务（`Command::StartMission`、`Command::MissionFight`，#259）。
    Missions,
}

impl System {
    pub const ALL: [System; 33] = [
        System::Dispatch,
        System::Routes,
        System::Squad,
        System::Claim,
        System::Build,
        System::Hire,
        System::Customize,
        System::Garrison,
        System::Policy,
        System::Priority,
        System::Rules,
        System::Gambits,
        System::Equipment,
        System::Research,
        System::Tasks,
        System::Armory,
        System::Dial,
        System::Counter,
        System::Retire,
        System::Collapse,
        System::Medicine,
        System::MedLine,
        System::Threat,
        System::Score,
        System::Power,
        System::OrgLevel,
        System::Codex,
        System::Layout,
        System::Craft,
        System::District,
        System::Pause,
        System::Mailbox,
        System::Missions,
    ];
}

/// When an unlock opens: a condition (`data::condition`, R5). `"always"`: as soon as its `after`
/// is; `"never"`: only a grant opens it (`mech::unlocks::grant`: a department, the cycle shell).
pub use super::condition::Condition;

/// A board tile in a content file: its index, or its label (`"H7"`: column letter, row number).
pub fn tile_ref<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Ref {
        Index(u16),
        Label(String),
    }
    match Ref::deserialize(d)? {
        Ref::Index(i) => Ok(i),
        Ref::Label(s) => parse_label(&s)
            .ok_or_else(|| serde::de::Error::custom(format!("not a tile label: {s}"))),
    }
}

/// `"H7"` → the board index (column letter A.., row number from 1).
pub fn parse_label(s: &str) -> Option<u16> {
    let s = s.trim();
    let mut ch = s.chars();
    let col = ch.next()?.to_ascii_uppercase();
    if !col.is_ascii_uppercase() {
        return None;
    }
    let row: i32 = ch.as_str().parse().ok()?;
    crate::data::board::idx(col as i32 - 'A' as i32, row - 1)
}

/// The pseudo facility id for housing in `facilities` lists and `Built` conditions.
pub const HOUSING: &str = crate::data::hooks::HOUSING;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnlockDef {
    pub id: String,
    /// Command groups / view blocks this unlock opens.
    #[serde(default)]
    pub gates: Vec<System>,
    /// Buildings (facility ids or `housing`) this unlock opens; a build of one is refused before.
    #[serde(default)]
    pub facilities: Vec<String>,
    /// Automation rule ids this unlock opens.
    #[serde(default)]
    pub rules: Vec<String>,
    pub when: Condition,
    /// An unlock listed earlier that must be open first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub hint: String,
}

/// Which unlocks a game starts with.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Profile {
    /// Everything open: no unlock state is kept at all (today's random-map games).
    #[serde(default)]
    pub all: bool,
    /// Open at the start.
    #[serde(default)]
    pub open: Vec<String>,
    /// Conditions that differ from the registry's in this profile.
    #[serde(default)]
    pub when: BTreeMap<String, Condition>,
    /// Founding conditions of departments that differ from `departments.json`'s in this profile.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub departments: BTreeMap<String, Condition>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Registry {
    pub unlocks: Vec<UnlockDef>,
    /// Facility ids no unlock gates beyond the build system itself.
    #[serde(default)]
    pub ungated_facilities: Vec<String>,
    pub profiles: BTreeMap<String, Profile>,
    /// The organisation's 规章和档案 (`Org::records`): what was done once and what it opened for
    /// every later run, in the order they are shown.
    #[serde(default)]
    pub records: Vec<RecordDef>,
}

/// One entry of the 规章和档案 page: done once (a map's ending records it), kept by the
/// organisation for good. Texts in `locales/<lang>/content.json`: `record.<id>.did` (what was
/// done), `record.<id>.got` (what it opened).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecordDef {
    pub id: String,
    #[serde(skip)]
    pub did: String,
    #[serde(skip)]
    pub got: String,
}

impl Registry {
    pub fn get(&self, id: &str) -> Option<&UnlockDef> {
        self.unlocks.iter().find(|u| u.id == id)
    }
    pub fn of_system(&self, s: System) -> Option<&UnlockDef> {
        self.unlocks.iter().find(|u| u.gates.contains(&s))
    }
    pub fn of_facility(&self, id: &str) -> Option<&UnlockDef> {
        self.unlocks
            .iter()
            .find(|u| u.facilities.iter().any(|f| f == id))
    }
    pub fn of_rule(&self, id: &str) -> Option<&UnlockDef> {
        self.unlocks
            .iter()
            .find(|u| u.rules.iter().any(|r| r == id))
    }
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.get(id)
    }
    pub fn record(&self, id: &str) -> Option<&RecordDef> {
        self.records.iter().find(|r| r.id == id)
    }

    /// Problems with the registry against the rest of the content.
    pub fn check(
        &self,
        facility_ok: impl Fn(&str) -> bool,
        rule_ok: impl Fn(&str) -> bool,
    ) -> Vec<String> {
        let mut errs = Vec::new();
        for (k, u) in self.unlocks.iter().enumerate() {
            if self.unlocks[..k].iter().any(|x| x.id == u.id) {
                errs.push(format!("unlock {}: duplicate id", u.id));
            }
            if let Some(a) = &u.after {
                if !self.unlocks[..k].iter().any(|x| &x.id == a) {
                    errs.push(format!(
                        "unlock {}: after {a} is not an earlier unlock",
                        u.id
                    ));
                }
            }
            for f in &u.facilities {
                if f != HOUSING && !facility_ok(f) {
                    errs.push(format!("unlock {}: unknown facility {f}", u.id));
                }
            }
            for r in &u.rules {
                if !rule_ok(r) {
                    errs.push(format!("unlock {}: unknown rule {r}", u.id));
                }
            }
        }
        for s in System::ALL {
            let n = self.unlocks.iter().filter(|u| u.gates.contains(&s)).count();
            if n != 1 {
                errs.push(format!(
                    "unlocks: system {s:?} is gated by {n} unlocks (want one)"
                ));
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for f in self
            .unlocks
            .iter()
            .flat_map(|u| u.facilities.iter())
            .chain(self.ungated_facilities.iter())
        {
            if !seen.insert(f.as_str()) {
                errs.push(format!("unlocks: facility {f} listed twice"));
            }
            if f != HOUSING && !facility_ok(f) {
                errs.push(format!("unlocks: unknown facility {f}"));
            }
        }
        for (k, r) in self.records.iter().enumerate() {
            if self.records[..k].iter().any(|x| x.id == r.id) {
                errs.push(format!("record {}: duplicate id", r.id));
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for r in self.unlocks.iter().flat_map(|u| u.rules.iter()) {
            if !seen.insert(r.as_str()) {
                errs.push(format!("unlocks: rule {r} listed twice"));
            }
        }
        for (pid, p) in &self.profiles {
            for id in p.open.iter().chain(p.when.keys()) {
                if self.get(id).is_none() {
                    errs.push(format!("unlock profile {pid}: unknown unlock {id}"));
                }
            }
        }
        errs
    }
}

/// A department (`content/departments.json`, docs/unlocks.md): founded once with a command, it
/// stays with the organisation and opens its `grants` at the start of every later cycle too.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DepartmentDef {
    pub id: String,
    /// When it can be founded.
    pub when: Condition,
    /// What founding it costs.
    #[serde(default)]
    pub cost: crate::data::Resources,
    /// Unlock ids it opens while founded.
    #[serde(default)]
    pub grants: Vec<String>,
    /// An unlock that must be open before the department is listed at all (none: always).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown_after: Option<String>,
    /// Rules (规章) switched on when it is founded (the player may switch them off again).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules_on: Vec<String>,
    /// False while the automation it stands for is not built yet: foundable, grants nothing.
    #[serde(default)]
    pub wired: bool,
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub desc: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Departments {
    pub departments: Vec<DepartmentDef>,
}

impl Departments {
    pub fn get(&self, id: &str) -> Option<&DepartmentDef> {
        self.departments.iter().find(|d| d.id == id)
    }

    /// Problems with the departments against the unlock registry.
    pub fn check(&self, reg: &Registry) -> Vec<String> {
        let mut errs = Vec::new();
        for (k, d) in self.departments.iter().enumerate() {
            if self.departments[..k].iter().any(|x| x.id == d.id) {
                errs.push(format!("department {}: duplicate id", d.id));
            }
            for g in d.grants.iter().chain(d.shown_after.iter()) {
                if reg.get(g).is_none() {
                    errs.push(format!("department {}: unknown unlock {g}", d.id));
                }
            }
            if !d.wired && !d.grants.is_empty() {
                errs.push(format!("department {}: not wired but grants", d.id));
            }
            if matches!(d.when, Condition::Never) {
                errs.push(format!("department {}: can never be founded", d.id));
            }
        }
        for (pid, p) in &reg.profiles {
            for (did, c) in &p.departments {
                if self.get(did).is_none() {
                    errs.push(format!("profile {pid}: unknown department {did}"));
                }
                if matches!(c, Condition::Never) {
                    errs.push(format!(
                        "profile {pid}: department {did} can never be founded"
                    ));
                }
            }
        }
        errs
    }
}
