//! 试运行（docs/design-v2-decouple.md“分组”第 9 组，编排）：在局面的副本上执行一条命令，
//! 量前后两份读数，逐项判断“变好还是变坏”。客户端只给每一项起名字、排数的格式。

use crate::data::{Res, Resources};
use crate::l10n::Text;
use crate::mech::economy;
use crate::mech::state::{GameState, Phase};
use crate::mech::{commands, intent::Command};
use serde::Serialize;

/// 试运行要比的读数。
#[derive(Serialize, Clone, PartialEq)]
pub struct Metrics {
    pub resources: Resources,
    /// One per resource (`resources.json` order).
    pub income: Vec<i64>,
    pub power: (i32, i32),
    pub claimable: usize,
    pub trust_targets: Vec<TrustTarget>,
    pub unhoused: i32,
    pub housing: i32,
    pub talent_rate: i32,
    pub roster: usize,
    pub population: i32,
    pub candidates: usize,
}

#[derive(Serialize, Clone, PartialEq)]
pub struct TrustTarget(Text, i32, #[serde(skip)] u16);

/// 局面的读数。
pub fn metrics(state: &GameState) -> Metrics {
    let calc = economy::calc(state);
    let cy = &state.cycle;
    Metrics {
        resources: crate::mech::ledger::balance(cy).clone(),
        income: calc.income.iter().map(|v| v / 100).collect(),
        power: (calc.power_supply, calc.power_demand),
        claimable: crate::mech::world::claimable_tiles(state).len(),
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
    /// 这个街区的信任目标。
    TrustTarget(u16, Text),
    Housing,
    Unhoused,
    Talent,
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
    /// 之前没有这一项。
    Absent,
    /// 人才每小时的进度，x100。
    Talent(i32),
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

/// 一条命令在副本上执行以后：前后两份读数（不在一局里时没有）、变了的每一项。
pub struct Outlook {
    pub before: Option<Metrics>,
    pub after: Option<Metrics>,
    pub changes: Vec<Change>,
}

/// Whether `cmd` would be accepted now: applied to a copy, nothing forecast. The cheap half of
/// [`dry_run`], for callers that only ask yes or no.
pub fn accepts(state: &GameState, cmd: &Command) -> bool {
    let mut copy = state.scratch();
    commands::apply(&mut copy, cmd).is_ok()
}

pub struct Refusal {
    pub reason: String,
    pub shortfall: Option<Resources>,
}

/// 在局面的副本上执行 `cmd`，说会变什么。命令被拒绝时是原因。不动 `state`。
pub fn dry_run(state: &GameState, cmd: &Command) -> Result<Outlook, Refusal> {
    // Between cycles there is no map to measure (and `collapse` clears it).
    let active = |s: &GameState| s.cycle.phase == Phase::Active;
    let before = active(state).then(|| metrics(state));
    let mut copy = state.scratch();
    commands::apply(&mut copy, cmd).map_err(|reason| Refusal {
        reason,
        shortfall: copy.command_shortfall.take(),
    })?;
    let after = active(&copy).then(|| metrics(&copy));
    let changes = match (&before, &after) {
        (Some(b), Some(a)) => changes(b, a),
        _ => vec![],
    };
    Ok(Outlook {
        before,
        after,
        changes,
    })
}
