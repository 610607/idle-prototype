//! 最小环第 1 步（12-07）：世界地图上只有据点、小镇、地下城三个地点，每个都能反复进出，
//! 打赢了也不会变成能占的地。

use idle_engine::client::api::Engine;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::intent::Command;
use idle_engine::mech::{missions, scene};

const T0: i64 = 1_760_000_000;

fn world() -> Engine {
    Engine::from_state(scene::build_named("world_start", T0, "test").unwrap())
}

/// 小队站到这一格上（世界地图上走过去了，`mech::travel`）。
fn stand(e: &mut Engine, tile: Cell) {
    let sq = squad(e);
    e.state.cycle.squad_mut(sq).unwrap().walk = Some(idle_engine::mech::state::Walk {
        path: vec![tile],
        at: 0,
        next: None,
    });
}

fn squad(e: &Engine) -> u32 {
    e.state.cycle.squads().next().unwrap().id
}

#[test]
fn the_world_holds_three_places_that_open_again_and_again() {
    let mut e = world();
    let places = missions::sweepable(&e.state);
    let places: Vec<_> = places
        .into_iter()
        .filter(|p| e.state.cycle.tile(p.0).revisit)
        .collect();
    assert_eq!(places.len(), 3, "stronghold, town and dungeon");
    for &(tile, _) in &places {
        assert!(e.state.cycle.tile(tile).revisit);
    }
    let sq = squad(&e);
    // 每个地点进去、离开，再进一次都行。
    for &(tile, _) in &places {
        for _ in 0..2 {
            stand(&mut e, tile);
            e.command(&Command::Sweep {
                squad: sq,
                tile,
                potions: 0,
                kit: vec![],
            })
            .unwrap();
            e.command(&Command::MissionLeave).unwrap();
            let t = e.state.time;
            e.advance(t + 1);
            assert!(e.state.cycle.errand.is_none(), "left {tile}");
        }
        assert!(missions::sweepable(&e.state).iter().any(|p| p.0 == tile));
    }
}

#[test]
fn winning_in_the_dungeon_does_not_make_it_claimable() {
    let mut e = world();
    let (tile, groups) = missions::sweepable(&e.state)
        .into_iter()
        .max_by_key(|x| x.1)
        .unwrap();
    assert!(groups > 0, "the dungeon has foes");
    let sq = squad(&e);
    stand(&mut e, tile);
    e.command(&Command::Sweep {
        squad: sq,
        tile,
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    e.command(&Command::MissionFight).unwrap();
    let t = e.state.time;
    e.advance(t + 1);
    assert!(!e.state.cycle.is_claimable(tile));
    assert!(!e.state.cycle.is_owned(tile));
    assert!(missions::sweepable(&e.state).iter().any(|x| x.0 == tile));
}

fn dungeon(e: &Engine) -> Cell {
    missions::sweepable(&e.state)
        .into_iter()
        .max_by_key(|x| x.1)
        .unwrap()
        .0
}

fn enter(e: &mut Engine, tile: Cell) {
    let sq = squad(e);
    stand(e, tile);
    e.command(&Command::Sweep {
        squad: sq,
        tile,
        potions: 0,
        kit: vec![],
    })
    .unwrap();
}

#[test]
fn the_dungeon_keeps_what_was_cleared_and_refills_on_the_wall_clock() {
    let mut e = world();
    let tile = dungeon(&e);
    let map = idle_engine::data::content()
        .skirmish(e.state.cycle.tile(tile).skirmish.as_deref().unwrap())
        .unwrap();
    assert!(map.respawn_secs > 0);
    enter(&mut e, tile);
    // 打掉第一组（直接改局面：这里只看冻结和补怪）。
    let sk = e
        .state
        .cycle
        .errand
        .as_mut()
        .unwrap()
        .skirmish
        .as_mut()
        .unwrap();
    sk.kill(0);
    sk.kill(1);
    sk.loot.add(&map.groups[0].loot);
    let before = e.state.cycle.resources.clone();
    e.command(&Command::MissionLeave).unwrap();
    let t = e.state.time;
    e.advance(t + 1);
    assert!(e.state.cycle.errand.is_none());
    let frozen = e.state.cycle.asleep.get(tile).unwrap().summary.clone();
    assert_eq!(&frozen.alive[..2], &[false, false]);
    // 战利品带回家。
    for (r, n) in map.groups[0].loot.nonzero() {
        assert!(n > 0);
        assert!(
            e.state.cycle.resources[r] >= before[r] + n,
            "loot came home"
        );
    }
    // 马上回去：打掉的还没回来。
    enter(&mut e, tile);
    let alive = e
        .state
        .cycle
        .errand
        .as_ref()
        .unwrap()
        .skirmish
        .as_ref()
        .unwrap()
        .alive_all();
    assert_eq!(&alive[..2], &[false, false]);
    e.command(&Command::MissionLeave).unwrap();
    let t = e.state.time;
    e.advance(t + 1);
    // 过一个补怪间隔：回来一组；再过很久：最多回满。
    let t = e.state.time;
    e.advance(t + map.respawn_secs);
    enter(&mut e, tile);
    let alive = e
        .state
        .cycle
        .errand
        .as_ref()
        .unwrap()
        .skirmish
        .as_ref()
        .unwrap()
        .alive_all();
    assert_eq!(alive.iter().filter(|a| !**a).count(), 1);
    e.command(&Command::MissionLeave).unwrap();
    let t = e.state.time;
    e.advance(t + 1 + 100 * map.respawn_secs);
    enter(&mut e, tile);
    let alive = e
        .state
        .cycle
        .errand
        .as_ref()
        .unwrap()
        .skirmish
        .as_ref()
        .unwrap()
        .alive_all();
    assert!(alive.iter().all(|a| *a));
}

fn town(e: &Engine) -> Cell {
    missions::sweepable(&e.state)
        .into_iter()
        .find(|x| e.state.cycle.tile(x.0).skirmish.as_deref() == Some("town"))
        .unwrap()
        .0
}

fn on_map(e: &mut Engine) -> &mut idle_engine::mech::skirmish::Skirmish {
    e.state
        .cycle
        .errand
        .as_mut()
        .unwrap()
        .skirmish
        .as_mut()
        .unwrap()
}

#[test]
fn townsfolk_wander_and_meet_by_their_tags() {
    use idle_engine::mech::state::ChatKind;
    let mut e = world();
    let tile = town(&e);
    enter(&mut e, tile);
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    for _ in 0..80 {
        e.command(&Command::MissionWait).unwrap();
    }
    let sk = on_map(&mut e).clone();
    assert!(sk.end.is_none(), "nobody in town is hostile");
    let rules: std::collections::BTreeSet<u16> = sk
        .chatter
        .iter()
        .filter_map(|c| match c.what {
            ChatKind::Mingle { rule, .. } => Some(rule),
            _ => None,
        })
        .collect();
    assert!(
        rules.len() >= 2,
        "townsfolk meet in more than one way: {rules:?}"
    );
    // 同一对人、同一条互动一趟只发生一次。
    let mut seen = std::collections::BTreeSet::new();
    for c in &sk.chatter {
        if let ChatKind::Mingle { rule, a, b } = c.what {
            assert!(seen.insert((a, b, rule)), "{:?} twice", (a, b, rule));
        }
    }
}

#[test]
fn the_party_talks_and_trades_with_a_shopkeeper() {
    let mut e = world();
    let tile = town(&e);
    enter(&mut e, tile);
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    let map = idle_engine::data::content().skirmish("town").unwrap();
    let k = map.groups.iter().position(|g| g.shop.is_some()).unwrap();
    // 走远了说不了话。
    assert!(e
        .command(&Command::MissionTalk { group: k as u16 })
        .is_err());
    // 直接站到店主旁边（这里只看说话和交易）。
    let g = map.grid();
    let there = on_map(&mut e).pos(k);
    let next = g
        .neighbors(there)
        .find(|&c| map.ground(c) != idle_engine::data::skirmish::Ground::Wall)
        .unwrap();
    on_map(&mut e).at = Some(next);
    let steps = on_map(&mut e).steps;
    e.command(&Command::MissionTalk { group: k as u16 })
        .unwrap();
    assert_eq!(on_map(&mut e).steps, steps, "talking takes no turn");
    let view = e.view();
    let skv = view
        .missions
        .on
        .as_ref()
        .unwrap()
        .skirmish
        .as_ref()
        .unwrap();
    assert_eq!(skv.groups[k].acts.first(), Some(&"trade"));
    assert!(skv.chatter.last().is_some_and(|c| !c.text.is_empty()));
    // 买一瓶血瓶：钱从家里扣，血瓶进背包。
    let shop = &idle_engine::data::content().town.shops[0];
    let ware = shop.sells.iter().find(|w| w.item == "potion").unwrap();
    let scrap = idle_engine::data::Res::get("scrap");
    idle_engine::mech::ledger::set(&mut e.state.cycle, scrap, 1000);
    let before = on_map(&mut e).potions;
    e.command(&Command::MissionTrade {
        group: k as u16,
        item: "potion".into(),
        buy: true,
    })
    .unwrap();
    assert_eq!(on_map(&mut e).potions, before + 1);
    assert_eq!(
        idle_engine::mech::ledger::read(&e.state.cycle, scrap),
        1000 - ware.price[scrap]
    );
    // 没有战利品卖不了。
    let sold = shop.buys[0].item.clone();
    assert!(e
        .command(&Command::MissionTrade {
            group: k as u16,
            item: sold,
            buy: false,
        })
        .is_err());
}

#[test]
fn the_stronghold_keeps_its_rooms_and_pays_by_the_hour() {
    let mut e = world();
    let tile = missions::sweepable(&e.state)
        .into_iter()
        .find(|x| e.state.cycle.tile(x.0).skirmish.as_deref() == Some("keep"))
        .unwrap()
        .0;
    let scrap = idle_engine::data::Res::get("scrap");
    idle_engine::mech::ledger::set(&mut e.state.cycle, scrap, 1000);
    let tent = idle_engine::data::Res::get("tent");
    idle_engine::mech::ledger::set(&mut e.state.cycle, tent, 2);
    let sq = squad(&e);
    stand(&mut e, tile);
    e.command(&Command::Sweep {
        squad: sq,
        tile,
        potions: 0,
        kit: vec![("tent".into(), 2)],
    })
    .unwrap();
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    let map = idle_engine::data::content().skirmish("keep").unwrap();
    let g = map.grid();
    // 小屋的左上角在 (1,1)，小队站进屋里 (2,2)，帐篷摆在 (2,3)。
    let hut = idle_engine::data::content()
        .stronghold
        .shells
        .iter()
        .find(|s| s.id == "hut")
        .unwrap();
    let cell = |x: i32, y: i32| (y * g.w + x) as Cell;
    let before = idle_engine::mech::ledger::read(&e.state.cycle, scrap);
    e.command(&Command::MissionBuild {
        shell: "hut".into(),
        cell: cell(1, 1),
    })
    .unwrap();
    assert_eq!(
        idle_engine::mech::ledger::read(&e.state.cycle, scrap),
        before - hut.cost[scrap]
    );
    // 和小屋重叠的地方盖不了。
    assert!(e
        .command(&Command::MissionBuild {
            shell: "hut".into(),
            cell: cell(2, 2),
        })
        .is_err());
    e.command(&Command::MissionWalk { cell: cell(2, 2) })
        .unwrap();
    e.command(&Command::MissionUse {
        item: "tent".into(),
        op: None,
        cell: Some(cell(2, 3)),
    })
    .unwrap();
    let sk = on_map(&mut e).clone();
    assert_eq!(
        idle_engine::mech::skirmish::furnished(map, &sk),
        vec![vec!["tent".to_string()]]
    );
    let want = idle_engine::mech::skirmish::keep_yield(map, &sk);
    assert!(!want.is_zero(), "a tent in a hut pays");
    e.command(&Command::MissionLeave).unwrap();
    let t = e.state.time;
    e.advance(t + 1);
    let f = e.state.cycle.asleep.get(tile).unwrap().summary.clone();
    assert_eq!(f.yields, want);
    assert_eq!(f.shells.len(), 1);
    // 账本的入账速度里有它。
    let med = idle_engine::data::Res::get("medicine");
    assert!(e.state.cycle.rate[med.idx()] >= want[med] * 10_000);
    // 再进来，屋子和帐篷都还在。
    stand(&mut e, tile);
    e.command(&Command::Sweep {
        squad: sq,
        tile,
        potions: 0,
        kit: vec![],
    })
    .unwrap();
    let sk = on_map(&mut e).clone();
    assert_eq!(sk.shells.len(), 1);
    assert_eq!(idle_engine::mech::skirmish::keep_yield(map, &sk), want);
}

#[test]
fn guards_hear_of_a_theft_and_go_after_the_thief() {
    use idle_engine::mech::state::ChatKind;
    let mut e = world();
    let tile = town(&e);
    enter(&mut e, tile);
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    let c = idle_engine::data::content();
    let map = c.skirmish("town").unwrap();
    let rule = |id: &str| c.town.mingle.iter().position(|m| m.id == id).unwrap() as u16;
    let (steal, arrest) = (rule("steal"), rule("arrest"));
    let mut caught = None;
    // 消息要碰面才传得开，卫兵听说的早晚看人怎么走。
    for _ in 0..600 {
        let before = on_map(&mut e).clone();
        e.command(&Command::MissionWait).unwrap();
        let sk = on_map(&mut e).clone();
        if let Some(ChatKind::Mingle { a, b, .. }) = sk.chatter[before.chatter.len()..]
            .iter()
            .map(|c| c.what.clone())
            .find(|w| matches!(w, ChatKind::Mingle { rule, .. } if *rule == arrest))
        {
            caught = Some((before, a, b));
            break;
        }
    }
    let (before, guard, thief) = caught.expect("the thief is caught in the end");
    // 抓人以前，这个卫兵已经知道（看见或听说）小偷偷了东西：通缉是看不出来的。
    let stole = &c.town.mingle[steal as usize];
    assert!(before.chatter.iter().any(
        |c| matches!(c.what, ChatKind::Mingle { rule, a, .. } if rule == steal && a == thief)
    ));
    let lore = &before.crew.cast.lore;
    let knew = stole.a_gets.iter().any(|&t| {
        let said = idle_engine::data::vocab::Statement::new(idle_engine::data::vocab::Pred::Has)
            .with(
                idle_engine::data::vocab::Role::S,
                idle_engine::data::grammar::claim::Term::Noun(thief as u32),
            )
            .with(
                idle_engine::data::vocab::Role::O,
                idle_engine::data::grammar::claim::Term::Sign(t),
            );
        before.claims.find(&said).is_some_and(|what| {
            lore.knows(
                idle_engine::kernel::cols::Row(guard as u32),
                idle_engine::rules::lore::Said::plain(what, true),
            )
            .is_some()
        })
    });
    assert!(
        knew,
        "{} caught {} without knowing",
        idle_engine::mech::skirmish::group_name(map, guard as usize),
        idle_engine::mech::skirmish::group_name(map, thief as usize)
    );
    // 别人身上的见闻写得出是看见的还是听谁说的。
    let sk = on_map(&mut e).clone();
    assert!((0..map.groups.len())
        .flat_map(|k| idle_engine::mech::skirmish::lore_lines(map, &sk, k))
        .any(|l| !l.is_empty()));
}

#[test]
fn the_party_hears_town_news_by_talking() {
    use idle_engine::mech::state::ChatKind;
    let mut e = world();
    let tile = town(&e);
    enter(&mut e, tile);
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    for _ in 0..60 {
        e.command(&Command::MissionWait).unwrap();
    }
    let map = idle_engine::data::content().skirmish("town").unwrap();
    let sk = on_map(&mut e).clone();
    let lore = &sk.crew.cast.lore;
    let k = (0..map.groups.len())
        .find(|&k| sk.alive(k) && !lore.of(idle_engine::kernel::cols::Row(k as u32)).is_empty())
        .unwrap();
    // 站到他旁边说话：先说他知道的事。
    let here = sk.pos(k);
    let g = map.grid();
    let cell = g
        .neighbors(here)
        .find(|&c| map.ground(c) != idle_engine::data::skirmish::Ground::Wall)
        .unwrap();
    on_map(&mut e).at = Some(cell);
    e.command(&Command::MissionTalk { group: k as u16 })
        .unwrap();
    let sk = on_map(&mut e).clone();
    assert!(
        matches!(sk.chatter.last().unwrap().what, ChatKind::Rumor { group, .. } if group as usize == k)
    );
    let party = idle_engine::kernel::cols::Row(map.groups.len() as u32);
    assert!(!sk.crew.cast.lore.of(party).is_empty());
}

#[test]
fn town_folk_who_did_not_change_need_not_meet_again() {
    // 人和人互动只看至少一边变了的那几对（`Crew::stir`）。每一步都当全变了再走一遍，镇上发生的事
    // 和局面一样。
    let mut lazy = world();
    let tile = town(&lazy);
    enter(&mut lazy, tile);
    lazy.command(&Command::MissionEnter { entrance: 0 })
        .unwrap();
    let mut full = world();
    enter(&mut full, tile);
    full.command(&Command::MissionEnter { entrance: 0 })
        .unwrap();
    for i in 0..200 {
        on_map(&mut full).crew.stir = None;
        lazy.command(&Command::MissionWait).unwrap();
        full.command(&Command::MissionWait).unwrap();
        let (a, b) = (on_map(&mut lazy).clone(), on_map(&mut full).clone());
        assert_eq!(
            serde_json::to_string(&a).unwrap(),
            serde_json::to_string(&b).unwrap(),
            "step {i}"
        );
        if a.end.is_some() {
            break;
        }
    }
    assert!(!on_map(&mut lazy).chatter.is_empty(), "something happened");
}

/// 设计者的例子（#462）：徐婶和宋婆婆开局认定何行者是王子，其实他是乞丐。两人都朝“王子”走，
/// 挨上了看见他的身份：徐婶改口，宋婆婆固执，不改。
#[test]
fn a_believer_sees_the_beggar_but_the_stubborn_one_does_not_change() {
    use idle_engine::data::grammar::claim::Term;
    use idle_engine::data::vocab::{Pred, Role, Statement};
    let mut e = world();
    let tile = town(&e);
    enter(&mut e, tile);
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    let c = idle_engine::data::content();
    let map = c.skirmish("town").unwrap();
    let who = |id: &str| {
        map.groups
            .iter()
            .position(|g| g.who.as_deref() == Some(id))
            .unwrap()
    };
    let (he, xu, song) = (who("pilgrim_he"), who("widow_xu"), who("granny_song"));
    let is = |tag: &str| {
        Statement::new(Pred::Is)
            .with(Role::S, Term::Noun(he as u32))
            .with(
                Role::O,
                Term::Sign(idle_engine::data::Tag::named(tag).unwrap()),
            )
    };
    let thinks = |sk: &idle_engine::mech::skirmish::Skirmish, k: usize, tag: &str| {
        sk.claims.find(&is(tag)).is_some_and(|what| {
            sk.crew
                .cast
                .lore
                .of(idle_engine::kernel::cols::Row(k as u32))
                .iter()
                .any(|h| h.fact.what == what && h.fact.holds)
        })
    };
    {
        let sk = on_map(&mut e).clone();
        assert!(thinks(&sk, xu, "prince") && thinks(&sk, song, "prince"));
    }
    let mut changed = None;
    for i in 0..400 {
        e.command(&Command::MissionWait).unwrap();
        let sk = on_map(&mut e).clone();
        if thinks(&sk, xu, "beggar") {
            changed = Some(i);
            break;
        }
    }
    assert!(changed.is_some(), "徐婶 never saw who he is");
    for _ in 0..200 {
        e.command(&Command::MissionWait).unwrap();
    }
    let sk = on_map(&mut e).clone();
    assert!(thinks(&sk, song, "prince"), "宋婆婆 is stubborn");
    assert!(!thinks(&sk, xu, "prince"));
    // 宋婆婆的见闻里还是“听说何行者是王子”；徐婶的是“看见何行者是乞丐”。
    let said = |k| idle_engine::mech::skirmish::belief_lines(map, &sk, k);
    assert!(
        said(song).iter().any(|l| l.contains("王子")),
        "{:?}",
        said(song)
    );
    assert!(
        said(xu).iter().any(|l| l.contains("乞丐")),
        "{:?}",
        said(xu)
    );
    // 改了的和没改的都记进镇上的事：徐婶“不再信”，宋婆婆看见了也“还是认定”。
    let doubts: Vec<(usize, bool)> = sk
        .chatter
        .iter()
        .filter_map(|c| match c.what {
            idle_engine::mech::state::ChatKind::Doubt { group, kept, .. } => {
                Some((group as usize, kept))
            }
            _ => None,
        })
        .collect();
    assert!(doubts.contains(&(xu, false)), "{doubts:?}");
    assert!(doubts.contains(&(song, true)), "{doubts:?}");
    assert_eq!(
        doubts.iter().filter(|d| **d == (song, true)).count(),
        1,
        "{doubts:?}"
    );
}
