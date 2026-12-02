//! 条令 (doctrines, the design's 知识库零件). Intel pays for a research draw of three; the player
//! keeps one. Held doctrines join every ally in route and defence battles, so a cycle builds up a
//! set of rule changes that multiply once they close a loop through the reaction table. Reactions
//! that go off light up the codex; a few doctrines can be filed in the 知识库 to start every cycle.

use crate::data::{balance, content, DoctrineDef, OrgPerks, Res, ResRole};
use crate::mech::attrs;
use crate::mech::report::{BattleInput, BattleReport};
use crate::mech::state::*;
use crate::mech::wiring::ActResult;
use crate::{l10n, t, txt};

/// 这个系统的玩家命令（登记在 `registry::COMMANDS`）：不是它的命令就返回 None，不碰局面。
pub fn command(
    state: &mut crate::mech::state::GameState,
    cmd: &crate::mech::intent::Command,
) -> Option<crate::mech::wiring::ActResult> {
    use crate::mech::intent::Command;
    Some(match cmd {
        Command::Research => research(state),
        Command::Reroll => reroll(state),
        Command::PickDoctrine { doctrine } => pick(state, doctrine),
        Command::Archive { doctrine, on } => archive(state, doctrine, *on),
        _ => return None,
    })
}

/// 规章“研究队列”（`hooks::RULE_AUTO_RESEARCH`，`registry::RULES`）：抽卡的钱一够就抽，三张等玩家
/// 挑。规章有没有解锁在登记表那一行查。
pub fn auto_research(state: &mut GameState) {
    if !state.cycle.research_offers.is_empty() {
        return;
    }
    let cost = research_cost(state);
    if research(state).is_ok() {
        state.event(
            EventKind::Rule,
            txt!(
                "event.rule.researched",
                rule = l10n::name("rule", crate::data::hooks::RULE_AUTO_RESEARCH),
                cost = cost
            ),
            None,
            None,
            None,
        );
    }
}

/// The doctrine every first draw of a cycle offers while it is not held: the hub the rest wire into.
pub fn hub() -> &'static str {
    &crate::data::start::start().hub_doctrine
}

pub fn research_cost(state: &GameState) -> i64 {
    let b = balance();
    b.research_base + b.research_step * state.cycle.research_count as i64
}

pub fn archive_slots(state: &GameState) -> usize {
    let level = state.org.level();
    let b = balance();
    b.archive_slots + OrgPerks::count(&b.org_perks.archive, level)
}

/// Doctrines that can still be drawn this cycle.
pub fn pool(state: &GameState) -> Vec<&'static DoctrineDef> {
    let level = state.org.level();
    let cy = &state.cycle;
    let ring = crate::mech::pressure::research_level(cy);
    content()
        .doctrines
        .iter()
        .filter(|d| d.level <= level && d.ring <= ring)
        .filter(|d| !cy.holds_doctrine(&d.id) && !cy.research_offers.contains(&d.id))
        .collect()
}

/// The next ring that adds doctrines to this cycle's pool, and how many (at the current
/// organisation level).
pub fn next_unlock(state: &GameState) -> Option<(i32, usize)> {
    let level = state.org.level();
    let ring = crate::mech::pressure::research_level(&state.cycle);
    let c = content();
    let next = c
        .doctrines
        .iter()
        .filter(|d| d.level <= level && d.ring > ring)
        .map(|d| d.ring)
        .min()?;
    let n = c
        .doctrines
        .iter()
        .filter(|d| d.level <= level && d.ring == next)
        .count();
    Some((next, n))
}

pub fn research(state: &mut GameState) -> ActResult {
    if state.cycle.phase != Phase::Active {
        return Err(t!("err.cycle_not_active"));
    }
    if !state.cycle.research_offers.is_empty() {
        return Err(t!("err.research_pick_first"));
    }
    let cost = research_cost(state);
    let research = Res::with(ResRole::Research);
    if state.cycle.resources[research] < cost {
        return Err(t!("err.intel_short", cost = cost));
    }
    if pool(state).is_empty() {
        return Err(t!("err.research_exhausted"));
    }
    state.cycle.resources[research] -= cost;
    state.cycle.research_count += 1;
    state.cycle.research_offers = draw(state, true);
    Ok(())
}

/// Scrap for the next 换一批 this cycle.
pub fn reroll_cost(state: &GameState) -> i64 {
    let b = balance();
    b.reroll_base + b.reroll_step * state.cycle.rerolls as i64
}

/// Can the offers be redrawn now (`reroll`, and the research view's button): there are offers,
/// the pool still has doctrines, and the currency covers the cost.
pub fn can_reroll(state: &GameState) -> ActResult {
    if state.cycle.research_offers.is_empty() {
        return Err(t!("err.research_first"));
    }
    if pool(state).is_empty() {
        return Err(t!("err.reroll_exhausted"));
    }
    let cost = reroll_cost(state);
    if state.cycle.resources[Res::with(ResRole::Currency)] < cost {
        return Err(t!("err.scrap_short", cost = cost));
    }
    Ok(())
}

/// Swap the pending three for three others (scrap; the price rises each time this cycle).
pub fn reroll(state: &mut GameState) -> ActResult {
    can_reroll(state)?;
    let cost = reroll_cost(state);
    let currency = Res::with(ResRole::Currency);
    state.cycle.resources[currency] -= cost;
    state.cycle.rerolls += 1;
    state.cycle.research_offers = draw(state, false);
    Ok(())
}

/// Up to three distinct doctrines from the pool (which leaves out the pending offers), weighted by
/// rarity; `hub_first` puts the reaction doctrine in while it is not held.
fn draw(state: &mut GameState, hub_first: bool) -> Vec<String> {
    let mut pool: Vec<&DoctrineDef> = pool(state);
    let mut offers = Vec::new();
    // A fixed map's first draw is written on the map.
    let fixed = state
        .cycle
        .map
        .as_deref()
        .and_then(|m| content().map(m))
        .map(|m| &m.first_draw)
        .filter(|f| hub_first && state.cycle.research_count == 1 && !f.is_empty());
    if let Some(f) = fixed {
        return f
            .iter()
            .filter(|id| !state.cycle.holds_doctrine(id))
            .cloned()
            .collect();
    }
    if hub_first {
        if let Some(i) = pool.iter().position(|d| d.id == hub()) {
            offers.push(pool.remove(i).id.clone());
        }
    }
    while offers.len() < 3 && !pool.is_empty() {
        let weights: Vec<i32> = pool
            .iter()
            .map(|d| [0, 60, 30, 12][d.rarity.clamp(0, 3) as usize])
            .collect();
        let Some(i) = state.rng.pick_weighted(&weights) else {
            break;
        };
        offers.push(pool.remove(i).id.clone());
    }
    offers
}

pub fn pick(state: &mut GameState, id: &str) -> ActResult {
    if !state.cycle.research_offers.iter().any(|x| x == id) {
        return Err(t!("err.not_offered"));
    }
    let d = content()
        .doctrine(id)
        .ok_or_else(|| t!("err.no_doctrine"))?;
    state.cycle.research_offers.clear();
    state.cycle.hold_doctrine(id);
    let first = !state.org.known_doctrines.iter().any(|x| x == id);
    if first {
        state.org.known_doctrines.push(id.to_string());
    }
    state.event(
        EventKind::Info,
        txt!(
            if first {
                "event.research.new"
            } else {
                "event.research.done"
            },
            name = l10n::name("doctrine", &d.id)
        ),
        None,
        None,
        None,
    );
    Ok(())
}

/// Pick a doctrine from the 知识库 (every doctrine ever researched) to bring into the next cycles,
/// or drop it. Limited slots; can be changed any time, including while choosing the next map.
pub fn archive(state: &mut GameState, id: &str, on: bool) -> ActResult {
    if on {
        if state.org.archive.iter().any(|x| x == id) {
            return Ok(());
        }
        if !state.org.known_doctrines.iter().any(|x| x == id) {
            return Err(t!("err.doctrine_unknown"));
        }
        let slots = archive_slots(state);
        if state.org.archive.len() >= slots {
            return Err(t!("err.archive_slots", n = slots));
        }
        state.org.archive.push(id.to_string());
    } else {
        let pos = state
            .org
            .archive
            .iter()
            .position(|x| x == id)
            .ok_or_else(|| t!("err.not_archived"))?;
        state.org.archive.remove(pos);
    }
    Ok(())
}

/// Hand the held doctrines to every ally in a battle. Stat doctrines change the numbers directly;
/// the rest ride along as effects (rule changes are side-wide and fire once per side).
pub fn apply<S: AsRef<str>>(held: impl IntoIterator<Item = S>, input: &mut BattleInput) {
    let c = content();
    for id in held {
        let id = id.as_ref();
        let Some(d) = c.doctrine(id) else {
            continue;
        };
        for u in input.allies.iter_mut().filter(|u| !u.support()) {
            for e in &d.effects {
                match attrs::Mod::of_effect(e) {
                    Some(m) => attrs::put(u, [m]),
                    None => u
                        .effects
                        .push((crate::mech::report::Source::doctrine(id), e.clone())),
                }
            }
        }
    }
}

/// Record the reactions a resolved battle set off; the first time one ever goes off it is
/// announced and lights up its codex entry.
pub fn note(state: &mut GameState, report: &BattleReport) {
    note_reactions(state, &report.reactions);
}

/// `note` for a list of reactions and counts (a route's fight, filed when it is fought:
/// `routes::file_found`).
pub fn note_reactions(state: &mut GameState, reactions: &[(String, u32)]) {
    if state.tide_log.is_some() || reactions.is_empty() {
        return;
    }
    for (id, n) in reactions {
        *state.cycle.reactions.entry(id.clone()).or_insert(0) += n;
        let e = state.org.codex.entry(id.clone()).or_insert(0);
        let first = *e == 0;
        *e += n;
        if first {
            state.event(
                EventKind::Info,
                txt!("event.codex_lit", name = l10n::name("reaction", id)),
                None,
                None,
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::sentence::{Sentence, Switch};
    use crate::mech::sim::{choose_map, collapse, new_game};

    fn started(seed: u64) -> GameState {
        let mut s = new_game(seed, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        choose_map(&mut s, 0).unwrap();
        s
    }

    #[test]
    fn research_draws_three_and_offers_the_hub_first() {
        let mut s = started(3);
        assert!(research(&mut s).is_err(), "no intel at the start");
        s.cycle.resources[crate::data::Res::get("intel")] = 100;
        research(&mut s).unwrap();
        let offers = s.cycle.research_offers.clone();
        assert_eq!(offers.len(), 3);
        assert_eq!(offers[0], hub());
        let mut d = offers.clone();
        d.sort();
        d.dedup();
        assert_eq!(d.len(), 3, "offers are distinct");
        assert_eq!(
            s.cycle.resources[crate::data::Res::get("intel")],
            100 - balance().research_base
        );
        assert!(research(&mut s).is_err(), "pick before drawing again");
        assert!(pick(&mut s, "nope").is_err());
        pick(&mut s, &offers[1]).unwrap();
        assert_eq!(s.cycle.held_doctrines(), vec![offers[1].clone()]);
        assert!(s.cycle.research_offers.is_empty());
        assert_eq!(
            research_cost(&s),
            balance().research_base + balance().research_step
        );
        // The hub keeps coming back until it is held, and held ones never come back.
        research(&mut s).unwrap();
        assert_eq!(s.cycle.research_offers[0], hub());
        assert!(!s.cycle.research_offers.contains(&offers[1]));
    }

    #[test]
    fn reroll_swaps_the_offers_for_scrap() {
        let mut s = started(11);
        s.cycle.resources[crate::data::Res::get("intel")] = 100;
        s.cycle.resources[crate::data::Res::get("scrap")] = 1000;
        assert!(reroll(&mut s).is_err(), "nothing to reroll yet");
        research(&mut s).unwrap();
        let before = s.cycle.research_offers.clone();
        reroll(&mut s).unwrap();
        assert_eq!(
            s.cycle.resources[crate::data::Res::get("scrap")],
            1000 - balance().reroll_base
        );
        assert_eq!(s.cycle.research_offers.len(), 3);
        assert!(s.cycle.research_offers.iter().all(|o| !before.contains(o)));
        assert_eq!(
            reroll_cost(&s),
            balance().reroll_base + balance().reroll_step
        );
        assert_eq!(s.cycle.research_count, 1, "a reroll is not a new draw");
    }

    #[test]
    fn held_doctrines_join_route_and_defence_battles() {
        let mut s = started(5);
        s.cycle.set_doctrines(["react", "plating"]);
        let specs: Vec<_> = s
            .cycle
            .operatives()
            .map(|o| crate::mech::operative::spec(o, s.cycle.equipment(o)))
            .collect();
        let tile = crate::data::board::neighbors(crate::data::board::hq())
            .find(|n| !s.cycle.is_owned(*n))
            .unwrap();
        let input = crate::mech::routes::route_battle(&s, &specs, tile, false);
        for (u, base) in input.allies.iter().zip(&specs) {
            assert_eq!(u.max_hp, base.max_hp + 12);
            assert_eq!(u.def, base.def + 3);
            assert!(u.effects.iter().any(|(src, e)| *src
                == crate::mech::report::Source::doctrine("react")
                && *e == Sentence::rule(Switch::Afterglow)));
        }
    }

    #[test]
    fn bulwark_puts_a_shield_on_everyone_as_they_enter() {
        // 「壁垒」：开战时每人带最大生命一定比例的护盾（曾经写成挂护盾“层数”，什么也没挂上）。
        let shields = |held: &[&str]| {
            let mut s = started(5);
            s.cycle.set_doctrines(held.iter().copied());
            let specs: Vec<_> = s
                .cycle
                .operatives()
                .map(|o| crate::mech::operative::spec(o, s.cycle.equipment(o)))
                .collect();
            let tile = crate::data::board::neighbors(crate::data::board::hq())
                .find(|n| !s.cycle.is_owned(*n))
                .unwrap();
            let report = crate::mech::battle::simulate(&crate::mech::routes::route_battle(
                &s, &specs, tile, true,
            ));
            let first = &report
                .log
                .first()
                .expect("a recorded battle has a log")
                .snap;
            first
                .iter()
                .filter(|u| u.side == crate::mech::report::Side::Ally && !u.support)
                .map(|u| (u.shield, u.max_hp))
                .collect::<Vec<_>>()
        };
        let bp = content()
            .doctrine("bulwark")
            .unwrap()
            .effects
            .iter()
            .flat_map(|e| &e.then)
            .find_map(|o| match o {
                crate::data::verb::Outcome::Add { bp, .. } => Some(*bp),
                _ => None,
            })
            .unwrap();
        assert!(bp > 0);
        let without = shields(&[]);
        let with = shields(&["bulwark"]);
        assert!(!with.is_empty());
        assert!(without.iter().all(|(sh, _)| *sh == 0));
        for (sh, max_hp) in with {
            assert_eq!(sh, (max_hp as i64 * bp as i64 / 10_000) as i32);
            assert!(sh > 0);
        }
    }

    #[test]
    fn reactions_light_up_the_codex_once() {
        let mut s = started(5);
        let mut report = crate::mech::battle::simulate(&crate::mech::routes::route_battle(
            &s,
            &[],
            crate::data::board::neighbors(crate::data::board::hq())
                .next()
                .unwrap(),
            false,
        ));
        report.reactions = vec![("short_circuit".into(), 2)];
        let events = s.events.len();
        note(&mut s, &report);
        note(&mut s, &report);
        assert_eq!(s.org.codex["short_circuit"], 4);
        assert_eq!(s.cycle.reactions["short_circuit"], 4);
        assert_eq!(s.events.len(), events + 1, "announced the first time only");
    }

    #[test]
    fn archived_doctrines_start_the_next_cycle_held() {
        let mut s = started(9);
        s.cycle.set_doctrines(["react", "etch"]);
        s.org.known_doctrines = s.cycle.held_doctrines();
        archive(&mut s, "react", true).unwrap();
        assert!(
            archive(&mut s, "etch", true).is_err(),
            "one slot at level 1"
        );
        assert!(archive(&mut s, "burst", true).is_err(), "never researched");
        collapse(&mut s).unwrap();
        // The pick can change while choosing the next map.
        archive(&mut s, "react", false).unwrap();
        archive(&mut s, "etch", true).unwrap();
        choose_map(&mut s, 0).unwrap();
        assert_eq!(s.cycle.held_doctrines(), vec!["etch".to_string()]);
        assert_eq!(s.cycle.research_count, 0);
    }
}
