//! 离线上限的边界（issue #168）：固定地图一次补算最多“玩” `offline_cap_secs` 秒（`sim::advance`），
//! 余下的当暂停，计时器保留剩余时间。#35、#40 修过漏算事件和超上限暂停；随机走查（invariants.rs）
//! 一次只抽 1～120 分钟，碰不到八小时的上限。这里把上限两侧的输入系统地列出来：上限减一秒、恰好、
//! 加一秒，起点有整分钟和非整分钟两种，切点有几种，再在暂停前后插存读档。
//!
//! 失败信息写明起点、时长和切点。

use idle_engine::client::api::Engine;
use idle_engine::data::content;
use idle_engine::mech::intent::Command;
use idle_engine::mech::script::next_tide_after;

const T0: i64 = 1_700_000_000;

/// 地图配置里的上限（不写死）。
fn cap() -> i64 {
    let cap = content()
        .map(&idle_engine::data::start::start().tutorial_map)
        .unwrap()
        .offline_cap_secs;
    assert!(cap > 0, "教学图有离线上限");
    cap
}

/// 教学图开局，小队出击一趟（拉长到横跨补算窗口），先玩 `lead` 秒。
fn start(lead: i64) -> Engine {
    let mut e = Engine::new_map(
        0,
        T0,
        "test",
        &idle_engine::data::start::start().tutorial_map,
    )
    .unwrap();
    let sq = e.state.cycle.squads().next().unwrap().id;
    let hq = e
        .state
        .cycle
        .tiles()
        .find(|(_, t)| t.terrain == idle_engine::mech::state::Terrain::Hq)
        .map(|(i, _)| i)
        .unwrap();
    let north = hq - idle_engine::data::board::w() as u16;
    e.command(&Command::Sortie {
        squad: sq,
        anchors: vec![north],
        repeat: false,
    })
    .unwrap();
    // 让这一趟横跨整个补算窗口（上限两侧都在路上），它的到期时刻就是要保留剩余时间的待办。
    e.state.squad_mut(sq).unwrap().trip.as_mut().unwrap().end = T0 + lead + cap() + 90;
    // 边境格都算守住过：每个整点都记一次防线自给，整点这个周期事件看得见。
    for i in idle_engine::mech::world::border_tiles(&e.state.cycle) {
        e.state.cycle.tile_mut(i).last_surge = Some(true);
    }
    e.advance(T0 + lead);
    e
}

fn same(a: &Engine, b: &Engine, what: &str) {
    assert!(a.save() == b.save(), "{what}：存档不一致");
    let ev = |e: &Engine| serde_json::to_string(&e.state.events).unwrap();
    assert!(ev(a) == ev(b), "{what}：事件不一致");
}

/// 起点：整分钟（开局）和非整分钟（先玩 37 秒）。
const LEADS: [i64; 2] = [0, 37];

/// 上限以内：一次推进和分段推进（切点各种，含在切点存读档）结果逐字节一致。
#[test]
fn within_the_cap_one_advance_equals_any_split() {
    let cap = cap();
    for lead in LEADS {
        for d in [cap - 1, cap] {
            let base = start(lead);
            let from = base.state.time;
            let mut whole = Engine::load(&base.save()).unwrap();
            whole.advance(from + d);
            assert_eq!(whole.state.cycle.paused_secs, base.state.cycle.paused_secs);
            for cut in [1, 59, 61, d / 2 + 13, d - 1] {
                let at = format!("起点 +{lead}s 时长 {d}s 切点 {cut}s");
                let mut split = Engine::load(&base.save()).unwrap();
                split.advance(from + cut);
                split.advance(from + d);
                same(&whole, &split, &format!("分段推进（{at}）"));
                let mut saved = Engine::load(&base.save()).unwrap();
                saved.advance(from + cut);
                let mut saved = Engine::load(&saved.save()).unwrap();
                saved.advance(from + d);
                same(&whole, &saved, &format!("切点存读档（{at}）"));
            }
        }
    }
}

/// 超过上限的一次补算 = 先实际玩上限那么久，再暂停余下的：累计暂停秒数、下一次来潮、本趟到期的
/// 剩余时间都按暂停平移；暂停前后存读档不改结果。
#[test]
fn past_the_cap_plays_the_cap_then_pauses_the_rest() {
    let cap = cap();
    for lead in LEADS {
        for extra in [1, 61] {
            let d = cap + extra;
            let at = format!("起点 +{lead}s 时长 {d}s");
            let base = start(lead);
            let from = base.state.time;
            let paused0 = base.state.cycle.paused_secs;
            // 参照：只玩上限那么久。
            let mut played = Engine::load(&base.save()).unwrap();
            played.advance(from + cap);
            assert_eq!(played.state.cycle.paused_secs, paused0, "{at}");
            // 一次补算超过上限。
            let mut over = Engine::load(&base.save()).unwrap();
            over.advance(from + d);
            assert_eq!(over.state.time, from + d, "{at}");
            assert_eq!(
                over.state.cycle.paused_secs,
                paused0 + extra,
                "累计暂停秒数（{at}）"
            );
            assert_eq!(
                over.state.cycle.stats.surges_lost, played.state.cycle.stats.surges_lost,
                "暂停期间不结算来潮（{at}）"
            );
            assert_eq!(
                next_tide_after(&over.state.cycle, from + d),
                next_tide_after(&played.state.cycle, from + cap).map(|t| t + extra),
                "下一次来潮平移暂停的秒数（{at}）"
            );
            // 整点的防线自给计时（周期事件）：参照里下一个整点在 h，补算超上限的那份在 h + 暂停秒数。
            let hours = |e: &Engine| e.state.cycle.stats.self_sufficient_hours;
            assert_eq!(hours(&over), hours(&played), "暂停期间不计整点（{at}）");
            let mut probe = Engine::load(&played.save()).unwrap();
            let h = (from + cap + 1..=from + cap + 3600)
                .find(|t| {
                    let n = hours(&probe);
                    probe.advance(*t);
                    hours(&probe) > n
                })
                .unwrap_or_else(|| panic!("一小时内有一次整点（{at}）"));
            let mut o = Engine::load(&over.save()).unwrap();
            o.advance(h + extra - 1);
            assert_eq!(hours(&o), hours(&played), "整点前一秒还没计（{at}）");
            o.advance(h + extra);
            assert_eq!(hours(&o), hours(&played) + 1, "整点平移暂停的秒数（{at}）");
            let ends = |e: &Engine| -> Vec<Option<i64>> {
                e.state
                    .cycle
                    .squads()
                    .map(|s| s.trip.as_ref().map(|t| t.end))
                    .collect()
            };
            assert_eq!(
                ends(&over),
                ends(&played)
                    .into_iter()
                    .map(|x| x.map(|t| t + extra))
                    .collect::<Vec<_>>(),
                "路上那趟的到期时刻平移暂停的秒数（{at}）"
            );
            assert_eq!(
                over.state.events.len(),
                played.state.events.len(),
                "暂停期间不写事件（{at}）"
            );
            // 暂停前存读档、暂停后存读档，再接着玩一小时：和不存读档的一样。
            let hour = 3600;
            let mut a = Engine::load(&base.save()).unwrap();
            a.advance(from + d);
            a.advance(from + d + hour);
            let mut b = Engine::load(&Engine::load(&base.save()).unwrap().save()).unwrap();
            b.advance(from + d);
            let mut b = Engine::load(&b.save()).unwrap();
            b.advance(from + d + hour);
            same(&a, &b, &format!("暂停前后存读档（{at}）"));
        }
    }
}
