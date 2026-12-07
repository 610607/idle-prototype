//! 新家开局（#267“12-06 重做”，设计者 12-06 定：先教战斗标签、开局要有小地图、建筑往后放）：
//! 开局只有防暴卫，先打隔壁（震荡+侵蚀=短路）；西南 G9 关着观测手，大地图上连打打不过，进小地图
//! 一拨一拨打、两拨之间回血才清得完；正北 H7 两人要换站位（标记+震荡=锁定）；东北的巢也进小地图；
//! 巢清完才能在巷子建路灯，灯亮了敌袭来，派一人驻守能守、空着会丢；第二圈到守住以后才露出来。

use idle_engine::client::api::Engine;
use idle_engine::data::board;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::intent::Command;

const T0: i64 = 1_700_000_000;

fn at(l: &str) -> Cell {
    idle_engine::data::unlocks::parse_label(l).unwrap()
}

fn hearth(seed: u64) -> Engine {
    Engine::new_map(seed, T0, "test", "hearth").unwrap()
}

fn squad(e: &Engine) -> u32 {
    e.state.cycle.squads().next().unwrap().id
}

fn wins(e: &Engine, tile: Cell) -> bool {
    let p = e.preview_sortie(squad(e), &[tile], false);
    p.ok && p.stopped.is_none()
}

fn fired(e: &Engine, id: &str) -> bool {
    e.state
        .cycle
        .script
        .as_ref()
        .is_some_and(|s| s.fired.iter().any(|x| x == id))
}

/// Every place change of the first squad's lineup the engine accepts; keep the first that turns
/// `tile`'s preview into a win.
fn rearrange_to_win(e: &mut Engine, tile: Cell) -> bool {
    let sq = squad(e);
    let ops: Vec<u32> = e.state.cycle.members(sq).collect();
    for op in ops {
        for slot in 0..6u16 {
            let cmd = Command::Arrange {
                squad: sq,
                op,
                slot,
            };
            let mut t = Engine::load(&e.save()).unwrap();
            if t.command(&cmd).is_ok() && wins(&t, tile) {
                e.command(&cmd).unwrap();
                return true;
            }
        }
    }
    false
}

/// 出击一趟 to `tile` and back, then rest at home until everyone is up and at full health (at most
/// ten minutes) so the next preview is at full strength.
fn sortie(e: &mut Engine, tile: Cell) {
    let sq = squad(e);
    e.command(&Command::Sortie {
        squad: sq,
        anchors: vec![tile],
        repeat: false,
    })
    .unwrap();
    let end = e.state.cycle.squad(sq).unwrap().trip.as_ref().unwrap().end;
    e.advance(end);
}

fn rest(e: &mut Engine) {
    let mut t = e.state.time;
    let until = t + 600;
    while t < until {
        let v = e.view();
        if v.operatives.iter().all(|o| o.health.hp >= o.health.max) {
            return;
        }
        t += 5;
        e.advance(t);
    }
}

fn claim(e: &mut Engine, tile: Cell) {
    assert!(
        e.state.cycle.is_claimable(tile),
        "{} not claimable",
        board::label(tile)
    );
    let mut t = e.state.time;
    loop {
        let price = idle_engine::mech::cost::claim_price_at(&e.state, tile);
        if e.state.cycle.resources.covers(&price) {
            break;
        }
        t += 5;
        assert!(
            t < e.state.cycle.started_at + 3600,
            "never afforded {}",
            board::label(tile)
        );
        e.advance(t);
    }
    e.command(&Command::Claim {
        tile,
        garrison: None,
    })
    .unwrap();
}

/// 小地图 `tile`：清剿，一组一组走过去打。`heal` 时带满血瓶进去，两拨之间给受伤的人喝。返回每一拨
/// 打没打掉。
fn sweep(e: &mut Engine, tile: Cell, heal: bool) -> Vec<bool> {
    let carry = idle_engine::data::balance().potion_carry as u32;
    let have = {
        use idle_engine::data::{Res, ResRole};
        e.view().resources[Res::with(ResRole::Potion)].max(0) as u32
    };
    e.command(&Command::Sweep {
        squad: squad(e),
        tile,
        potions: if heal { carry.min(have) } else { 0 },
        kit: vec![],
    })
    .unwrap();
    e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
    let map = e
        .state
        .cycle
        .errand
        .as_ref()
        .unwrap()
        .skirmish
        .as_ref()
        .unwrap()
        .map
        .clone();
    let def = idle_engine::data::content().skirmish(&map).unwrap();
    let w = def.rows[0].chars().count() as i32;
    let mut out = vec![];
    for g in 0..def.groups.len() {
        let Some(sk) = e
            .state
            .cycle
            .errand
            .as_mut()
            .and_then(|x| x.skirmish.as_mut())
        else {
            break;
        };
        if !sk.alive(g) {
            continue;
        }
        let gain = idle_engine::data::balance().potion_heal;
        let hurt = |sk: &idle_engine::mech::skirmish::Skirmish| {
            sk.hurt.iter().any(|(_, h)| h.damage >= gain && !h.down)
        };
        while heal
            && g > 0
            && hurt(
                e.state
                    .cycle
                    .errand
                    .as_ref()
                    .unwrap()
                    .skirmish
                    .as_ref()
                    .unwrap(),
            )
        {
            if e.command(&Command::MissionHeal { op: None }).is_err() {
                break;
            }
        }
        let c = def.cell(g).unwrap() as i32;
        for d in [-w, w, -1, 1] {
            let n = c + d;
            let mut t = Engine::load(&e.save()).unwrap();
            if n >= 0 && t.command(&Command::MissionWalk { cell: n as Cell }).is_ok() {
                e.command(&Command::MissionWalk { cell: n as Cell })
                    .unwrap();
                break;
            }
        }
        let cleared = match e
            .state
            .cycle
            .errand
            .as_ref()
            .and_then(|x| x.skirmish.as_ref())
        {
            Some(sk) => !sk.alive(g),
            None => e.state.cycle.is_claimable(tile),
        };
        out.push(cleared);
        if e.state.cycle.errand.is_none() {
            break;
        }
    }
    out
}

/// 打下隔壁 G8、救出 G9 的观测手：第一坐的前两步。
fn first_two(e: &mut Engine) {
    sortie(e, at("G8"));
    claim(e, at("G8"));
    rest(e);
    sweep(e, at("G9"), true);
    claim(e, at("G9"));
    e.advance(e.state.time + 1);
    let cand = e.state.cycle.candidates[0].id;
    e.command(&Command::Hire { candidate: cand }).unwrap();
    rest(e);
}

#[test]
fn the_alley_is_ours_and_nothing_to_build_yet() {
    let e = hearth(0);
    let alley = at("H9");
    assert!(e.state.cycle.is_owned(alley));
    assert!(e.state.cycle.is_housing(alley));
    assert_eq!(e.state.cycle.operatives().count(), 1);
    assert!(
        !e.allows(&Command::Build {
            tile: alley,
            facility: Some("streetlamp".into()),
        }),
        "建筑往后放"
    );
    assert!(
        !e.state.cycle.tile(at("G7")).revealed() && !e.state.cycle.tile(at("H6")).revealed(),
        "第二圈先挡着"
    );
    // 关着人的 G9 要等打下第一格、送来血瓶以后才露出来：先进去一个人没药，第二拨必输（12-06 试玩）。
    let mut e = e;
    assert!(
        !e.view().missions.sweeps.iter().any(|x| x.tile == at("G9")),
        "G9 waits for G8"
    );
}

/// 第一圈按强度分档：防暴卫一个人打得下 G8、I9；G9 在大地图上连打打不过，进小地图不回血打到一半会输，
/// 两拨之间回满能清完；救出的观测手来了以后正北 H7 要换站位，巢也一样要回血。
#[test]
#[ignore = "“点灯”开局搁置（12-07 方向）；小地图敌人会走、隔路开打以后 G9 打不下来，等开局重写再改"]
fn the_first_ring_comes_in_grades() {
    for seed in 0..6 {
        let mut e = hearth(seed);
        for l in ["G8", "I9"] {
            assert!(wins(&e, at(l)), "seed {seed}: {l} should be easy");
        }
        for l in ["H7", "I8", "G9", "H10", "I7"] {
            assert!(!wins(&e, at(l)), "seed {seed}: {l} alone");
        }
        sortie(&mut e, at("G8"));
        claim(&mut e, at("G8"));
        rest(&mut e);
        let mut bare = Engine::load(&e.save()).unwrap();
        let x = sweep(&mut bare, at("G9"), false);
        assert!(
            x.contains(&false) && !bare.state.cycle.is_claimable(at("G9")),
            "seed {seed}: without healing between fights G9 falls short: {x:?}"
        );
        let mut healed = Engine::load(&e.save()).unwrap();
        let x = sweep(&mut healed, at("G9"), true);
        assert!(
            healed.state.cycle.is_claimable(at("G9")),
            "seed {seed}: healed between fights G9 is cleared: {x:?}"
        );
        let mut e = hearth(seed);
        first_two(&mut e);
        assert!(!wins(&e, at("H7")), "seed {seed}: H7 as the pair stands");
        let mut t = Engine::load(&e.save()).unwrap();
        assert!(
            rearrange_to_win(&mut t, at("H7")),
            "seed {seed}: no swap wins H7"
        );
        let mut t = Engine::load(&e.save()).unwrap();
        sweep(&mut t, at("I7"), false);
        assert!(
            !t.state.cycle.is_claimable(at("I7")),
            "seed {seed}: the nest unhealed"
        );
    }
}

/// 第一坐照玩家的玩法走一遍：隔壁、救人、换站位、巢、路灯、敌袭。
#[test]
#[ignore = "“点灯”开局搁置（12-07 方向）；小地图敌人会走、隔路开打以后 G9 打不下来，等开局重写再改"]
fn the_first_sitting_plays_through() {
    for seed in 0..4 {
        let mut e = hearth(seed);
        first_two(&mut e);
        assert!(
            fired(&e, "first_claim") && fired(&e, "captive"),
            "seed {seed}"
        );
        assert_eq!(e.state.cycle.members(squad(&e)).count(), 2, "seed {seed}");
        let h7 = at("H7");
        // 目标条说的那一步（防暴卫也拖到后排）就是翻盘的那一步：观测手招来时已经站在后排。
        assert!(!wins(&e, h7), "seed {seed}: the lineup as hired loses");
        let sq = squad(&e);
        let back = |e: &Engine, class: &str| {
            e.state
                .cycle
                .spots(sq)
                .into_iter()
                .any(|s| s.slot >= 3 && e.state.cycle.operative(s.op).unwrap().class() == class)
        };
        assert!(back(&e, "marksman"), "seed {seed}");
        let guard = e
            .state
            .cycle
            .spots(sq)
            .into_iter()
            .find(|s| e.state.cycle.operative(s.op).unwrap().class() == "vanguard")
            .unwrap()
            .op;
        let mut moved = Engine::load(&e.save()).unwrap();
        moved
            .command(&Command::Arrange {
                squad: sq,
                op: guard,
                slot: 5,
            })
            .unwrap();
        assert!(
            wins(&moved, h7),
            "seed {seed}: the vanguard in the back row wins"
        );
        assert!(rearrange_to_win(&mut e, h7), "seed {seed}");
        sortie(&mut e, h7);
        claim(&mut e, h7);
        rest(&mut e);
        assert!(fired(&e, "formation"), "seed {seed}");
        let nest = at("I7");
        assert!(
            e.view().missions.sweeps.iter().any(|x| x.tile == nest),
            "seed {seed}: the nest is offered"
        );
        sweep(&mut e, nest, true);
        claim(&mut e, nest);
        rest(&mut e);
        e.advance(e.state.time + 1);
        assert!(fired(&e, "nest"), "seed {seed}");
        let alley = at("H9");
        e.command(&Command::Build {
            tile: alley,
            facility: Some("streetlamp".into()),
        })
        .unwrap();
        e.advance(e.state.time + 1);
        assert!(fired(&e, "lamp"), "seed {seed}");
        assert!(e.view().hidden.contains_key("reaction:defend_lit"));
        assert!(
            e.state.time - T0 < 600,
            "seed {seed}: {}s",
            e.state.time - T0
        );
        let at0 = e.state.cycle.script.as_ref().unwrap().tides[0].at;
        // Left alone, the raid takes the alley; one stationed there holds it.
        let mut bare = Engine::load(&e.save()).unwrap();
        bare.advance(at0 + 1);
        assert_eq!(
            bare.state.cycle.stats.surges_lost, 1,
            "seed {seed}: the bare alley falls"
        );
        let op = e.state.cycle.members(squad(&e)).next().unwrap();
        e.command(&Command::Garrison {
            op,
            tile: Some(alley),
        })
        .unwrap();
        e.advance(at0 + 1);
        assert_eq!(
            e.state.cycle.stats.surges_held, 1,
            "seed {seed}: one stationed holds"
        );
        assert!(fired(&e, "raid_held"), "seed {seed}");
        // 灯下的来敌这一仗头一回亲眼看见：路灯这一行亮出来（#267 第 4 步）。
        assert!(
            !e.view().hidden.contains_key("reaction:defend_lit"),
            "seed {seed}: the lamp's row shows after the raid"
        );
        assert!(
            e.state.cycle.tile(at("H6")).revealed(),
            "seed {seed}: the rift gate shows"
        );
    }
}

/// 打不过目标格时，目标那一行带上为什么（战报诊断）和出路；换好站位打下来以后就不再挂着。
#[test]
#[ignore = "“点灯”开局搁置（12-07 方向）；小地图敌人会走、隔路开打以后 G9 打不下来，等开局重写再改"]
fn the_goal_says_why_it_was_not_taken() {
    let mut e = hearth(0);
    first_two(&mut e);
    let g = e.view().goal.unwrap();
    assert_eq!(g.tile, Some(at("H7")));
    assert!(g.why.is_none(), "还没去打");
    sortie(&mut e, at("H7"));
    let why = e
        .view()
        .goal
        .unwrap()
        .why
        .expect("H7 没打下来，目标该说为什么");
    assert!(why.text.contains("H7"), "{}", why.text);
    assert!(why.fix.is_some(), "{}", why.text);
    let board = idle_engine::client::textui::board(&mut e, 0, &Default::default());
    assert!(
        board.contains(&idle_engine::l10n::plain(&why.text)),
        "文字版也要看得到：{board}"
    );
    rest(&mut e);
    assert!(rearrange_to_win(&mut e, at("H7")));
    sortie(&mut e, at("H7"));
    let g = e.view().goal.unwrap();
    assert_ne!(g.tile, Some(at("H7")), "H7 打下来了，目标往下走");
    assert!(g.why.is_none());
}

/// 标签和反应的名字先藏着（#267）：开局的视图、预演和文字版里不出现震荡、侵蚀、标记的名字，
/// 也没有“未知反应 ？”，只写白话；打完隔壁碰出短路以后，震荡、侵蚀和短路亮出来，标记还藏着。
#[test]
fn tag_names_wait_until_seen() {
    let mut e = hearth(0);
    let name = |k: &str| idle_engine::l10n::tr(k);
    let (shock, erosion, mark) = (
        name("tag.shock.name"),
        name("tag.erosion.name"),
        name("tag.mark.name"),
    );
    let unknown = idle_engine::l10n::plain(&name("view.reaction.unknown"));
    let unseen = name("view.codex.unseen");
    let all = |e: &mut Engine| {
        let p = serde_json::to_string(&e.preview_sortie(squad(e), &[at("H7")], false)).unwrap();
        let b = idle_engine::client::textui::board(e, 0, &Default::default());
        format!("{}{}{}", e.view_json(), p, b)
    };
    let s = all(&mut e);
    assert!(e.view().hidden.contains_key("tag:shock"));
    for w in [&shock, &erosion, &mark, &unknown, &unseen] {
        if let Some(i) = s.find(w.as_str()) {
            let lo = s.floor_char_boundary(i.saturating_sub(300));
            let hi = s.ceil_char_boundary((i + 200).min(s.len()));
            panic!("开局不该出现“{w}”：…{}…", &s[lo..hi]);
        }
    }
    assert!(s.contains(&name("tag.shock.plain")), "没亮的写白话");
    sortie(&mut e, at("G8"));
    let s = all(&mut e);
    let h = e.view().hidden;
    assert!(!h.contains_key("tag:shock") && !h.contains_key("tag:erosion"));
    assert!(!h.contains_key("reaction:short_circuit"));
    assert!(h.contains_key("tag:mark") && h.contains_key("reaction:lock_on"));
    assert!(s.contains(shock.as_str()) && s.contains(&name("reaction.short_circuit.name")));
    if let Some(i) = s.find(mark.as_str()) {
        let lo = s.floor_char_boundary(i.saturating_sub(300));
        let hi = s.ceil_char_boundary((i + 100).min(s.len()));
        panic!("标记还没亮：…{}…", &s[lo..hi]);
    }
}

/// 不藏名字的图（旧四章、随机图）照旧。
#[test]
fn other_maps_keep_every_name() {
    let mut e = Engine::new_map(0, T0, "test", "home").unwrap();
    assert!(e.view().hidden.is_empty());
}

/// 第一坐整段走完：守住第一次敌袭，驻守的人回到甲队。
fn sitting_one(e: &mut Engine) {
    first_two(e);
    let h7 = at("H7");
    assert!(rearrange_to_win(e, h7));
    sortie(e, h7);
    claim(e, h7);
    rest(e);
    let nest = at("I7");
    sweep(e, nest, true);
    claim(e, nest);
    rest(e);
    e.advance(e.state.time + 1);
    e.command(&Command::Build {
        tile: at("H9"),
        facility: Some("streetlamp".into()),
    })
    .unwrap();
    e.advance(e.state.time + 1);
    let at0 = e.state.cycle.script.as_ref().unwrap().tides[0].at;
    let op = e.state.cycle.members(squad(e)).next().unwrap();
    e.command(&Command::Garrison {
        op,
        tile: Some(at("H9")),
    })
    .unwrap();
    e.advance(at0 + 1);
    assert!(fired(e, "raid_held"));
    e.command(&Command::Garrison { op, tile: None }).unwrap();
    let all: Vec<u32> = e.state.cycle.operatives().map(|o| o.id.0).collect();
    let sq = squad(e);
    e.command(&Command::SetSquad {
        squad: sq,
        members: all,
    })
    .unwrap();
    rest(e);
}

fn hire_first(e: &mut Engine) {
    e.advance(e.state.time + 1);
    let c = e.state.cycle.candidates[0].id;
    e.command(&Command::Hire { candidate: c }).unwrap();
}

/// 后几次上线（#267 第 5 步）：守住敌袭以后一条目标链，一次一样新东西。西边的铜卫会固守，侵蚀
/// 碰上它锈穿；打下来突击手来投奔，固守和路障的“守”亮出来。西北的变电所看门兽越打越过载；打下来
/// 外伤医来投奔，过载、护盾亮出来。三个人坐满的甲队打得下裂隙口，任务板开。
#[test]
#[ignore = "“点灯”开局搁置（12-07 方向）；小地图敌人会走、隔路开打以后 G9 打不下来，等开局重写再改"]
fn later_logins_add_one_thing_each() {
    for seed in 0..4 {
        let mut e = hearth(seed);
        sitting_one(&mut e);
        fn hidden(e: &mut Engine, k: &str) -> bool {
            e.view().hidden.contains_key(k)
        }
        assert!(
            hidden(&mut e, "tag:fortify") && hidden(&mut e, "tag:guard"),
            "seed {seed}"
        );
        let f8 = at("F8");
        assert_eq!(
            e.view().goal.as_ref().map(|g| g.tile),
            Some(Some(f8)),
            "seed {seed}"
        );
        assert!(wins(&e, f8), "seed {seed}: two can take F8");
        sortie(&mut e, f8);
        assert!(fired(&e, "drone"), "seed {seed}");
        assert!(
            e.state
                .org
                .codex
                .get("rust_through")
                .is_some_and(|&n| n > 0),
            "seed {seed}: erosion rusts the brass guard through"
        );
        assert!(
            !hidden(&mut e, "tag:fortify") && !hidden(&mut e, "tag:guard"),
            "seed {seed}"
        );
        hire_first(&mut e);
        assert_eq!(e.state.cycle.members(squad(&e)).count(), 3, "seed {seed}");
        rest(&mut e);
        let g7 = at("G7");
        assert!(wins(&e, g7), "seed {seed}: three take G7");
        sortie(&mut e, g7);
        assert!(fired(&e, "substation"), "seed {seed}");
        assert!(
            !hidden(&mut e, "tag:overload") && !hidden(&mut e, "tag:shield"),
            "seed {seed}"
        );
        hire_first(&mut e);
        assert_eq!(e.state.cycle.operatives().count(), 4, "seed {seed}");
        rest(&mut e);
        let h6 = at("H6");
        assert!(wins(&e, h6), "seed {seed}: the rift gate falls to three");
        sortie(&mut e, h6);
        assert!(fired(&e, "rift_gate"), "seed {seed}");
    }
}

/// 小地图“自动打完”两仗之间也喝带进来的血瓶：西南 G9 一个人带三瓶自动打完能清（自动打完只在伤满一瓶时喝）
/// （12-06 第二轮试玩：自动打完不喝、三瓶一口气喝光，都卡死在 G9）。
#[test]
#[ignore = "“点灯”开局搁置（12-07 方向）；小地图敌人会走、隔路开打以后 G9 打不下来，等开局重写再改"]
fn auto_sweep_drinks_between_fights() {
    for seed in 0..4 {
        let mut e = hearth(seed);
        sortie(&mut e, at("G8"));
        claim(&mut e, at("G8"));
        rest(&mut e);
        let g9 = at("G9");
        let carry = idle_engine::data::balance().potion_carry as u32;
        e.command(&Command::Sweep {
            squad: squad(&e),
            tile: g9,
            potions: carry,
            kit: vec![],
        })
        .unwrap();
        e.command(&Command::MissionEnter { entrance: 0 }).unwrap();
        // 满血时喝不了。
        assert!(e.command(&Command::MissionHeal { op: None }).is_err());
        e.command(&Command::MissionFight).unwrap();
        assert!(
            e.state.cycle.is_claimable(g9),
            "seed {seed}: auto clears G9"
        );
    }
}

/// 头一回占下一格在里面翻出废材（Fable 的“占格掉战利品”）：第一坐里废材有个来路，不只出不进。
#[test]
fn a_first_claim_turns_up_scrap() {
    let mut e = hearth(1);
    sortie(&mut e, at("G8"));
    let g8 = at("G8");
    let mut t = e.state.time;
    loop {
        let price = idle_engine::mech::cost::claim_price_at(&e.state, g8);
        if e.state.cycle.resources.covers(&price) {
            break;
        }
        t += 5;
        e.advance(t);
    }
    let price = idle_engine::mech::cost::claim_price_at(&e.state, g8);
    let before = e.state.cycle.resources.clone();
    e.command(&Command::Claim {
        tile: g8,
        garrison: None,
    })
    .unwrap();
    let loot = idle_engine::data::content()
        .map("hearth")
        .unwrap()
        .claim_loot
        .clone();
    assert!(!loot.is_zero(), "hearth has claim loot");
    let mut want = before.clone();
    want.sub(&price);
    want.add(&loot);
    // 占 G8 还会触发编排送血瓶，只对废材这一项。
    assert_eq!(
        e.state.cycle.resources[idle_engine::data::res::Res::get("scrap")],
        want[idle_engine::data::res::Res::get("scrap")],
        "price paid, loot gained"
    );
}
