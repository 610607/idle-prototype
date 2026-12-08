//! 家地图野格的小地图清剿（#288，`missions::sweep`）：小队进去、人留在小队里，打掉所有组这一格
//! 就能占（镇守度满）并记一次赢过（条件式 `won` 读得到），不直接占；撤出或打输格子不变，伤记回
//! 小队，没有信箱。

use idle_engine::client::api::Engine;
use idle_engine::data::board;
use idle_engine::data::condition::Condition;
use idle_engine::data::start::start;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::intent::Command;
use idle_engine::mech::state::MapMode;

const T0: i64 = 1_760_000_000;

/// 家开局，`tile` 这一格写上占位小地图 `nest`、看得见；返回头一支有人的小队。
fn game(seed: u64) -> (Engine, Cell, u32) {
    let mut e = Engine::new_map(seed, T0, "test", &start().home_map).unwrap();
    let cy = &e.state.cycle;
    let tile = (0..cy.tile_count() as Cell)
        .filter(|&i| !cy.is_owned(i) && cy.tile(i).claimable_kind())
        .min_by_key(|&i| board::manhattan(i, board::hq()))
        .unwrap();
    let squad = cy
        .squads()
        .find(|s| cy.squad_fighters(s.id).next().is_some())
        .unwrap()
        .id;
    let t = e.state.cycle.tile_mut(tile);
    t.skirmish = Some("nest".into());
    t.set_revealed(true);
    t.warden = 0;
    // 最弱的一档（家地图换了以后格子的档不一样，测试不跟着它走）。
    t.level = Some(1);
    t.danger_bp = 5000;
    // 小队站在这一格上（世界地图上走过去了，`mech::travel`）。
    e.state.cycle.squad_mut(squad).unwrap().walk = Some(idle_engine::mech::state::Walk {
        path: vec![tile],
        at: 0,
        next: None,
    });
    // 打得过三组弱敌：小队的人满血、强壮一些。
    for op in e
        .state
        .cycle
        .squad_fighters(squad)
        .map(|o| o.id.0)
        .collect::<Vec<_>>()
    {
        let o = e.state.cycle.fighter_mut(op).unwrap();
        o.fighter_mut().damage = 0;
    }
    (e, tile, squad)
}

fn won(e: &Engine, tile: Cell) -> bool {
    let c: Condition = serde_json::from_value(serde_json::json!({
        "read": "won", "tile": tile, "at_least": 1
    }))
    .unwrap();
    idle_engine::mech::measure::holds(&e.state, &c)
}

#[test]
fn the_tile_is_offered_and_entering_keeps_the_squad() {
    let (mut e, tile, squad) = game(3);
    let v = e.view();
    assert!(v
        .missions
        .sweeps
        .iter()
        .any(|x| x.tile == tile && x.groups == 3));
    e.command(&Command::Sweep {
        squad,
        tile,
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    assert_eq!(e.state.cycle.mode, MapMode::Running);
    assert!(
        e.state.cycle.squad_fighters(squad).next().is_some(),
        "人留在小队里"
    );
    let v = e.view();
    let on = v.missions.on.as_ref().unwrap();
    assert_eq!(on.sweep, Some(tile));
    assert!(on
        .skirmish
        .as_ref()
        .is_some_and(|sk| sk.party.len() == on.people.len()));
    assert!(
        e.command(&Command::Sortie {
            squad,
            anchors: vec![tile],
            repeat: false
        })
        .is_err(),
        "在里面的小队不能出击"
    );
    assert!(
        e.command(&Command::Sweep {
            squad,
            tile,
            potions: 0,
            kit: vec![],
        })
        .is_err(),
        "一次一趟"
    );
}

#[test]
fn clearing_every_group_makes_the_tile_claimable_and_records_a_win() {
    let (mut e, tile, squad) = game(5);
    assert!(!won(&e, tile));
    e.command(&Command::Sweep {
        squad,
        tile,
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    e.command(&Command::MissionFight).unwrap();
    assert!(e.state.cycle.errand.is_none(), "打完就回来，没有信箱");
    assert!(e.view().mailbox.is_empty());
    assert_eq!(e.state.cycle.mode, MapMode::Running);
    assert!(e.state.cycle.is_claimable(tile), "能占");
    assert!(!e.state.cycle.is_owned(tile), "不直接占");
    assert!(won(&e, tile), "条件式 won 读得到");
    assert!(e.view().missions.sweeps.iter().all(|x| x.tile != tile));
    e.command(&Command::Claim {
        tile,
        garrison: None,
    })
    .unwrap();
    assert!(e.state.cycle.is_owned(tile));
}

#[test]
fn leaving_changes_nothing_on_the_tile() {
    let (mut e, tile, squad) = game(7);
    let before = e.state.cycle.tile(tile).warden;
    e.command(&Command::Sweep {
        squad,
        tile,
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    e.command(&Command::MissionLeave).unwrap();
    assert!(e.state.cycle.errand.is_none());
    assert_eq!(e.state.cycle.tile(tile).warden, before);
    assert!(!won(&e, tile));
    assert!(
        e.view().missions.sweeps.iter().any(|x| x.tile == tile),
        "还能再进"
    );
}

#[test]
fn only_tiles_with_a_small_map_can_be_swept() {
    let (mut e, tile, squad) = game(9);
    e.state.cycle.tile_mut(tile).skirmish = None;
    assert!(e
        .command(&Command::Sweep {
            squad,
            tile,
            potions: 0,
            kit: vec![],
        })
        .is_err());
    assert!(e
        .command(&Command::Sweep {
            squad: 999,
            tile,
            potions: 0,
            kit: vec![]
        })
        .is_err());
}

fn potions(e: &mut Engine) -> i64 {
    use idle_engine::data::{Res, ResRole};
    e.view().resources[Res::with(ResRole::Potion)]
}

/// 血瓶（#288）：家里用药品做；带进小地图从家里扣；两仗之间喝一瓶回固定的血，不花步数；倒下的
/// 喝不了；没喝完的跟人回来。
#[test]
fn potions_are_brewed_carried_drunk_and_brought_back() {
    use idle_engine::data::{balance, Res, ResRole, Resources};
    use idle_engine::mech::ledger;
    let (mut e, tile, squad) = game(11);
    let med = Res::with(ResRole::Healing);
    let b = balance();
    let mut r = Resources::default();
    r[med] = b.potion_medicine * 3;
    ledger::credit(&mut e.state, &r);
    let before = potions(&mut e);
    e.command(&Command::Brew { n: 3 }).unwrap();
    assert_eq!(potions(&mut e), before + 3);
    let have = potions(&mut e);
    assert!(
        e.command(&Command::Sweep {
            squad,
            tile,
            potions: have as u32 + 1,
            kit: vec![]
        })
        .is_err(),
        "带不了比库存多的"
    );
    e.command(&Command::Sweep {
        squad,
        tile,
        potions: 2,
        kit: vec![],
    })
    .unwrap();
    assert_eq!(potions(&mut e), have - 2);
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    let sk = e
        .state
        .cycle
        .errand
        .as_mut()
        .unwrap()
        .skirmish
        .as_mut()
        .unwrap();
    let id = sk.hurt[0].0;
    sk.hurt[0].1.damage = b.potion_heal + 5;
    sk.hurt[0].1.down = false;
    let steps = e.state.cycle.errand.as_ref().unwrap().steps;
    e.command(&Command::MissionHeal { op: Some(id) }).unwrap();
    let skv = e.view().missions.on.unwrap().skirmish.unwrap();
    assert_eq!(skv.potions, 1);
    assert_eq!(skv.party[0].max - skv.party[0].hp, 5, "回固定的血");
    assert_eq!(
        e.state.cycle.errand.as_ref().unwrap().steps,
        steps,
        "不花步数"
    );
    let sk = e
        .state
        .cycle
        .errand
        .as_mut()
        .unwrap()
        .skirmish
        .as_mut()
        .unwrap();
    sk.hurt[0].1.down = true;
    assert!(
        e.command(&Command::MissionHeal { op: Some(id) }).is_err(),
        "倒下的喝不了"
    );
    e.command(&Command::MissionLeave).unwrap();
    assert_eq!(potions(&mut e), have - 1, "没喝完的一瓶回来");
}
