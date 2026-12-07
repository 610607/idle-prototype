//! 领地：占格、弃格、反击、调裂隙的档位（docs/design-v2-decouple.md 第 8 步，从 `actions` 拆出）。
//! 命令和规章（自动占格、自动反击）都调这里，规章做的和玩家手动做的一模一样。

use crate::data::board;
use crate::data::hooks;
use crate::data::{balance, content};
use crate::kernel::geom::Cell;
use crate::mech::battle;
use crate::mech::battle::report::BattleKind;
use crate::mech::economy;
use crate::mech::roster::garrison;
use crate::mech::state::{Dial, EventKind, GameState, Terrain};
use crate::mech::wiring::ActResult;
use crate::mech::world;
use crate::{t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Claim { tile, garrison } => claim_with(state, *tile, *garrison),
        Command::Counter { tile } => counter(state, *tile),
        Command::Abandon { tile } => abandon(state, *tile),
        Command::SetDial { tile, dial } => set_dial(state, *tile, *dial),
        _ => return None,
    })
}

/// 自动占格订阅什么：下一格的价钱。付得起时再看标签层的前提，有没有一格能自动占（城区、
/// 不是飞地、占了边境不变长）；没有就不用醒。
pub fn auto_claim_wake(state: &GameState) -> crate::mech::wiring::Wake {
    let price = crate::mech::cost::claim_price(state);
    if crate::mech::ledger::covers(&state.cycle, &price)
        && !world::claimable_tiles(state)
            .into_iter()
            .any(|tile| auto_claimable(state, tile).is_some())
    {
        return crate::mech::wiring::Wake::Never;
    }
    crate::mech::wiring::Wake::Covers(vec![price])
}

/// 自动占格排日程：只看下一格的价钱（付得起时才查有没有能占的格，那时不用排日程）。
pub fn auto_claim_schedule(state: &GameState) -> crate::mech::wiring::Wake {
    crate::mech::wiring::Wake::Covers(vec![crate::mech::cost::claim_price(state)])
}

/// 规章“自动占格”（`hooks::RULE_AUTO_CLAIM`，`registry::RULES`）：能占的城区格，占了边境不变长、
/// 不是飞地、付得起，就占。
pub fn auto_claim(state: &mut GameState) {
    for tile in world::claimable_tiles(state) {
        // Claims cost (`mech::cost`): nothing to weigh while the next one is unaffordable.
        if !crate::mech::ledger::covers(&state.cycle, &crate::mech::cost::claim_price(state)) {
            break;
        }
        let Some((before, after)) = auto_claimable(state, tile) else {
            continue;
        };
        if claim(state, tile).is_ok() {
            state.event(
                EventKind::Rule,
                txt!(
                    "event.rule.claimed",
                    rule = crate::l10n::name("rule", hooks::RULE_AUTO_CLAIM),
                    tile = board::mention(tile),
                    before = before,
                    after = after
                ),
                Some(tile),
                None,
                None,
            );
        }
    }
}

/// 自动占格肯占这一格吗：城区、不是飞地（飞地归玩家拿主意）、占了边境不变长。是的话给出占前
/// 占后的边境长度。
fn auto_claimable(state: &GameState, tile: Cell) -> Option<(usize, usize)> {
    if crate::mech::cost::enclave_bp(&state.cycle, tile).is_some() {
        return None;
    }
    if state.cycle.tile(tile).terrain != Terrain::City {
        return None;
    }
    let (before, after) = world::border_after_claim(state, tile);
    (after <= before).then_some((before, after))
}

/// 规章“自动反击”（`hooks::RULE_AUTO_COUNTER`，`registry::RULES`）：告急的格子先在当前局面上预演
/// 一场来潮，打得赢就反击。
pub fn auto_counter(state: &mut GameState) {
    // 经济只在局面变了以后重算：一次反击（不管成没成）会动局面，预演不会。
    let mut calc = None;
    for tile in world::alert_tiles(state) {
        let c = calc.get_or_insert_with(|| economy::calc(state));
        if let Some((r, _)) = crate::mech::field::surge_with(state, c, tile, None, false) {
            if !r.won() {
                continue;
            }
            calc = None;
            if counter(state, tile).is_ok() {
                state.event(
                    EventKind::Rule,
                    txt!(
                        "event.rule.countered",
                        rule = crate::l10n::name("rule", hooks::RULE_AUTO_COUNTER),
                        tile = board::mention(tile)
                    ),
                    Some(tile),
                    None,
                    None,
                );
            }
        }
    }
}

/// Claim `tile`, then station `guard` there.
pub fn claim_with(state: &mut GameState, tile: Cell, guard: Option<u32>) -> ActResult {
    if let Some(op) = guard {
        if state.op(op).is_none() {
            return Err(t!("err.no_op"));
        }
        crate::mech::roster::home(state, op)?;
    }
    claim(state, tile)?;
    match guard {
        Some(op) => garrison(state, op, Some(tile)),
        None => Ok(()),
    }
}

pub fn claim(state: &mut GameState, tile: Cell) -> ActResult {
    let i = tile as usize;
    let t = state
        .cycle
        .tile_opt(tile)
        .ok_or_else(|| t!("err.no_tile"))?;
    if !state.cycle.is_claimable(tile) {
        return Err(t!("err.warden_not_full"));
    }
    let terrain = t.terrain;
    let natives = t.natives;
    let district = state.cycle.district_of(tile);
    let first = !t.ever_owned;
    let deepest_before = crate::mech::pressure::research_level(&state.cycle);
    let price = crate::mech::cost::claim_price_at(state, tile);
    crate::mech::cost::spend_with_shortfall(state, &price)?;
    {
        state.cycle.annex(tile);
        let t = state.cycle.tile_mut(i as Cell);
        t.warden = balance().warden_max;
        t.set_revealed(true);
        t.ever_owned = true;
    }
    crate::mech::zoning::on_claim(state, tile);
    // A building kept through the abandonment comes back; otherwise city tiles are housing.
    if !state.cycle.reopen(tile) {
        if terrain == Terrain::City {
            state.cycle.build(tile, hooks::HOUSING);
        } else {
            state.cycle.raze(tile);
        }
    }
    if let Some(d) = district {
        state.cycle.district_mut(d).population += natives;
    }
    // Retaking an abandoned tile restores it but scores nothing new (docs/game-issues.md 17).
    if first {
        state.cycle.stats.tiles_claimed += 1;
        if terrain == Terrain::Rift {
            state.cycle.stats.rifts_suppressed += 1;
        }
    }
    let label = board::mention(tile);
    let text = match terrain {
        Terrain::Rift => txt!("event.claimed.rift", tile = label),
        Terrain::Special => txt!("event.claimed.special", tile = label),
        _ => txt!("event.claimed.city", tile = label, n = natives),
    };
    state.event(EventKind::Claimed, text, Some(tile), None, None);
    if first {
        let loot = state
            .cycle
            .map
            .as_deref()
            .and_then(|m| content().map(m))
            .map(|m| m.claim_loot.clone())
            .unwrap_or_default();
        if !loot.is_zero() {
            state.gain(&loot);
            let text = loot.args(txt!("event.claim_loot", tile = board::mention(tile)));
            state.event(EventKind::Info, text, Some(tile), None, None);
        }
    }
    world::reveal_frontier(&mut state.cycle);
    check_contiguity(state);
    // A new ring brings its doctrines into the research pool.
    let deepest = crate::mech::pressure::research_level(&state.cycle);
    if deepest > deepest_before {
        let level = state.org.level();
        let n = content()
            .doctrines
            .iter()
            .filter(|d| d.level <= level && d.ring > deepest_before && d.ring <= deepest)
            .count();
        if n > 0 {
            state.event(
                EventKind::Info,
                txt!("event.research.unlocked", ring = deepest, n = n),
                Some(tile),
                None,
                None,
            );
        }
    }
    Ok(())
}

fn check_contiguity(state: &mut GameState) {
    let b = balance();
    for di in 0..state.cycle.district_count() {
        let d = state.cycle.district(di as u16);
        if d.contiguous {
            continue;
        }
        // A district whose tiles a fixed map has not laid down yet (`behind`) is not joined up.
        let joined = {
            let mut tiles = state.cycle.district_tiles(d.id).peekable();
            tiles.peek().is_some() && tiles.all(|t| state.cycle.is_owned(t))
        };
        if joined {
            let name = d.mention();
            let first = !d.ever_contiguous;
            state.cycle.district_mut(di as u16).contiguous = true;
            state.cycle.district_mut(di as u16).ever_contiguous = true;
            if first {
                state.cycle.stats.contiguous_districts += 1;
            }
            let at = state.cycle.district_tiles(di as u16).next();
            state.event(
                EventKind::Contiguous,
                txt!(
                    "event.contiguous",
                    district = name,
                    output = b.contiguity_output_bp / 100,
                    trust = b.contiguity_trust
                ),
                at,
                None,
                None,
            );
        }
    }
}

/// Give up a tile. A facility on it goes back to the depot; homes come back with the tile.
pub fn abandon(state: &mut GameState, tile: Cell) -> ActResult {
    let i = tile as usize;
    let t = state
        .cycle
        .tile_opt(tile)
        .ok_or_else(|| t!("err.no_tile"))?;
    if !state.cycle.is_owned(tile) || t.terrain == Terrain::Hq {
        return Err(t!("err.cannot_abandon"));
    }
    let district = state.cycle.district_of(tile);
    let natives = t.natives;
    for id in state.cycle.roster_ids() {
        if state.cycle.garrison_on(tile) == Some(id) {
            state.cycle.bench(id);
        }
    }
    {
        state.cycle.cede(tile);
        let t = state.cycle.tile_mut(i as Cell);
        t.warden = 0;
    }
    // Buildings are things you keep: a facility goes back to the depot, to be set down
    // elsewhere; plain homes stay with the plot.
    if state.cycle.facility_on(tile).is_some() {
        state.cycle.pack_up(tile);
    } else {
        state.cycle.mothball(tile);
    }
    if let Some(d) = district {
        let dd = state.cycle.district_mut(d);
        let leave = natives.min(dd.population);
        dd.population -= leave;
        dd.contiguous = false;
    }
    state.event(
        EventKind::Info,
        txt!("event.abandoned", tile = board::mention(tile)),
        Some(tile),
        None,
        None,
    );
    Ok(())
}

pub fn counter(state: &mut GameState, tile: Cell) -> ActResult {
    let b = balance();
    state
        .cycle
        .tile_opt(tile)
        .ok_or_else(|| t!("err.no_tile"))?;
    if !state.cycle.is_alert(tile) {
        return Err(t!("err.no_alert"));
    }
    let district = state.cycle.district_of(tile);
    let calc = economy::calc(state);
    let setup = crate::mech::defense::surge_setup(state, &calc, tile, None, BattleKind::Counter)
        .ok_or_else(|| t!("err.no_enemy"))?;
    let report = battle::simulate(&setup.input);
    crate::mech::doctrine::note(state, &report);
    crate::mech::medic::after_battle(state, &report);
    let mut rec = setup.input.clone();
    rec.record = true;
    let rid = state.store_report(|| battle::simulate(&rec));
    if report.won() {
        let clinic = district.is_some_and(|d| {
            state.cycle.district_tiles(d).any(|x| {
                state.cycle.is_owned(x)
                    && state
                        .cycle
                        .facility_on(x)
                        .and_then(|f| content().facility(f))
                        .is_some_and(|f| f.medical)
            })
        });
        let restore = if clinic {
            b.warden_counter_restore_clinic
        } else {
            b.warden_counter_restore
        };
        state.cycle.tile_mut(tile).warden = restore;
        state.cycle.stats.counters_won += 1;
        state.event(
            EventKind::Info,
            txt!(
                "event.counter.won",
                tile = board::mention(tile),
                warden = restore
            ),
            Some(tile),
            None,
            Some(rid),
        );
        Ok(())
    } else {
        state.event(
            EventKind::Info,
            txt!("event.counter.lost", tile = board::mention(tile)),
            Some(tile),
            None,
            Some(rid),
        );
        Err(t!("err.counter_failed"))
    }
}

pub fn set_dial(state: &mut GameState, tile: Cell, dial: Dial) -> ActResult {
    let held = state.cycle.tile_opt(tile).is_some() && state.cycle.is_owned(tile);
    let t = state
        .cycle
        .tile_mut_opt(tile)
        .ok_or_else(|| t!("err.no_tile"))?;
    if !held {
        return Err(t!("err.not_suppressed"));
    }
    let r = t.rift.as_mut().ok_or_else(|| t!("err.not_rift"))?;
    r.dial = dial;
    Ok(())
}
