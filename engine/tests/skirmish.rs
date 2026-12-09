//! 小地图战斗（#288 第 1、2 步，`data::skirmish`、`mech::skirmish`）：
//!
//! - 车轮战（大地图清剿）= 一进门就和所有组接上的那一仗 = 大地图路线上打这一格（同样几波）；
//! - 逐步走和一口气算完结果一样；走路预演（网页一格一格画）和真走的一样；
//! - 接上哪几组、按什么先后；打完记伤、打掉的组不再挡路；
//! - 走到一半存档再读，接着走结果不变；
//! - 定义的自查。

use idle_engine::data::skirmish::{GroupDef, SkirmishDef};
use idle_engine::kernel::entity::EntityId;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle;
use idle_engine::mech::field;
use idle_engine::mech::skirmish::{self, End, Refused, Site, Skirmish, Walk};
use idle_engine::mech::state::GameState;
use idle_engine::mech::{sim, unit};
use idle_engine::rules::walk;

const T0: i64 = 1_760_000_000;

fn game(seed: u64) -> GameState {
    let mut s = sim::new_game(seed, T0, "test");
    idle_engine::mech::sim::start_map(&mut s, "world").unwrap();
    s.cycle.unlocks = None;
    s
}

/// 第一支小队的人。
fn party(s: &GameState) -> Vec<EntityId> {
    let q = s.cycle.squads().next().unwrap().id;
    s.cycle.squad_fighters(q).map(|o| o.id).collect()
}

/// 一格没占、有敌人的地，和它的几波。
fn wild(s: &GameState) -> (Cell, Vec<Vec<String>>) {
    s.cycle
        .tiles()
        .find(|(i, t)| !s.cycle.is_owned(*i) && t.waves.len() >= 2)
        .map(|(i, t)| (i, t.waves.clone()))
        .expect("a wild tile with two or more waves")
}

/// 一排：入口在最左，第 k 组站在第 k+1 格、警戒 k+1 格，一进门全部接上，先后和写的一样。
/// 下面一行空地，让每组都走得到。
fn row_map(waves: &[Vec<String>]) -> SkirmishDef {
    let w = waves.len() + 1;
    SkirmishDef {
        id: "row".into(),
        name: String::new(),
        respawn_secs: 0,
        build: false,
        places: Vec::new(),
        floor: None,
        edges: Vec::new(),
        objects: Vec::new(),
        mounts: Vec::new(),
        border: 0,
        overlays: Vec::new(),
        scatter: None,
        lights: Vec::new(),
        edge_ix: Vec::new(),
        obj_ix: Vec::new(),
        solid_ix: Vec::new(),
        rows: vec![format!("E{}", ".".repeat(w - 1)), ".".repeat(w)],
        groups: waves
            .iter()
            .enumerate()
            .map(|(k, f)| GroupDef {
                loot: Default::default(),
                who: None,
                name: String::new(),
                labels: Vec::new(),
                seek: Vec::new(),
                believes: Vec::new(),
                shop: None,
                home: None,
                at: [k as i32 + 1, 0],
                foes: f.clone(),
                alert: k as i32 + 1,
                act: Default::default(),
                route: vec![],
                faction: None,
                mods: vec![],
            })
            .collect(),
    }
}

fn report_json(input: &battle::report::BattleInput) -> String {
    serde_json::to_string(&battle::simulate(input)).unwrap()
}

#[test]
fn the_gauntlet_is_the_big_map_fight_and_meeting_everyone_at_the_door() {
    for seed in [1, 7, 42] {
        let s = game(seed);
        let (tile, waves) = wild(&s);
        let map = row_map(&waves);
        assert!(map.check(|_| true).is_empty(), "{:?}", map.check(|_| true));
        let who = party(&s);

        // 大地图路线上打这一格：同一队人、这一格的几波。
        let specs: Vec<_> = who
            .iter()
            .filter_map(|id| s.cycle.fighter(id.0))
            .filter_map(|o| unit::entering(&unit::fielded(&s.cycle, o), &o.fighter().hurt()))
            .collect();
        let big = field::tile_battle(&s, &specs, tile, false);
        let gauntlet = skirmish::gauntlet(&s, &map, Site::Tile(tile), &who);
        assert_eq!(report_json(&gauntlet), report_json(&big), "seed {seed}");

        // 进门就全部接上：同一仗。
        let mut sk = Skirmish::new(&s, &map, Site::Tile(tile), &who);
        skirmish::enter_on(&s, &map, &mut sk, 0).unwrap();
        assert_eq!(sk.fights.len(), 1);
        let f = &sk.fights[0];
        assert_eq!(f.groups, (0..waves.len() as u16).collect::<Vec<_>>());
        assert_eq!(
            serde_json::to_string(&f.outcome).unwrap(),
            serde_json::to_string(&battle::simulate(&gauntlet).outcome).unwrap()
        );
        let won = battle::simulate(&gauntlet).won();
        assert_eq!(sk.end, Some(if won { End::Cleared } else { End::Lost }));
        assert_eq!(sk.steps, 1, "进门算一步");
    }
}

/// 一张有墙的图：入口在左下，三组敌人。
///
/// ```text
/// .....#...
/// ..a..#.b.
/// .....#...
/// ...###...
/// .........
/// E....c...
/// ```
fn walled() -> SkirmishDef {
    SkirmishDef {
        id: "walled".into(),
        name: String::new(),
        respawn_secs: 0,
        build: false,
        places: Vec::new(),
        floor: None,
        edges: Vec::new(),
        objects: Vec::new(),
        mounts: Vec::new(),
        border: 0,
        overlays: Vec::new(),
        scatter: None,
        lights: Vec::new(),
        edge_ix: Vec::new(),
        obj_ix: Vec::new(),
        solid_ix: Vec::new(),
        rows: vec![
            ".....#...".into(),
            ".....#...".into(),
            ".....#...".into(),
            "...###...".into(),
            ".........".into(),
            "E........".into(),
        ],
        groups: vec![],
    }
}

fn foes_of(s: &GameState) -> Vec<Vec<String>> {
    // 只留近战的敌人：这些测试看的是贴身开打（远程的开打另有测试）。
    let (tile, waves) = wild(s);
    let melee = |id: &String| !ranged(s, tile, id);
    let all: Vec<String> = waves
        .iter()
        .flatten()
        .filter(|f| melee(f))
        .cloned()
        .collect();
    waves
        .into_iter()
        .map(|w| {
            let w: Vec<String> = w.into_iter().filter(|f| melee(f)).collect();
            if w.is_empty() {
                vec![all[0].clone()]
            } else {
                w
            }
        })
        .collect()
}

/// 这个敌人有没有远程技能。
fn ranged(s: &GameState, tile: Cell, id: &str) -> bool {
    skirmish::foe_spec(s, Site::Tile(tile), id)
        .skills
        .iter()
        .any(|k| {
            idle_engine::data::content()
                .skills
                .get(k)
                .is_some_and(|d| d.range == idle_engine::data::Range::Ranged)
        })
}

fn with_groups(foes: &[Vec<String>]) -> SkirmishDef {
    let mut m = walled();
    m.groups = vec![
        GroupDef {
            loot: Default::default(),
            who: None,
            name: String::new(),
            labels: Vec::new(),
            seek: Vec::new(),
            believes: Vec::new(),
            shop: None,
            home: None,
            at: [2, 1],
            foes: foes[0].clone(),
            alert: 0,
            act: Default::default(),
            route: vec![],
            faction: None,
            mods: vec![],
        },
        GroupDef {
            loot: Default::default(),
            who: None,
            name: String::new(),
            labels: Vec::new(),
            seek: Vec::new(),
            believes: Vec::new(),
            shop: None,
            home: None,
            at: [7, 1],
            foes: foes[1 % foes.len()].clone(),
            alert: 0,
            act: Default::default(),
            route: vec![],
            faction: None,
            mods: vec![],
        },
        GroupDef {
            loot: Default::default(),
            who: None,
            name: String::new(),
            labels: Vec::new(),
            seek: Vec::new(),
            believes: Vec::new(),
            shop: None,
            home: None,
            at: [5, 5],
            foes: foes[0].clone(),
            alert: 5,
            act: Default::default(),
            route: vec![],
            faction: None,
            mods: vec![],
        },
    ];
    m
}

#[test]
fn who_joins_a_fight() {
    let s = game(3);
    let m = with_groups(&foes_of(&s));
    let g = m.grid();
    let all = vec![true; 3];
    let at = |x, y| g.idx(x, y).unwrap();
    // 不挨着谁：不打。
    assert!(skirmish::engaged(&m, &all, at(0, 5)).is_empty());
    // 只在 c 的警戒范围里、不挨着：不打。
    assert!(skirmish::engaged(&m, &all, at(3, 4)).is_empty());
    // 挨着 a：只有 a（c 离得远）。
    assert_eq!(skirmish::engaged(&m, &all, at(2, 2)), vec![0]);
    // 挨着 c：c 打头。
    assert_eq!(skirmish::engaged(&m, &all, at(4, 5)), vec![2]);
    // 挨着 b，又在 c 的警戒范围里：b 打头，c 跟着。
    assert_eq!(skirmish::engaged(&m, &all, at(7, 2)), vec![1, 2]);
    // c 没了以后只剩 b。
    assert_eq!(
        skirmish::engaged(&m, &[true, true, false], at(7, 2)),
        vec![1]
    );
}

#[test]
fn walls_and_foes_block_the_way() {
    let s = game(3);
    let m = with_groups(&foes_of(&s));
    assert!(m.check(|_| true).is_empty(), "{:?}", m.check(|_| true));
    let g = m.grid();
    let mut sk = Skirmish::new(&s, &m, Site::Tile(0), &party(&s));
    sk.at = Some(g.idx(0, 5).unwrap());
    // 去右上角：绕过墙，不穿过站着敌人的格子。
    let path = skirmish::path_to(&m, &sk, g.idx(8, 0).unwrap()).unwrap();
    for c in &path {
        assert_ne!(
            m.ground(*c as Cell),
            idle_engine::data::skirmish::Ground::Wall
        );
        assert!((0..3).all(|k| m.cell(k) != Some(*c as Cell)));
    }
    // 走不进敌人站的格子。
    assert_eq!(
        skirmish::path_to(&m, &sk, m.cell(2).unwrap()),
        Err(Refused::NoWay)
    );
}

#[test]
fn leaping_matches_walking() {
    for seed in [3, 11] {
        let s = game(seed);
        let m = with_groups(&foes_of(&s));
        let (tile, _) = wild(&s);
        let g = m.grid();
        let mut base = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
        skirmish::enter_on(&s, &m, &mut base, 0).unwrap();
        let w = Walk {
            state: &s,
            map: &m,
            reports: None,
        };
        let mut quiet = 0;
        for target in g.all() {
            let Ok(path) = skirmish::path_to(&m, &base, target) else {
                continue;
            };
            assert!(walk::leap_agrees(&w, &base, &path, |a, b| a.0 == b.0));
            quiet += usize::from(walk::Leap::quiet(&w, &base, &path));
        }
        assert!(quiet > 10, "一口气算完的路要够多才算验证过（{quiet}）");
    }
}

#[test]
fn the_walk_preview_is_the_walk() {
    for seed in [3, 5, 11] {
        let s = game(seed);
        let m = with_groups(&foes_of(&s));
        let (tile, _) = wild(&s);
        let mut base = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
        skirmish::enter_on(&s, &m, &mut base, 0).unwrap();
        let mut fights = 0;
        for target in m.grid().all() {
            let Ok((path, stop)) = skirmish::preview_walk(&s, &m, &base, target) else {
                assert!(skirmish::path_to(&m, &base, target).is_err());
                continue;
            };
            let mut sk = base.clone();
            let n = skirmish::walk_to_on(&s, &m, &mut sk, target).unwrap();
            assert_eq!(n, path.len(), "走的格数");
            assert_eq!(sk.at, path.last().copied(), "停在预演的最后一格");
            assert_eq!(sk.fights.len(), usize::from(stop.is_some()), "预演说打才打");
            if let Some(k) = stop {
                assert_eq!(k + 1, path.len(), "打完就停在那一格");
                fights += 1;
            }
        }
        assert!(fights > 0, "要有路上开打的情形才算验证过");
    }
}

#[test]
fn a_fight_on_the_way_stops_the_squad_and_wounds_it() {
    let s = game(5);
    let m = with_groups(&foes_of(&s));
    let (tile, _) = wild(&s);
    let g = m.grid();
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    assert!(sk.fights.is_empty(), "门口不挨着谁");
    // 往右走过 c 旁边：在挨着 c 的那一格停下打 c，没走到终点。
    let n = skirmish::walk_to_on(&s, &m, &mut sk, g.idx(8, 4).unwrap()).unwrap();
    let at = sk.at.unwrap();
    assert_eq!(g.manhattan(at, m.cell(2).unwrap()), 1);
    assert_ne!(at, g.idx(8, 4).unwrap());
    assert_eq!(sk.steps as usize, 1 + n);
    assert_eq!(sk.fights.len(), 1);
    assert_eq!(sk.fights[0].groups, vec![2]);
    let won = matches!(sk.end, None | Some(End::Cleared));
    if won {
        assert!(!sk.alive(2), "打赢的组没了");
        assert!(
            sk.hurt.iter().any(|(_, h)| h.damage > 0 || h.down),
            "打完有人掉血"
        );
        // 没了的组不再挡路：能走到它站过的格子。
        assert!(skirmish::path_to(&m, &sk, m.cell(2).unwrap()).is_ok());
    } else {
        assert_eq!(sk.end, Some(End::Lost));
        assert_eq!(
            skirmish::walk_to_on(&s, &m, &mut sk, g.idx(0, 0).unwrap()),
            Err(Refused::Over)
        );
    }
}

#[test]
fn saving_midway_changes_nothing() {
    let s = game(9);
    let m = with_groups(&foes_of(&s));
    let (tile, _) = wild(&s);
    let g = m.grid();
    let route = [
        g.idx(2, 4).unwrap(),
        g.idx(4, 4).unwrap(),
        g.idx(8, 2).unwrap(),
    ];
    let run = |save_after: Option<usize>| {
        let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
        skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
        for (k, &t) in route.iter().enumerate() {
            let _ = skirmish::walk_to_on(&s, &m, &mut sk, t);
            if save_after == Some(k) {
                let text = serde_json::to_string(&sk).unwrap();
                sk = serde_json::from_str(&text).unwrap();
            }
        }
        sk
    };
    let plain = run(None);
    for k in 0..route.len() {
        assert_eq!(run(Some(k)), plain);
    }
}

#[test]
fn checks_catch_bad_maps() {
    let s = game(3);
    let foes = foes_of(&s);
    let enemy = |id: &str| idle_engine::data::content().enemies.contains_key(id);
    assert!(with_groups(&foes).check(enemy).is_empty());

    let mut m = with_groups(&foes);
    m.rows[5] = ".........".into();
    m.rows[2] = "..E..#...".into();
    let e = m.check(enemy);
    assert!(e.iter().any(|x| x.contains("not on the edge")), "{e:?}");

    let mut m = with_groups(&foes);
    m.groups[1].at = [5, 0];
    assert!(m.check(enemy).iter().any(|x| x.contains("floor")));

    let mut m = with_groups(&foes);
    m.groups[0].foes = vec!["nobody".into()];
    assert!(m.check(enemy).iter().any(|x| x.contains("no enemy nobody")));

    // 被墙围住、走不到的组。
    let mut m = with_groups(&foes);
    m.rows[0] = "....##...".into();
    m.rows[1] = "...#.#...".into();
    m.rows[2] = "....##...".into();
    m.groups[0].at = [4, 1];
    assert!(m
        .check(enemy)
        .iter()
        .any(|x| x.contains("cannot be reached")));
}

#[test]
fn the_small_maps_in_content_check_out() {
    let c = idle_engine::data::content();
    for m in &c.skirmishes {
        let errs = m.check(|id| c.enemies.contains_key(id));
        assert!(errs.is_empty(), "{errs:?}");
    }
}

/// 网页和文字版的“打完预计”（`Engine::walk_after`）和真走完全一样：营救任务从门口一组一组打，
/// 每一趟预计的站位、血和打掉的组都等于真走以后的视图；最后一趟任务结束，预计里所有组都打掉了。
#[test]
fn walk_after_is_what_the_walk_does() {
    use idle_engine::client::api::Engine;
    use idle_engine::mech::intent::Command;
    let mut e = Engine::scene("rescue_door", 1_700_000_000, "test").unwrap();
    let sk = |e: &mut Engine| e.view().missions.on.and_then(|o| o.skirmish);
    let door = sk(&mut e).unwrap().entrances[0].cell;
    let after = e.walk_after(door).unwrap();
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    assert_eq!(after.at, sk(&mut e).unwrap().at);
    for _ in 0..8 {
        let now = sk(&mut e).unwrap();
        let Some(goal) = now
            .groups
            .iter()
            .find_map(|g| g.approach.as_ref().map(|a| a.cell))
        else {
            break;
        };
        let after = e.walk_after(goal).unwrap();
        let reports = e.walk_fights(goal);
        assert_eq!(reports.len(), 1, "走向一组：路上打一仗，留一份战报");
        assert_eq!(reports[0].won(), after.last_fight.as_ref().unwrap().won);
        assert!(!reports[0].log.is_empty(), "战报带过程，网页才能回放");
        e.command(&Command::MissionWalk { cell: goal }).unwrap();
        match sk(&mut e) {
            Some(real) => {
                assert_eq!(after.at, real.at, "站位");
                let hp = |v: &idle_engine::client::view::SkirmishView| {
                    v.party
                        .iter()
                        .map(|p| (p.id, p.hp, p.down))
                        .collect::<Vec<_>>()
                };
                assert_eq!(hp(&after), hp(&real), "每人的血");
                let alive = |v: &idle_engine::client::view::SkirmishView| {
                    v.groups.iter().map(|g| g.alive).collect::<Vec<_>>()
                };
                assert_eq!(alive(&after), alive(&real), "打掉的组");
            }
            None => {
                assert!(
                    after.groups.iter().all(|g| !g.alive),
                    "任务打完：预计里组都打掉了"
                );
                return;
            }
        }
    }
    panic!("营救任务应当几趟就打完");
}

/// 第三轮（12-07）：会走的敌人。一张空场，入口在左下；a 守点、b 沿一条路巡逻、c 追猎。
///
/// ```text
/// ...........
/// .a.....b...
/// ...........
/// ...........
/// ........c..
/// E..........
/// ```
fn moving_map(foes: &[Vec<String>]) -> SkirmishDef {
    use idle_engine::data::skirmish::Act;
    let mut m = SkirmishDef {
        id: "moving".into(),
        name: String::new(),
        respawn_secs: 0,
        build: false,
        places: Vec::new(),
        floor: None,
        edges: Vec::new(),
        objects: Vec::new(),
        mounts: Vec::new(),
        border: 0,
        overlays: Vec::new(),
        scatter: None,
        lights: Vec::new(),
        edge_ix: Vec::new(),
        obj_ix: Vec::new(),
        solid_ix: Vec::new(),
        rows: vec![
            "...........".into(),
            "...........".into(),
            "...........".into(),
            "...........".into(),
            "...........".into(),
            "E..........".into(),
        ],
        groups: vec![],
    };
    let grp = |at: [i32; 2], k: usize, alert: i32, act: Act, route: Vec<[i32; 2]>| GroupDef {
        loot: Default::default(),
        who: None,
        name: String::new(),
        labels: Vec::new(),
        seek: Vec::new(),
        believes: Vec::new(),
        shop: None,
        home: None,
        at,
        foes: foes[k % foes.len()].clone(),
        alert,
        act,
        route,
        faction: None,
        mods: vec![],
    };
    m.groups = vec![
        grp([1, 1], 0, 1, Act::Guard, vec![]),
        grp([7, 1], 1, 2, Act::Patrol, vec![[9, 1], [9, 3]]),
        grp([8, 4], 0, 3, Act::Hunt, vec![]),
    ];
    m
}

#[test]
fn guards_never_move_and_leave_no_trace() {
    // 全是守点的图：谁也不挪地方、不被惊动。
    let s = game(5);
    let m = with_groups(&foes_of(&s));
    let (tile, _) = wild(&s);
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    skirmish::walk_to_on(&s, &m, &mut sk, m.grid().idx(4, 4).unwrap()).unwrap();
    for k in 0..m.groups.len() {
        assert_eq!(skirmish::group_at(&m, &sk, k), m.cell(k));
        assert!(!skirmish::roused(&sk, k));
    }
    assert!(!skirmish::moving(&m));
}

#[test]
fn a_patrol_walks_its_route_and_a_hunter_waits_until_roused() {
    let s = game(5);
    let m = moving_map(&foes_of(&s));
    let g = m.grid();
    let (tile, _) = wild(&s);
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    // 进门那一步：巡逻的 b 往第一个点走了一格，追猎的 c 离得远没惊动，守点的 a 不动。
    assert_eq!(skirmish::group_at(&m, &sk, 0), g.idx(1, 1));
    assert_eq!(skirmish::group_at(&m, &sk, 1), g.idx(8, 1));
    assert_eq!(skirmish::group_at(&m, &sk, 2), g.idx(8, 4));
    assert!(!skirmish::roused(&sk, 2));
    // 等三回合：b 到了路线的第一个点 (9,1)，再走到第二个点 (9,3)。
    for _ in 0..3 {
        skirmish::wait_on(&s, &m, &mut sk).unwrap();
    }
    assert_eq!(skirmish::group_at(&m, &sk, 1), g.idx(9, 3));
    assert_eq!(sk.steps, 4);
    assert!(sk.fights.is_empty());
}

#[test]
fn a_roused_hunter_stops_the_walk_then_closes_in_and_fights() {
    let s = game(5);
    let m = moving_map(&foes_of(&s));
    let g = m.grid();
    let (tile, _) = wild(&s);
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    // 往右走：进了 c 的警戒范围（三格）就停下，没走到终点，也还没打。
    let goal = g.idx(10, 5).unwrap();
    let plan = skirmish::plan(&s, &m, &sk, goal).unwrap();
    skirmish::walk_to_on(&s, &m, &mut sk, goal).unwrap();
    assert!(skirmish::roused(&sk, 2), "c 被惊动");
    assert_ne!(sk.at, Some(goal), "惊动了就停下");
    assert_eq!(
        plan.roused_at.map(|k| plan.path[k]),
        sk.at,
        "预演停在同一格"
    );
    // 原地等：c 一回合靠近一格，挨上就打。
    let mut waited = 0;
    while sk.fights.is_empty() && waited < 6 {
        skirmish::wait_on(&s, &m, &mut sk).unwrap();
        waited += 1;
    }
    assert_eq!(sk.fights.len(), 1, "追上来打了一仗");
    assert!(sk.fights[0].groups.contains(&2));
}

#[test]
fn the_plan_is_the_walk_when_foes_move() {
    for seed in [3, 5, 11] {
        let s = game(seed);
        let m = moving_map(&foes_of(&s));
        let (tile, _) = wild(&s);
        let mut base = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
        skirmish::enter_on(&s, &m, &mut base, 0).unwrap();
        let (mut fights, mut rousings) = (0, 0);
        for target in m.grid().all() {
            let Ok(plan) = skirmish::plan(&s, &m, &base, target) else {
                continue;
            };
            let mut sk = base.clone();
            let n = skirmish::walk_to_on(&s, &m, &mut sk, target).unwrap();
            assert_eq!(n, plan.path.len(), "走的格数");
            assert_eq!(sk.at, plan.path.last().copied(), "停在预演的最后一格");
            assert_eq!(
                sk.fights.len(),
                usize::from(plan.fight_at.is_some()),
                "预演说打才打"
            );
            assert_eq!(plan.foes.len(), plan.path.len(), "每走一格记一次敌人站位");
            if plan.fight_at.is_none() {
                let now: Vec<Cell> = (0..m.groups.len())
                    .map(|k| skirmish::group_at(&m, &sk, k).unwrap())
                    .collect();
                assert_eq!(plan.foes.last(), Some(&now), "敌人站位和真走一样");
            }
            fights += usize::from(plan.fight_at.is_some());
            rousings += usize::from(plan.roused_at.is_some());
        }
        assert!(
            fights > 0 && rousings > 0,
            "开打和惊动都要验证到（{fights}、{rousings}）"
        );
    }
}

/// 地形（第三轮第 3 步）：积水、毒雾双方都挂，废墟只给站在上面的一方；同一种地形只算一次。
#[test]
fn terrain_puts_start_tags_on_who_stands_there() {
    use idle_engine::data::content;
    let m = SkirmishDef {
        id: "ground".into(),
        name: String::new(),
        respawn_secs: 0,
        build: false,
        places: Vec::new(),
        floor: None,
        edges: Vec::new(),
        objects: Vec::new(),
        mounts: Vec::new(),
        border: 0,
        overlays: Vec::new(),
        scatter: None,
        lights: Vec::new(),
        edge_ix: Vec::new(),
        obj_ix: Vec::new(),
        solid_ix: Vec::new(),
        rows: vec!["E~~^%.".into()],
        groups: vec![],
    };
    assert!(m.check(|_| true).is_empty());
    let tag = |id: &str| {
        content()
            .terrain(match id {
                "water" => '~',
                "ruins" => '^',
                _ => '%',
            })
            .unwrap()
            .clone()
    };
    let (water, ruins, poison) = (tag("water"), tag("ruins"), tag("poison"));
    let g = m.grid();
    let s = game(1);
    let (tile, _) = wild(&s);
    let mut sk0 = Skirmish::new(&s, &m, Site::Tile(tile), &[]);
    let at = |x| g.idx(x, 0).unwrap();
    let (water, ruins, poison) = (
        skirmish::terrain_gives(&water),
        skirmish::terrain_gives(&ruins),
        skirmish::terrain_gives(&poison),
    );
    // 两格都是积水：只挂一次。
    let (a, e) = skirmish::ground_tags(&m, &mut sk0, at(1), at(2));
    assert_eq!(a, water.0);
    assert_eq!(e, water.0);
    // 我方站废墟、敌人站毒雾：毒雾双方挂，废墟只给我方。
    let (a, e) = skirmish::ground_tags(&m, &mut sk0, at(3), at(4));
    let mut want_a = poison.0.clone();
    want_a.extend(ruins.1.iter().copied());
    assert_eq!(a, want_a);
    assert_eq!(e, poison.0);
    // 空地上什么也没有。
    let (a, e) = skirmish::ground_tags(&m, &mut sk0, at(5), at(5));
    assert!(a.is_empty() && e.is_empty());
}

/// 掠食和互打（第三轮第 3 步）：
///
/// ```text
/// E.........
/// ..........
/// ..g....n..
/// ..........
/// .......h..
/// ```
///
/// 帮派的掠食组 g 朝巢穴的守点组 n 走，挨上就打；输的一组没了，赢的带着伤留下；附近追猎的 h
/// 听见了朝那一格走。预演和真走一样。
#[test]
fn a_predator_seeks_the_other_faction_and_they_fight_it_out() {
    use idle_engine::data::skirmish::Act;
    use idle_engine::data::Tag;
    for seed in [3, 5, 11] {
        let s = game(seed);
        let foes = foes_of(&s);
        let grp = |at: [i32; 2], k: usize, alert: i32, act: Act, faction: Option<Tag>| GroupDef {
            loot: Default::default(),
            who: None,
            name: String::new(),
            labels: Vec::new(),
            seek: Vec::new(),
            believes: Vec::new(),
            shop: None,
            home: None,
            at,
            foes: foes[k % foes.len()].clone(),
            alert,
            act,
            route: vec![],
            faction,
            mods: vec![],
        };
        let m = SkirmishDef {
            id: "brawl".into(),
            name: String::new(),
            respawn_secs: 0,
            build: false,
            places: Vec::new(),
            floor: None,
            edges: Vec::new(),
            objects: Vec::new(),
            mounts: Vec::new(),
            border: 0,
            overlays: Vec::new(),
            scatter: None,
            lights: Vec::new(),
            edge_ix: Vec::new(),
            obj_ix: Vec::new(),
            solid_ix: Vec::new(),
            rows: vec![
                "E.........".into(),
                "..........".into(),
                "..........".into(),
                "..........".into(),
                "..........".into(),
            ],
            groups: vec![
                grp([2, 2], 0, 1, Act::Prey, Tag::named("gang")),
                grp([7, 2], 1, 1, Act::Guard, Tag::named("nest")),
                grp([7, 4], 0, 1, Act::Hunt, Tag::named("nest")),
            ],
        };
        assert!(m.check(|_| true).is_empty());
        let (tile, _) = wild(&s);
        let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
        skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
        let mut waited = 0;
        while sk.brawls.is_empty() && waited < 10 {
            skirmish::wait_on(&s, &m, &mut sk).unwrap();
            waited += 1;
        }
        assert_eq!(sk.brawls.len(), 1, "seed {seed}: g 走过去和 n 打了一仗");
        let b = &sk.brawls[0];
        assert_eq!((b.at, b.with), (0, 1));
        let loser = if b.winner == 0 { 1 } else { 0 };
        assert!(!sk.alive(loser) && sk.alive(b.winner as usize));
        assert!(sk.fights.is_empty(), "敌人之间的仗不算小队打的");
        let hurt = skirmish::foe_hurt(&sk, b.winner as usize);
        assert_eq!(hurt.len(), m.groups[b.winner as usize].foes.len());
        // 赢的一组带着伤（打了一仗总有人掉血或倒下）。
        assert!(hurt.iter().any(|&d| d != 0), "seed {seed}: {hurt:?}");
        // h 和 g 不是一家但 h 不掠食：它听见了打架，朝那一格走。
        if b.winner == 0 {
            assert_eq!(sk.heard(2), skirmish::group_at(&m, &sk, 0));
        }
        // 预演和真走一样：从现在起往右下走。
        let target = m.grid().idx(4, 4).unwrap();
        if let Ok(plan) = skirmish::plan(&s, &m, &sk, target) {
            let mut real = sk.clone();
            skirmish::walk_to_on(&s, &m, &mut real, target).unwrap();
            assert_eq!(plan.path.last().copied(), real.at, "seed {seed}");
        }
    }
}

/// 第三轮第 3 步后半：亮、趋光、怕光、群聚、快慢。
///
/// ```text
/// E...........
/// ............
/// ...*........      * 路灯，照亮两格以内
/// ............
/// ..........f.      f 怕光追猎（快）  s 趋光（慢）
/// .........s..
/// ```
#[test]
fn light_swarm_and_speed_change_how_groups_walk() {
    use idle_engine::data::skirmish::{Act, Mod};
    use idle_engine::data::Tag;
    let s = game(5);
    let foes = foes_of(&s);
    let grp = |at: [i32; 2], act: Act, alert: i32, mods: Vec<Mod>, faction: Option<Tag>| GroupDef {
        loot: Default::default(),
        who: None,
        name: String::new(),
        labels: Vec::new(),
        seek: Vec::new(),
        believes: Vec::new(),
        shop: None,
        home: None,
        at,
        foes: foes[0].clone(),
        alert,
        act,
        route: vec![],
        faction,
        mods,
    };
    let rows = vec![
        "E...........".to_string(),
        "............".to_string(),
        "...*........".to_string(),
        "............".to_string(),
        "............".to_string(),
        "............".to_string(),
    ];
    let (tile, _) = wild(&s);
    // 趋光（慢）：隔一回合走一格，走到亮处停下。
    let m = SkirmishDef {
        id: "light".into(),
        name: String::new(),
        respawn_secs: 0,
        build: false,
        places: Vec::new(),
        floor: None,
        edges: Vec::new(),
        objects: Vec::new(),
        mounts: Vec::new(),
        border: 0,
        overlays: Vec::new(),
        scatter: None,
        lights: Vec::new(),
        edge_ix: Vec::new(),
        obj_ix: Vec::new(),
        solid_ix: Vec::new(),
        rows: rows.clone(),
        groups: vec![grp([9, 5], Act::Lightseek, 0, vec![Mod::Slow], None)],
    };
    assert!(m.check(|_| true).is_empty());
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    let start = skirmish::group_at(&m, &sk, 0).unwrap();
    let mut moves = 0;
    for _ in 0..30 {
        let before = skirmish::group_at(&m, &sk, 0).unwrap();
        skirmish::wait_on(&s, &m, &mut sk).unwrap();
        if skirmish::group_at(&m, &sk, 0).unwrap() != before {
            moves += 1;
        }
    }
    let lit = skirmish::light_mask(&m, &sk);
    let end = skirmish::group_at(&m, &sk, 0).unwrap();
    assert!(lit[end as usize], "趋光的组停在亮处");
    assert!(!lit[start as usize]);
    let g = m.grid();
    assert_eq!(moves as i32, g.manhattan(start, end), "一步一格、不绕路");

    // 怕光追猎（快）：小队站在灯下，它追过来但不进亮格；一回合走两格。
    let m = SkirmishDef {
        id: "fear".into(),
        name: String::new(),
        respawn_secs: 0,
        build: false,
        places: Vec::new(),
        floor: None,
        edges: Vec::new(),
        objects: Vec::new(),
        mounts: Vec::new(),
        border: 0,
        overlays: Vec::new(),
        scatter: None,
        lights: Vec::new(),
        edge_ix: Vec::new(),
        obj_ix: Vec::new(),
        solid_ix: Vec::new(),
        rows: rows.clone(),
        groups: vec![grp(
            [10, 4],
            Act::Hunt,
            20,
            vec![Mod::Lightfear, Mod::Fast],
            None,
        )],
    };
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    sk.at = Some(g.idx(3, 2).unwrap());
    let before = skirmish::group_at(&m, &sk, 0).unwrap();
    skirmish::wait_on(&s, &m, &mut sk).unwrap();
    let after = skirmish::group_at(&m, &sk, 0).unwrap();
    assert_eq!(g.manhattan(before, after), 2, "快的一回合走两格");
    for _ in 0..10 {
        skirmish::wait_on(&s, &m, &mut sk).unwrap();
    }
    let lit = skirmish::light_mask(&m, &sk);
    let at = skirmish::group_at(&m, &sk, 0).unwrap();
    assert!(!lit[at as usize], "怕光的不进灯下");
    assert!(sk.fights.is_empty(), "站在灯下它够不着");

    // 群聚：同一家的两组走到一起，打其中一组，另一组一起上（警戒范围外也算）。
    let m = SkirmishDef {
        id: "swarm".into(),
        name: String::new(),
        respawn_secs: 0,
        build: false,
        places: Vec::new(),
        floor: None,
        edges: Vec::new(),
        objects: Vec::new(),
        mounts: Vec::new(),
        border: 0,
        overlays: Vec::new(),
        scatter: None,
        lights: Vec::new(),
        edge_ix: Vec::new(),
        obj_ix: Vec::new(),
        solid_ix: Vec::new(),
        rows: rows.clone(),
        groups: vec![
            grp([6, 4], Act::Swarm, 4, vec![], Tag::named("nest")),
            grp([10, 4], Act::Guard, 0, vec![], Tag::named("nest")),
        ],
    };
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    for _ in 0..4 {
        skirmish::wait_on(&s, &m, &mut sk).unwrap();
    }
    let (a, b) = (
        skirmish::group_at(&m, &sk, 0).unwrap(),
        skirmish::group_at(&m, &sk, 1).unwrap(),
    );
    assert_eq!(g.manhattan(a, b), 1, "群聚的组走到同一家旁边");
    let next_to_b = g.neighbors(b).find(|&c| c != a).unwrap();
    let joined = skirmish::contact(&m, &sk, next_to_b);
    assert_eq!(joined.len(), 2, "挨上一组，另一组一起上：{joined:?}");
}

#[test]
fn thrown_items_stun_lure_and_poison() {
    let s = game(5);
    let m = moving_map(&foes_of(&s));
    let g = m.grid();
    let (tile, _) = wild(&s);
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    sk.kit = vec![
        ("flashbang".into(), 1),
        ("decoy".into(), 1),
        ("poison".into(), 1),
    ];
    let at = sk.at.unwrap();
    // 没带的、扔不到的、扔到墙外的都不行，也不花回合。
    let steps = sk.steps;
    assert_eq!(
        skirmish::use_kit_on(&s, &m, &mut sk, "mine", at, None).err(),
        Some(Refused::NoItem)
    );
    let far = g.idx(10, 0).unwrap();
    assert_eq!(
        skirmish::use_kit_on(&s, &m, &mut sk, "decoy", far, None).err(),
        Some(Refused::OutOfReach)
    );
    assert_eq!(sk.steps, steps);

    // 走近追猎的 c，惊动它；闪光弹扔到它脚下：照亮，它这一回合不动。
    skirmish::walk_to_on(&s, &m, &mut sk, g.idx(10, 5).unwrap()).unwrap();
    assert!(skirmish::roused(&sk, 2));
    let c = skirmish::group_at(&m, &sk, 2).unwrap();
    assert!(g.manhattan(sk.at.unwrap(), c) > 1, "还没挨上");
    {
        skirmish::use_kit_on(&s, &m, &mut sk, "flashbang", c, None).unwrap();
        assert_eq!(skirmish::group_at(&m, &sk, 2), Some(c), "晃住了不动");
        assert!(skirmish::stunned(&sk, 2));
        assert!(skirmish::light_mask(&m, &sk)[c as usize], "落点亮了");
        assert!(sk.kit.iter().all(|(i, _)| i != "flashbang"), "用掉了");
    }

    // 诱饵：放在离它更远、离小队也远的一格，追猎的去追诱饵。
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    sk.kit = vec![("decoy".into(), 1), ("poison".into(), 1)];
    skirmish::walk_to_on(&s, &m, &mut sk, g.idx(10, 5).unwrap()).unwrap();
    assert!(skirmish::roused(&sk, 2));
    let me = sk.at.unwrap();
    // 诱饵放在小队上方，追猎的不再朝小队挤过来。
    let lure = g.idx(me as i32 % g.w + 1, me as i32 / g.w - 4).unwrap();
    {
        let before = skirmish::group_at(&m, &sk, 2).unwrap();
        skirmish::use_kit_on(&s, &m, &mut sk, "decoy", lure, None).unwrap();
        let after = skirmish::group_at(&m, &sk, 2).unwrap();
        assert!(
            g.manhattan(after, lure) < g.manhattan(before, lure),
            "朝诱饵走"
        );
        assert_eq!(sk.marks.len(), 1);
    }

    // 毒瓶：落点和相邻四格变成毒雾，过了回合数就散。
    let spot = sk.at.unwrap();
    skirmish::use_kit_on(&s, &m, &mut sk, "poison", spot, None).unwrap();
    assert_eq!(
        skirmish::terrain_at(&m, &sk, spot).map(|t| t.id.as_str()),
        Some("poison")
    );
    for _ in 0..6 {
        if sk.end.is_some() {
            break;
        }
        let _ = skirmish::wait_on(&s, &m, &mut sk);
    }
    if sk.end.is_none() {
        assert_eq!(skirmish::terrain_at(&m, &sk, spot), None, "毒雾散了");
    }
}

#[test]
fn camp_buildings_bar_light_and_mend() {
    let s = game(5);
    let m = moving_map(&foes_of(&s));
    let g = m.grid();
    let (tile, _) = wild(&s);
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    sk.kit = vec![
        ("barricade".into(), 1),
        ("campfire".into(), 1),
        ("tent".into(), 1),
    ];
    let at = sk.at.unwrap();
    // 不能放在自己脚下。
    assert_eq!(
        skirmish::use_kit_on(&s, &m, &mut sk, "tent", at, None).err(),
        Some(Refused::Taken)
    );
    // 路障：那一格走不过去。
    let up = g.idx(0, 4).unwrap();
    assert!(skirmish::path_to(&m, &sk, up).is_ok());
    skirmish::use_kit_on(&s, &m, &mut sk, "barricade", up, None).unwrap();
    assert!(skirmish::barred(&sk, up));
    assert!(skirmish::path_to(&m, &sk, up).is_err(), "路障挡路");
    // 篝火：一直亮。
    let right = g.idx(1, 5).unwrap();
    skirmish::use_kit_on(&s, &m, &mut sk, "campfire", right, None).unwrap();
    // 医疗帐篷：挨着它待机，伤回一些。
    sk.kit.push(("tent".into(), 1));
    skirmish::walk_to_on(&s, &m, &mut sk, g.idx(3, 5).unwrap()).unwrap();
    let tent = g.idx(3, 4).unwrap();
    skirmish::use_kit_on(&s, &m, &mut sk, "tent", tent, None).unwrap();
    let id = sk.hurt[0].0;
    sk.hurt[0].1.damage = 40;
    skirmish::wait_on(&s, &m, &mut sk).unwrap();
    let left = sk.hurt.iter().find(|(i, _)| *i == id).unwrap().1.damage;
    assert_eq!(left, 25, "回了帐篷写的血量");
    for _ in 0..8 {
        if sk.end.is_some() {
            break;
        }
        let _ = skirmish::wait_on(&s, &m, &mut sk);
    }
    assert!(skirmish::light_mask(&m, &sk)[right as usize], "篝火一直亮");
}

#[test]
fn a_coward_runs_and_a_curious_one_comes_to_look() {
    use idle_engine::data::skirmish::Mod;
    let s = game(5);
    let mut m = moving_map(&foes_of(&s));
    let g = m.grid();
    m.groups[2].mods = vec![Mod::Coward];
    let (tile, _) = wild(&s);
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    skirmish::walk_to_on(&s, &m, &mut sk, g.idx(10, 5).unwrap()).unwrap();
    assert!(skirmish::roused(&sk, 2));
    let me = sk.at.unwrap();
    let d0 = g.manhattan(me, skirmish::group_at(&m, &sk, 2).unwrap());
    if d0 > 1 {
        skirmish::wait_on(&s, &m, &mut sk).unwrap();
        let d1 = g.manhattan(me, skirmish::group_at(&m, &sk, 2).unwrap());
        assert!(d1 >= d0, "胆小的不靠近");
    }
    // 好奇：没惊动时朝地上的诱饵走。
    let mut m = moving_map(&foes_of(&s));
    m.groups[1].mods = vec![Mod::Curious];
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    sk.kit = vec![("decoy".into(), 1)];
    let spot = g.idx(4, 3).unwrap();
    skirmish::walk_to_on(&s, &m, &mut sk, g.idx(2, 3).unwrap()).unwrap();
    let before = skirmish::group_at(&m, &sk, 1).unwrap();
    skirmish::use_kit_on(&s, &m, &mut sk, "decoy", spot, None).unwrap();
    let after = skirmish::group_at(&m, &sk, 1).unwrap();
    if !skirmish::roused(&sk, 1) {
        assert!(g.manhattan(after, spot) < g.manhattan(before, spot), "去看");
    }
}

/// 一组敌人站在空地上的一张大图（入口在左下角）。
fn open_map(foes: Vec<String>, at: [i32; 2]) -> SkirmishDef {
    let mut m = walled();
    m.id = "open".into();
    m.rows = vec![
        "..........".into(),
        "..........".into(),
        "..........".into(),
        "..........".into(),
        "..........".into(),
        "..........".into(),
        "..........".into(),
        "E.........".into(),
    ];
    let mut g = with_groups(&[foes]).groups.remove(0);
    g.at = at;
    g.alert = 0;
    m.groups = vec![g];
    m
}

/// 这一局里有远程技能的一个敌人、只有近战的一个敌人。
fn ranged_and_melee(s: &GameState) -> (String, String) {
    let (tile, _) = wild(s);
    let ids: Vec<String> = idle_engine::data::content()
        .enemies
        .keys()
        .cloned()
        .collect();
    let r = ids.iter().find(|i| ranged(s, tile, i)).unwrap().clone();
    let m = ids.iter().find(|i| !ranged(s, tile, i)).unwrap().clone();
    (r, m)
}

#[test]
fn walking_into_an_archers_reach_starts_the_fight_at_range() {
    let s = game(5);
    let (archer, _) = ranged_and_melee(&s);
    let m = open_map(vec![archer], [8, 4]);
    let g = m.grid();
    let (tile, _) = wild(&s);
    let reach = idle_engine::data::balance().ranged_reach;
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    let goal = g.idx(8, 7).unwrap();
    // 预演和真走一样：在射程边上停下开打。
    let (path, stop) = skirmish::preview_walk(&s, &m, &sk, goal).unwrap();
    assert!(stop.is_some(), "走进射程会被射");
    skirmish::walk_to_on(&s, &m, &mut sk, goal).unwrap();
    assert_eq!(sk.at, path.last().copied());
    let f = sk.fights.last().expect("开打了");
    let d = g.manhattan(f.at, m.cell(0).unwrap());
    assert!(d > 1 && d <= reach, "隔着 {d} 格开打");
}

#[test]
fn a_wall_hides_the_squad_from_an_archer() {
    let s = game(5);
    let (archer, _) = ranged_and_melee(&s);
    let mut m = open_map(vec![archer], [8, 1]);
    m.rows[3] = "..########".into();
    let g = m.grid();
    let (tile, _) = wild(&s);
    let sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    let a = m.cell(0).unwrap();
    assert!(!skirmish::clear_line(&m, &sk, a, g.idx(8, 5).unwrap()));
    assert!(skirmish::clear_line(&m, &sk, a, g.idx(8, 2).unwrap()));
}

#[test]
fn the_squad_shoots_first_and_melee_waits_for_contact() {
    let s = game(5);
    let (_, brute) = ranged_and_melee(&s);
    let m = open_map(vec![brute], [4, 4]);
    let g = m.grid();
    let (tile, _) = wild(&s);
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    skirmish::enter_on(&s, &m, &mut sk, 0).unwrap();
    let reach = skirmish::party_reach(&s, &sk);
    assert!(reach > 0, "开局的小队里有会远程的人");
    // 走到离它三格的地方（近战的守点组不会打过来）。
    skirmish::walk_to_on(&s, &m, &mut sk, g.idx(1, 4).unwrap()).unwrap();
    assert!(sk.fights.is_empty());
    assert!(skirmish::can_shoot(&s, &m, &sk, 0));
    let steps = sk.steps;
    let reports = skirmish::shoot_on(&s, &m, &mut sk, 0).unwrap();
    assert_eq!(sk.steps, steps + 1, "射击算一回合");
    assert_eq!(sk.fights.len(), 1);
    assert_eq!(sk.fights[0].at, g.idx(1, 4).unwrap(), "就在小队站的格开打");
    // 战报里记着贴身前的回合（和以前贴身开打的仗不一样）。
    let r = reports.last().expect("打了一仗");
    let closing = idle_engine::l10n::plain(&idle_engine::t!("battle.log.closing", n = 2));
    let head: String = closing.chars().take(4).collect();
    assert!(
        r.log
            .iter()
            .any(|l| idle_engine::l10n::plain(&l.text).starts_with(&head)),
        "贴身前的回合写进战报"
    );
}

#[test]
fn summons_fall_with_their_lasts() {
    use idle_engine::kernel::cols::Row;
    use idle_engine::rules::lasts::Lasts;
    let s = game(3);
    let (tile, _) = wild(&s);
    let m = with_groups(&foes_of(&s));
    let mut sk = Skirmish::new(&s, &m, Site::Tile(tile), &party(&s));
    // 第 0 组的人都是同一组的阵营；人一人一行，组是装人的容器。
    let rows: Vec<Row> = sk.people(0).collect();
    assert_eq!(rows.len(), m.groups[0].foes.len());
    assert_eq!(skirmish::foe_defs(&sk, 0), m.groups[0].foes);
    // 第 0 组领头的到这一步为止，其余的跟着领头的：过了这一步一起倒下，组也没了。
    let lead = rows[0];
    sk.crew.folk.lasts.set(lead, Lasts::Until(sk.steps));
    for &r in &rows[1..] {
        sk.crew.folk.lasts.set(r, Lasts::WithHost(lead.0));
    }
    // 第 1 组的人只在第 2 组里时在：不在，马上倒下。
    let other: Vec<Row> = sk.people(1).collect();
    sk.crew.folk.lasts.set(other[0], Lasts::WhileIn(2));
    skirmish::foes_act(&s, &m, &mut sk);
    assert!(sk.alive(0), "这一步还在");
    assert_eq!(skirmish::foe_hurt(&sk, 1)[0], -1);
    assert_eq!(sk.alive(1), other.len() > 1);
    sk.steps += 1;
    skirmish::foes_act(&s, &m, &mut sk);
    assert!(!sk.alive(0));
    assert!(skirmish::foe_hurt(&sk, 0).iter().all(|&d| d < 0));
    assert!(sk.alive(2), "普通的组不受影响");
}
