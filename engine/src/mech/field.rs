//! 战场（docs/design-v2-refactor.md D5）：把两边的队列和场合交给战斗。
//!
//! 一场战斗的输入由三样东西拼出来：我方的队列、对面的队列（一波一个）、场合。队列是按位置
//! 排好的参战者：进攻时是小队的队列（游戏里的容器，成员带着这一趟的伤）；守城时是开打前临时搭
//! 的防守队列——驻守的队员、民兵或总部守卫、范围内站进来的守城建筑。场合决定其余的一切：对面
//! 是谁、多强，两边开场带什么标签，守军从周围的建筑和街区政策借到什么，学说和军备怎么加。
//!
//! 守一次来潮的预演（[`surge`]）也在这里：只在当前局面上把战场搭起来打一遍，规章也要用。要先
//! 在副本上执行操作的预演（试走路线、占格以后、守军候选）在 `mech/preview.rs`。

use crate::data::board;
use crate::data::defs::{Gift, Space, Toward};
use crate::data::sentence::Outcome;
use crate::data::sentence::{self, Modifier, Sentence};
use crate::data::{balance, content, FacilityDef, ReactionRow, Tag};
use crate::kernel::geom::Cell;
use crate::mech::battle;
use crate::mech::battle::report::{BattleInput, BattleKind, BattleReport, UnitSpec};
use crate::mech::defense;
use crate::mech::economy::{self, EconCalc};
use crate::mech::state::{Cycle, GameState, Muster, SpecialKind};
use crate::mech::unit::enemy_spec;
use crate::mech::{pressure, world};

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
    Route { tile: Cell },
    /// 守这一格：来潮（`BattleKind::Surge`）或反击（`BattleKind::Counter`）。
    Defence {
        tile: Cell,
        kind: BattleKind,
        calc: &'a EconCalc,
    },
    /// 在家外面打（任务的小地图，`mech::missions`）：和出征一样算，没有格子、没有来潮。
    Away,
}

/// 对面的队列，一波一个；守城时还有来潮从哪一格来。没有来处的格子不会被打。
pub fn foes(state: &GameState, occasion: &Occasion) -> Option<(Vec<Lineup>, Option<Cell>)> {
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
        Occasion::Defence { tile, calc, .. } => {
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
                let bp = sentence::modified(&p.defence, |m| match m {
                    Modifier::Surge { bp } => *bp,
                    _ => 0,
                });
                mult = mult * (10_000 + bp) as i64 / 10_000;
            }
            // 守城入场的行改来潮的强弱（`modify surge`；例：被打的那一格带着点亮）。
            let bp: i32 = muster(state, calc, tile)
                .iter()
                .filter_map(|m| match &m.row.row {
                    ReactionRow::Defend(p) => Some(p.surge_bp()),
                    _ => None,
                })
                .sum();
            if bp != 0 {
                mult = mult * (10_000 + bp).max(0) as i64 / 10_000;
            }
            Some((
                src.waves.iter().map(|w| wave(w, r, mult as i32)).collect(),
                Some(source),
            ))
        }
        // 家外面的敌人由打的那一方给（任务的定义）。
        Occasion::Away => None,
    }
}

fn policy_of(state: &GameState, tile: Cell) -> Option<&'static crate::data::PolicyDef> {
    let cy = &state.cycle;
    cy.district_of(tile)
        .map(|d| cy.district(d))
        .and_then(|d| d.policy.as_deref())
        .and_then(|p| content().policy(p))
}

/// 自己领地上没告急、有人上工的设施，按格子顺序；只看守 `tile` 时够得着的格子（任何设施的
/// `radius` 里最大的那个以内，和这一格自己）。用的地方还按每座设施自己的 `radius` 筛，所以这里
/// 只是跳过没有设施够得着的格子，结果和看全部格子一样。
fn working_near<'a>(
    state: &'a GameState,
    calc: &'a EconCalc,
    tile: Cell,
) -> impl Iterator<Item = (Cell, &'static FacilityDef)> + 'a {
    let reach = content()
        .facilities
        .iter()
        .map(|f| f.radius)
        .max()
        .unwrap_or(0)
        .max(0);
    let cy = &state.cycle;
    let staffed = staffed_tiles(cy, calc);
    cy.tiles()
        .filter(move |(i, _)| board::manhattan(*i as Cell, tile) <= reach)
        .filter_map(move |(i, _)| working_at(cy, &staffed, i as Cell))
}

/// Which tiles have someone at work (`calc.facilities` with workers), by tile index.
fn staffed_tiles(cy: &Cycle, calc: &EconCalc) -> Vec<bool> {
    let mut staffed = vec![false; cy.tile_count()];
    for x in calc.facilities.iter().filter(|x| x.workers > 0) {
        if let Some(s) = staffed.get_mut(x.tile as usize) {
            *s = true;
        }
    }
    staffed
}

/// `working_near` for one tile: its facility if the tile is ours, not in alert, and staffed (or needs
/// nobody).
fn working_at(cy: &Cycle, staffed: &[bool], i: Cell) -> Option<(Cell, &'static FacilityDef)> {
    if !cy.is_owned(i) || cy.is_alert(i) {
        return None;
    }
    let f = cy.facility_on(i).and_then(|id| content().facility(id))?;
    let on = f.jobs == 0 || staffed.get(i as usize).copied().unwrap_or(false);
    on.then_some((i, f))
}

impl Muster {
    /// 这一行守住时多拿几份残骸（`switch spoils`）。
    pub fn spoils(&self) -> i32 {
        match &self.row.row {
            ReactionRow::Defend(p) => p.spoils(),
            _ => 0,
        }
    }

    /// 给的状态标签和给哪一边。
    pub fn gift(&self) -> Option<crate::data::DefendGift> {
        match &self.row.row {
            ReactionRow::Defend(p) => p.give,
            _ => None,
        }
    }
}

/// 守城入场（docs/design-v2-one-vocabulary.md 第 6 步）：来潮打到 `tile` 时，这一格自己的建筑和
/// 上下左右己方格子上正在用的建筑（停工、告急的不算）带着归属类标签入场，各碰上守城的行。同一
/// 种标签每多一座多算一次，最多 `defend_layers_max` 座：先算被打的那一格，再按四边的顺序。
/// 然后是读地块标签的行（范围光环读的一方，`reactions::marked_rows`）：被打的那一格带着它就
/// 算一次，记在给它的、最近的那座建筑名下。
pub fn muster(state: &GameState, calc: &EconCalc, tile: Cell) -> Vec<Muster> {
    let cy = &state.cycle;
    let cap = balance().defend_layers_max.max(0) as usize;
    let near: Vec<Cell> = std::iter::once(tile)
        .chain(board::neighbors(tile))
        .collect();
    // Working facilities (`working_at`) on the struck tile and its neighbours only, in that order.
    let staffed = staffed_tiles(cy, calc);
    let here: Vec<(Cell, &'static FacilityDef)> = near
        .iter()
        .filter_map(|&i| working_at(cy, &staffed, i))
        .collect();
    let mut out: Vec<Muster> = Vec::new();
    for (i, f) in here {
        for row in crate::mech::reactions::defend_rows(cy, i) {
            if out.iter().filter(|m| m.row.id == row.id).count() < cap {
                out.push(Muster {
                    tile: i,
                    facility: f,
                    row,
                });
            }
        }
    }
    for (row, from) in crate::mech::reactions::marked_rows(cy, tile) {
        if let Some(f) = cy.facility_on(from).and_then(|id| content().facility(id)) {
            out.push(Muster {
                tile: from,
                facility: f,
                row,
            });
        }
    }
    out
}

/// 守 `tile` 的防守队列：驻守的队员（倒下的不算；`override_op` 是预演时换一个人试试），民兵或
/// 总部守卫，范围内站进来的守城建筑（同一种只站一个）。返回队列和驻守的队员。
pub fn defenders(
    state: &GameState,
    calc: &EconCalc,
    tile: Cell,
    override_op: Option<Option<u32>>,
) -> (Lineup, Option<u32>) {
    let cy = &state.cycle;
    let defender = match override_op {
        Some(o) => o,
        None => world::defender_for(state, tile),
    };
    // A downed operative stands nowhere; the rest fight with their wounds (`mech::medic`).
    let defender = defender.filter(|id| cy.fighter(*id).is_some_and(|o| !o.fighter().down));
    let mut line = Lineup::default();
    if let Some(spec) = defender
        .and_then(|id| cy.fighter(id))
        .and_then(|o| crate::mech::medic::spec_of(cy, o))
    {
        line.push(spec);
    }
    for u in defense::base_defenders(state, calc, tile) {
        line.push(u);
    }
    let mut seen: Vec<&str> = Vec::new();
    for (i, f) in working_near(state, calc, tile) {
        if board::manhattan(i, tile) > f.radius || seen.contains(&f.id.as_str()) {
            continue;
        }
        // What can fight among the buildings in range supports from where it stands; one that
        // is down stands nowhere, and the next of its kind in range may.
        let Some(unit) = defense::fixture_unit(cy, i) else {
            continue;
        };
        seen.push(&f.id);
        if !unit.skills.is_empty() || !unit.effects.is_empty() {
            line.push(unit);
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
    let ally_tags: Vec<(Tag, i32)> = m.map(|m| m.ally_tags.clone()).unwrap_or_default();
    let enemy_tags: Vec<(Tag, i32)> = m.map(|m| m.enemy_tags.clone()).unwrap_or_default();
    let mut allies = ours.stands;
    let mut scene: Vec<(crate::mech::battle::report::Source, Sentence)> = Vec::new();
    let mut mend: Vec<(crate::mech::battle::report::Source, Vec<Outcome>)> = Vec::new();
    let site = |id: &str,
                all: &[Sentence],
                opens: bool|
     -> Vec<(crate::mech::battle::report::Source, Sentence)> {
        all.iter()
            .filter(|s| s.opens() == opens)
            .map(|s| (crate::mech::battle::report::Source::site(id), s.clone()))
            .collect()
    };
    let (kind, defence) = match *occasion {
        Occasion::Route { tile } => (
            if cy.tile(tile).special == Some(SpecialKind::Core) {
                BattleKind::Core
            } else {
                BattleKind::Route
            },
            false,
        ),
        Occasion::Defence { tile, kind, calc } => {
            // 范围内的设施：开场给守军和来犯的（入场时的句式）；几格之内的给出（`Space::Within`）
            // 给每个上场的守军（同一样东西几处给来只算一次）；脚下的设施另给它别的守城句式（接地）。
            // 然后是街区政策开场给守军的。
            let mut lent: Vec<(&str, &Gift)> = Vec::new();
            for (i, f) in working_near(state, calc, tile) {
                if board::manhattan(i, tile) <= f.radius {
                    scene.extend(site(&f.id, &f.defence, true));
                }
                for g in c.def(&f.id).into_iter().flat_map(|d| &d.gives) {
                    let Toward::Space(Space::Within(n)) = g.to else {
                        continue;
                    };
                    if board::manhattan(i, tile) <= n as i32
                        && !lent.iter().any(|(_, x)| *x == &g.give)
                    {
                        lent.push((&f.id, &g.give));
                    }
                }
                if i == tile {
                    scene.extend(site(&f.id, &f.defence, false));
                }
            }
            if let Some(p) = policy_of(state, tile) {
                scene.extend(site(&p.id, &p.defence, true));
            }
            // 守城入场：建筑带着归属类标签，开场给一边挂状态标签，每打完一波替守军做一件事。
            for m in muster(state, calc, tile) {
                let ReactionRow::Defend(p) = &m.row.row else {
                    continue;
                };
                let src = crate::mech::battle::report::Source::building(&m.facility.id);
                if let Some(opening) = p.opening() {
                    scene.push((src.clone(), opening));
                }
                let steps = p.between_waves();
                if !steps.is_empty() {
                    mend.push((src, steps));
                }
            }
            for u in allies.iter_mut().filter(|u| !u.support()) {
                for (from, g) in &lent {
                    match g {
                        Gift::Passive(e) => u.effects.push((
                            crate::mech::battle::report::Source::facility(from),
                            e.clone(),
                        )),
                        Gift::Stacks(t, n) => u.start_tags.push((*t, *n)),
                        Gift::Cat(_) => {}
                    }
                }
            }
            (kind, true)
        }
        Occasion::Away => (BattleKind::Route, false),
    };
    let mut input = BattleInput {
        kind,
        allies,
        waves: theirs.into_iter().map(|l| l.stands).collect(),
        ally_tags,
        enemy_tags,
        scene,
        setting: if defence {
            crate::mech::battle::report::Setting::defence(mend)
        } else {
            Default::default()
        },
        record,
    };
    // What the faction hands down (the doctrines): a route fight's allies stand for a squad of
    // the faction, a defence's for the defended tile's garrison.
    let home = match occasion {
        Occasion::Route { .. } | Occasion::Away => crate::mech::query::SQUADS,
        Occasion::Defence { tile, .. } if cy.is_owned(*tile) => cy.tile(*tile).guard,
        // Headquarters (and any tile not in the territory) stand for the territory itself.
        Occasion::Defence { .. } => crate::mech::query::LAND,
    };
    crate::mech::attrs::hand_down(&cy.entities, &mut input, home);
    crate::mech::attrs::hand_to_foes(&cy.entities, &mut input, home);
    crate::mech::armory::apply(&cy.armory, &mut input);
    input
}

// ---------------------------------------------------------------------------
// 守一次来潮
// ---------------------------------------------------------------------------

/// 在当前局面上把这一格的下一次来潮打一遍，不动 `state`：`op` 换一个驻守的人试（`Some(None)`
/// 是没人驻守），`record` 要不要完整的战斗记录。返回战报和来潮的来处；这一格不会被打时没有。
/// 先执行别的操作再打的预演（试走路线、占格以后、守军候选）在 `mech/preview.rs`。
pub fn surge(
    state: &GameState,
    tile: Cell,
    op: Option<Option<u32>>,
    record: bool,
) -> Option<(BattleReport, Cell)> {
    surge_with(state, &economy::calc(state), tile, op, record)
}

/// [`surge`] with the economy already worked out for this `state` (one `calc` for many tiles).
pub fn surge_with(
    state: &GameState,
    calc: &economy::EconCalc,
    tile: Cell,
    op: Option<Option<u32>>,
    record: bool,
) -> Option<(BattleReport, Cell)> {
    // The fight only: who comes in to the defence (`SurgeSetup::muster`) is not asked here.
    let (mut input, source) = defense::surge_input(state, calc, tile, op, BattleKind::Surge)?;
    input.record = record;
    Some((battle::simulate(&input), source))
}

/// The fight for `tile`: a lineup and the tile's waves, handed to the field.
pub fn tile_battle(
    state: &GameState,
    members: &[UnitSpec],
    tile: Cell,
    record: bool,
) -> crate::mech::battle::report::BattleInput {
    let occasion = Occasion::Route { tile };
    let theirs = foes(state, &occasion).map(|f| f.0).unwrap_or_default();
    stage(state, &occasion, Lineup::of(members), theirs, record)
}
