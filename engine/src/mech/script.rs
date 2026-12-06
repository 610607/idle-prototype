//! 固定地图的编排（`maps.json` 里每张地图的 `script`，docs/unlocks.md“编排好的赠送和提示”）：
//! 一串条目，每条一个条件（条件式，`data::condition`，和解锁一样），满足时送一次东西（资源、一座配好人手的建筑、
//! 居民、一名候选人、解锁），或者说一句提示，或者两样都有。哪些条目送过了存在存档里
//! （`Cycle::script`），每条只送一次。随机地图没有这块状态，这里的函数直接返回。
//!
//! 提示不挡操作：只是一行字，局面数据里给出“现在的提示”，同时记进事件日志。

use crate::data::maps::{hint_key, MapDef, ScriptEntry};
use crate::data::{condition::Condition, content};
use crate::mech::operative::{self, Origin};
use crate::mech::state::{EventKind, GameState, PlannedTide, Script};
use crate::txt;

/// The script state a cycle on `map` starts with (none when the map has no script).
pub fn start(map: &MapDef) -> Option<Script> {
    (!map.script.is_empty() || map.ending.is_some()).then(Script::default)
}

fn map_of(state: &GameState) -> Option<&'static MapDef> {
    content().map(state.cycle.map.as_deref()?)
}

/// The fixed map's goal tiles: those its script and ending wait to see won (the tutorial's gate,
/// the nest), in script order then the ending's. None on a random map.
pub fn goal_tiles(state: &GameState) -> Vec<u16> {
    use crate::data::condition::{Qty, Reading};
    let Some(m) = map_of(state) else {
        return vec![];
    };
    m.script
        .iter()
        .map(|x| &x.when)
        .chain(m.ending.as_ref().map(|x| &x.when))
        .flat_map(|c| c.walk())
        .filter_map(|c| match c {
            Condition::Read(Reading {
                q: Qty::Won,
                tile: Some(t),
                ..
            }) => Some(*t),
            _ => None,
        })
        .collect()
}

fn met(state: &GameState, c: &Condition) -> bool {
    crate::mech::measure::holds(state, c)
}

/// 时钟：每一刻处理完以后走一遍编排（`registry::BEATS`）。
pub const REFRESH: crate::mech::wiring::Beat =
    crate::mech::wiring::Beat::each_instant("script", |s, _, _| refresh(s));

/// [`refresh`] after an accepted command (`registry::AFTER_COMMAND`).
pub fn refresh_after(state: &mut GameState, _cmd: &crate::mech::intent::Command) {
    refresh(state);
}

/// Fire every entry whose condition holds, in order, until nothing more fires (a gift can make a
/// later condition true). Called after each accepted command and each instant of the timeline.
pub fn refresh(state: &mut GameState) {
    if state.cycle.script.is_none() {
        return;
    }
    let Some(map) = map_of(state) else { return };
    // Every pass fires at least one entry or stops, so this ends.
    for _ in 0..=map.script.len() {
        let fired = &state.cycle.script.as_ref().unwrap().fired;
        let next = map.script.iter().find(|e| {
            !fired.contains(&e.id)
                && e.after.as_ref().is_none_or(|a| fired.contains(a))
                && met(state, &e.when)
        });
        let Some(e) = next else { break };
        fire(state, map, e);
        // What it gave may open unlocks (a clinic opens healing).
        crate::mech::unlocks::refresh(state);
    }
    end(state, map);
}

/// The map's ending: once its condition holds, the chapter is over (said once) and the
/// organisation keeps the record for good.
fn end(state: &mut GameState, map: &MapDef) {
    let Some(end) = &map.ending else { return };
    if state.cycle.script.as_ref().unwrap().ended.is_some() || !met(state, &end.when) {
        return;
    }
    let now = state.time;
    state.cycle.script.as_mut().unwrap().ended = Some(now);
    state.event(
        EventKind::Hint,
        crate::l10n::Text::new(&format!("event.ending.{}", map.id)),
        None,
        None,
        None,
    );
    if state.org.records.insert(end.record.clone()) {
        state.event(
            EventKind::Unlock,
            txt!(
                "event.record",
                did = crate::l10n::Text::new(&format!("record.{}.did", end.record)),
                got = crate::l10n::Text::new(&format!("record.{}.got", end.record))
            ),
            None,
            None,
            None,
        );
    }
}

/// When this cycle's fixed map reached its ending (none: not yet, or no such map).
pub fn ended(state: &GameState) -> Option<i64> {
    state.cycle.script.as_ref()?.ended
}

fn fire(state: &mut GameState, map: &MapDef, e: &ScriptEntry) {
    let g = &e.give;
    state.gain(&g.resources);
    if let (Some(t), Some(f)) = (g.tile, &g.facility) {
        state.cycle.build(t, f);
        state.cycle.tile_mut(t).staff = g.staff;
    }
    if g.residents > 0 {
        if let Some(d) = g.tile.and_then(|t| state.cycle.district_of(t)) {
            state.cycle.district_mut(d).population += g.residents;
        }
    }
    if g.trust != 0 {
        if let Some(d) = g.tile.and_then(|t| state.cycle.district_of(t)) {
            let dd = state.cycle.district_mut(d);
            dd.trust = (dd.trust + g.trust).clamp(0, 100);
        }
    }
    if let Some(c) = &g.candidate {
        let id = state.alloc_id();
        let origin = Origin {
            label: txt!("origin.walk_in"),
            district: None,
            profession: None,
            flavor_trait: None,
            policy_trait: None,
            rarity_bonus_bp: 0,
            min_rarity: 0,
            lock_trait: None,
        };
        let mut op = operative::generate(&mut state.rng, id, &c.class, &origin);
        // Like the starting crew: no rare walk-ins, so the map plays the same on every seed.
        op.persona_mut().rarity = op.persona().rarity.min(1);
        if map.steady_crew {
            operative::steady(&mut op);
        }
        let cid = crate::mech::economy::push_candidate(state, op, origin.label);
        if let Some(cd) = state.cycle.candidates.iter_mut().find(|x| x.id == cid) {
            cd.free = c.free;
            cd.joins = c.joins;
        }
    }
    for u in &g.unlock {
        crate::mech::unlocks::grant(state, u);
    }
    if let Some(d) = &g.doctrine {
        if !state.cycle.holds_doctrine(d) {
            state.cycle.hold_doctrine(d);
        }
    }
    if let Some(x) = &g.item {
        state.cycle.stash(x);
    }
    let draw: Vec<String> = g
        .draw
        .iter()
        .filter(|d| !state.cycle.holds_doctrine(d))
        .cloned()
        .collect();
    if !draw.is_empty() {
        state.cycle.research_offers = draw;
    }
    if let Some(f) = &g.depot {
        state.cycle.into_depot(f);
    }
    if let Some(x) = g.threat_reads_stock {
        state.cycle.threat_reads_stock = Some(x);
    }
    if let Some(c) = &g.costs {
        state.cycle.costs = Some(c.clone());
    }
    // The part of the map that waited behind this entry.
    crate::mech::mapgen::open(&mut state.cycle, map, &e.id);
    let now = state.time;
    let s = state.cycle.script.as_mut().unwrap();
    if let Some(td) = &g.tide {
        s.tides.push(PlannedTide {
            tile: td.tile,
            at: now + td.secs,
            every: td.secs,
        });
    }
    s.fired.push(e.id.clone());
    s.fired_at.push(now);
    if e.hint {
        s.hint = Some(e.id.clone());
        s.hint_at = now;
        let key = hint_key(e.text_map(&map.id), &e.id);
        state.event(
            EventKind::Hint,
            crate::l10n::Text::new(&key),
            g.tile,
            None,
            None,
        );
    }
}

/// Fire every entry up to and including `id` that has not fired yet, in order, whatever their
/// conditions (a debug scene, `mech::scene`): what each gives is given, its hint said. Returns
/// false when the map has no such entry.
pub fn fire_through(state: &mut GameState, id: &str) -> bool {
    fire_through_with(state, id, |_| {})
}

/// [`fire_through`], with `before` run ahead of every entry that fires (a scene claims the ground
/// a chapter opened before the next entry gives a building on it).
pub fn fire_through_with(
    state: &mut GameState,
    id: &str,
    mut before: impl FnMut(&mut GameState),
) -> bool {
    let Some(map) = map_of(state) else {
        return false;
    };
    let Some(last) = map.script.iter().position(|e| e.id == id) else {
        return false;
    };
    if state.cycle.script.is_none() {
        state.cycle.script = Some(Script::default());
    }
    for e in &map.script[..=last] {
        if !fired(state, &e.id) {
            before(state);
            fire(state, map, e);
        }
    }
    before(state);
    crate::mech::unlocks::refresh(state);
    true
}

/// 编排的当前目标（`ScriptEntry::goal`）：还没送过、`after` 已经送过的带目标块的条目里，表上
/// 最靠前的那个。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    /// 条目 id。
    pub entry: String,
    /// 文字 key（`map.<地图>.goal.<条目>`）。
    pub key: String,
    /// 卡住时在地图上指的格子。
    pub tile: Option<u16>,
    /// 它从什么时候开着：它的 `after` 和表上排在它前面的目标里最晚送出的那一刻，都没有就是
    /// 这一轮开始的时刻。只看送出的时刻，所以分段推进、存档往返都算出同一个数。
    pub since: i64,
    /// 开着超过卡住的时长（条目的 `stall_secs`，或 `balance.json` 的 `goal_stall_secs`）。
    pub stalled: bool,
}

/// The current goal of a fixed map's script (none on a random map, once the map has ended, or when
/// no goal is open).
pub fn goal(state: &GameState) -> Option<Goal> {
    let s = state.cycle.script.as_ref()?;
    if s.ended.is_some() {
        return None;
    }
    let map = map_of(state)?;
    let at = |id: &str| {
        s.fired
            .iter()
            .position(|x| x == id)
            .map(|k| s.fired_at.get(k).copied().unwrap_or(state.cycle.started_at))
    };
    let mut since = state.cycle.started_at;
    for e in &map.script {
        let Some(g) = &e.goal else { continue };
        if let Some(t) = at(&e.id) {
            // An earlier goal done: the next one opens when it was done.
            since = since.max(t);
            continue;
        }
        let Some(open) = (match &e.after {
            None => Some(since),
            Some(a) => at(a).map(|t| since.max(t)),
        }) else {
            continue;
        };
        let stall = g
            .stall_secs
            .unwrap_or_else(|| crate::data::balance().goal_stall_secs);
        return Some(Goal {
            entry: e.id.clone(),
            key: crate::data::maps::goal_key(e.text_map(&map.id), &e.id),
            tile: g.tile,
            since: open,
            stalled: state.time - open >= stall,
        });
    }
    None
}

/// The hint shown now: its text key and when it fired.
pub fn current_hint(state: &GameState) -> Option<(String, i64)> {
    let s = state.cycle.script.as_ref()?;
    let map = map_of(state)?;
    let id = s.hint.as_ref()?;
    let of = map
        .script
        .iter()
        .find(|e| &e.id == id)
        .map_or(map.id.as_str(), |e| e.text_map(&map.id));
    Some((hint_key(of, id), s.hint_at))
}

/// The next moment strictly after `t` a scripted 来潮 is due (`Gift::tide`).
pub fn next_tide_after(cy: &crate::mech::state::Cycle, t: i64) -> Option<i64> {
    cy.script
        .as_ref()?
        .tides
        .iter()
        .map(|x| x.at)
        .filter(|at| *at > t)
        .min()
}

/// 离线暂停时保留每场编排来潮离触发还有多久。
pub fn pause_tides(state: &mut GameState, gap: i64) {
    if let Some(script) = &mut state.cycle.script {
        for tide in &mut script.tides {
            tide.at += gap;
        }
    }
}

/// Scripted 来潮 due at `t` come in (tile order, after the map's own): each is fought like any
/// surge on its tile; one held is done, one not held comes again `every` seconds later.
pub fn tides(state: &mut GameState, calc: &crate::mech::economy::EconCalc, t: i64) {
    let Some(s) = state.cycle.script.as_ref() else {
        return;
    };
    let mut due: Vec<u16> = s
        .tides
        .iter()
        .filter(|x| x.at == t)
        .map(|x| x.tile)
        .collect();
    if due.is_empty() {
        return;
    }
    due.sort_unstable();
    due.dedup();
    for tile in due {
        // A scripted tide teaches; it never knocks a tile into alert (a fixed map may not have
        // counter-attacks open yet): a tile too low to take one loss is topped up first.
        let loss = crate::data::balance().warden_surge_loss;
        if state.cycle.is_owned(tile) && state.cycle.tile(tile).warden <= loss {
            state.cycle.tile_mut(tile).warden = loss + 1;
        }
        // A tile that is not ours (given up since) takes no tide: it comes again later.
        let held = state.cycle.is_owned(tile) && {
            let held_before = state.cycle.stats.surges_held;
            crate::mech::defense::resolve_surge(state, calc, tile);
            state.cycle.stats.surges_held > held_before
        };
        let s = state.cycle.script.as_mut().unwrap();
        if held {
            s.tides.retain(|x| !(x.tile == tile && x.at == t));
        } else {
            for x in s.tides.iter_mut().filter(|x| x.tile == tile && x.at == t) {
                x.at += x.every.max(1);
            }
        }
    }
}

/// Whether a scripted entry has fired.
pub fn fired(state: &GameState, id: &str) -> bool {
    state
        .cycle
        .script
        .as_ref()
        .is_some_and(|s| s.fired.iter().any(|x| x == id))
}
