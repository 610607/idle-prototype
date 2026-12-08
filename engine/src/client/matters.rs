//! 有事要管（docs/design-v2-ui.md 第十二节第 6 条）：局面里每一件要玩家管的“事”，一份清单。
//! 底部的待办条（视图的 `pending`）和每格的 `matters` 都从这一份里出来，不各算各的：
//!
//! - `view::build` 先把事全列出来（[`Matter`]，种类是 [`MatterKind`]，按待办条原来的先后），
//! - 带格子的事挂到那一格的 `matters` 上（[`MatterView`]），
//! - 待办条照 [`bar`] 的规矩取：进待办条的种类才取。
//!
//! 每格的事和待办条互相指得到：格子上的事有 `pending`（它在待办条里的那一行），待办条的每一行
//! 有 `tile`。这里的测试拴住两边一致。
//!
//! 种类是枚举，每种的名字、图标、轻重、进不进待办条、归哪个命令组都在 [`MatterKind`] 的方法里，
//! 没有兜底分支：加一种事编译时就得把这些都定下来。不按内容 id 写特例。

use crate::client::refs::{self, Ref};
use crate::data::refs::RefKind;
use crate::data::unlocks::System;
use crate::kernel::geom::Cell;
use crate::mech::state::GameState;
use serde::Serialize;

/// 一件事有多急。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// 再不管就丢东西：告急、来潮会打下、环线撤回。
    Urgent,
    /// 卡住了，不管也不丢：小队撞墙、建筑停工、小队没事做。
    Warn,
    /// 可以做的好事：可占领、可定政策、候选人、研究、装备。
    Chance,
}

/// 事的种类。`id` 是格子清单里的种类 id，`bar_kind` 是它在待办条里的 `kind`（两边大多相同，
/// 环线撤回在待办条里沿用 `route`）。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatterKind {
    /// 镇守度满，可占领或可镇压（`world::claimable_tiles`）。
    Claim,
    /// 候选人想入伙。
    Candidate,
    /// 街区信任够了，可以定政策（挂在这个街区自己的第一格上）。
    Policy,
    /// 研究：挑一条条令，或情报够研究一次。
    Research,
    /// 教学关：仓库里的装备没人带。
    Equip,
    /// 建筑停工：自己没告急的格子上，要人的建筑一个人也没上工。
    Idle,
}

impl MatterKind {
    pub const ALL: [MatterKind; 6] = [
        MatterKind::Claim,
        MatterKind::Candidate,
        MatterKind::Policy,
        MatterKind::Research,
        MatterKind::Equip,
        MatterKind::Idle,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MatterKind::Claim => "claim",
            MatterKind::Candidate => "candidate",
            MatterKind::Policy => "policy",
            MatterKind::Research => "research",
            MatterKind::Equip => "equip",
            MatterKind::Idle => "idle",
        }
    }

    /// 在待办条里的 `kind`；不进待办条的是 `None`（停工：网页另从小队和格子上读，界面
    /// 改版时再定要不要进条）。
    pub fn bar_kind(self) -> Option<&'static str> {
        match self {
            MatterKind::Idle => None,
            k => Some(k.id()),
        }
    }

    /// 图标 id（`icons/pixel/<id>.txt`）。
    pub fn icon(self) -> &'static str {
        match self {
            MatterKind::Claim => "check",
            MatterKind::Candidate => "candidate",
            MatterKind::Policy => "policy",
            MatterKind::Research => "trait-book",
            MatterKind::Equip => "equip",
            // 借用工人职业的图标；停工要一张自己的图（docs/design-v2-ui.md 第十二节）。
            MatterKind::Idle => "prof-worker",
        }
    }

    pub fn level(self) -> Level {
        match self {
            MatterKind::Idle => Level::Warn,
            MatterKind::Claim
            | MatterKind::Candidate
            | MatterKind::Policy
            | MatterKind::Research
            | MatterKind::Equip => Level::Chance,
        }
    }

    /// 这种事归哪个命令组：组还没开的（教学关）不列。
    pub fn system(self) -> Option<System> {
        match self {
            MatterKind::Claim => Some(System::Claim),
            MatterKind::Candidate => Some(System::Hire),
            MatterKind::Policy => Some(System::Policy),
            MatterKind::Research => Some(System::Research),
            MatterKind::Equip => Some(System::Equipment),
            MatterKind::Idle => Some(System::Build),
        }
    }

    /// 这种事的短名（紧凑档的卡片标题、文字版“格子上的事”）。
    pub fn name(self) -> String {
        crate::t!(&format!("view.matter.{}", self.id()))
    }
}

/// 一件事（`view::build` 列出来的，待办条和格子清单的同一份来源）。
#[derive(Clone, Debug)]
pub struct Matter {
    pub kind: MatterKind,
    /// 详情的一句话（待办条上就是这一句）。
    pub text: String,
    pub tile: Option<Cell>,
    pub op: Option<u32>,
    pub candidate: Option<u32>,
    pub district: Option<u16>,
    pub squad: Option<u32>,
    /// 停工的那座建筑（设施 id）。
    pub facility: Option<String>,
}

impl Matter {
    pub fn new(kind: MatterKind, text: String) -> Matter {
        Matter {
            kind,
            text,
            tile: None,
            op: None,
            candidate: None,
            district: None,
            squad: None,
            facility: None,
        }
    }
}

/// 一格上的一件事（视图每格的 `matters`）：浮在格子头顶的图标和点开的详情要的东西。
#[derive(Serialize, Clone, Debug)]
pub struct MatterView {
    /// 种类 id（[`MatterKind::id`]）。
    pub kind: &'static str,
    /// 短名。
    pub name: String,
    pub level: Level,
    /// 图标 id（`icons/pixel/<id>.txt`）。
    pub icon: &'static str,
    /// 详情的一句话（和待办条上的同一句）。
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squad: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facility: Option<String>,
    /// 引用（docs/ref-contract.md）：上面几个编号各自指的东西，有哪个给哪个。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squad_ref: Option<Ref>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facility_ref: Option<Ref>,
    /// 它在待办条（视图的 `pending`）里的那一行；不进待办条的种类没有。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<usize>,
}

/// 待办条从事里怎么取（见模块说明）。返回进条的每件事的下标，和每件事在待办条里的行号（没进条的
/// 是 `None`）。
pub fn bar(matters: &[Matter]) -> (Vec<usize>, Vec<Option<usize>>) {
    let mut lines = Vec::new();
    let mut at = vec![None; matters.len()];
    for (k, m) in matters.iter().enumerate() {
        if m.kind.bar_kind().is_none() {
            continue;
        }
        at[k] = Some(lines.len());
        lines.push(k);
    }
    (lines, at)
}

impl MatterView {
    pub fn of(state: &GameState, m: &Matter, pending: Option<usize>) -> MatterView {
        MatterView {
            op_ref: m.op.map(|x| refs::get(state, RefKind::Op, x)),
            candidate_ref: m.candidate.map(|x| refs::get(state, RefKind::Candidate, x)),
            district_ref: m.district.map(|x| refs::get(state, RefKind::District, x)),
            squad_ref: m.squad.map(|x| refs::get(state, RefKind::Squad, x)),
            facility_ref: m
                .facility
                .as_deref()
                .map(|x| refs::of(RefKind::Facility, x)),
            kind: m.kind.id(),
            name: m.kind.name(),
            level: m.kind.level(),
            icon: m.kind.icon(),
            text: m.text.clone(),
            op: m.op,
            candidate: m.candidate,
            district: m.district,
            squad: m.squad,
            facility: m.facility.clone(),
            pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每种事都有短名，图标文件都在。
    #[test]
    fn every_kind_has_a_name_and_an_icon() {
        let icons = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../icons/pixel");
        for k in MatterKind::ALL {
            assert!(
                crate::l10n::has(&format!("view.matter.{}", k.id())),
                "{k:?}: no name"
            );
            assert!(
                icons.join(format!("{}.txt", k.icon())).exists(),
                "{k:?}: no icon {}",
                k.icon()
            );
        }
    }

    /// 待办条里指向某格的每一条，都在那一格的清单里（清单那一件指回这一行）；折叠行列的每一格
    /// （这一种的全部格子，连同另列出来的前几件），清单里都有一件同种的事。反过来，格子清单里进待办条的每一件，要么在待办条里有指向
    /// 这一格的一行；不进待办条的种类不指向待办条。
    fn bar_and_tiles_agree(v: &crate::client::view::View, at: &str) -> usize {
        let kind_of = |id: &str| {
            *MatterKind::ALL
                .iter()
                .find(|k| k.id() == id)
                .unwrap_or_else(|| panic!("{at}: unknown matter kind {id}"))
        };
        for (k, p) in v.pending.iter().enumerate() {
            if let Some(t) = p.tile {
                let here = &v.tiles[t as usize].matters;
                assert!(
                    here.iter().any(|m| m.pending == Some(k)
                        && kind_of(m.kind).bar_kind() == Some(p.kind)
                        && m.text == p.text),
                    "{at}: bar line {k} ({}) is not on tile {t}",
                    p.text
                );
            }
        }
        let mut n = 0;
        for tv in &v.tiles {
            for m in &tv.matters {
                n += 1;
                let kind = kind_of(m.kind);
                match (kind.bar_kind(), m.pending) {
                    (None, p) => assert_eq!(p, None, "{at}: {} points at the bar", m.kind),
                    (Some(bk), Some(k)) => {
                        let p = &v.pending[k];
                        assert!(
                            p.kind == bk && p.tile == Some(tv.i) && p.text == m.text,
                            "{at}: {} on {} points at bar line {k}, which is not it",
                            m.kind,
                            tv.r#ref.name
                        );
                    }
                    (Some(_), None) => {
                        panic!("{at}: {} on {} is not on the bar", m.kind, tv.r#ref.name)
                    }
                }
            }
        }
        n
    }

    /// 每个内置场景和一局普通开局：待办条和格子清单一致，而且确实有带格子的事可比。
    #[test]
    fn the_bar_and_the_tiles_list_the_same_matters() {
        use crate::client::api::Engine;
        let mut n = 0;
        for name in Engine::scene_names() {
            let mut e = Engine::scene(name, 1_700_000_000, "test").unwrap();
            let v = e.view();
            n += bar_and_tiles_agree(&v, name);
        }
        let mut e = Engine::new(11, 1_700_000_000, "test");
        n += bar_and_tiles_agree(&e.view(), "home");
        assert!(n > 0, "only {n} matters on tiles");
    }

    /// 停工：街区里一个居民都没有时，要人的建筑都挂上停工，带着设施 id；它们不进待办条。
    #[test]
    fn a_building_with_nobody_at_work_is_idle() {
        use crate::client::api::Engine;
        let mut e = Engine::scene("research_pick", 1_700_000_000, "test").unwrap();
        for d in e.state.cycle.districts_mut() {
            d.population = 0;
        }
        let v = e.view();
        let idle: Vec<&MatterView> = v
            .tiles
            .iter()
            .flat_map(|t| t.matters.iter())
            .filter(|m| m.kind == "idle")
            .collect();
        assert!(!idle.is_empty());
        assert!(idle
            .iter()
            .all(|m| m.facility.is_some() && m.pending.is_none()));
        bar_and_tiles_agree(&v, "idle");
    }
}
