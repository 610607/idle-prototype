//! 打分式打法（issue #153，方案 https://claude.ai/artifact/7CD6r1fZ9chh6r5cTx9e4B）：每次上线
//! 列出候选命令，按特征线性打分 `s(c) = Σ θ_k · φ_k(c, 局面)`，下分最高的、分大于 0 的那条，再
//! 重新列、重新打分，最多下 `max_cmds` 条。不往后试算：视图用空预报现建；要不要看一眼来潮预报
//! （每次上线一次）也是一个参数。
//!
//! 参数 θ 是一串数（[`NAMES`] 给名字），搜索（`eval search`）在上面找最好的一组。参数里只有
//! 用途、比例和阈值，没有内容 id：内容改了，搜过的参数照样能用。
//!
//! 只为搜索服务，所以对局循环（[`play`]）只量搜索要的几样：进每一环的时间、来潮失守几次、
//! 最后占几格。完整的指标照旧用人格机器人跑 `eval run`。

use crate::bot::wants::Want;
use idle_engine::client::api::{Engine, LapsPreview};
use idle_engine::client::textui;
use idle_engine::client::view::{self, View};
use idle_engine::data::{balance, board, Res, ResRole};
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Post;
use idle_engine::mech::state::{Phase, Trace};
use idle_engine::mech::{economy, field, pressure, sim, world};
use std::collections::BTreeMap;

macro_rules! params {
    ($($name:ident = $default:expr),* $(,)?) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Clone, Copy)]
        #[repr(usize)]
        enum P { $($name),* }
        /// 参数名，按 θ 里的顺序。
        pub const NAMES: &[&str] = &[$(stringify!($name)),*];
        /// 手调的一组：大致照参考机器人 greedy 的先后。
        pub const DEFAULTS: &[f64] = &[$($default),*];
    };
}

params! {
    // 每次上线最多下几条（[-1, 1] 映射到 1..=6）、要不要看一眼边境哪几格现在守不住（> 0 看）。
    max_cmds = 0.6,
    look = 0.5,
    // 占格：常数、价格占通货的比例、第几环（/7）、守不住的边境格数（/3，不看时是 0）。
    claim_bias = 1.0,
    claim_price = -1.5,
    claim_ring = 0.0,
    claim_threat = -0.3,
    // 招人：常数、价格占通货的比例、名册满了多少。
    hire_bias = 0.8,
    hire_cost = -1.0,
    hire_fill = -0.3,
    // 建造：常数、价格占通货的比例、同种已有几座（/5）、各用途一项、守备类 × 守不住的格数。
    build_bias = 0.2,
    build_cost = -0.8,
    build_have = -0.6,
    use_income = 0.8,
    use_power = 0.7,
    use_crafts = 0.6,
    use_care = 0.5,
    use_intel = 0.4,
    use_trade = 0.3,
    use_lookout = 0.2,
    use_guard = 0.1,
    use_fortify = 0.0,
    guard_threat = 1.5,
    // 建筑升级：常数、价格占通货的比例。
    upgrade_bias = 0.1,
    upgrade_cost = -1.0,
    // 军械（队员和民兵的攻防）：常数、价格占通货的比例、突破那一步、民兵那条 × 守不住的格数。
    arm_bias = 0.3,
    arm_cost = -1.0,
    arm_break = 0.3,
    arm_militia = 1.0,
    // 研究抽牌：常数、价格占研究资源的比例。
    research_bias = 0.6,
    research_cost = -0.5,
    // 守不住的边境格派空闲队员去守（只在看的时候）；告急格反击。
    garrison_bias = 1.0,
    // 小队补人时留几名空闲队员给守备（[-1, 1] 映射到 0..=3）；从守得住的格子调守备去守不住的格。
    reserve = -1.0,
    garrison_move = 0.5,
    counter_bias = 1.0,
    // 路线：> 0 先打最深的能赢的格子，否则最近的。
    route_deep = 0.5,
    // > 0：开医疗线，伤员低于线就治。
    medic = -0.5,
    // > 0：让能打的建筑随队（先造、装上让它能走的东西），预演更好才换（和 greedy 的
    // `march_buildings` 同一套挑法）；默认不带。
    march = -1.0,
}

/// 一组参数。
#[derive(Clone, Debug, PartialEq)]
pub struct Theta(pub Vec<f64>);

impl Default for Theta {
    fn default() -> Self {
        Theta(DEFAULTS.to_vec())
    }
}

impl Theta {
    fn get(&self, p: P) -> f64 {
        self.0[p as usize]
    }

    /// 读 `{"名字": 数}`，没写的用默认值；不认识的名字是错。
    pub fn from_json(s: &str) -> Result<Theta, String> {
        let m: BTreeMap<String, f64> = serde_json::from_str(s).map_err(|e| e.to_string())?;
        let mut t = Theta::default();
        for (k, v) in m {
            let i = NAMES
                .iter()
                .position(|n| *n == k)
                .ok_or(format!("没有参数 {k}"))?;
            t.0[i] = v;
        }
        Ok(t)
    }

    pub fn to_json(&self) -> String {
        let m: BTreeMap<&str, f64> = NAMES.iter().copied().zip(self.0.iter().copied()).collect();
        serde_json::to_string(&m).unwrap()
    }

    fn reserve(&self) -> usize {
        ((self.get(P::reserve).clamp(-1.0, 1.0) + 1.0) * 1.5).round() as usize
    }

    fn max_cmds(&self) -> usize {
        (1.0 + (self.get(P::max_cmds).clamp(-1.0, 1.0) + 1.0) * 2.5).round() as usize
    }
}

fn currency() -> Res {
    Res::with(ResRole::Currency)
}

/// 价格占库存的比例，库存为 0 时按 1 算（买得起的价格不会超过库存）。
fn ratio(cost: i64, have: i64) -> f64 {
    if have <= 0 {
        1.0
    } else {
        cost as f64 / have as f64
    }
}

const USES: [(Want, P); 9] = [
    (Want::Income, P::use_income),
    (Want::Power, P::use_power),
    (Want::Crafts, P::use_crafts),
    (Want::Care, P::use_care),
    (Want::Intel, P::use_intel),
    (Want::Trade, P::use_trade),
    (Want::Lookout, P::use_lookout),
    (Want::Guard, P::use_guard),
    (Want::Fortify, P::use_fortify),
];

/// 现在来潮会守不住的边境格（不看时为空）：不往后推演，每格只打一仗——按现在的局面打它下一场
/// 来潮（`field::surge_with`，和预报里那一仗同一个算法）。比整段预报便宜一两个数量级，代价是
/// 看不到几小时后局面变了的事。
fn threatened(e: &Engine, theta: &Theta) -> Vec<Cell> {
    if theta.get(P::look) <= 0.0 || e.state.cycle.phase != Phase::Active {
        return vec![];
    }
    let calc = economy::calc(&e.state);
    world::border_tiles(&e.state.cycle)
        .into_iter()
        .filter(|&t| !e.state.cycle.is_alert(t))
        .filter(|&t| {
            field::surge_with(&e.state, &calc, t, None, false).is_some_and(|(r, _)| !r.won())
        })
        .collect()
}

/// 治伤时留下的药（和参考机器人一样）。
const HEAL_RESERVE: i64 = 20;

fn quiet_view(e: &Engine) -> View {
    view::build(&e.state, &[], &BTreeMap::<u32, LapsPreview>::new())
}

/// 候选命令和分数。建造只给每种建筑挑一块地（找不到就不列）。
/// 守不住的格子各自有哪些队员去守能守住（`Engine::garrison_options` 里 held 的）。
type Holders = BTreeMap<Cell, Vec<u32>>;

fn holders(e: &Engine, lost: &[Cell]) -> Holders {
    lost.iter()
        .map(|&t| {
            let ops = e
                .garrison_options(t)
                .iter()
                .filter(|o| o.held)
                .filter_map(|o| o.op)
                .collect();
            (t, ops)
        })
        .collect()
}

fn candidates(
    e: &Engine,
    v: &View,
    theta: &Theta,
    lost: &[Cell],
    held_by: &Holders,
) -> Vec<(f64, Command)> {
    let mut out = Vec::new();
    let have = v.resources[currency()];
    let threat = (lost.len() as f64 / 3.0).min(1.0);
    for t in v.tiles.iter().filter(|t| t.claimable) {
        let price = idle_engine::mech::cost::claim_price_at(&e.state, t.i);
        if !e.state.cycle.resources.covers(&price) {
            continue;
        }
        let s = theta.get(P::claim_bias)
            + theta.get(P::claim_price) * ratio(price[currency()], have)
            + theta.get(P::claim_ring) * t.ring as f64 / 7.0
            + theta.get(P::claim_threat) * threat;
        out.push((
            s,
            Command::Claim {
                tile: t.i,
                garrison: None,
            },
        ));
    }
    let cap = balance().roster_cap as usize;
    if v.operatives.len() < cap {
        let fill = v.operatives.len() as f64 / cap as f64;
        for c in v.candidates.iter().filter(|c| c.cost <= have) {
            let s = theta.get(P::hire_bias)
                + theta.get(P::hire_cost) * ratio(c.cost, have)
                + theta.get(P::hire_fill) * fill;
            out.push((s, Command::Hire { candidate: c.id }));
        }
    }
    let housing = idle_engine::data::hooks::HOUSING;
    let room = balance().housing_capacity;
    for f in v.facilities.iter().filter(|f| f.affordable) {
        let built = v.tiles.iter().filter(|t| t.usage_id() == f.id).count();
        let mut s = theta.get(P::build_bias)
            + theta.get(P::build_cost) * ratio(f.cost[currency()], have)
            + theta.get(P::build_have) * built as f64 / 5.0;
        for (w, p) in USES {
            if w.is(&f.id) {
                s += theta.get(p);
            }
        }
        // 地：自己的城区空地（住宅），街区里有闲人顶得上一半岗位、建了也住得下；旧址对口的先。
        let mut plots: Vec<_> = v
            .tiles
            .iter()
            .filter(|t| t.owned && t.terrain == "city" && t.usage_id() == housing)
            .filter(|t| {
                t.district
                    .and_then(|d| v.districts.iter().find(|x| x.id == d))
                    .is_some_and(|d| {
                        d.population - d.employed >= (f.jobs + 1) / 2
                            && d.population - (d.housing - room) <= room
                    })
            })
            .collect();
        plots.sort_by_key(|t| (t.former_id() != Some(f.id.as_str()), t.i));
        // 守备类建在守不住的格子够得着的地方（哨所管整个街区、街区里还没有的话；工事看半径），
        // 这样的一块地另加 guard_threat。
        let guard = Want::Guard.is(&f.id);
        let reach = if guard {
            i32::MAX
        } else if Want::Fortify.is(&f.id) {
            idle_engine::data::content()
                .facility(&f.id)
                .map_or(-1, |d| d.radius as i32)
        } else {
            -1
        };
        let near = (reach >= 0)
            .then(|| {
                plots.iter().find(|p| {
                    lost.iter().any(|&l| {
                        let lt = &v.tiles[l as usize];
                        lt.district.is_some()
                            && lt.district == p.district
                            && board::manhattan(p.i, l) <= reach
                            && !(guard
                                && v.tiles.iter().any(|t| {
                                    t.district == lt.district && Want::Guard.is(t.usage_id())
                                }))
                    })
                })
            })
            .flatten();
        let pick = match near {
            Some(t) => Some((s + theta.get(P::guard_threat), t)),
            None => plots.first().map(|t| (s, t)),
        };
        if let Some((s, t)) = pick.filter(|(s, _)| *s > 0.0) {
            out.push((
                s,
                Command::Build {
                    tile: t.i,
                    facility: Some(f.id.clone()),
                },
            ));
        }
    }
    for a in v.armory.iter().filter(|a| a.affordable) {
        let militia = a.target == idle_engine::data::ArmoryTarget::Militia;
        let s = theta.get(P::arm_bias)
            + theta.get(P::arm_cost) * ratio(a.cost[currency()], have)
            + theta.get(P::arm_break) * (a.next == "breakthrough") as u8 as f64
            + theta.get(P::arm_militia) * threat * militia as u8 as f64;
        out.push((
            s,
            Command::Upgrade {
                track: a.id.clone(),
            },
        ));
    }
    for t in &v.tiles {
        let Some(u) = t.upgrade.as_ref().filter(|u| u.affordable) else {
            continue;
        };
        let cost = u.cost.as_ref().map_or(0, |c| c[currency()]);
        let s = theta.get(P::upgrade_bias) + theta.get(P::upgrade_cost) * ratio(cost, have);
        out.push((s, Command::UpgradeBuilding { tile: t.i }));
    }
    if v.research.offers.is_empty() && v.research.affordable && v.research.left > 0 {
        let intel = v.resources[Res::with(ResRole::Research)];
        let s = theta.get(P::research_bias)
            + theta.get(P::research_cost) * ratio(v.research.cost, intel);
        out.push((s, Command::Research));
    }
    for t in v.tiles.iter().filter(|t| t.alert) {
        out.push((theta.get(P::counter_bias), Command::Counter { tile: t.i }));
    }
    for &tile in lost {
        if v.tiles[tile as usize].garrison.is_some() {
            continue;
        }
        // 空闲的先；没有空闲的，守着别处（那格不在守不住的名单上）的也能调，分另加 garrison_move。
        let moved = |op: u32| {
            v.operatives.iter().find(|o| o.id == op).and_then(|o| {
                if crate::bot::idle(v, o) {
                    Some(false)
                } else if let Post::Garrison { tile: at } = o.assignment {
                    (!lost.contains(&at)).then_some(true)
                } else {
                    None
                }
            })
        };
        if let Some((m, op)) = held_by
            .get(&tile)
            .into_iter()
            .flatten()
            .filter_map(|&op| moved(op).map(|m| (m, op)))
            .min_by_key(|&(m, _)| m)
        {
            let s = theta.get(P::garrison_bias) + if m { theta.get(P::garrison_move) } else { 0.0 };
            out.push((
                s,
                Command::Garrison {
                    op,
                    tile: Some(tile),
                },
            ));
        }
    }
    out
}

/// 不打分、照规则做的：能设的部门都设、（medic > 0 时）开医疗线、伤员低于线就治、领完成的任务、研究有牌就挑连上的学说最多的。
fn chores(e: &mut Engine, theta: &Theta) {
    let v = quiet_view(e);
    for d in v.departments.iter().filter(|d| d.can_found) {
        let _ = e.command(&Command::FoundDepartment {
            department: d.id.clone(),
        });
    }
    if theta.get(P::medic) > 0.0 && v.med_line.is_open() && !v.med_line.on {
        let m = &*v.med_line;
        let _ = e.command(&Command::SetMedLine {
            on: true,
            below_pct: m.below_pct,
            reserve: m.reserve,
        });
    }
    // 伤员（不在空闲里的）低于医疗线就治，药留一点底。
    let v = quiet_view(e);
    let mut have = v.resources[Res::with(ResRole::Healing)];
    let line = v.med_line.below_pct.max(1) as i64;
    for o in v
        .operatives
        .iter()
        .filter(|o| theta.get(P::medic) > 0.0 && !matches!(o.assignment, Post::Idle))
    {
        let (h, Some(heal)) = (&o.health, &o.health.heal) else {
            continue;
        };
        let low = h.down || (h.hp as i64) * 100 < line * h.max as i64;
        if low
            && !h.away
            && have - heal.full >= HEAL_RESERVE
            && e.command(&Command::Heal { op: o.id, hp: None }).is_ok()
        {
            have -= heal.full;
        }
    }
    let v = quiet_view(e);
    for t in v.tasks.open.iter().filter(|t| t.done) {
        let _ = e.command(&Command::ClaimTask { task: t.id.clone() });
    }
    loop {
        let v = quiet_view(e);
        let Some(best) = v
            .research
            .offers
            .iter()
            .max_by_key(|o| (o.links_held_refs.len(), -(o.rarity)))
        else {
            break;
        };
        let doctrine = best.id.clone();
        if e.command(&Command::PickDoctrine { doctrine }).is_err() {
            break;
        }
    }
}

/// 打分的命令下完以后（守备先挑过空闲队员）：小队用剩下的空闲队员补满三人，没路线或撞墙就
/// 找一条预演能赢的路线。
fn squads(e: &mut Engine, theta: &Theta) {
    let v = quiet_view(e);
    let mut pool: Vec<u32> = v
        .operatives
        .iter()
        .filter(|o| crate::bot::idle(&v, o))
        .map(|o| o.id)
        .collect();
    pool.drain(..theta.reserve().min(pool.len()));
    for s in &v.squads {
        let mut members = s.members.clone();
        while members.len() < 3 {
            match pool.pop() {
                Some(id) => members.push(id),
                None => break,
            }
        }
        if members != s.members {
            let _ = e.command(&Command::SetSquad {
                squad: s.id,
                members,
            });
        }
        let v = quiet_view(e);
        let Some(sq) = v.squads.iter().find(|x| x.id == s.id) else {
            continue;
        };
        let stale = sq.route.is_empty()
            || sq
                .route
                .iter()
                .all(|t| v.tiles[*t as usize].owned || v.tiles[*t as usize].claimable);
        let wall = sq.last.as_ref().and_then(|l| l.stopped.as_ref()).is_some();
        if sq.members.is_empty() || !(stale || wall) {
            continue;
        }
        if let Some(r) = route(e, &v, s.id, theta.get(P::route_deep) > 0.0) {
            if r != sq.route && r != sq.anchors {
                let _ = e.command(&Command::Sortie {
                    squad: s.id,
                    anchors: r,
                    repeat: true,
                });
            }
        }
    }
}

/// 最近（或最深）的几格里预演能赢的、一步或两步的路线；都不赢就打最近的那格。
fn route(e: &Engine, v: &View, squad: u32, deep: bool) -> Option<Vec<Cell>> {
    let mut targets: Vec<(i32, Cell)> = v
        .tiles
        .iter()
        .filter(|t| {
            t.revealed
                && !t.owned
                && !t.claimable
                && t.terrain != "barrier"
                && !t.enemies.is_empty()
        })
        .map(|t| (t.ring, t.i))
        .collect();
    targets.sort();
    if deep {
        targets.sort_by_key(|&(r, i)| (std::cmp::Reverse(r), i));
    }
    // 每格要预演一到五次（一步、再加四个邻格的两步），只看前几格。
    let scan = 12;
    // 只看首趟胜负（#166）：和完整出击预演共用下单校验和首趟模拟，不算后面几圈和给玩家看的信息。
    let wins = |anchors: &[Cell]| {
        idle_engine::mech::preview::first_trip_wins(&e.state, squad, anchors, true)
    };
    // 先都试一步的，都不赢再试两步的（两步要多预演四倍）。
    for &(_, t) in targets.iter().take(scan) {
        if wins(&[t]) {
            return Some(vec![t]);
        }
    }
    for &(_, t) in targets.iter().take(scan) {
        for n in board::neighbors(t) {
            if wins(&[n, t]) {
                return Some(vec![n, t]);
            }
        }
    }
    targets.iter().min().map(|&(_, t)| vec![t])
}

/// 上线一次：先照规则做杂事，再按分数下命令。返回下了几条打分的命令。
pub fn turn(e: &mut Engine, theta: &Theta, marches: bool) -> usize {
    if e.state.cycle.phase != Phase::Active {
        return 0;
    }
    chores(e, theta);
    let lost = threatened(e, theta);
    // 守备预演（每格把每名队员摆上去打一仗）贵：一次上线只算一遍，派过守备再重算。
    let mut held_by = holders(e, &lost);
    let mut done = 0;
    let mut refused: Vec<String> = Vec::new();
    while done < theta.max_cmds() {
        let v = quiet_view(e);
        let best = candidates(e, &v, theta, &lost, &held_by)
            .into_iter()
            .filter(|(s, c)| *s > 0.0 && !refused.contains(&format!("{c:?}")))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, cmd)) = best else { break };
        if e.command(&cmd).is_ok() {
            done += 1;
            if matches!(cmd, Command::Garrison { .. }) {
                held_by = holders(e, &lost);
            }
        } else {
            refused.push(format!("{cmd:?}"));
        }
    }
    squads(e, theta);
    if marches && theta.get(P::march) > 0.0 {
        if let Some(m) = crate::bot::tactics::march_pick(&e.state) {
            for cmd in crate::bot::tactics::march_commands(m) {
                if e.command(&cmd).is_err() {
                    break;
                }
            }
        }
    }
    done
}

/// 一局量到的。
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Played {
    /// 第一次占到第 r 环的小时数（下标 1..=7）：最深那一格算，一条窄线扎进去也算。
    pub reach_h: [Option<f64>; 8],
    /// 第一次在第 r 环及更深占够 [`HOLD`] 格的小时数（下标 1..=7）。搜索按它算进度：只按最深
    /// 一格算的话，只占一条窄线往里扎的“钉子”打法第 9 小时就能进第 5 环（种子 1062，全图 11 格）。
    #[serde(default)]
    pub held_h: [Option<f64>; 8],
    /// 来潮一共几次、失守几次。
    pub surges: u32,
    pub surges_lost: u32,
    /// 最后占几格。
    pub owned: u32,
    /// 打分下的命令一共几条。
    pub commands: u32,
    /// 下过的命令按种类数（打分的和照规则做的都算）。
    pub kinds: BTreeMap<String, u32>,
    /// 有建筑在队里（随队）的小时数，每小时开头看一次。
    #[serde(default)]
    pub marched_h: u32,
    /// 正式局分数（`sim::cycle_results`）：每 24 小时和最后一刻各记一次，键是小时数，值是
    /// [总分, 经营, 防守, 探索]。搜索按最后一刻的总分算（设计总纲：分数是验收的读数）。
    #[serde(default)]
    pub score: BTreeMap<u32, [i64; 4]>,
}

/// “占够”第 r 环要几格（[`Played::held_h`]）。
pub const HOLD: u32 = 3;

impl Played {
    /// 最后一刻的分数 [总分, 经营, 防守, 探索]（没记就是 0）。
    pub fn final_score(&self) -> [i64; 4] {
        self.score.values().last().copied().unwrap_or_default()
    }
    /// 搜索和分布报告用的进度：在第 r 环及更深占够 [`HOLD`] 格的时间。
    pub fn progress(&self) -> &[Option<f64>; 8] {
        &self.held_h
    }

    pub fn lost_rate(&self) -> f64 {
        if self.surges == 0 {
            0.0
        } else {
            self.surges_lost as f64 / self.surges as f64
        }
    }
}

/// 一局：和 `eval run` 一样的开局（选第一张地图、开三条规章），每 `every_h` 小时上线一次，
/// 每 5 分钟量一次到了第几环。
pub fn play(seed: u64, theta: &Theta, hours: i64, every_h: i64) -> Played {
    play_as(seed, theta, hours, every_h, crate::variant::Variant::Base)
}

/// [`play`] 在一个对照组里（`variant.rs`）。
pub fn play_as(
    seed: u64,
    theta: &Theta,
    hours: i64,
    every_h: i64,
    variant: crate::variant::Variant,
) -> Played {
    let (mut e, _) = crate::run::new_game(seed, crate::run::Persona::parse("greedy").unwrap());
    variant.start(&mut e.state);
    e.state.trace = Some(Vec::new());
    let t0 = crate::run::T0;
    let mut out = Played::default();
    let step = 300;
    for h in 0..hours {
        if h % every_h.max(1) == 0 {
            out.commands += turn(&mut e, theta, variant.marches()) as u32;
        }
        let cy = &e.state.cycle;
        let marched = cy
            .squads()
            .any(|sq| cy.squad_fighters(sq.id).any(|o| o.state.persona.is_none()));
        out.marched_h += marched as u32;
        for k in 1..=3600 / step {
            let now = t0 + h * 3600 + k * step;
            e.advance(now);
            let deepest = pressure::deepest_owned(&e.state.cycle).clamp(0, 7) as usize;
            for r in 1..=deepest {
                out.reach_h[r].get_or_insert((now - t0) as f64 / 3600.0);
            }
            if out.held_h[deepest.min(7)].is_none() {
                let cy = &e.state.cycle;
                let mut at = [0u32; 8];
                for (i, _) in cy.tiles().filter(|(i, _)| cy.is_owned(*i)) {
                    at[pressure::depth(cy, i as Cell).clamp(0, 7) as usize] += 1;
                }
                let mut deeper = 0;
                for r in (1..8).rev() {
                    deeper += at[r];
                    if deeper >= HOLD {
                        out.held_h[r].get_or_insert((now - t0) as f64 / 3600.0);
                    }
                }
            }
        }
        for tr in e.state.trace.as_mut().unwrap().drain(..) {
            match tr {
                Trace::Surge { held, .. } => {
                    out.surges += 1;
                    if !held {
                        out.surges_lost += 1;
                    }
                }
                Trace::Command { cmd, .. } => {
                    *out.kinds.entry(textui::cmd_name(&cmd)).or_insert(0) += 1;
                }
                _ => {}
            }
        }
        if (h + 1) % 24 == 0 || h + 1 == hours {
            let r = sim::cycle_results(&e.state);
            out.score.insert(
                (h + 1) as u32,
                [r.total, r.management, r.defense, r.exploration],
            );
        }
        if e.state.cycle.phase != Phase::Active {
            break;
        }
    }
    out.owned = e
        .state
        .cycle
        .tiles()
        .filter(|(i, _)| e.state.cycle.is_owned(*i as Cell))
        .count() as u32;
    out
}

/// 几个种子各一局，按线程分开跑；结果按种子的顺序。
pub fn play_many(theta: &Theta, seeds: &[u64], hours: i64, every_h: i64) -> Vec<Played> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(vec![Played::default(); seeds.len()]);
    std::thread::scope(|sc| {
        for _ in 0..threads.min(seeds.len()) {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= seeds.len() {
                    break;
                }
                let p = play(seeds[i], theta, hours, every_h);
                out.lock().unwrap()[i] = p;
            });
        }
    });
    out.into_inner().unwrap()
}

/// `eval scorer` 的输出：每个种子一行，最后一行中位数。
pub fn print(theta: &Theta, seeds: &[u64], hours: i64, every_h: i64) {
    let games = play_many(theta, seeds, hours, every_h);
    let h = |x: Option<f64>| x.map_or("-".to_string(), |v| format!("{v:.1}"));
    println!("seed  r2    r3    r4    r5    r6    lost/surges  owned  cmds");
    for (s, g) in seeds.iter().zip(&games) {
        println!(
            "{s:<5} {:<5} {:<5} {:<5} {:<5} {:<5} {:>4}/{:<6} {:>6} {:>5}",
            h(g.reach_h[2]),
            h(g.reach_h[3]),
            h(g.reach_h[4]),
            h(g.reach_h[5]),
            h(g.reach_h[6]),
            g.surges_lost,
            g.surges,
            g.owned,
            g.commands
        );
    }
    let med = |f: &dyn Fn(&Played) -> Option<f64>| {
        let mut v: Vec<f64> = games.iter().filter_map(f).collect();
        v.sort_by(f64::total_cmp);
        (!v.is_empty()).then(|| v[v.len() / 2])
    };
    println!(
        "p50   {:<5} {:<5} {:<5} {:<5} {:<5} lost {:.2}  owned {}  占够第5环 {}  分数 {}",
        h(med(&|g| g.reach_h[2])),
        h(med(&|g| g.reach_h[3])),
        h(med(&|g| g.reach_h[4])),
        h(med(&|g| g.reach_h[5])),
        h(med(&|g| g.reach_h[6])),
        med(&|g| Some(g.lost_rate())).unwrap_or(0.0),
        h(med(&|g| Some(g.owned as f64))),
        h(med(&|g| g.held_h[5])),
        h(med(&|g| Some(g.final_score()[0] as f64))),
    );
    let mut kinds: BTreeMap<&str, u32> = BTreeMap::new();
    for g in &games {
        for (k, n) in &g.kinds {
            *kinds.entry(k).or_insert(0) += n;
        }
    }
    println!("commands {kinds:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_defaults_line_up() {
        assert_eq!(NAMES.len(), DEFAULTS.len());
        let t = Theta::from_json(r#"{"claim_bias": 2.0}"#).unwrap();
        assert_eq!(t.get(P::claim_bias), 2.0);
        assert_eq!(Theta::from_json(&t.to_json()).unwrap(), t);
        assert!(Theta::from_json(r#"{"nope": 1}"#).is_err());
    }

    /// 默认参数一局 12 小时能往外扩（至少进第 2 环），同样的种子和参数两遍一样。
    #[test]
    fn default_theta_expands_and_is_deterministic() {
        let a = play(0, &Theta::default(), 12, 1);
        assert!(a.reach_h[2].is_some(), "{a:?}");
        let b = play(0, &Theta::default(), 12, 1);
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap()
        );
    }
}

/// 界城按打分式打法打局（#208）：搜索和抽样通过 [`crate::subject::Subject`] 用它。
#[derive(Clone, Copy, Debug)]
pub struct Rivercity {
    pub hours: i64,
    /// 隔几小时记一次分数。
    pub every: i64,
    /// 对照组（`variant.rs`；加伤害组要在进程开头装好叠加层）。
    pub variant: crate::variant::Variant,
}

impl crate::subject::Subject for Rivercity {
    type Record = Played;
    fn names(&self) -> &[&str] {
        NAMES
    }
    fn defaults(&self) -> &[f64] {
        DEFAULTS
    }
    fn play(&self, seed: u64, theta: &[f64]) -> Played {
        play_as(
            seed,
            &Theta(theta.to_vec()),
            self.hours,
            self.every,
            self.variant,
        )
    }
    /// 最后一刻正式局的总分（只算分数，设计者 2026-12-04 定）。
    fn score(&self, p: &Played) -> f64 {
        p.final_score()[0] as f64
    }
    fn strain(&self, p: &Played) -> f64 {
        p.lost_rate()
    }
    fn strain_max(&self) -> f64 {
        crate::search::lost_max()
    }
}
