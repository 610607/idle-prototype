//! 战场（docs/design-v2-refactor.md D5）：把两边的队列和场合交给战斗。
//!
//! 一场战斗的输入由三样东西拼出来：我方的队列、对面的队列（一波一个）、场合。队列是按位置
//! 排好的参战者：进攻时是小队的队列（游戏里的容器，成员带着这一趟的伤）；守城时是开打前临时搭
//! 的防守队列——驻守的队员、民兵或总部守卫、范围内站进来的守城建筑。场合决定其余的一切：对面
//! 是谁、多强，两边开场带什么标签，守军从周围的建筑和街区政策借到什么，学说和军备怎么加。
//!
//! 预演也只有一个入口（[`preview`]）：进攻一条路线、守一次来潮、占一格以后守不守得住，都是
//! “在局面的副本上把战场搭起来打一遍”，不动真的局面。

use crate::data::board;
use crate::data::sentence::{self, Sentence, Who};
use crate::data::{balance, content, FacilityDef, Tag};
use crate::mech::battle::{self, enemy_spec, BattleInput, BattleKind, BattleReport, UnitSpec};
use crate::mech::defense::{self, ClaimForecast};
use crate::mech::economy::{self, EconCalc};
use crate::mech::state::{GameState, SpecialKind, Trip};
use crate::mech::{pressure, world};
use crate::t;

/// 一方的队列：按位置排好的参战者。前后排写在每个人身上，同一排里先进来的站前面。
#[derive(Clone, Debug, Default)]
pub struct Lineup {
    stands: Vec<UnitSpec>,
}

impl Lineup {
    pub fn of(units: &[UnitSpec]) -> Lineup {
        Lineup {
            stands: units.to_vec(),
        }
    }

    /// 站到队尾。
    pub fn push(&mut self, u: UnitSpec) {
        self.stands.push(u);
    }

    pub fn units(&self) -> &[UnitSpec] {
        &self.stands
    }
}

/// 场合：这一仗在哪打、为什么打。
#[derive(Clone, Copy)]
pub enum Occasion<'a> {
    /// 小队沿路线打到这一格。
    Route { tile: u16 },
    /// 守这一格：来潮（`BattleKind::Surge`）或反击（`BattleKind::Counter`）。
    Defence {
        tile: u16,
        kind: BattleKind,
        calc: &'a EconCalc,
    },
}

/// 对面的队列，一波一个；守城时还有来潮从哪一格来。没有来处的格子不会被打。
pub fn foes(state: &GameState, occasion: &Occasion) -> Option<(Vec<Lineup>, Option<u16>)> {
    let b = balance();
    let cy = &state.cycle;
    let wave = |ids: &Vec<String>, r: i32, mult: i32| Lineup {
        stands: ids.iter().map(|id| enemy_spec(id, r, mult)).collect(),
    };
    match *occasion {
        Occasion::Route { tile } => {
            let t = cy.tile(tile);
            let r = pressure::attack_level(cy, tile);
            Some((
                t.waves.iter().map(|w| wave(w, r, t.danger())).collect(),
                None,
            ))
        }
        Occasion::Defence { tile, .. } => {
            let source = world::surge_source(cy, tile)?;
            let src = cy.tile(source);
            // 敌人的种类看来潮从哪一格来；强弱看威胁（统计分数），不看那一格在哪。
            let (r, level_mult) = pressure::surge(state);
            let mut mult: i64 = level_mult * b.surge_strength_bp as i64 / 10_000;
            if let Some(r) = &src.rift {
                if cy.is_owned(source) {
                    mult = mult * b.rift_surge_bp[r.dial.idx()] as i64 / 10_000;
                }
            }
            if let Some(p) = policy_of(state, tile) {
                mult = mult * (10_000 + sentence::surge_bp(&p.defence)) as i64 / 10_000;
            }
            Some((
                src.waves.iter().map(|w| wave(w, r, mult as i32)).collect(),
                Some(source),
            ))
        }
    }
}

fn policy_of(state: &GameState, tile: u16) -> Option<&'static crate::data::PolicyDef> {
    let cy = &state.cycle;
    cy.district_of(tile)
        .map(|d| cy.district(d))
        .and_then(|d| d.policy.as_deref())
        .and_then(|p| content().policy(p))
}

/// 自己领地上没告急、有人上工的设施，按格子顺序。
fn working<'a>(
    state: &'a GameState,
    calc: &'a EconCalc,
) -> impl Iterator<Item = (u16, &'static FacilityDef)> + 'a {
    let cy = &state.cycle;
    cy.tiles().filter_map(move |(i, _)| {
        if !cy.is_owned(i) || cy.is_alert(i) {
            return None;
        }
        let f = cy.facility_on(i).and_then(|id| content().facility(id))?;
        let staffed = f.jobs == 0
            || calc
                .facilities
                .iter()
                .any(|x| x.tile == i as u16 && x.workers > 0);
        staffed.then_some((i as u16, f))
    })
}

/// 守 `tile` 的防守队列：驻守的队员（倒下的不算；`override_op` 是预演时换一个人试试），民兵或
/// 总部守卫，范围内站进来的守城建筑（同一种只站一个）。返回队列和驻守的队员。
pub fn defenders(
    state: &GameState,
    calc: &EconCalc,
    tile: u16,
    override_op: Option<Option<u32>>,
) -> (Lineup, Option<u32>) {
    let cy = &state.cycle;
    let defender = match override_op {
        Some(o) => o,
        None => world::defender_for(state, tile),
    };
    // A downed operative stands nowhere; the rest fight with their wounds (`mech::medic`).
    let defender = defender.filter(|id| state.op(*id).is_some_and(|o| !o.fighter().down));
    let mut line = Lineup::default();
    if let Some(spec) = defender
        .and_then(|id| state.op(id))
        .and_then(|o| crate::mech::medic::spec_of(cy, o))
    {
        line.push(spec);
    }
    for u in defense::base_defenders(state, calc, tile) {
        line.push(u);
    }
    let mut seen: Vec<&str> = Vec::new();
    for (i, f) in working(state, calc) {
        let Some(fx) = &f.fixture else { continue };
        if board::manhattan(i, tile) > f.radius || seen.contains(&f.id.as_str()) {
            continue;
        }
        seen.push(&f.id);
        if !fx.skills.is_empty() || !fx.effects.is_empty() {
            line.push(defense::fixture_unit(f, fx));
        }
    }
    (line, defender)
}

/// 把两边的队列和场合拼成一场战斗的输入。
pub fn stage(
    state: &GameState,
    occasion: &Occasion,
    ours: Lineup,
    theirs: Vec<Lineup>,
    record: bool,
) -> BattleInput {
    let c = content();
    let cy = &state.cycle;
    let m = c.modifier(&cy.modifier);
    let mut ally_tags: Vec<(Tag, i32)> = m.map(|m| m.ally_tags.clone()).unwrap_or_default();
    let mut enemy_tags: Vec<(Tag, i32)> = m.map(|m| m.enemy_tags.clone()).unwrap_or_default();
    let mut allies = ours.stands;
    let mut grounding = None;
    let (kind, defense) = match *occasion {
        Occasion::Route { tile } => (
            if cy.tile(tile).special == Some(SpecialKind::Core) {
                BattleKind::Core
            } else {
                BattleKind::Route
            },
            false,
        ),
        Occasion::Defence { tile, kind, calc } => {
            // 范围内的设施：给守军和来犯的标签，借给每个守军的效果（同一种只借一次）；脚下
            // 的接地网。然后是街区政策给守军的标签。
            let mut lent: Vec<(battle::Source, Sentence)> = Vec::new();
            let mut seen: Vec<&str> = Vec::new();
            for (i, f) in working(state, calc) {
                if board::manhattan(i, tile) <= f.radius {
                    ally_tags.extend(sentence::side_tags(&f.defence, Who::Side));
                    enemy_tags.extend(sentence::side_tags(&f.defence, Who::Foes));
                    if let Some(fx) = &f.fixture {
                        if !seen.contains(&f.id.as_str()) {
                            seen.push(&f.id);
                            lent.extend(
                                fx.defender_effects
                                    .iter()
                                    .map(|e| (battle::Source::facility(&f.id), e.clone())),
                            );
                        }
                    }
                }
                let g = sentence::grounding(&f.defence);
                if i == tile && g > 0 {
                    grounding = battle::Grounding::of(&f.id, g);
                }
            }
            if let Some(p) = policy_of(state, tile) {
                ally_tags.extend(sentence::side_tags(&p.defence, Who::Side));
            }
            for u in allies.iter_mut().filter(|u| !u.support()) {
                u.effects.extend(lent.iter().cloned());
            }
            (kind, true)
        }
    };
    let mut input = BattleInput {
        kind,
        allies,
        waves: theirs.into_iter().map(|l| l.stands).collect(),
        ally_tags,
        enemy_tags,
        grounding,
        defense,
        record,
    };
    crate::mech::doctrine::apply(cy.doctrines(), &mut input);
    crate::mech::armory::apply(&cy.armory, &mut input);
    input
}

// ---------------------------------------------------------------------------
// 预演
// ---------------------------------------------------------------------------

/// 想预演什么。
#[derive(Clone, Copy)]
pub enum Ask<'a> {
    /// 小队现在带着这条路线出发。
    Route { squad: u32, route: &'a [u16] },
    /// 这一格的下一次来潮；`op` 换一个驻守的人试（`Some(None)` 是没人驻守），`record` 要不要
    /// 完整的战斗记录。
    Defence {
        tile: u16,
        op: Option<Option<u32>>,
        record: bool,
    },
    /// 占下这一格以后，来潮守不守得住。
    Claim { tile: u16 },
}

/// 预演的结果，和问的是什么一一对应。
pub enum Forecast {
    /// 这一趟会怎么走；走不了时是原因。
    Route(Result<Trip, String>),
    /// 战报和来潮的来处；这一格不会被打时没有。
    Defence(Option<(BattleReport, u16)>),
    Claim(ClaimForecast),
}

impl Forecast {
    pub fn trip(self) -> Result<Trip, String> {
        match self {
            Forecast::Route(r) => r,
            _ => Err(t!("err.route_empty")),
        }
    }

    pub fn defence(self) -> Option<(BattleReport, u16)> {
        match self {
            Forecast::Defence(r) => r,
            _ => None,
        }
    }

    pub fn claim(self) -> ClaimForecast {
        match self {
            Forecast::Claim(c) => c,
            _ => ClaimForecast::Holds,
        }
    }
}

/// 预演的唯一入口：不动 `state`。
pub fn preview(state: &GameState, ask: Ask) -> Forecast {
    match ask {
        Ask::Route { squad, route } => Forecast::Route(route_trip(state, squad, route)),
        Ask::Defence { tile, op, record } => Forecast::Defence(defence(state, tile, op, record)),
        Ask::Claim { tile } => Forecast::Claim(claim(state, tile)),
    }
}

fn route_trip(state: &GameState, squad: u32, route: &[u16]) -> Result<Trip, String> {
    let mut copy = state.clone();
    copy.reports.clear();
    copy.tide_log = Some(Vec::new());
    copy.trace = None;
    crate::mech::actions::set_route(&mut copy, squad, route)?;
    if let Some(sq) = copy.squad_mut(squad) {
        sq.trip = None;
    }
    let t = copy.time;
    crate::mech::routes::plan_trip(&mut copy, squad, t).ok_or_else(|| t!("err.route_empty"))
}

fn defence(
    state: &GameState,
    tile: u16,
    op: Option<Option<u32>>,
    record: bool,
) -> Option<(BattleReport, u16)> {
    let calc = economy::calc(state);
    let mut setup = defense::surge_setup(state, &calc, tile, op, BattleKind::Surge)?;
    setup.input.record = record;
    Some((battle::simulate(&setup.input), setup.source))
}

/// What the surges on a claimable tile would do once it is claimed. The claim line shows it, so
/// the cost of a claim is seen before leaving, not after (docs/design-v2-outline.md 原则 5).
fn claim(state: &GameState, tile: u16) -> ClaimForecast {
    use crate::mech::query::Post;
    let mut s = state.clone();
    s.reports.clear();
    s.trace = None;
    if crate::mech::actions::claim(&mut s, tile).is_err() {
        return ClaimForecast::Holds;
    }
    let holds = |op: Option<Option<u32>>| {
        defence(&s, tile, op, false)
            .map(|(r, _)| r.won())
            .unwrap_or(true)
    };
    if holds(None) {
        return ClaimForecast::Holds;
    }
    let cy = &s.cycle;
    let idle = cy.idle_operatives();
    let squad = cy
        .operatives()
        .filter(|o| matches!(cy.post(o), Post::Squad { .. }));
    let guard = idle
        .chain(squad)
        .map(|o| o.id.0)
        .find(|id| holds(Some(Some(*id))));
    guard
        .map(ClaimForecast::Guard)
        .unwrap_or(ClaimForecast::Falls)
}
