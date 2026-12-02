//! 试运行（docs/design-v2-decouple.md“分组”第 9 组，编排）：在局面的副本上执行一条命令，往后推
//! 潮汐表，量前后两份读数，逐项判断“变好还是变坏”。客户端只给每一项起名字、排数的格式。

use crate::data::{Res, Resources};
use crate::l10n::Text;
use crate::mech::state::{GameState, Phase, TideEntry};
use crate::mech::{commands, intent::Command};
use crate::mech::{economy, sim, world};
use serde::Serialize;

/// 试运行要比的读数。
#[derive(Serialize, Clone, PartialEq)]
pub struct Metrics {
    pub resources: Resources,
    /// One per resource (`resources.json` order).
    pub income: Vec<i64>,
    pub power: (i32, i32),
    pub border: usize,
    pub alerts: usize,
    pub claimable: usize,
    pub held: usize,
    pub lost: usize,
    pub lost_tiles: Vec<u16>,
    pub trust_targets: Vec<TrustTarget>,
    pub unhoused: i32,
    pub housing: i32,
    pub talent_rate: i32,
    pub self_sufficient: bool,
    pub roster: usize,
    pub population: i32,
    pub candidates: usize,
}

#[derive(Serialize, Clone, PartialEq)]
pub struct TrustTarget(Text, i32, #[serde(skip)] u16);

/// 局面和它往后的潮汐表的读数。
pub fn metrics(state: &GameState, tide: &[TideEntry]) -> Metrics {
    let calc = economy::calc(state);
    let cy = &state.cycle;
    let mut lost_tiles: Vec<u16> = tide
        .iter()
        .filter(|e| !e.held && !e.skipped_alert)
        .map(|e| e.tile)
        .collect();
    lost_tiles.sort();
    lost_tiles.dedup();
    Metrics {
        resources: cy.resources.clone(),
        income: calc.income.iter().map(|v| v / 100).collect(),
        power: (calc.power_supply, calc.power_demand),
        border: world::border_tiles(cy).len(),
        alerts: crate::mech::world::alert_tiles(state).len(),
        claimable: crate::mech::world::claimable_tiles(state).len(),
        held: tide.iter().filter(|e| e.held).count(),
        lost: tide.iter().filter(|e| !e.held && !e.skipped_alert).count(),
        lost_tiles,
        trust_targets: calc
            .districts
            .iter()
            .filter(|d| d.owned > 0)
            .map(|d| TrustTarget(cy.district(d.id).name.clone(), d.trust_target, d.id))
            .collect(),
        unhoused: calc.districts.iter().map(|d| d.unhoused).sum(),
        housing: calc.districts.iter().map(|d| d.housing).sum(),
        talent_rate: calc
            .districts
            .iter()
            .map(|d| d.talent_rate.values().sum::<i32>())
            .sum(),
        self_sufficient: sim::self_sufficient(state),
        roster: cy.roster_size(),
        population: cy.districts().map(|d| d.population).sum(),
        candidates: cy.candidate_count(),
    }
}

/// 变了的是哪一项。
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// 这种资源的存量。
    Resource(Res),
    /// 这种资源的每小时产出。
    Income(Res),
    Power,
    Border,
    /// 潮汐表里守不住的次数。
    TideLost,
    /// 潮汐表里守不住的格子。
    LostTiles,
    Alerts,
    /// 这个街区的信任目标。
    TrustTarget(u16, Text),
    Housing,
    Unhoused,
    Talent,
    SelfSufficient,
    Roster,
    Population,
    Candidates,
}

/// 一项读数的值。
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// 一个数。
    Count(i64),
    /// 每小时的产出，x100。
    Rate(i64),
    /// 供电和用电。
    Power(i32, i32),
    /// 次数。
    Times(usize),
    /// 一组格子。
    Tiles(Vec<u16>),
    /// 之前没有这一项。
    Absent,
    /// 人才每小时的进度，x100。
    Talent(i32),
    /// 是或否。
    Flag(bool),
}

/// 变了的一项：前后的值，和变好还是变坏（引擎的判断，客户端只上色）。
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub kind: Kind,
    pub before: Value,
    pub after: Value,
    pub better: bool,
}

/// 两份读数之间变了的每一项，按固定的顺序。
pub fn changes(a: &Metrics, b: &Metrics) -> Vec<Change> {
    let mut out = Vec::new();
    for r in Res::all() {
        let (ra, rb) = (a.resources[r], b.resources[r]);
        if ra != rb {
            out.push(Change {
                kind: Kind::Resource(r),
                before: Value::Count(ra),
                after: Value::Count(rb),
                better: rb > ra,
            });
        }
    }
    for r in Res::all() {
        let i = r.idx();
        if a.income[i] != b.income[i] {
            out.push(Change {
                kind: Kind::Income(r),
                before: Value::Rate(a.income[i]),
                after: Value::Rate(b.income[i]),
                better: b.income[i] > a.income[i],
            });
        }
    }
    if a.power != b.power {
        let ok_a = a.power.0 >= a.power.1;
        let ok_b = b.power.0 >= b.power.1;
        out.push(Change {
            kind: Kind::Power,
            before: Value::Power(a.power.0, a.power.1),
            after: Value::Power(b.power.0, b.power.1),
            better: (ok_b && !ok_a)
                || (ok_a == ok_b && (b.power.0 - b.power.1) >= (a.power.0 - a.power.1)),
        });
    }
    if a.border != b.border {
        out.push(Change {
            kind: Kind::Border,
            before: Value::Count(a.border as i64),
            after: Value::Count(b.border as i64),
            better: b.border < a.border,
        });
    }
    if a.lost != b.lost || a.held != b.held {
        out.push(Change {
            kind: Kind::TideLost,
            before: Value::Times(a.lost),
            after: Value::Times(b.lost),
            better: b.lost < a.lost || (b.lost == a.lost && b.held >= a.held),
        });
    }
    if a.lost_tiles != b.lost_tiles {
        out.push(Change {
            kind: Kind::LostTiles,
            before: Value::Tiles(a.lost_tiles.clone()),
            after: Value::Tiles(b.lost_tiles.clone()),
            better: b.lost_tiles.len() <= a.lost_tiles.len(),
        });
    }
    if a.alerts != b.alerts {
        out.push(Change {
            kind: Kind::Alerts,
            before: Value::Count(a.alerts as i64),
            after: Value::Count(b.alerts as i64),
            better: b.alerts < a.alerts,
        });
    }
    for TrustTarget(name, ta, id) in &a.trust_targets {
        if let Some(TrustTarget(_, tb, _)) = b.trust_targets.iter().find(|n| &n.0 == name) {
            if ta != tb {
                out.push(Change {
                    kind: Kind::TrustTarget(*id, name.clone()),
                    before: Value::Count(*ta as i64),
                    after: Value::Count(*tb as i64),
                    better: tb > ta,
                });
            }
        }
    }
    for TrustTarget(name, tb, id) in &b.trust_targets {
        if !a.trust_targets.iter().any(|n| &n.0 == name) {
            out.push(Change {
                kind: Kind::TrustTarget(*id, name.clone()),
                before: Value::Absent,
                after: Value::Count(*tb as i64),
                better: true,
            });
        }
    }
    // Building over a home: residents stay for now but have nowhere to live later.
    if a.housing != b.housing {
        out.push(Change {
            kind: Kind::Housing,
            before: Value::Count(a.housing as i64),
            after: Value::Count(b.housing as i64),
            better: b.housing > a.housing,
        });
    }
    if a.unhoused != b.unhoused {
        out.push(Change {
            kind: Kind::Unhoused,
            before: Value::Count(a.unhoused as i64),
            after: Value::Count(b.unhoused as i64),
            better: b.unhoused < a.unhoused,
        });
    }
    if a.talent_rate != b.talent_rate {
        out.push(Change {
            kind: Kind::Talent,
            before: Value::Talent(a.talent_rate),
            after: Value::Talent(b.talent_rate),
            better: b.talent_rate > a.talent_rate,
        });
    }
    if a.self_sufficient != b.self_sufficient {
        out.push(Change {
            kind: Kind::SelfSufficient,
            before: Value::Flag(a.self_sufficient),
            after: Value::Flag(b.self_sufficient),
            better: b.self_sufficient,
        });
    }
    if a.roster != b.roster {
        out.push(Change {
            kind: Kind::Roster,
            before: Value::Count(a.roster as i64),
            after: Value::Count(b.roster as i64),
            better: b.roster > a.roster,
        });
    }
    if a.population != b.population {
        out.push(Change {
            kind: Kind::Population,
            before: Value::Count(a.population as i64),
            after: Value::Count(b.population as i64),
            better: b.population > a.population,
        });
    }
    // Only new candidates: hiring one away is already shown as a roster change.
    if b.candidates > a.candidates {
        out.push(Change {
            kind: Kind::Candidates,
            before: Value::Count(a.candidates as i64),
            after: Value::Count(b.candidates as i64),
            better: b.candidates > a.candidates,
        });
    }
    out
}

/// 一条命令在副本上执行以后：前后两份读数（不在一局里时没有）、变了的每一项、往后的潮汐表。
pub struct Outlook {
    pub before: Option<Metrics>,
    pub after: Option<Metrics>,
    pub changes: Vec<Change>,
    pub tide_after: Vec<TideEntry>,
}

/// 反击 `tile` 能不能解除告急：在局面的副本上执行反击命令，命令被接受并且之后这一格不再告急。
/// 不动 `state`。文字版拿它挑菜单里的反击和“守不住就放弃”。
pub fn counter_lifts(state: &GameState, tile: u16) -> bool {
    let mut copy = state.clone();
    let ok = commands::apply(&mut copy, &Command::Counter { tile }).is_ok();
    ok && !copy.cycle.is_alert(tile)
}

/// Whether `cmd` would be accepted now: applied to a copy, nothing forecast. The cheap half of
/// [`dry_run`], for callers that only ask yes or no.
pub fn accepts(state: &GameState, cmd: &Command) -> bool {
    let mut copy = state.clone();
    copy.reports.clear();
    commands::apply(&mut copy, cmd).is_ok()
}

/// 试运行的便宜版，给机器人比候选命令用：在局面的副本上执行 `cmd`，往后算潮汐表，只数来潮失守
/// 几次；数到 `below` 次就不算了。命令被拒绝、或者失守不少于 `below` 次时是 `None`。数出来的和
/// [`dry_run`] 的 `tide_after` 里数的一样（同一个副本、同一段预报，只是可能提前停）。
pub fn lost_below(state: &GameState, cmd: &Command, below: usize) -> Option<usize> {
    let mut copy = state.clone();
    copy.reports.clear();
    commands::apply(&mut copy, cmd).ok()?;
    if copy.cycle.phase != Phase::Active {
        return (below > 0).then_some(0);
    }
    sim::forecast_below(&copy, copy.cycle.pace().tide_horizon, below).map(|t| sim::lost_in(&t))
}

pub struct Refusal {
    pub reason: String,
    pub shortfall: Option<Resources>,
}

/// 在局面的副本上执行 `cmd`，说会变什么；`tide` 是现在往后的潮汐表（`sim::forecast`，客户端
/// 有缓存）。命令被拒绝时是原因。不动 `state`。
pub fn dry_run(state: &GameState, tide: &[TideEntry], cmd: &Command) -> Result<Outlook, Refusal> {
    // Between cycles there is no map to measure (and `collapse` clears it).
    let active = |s: &GameState| s.cycle.phase == Phase::Active;
    let before = active(state).then(|| metrics(state, tide));
    let mut copy = state.clone();
    copy.reports.clear();
    commands::apply(&mut copy, cmd).map_err(|reason| Refusal {
        reason,
        shortfall: copy.command_shortfall.take(),
    })?;
    let tide_after = if copy.cycle.phase == Phase::Active {
        sim::forecast(&copy, copy.cycle.pace().tide_horizon)
    } else {
        vec![]
    };
    let after = active(&copy).then(|| metrics(&copy, &tide_after));
    let changes = match (&before, &after) {
        (Some(b), Some(a)) => changes(b, a),
        _ => vec![],
    };
    Ok(Outlook {
        before,
        after,
        changes,
        tide_after,
    })
}
