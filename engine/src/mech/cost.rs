//! 越买越贵（阶段 3 S6，docs/balance-model.md“占格和建筑的价格”）：这一轮第 n 次占格（从 0
//! 数）花 `claim_base × claim_mult^n`；同一种建筑的第 n 座（自己地上已有 n 座）花它的基价 ×
//! `build_mult^n`。住房不要钱。飞地（四邻没有自己的地的那一格）另乘
//! `1 + enclave_hq × 到总部的步数 + enclave_gap × (到最近自己的地的步数 − 1)`；挨着已有的地
//! （主城或飞地）再占就是平价。倍数是万分比，整数算：每乘一次向上取整到万分之一，最后向上取整。
//! 数在 `balance.json` 的 `costs`，固定地图可以在 `maps.json` 里整组换掉。

#[cfg(test)]
use crate::data::balance;
use crate::data::board;
use crate::data::maps::Costs;
use crate::data::{content, Resources};
use crate::mech::state::{Cycle, GameState};
use crate::mech::wiring::ActResult;
use crate::t;

/// The cost numbers of this cycle: the fixed map's own, or `balance.json`'s.
pub fn of(cy: &Cycle) -> Costs {
    #[cfg(test)]
    if let Some(c) = tests::OVERRIDE.with(|o| o.borrow().clone()) {
        return c;
    }
    cy.map_costs()
}

/// Prices stop growing here (a price nobody can pay; keeps the integer math in range).
const CAP: i64 = 1_000_000_000;

/// `v × (mult_bp / 10000)^n`, rounded up (see the module comment).
pub fn grow(v: i64, mult_bp: i64, n: u32) -> i64 {
    if v <= 0 {
        return 0;
    }
    let mut x = v as i128 * 10_000;
    for _ in 0..n {
        x = (x * mult_bp as i128 + 9_999) / 10_000;
        if x >= CAP as i128 * 10_000 {
            return CAP;
        }
    }
    ((x + 9_999) / 10_000) as i64
}

/// Every resource of `base` grown `n` times.
pub fn grow_all(base: &Resources, mult_bp: i64, n: u32) -> Resources {
    base.map(|v| grow(v, mult_bp, n))
}

/// What the next claim costs: tiles claimed this cycle so far count (retaking an abandoned tile
/// does not raise it, as it does not count again).
pub fn claim_price(state: &GameState) -> Resources {
    let c = of(&state.cycle);
    let n = state.cycle.stats.tiles_claimed.max(0) as u32;
    let price = grow_all(&c.claim_base, c.claim_mult_bp, n);
    // 按进度（#197）：已占最深的环越深，每一格越贵。
    match by_index(
        &c.claim_ring_bp,
        crate::mech::pressure::deepest_owned(&state.cycle),
    ) {
        Some(bp) => grow_all(&price, bp, 1),
        None => price,
    }
}

/// `table[i]` (the last entry past the end; `None` for an empty table): the per-ring and per-level
/// multipliers of #197 (`claim_ring_bp`, `loot_level_bp`, `output_level_bp`, `storage_ring_bp`).
pub fn by_index(table: &[i64], i: i32) -> Option<i64> {
    table
        .get((i.max(0) as usize).min(table.len().checked_sub(1)?))
        .copied()
}

/// The HQ of this cycle's board: the fixed map's, or the centre.
pub fn hq(cy: &Cycle) -> u16 {
    cy.map
        .as_deref()
        .and_then(|m| content().map(m))
        .and_then(|m| m.hq())
        .unwrap_or(board::hq())
}

/// 飞地: the surcharge (basis points on top of the price) of claiming `tile` when no ground of
/// ours is next to it; `None` when it joins ground we hold (or we hold nothing yet).
pub fn enclave_bp(cy: &Cycle, tile: u16) -> Option<i64> {
    if board::neighbors(tile).any(|n| cy.is_owned(n)) {
        return None;
    }
    let gap = (0..cy.tile_count() as u16)
        .filter(|i| cy.is_owned(*i))
        .map(|i| board::manhattan(i, tile) as i64)
        .min()?;
    let c = of(cy);
    let far = board::manhattan(hq(cy), tile) as i64;
    Some(c.enclave_hq_bp * far + c.enclave_gap_bp * (gap - 1).max(0))
}

/// What claiming `tile` costs now: [`claim_price`], with the 飞地 surcharge when it applies.
pub fn claim_price_at(state: &GameState, tile: u16) -> Resources {
    let base = claim_price(state);
    match enclave_bp(&state.cycle, tile) {
        Some(bp) => grow_all(&base, 10_000 + bp, 1),
        None => base,
    }
}

/// How many of this facility stand on owned tiles.
pub fn built(cy: &Cycle, facility: &str) -> u32 {
    cy.tiles()
        .filter(|(i, _)| cy.is_owned(*i) && cy.facility_on(*i) == Some(facility))
        .count() as u32
}

/// What the next building of this facility costs (`None`: no such facility).
pub fn build_price(state: &GameState, facility: &str) -> Option<Resources> {
    let f = content().facility(facility)?;
    let c = of(&state.cycle);
    Some(grow_all(
        &f.cost,
        c.build_mult_bp,
        built(&state.cycle, facility),
    ))
}

/// Pay `cost` out of the cycle's resources, or refuse when they do not cover it.
pub fn spend(state: &mut GameState, cost: &Resources) -> ActResult {
    if !crate::mech::ledger::try_debit(state, cost) {
        return Err(t!("err.not_enough_materials"));
    }
    Ok(())
}

/// Missing amounts for each resource, in file order.
fn shortfall(have: &Resources, cost: &Resources) -> Resources {
    let mut missing = Resources::default();
    for (r, n) in cost.iter() {
        if have[r] < n {
            missing[r] = n - have[r];
        }
    }
    missing
}

pub fn shortfall_reason(have: &Resources, cost: &Resources) -> Option<String> {
    describe_shortfall(&shortfall(have, cost))
}

fn describe_shortfall(shortfall: &Resources) -> Option<String> {
    let missing: Vec<_> = shortfall
        .nonzero()
        .map(|(r, n)| t!("err.shortfall_item", name = r.said(), n = n))
        .collect();
    (!missing.is_empty()).then(|| {
        t!(
            "err.shortfall",
            list = missing.join(&t!("err.shortfall_sep"))
        )
    })
}

/// Pay for a tile action, listing every missing resource if payment is refused.
pub fn spend_with_shortfall(state: &mut GameState, cost: &Resources) -> ActResult {
    let missing = shortfall(crate::mech::ledger::balance(&state.cycle), cost);
    if let Some(reason) = describe_shortfall(&missing) {
        state.command_shortfall = Some(missing);
        return Err(reason);
    }
    let paid = crate::mech::ledger::try_debit(state, cost);
    debug_assert!(paid, "no shortfall, so it covers");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::hooks;
    use crate::mech::sim;
    use crate::mech::state::Terrain;
    use crate::mech::{commands::apply, intent::Command};

    thread_local! {
        /// Cost numbers in place of the map's and `balance.json`'s, for this test thread.
        pub(super) static OVERRIDE: std::cell::RefCell<Option<Costs>> =
            const { std::cell::RefCell::new(None) };
    }

    /// A random map (the whole board to claim on) priced the way S6 set the tutorial: random maps are
    /// free for now (`balance.json`), the growing prices are the tutorial's (`maps.json`).
    fn started() -> GameState {
        // The numbers S6 was written with (the tutorial itself is tuned in `maps.json`).
        let tutorial = Some(Costs {
            claim_base: Resources::of(crate::data::Res::get("scrap"), 10),
            claim_mult_bp: 13_500,
            claim_ring_bp: Vec::new(),
            loot_level_bp: Vec::new(),
            output_level_bp: Vec::new(),
            storage_ring_bp: Vec::new(),
            build_mult_bp: 15_000,
            enclave_hq_bp: 1_000,
            enclave_gap_bp: 2_500,
        });
        OVERRIDE.with(|o| *o.borrow_mut() = tutorial);
        let mut s = sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        s
    }

    /// Unowned city tiles joined to the territory, nearest first, made claimable.
    fn ripe(s: &mut GameState) -> Vec<u16> {
        let mut v: Vec<u16> = (0..s.cycle.tile_count() as u16)
            .filter(|i| {
                let t = s.cycle.tile(*i);
                t.terrain == Terrain::City && !s.cycle.is_owned(*i)
            })
            .collect();
        v.sort_by_key(|i| (board::ring(*i), *i));
        // Each one next to the territory or to one before it (no 飞地 price in these tests).
        let mut joined: Vec<u16> = vec![];
        while let Some(k) = v
            .iter()
            .position(|i| board::neighbors(*i).any(|n| s.cycle.is_owned(n) || joined.contains(&n)))
        {
            joined.push(v.remove(k));
        }
        let v = joined;
        for i in &v {
            s.cycle.tile_mut(*i).warden = balance().warden_max;
        }
        v
    }

    #[test]
    fn claims_charge_the_growing_price_and_are_refused_when_short() {
        let mut s = started();
        let tiles = ripe(&mut s);
        s.cycle.resources[crate::data::Res::get("scrap")] = 10 + 14 + 19;
        for (k, want) in [10, 14, 19].into_iter().enumerate() {
            assert_eq!(claim_price(&s)[crate::data::Res::get("scrap")], want);
            let claim = Command::Claim {
                tile: tiles[k],
                garrison: None,
            };
            apply(&mut s, &claim).unwrap();
        }
        assert_eq!(s.cycle.resources[crate::data::Res::get("scrap")], 0);
        assert_eq!(claim_price(&s)[crate::data::Res::get("scrap")], 25);
        let claim = Command::Claim {
            tile: tiles[3],
            garrison: None,
        };
        s.cycle.resources[crate::data::Res::get("scrap")] = 5;
        assert_eq!(
            apply(&mut s, &claim),
            Err(t!(
                "err.shortfall",
                list = t!(
                    "err.shortfall_item",
                    name = crate::data::Res::get("scrap").name(),
                    n = 20
                )
            ))
        );
        assert!(!s.cycle.is_owned(tiles[3]));
        s.cycle.resources[crate::data::Res::get("scrap")] = 25;
        apply(&mut s, &claim).unwrap();
        assert_eq!(s.cycle.resources[crate::data::Res::get("scrap")], 0);
    }

    #[test]
    fn buildings_of_a_kind_get_dearer_and_housing_stays_free() {
        let mut s = started();
        let tiles = ripe(&mut s);
        s.cycle.resources[crate::data::Res::get("scrap")] = 10_000;
        s.cycle.resources[crate::data::Res::get("parts")] = 10_000;
        for t in &tiles[..6] {
            apply(
                &mut s,
                &Command::Claim {
                    tile: *t,
                    garrison: None,
                },
            )
            .unwrap();
        }
        let mut paid = vec![];
        for t in &tiles[..4] {
            let before = s.cycle.resources.clone();
            let price = build_price(&s, "scrapyard").unwrap();
            apply(
                &mut s,
                &Command::Build {
                    tile: *t,
                    facility: Some("scrapyard".into()),
                },
            )
            .unwrap();
            assert_eq!(
                before[crate::data::Res::get("scrap")]
                    - s.cycle.resources[crate::data::Res::get("scrap")],
                price[crate::data::Res::get("scrap")]
            );
            paid.push(price[crate::data::Res::get("scrap")]);
        }
        assert_eq!(paid, [30, 45, 68, 102]);
        // Another kind starts from its own base price.
        assert_eq!(
            build_price(&s, "clinic").unwrap()[crate::data::Res::get("scrap")],
            45
        );
        // Back to housing is free, and the next scrapyard is cheaper again.
        let before = s.cycle.resources.clone();
        apply(
            &mut s,
            &Command::Build {
                tile: tiles[3],
                facility: None,
            },
        )
        .unwrap();
        assert_eq!(s.cycle.resources, before);
        assert_eq!(
            build_price(&s, "scrapyard").unwrap()[crate::data::Res::get("scrap")],
            102
        );
    }

    #[test]
    fn auto_claim_waits_until_it_can_pay() {
        let mut s = started();
        let tiles = ripe(&mut s);
        // A tile among owned ground: claiming it does not lengthen the border.
        for n in board::neighbors(tiles[0]) {
            if s.cycle.tile(n).passable() {
                s.cycle.annex(n);
            }
        }
        s.org.rules.insert(hooks::RULE_AUTO_CLAIM.into(), true);
        let owned = |s: &GameState| s.cycle.owned_tiles().count();
        let mut rich = s.clone();
        rich.cycle.resources[crate::data::Res::get("scrap")] = 10_000;
        crate::mech::registry::run_rules(&mut rich);
        let took = owned(&rich) - owned(&s);
        assert!(took > 0, "something to claim");
        s.cycle.resources[crate::data::Res::get("scrap")] = 9;
        let n = owned(&s);
        crate::mech::registry::run_rules(&mut s);
        assert_eq!(owned(&s), n, "cannot pay the first claim");
        assert_eq!(s.cycle.resources[crate::data::Res::get("scrap")], 9);
        s.cycle.resources[crate::data::Res::get("scrap")] = 10 + 14;
        crate::mech::registry::run_rules(&mut s);
        assert_eq!(owned(&s), n + took.min(2));
        assert!(
            s.cycle.resources[crate::data::Res::get("scrap")] < 19,
            "stops when it cannot pay"
        );
    }

    #[test]
    fn random_maps_and_the_tutorial_grow() {
        let mut s = sim::new_game(3, 1_000_000, "test");
        apply(&mut s, &Command::ChooseMap { index: 0 }).unwrap();
        let rc = of(&s.cycle);
        assert_eq!(claim_price(&s), rc.claim_base, "first ring: base price");
        s.cycle.stats.tiles_claimed = 20;
        assert_eq!(
            claim_price(&s),
            grow_all(&rc.claim_base, rc.claim_mult_bp, 20),
            "random maps grow by count (#197)"
        );
        let yard = content().facility("scrapyard").unwrap().cost.clone();
        assert_eq!(build_price(&s, "scrapyard").unwrap(), yard);
        let mut t = sim::new_game(3, 1_000_000, "test");
        sim::start_map(&mut t, &crate::data::start::start().tutorial_map).unwrap();
        let c = content()
            .map(&crate::data::start::start().tutorial_map)
            .unwrap()
            .costs
            .clone()
            .unwrap();
        assert_eq!(
            claim_price(&t)[crate::data::Res::get("scrap")],
            c.claim_base[crate::data::Res::get("scrap")]
        );
        t.cycle.stats.tiles_claimed = 2;
        assert_eq!(
            claim_price(&t)[crate::data::Res::get("scrap")],
            grow(
                c.claim_base[crate::data::Res::get("scrap")],
                c.claim_mult_bp,
                2
            )
        );
        assert!(
            claim_price(&t)[crate::data::Res::get("scrap")]
                > c.claim_base[crate::data::Res::get("scrap")]
        );
    }

    #[test]
    fn prices_grow_by_the_multiplier_and_round_up() {
        let claims: Vec<i64> = (0..8).map(|n| grow(10, 13_500, n)).collect();
        assert_eq!(claims, [10, 14, 19, 25, 34, 45, 61, 82]);
        let yard: Vec<i64> = (0..4).map(|n| grow(30, 15_000, n)).collect();
        assert_eq!(yard, [30, 45, 68, 102]);
        let clinic: Vec<(i64, i64)> = (0..4)
            .map(|n| (grow(45, 15_000, n), grow(3, 15_000, n)))
            .collect();
        assert_eq!(clinic, [(45, 3), (68, 5), (102, 7), (152, 11)]);
        assert_eq!(grow(0, 15_000, 5), 0);
        assert_eq!(grow(10, 13_500, 500), CAP);
        // The exact value, rounded up, while it is small.
        for n in 0..12 {
            let exact = (10.0f64 * 1.35f64.powi(n as i32)).ceil() as i64;
            assert!((grow(10, 13_500, n) - exact).abs() <= 1, "n={n}");
        }
    }

    #[test]
    fn an_enclave_pays_for_its_distance_and_its_neighbours_do_not() {
        let mut s = started();
        let c = of(&s.cycle);
        let base = claim_price(&s)[crate::data::Res::get("scrap")];
        // Next to the HQ: the plain price.
        let near = board::neighbors(board::hq()).next().unwrap();
        assert_eq!(enclave_bp(&s.cycle, near), None);
        assert_eq!(
            claim_price_at(&s, near)[crate::data::Res::get("scrap")],
            base
        );
        // Three steps out in a straight line, nothing of ours next to it.
        let (x, y) = board::xy(board::hq());
        let far = board::idx(x + 3, y).unwrap();
        if s.cycle.is_owned(far) || board::neighbors(far).any(|n| s.cycle.is_owned(n)) {
            panic!("the test board owns more than expected");
        }
        let bp = 3 * c.enclave_hq_bp + 2 * c.enclave_gap_bp;
        assert_eq!(enclave_bp(&s.cycle, far), Some(bp));
        assert_eq!(
            claim_price_at(&s, far)[crate::data::Res::get("scrap")],
            grow(base, 10_000 + bp, 1)
        );
        assert!(claim_price_at(&s, far)[crate::data::Res::get("scrap")] > base);
        // Once it is ours, the tile beside it joins it at the plain price.
        s.cycle.annex(far);
        let beside = board::idx(x + 4, y).unwrap();
        assert_eq!(enclave_bp(&s.cycle, beside), None);
    }
}
