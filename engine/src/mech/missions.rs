//! 任务板（#259，家与远征骨架第 4 步）：从板上挑一个任务、带几个人几件东西出门，打完人和带回的
//! 东西进家的信箱（`mech::errand`）。任务的定义在 `missions.json`（`data::missions`）。
//!
//! 一次只一个任务（问题 3 已定）；难度由定义写死（问题 8）；任务里家已研究的全部生效、规章不跑
//! （问题 4：出门的人在 `query::role::ASIDE` 里，家里的规章看不见他们）。
//!
//! 任务定义写了小地图（`map`，#288）时，出发就在这一趟上放一个 [`Skirmish`]：从入口进门
//! （[`enter`]）、走向一组敌人（[`walk`]），挨着敌人才打（`mech::skirmish`），走步不推进
//! 大地图（家照墙钟走）；所有组打掉就做成，打输了或撤出（[`leave`]）就带伤回来。[`fight`]
//! 是自动打完：从第一个入口进门，一直走向最近的一组。
//!
//! 家地图上写了小地图的野格（`maps.json` 的 `skirmish`）也走这张图：[`sweep`] 让一支在家待命的
//! 小队进去（人留在小队里，`errand::enter_squad`），进门、走、撤、自动打完都和任务共用；所有组
//! 打掉，这一格就能占（镇守度满）并记一次赢过（`unlocks.won`，条件式 `{"read":"won","tile":…}`
//! 读得到），占不占玩家自己点；打输了或撤出，格子不变，伤直接记回小队。
//!
//! 没写小地图的任务按“一进去就和所有组同时接触”打一仗：先把定义写的步数走完，再在家外面打一场
//! （`field::Occasion::Away`），敌人是定义写的几波。

use crate::data::event::{Event, EventKind as Happened};
use crate::data::missions::MissionDef;
use crate::data::skirmish::SkirmishDef;
use crate::data::{content, Resources};
use crate::kernel::entity::EntityId;
use crate::kernel::geom::Cell;
use crate::mech::battle;
use crate::mech::errand;
use crate::mech::field::{self, Lineup, Occasion};
use crate::mech::intent::Command;
use crate::mech::skirmish::{self, End, Refused, Site, Skirmish};
use crate::mech::state::{EventKind, GameState};
use crate::mech::wiring::ActResult;
use crate::mech::{operative, unit};
use crate::{l10n, t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）。
pub fn command(state: &mut GameState, cmd: &Command) -> Option<ActResult> {
    Some(match cmd {
        Command::StartMission {
            mission,
            people,
            items,
            potions,
            kit,
        } => start(state, mission, people, items, *potions, kit),
        Command::MissionFight => fight(state).map(|_| ()),
        Command::MissionEnter { entrance } => enter(state, *entrance),
        Command::MissionWalk { cell } => walk(state, *cell),
        Command::MissionLeave => leave(state),
        Command::Sweep {
            squad,
            tile,
            potions,
            kit,
        } => sweep(state, *squad, *tile, *potions, kit),
        Command::Brew { n } => brew(state, *n),
        Command::MakeKit { item, n } => craft(state, item, *n),
        Command::MissionUse { item, op, cell } => use_item(state, item, *op, *cell),
        Command::MissionHeal { op } => drink(state, *op),
        Command::MissionWait => on_map(state, |st, sk| skirmish::wait(st, sk)),
        Command::MissionObserve => on_map(state, |st, sk| skirmish::watch(st, sk)),
        Command::MissionTalk { group } => on_map(state, |_, sk| {
            let map = content().skirmish(&sk.map).ok_or(Refused::NoMap)?;
            skirmish::talk(map, sk, *group as usize)
        }),
        Command::MissionProvoke { group } => on_map(state, |_, sk| {
            let map = content().skirmish(&sk.map).ok_or(Refused::NoMap)?;
            skirmish::provoke(map, sk, *group as usize)
        }),
        Command::MissionTrade { group, item, buy } => trade(state, *group as usize, item, *buy),
        Command::MissionBuild { shell, cell } => build(state, shell, *cell),
        Command::MissionShoot { group } => on_map(state, |st, sk| {
            skirmish::shoot(st, sk, *group as usize).map(|_| ())
        }),
        _ => return None,
    })
}

/// 任务板上现在有的任务，按 `missions.json` 的先后：没做成过、`after` 已做成、`when` 成立。
/// 任务板是家的（任务从家出发、回家的信箱），别的图上没有。
pub fn board(state: &GameState) -> Vec<&'static MissionDef> {
    if !state.cycle.is_home() {
        return vec![];
    }
    let done = &state.cycle.missions_done;
    content()
        .missions
        .iter()
        .filter(|m| !done.contains(&m.id))
        .filter(|m| m.after.as_ref().is_none_or(|a| done.contains(a)))
        .filter(|m| crate::mech::measure::holds(state, &m.when))
        .collect()
}

/// 正在做的任务（家在逐步、出门的是任务板上的一个）。
pub fn current(state: &GameState) -> Option<&'static MissionDef> {
    let id = state.cycle.errand.as_ref()?.mission.as_deref()?;
    content().mission(id)
}

/// 出发做任务 `id`：`people`（花名册上闲着的人，至多 `party_max` 个）和 `items`（仓库里的装备，
/// 至多 `items_max` 件）离开家。小地图的种子是定义写死的，没写就从局面的随机数取一个。
pub fn start(
    state: &mut GameState,
    id: &str,
    people: &[u32],
    items: &[u32],
    potions: u32,
    kit: &[(String, u32)],
) -> ActResult {
    let Some(m) = board(state).into_iter().find(|m| m.id == id) else {
        return Err(t!("err.mission_none"));
    };
    if people.len() > m.party_max {
        return Err(t!("err.mission_party", n = m.party_max));
    }
    if items.len() > m.items_max {
        return Err(t!("err.mission_items", n = m.items_max));
    }
    let items: Vec<EntityId> = items.iter().map(|i| EntityId(*i)).collect();
    if m.map.is_none() && potions > 0 {
        return Err(t!("err.potion_no_map"));
    }
    if (potions as i64) > crate::mech::ledger::read(&state.cycle, potion()) {
        return Err(t!("err.potion_short"));
    }
    if m.map.is_none() && !kit.is_empty() {
        return Err(t!("err.potion_no_map"));
    }
    let kit = pack(state, potions, kit)?;
    errand::depart(state, people, &items)?;
    crate::mech::ledger::debit(state, potion(), potions as i64);
    take_kit(state, &kit);
    let seed = match m.seed {
        Some(s) => s,
        None => state.rng.next_u64() >> 11,
    };
    let sk = m
        .map
        .as_deref()
        .and_then(|x| content().skirmish(x))
        .map(|map| {
            let party = &state.cycle.errand.as_ref().expect("just departed").party;
            let site = Site::Away {
                level: m.level,
                danger_bp: m.danger_bp,
            };
            Skirmish::new(state, map, site, party)
        });
    let e = state.cycle.errand.as_mut().expect("just departed");
    e.mission = Some(m.id.clone());
    e.seed = seed;
    e.skirmish = sk.map(|mut s| {
        s.potions = potions;
        s.kit = kit;
        s
    });
    crate::mech::bus::emit(state, Event::new(Happened::Departed));
    state.event(
        EventKind::Info,
        txt!("event.mission.left", mission = l10n::name("mission", &m.id)),
        None,
        None,
        None,
    );
    Ok(())
}

/// 家地图上现在能进去清剿的格子和它们小地图上（进去时会在）的组数：写了小地图、看得见、还没占、没打掉过；
/// 能反复进的地点（`Tile::revisit`）只要看得见。
pub fn sweepable(state: &GameState) -> Vec<(Cell, usize)> {
    if !state.cycle.is_home() {
        return vec![];
    }
    (0..state.cycle.tile_count() as Cell)
        .filter_map(|i| {
            let t = state.cycle.tile_opt(i)?;
            let map = content().skirmish(t.skirmish.as_deref()?)?;
            let open = t.revealed()
                && (t.revisit || (!state.cycle.is_owned(i) && !state.cycle.is_claimable(i)));
            // 数和小队敌对的组（镇上的人不算）：小队的阵营看花名册上第一个写了阵营的人。
            let side = state
                .cycle
                .fighters()
                .filter_map(|o| state.cycle.entities.get(o.id))
                .find_map(|e| crate::mech::sides::faction(e.def.as_str()));
            let left = thawed(state, i, map)
                .iter()
                .enumerate()
                .filter(|(k, a)| {
                    **a && crate::mech::sides::between(
                        side,
                        crate::mech::skirmish::group_faction(map, *k),
                    ) == crate::data::grammar::sides::Stance::Hostile
                })
                .count();
            open.then_some((i, left))
        })
        .collect()
}

/// 小队 `squad` 进家地图上 `tile` 这一格的小地图清剿：这一格要写了小地图、看得见、还没占。
pub fn sweep(
    state: &mut GameState,
    squad: u32,
    tile: Cell,
    potions: u32,
    kit: &[(String, u32)],
) -> ActResult {
    if !state.cycle.is_home() {
        return Err(t!("err.sweep_tile"));
    }
    let Some(t) = state.cycle.tile_opt(tile) else {
        return Err(t!("err.sweep_tile"));
    };
    let Some(map) = t.skirmish.as_deref().and_then(|x| content().skirmish(x)) else {
        return Err(t!("err.sweep_tile"));
    };
    let shut = !t.revisit && (state.cycle.is_owned(tile) || state.cycle.is_claimable(tile));
    if !t.revealed() || shut {
        return Err(t!("err.sweep_tile"));
    }
    if (potions as i64) > crate::mech::ledger::read(&state.cycle, potion()) {
        return Err(t!("err.potion_short"));
    }
    if crate::mech::travel::walking(state, squad) || crate::mech::travel::here(state, squad) != tile
    {
        return Err(t!("err.sweep_not_here"));
    }
    let kit = pack(state, potions, kit)?;
    errand::enter_squad(state, squad)?;
    crate::mech::ledger::debit(state, potion(), potions as i64);
    take_kit(state, &kit);
    let party = state
        .cycle
        .errand
        .as_ref()
        .expect("just entered")
        .party
        .clone();
    let mut sk = Skirmish::new(state, map, Site::Tile(tile), &party);
    let alive = thawed(state, tile, map);
    sk.set_alive_all(&alive);
    if let Some(f) = state.cycle.asleep.get(tile).map(|n| &n.summary) {
        sk.marks = f.marks.clone();
        sk.shells = f.shells.clone();
    }
    sk.potions = potions;
    sk.kit = kit;
    state.cycle.errand.as_mut().expect("just entered").skirmish = Some(sk);
    // 到过的地点周围亮开（世界地图的迷雾，#447）。
    crate::mech::world::reveal(&mut state.cycle, tile, crate::data::balance().place_reveal);
    Ok(())
}

/// 据点 `tile` 上次离开时按屋里的家具数出来的每小时入账（`Frozen::yields`）。
pub fn place_yield(state: &GameState, tile: Cell) -> Resources {
    state
        .cycle
        .asleep
        .get(tile)
        .map(|n| n.summary.yields.clone())
        .unwrap_or_default()
}

/// 能反复进的地点上次离开时冻结下来的样子（`Cycle::asleep`）：打掉的组还没了，只是睡下以后每过
/// `respawn_secs`（图内时间，跟着墙钟走）按先后回来一组（睡着期间错过几次，`sched::missed`），
/// 最多回满。
pub fn thawed(state: &GameState, tile: Cell, map: &SkirmishDef) -> Vec<bool> {
    let fresh = vec![true; map.groups.len()];
    let Some(nap) = state.cycle.asleep.get(tile) else {
        return fresh;
    };
    let f = &nap.summary;
    if f.alive.len() != map.groups.len() {
        return fresh;
    }
    let now = state.time - state.cycle.paused_secs;
    let every = map.respawn_secs;
    let mut back = if every > 0 {
        crate::rules::sched::missed(nap.since + every, every, now).0 as usize
    } else {
        0
    };
    let mut alive = f.alive.clone();
    for a in alive.iter_mut().filter(|a| !**a) {
        if back == 0 {
            break;
        }
        *a = true;
        back -= 1;
    }
    alive
}

/// 进门带的道具（`kits.json` 的 id 和件数）：合并同一种、去掉 0 件，查家里够不够、背包装不装得下
/// （血瓶和每种道具各占一格，至多 `bag_slots` 格）。
fn pack(
    state: &GameState,
    potions: u32,
    kit: &[(String, u32)],
) -> Result<Vec<(String, u32)>, String> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for (id, n) in kit.iter().filter(|(_, n)| *n > 0) {
        if content().kit(id).is_none() {
            return Err(t!("err.kit_unknown"));
        }
        match out.iter_mut().find(|(i, _)| i == id) {
            Some(slot) => slot.1 += n,
            None => out.push((id.clone(), *n)),
        }
    }
    for (id, n) in &out {
        let r = crate::data::Res::get(id);
        if (*n as i64) > crate::mech::ledger::read(&state.cycle, r) {
            return Err(t!("err.kit_short"));
        }
    }
    let slots = out.len() as u32 + u32::from(potions > 0);
    if slots > crate::data::balance().bag_slots {
        return Err(t!("err.kit_full", n = crate::data::balance().bag_slots));
    }
    Ok(out)
}

/// 从家里的库存扣掉带走的道具。
fn take_kit(state: &mut GameState, kit: &[(String, u32)]) {
    for (id, n) in kit {
        crate::mech::ledger::debit(state, crate::data::Res::get(id), *n as i64);
    }
}

/// 没用完的道具（含血瓶），算成资源。
fn kit_left(sk: &Skirmish) -> Resources {
    let mut r = Resources::default();
    r[potion()] += sk.potions as i64;
    for (id, n) in &sk.kit {
        r[crate::data::Res::get(id)] += *n as i64;
    }
    r
}

/// 在家做 `n` 件道具（[`Command::MakeKit`]，花 `kits.json` 写的资源）。
pub fn craft(state: &mut GameState, item: &str, n: u32) -> ActResult {
    if n == 0 {
        return Err(t!("err.brew_none"));
    }
    let Some(def) = content().kit(item) else {
        return Err(t!("err.kit_unknown"));
    };
    let mut cost = Resources::default();
    for _ in 0..n {
        cost.add(&def.cost);
    }
    crate::mech::cost::spend(state, &cost)?;
    let mut got = Resources::default();
    got[crate::data::Res::get(item)] = n as i64;
    crate::mech::ledger::credit(state, &got);
    Ok(())
}

/// 小地图里用一件带进来的道具（[`Command::MissionUse`]）：对人的（绷带）给 `op` 回血，不花步数；
/// 对格子的扔到 `cell`，算一步，敌人走一回合。
pub fn use_item(
    state: &mut GameState,
    item: &str,
    op: Option<u32>,
    cell: Option<Cell>,
) -> ActResult {
    let Some(def) = content().kit(item) else {
        return Err(t!("err.kit_unknown"));
    };
    match (&def.effect, cell) {
        (Some(crate::data::skirmish::KitUse::Heal { hp }), _) => {
            heal_with(state, Some(item), *hp, op)
        }
        (_, Some(c)) => on_map(state, |st, sk| {
            skirmish::use_kit(st, sk, item, c, None).map(|_| ())
        }),
        (_, None) => Err(t!("err.kit_cell")),
    }
}

/// 在第 `k` 组的店里买（`buy`）或卖一件 `item`（[`Command::MissionTrade`]）：价钱照
/// `town.json` 的店。买的东西进背包（血瓶算血瓶，道具占背包格），钱从家里的库存扣；卖的是这一趟
/// 捡到的战利品，钱记进战利品一起带回家。不花步数。
pub fn trade(state: &mut GameState, k: usize, item: &str, buy: bool) -> ActResult {
    let Some(sk) = skirmish(state) else {
        return Err(t!("err.skirmish_none"));
    };
    let Some(map) = content().skirmish(&sk.map) else {
        return Err(t!("err.skirmish_none"));
    };
    if !skirmish::beside(map, sk, k) {
        return Err(t!("err.npc_far"));
    }
    let Some(shop) = map.groups[k]
        .shop
        .as_deref()
        .and_then(|s| content().town.shops.iter().find(|x| x.id == s))
    else {
        return Err(t!("err.npc_no_shop"));
    };
    let list = if buy { &shop.sells } else { &shop.buys };
    let Some(ware) = list.iter().find(|w| w.item == item) else {
        return Err(t!("err.npc_no_ware"));
    };
    let r = crate::data::Res::get(item);
    // 店主手里有限：买一件少一件货、多一钱，卖一件多一件货、少一钱（有钱袋的店主才算）。
    let stock = skirmish::purse_start(map, k).map(|_| skirmish::purse_of(map, sk, k));
    if buy && stock.is_some_and(|p| p[1] <= 0) {
        return Err(t!("err.shop_sold_out"));
    }
    if !buy && stock.is_some_and(|p| p[0] <= 0) {
        return Err(t!("err.shop_broke"));
    }
    if buy {
        if !crate::mech::ledger::covers(&state.cycle, &ware.price) {
            return Err(t!("err.trade_short"));
        }
        let is_potion = r == potion();
        let mut kit = sk.kit.clone();
        if !is_potion {
            if content().kit(item).is_none() {
                return Err(t!("err.kit_unknown"));
            }
            match kit.iter_mut().find(|(i, _)| i == item) {
                Some(slot) => slot.1 += 1,
                None => kit.push((item.to_string(), 1)),
            }
        }
        let slots = kit.iter().filter(|(_, n)| *n > 0).count() as u32
            + u32::from(sk.potions > 0 || is_potion);
        if slots > crate::data::balance().bag_slots {
            return Err(t!("err.kit_full", n = crate::data::balance().bag_slots));
        }
        crate::mech::ledger::try_debit(state, &ware.price);
        let sk = skirmish_mut(state).expect("checked");
        if is_potion {
            sk.potions += 1;
        } else {
            sk.kit = kit;
        }
    } else {
        if sk.loot[r] < 1 {
            return Err(t!("err.trade_none"));
        }
        let sk = skirmish_mut(state).expect("checked");
        sk.loot[r] -= 1;
        sk.loot.add(&ware.price);
    }
    let sk = skirmish_mut(state).expect("checked");
    if stock.is_some() {
        skirmish::trade_purse(map, sk, k, buy);
    }
    sk.chatter.push(crate::mech::state::Chat {
        step: sk.steps,
        cause: None,
        at: None,
        what: crate::mech::state::ChatKind::Trade {
            group: k as u16,
            item: item.to_string(),
            buy,
        },
    });
    Ok(())
}

/// 在据点的小地图上盖一个外壳（[`Command::MissionBuild`]）：钱从家里的库存扣。
pub fn build(state: &mut GameState, id: &str, cell: Cell) -> ActResult {
    let Some(def) = content().stronghold.shells.iter().find(|d| d.id == id) else {
        return Err(t!("err.shell_unknown"));
    };
    if !crate::mech::ledger::covers(&state.cycle, &def.cost) {
        return Err(t!("err.trade_short"));
    }
    on_map(state, |_, sk| {
        let map = content().skirmish(&sk.map).ok_or(Refused::NoMap)?;
        skirmish::build(map, sk, id, cell)
    })?;
    crate::mech::ledger::try_debit(state, &def.cost);
    Ok(())
}

fn skirmish_mut(state: &mut GameState) -> Option<&mut Skirmish> {
    state.cycle.errand.as_mut()?.skirmish.as_mut()
}

/// 血瓶（资源表里担“血瓶”的那一种）。
fn potion() -> crate::data::Res {
    crate::data::Res::with(crate::data::ResRole::Potion)
}

/// 用家里的医疗资源做 `n` 瓶血瓶（[`Command::Brew`]）。
pub fn brew(state: &mut GameState, n: u32) -> ActResult {
    if n == 0 {
        return Err(t!("err.brew_none"));
    }
    let mut cost = Resources::default();
    cost[crate::data::Res::with(crate::data::ResRole::Healing)] =
        crate::data::balance().potion_medicine * n as i64;
    crate::mech::cost::spend(state, &cost)?;
    let mut got = Resources::default();
    got[potion()] = n as i64;
    crate::mech::ledger::credit(state, &got);
    Ok(())
}

/// 小地图里这一趟的人现在的血：(编号, 最多, 缺多少, 倒下没有)，按 `party` 的先后（含骑在身上的）。
pub fn party_health(state: &GameState, sk: &Skirmish) -> Vec<(u32, i32, i32, bool)> {
    sk.hurt
        .iter()
        .filter_map(|(id, h)| {
            let e = state.cycle.entities.get(EntityId(*id))?;
            e.state.fighter.as_ref()?;
            let max = crate::mech::medic::max_hp(state, e);
            let missing = if h.down { max } else { h.damage.clamp(0, max) };
            Some((*id, max, missing, h.down))
        })
        .collect()
}

/// 小地图里两仗之间喝一瓶血瓶（[`Command::MissionHeal`]）：`op` 给这个人喝，不写就给剩的血占比
/// 最少的。回 `potion_heal` 的血（回满为止），不花步数。倒下的人喝不了（设计者 12-06：以后另加救人的物品）。
pub fn drink(state: &mut GameState, op: Option<u32>) -> ActResult {
    let heal = crate::data::balance().potion_heal;
    heal_with(state, None, heal, op)
}

/// 给一个还站着的人回 `heal` 生命：`item` 是用掉的道具（`None` 是血瓶）。`op` 不写就给剩的血占比
/// 最少的；回满为止，不花步数，倒下的人用不了。
fn heal_with(state: &mut GameState, item: Option<&str>, heal: i32, op: Option<u32>) -> ActResult {
    let Some(sk) = skirmish(state) else {
        return Err(t!("err.skirmish_none"));
    };
    if sk.end.is_some() {
        return Err(t!("err.skirmish_over"));
    }
    let have = match item {
        None => sk.potions,
        Some(id) => sk.kit.iter().find(|(i, _)| i == id).map_or(0, |x| x.1),
    };
    if have == 0 {
        return Err(match item {
            None => t!("err.potion_none"),
            Some(_) => t!("err.kit_none"),
        });
    }
    let mut who = party_health(state, sk);
    if let Some(o) = op {
        if who.iter().any(|w| w.0 == o && w.3) {
            return Err(t!("err.potion_down"));
        }
    }
    who.retain(|w| w.2 > 0 && !w.3 && op.is_none_or(|o| o == w.0));
    // 伤多伤少都能喝，回满了多出来的不算（设计者 12-07）。
    let heal = heal.max(1);
    who.sort_by_key(|&(id, max, missing, _)| {
        (
            std::cmp::Reverse(missing as i64 * 10_000 / max.max(1) as i64),
            id,
        )
    });
    let Some(&(id, _, missing, _)) = who.first() else {
        return Err(t!("err.heal.full"));
    };
    let sk = state
        .cycle
        .errand
        .as_mut()
        .and_then(|e| e.skirmish.as_mut())
        .expect("checked above");
    match item {
        None => sk.potions -= 1,
        Some(id) => {
            if let Some(slot) = sk.kit.iter_mut().find(|(i, _)| i == id) {
                slot.1 -= 1;
            }
            sk.kit.retain(|(_, n)| *n > 0);
        }
    }
    if let Some((_, h)) = sk.hurt.iter_mut().find(|(i, _)| *i == id) {
        h.damage = (missing - heal).max(0);
    }
    Ok(())
}

/// 正在做的任务的小地图（任务写了小地图时）。
pub fn skirmish(state: &GameState) -> Option<&Skirmish> {
    state.cycle.errand.as_ref()?.skirmish.as_ref()
}

fn refused(r: Refused) -> String {
    match r {
        Refused::Over => t!("err.skirmish_over"),
        Refused::Entered => t!("err.skirmish_entered"),
        Refused::NotEntered => t!("err.skirmish_not_entered"),
        Refused::NoWay | Refused::NoMap => t!("err.skirmish_no_way"),
        Refused::NoItem => t!("err.kit_none"),
        Refused::OutOfReach => t!("err.kit_reach"),
        Refused::Taken => t!("err.kit_taken"),
        Refused::NotBeside => t!("err.npc_far"),
    }
}

/// 在小地图上做一件事（进门、走），然后家按新走的步数推进；打完了就结束这一趟。
fn on_map(
    state: &mut GameState,
    act: impl FnOnce(&GameState, &mut Skirmish) -> Result<(), Refused>,
) -> ActResult {
    if state.cycle.errand.is_none() {
        return Err(t!("err.mission_not_on"));
    }
    let Some(mut sk) = state.cycle.errand.as_mut().and_then(|e| e.skirmish.take()) else {
        return Err(t!("err.skirmish_none"));
    };
    let done = act(state, &mut sk);
    let (end, steps) = (sk.end, sk.steps);
    state.cycle.errand.as_mut().unwrap().skirmish = Some(sk);
    done.map_err(refused)?;
    while state.cycle.errand.as_ref().is_some_and(|e| e.steps < steps) {
        errand::step(state)?;
    }
    if let Some(end) = end {
        conclude(state, end == End::Cleared)?;
    }
    Ok(())
}

/// 从第 `entrance` 个入口进门（进门算一步）。
pub fn enter(state: &mut GameState, entrance: usize) -> ActResult {
    on_map(state, |st, sk| skirmish::enter(st, sk, entrance))
}

/// 走到 `cell`（按最短路，挨着敌人就停下打）。
pub fn walk(state: &mut GameState, cell: Cell) -> ActResult {
    on_map(state, |st, sk| skirmish::walk_to(st, sk, cell).map(|_| ()))
}

/// 撤出来：没打掉的组留着，任务没做成，人带着现在的伤回来。
pub fn leave(state: &mut GameState) -> ActResult {
    on_map(state, |_, sk| {
        if sk.end.is_some() {
            return Err(Refused::Over);
        }
        sk.end = Some(End::Left);
        Ok(())
    })
}

/// 自动打完这一趟小地图：没进门就从第一个入口进，然后一直走向最近的一组；哪一组都走不到就撤。
fn auto(state: &mut GameState) -> ActResult {
    // 每一次走都会接上（并打掉）至少一组，或者结束（会走的敌人另算，见下）：走的次数有底。
    let mut turns = 0usize;
    while let Some(sk) = skirmish(state) {
        turns += 1;
        // 有会走的敌人时，一趟可能只是被惊动停下、没打：多给几趟（走一趟至少走一格，格子数有底）。
        let roam = sk
            .def()
            .filter(|m| skirmish::moving(m))
            .map_or(0, |m| m.grid().tiles());
        if turns > sk.crew.len() + 2 + roam {
            leave(state)?;
        } else if sk.at.is_none() {
            enter(state, 0)?;
        } else {
            // 两仗之间先把带进来的血瓶喝上：伤满一瓶的人，剩血占比最少的先喝（12-06 试玩：自动打完不喝，
            // 一个人连打必倒）。
            let heal = crate::data::balance().potion_heal.max(1);
            while let Some(sk) = skirmish(state) {
                let mut who = party_health(state, sk);
                who.retain(|w| !w.3 && w.2 >= heal);
                who.sort_by_key(|&(id, max, missing, _)| {
                    (
                        std::cmp::Reverse(missing as i64 * 10_000 / max.max(1) as i64),
                        id,
                    )
                });
                let Some(&(id, ..)) = who.first() else { break };
                if sk.potions == 0 || drink(state, Some(id)).is_err() {
                    break;
                }
            }
            let Some(sk) = skirmish(state) else { break };
            match sk.def().and_then(|map| skirmish::nearest(map, sk)) {
                Some((_, cell)) => walk(state, cell)?,
                None => leave(state)?,
            }
        }
    }
    Ok(())
}

/// 打这个任务：写了小地图就自动走完（[`auto`]）；没写的按整趟打一仗：走完定义的步数，所有波
/// 一起上。赢了带回定义的资源和救出的人，任务做成；输了只有人回来。人带着这一趟留下的伤，倒下的
/// 回家点收后才开始起身计时。返回打赢没有。
pub fn fight(state: &mut GameState) -> Result<bool, String> {
    if let Some(sk) = skirmish(state) {
        let mission = current(state).map(|m| m.id.clone());
        let site = sk.site;
        auto(state)?;
        return Ok(match (mission, site) {
            (Some(m), _) => state.cycle.missions_done.contains(&m),
            (None, Site::Tile(t)) => state.cycle.is_claimable(t),
            (None, Site::Away { .. }) => false,
        });
    }
    let Some(m) = current(state) else {
        return Err(t!("err.mission_not_on"));
    };
    let (holds, party, walked) = {
        let e = state.cycle.errand.as_ref().unwrap();
        (e.holds, e.party.clone(), e.steps)
    };
    for _ in walked..m.steps {
        errand::step(state)?;
    }
    let cy = &state.cycle;
    let (ops, _) = cy.aside(holds, &party);
    let ours: Vec<_> = ops
        .iter()
        .filter_map(|o| unit::entering(&unit::spec(cy, o), &o.fighter().hurt()))
        .collect();
    let won = if ours.is_empty() {
        false
    } else {
        let theirs: Vec<Lineup> = m
            .waves
            .iter()
            .map(|w| {
                let stands: Vec<_> = w
                    .iter()
                    .map(|id| unit::enemy_spec(id, m.level, m.danger_bp))
                    .collect();
                Lineup::of(&stands)
            })
            .collect();
        let input = field::stage(state, &Occasion::Away, Lineup::of(&ours), theirs, false);
        let report = battle::simulate(&input);
        for u in &report.units {
            let Some(id) = u.entity.filter(|e| party.contains(e)) else {
                continue;
            };
            let down = !u.alive || u.hp <= 0;
            let damage = if down {
                u.max_hp
            } else {
                (u.max_hp - u.hp).max(0)
            };
            state.cycle.hurt_aside(holds, id, damage, down);
        }
        report.won()
    };
    conclude(state, won)?;
    Ok(won)
}

/// 这一趟结束：小地图记下的伤写回出门的人；做成了带回资源和救出的人；交回信箱。
fn conclude(state: &mut GameState, won: bool) -> ActResult {
    if state
        .cycle
        .errand
        .as_ref()
        .is_some_and(|e| e.squad.is_some())
    {
        return swept(state, won);
    }
    let Some(m) = current(state) else {
        return Err(t!("err.mission_not_on"));
    };
    let holds = state.cycle.errand.as_ref().unwrap().holds;
    let mut left = Resources::default();
    if let Some(sk) = state.cycle.errand.as_mut().and_then(|e| e.skirmish.take()) {
        left = kit_left(&sk);
        left.add(&sk.loot);
        for (id, h) in &sk.hurt {
            let id = EntityId(*id);
            state.cycle.hurt_aside(holds, id, h.damage, h.down);
            if let Some(f) = state
                .cycle
                .entities
                .get_mut(id)
                .and_then(|e| e.state.fighter.as_mut())
            {
                f.tags = h.tags.clone();
            }
        }
    }
    let mut loot = Resources::default();
    let name = l10n::name("mission", &m.id);
    if won {
        loot = m.reward.clone();
        let steady = state
            .cycle
            .map
            .as_deref()
            .and_then(|x| content().map(x))
            .is_some_and(|x| x.steady_crew);
        for who in &m.rescue {
            let class = content().recruit_class(who).unwrap_or(who);
            let id = state.alloc_id();
            let mut op = operative::starter(&mut state.rng, id, class);
            if steady {
                operative::steady(&mut op);
            }
            let eid = op.id;
            state.cycle.rescue_into(holds, op);
            state.cycle.errand.as_mut().unwrap().party.push(eid);
        }
        state.cycle.missions_done.push(m.id.clone());
        crate::mech::bus::emit(state, Event::new(Happened::MissionDone));
        state.event(
            EventKind::Info,
            txt!("event.mission.won", mission = name),
            None,
            None,
            None,
        );
    } else {
        state.event(
            EventKind::Info,
            txt!("event.mission.lost", mission = name),
            None,
            None,
            None,
        );
    }
    // 没用完的血瓶和道具跟人一起回信箱。
    loot.add(&left);
    errand::finish(state, loot).map(|_| ())
}

/// 小队清剿家地图上一格的那一趟结束（[`sweep`]）：打掉了所有组，这一格镇守度满（能占）、看得见、
/// 记一次赢过；伤记回小队。能反复进的地点（`Tile::revisit`）打赢了这一格也不变。
fn swept(state: &mut GameState, won: bool) -> ActResult {
    let Some(sk) = state.cycle.errand.as_mut().and_then(|e| e.skirmish.take()) else {
        return Err(t!("err.skirmish_none"));
    };
    let hp: std::collections::BTreeMap<u32, crate::mech::state::Hurt> =
        sk.hurt.iter().cloned().collect();
    let mut left = kit_left(&sk);
    left.add(&sk.loot);
    if left != Resources::default() {
        crate::mech::ledger::credit(state, &left);
    }
    let again = matches!(sk.site, Site::Tile(t) if state.cycle.tile(t).revisit);
    if let (true, Site::Tile(tile)) = (again, sk.site) {
        let at = state.time - state.cycle.paused_secs;
        // 营地道具（据点的家具）、盖好的外壳留在图上；据点按摆法数出每小时入账。
        let camp = |item: &str| content().kit(item).is_some_and(|k| k.camp);
        let map = content().skirmish(&sk.map);
        let yields = map
            .filter(|m| m.build)
            .map(|m| skirmish::keep_yield(m, &sk))
            .unwrap_or_default();
        state.cycle.asleep.wake(tile);
        let nap = crate::mech::state::Frozen {
            alive: sk.alive_all(),
            marks: sk.marks.iter().filter(|m| camp(&m.item)).cloned().collect(),
            shells: sk.shells.clone(),
            yields,
        };
        // 上一次睡下的那份刚取走，这里一定睡得下。
        let slept = state.cycle.asleep.sleep(tile, at, nap);
        debug_assert!(slept.is_ok());
    }
    if let (true, false, Site::Tile(tile)) = (won, again, sk.site) {
        let t = state.cycle.tile_mut(tile);
        t.set_cleared(true);
        t.set_revealed(true);
        let key = if t.terrain == crate::mech::state::Terrain::Rift {
            "event.claimable.rift"
        } else {
            "event.claimable.city"
        };
        if let Some(u) = state.cycle.unlocks.as_mut() {
            u.won.insert(tile);
        }
        crate::mech::unlocks::refresh(state);
        state.event(
            EventKind::Claimable,
            txt!(key, tile = crate::data::board::mention(tile)),
            Some(tile),
            None,
            None,
        );
    }
    errand::end_in_place(state, &hp)
}
