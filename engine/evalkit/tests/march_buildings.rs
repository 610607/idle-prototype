//! 塔随队（`tactician` 的 `march_buildings`，docs/balance-eval.md “机器人人格”）：塔现在的生命是
//! 占位的 1（`data::defs` 给设施的出战块），摆进小队预演只会变差，参考局里从不触发，这是预期的。
//! 这里用测试叠加层（`data::overlay`）让拖架向上一层给宿主加数值，装上拖架的塔就成了一个像样的前排，
//! 检查规则本身是对的：有拖架、塔强到让预演变好时，机器人给塔装上拖架、摆进小队（`equip` +
//! `arrange`，小队在外就排进它回来后的阵容），走命令接口。
//!
//! 这个文件是单独的测试程序，叠加层不碰别的测试。塔和拖架都按接口块认，不按 id。
use evalkit::bot::{Bot, Policy};
use idle_engine::client::api::Engine;
use idle_engine::data::content;
use idle_engine::data::defs::{cat, Gift, Reach, Toward};
use idle_engine::mech::intent::Command;
use idle_engine::mech::routes::next_spots;
use idle_engine::mech::state::Terrain;

const T0: i64 = 1_760_000_000;

/// 能出战、有装备槽的设施（塔）的 id，直接从内容文件里读：叠加层要在内容第一次读入之前设好。
fn tower_in_file() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../content/facilities.json");
    let all: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    all.iter()
        .find(|f| {
            f.get("fixture").is_some()
                && f["slots"]
                    .as_array()
                    .is_some_and(|s| s.iter().any(|x| x["kind"] == "gear"))
        })
        .and_then(|f| f["id"].as_str())
        .expect("a facility that fights and has a gear slot")
        .to_string()
}

/// 拖架加的数值（向上一层给宿主）：装上它的塔成了一个结实的前排。
fn sturdy(carriage: &str) -> String {
    serde_json::json!({
        "extras": [{
            "id": carriage,
            "gives": [{
                "give": {"passive": {
                    "when": "always", "who": "own",
                    "do": [{"verb": "modify", "what": "stats", "hp": 900, "def": 20, "spd": 12}]
                }},
                "to": {"up": 1}
            }]
        }]
    })
    .to_string()
}

/// 向上一层给“可行进”的装备（拖架）的 id，也从内容文件里读。
fn carriage_in_file() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../content/world.json");
    let world: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    world["equipment"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| {
            x["gives"].as_array().is_some_and(|g| {
                g.iter()
                    .any(|g| g["give"]["cat"] == cat::MOBILE && g["to"]["up"] == 1)
            })
        })
        .and_then(|x| x["id"].as_str())
        .expect("something gives marching one level up")
        .to_string()
}

#[test]
fn a_sturdy_tower_marches_with_the_squad() {
    let tower = tower_in_file();
    let carriage = carriage_in_file();
    idle_engine::data::overlay(&sturdy(&carriage)).unwrap();
    // 读到的确实是拖架：可装配、向上一层给“可行进”。
    let d = content().def(&carriage).unwrap();
    assert!(
        d.fitting.is_some()
            && d.gives.iter().any(|g| {
                matches!(&g.give, Gift::Cat(c) if c == cat::MOBILE)
                    && g.to == Toward::Up(Reach::Steps(1))
            })
    );
    let mut e = Engine::new(4, T0, "test");
    e.command(&Command::ChooseMap { index: 0 }).unwrap();
    let cy = &mut e.state.cycle;
    let hq = idle_engine::data::board::hq();
    let tile = idle_engine::data::board::neighbors(hq)
        .find(|t| cy.tile(*t).terrain == Terrain::City && cy.district_of(*t).is_some())
        .expect("a city tile next to headquarters");
    cy.annex(tile);
    cy.tile_mut(tile).warden = 100;
    cy.build(tile, &tower);
    let d = cy.district_of(tile).unwrap();
    cy.district_mut(d).population = 40;
    cy.stash(&carriage);
    let id = cy.building_entity(tile).unwrap().id.0;
    let mut bot = Bot::new(Policy {
        tactics: true,
        ..Policy::GREEDY
    });
    bot.step(&mut e);
    // 出门在外的小队回来后才换（`Squad::pending`），所以看它下一趟的阵容。
    let cy = &e.state.cycle;
    let marching = cy
        .manned_squads()
        .any(|s| next_spots(&e.state, s.id).iter().any(|x| x.op == id));
    assert!(
        marching,
        "the tower should be in a squad's next lineup; commands: {:?}",
        bot.used()
    );
    let worn = cy
        .worn(cy.fighter(id).unwrap())
        .map(|w| cy.def_of(w).to_string());
    assert_eq!(worn, Some(carriage), "it carries the carriage");
    assert!(bot.used().get("arrange").is_some_and(|n| *n >= 1));
}
