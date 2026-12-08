//! 调试场景（docs/debug.md）。
//!
//! 场景（`data::scene::SceneDef`）是“新局 + 一张改动清单”：[`build`] 从新局开始，把清单里的
//! 每一项按固定顺序做一遍（[`apply`]），每一项走机制层的正规入口（占格走 `territory::claim`、
//! 盖建筑走 `layout::build`、排人走 `Cycle::enlist` / `place`……），所以搭出来的是合法局面：
//! 能存档、能读档、能接着玩。要花钱的步骤在 [`free`] 里做：先把资源换成足够多，做完再换回来。
//!
//! 运行中的调试命令（`mech::debug`）用的是同一张清单和这里的小步骤，场景能描述的东西调试命令
//! 都能在运行中改。搭出来的局面标成调试局（`GameState::debug`），评估工具不收。

use crate::data::scene::{CellRef, OpSpec, Patch, SceneDef, SquadSpec, TileRef};
use crate::data::{balance, board, content, Res, Resources, Stat, Tag};
use crate::kernel::entity::EntityId;
use crate::kernel::geom::Cell;
use crate::l10n::Text;
use crate::mech::doctrine;
use crate::mech::economy;
use crate::mech::mapgen;
use crate::mech::operative::{self, Origin};
use crate::mech::state::{GameState, Phase, Squad};
use crate::mech::{defense, script, sim, unlocks};
use crate::{t, txt};
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// 场景
// ---------------------------------------------------------------------------

/// 按名字搭一个内置场景（`engine/scenes/<name>.json`）。
pub fn build_named(name: &str, now: i64, device: &str) -> Result<GameState, String> {
    let def = crate::data::scene::get(name)
        .ok_or_else(|| t!("err.scene.none", name = name))?
        .map_err(|e| t!("err.scene.bad", err = e))?;
    build(&def, now, device)
}

/// 搭一个场景：新局（种子、地图）→ 开局之前的组织经验 → 开这一轮 → 改动清单 → 往后玩
/// `run`。搭好的局面时间正好是 `now`。
pub fn build(def: &SceneDef, now: i64, device: &str) -> Result<GameState, String> {
    let h = &def.head;
    let start = now - def.run().max(0);
    let mut s = sim::new_game(h.seed, start - def.elapsed().max(0), device);
    s.debug = true;
    // Org experience decides how many squads and what start bonus the cycle opens with.
    if let Some(x) = def.patch.org_exp {
        s.org.exp = x;
    }
    if let Some(n) = def.patch.cycles {
        s.org.cycles = n;
    }
    match &h.map {
        Some(m) => {
            if content().map(m).is_none() {
                return Err(t!("err.scene.unknown", field = "scene.map", id = m));
            }
            sim::start_map(&mut s, m)?;
        }
        None => {
            let pick = h.pick as usize;
            if pick >= s.cycle.previews.len() {
                return Err(t!("err.scene.unknown", field = "scene.pick", id = pick));
            }
            if let Some(seed) = h.map_seed {
                let modifier = match &h.modifier {
                    Some(m) if content().modifier(m).is_some() => m.clone(),
                    Some(m) => {
                        return Err(t!("err.scene.unknown", field = "scene.modifier", id = m))
                    }
                    None => s.cycle.previews[pick].modifier.clone(),
                };
                s.cycle.previews[pick] = mapgen::preview(seed, &modifier);
            }
            sim::choose_map(&mut s, pick)?;
        }
    }
    // 后面的摆放按这张图的棋盘读格子。
    let _here = s.here();
    // The cycle opened `elapsed` ago; nothing is played for that time.
    s.time = start;
    apply(&mut s, &def.patch)?;
    if def.run() > 0 {
        sim::advance(&mut s, now);
    }
    s.time = s.time.max(now);
    if let Some(ss) = &h.surge_soon {
        let i = tile_of("scene.surge_soon", &ss.tile)?;
        if crate::mech::world::surge_source(&s.cycle, i).is_none() {
            return Err(step(
                "scene.surge_soon",
                board::label(i),
                t!("err.debug.no_surge"),
            ));
        }
        let at = defense::next_surge_after(&s.cycle.pace(), s.cycle.paused_secs, i, s.time);
        if at == i64::MAX {
            return Err(step(
                "scene.surge_soon",
                board::label(i),
                t!("err.debug.no_surge"),
            ));
        }
        let to = at - ss.secs.max(1);
        if to > s.time {
            sim::advance(&mut s, to);
        }
    }
    Ok(s)
}

/// 资源足够多：资源表里的每一样都换成一个很大的数。
fn plenty() -> Resources {
    Resources::default().map(|_| 1_000_000_000)
}

/// 做一件要花钱的事，但不花：做之前资源换成足够多，做完换回原样。
pub(crate) fn free<T>(
    state: &mut GameState,
    f: impl FnOnce(&mut GameState) -> Result<T, String>,
) -> Result<T, String> {
    crate::mech::ledger::with_balance(state, plenty(), f)
}

pub(crate) fn tile_of(field: &str, t: &TileRef) -> Result<Cell, String> {
    t.index()
        .filter(|i| (*i as usize) < board::tiles())
        .ok_or_else(|| {
            let shown = match t {
                TileRef::Index(i) => i.to_string(),
                TileRef::Label(s) => s.clone(),
            };
            t!("err.scene.bad_tile", field = field, tile = shown)
        })
}

fn tile_key(field: &str, k: &str) -> Result<Cell, String> {
    match k.parse::<Cell>() {
        Ok(i) => tile_of(field, &TileRef::Index(i)),
        Err(_) => tile_of(field, &TileRef::Label(k.to_string())),
    }
}

/// 一步没做成：哪个字段、哪个 id、为什么。
pub(crate) fn step(field: &str, id: impl std::fmt::Display, err: String) -> String {
    t!("err.scene.step", field = field, id = id, err = err)
}

pub(crate) fn active(state: &GameState) -> Result<(), String> {
    if state.cycle.phase == Phase::Active {
        Ok(())
    } else {
        Err(t!("err.debug.no_cycle"))
    }
}

/// 把一张改动清单做到局面上（场景和调试命令共用），按字段在 `Patch` 里写的顺序。
pub fn apply(state: &mut GameState, p: &Patch) -> Result<(), String> {
    state.debug = true;
    if let Some(x) = p.org_exp {
        state.org.exp = x;
    }
    if let Some(n) = p.cycles {
        state.org.cycles = n;
    }
    let needs_cycle = p.script.is_some()
        || !p.own.is_empty()
        || !p.won.is_empty()
        || !p.clear.is_empty()
        || !p.warden.is_empty()
        || !p.build.is_empty()
        || !p.place.is_empty()
        || !p.formal.is_empty()
        || !p.levels.is_empty()
        || !p.pins.is_empty()
        || !p.policies.is_empty()
        || p.crew.is_some()
        || !p.recruits.is_empty()
        || !p.squads.is_empty()
        || !p.candidates.is_empty()
        || p.hire_all
        || !p.guards.is_empty()
        || !p.doctrines.is_empty()
        || !p.items.is_empty()
        || !p.march.is_empty()
        || !p.resources.is_empty()
        || p.threat.is_some()
        || p.research_offer
        || p.reveal_all
        || p.mission.is_some();
    if needs_cycle {
        active(state)?;
    }
    // Systems first: what is open decides what the rest may use.
    if p.unlock_all {
        state.cycle.unlocks = None;
    }
    for u in &p.unlock {
        if content().unlocks.get(u).is_none() {
            return Err(t!("err.scene.unknown", field = "scene.unlock", id = u));
        }
        unlocks::grant(state, u);
    }
    for d in &p.departments {
        found(state, d)?;
    }
    for (a, n) in &p.done {
        state.cycle.done.insert(*a, *n);
    }
    for (r, on) in &p.rules {
        if content().rule(r).is_none() {
            return Err(t!("err.scene.unknown", field = "scene.rules", id = r));
        }
        state.org.rules.insert(r.clone(), *on);
    }
    if let Some(m) = &p.med_line {
        let line = &mut state.org.med_line;
        if let Some(x) = m.below_pct {
            line.below_pct = x;
        }
        if let Some(x) = m.reserve {
            line.reserve = x;
        }
        if let Some(on) = m.on {
            state
                .org
                .rules
                .insert(crate::data::hooks::RULE_AUTO_MEDICATE.to_string(), on);
        }
    }
    // The board.
    if p.reveal_all {
        for (_, t) in state.cycle.tiles_mut() {
            t.set_revealed(true);
        }
    }
    for t in &p.clear {
        let i = tile_of("scene.clear", t)?;
        clear(state, i);
    }
    // Ground a later chapter of the script lays down (`behind`) is taken once the script has
    // opened it, before the next entry fires.
    let mut later: Vec<Cell> = Vec::new();
    for t in &p.own {
        let i = tile_of("scene.own", t)?;
        if p.script.is_some() && !state.cycle.tile(i).claimable_kind() {
            later.push(i);
            continue;
        }
        claim(state, i).map_err(|e| step("scene.own", board::label(i), e))?;
    }
    for t in &p.won {
        let i = tile_of("scene.won", t)?;
        let u = state.cycle.unlocks.as_mut().ok_or_else(|| {
            t!(
                "err.scene.unknown",
                field = "scene.won",
                id = board::label(i)
            )
        })?;
        u.won.insert(i);
    }
    for (k, v) in &p.warden {
        let i = tile_key("scene.warden", k)?;
        state.cycle.tile_mut(i).warden = (*v).clamp(0, balance().warden_max);
    }
    // A fixed map's script after the board: what it gives (a scripted building) lands on ground
    // already held, as when the player takes it.
    if let Some(id) = &p.script {
        let mut failed = None;
        let ok = script::fire_through_with(state, id, |s| {
            later.retain(|&i| {
                if !s.cycle.tile(i).claimable_kind() {
                    return true;
                }
                if let Err(e) = claim(s, i) {
                    failed.get_or_insert(step("scene.own", board::label(i), e));
                }
                false
            });
        });
        if !ok {
            return Err(t!("err.scene.unknown", field = "scene.script", id = id));
        }
        if let Some(e) = failed {
            return Err(e);
        }
    }
    for i in later {
        claim(state, i).map_err(|e| step("scene.own", board::label(i), e))?;
    }
    for (k, f) in &p.build {
        let i = tile_key("scene.build", k)?;
        if content().facility(f).is_none() && f != crate::data::hooks::HOUSING {
            return Err(t!("err.scene.unknown", field = "scene.build", id = f));
        }
        if state.cycle.facility_on(i) != Some(f.as_str()) {
            let fac = (f != crate::data::hooks::HOUSING).then_some(f.as_str());
            free(state, |s| crate::mech::layout::build(s, i, fac))
                .map_err(|e| step("scene.build", board::label(i), e))?;
        }
    }
    for (k, f) in &p.place {
        let i = tile_key("scene.place", k)?;
        crate::mech::layout::place(state, i, f)
            .map_err(|e| step("scene.place", board::label(i), e))?;
    }
    for d in &p.formal {
        if state.cycle.district_opt(*d).is_none() {
            return Err(t!("err.scene.unknown", field = "scene.formal", id = d));
        }
        if !state.cycle.district(*d).formal {
            crate::mech::zoning::set_formal(state, *d, true)
                .map_err(|e| step("scene.formal", d, e))?;
        }
    }
    for (k, lv) in &p.levels {
        let i = tile_key("scene.levels", k)?;
        if state.cycle.facility_on(i).is_none() {
            return Err(step(
                "scene.levels",
                board::label(i),
                t!("err.layout_nothing", tile = board::label(i)),
            ));
        }
        while state.cycle.building_level(i) < *lv {
            state.cycle.raise_building(i);
        }
    }
    for t in &p.pins {
        let i = tile_of("scene.pins", t)?;
        if !state.cycle.pin_building(i, true) {
            return Err(step(
                "scene.pins",
                board::label(i),
                t!("err.layout_nothing", tile = board::label(i)),
            ));
        }
    }
    for (d, pol) in &p.policies {
        if state.cycle.district_opt(*d).is_none() || content().policy(pol).is_none() {
            return Err(t!("err.scene.unknown", field = "scene.policies", id = pol));
        }
        state.cycle.district_mut(*d).policy = Some(pol.clone());
    }
    // People.
    if let Some(crew) = &p.crew {
        replace_crew(state, crew)?;
    }
    for spec in &p.recruits {
        let id = recruit(state, spec)?;
        place(state, id, spec)?;
    }
    for (k, sq) in p.squads.iter().enumerate() {
        set_squad(state, k, sq)?;
    }
    for spec in &p.candidates {
        candidate(state, spec)?;
    }
    if p.hire_all {
        let ids: Vec<u32> = state.cycle.candidates().map(|c| c.id).collect();
        for c in ids {
            free(state, |s| crate::mech::roster::hire(s, c))
                .map_err(|e| step("scene.hire_all", c, e))?;
        }
    }
    for (k, class) in &p.guards {
        let i = tile_key("scene.guards", k)?;
        let in_squad: Vec<u32> = state
            .cycle
            .squads()
            .flat_map(|s| {
                state
                    .cycle
                    .member_ops(s.id)
                    .map(|o| o.id.0)
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut of_class: Vec<u32> = state
            .cycle
            .operatives()
            .filter(|o| o.class() == class.as_str())
            .map(|o| o.id.0)
            .collect();
        of_class.sort_by_key(|id| in_squad.contains(id));
        let id = *of_class
            .first()
            .ok_or_else(|| t!("err.scene.unknown", field = "scene.guards", id = class))?;
        crate::mech::roster::garrison(state, id, Some(i))
            .map_err(|e| step("scene.guards", board::label(i), e))?;
    }
    // Things held.
    for d in &p.doctrines {
        if content().doctrine(d).is_none() {
            return Err(t!("err.scene.unknown", field = "scene.doctrines", id = d));
        }
        if !state.cycle.holds_doctrine(d) {
            state.cycle.hold_doctrine(d);
        }
        if !state.org.known_doctrines.contains(d) {
            state.org.known_doctrines.push(d.clone());
        }
    }
    for x in &p.items {
        if content().equip(x).is_none() {
            return Err(t!("err.scene.unknown", field = "scene.items", id = x));
        }
        state.cycle.stash(x);
    }
    for m in &p.march {
        let i = tile_key("scene.march", &m.tile)?;
        let b = state
            .cycle
            .building_entity(i)
            .map(|b| b.id.0)
            .ok_or_else(|| t!("err.scene.unknown", field = "scene.march", id = &m.tile))?;
        if let Some(x) = &m.item {
            if content().equip(x).is_none() {
                return Err(t!("err.scene.unknown", field = "scene.march", id = x));
            }
            state.cycle.stash(x);
            crate::mech::stash::equip(state, b, Some(x)).map_err(|e| step("scene.march", x, e))?;
        }
        let squad = state
            .cycle
            .squads()
            .nth(m.squad)
            .map(|s| s.id)
            .ok_or_else(|| t!("err.scene.unknown", field = "scene.march", id = m.squad))?;
        crate::mech::squads::arrange(state, squad, b, m.slot)
            .map_err(|e| step("scene.march", &m.tile, e))?;
    }
    for (a, lv) in &p.armory {
        if content().armory_track(a).is_none() {
            return Err(t!("err.scene.unknown", field = "scene.armory", id = a));
        }
        state.cycle.armory.entry(a.clone()).or_default().level = (*lv).max(0);
    }
    for (id, n) in &p.codex {
        if content().reaction(id).is_none() {
            return Err(t!("err.scene.unknown", field = "scene.codex", id = id));
        }
        if *n == 0 {
            state.org.codex.remove(id);
        } else {
            state.org.codex.insert(id.clone(), *n);
        }
    }
    if p.research_offer {
        free(state, doctrine::research).map_err(|e| step("scene.research_offer", "", e))?;
    }
    if !p.resources.is_empty() {
        set_resources(state, &p.resources, false)?;
    }
    if let Some(x) = p.threat {
        set_threat(state, x);
    }
    if let Some(m) = &p.mission {
        mission(state, m)?;
    }
    state.revision += 1;
    Ok(())
}

/// 出发做任务，进门、走向几组（`Patch::mission`）。
fn mission(state: &mut GameState, m: &crate::data::scene::MissionSpec) -> Result<(), String> {
    use crate::mech::{missions, skirmish};
    let roster: Vec<u32> = state.cycle.operatives().map(|o| o.id.0).collect();
    let people = m
        .people
        .iter()
        .map(|&n| {
            roster
                .get(n)
                .copied()
                .ok_or_else(|| t!("err.scene.unknown", field = "scene.mission.people", id = n))
        })
        .collect::<Result<Vec<u32>, String>>()?;
    if let Some(at) = &m.at {
        let tile = tile_of("scene.mission.at", at)?;
        let squad = state
            .cycle
            .squads()
            .next()
            .map(|s| s.id)
            .ok_or_else(|| t!("err.scene.unknown", field = "scene.mission.at", id = 0))?;
        state.cycle.squad_mut(squad).expect("listed").walk = Some(crate::mech::state::Walk {
            path: vec![tile],
            at: 0,
            next: None,
        });
        missions::sweep(state, squad, tile, m.potions, &m.kit)
            .map_err(|e| step("scene.mission.at", board::label(tile), e))?;
    } else {
        missions::start(state, &m.id, &people, &[], m.potions, &m.kit)
            .map_err(|e| step("scene.mission", &m.id, e))?;
    }
    if let Some(id) = &m.map {
        let def = crate::data::content()
            .skirmish(id)
            .ok_or_else(|| t!("err.scene.unknown", field = "scene.mission.map", id = id))?;
        let e = state.cycle.errand.as_ref().expect("just started");
        let old = e.skirmish.as_ref().expect("a mission with a small map");
        let mut sk = skirmish::Skirmish::new(state, def, old.site, &old.party);
        sk.potions = old.potions;
        sk.kit = old.kit.clone();
        state.cycle.errand.as_mut().expect("just started").skirmish = Some(sk);
    }
    if let Some(e) = m.enter {
        missions::enter(state, e).map_err(|x| step("scene.mission.enter", e, x))?;
    }
    for &k in &m.toward {
        let cell = missions::skirmish(state)
            .and_then(|sk| skirmish::approach(sk.def()?, sk, k))
            .map(|(c, _)| c)
            .ok_or_else(|| t!("err.scene.unknown", field = "scene.mission.toward", id = k))?;
        missions::walk(state, cell).map_err(|x| step("scene.mission.toward", k, x))?;
    }
    Ok(())
}

/// 资源按名字定成（或加上）这些数。
pub(crate) fn set_resources(
    state: &mut GameState,
    r: &BTreeMap<String, i64>,
    add: bool,
) -> Result<(), String> {
    for (k, v) in r {
        let Some(id) = Res::named(k) else {
            return Err(t!("err.scene.unknown", field = "scene.resources", id = k));
        };
        let n = if add {
            crate::mech::ledger::read(&state.cycle, id) + *v
        } else {
            *v
        };
        crate::mech::ledger::set(&mut state.cycle, id, n);
    }
    Ok(())
}

/// 威胁 = 分数 − 偏移（`Cycle::core_cut`）：定偏移，让威胁现在正好是 `x`。
fn set_threat(state: &mut GameState, x: i64) {
    let score = crate::mech::score::total(state);
    state.cycle.core_cut = (score - x.max(0)) as i32;
}

/// 镇守度打满：能占了，但还没占。
pub(crate) fn clear(state: &mut GameState, i: Cell) {
    let t = state.cycle.tile_mut(i);
    t.warden = balance().warden_max;
    t.set_revealed(true);
}

/// 免费占下一格（和玩家占格同一个入口）。
pub(crate) fn claim(state: &mut GameState, i: Cell) -> Result<(), String> {
    if state.cycle.is_owned(i) {
        return Ok(());
    }
    if !state.cycle.tile(i).claimable_kind() {
        return Err(t!("err.scene.not_claimable"));
    }
    clear(state, i);
    free(state, |s| crate::mech::territory::claim(s, i))
}

/// 建一个部门：免费，开它给的解锁和规章（和 `unlocks::found` 一样，只是不看条件、不花钱）。
fn found(state: &mut GameState, id: &str) -> Result<(), String> {
    let d = content()
        .departments
        .get(id)
        .ok_or_else(|| t!("err.scene.unknown", field = "scene.departments", id = id))?;
    if !state.org.departments.insert(id.to_string()) {
        return Ok(());
    }
    for g in &d.grants {
        unlocks::grant(state, g);
    }
    for r in &d.rules_on {
        state.org.rules.insert(r.clone(), true);
    }
    unlocks::refresh(state);
    Ok(())
}

/// 第 `k` 支小队的编号，不够就补上。
fn squad_id(state: &mut GameState, k: usize) -> u32 {
    while state.cycle.squad_count() <= k {
        let n = state.cycle.squad_count() as u16;
        let id = state.alloc_id();
        state
            .cycle
            .add_squad(Squad::new(id, Text::item("names.squad", n)));
    }
    state.cycle.squad_at(k).id
}

fn set_squad(state: &mut GameState, k: usize, sq: &SquadSpec) -> Result<(), String> {
    let id = squad_id(state, k);
    if !sq.anchors.is_empty() {
        let anchors = sq
            .anchors
            .iter()
            .map(|t| tile_of("scene.squads.anchors", t))
            .collect::<Result<Vec<Cell>, String>>()?;
        crate::mech::squads::sortie(state, id, &anchors, true)
            .map_err(|e| step("scene.squads", k, e))?;
    }
    if let Some(who) = &sq.pending {
        let roster: Vec<u32> = state.cycle.operatives().map(|o| o.id.0).collect();
        let members =
            who.iter()
                .map(|&n| {
                    roster.get(n).copied().ok_or_else(|| {
                        t!("err.scene.unknown", field = "scene.squads.pending", id = n)
                    })
                })
                .collect::<Result<Vec<u32>, String>>()?;
        crate::mech::squads::set_squad(state, id, &members)
            .map_err(|e| step("scene.squads.pending", k, e))?;
    }
    Ok(())
}

/// 一个新人（还不在名单上）：按职业生成，再按 `spec` 改。
pub(crate) fn person(
    state: &mut GameState,
    spec: &OpSpec,
) -> Result<crate::mech::state::Operative, String> {
    let class = spec
        .class
        .as_deref()
        .ok_or_else(|| t!("err.scene.needs_class"))?;
    if !content().classes.contains_key(class) {
        return Err(t!("err.scene.unknown", field = "scene.class", id = class));
    }
    let id = state.alloc_id();
    let origin = Origin {
        label: txt!("origin.hq"),
        district: None,
        profession: None,
        flavor_trait: None,
        policy_trait: None,
        rarity_bonus_bp: 0,
        min_rarity: 0,
        lock_trait: None,
    };
    let mut op = operative::generate(&mut state.rng, id, class, &origin);
    persona(&mut op, spec)?;
    Ok(op)
}

/// 队员数据块上的改动（职业以外）。
pub(crate) fn persona(op: &mut crate::mech::state::Operative, spec: &OpSpec) -> Result<(), String> {
    let p = op.persona_mut();
    if let Some(r) = spec.rarity {
        p.rarity = r.min(3);
    }
    if let Some(ts) = &spec.traits {
        for x in ts {
            if !content().traits.contains_key(x) {
                return Err(t!("err.scene.unknown", field = "scene.traits", id = x));
            }
        }
        p.traits = ts.clone();
    }
    if let Some(ts) = &spec.exp_traits {
        for x in ts {
            if !content().exp_traits.iter().any(|e| &e.trait_id == x) {
                return Err(t!("err.scene.unknown", field = "scene.exp_traits", id = x));
            }
        }
        p.exp_traits = ts.clone();
    }
    for (k, v) in &spec.stats {
        let s =
            Stat::named(k).ok_or_else(|| t!("err.scene.unknown", field = "scene.stats", id = k))?;
        p.stats[s.idx()] = *v;
    }
    for (k, v) in &spec.counters {
        p.counters.insert(k.clone(), *v);
    }
    if let Some(l) = spec.locked {
        p.locked = l;
    }
    Ok(())
}

/// 整张换掉名单：原来的人离开（身上的东西回仓库），按 `crew` 新建。
fn replace_crew(state: &mut GameState, crew: &[OpSpec]) -> Result<(), String> {
    let mut ops = Vec::new();
    for spec in crew {
        ops.push(person(state, spec)?);
    }
    for id in state.cycle.roster_ids() {
        state.cycle.bench(id);
        // On the bench nothing it carries lets it stand where it is: taking off never strands.
        let _ = state.cycle.unequip(id);
        state.cycle.roster.retain(|x| x.0 != id);
        state.cycle.entities.remove(EntityId(id));
    }
    let lead = squad_id(state, 0);
    let ids: Vec<u32> = ops.iter().map(|o| o.id.0).collect();
    state.cycle.muster(ops, lead, &[]);
    for (id, spec) in ids.into_iter().zip(crew) {
        place(state, id, spec)?;
    }
    Ok(())
}

/// 加一名队员（在名单最后，先上板凳）。
pub(super) fn recruit(state: &mut GameState, spec: &OpSpec) -> Result<u32, String> {
    let op = person(state, spec)?;
    let id = op.id;
    state.cycle.admit(op);
    state.cycle.roster.push(id);
    state.cycle.bench(id.0);
    Ok(id.0)
}

/// 候选池里来一个人。
fn candidate(state: &mut GameState, spec: &OpSpec) -> Result<(), String> {
    let op = person(state, spec)?;
    economy::push_candidate(state, op, txt!("origin.hq"));
    Ok(())
}

/// 名单上一个人的位置、装备、血量和标签。
pub(crate) fn place(state: &mut GameState, id: u32, spec: &OpSpec) -> Result<(), String> {
    if spec.bench {
        state.cycle.bench(id);
    }
    if let Some(k) = spec.squad {
        let sq = squad_id(state, k);
        if state.cycle.squad_size(sq) >= balance().squad_size
            && state.cycle.squad_of(state.op(id).unwrap()) != Some(sq)
        {
            return Err(step(
                "scene.squad",
                k,
                t!("err.squad_full", n = balance().squad_size),
            ));
        }
        state.cycle.enlist(sq, id);
    }
    if let Some(k) = spec.rides {
        let host = state
            .cycle
            .operatives()
            .nth(k)
            .map(|o| o.id.0)
            .ok_or_else(|| t!("err.scene.unknown", field = "scene.rides", id = k))?;
        if state.cycle.ride(host, id).is_err() {
            return Err(step("scene.rides", k, t!("err.fit_refused")));
        }
    }
    if let Some(at) = spec.at {
        let op = state.op(id).unwrap();
        let sq = state
            .cycle
            .squad_of(op)
            .ok_or_else(|| t!("err.arrange_not_member"))
            .map_err(|e| step("scene.at", id, e))?;
        let slot = crate::mech::query::cell(at.row, at.column).unwrap_or(u16::MAX);
        crate::mech::squads::arrange(state, sq, id, slot).map_err(|e| step("scene.at", id, e))?;
    }
    if let Some(t) = &spec.guard {
        let i = tile_of("scene.guard", t)?;
        crate::mech::roster::garrison(state, id, Some(i))
            .map_err(|e| step("scene.guard", board::label(i), e))?;
    }
    loadout(state, id, spec)
}

/// Apply the equipment, carried tags and wounds used for both scenes and sandbox fighters.
pub(super) fn loadout(state: &mut GameState, id: u32, spec: &OpSpec) -> Result<(), String> {
    if let Some(x) = &spec.item {
        if x.is_empty() {
            let r = state.cycle.unequip(id);
            crate::mech::stash::refused(state, id, r, "err.equip_incompatible")
                .map_err(|e| step("scene.item", x, e))?;
        } else {
            if content().equip(x).is_none() {
                return Err(t!("err.scene.unknown", field = "scene.item", id = x));
            }
            state.cycle.stash(x);
            crate::mech::stash::equip(state, id, Some(x)).map_err(|e| step("scene.item", x, e))?;
        }
    }
    if let Some(ts) = &spec.tags {
        let mut v = Vec::new();
        for (k, n) in ts {
            let tag = Tag::named(k)
                .ok_or_else(|| t!("err.scene.unknown", field = "scene.tags", id = k))?;
            v.push((tag, *n));
        }
        state.op_mut(id).unwrap().fighter_mut().tags = v;
    }
    if spec.down {
        let max = crate::mech::medic::max_hp(state, state.op(id).unwrap());
        let up = state.time + state.cycle.pace().get_up_secs;
        let f = state.op_mut(id).unwrap().fighter_mut();
        f.damage = max;
        f.down = true;
        f.up_at = up;
    } else if let Some(pct) = spec.hp_pct {
        let max = crate::mech::medic::max_hp(state, state.op(id).unwrap());
        let f = state.op_mut(id).unwrap().fighter_mut();
        f.down = false;
        f.up_at = 0;
        f.damage = max - (max * pct.clamp(1, 100) / 100).max(1);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 导出
// ---------------------------------------------------------------------------

/// 把现在的局面写成一个场景（尽量还原：地图、时间、资源、占的格子和建筑、队员、小队路线、
/// 学说、装备、规章、解锁）。存档里有、场景格式写不出来的（候选池的具体人、区里的人口和
/// 信任、正在走的一趟、事件日志）不导出；要原样保留请导出存档。
pub fn export(state: &GameState) -> SceneDef {
    let cy = &state.cycle;
    let mut d = SceneDef::default();
    let h = &mut d.head;
    h.doc = Some("exported".into());
    match &cy.map {
        Some(m) => h.map = Some(m.clone()),
        None => {
            h.map_seed = Some(cy.seed);
            h.modifier = Some(cy.modifier.clone());
        }
    }
    h.elapsed_secs = Some((state.time - cy.started_at).max(0));
    let p = &mut d.patch;
    p.org_exp = Some(state.org.exp);
    p.cycles = (state.org.cycles > 0).then_some(state.org.cycles);
    if let Some(s) = &cy.script {
        p.script = s.fired.last().cloned();
    }
    match &cy.unlocks {
        None => p.unlock_all = cy.map.is_some(),
        Some(u) => p.unlock = u.open.iter().cloned().collect(),
    }
    p.departments = state.org.departments.iter().cloned().collect();
    p.done = cy.done.clone();
    p.rules = state.org.rules.clone();
    p.med_line = Some(crate::data::scene::MedLineSpec {
        on: None,
        below_pct: Some(state.org.med_line.below_pct),
        reserve: Some(state.org.med_line.reserve),
    });
    let mut owned: Vec<Cell> = cy
        .owned_tiles()
        .filter(|i| cy.tile(*i).terrain != crate::mech::state::Terrain::Hq)
        .collect();
    // Nearest the HQ first, like a game claims them.
    owned.sort_by_key(|i| (board::ring(*i), *i));
    p.own = owned.iter().map(|i| TileRef::of(*i)).collect();
    if let Some(u) = &cy.unlocks {
        p.won = u.won.iter().map(|i| TileRef::of(*i)).collect();
    }
    for (i, t) in cy.tiles() {
        if t.warden != balance().warden_max && cy.is_owned(i) {
            p.warden.insert(board::label(i), t.warden);
        }
    }
    for i in &owned {
        if let Some(f) = cy.facility_on(*i) {
            p.build.insert(board::label(*i), f.to_string());
        }
    }
    let squads: Vec<u32> = cy.squads().map(|s| s.id).collect();
    let roster: Vec<u32> = cy.operatives().map(|o| o.id.0).collect();
    p.squads = cy
        .squads()
        .map(|s| SquadSpec {
            anchors: s.anchors.iter().map(|i| TileRef::of(*i)).collect(),
            pending: s.pending.as_ref().map(|who| {
                who.iter()
                    .filter_map(|m| roster.iter().position(|x| *x == m.op))
                    .collect()
            }),
        })
        .collect();
    let mut crew = Vec::new();
    for o in cy.operatives() {
        let pe = o.persona();
        let f = o.fighter();
        let max = crate::mech::medic::max_hp(state, o);
        crew.push(OpSpec {
            class: Some(o.class().to_string()),
            rarity: Some(pe.rarity),
            traits: Some(pe.traits.clone()),
            exp_traits: (!pe.exp_traits.is_empty()).then(|| pe.exp_traits.clone()),
            stats: Stat::all()
                .map(|s| (s.id().to_string(), pe.stats[s.idx()]))
                .collect(),
            counters: pe.counters.clone().into_iter().collect(),
            item: cy.equipment(o).map(str::to_string),
            hp_pct: (f.damage > 0 && !f.down).then(|| ((max - f.damage) * 100 / max).max(1)),
            down: f.down,
            tags: (!f.tags.is_empty()).then(|| {
                f.tags
                    .iter()
                    .map(|(t, n)| (t.id().to_string(), *n))
                    .collect()
            }),
            squad: cy
                .squad_of(o)
                .and_then(|s| squads.iter().position(|x| *x == s)),
            rides: cy
                .host_of(o)
                .and_then(|h| cy.operatives().position(|x| x.id.0 == h)),
            at: cy.cell(o).map(|s| {
                let (row, column) = crate::mech::query::row_column(s);
                CellRef { row, column }
            }),
            guard: cy.guarding(o).map(TileRef::of),
            bench: false,
            locked: pe.locked.then_some(true),
        });
    }
    p.crew = Some(crew);
    p.doctrines = cy.doctrines().map(str::to_string).collect();
    p.items = cy.inventory().map(str::to_string).collect();
    p.armory = cy
        .armory
        .iter()
        .filter(|(_, t)| t.level > 0)
        .map(|(k, t)| (k.clone(), t.level))
        .collect();
    p.resources = match serde_json::to_value(crate::mech::ledger::balance(cy)).unwrap() {
        serde_json::Value::Object(m) => m
            .into_iter()
            .filter_map(|(k, v)| v.as_i64().map(|v| (k, v)))
            .collect(),
        _ => BTreeMap::new(),
    };
    p.threat = Some(crate::mech::pressure::threat(state));
    p.research_offer = !cy.research_offers.is_empty();
    p.codex = state.org.codex.clone();
    d
}
