//! 局面的不变量（随机走）：从几种开局出发，每一步随机挑一条菜单命令或干等一段，挑完都查一遍下面
//! 几条。查到反例时打印种子和第几步，能原样重放。
//!
//! 1. 存档往返：读回来再存，字节相同。
//! 2. 推进可分段：一次推进 `dt` 和分两次推进，存档相同（#35、#40）。
//! 3. 预报一致：没下命令时，`t` 时的预报落在 `(t+dt, t+H]` 的那段，等于 `t+dt` 时重新预报的同一段。
//! 4. 试算不动局面：预演、试运行、取视图之前之后，存档相同。
//! 5. `accepts` 和真下命令的结果一致。
//! 6. 确定：同一种子、同一串命令走两遍，存档相同。
//! 7–9. 实体表的查找表一致（#41）、小队没有重复队员（#43）、资源不为负（见 `structure`）。
//! 10. 引擎接着算的潮汐表（没下命令、只过了时间）等于重新预报的。
//! 11. 记不记战报，边境随便一格来潮的这一仗打出来一样（#52）。
//! 12. 出击预演说能不能下，和真下这一单一致（#51）。
//! 13. 每小时产出没有负数（单向记账，#273 第 2.7 节；见 `structure`）。
//!
//! 步数和种子数用环境变量放大：`INV_SEEDS`、`INV_STEPS`、`INV_SCENE_SEEDS`、`INV_SCENE_STEPS`（默认很小，
//! 跑 `cargo test` 不拖慢）。整套（`scripts/check.sh all`，每日整套跑它）把场景的步数放到 12（#230）。

/// 这条测试大半时间在分配和释放（随机走每步都复制局面），mimalloc 比系统的快，结果不受影响。
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

use idle_engine::client::api::Engine;
use idle_engine::client::textui::{self, Options};
use idle_engine::data::Res;
use idle_engine::kernel::geom::Cell;
use idle_engine::mech::battle::report::BattleReport;
use idle_engine::mech::intent::Command;
use idle_engine::mech::state::{Phase, TideEntry};
use idle_engine::mech::{economy, field, scene, sim, world};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
}

fn env(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn same(a: &Engine, b: &Engine, what: &str, at: &str) {
    if a.save() != b.save() {
        panic!("{what} 不成立：{at}");
    }
}

/// `(from, to]` 里的潮汐表条目。
fn window(t: &[TideEntry], from: i64, to: i64) -> Vec<String> {
    t.iter()
        .filter(|e| e.t > from && e.t <= to)
        .map(|e| serde_json::to_string(e).unwrap())
        .collect()
}

/// 7. 实体表的查找表和实体一致（#41）；8. 小队里没有重复队员（#43）；9. 资源不为负。
fn structure(e: &Engine, at: &str) {
    let cy = &e.state.cycle;
    assert!(cy.entities.consistent(), "实体表的查找表和实体不一致：{at}");
    for sq in cy.squads() {
        let mut m: Vec<u32> = cy.members(sq.id).collect();
        let n = m.len();
        m.sort();
        m.dedup();
        assert_eq!(m.len(), n, "小队 {} 有重复队员：{at}", sq.id);
    }
    for r in Res::all() {
        assert!(cy.resources[r] >= 0, "资源 {r:?} 为负：{at}");
    }
    // 13. 持续速率不为负（#273 第 2.7 节：账本里的净速率 ≥ 0，余额永远不会被速率扣到负）。
    let income = &economy::calc(&e.state).income;
    assert!(
        income.iter().all(|v| *v >= 0),
        "每小时产出有负数 {income:?}：{at}"
    );
}

/// 11. 随便挑一格边境，来潮的这一仗，记战报和不记战报打出来的（除了战报本身）一样（#52：预报不记
/// 战报，实战记）。
fn battles_agree(e: &Engine, at: &str, aux: &mut Rng) {
    let calc = economy::calc(&e.state);
    let tiles = world::border_tiles(&e.state.cycle);
    let pick = aux.below(tiles.len() as u64) as usize;
    for tile in tiles.into_iter().skip(pick).take(1) {
        let quiet = field::surge_with(&e.state, &calc, tile, None, false);
        let kept = field::surge_with(&e.state, &calc, tile, None, true);
        let plain = |r: Option<(BattleReport, Cell)>| {
            r.map(|(mut r, src)| {
                r.log.clear();
                (serde_json::to_string(&r).unwrap(), src)
            })
        };
        assert_eq!(
            plain(quiet),
            plain(kept),
            "记不记战报打出来不一样：{at} 格 {tile}"
        );
    }
}

/// 走一局，返回每一步做了什么（重放用）。
fn walk(start: &Engine, seed: u64, steps: u64, check: bool) -> (Engine, Vec<Option<Command>>) {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut e = Engine::load(&start.save()).unwrap();
    let opts = Options::default();
    // 查的时候另用一条随机数，不打乱走法（确定性那条要比两遍走的一样）。
    let mut aux = Rng(seed ^ 0x5bd1_e995 | 1);
    let mut log = Vec::new();
    for step in 0..steps {
        let at = format!("{} 种子 {seed} 第 {step} 步", e.state.device);
        if e.state.cycle.phase != Phase::Active {
            break;
        }
        if check {
            structure(&e, &at);
            // 11. 记不记战报，战斗结果都一样（#52）
            battles_agree(&e, &at, &mut aux);
            // 1. 存档往返
            let s = e.save();
            assert_eq!(Engine::load(&s).unwrap().save(), s, "存档往返不成立：{at}");
        }
        let items = textui::menu(&mut e, &opts);
        // 一半时间下命令，一半时间干等。
        if !items.is_empty() && rng.below(2) == 0 {
            let cmd = items[rng.below(items.len() as u64) as usize].cmd.clone();
            if check {
                // 4. 试算不动局面；5. accepts 和真下命令一致
                let before = e.save();
                let accepted = e.accepts(&cmd);
                let _ = e.dry_run(&cmd);
                let _ = e.view();
                assert_eq!(e.save(), before, "试算动了局面：{at} {cmd:?}");
                let mut copy = Engine::load(&before).unwrap();
                let ok = copy.command(&cmd).is_ok();
                assert_eq!(accepted, ok, "accepts 和真下命令不一致：{at} {cmd:?}");
                // 12. 出击预演说能不能下，和真下这一单一致（#51）
                if let Command::Sortie {
                    squad,
                    anchors,
                    repeat,
                } = &cmd
                {
                    let p = e.preview_sortie(*squad, anchors, *repeat);
                    assert_eq!(
                        p.ok, ok,
                        "出击预演和真下单不一致：{at} {cmd:?} {:?}",
                        p.error
                    );
                }
            }
            let _ = e.command(&cmd);
            log.push(Some(cmd));
        } else {
            let dt = 60 * (1 + rng.below(120) as i64);
            let t = e.state.time;
            if check {
                // 2. 推进可分段
                let cut = 1 + aux.below(dt as u64 - 1) as i64;
                let mut whole = Engine::load(&e.save()).unwrap();
                let mut split = Engine::load(&e.save()).unwrap();
                whole.advance(t + dt);
                split.advance(t + cut);
                split.advance(t + dt);
                same(
                    &whole,
                    &split,
                    "推进可分段",
                    &format!("{at} dt={dt} cut={cut}"),
                );
                // 3. 预报一致
                let h = e.state.cycle.pace().tide_horizon;
                let early = sim::forecast(&e.state, h);
                let mut later = Engine::load(&e.save()).unwrap();
                later.advance(t + dt);
                if later.state.cycle.phase == Phase::Active {
                    let late = sim::forecast(&later.state, h);
                    assert_eq!(
                        window(&early, t + dt, t + h),
                        window(&late, t + dt, t + h),
                        "预报一致不成立：{at} dt={dt}"
                    );
                }
            }
            e.advance(t + dt);
            if check && e.state.cycle.phase == Phase::Active {
                // 10. 接着算的预报（引擎缓存的潮汐表，没下命令时接着上一次的副本往后算）和重新
                // 算的一样。
                let h = e.state.cycle.pace().tide_horizon;
                let fresh = sim::forecast(&e.state, h);
                let kept: Vec<String> = e
                    .tide()
                    .iter()
                    .map(|x| serde_json::to_string(x).unwrap())
                    .collect();
                let fresh: Vec<String> = fresh
                    .iter()
                    .map(|x| serde_json::to_string(x).unwrap())
                    .collect();
                assert_eq!(kept, fresh, "接着算的预报和重新算的不一样：{at} dt={dt}");
            }
            log.push(None);
        }
    }
    (e, log)
}

fn check_walks(name: &str, start: impl Fn(u64) -> Engine, seeds: u64, steps: u64) {
    // 经济数复用（#215）：每次复用都重算对照，读集漏了什么在这里炸。
    idle_engine::mech::economy::verify_memo();
    for seed in 0..seeds {
        let s = start(seed);
        let (a, _) = walk(&s, seed, steps, true);
        // 6. 确定
        let (b, _) = walk(&s, seed, steps, false);
        same(&a, &b, "确定", &format!("{name} 种子 {seed}"));
    }
}

#[test]
fn random_walks_from_new_games_keep_invariants() {
    check_walks(
        "新局",
        textui::new_game,
        env("INV_SEEDS", 2),
        env("INV_STEPS", 40),
    );
}

/// 从每个场景开局走（固定地图有离线上限、编排来潮，#35、#40 出在这里）。各场景互不相干，分几条线程
/// 同时走（#230：串着走占了整个 `cargo test` 的八成多时间）；每个场景走的步和查的东西不变。
#[test]
fn random_walks_from_scenes_keep_invariants() {
    let names: Vec<&str> = idle_engine::data::scene::names().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..threads.min(names.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&name) = names.get(i) else { break };
                let st = scene::build_named(name, textui::T0, name).unwrap();
                let e = Engine::from_state(st);
                check_walks(
                    name,
                    |_| Engine::load(&e.save()).unwrap(),
                    env("INV_SCENE_SEEDS", 1),
                    env("INV_SCENE_STEPS", 6),
                );
            });
        }
    });
}
