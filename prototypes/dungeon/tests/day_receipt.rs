use dicheng::{Card, Game, Phase};
use serde_json::Value;
use std::collections::BTreeMap;

#[test]
fn forecast_and_receipt_include_the_visitors_own_bounty() {
    let mut game = Game::new(7);
    let room = (0..game.rooms.len()).find(|&r| game.usable(r)).unwrap();
    for id in ["chest", "spikes"] {
        let h = game.hand.iter().position(|c| c.id == id).unwrap();
        game.play(h, room).unwrap();
    }
    let h = game.hand.len();
    game.hand.push(Card {
        id: "merchant".into(),
        lv: 1,
    });
    let called = game.forecast()["called"][0].clone();
    let mut hits = BTreeMap::<(u64, u64, String), u32>::new();
    let mut walks = Vec::new();
    let mut raid_bounty = 0;
    game.dawn().unwrap();
    game.play(h, room).unwrap();
    for _ in 0..500 {
        game.fx.clear();
        game.beat();
        for e in &game.fx {
            if let (Some(id), Some(room), Some(row)) = (
                e["recipient"].as_u64(),
                e["room"].as_u64(),
                e["row"].as_str(),
            ) {
                *hits.entry((id, room, row.into())).or_default() += 1;
            }
            if e["exit"].is_number() {
                let distinct: std::collections::BTreeSet<_> = e["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .collect();
                let variety = 100 + 10 * distinct.len().saturating_sub(1).min(5) as i64;
                assert_eq!(e["variety_pct"], variety);
                let score = e["base"].as_i64().unwrap()
                    * e["mult"].as_i64().unwrap()
                    * e["end_x"].as_i64().unwrap()
                    * variety
                    / 100;
                assert_eq!(e["total"], score + e["bounty"].as_i64().unwrap());
                walks.push(e.clone());
            }
            if e["held"] == true {
                assert_eq!(e["bounty"], dicheng::content().town.raid_bounty(game.day));
                raid_bounty += e["bounty"].as_i64().unwrap();
            }
        }
        if game.phase == Phase::Night {
            break;
        }
    }
    assert_eq!(game.phase, Phase::Night);
    let merchant = walks.iter().find(|w| w["kind"] == "merchant").unwrap();
    assert!(merchant["bounty"].as_i64().unwrap() > 0);
    assert_eq!(called["total"], merchant["total"]);
    let receipt = game.day_receipt.as_ref().unwrap();
    assert_eq!(receipt.day, game.day);
    assert_eq!(receipt.earned, game.rates.last().copied().unwrap());
    assert_eq!(receipt.raid_bounty, raid_bounty);
    assert_eq!(
        receipt.earned,
        walks
            .iter()
            .map(|w| w["total"].as_i64().unwrap())
            .sum::<i64>()
            + raid_bounty
    );
    let visits = receipt.visits.as_ref().unwrap();
    assert_eq!(visits.len(), walks.len());
    for (visit, exit) in visits.iter().zip(&walks) {
        assert_eq!(visit.total, exit["total"]);
        assert_eq!(visit.end.as_deref(), exit["end"].as_str());
        assert_eq!(visit.bounty, exit["bounty"]);
    }
    let top = receipt.top.as_ref().unwrap();
    let best = walks
        .iter()
        .map(|w| w["total"].as_i64().unwrap())
        .max()
        .unwrap();
    let leader = walks.iter().find(|w| w["total"] == best).unwrap();
    assert_eq!(top.total, best);
    assert_eq!(top.end_x, leader["end_x"].as_i64());
    assert_eq!(top.variety_pct, leader["variety_pct"].as_i64());
    assert_eq!(
        top.total,
        top.base * top.mult * top.end_x.unwrap() * top.variety_pct.unwrap() / 100 + top.bounty
    );
    let id = leader["exit"].as_u64().unwrap();
    let mut recorded = BTreeMap::new();
    for hit in &top.hits {
        recorded.insert((id, hit.room as u64, hit.row.clone()), hit.n);
    }
    hits.retain(|(who, _, _), _| *who == id);
    assert_eq!(recorded, hits);
}

#[test]
fn mid_day_legacy_save_starts_complete_receipts_at_the_next_dawn() {
    let mut start = Game::new(7);
    start.dawn().unwrap();
    start.beat();
    let mut raw = serde_json::to_value(start).unwrap();
    raw.as_object_mut().unwrap().remove("day_receipt");
    let mut resumed: Game = serde_json::from_value(raw).unwrap();
    assert!(resumed.day_receipt.is_none());
    assert!((0..500).any(|_| {
        resumed.beat();
        resumed.phase == Phase::Night
    }));
    assert!(resumed.day_receipt.is_none());
    assert_eq!(
        dicheng::view(&resumed)["day"]["last_earned"].as_i64(),
        resumed.rates.last().copied()
    );
    resumed.dawn().unwrap();
    assert!((0..500).any(|_| {
        resumed.beat();
        resumed.phase == Phase::Night
    }));
    let saved = serde_json::to_value(&resumed).unwrap();
    let reloaded: Game = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(reloaded).unwrap()["day_receipt"],
        saved["day_receipt"]
    );
    assert_ne!(saved["day_receipt"]["top"], Value::Null);
}
