//! 有事要管（docs/design-v2-ui.md 第十二节第 6 条）：局面里每一件要玩家管的“事”，一份清单。
//! 底部的待办条（视图的 `pending`）和每格的 `matters` 都从这一份里出来，不各算各的：
//!
//! - `view::build` 先把事全列出来（[`Matter`]，种类是 [`MatterKind`]，按待办条原来的先后），
//! - 带格子的事挂到那一格的 `matters` 上（[`MatterView`]），
//! - 待办条照 [`bar`] 的规矩取：进待办条的种类才取，同一种带格子的事多于
//!   [`SHOWN_PER_KIND`] 件时先放一条“共几件”的折叠行（它的 `tiles` 列出折进去的每一格），再放前几件。
//!
//! 每格的事和待办条互相指得到：格子上的事有 `pending`（它在待办条里的那一行），折叠行有
//! `tiles`，待办条的每一行有 `tile`。这里的测试拴住两边一致。
//!
//! 种类是枚举，每种的名字、图标、轻重、进不进待办条、归哪个命令组都在 [`MatterKind`] 的方法里，
//! 没有兜底分支：加一种事编译时就得把这些都定下来。不按内容 id 写特例。

use crate::client::refs::{self, Ref};
use crate::data::refs::RefKind;
use crate::data::unlocks::System;
use crate::kernel::geom::Cell;
use crate::mech::state::GameState;
use serde::Serialize;

/// 同一种带格子的事，待办条里最多列几件，多的折成一条（原来的 `SHOWN_PER_KIND`）。
pub const SHOWN_PER_KIND: usize = 3;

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
    /// 自己的格子告急（`world::alert_tiles`）。
    Alert,
    /// 镇守度满，可占领或可镇压（`world::claimable_tiles`）。
    Claim,
    /// 候选人想入伙。
    Candidate,
    /// 街区信任够了，可以定政策（挂在这个街区自己的第一格上）。
    Policy,
    /// 预报里下一次来潮会打下这一格（`View::tide`）。
    Defend,
    /// 环线依托的地告急，小队撤回待命（挂在告急的那一格上）。
    Parked,
    /// 小队没事做：在家等、没有路线、路线全在领地里。
    Route,
    /// 研究：挑一条条令，或情报够研究一次。
    Research,
    /// 教学关：仓库里的装备没人带。
    Equip,
    /// 建筑停工：自己没告急的格子上，要人的建筑一个人也没上工。
    Idle,
    /// 小队撞墙：常驻路线上一趟停在这一格前没打（`Trip::stopped_at`）。
    Wall,
}

impl MatterKind {
    pub const ALL: [MatterKind; 11] = [
        MatterKind::Alert,
        MatterKind::Claim,
        MatterKind::Candidate,
        MatterKind::Policy,
        MatterKind::Defend,
        MatterKind::Parked,
        MatterKind::Route,
        MatterKind::Research,
        MatterKind::Equip,
        MatterKind::Idle,
        MatterKind::Wall,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MatterKind::Alert => "alert",
            MatterKind::Claim => "claim",
            MatterKind::Candidate => "candidate",
            MatterKind::Policy => "policy",
            MatterKind::Defend => "defend",
            MatterKind::Parked => "parked",
            MatterKind::Route => "route",
            MatterKind::Research => "research",
            MatterKind::Equip => "equip",
            MatterKind::Idle => "idle",
            MatterKind::Wall => "wall",
        }
    }

    /// 在待办条里的 `kind`；不进待办条的是 `None`（停工、撞墙：网页另从小队和格子上读，界面
    /// 改版时再定要不要进条）。
    pub fn bar_kind(self) -> Option<&'static str> {
        match self {
            MatterKind::Parked => Some("route"),
            MatterKind::Idle | MatterKind::Wall => None,
            k => Some(k.id()),
        }
    }

    /// 多了折成一条时那一条的 `kind`；不折的是 `None`。
    pub fn fold(self) -> Option<&'static str> {
        match self {
            MatterKind::Alert => Some("alert_more"),
            MatterKind::Defend => Some("defend_more"),
            _ => None,
        }
    }

    /// 图标 id（`icons/pixel/<id>.txt`）。
    pub fn icon(self) -> &'static str {
        match self {
            MatterKind::Alert => "alert",
            MatterKind::Claim => "check",
            MatterKind::Candidate => "candidate",
            MatterKind::Policy => "policy",
            MatterKind::Defend => "surge",
            MatterKind::Parked => "route",
            MatterKind::Route => "route",
            MatterKind::Research => "trait-book",
            MatterKind::Equip => "equip",
            // 借用工人职业的图标；停工要一张自己的图（docs/design-v2-ui.md 第十二节）。
            MatterKind::Idle => "prof-worker",
            MatterKind::Wall => "warn",
        }
    }

    pub fn level(self) -> Level {
        match self {
            MatterKind::Alert | MatterKind::Defend | MatterKind::Parked => Level::Urgent,
            MatterKind::Route | MatterKind::Idle | MatterKind::Wall => Level::Warn,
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
            MatterKind::Alert => Some(System::Counter),
            MatterKind::Claim => Some(System::Claim),
            MatterKind::Candidate => Some(System::Hire),
            MatterKind::Policy => Some(System::Policy),
            MatterKind::Defend => Some(System::Garrison),
            MatterKind::Parked | MatterKind::Route | MatterKind::Wall => Some(System::Routes),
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
    /// 它在待办条（视图的 `pending`）里的那一行；不进待办条的种类、或者折进“共几件”那一行的，
    /// 没有（折叠行的 `tiles` 里有这一格）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<usize>,
}

/// 待办条的一行要的东西（`view::PendingView` 由它填）：哪件事（折叠行没有），或折叠行的种类和
/// 折进去的格子。
pub enum BarLine {
    One(usize),
    Fold {
        kind: &'static str,
        count: usize,
        tiles: Vec<Cell>,
    },
}

/// 待办条从事里怎么取（见模块说明）。返回每一行，和每件事在待办条里的行号（没进条的是 `None`）。
pub fn bar(matters: &[Matter]) -> (Vec<BarLine>, Vec<Option<usize>>) {
    let mut lines = Vec::new();
    let mut at = vec![None; matters.len()];
    let mut shown: Vec<(MatterKind, usize)> = Vec::new();
    for (k, m) in matters.iter().enumerate() {
        if m.kind.bar_kind().is_none() {
            continue;
        }
        if let Some(fold) = m.kind.fold() {
            let same: Vec<&Matter> = matters.iter().filter(|x| x.kind == m.kind).collect();
            let i = match shown.iter().position(|(x, _)| *x == m.kind) {
                Some(i) => i,
                None => {
                    if same.len() > SHOWN_PER_KIND {
                        lines.push(BarLine::Fold {
                            kind: fold,
                            count: same.len(),
                            tiles: same.iter().filter_map(|x| x.tile).collect(),
                        });
                    }
                    shown.push((m.kind, 0));
                    shown.len() - 1
                }
            };
            if shown[i].1 >= SHOWN_PER_KIND {
                continue;
            }
            shown[i].1 += 1;
        }
        at[k] = Some(lines.len());
        lines.push(BarLine::One(k));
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
    /// 这一格的一行，要么折在同种的折叠行里；不进待办条的种类不指向待办条。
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
            for &t in &p.tiles {
                assert!(
                    v.tiles[t as usize]
                        .matters
                        .iter()
                        .any(|m| kind_of(m.kind).fold() == Some(p.kind)),
                    "{at}: folded line {k} names tile {t}, which has no such matter"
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
                    (Some(_), None) => assert!(
                        v.pending
                            .iter()
                            .any(|p| Some(p.kind) == kind.fold() && p.tiles.contains(&tv.i)),
                        "{at}: {} on {} is neither on the bar nor folded",
                        m.kind,
                        tv.r#ref.name
                    ),
                }
            }
        }
        n
    }

    /// 每个内置场景和一局随机地图开局：待办条和格子清单一致，而且确实有带格子的事可比。
    #[test]
    fn the_bar_and_the_tiles_list_the_same_matters() {
        use crate::client::api::Engine;
        let mut n = 0;
        let mut folded = 0;
        for name in Engine::scene_names() {
            let mut e = Engine::scene(name, 1_700_000_000, "test").unwrap();
            let v = e.view();
            n += bar_and_tiles_agree(&v, name);
            folded += v.pending.iter().filter(|p| !p.tiles.is_empty()).count();
        }
        let mut e = Engine::new(11, 1_700_000_000, "test");
        e.command(&crate::mech::intent::Command::ChooseMap { index: 0 })
            .unwrap();
        n += bar_and_tiles_agree(&e.view(), "random");
        assert!(n > 10, "only {n} matters on tiles");
        assert!(folded > 0, "no scene folds a long kind");
    }

    /// 停工：街区里一个居民都没有时，要人的建筑都挂上停工，带着设施 id；它们不进待办条。
    #[test]
    fn a_building_with_nobody_at_work_is_idle() {
        use crate::client::api::Engine;
        let mut e = Engine::scene("midgame", 1_700_000_000, "test").unwrap();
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

    /// 折叠：多于几件的种类先放“共几件”，再放前几件；别的种类照原样。
    #[test]
    fn long_kinds_fold_into_one_line_first() {
        let tile = |kind, t| Matter {
            tile: Some(t),
            ..Matter::new(kind, String::new())
        };
        let mut ms: Vec<Matter> = (0..5).map(|t| tile(MatterKind::Alert, t)).collect();
        ms.push(tile(MatterKind::Claim, 9));
        ms.push(tile(MatterKind::Idle, 8));
        let (lines, at) = bar(&ms);
        assert_eq!(lines.len(), 1 + SHOWN_PER_KIND + 1);
        assert!(
            matches!(&lines[0], BarLine::Fold { kind: "alert_more", count: 5, tiles } if tiles.len() == 5)
        );
        assert_eq!(at[0], Some(1));
        assert_eq!(at[SHOWN_PER_KIND], None);
        assert_eq!(at[5], Some(lines.len() - 1));
        assert_eq!(at[6], None);
    }
}
