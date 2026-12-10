//! 机器人：钱够就挖地或买包（挖地价不超过包价两倍时先挖），包轮着买已开的；
//! 包里先拿没见过的卡，其次拿能多起反应的；仓库里成对就叠，能叠到场上就叠；
//! 家具放进多起反应最多的房，房型放进还没房型的房，奖励敌人马上叫进来，通道卡铺在入口房旁边。
//! s = 选卡和放卡时往后试 400 拍。每分钟打一行；最后列出起得最多的几条链。
use dicheng::{content, CardKind, Game};
use std::collections::BTreeMap;

fn best_room(g: &Game, h: usize) -> Option<(usize, i64)> {
    let c = content();
    let id = &g.hand[h].id;
    let mut best: Option<(usize, i64)> = None;
    for r in 0..g.rooms.len() {
        if !g.usable(r) {
            continue;
        }
        let ok = match c.card(id) {
            CardKind::Furn(_) => g.rooms[r].furn.len() < g.slots(r),
            CardKind::Room(_) => g.rooms[r].rtype.is_none(),
            _ => false,
        };
        if !ok {
            continue;
        }
        let n = g.preview(h, r).len() as i64;
        if best.is_none_or(|b| n > b.1) {
            best = Some((r, n));
        }
    }
    best
}

fn run(g: &Game, beats: u64) -> i64 {
    let mut t = g.clone();
    let e0 = t.earned;
    for _ in 0..beats {
        t.beat();
    }
    t.earned - e0
}

fn smart_room(g: &Game, h: usize) -> Option<(usize, i64)> {
    let c = content();
    let id = &g.hand[h].id;
    let idle = run(g, 400);
    let mut best: Option<(usize, i64)> = None;
    for r in 0..g.rooms.len() {
        let ok = g.usable(r)
            && match c.card(id) {
                CardKind::Furn(_) => g.rooms[r].furn.len() < g.slots(r),
                CardKind::Room(_) => true,
                _ => false,
            };
        if !ok {
            continue;
        }
        let mut t = g.clone();
        if t.play(h, r).is_err() {
            continue;
        }
        let v = run(&t, 400);
        if v > idle && best.is_none_or(|b| v > b.1) {
            best = Some((r, v));
        }
    }
    best
}

// 只在 CURVE 请求时测量当晚的购买力；在副本上按最低报价连续买包。
fn affordable_packs(game: &Game) -> u32 {
    let mut g = game.clone();
    let start = g.packs;
    loop {
        if !g.offer.is_empty() {
            g.pick(0).unwrap();
        }
        let cheapest = (0..content().packs.len())
            .filter(|&p| g.pack_open(p) && !g.card_pool(p).is_empty())
            .min_by_key(|&p| g.pack_price(p));
        if cheapest.is_none_or(|p| g.buy_pack(p).is_err()) {
            return g.packs - start;
        }
    }
}

fn main() {
    let mins: u64 = std::env::args()
        .nth(1)
        .and_then(|x| x.parse().ok())
        .unwrap_or(30);
    let seed: u64 = std::env::args()
        .nth(2)
        .and_then(|x| x.parse().ok())
        .unwrap_or(1);
    let quiet = std::env::args().nth(3).is_some_and(|x| x.contains('q'));
    let smart = std::env::args().nth(3).is_some_and(|x| x.contains('s'));
    let c = content();
    let mut g = Game::new(seed);
    // META=1：局外全部解锁（设施、门路、卡）。
    if std::env::var("META").is_ok() {
        g.meta.owned = c.meta.shop.iter().map(|x| x.0.clone()).collect();
        if let Ok(only) = std::env::var("META_ONLY") {
            g.meta.owned.retain(|x| only.split(',').any(|o| o == x));
        }
        g.meta.cards = c.meta.cards.iter().map(|card| card.id.clone()).collect();
    }
    let curve = std::env::var_os("CURVE").is_some();
    let beats_per_min = 150;
    let mut seen_cards: Vec<String> = Vec::new();
    let mut chains: BTreeMap<String, (u32, i64)> = BTreeMap::new();
    let mut last_log = 0;
    // 小怪：被扣点几次、倒下几次。
    let mut mob_hits: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    let mut placed: Vec<String> = Vec::new();
    let mut next_pack = 0usize;
    // 夜里看预演收回的卡，之后不再自动打出。
    let mut benched: Vec<String> = Vec::new();
    let mut per_tier: BTreeMap<usize, Vec<(String, i64)>> = BTreeMap::new();
    // 讨伐队员的结局：home（活着出门）、fled（吓跑）、dead（倒下）。
    let mut raid_ends: BTreeMap<String, u32> = BTreeMap::new();
    for b in 1..=mins * beats_per_min {
        if g.phase == dicheng::Phase::Night && g.over.is_none() {
            // 夜里：明天有讨伐就买断铁匠铺里便宜的货，然后天亮。
            if g.next_raid_day() == Some(g.day + 1) {
                for k in 0..c.goods.len() {
                    let sh = &g.shelves[k];
                    if sh.real + sh.fake > 0 && g.buyout_cost(k) * 4 <= g.magic {
                        let _ = g.buyout(c.goods[k].attr);
                    }
                }
            }
            // 首领三选一：先拿没有的。
            if g.offer
                .iter()
                .any(|x| matches!(c.card(&x.id), CardKind::Boss(_)))
            {
                let k = g
                    .offer
                    .iter()
                    .position(|x| !seen_cards.contains(&x.id))
                    .unwrap_or(0);
                seen_cards.push(g.offer[k].id.clone());
                if !quiet {
                    println!("{:>5} 拿首领 {}", b, g.offer[k].id);
                }
                g.pick(k).unwrap();
            }
            // 手上有首领：每间房试摆，看明天的预演（扛不扛得住优先，再看收成），摆到最好的房。
            while let Some(h) = g
                .hand
                .iter()
                .position(|x| matches!(c.card(&x.id), CardKind::Boss(_)))
            {
                let mut best: Option<(bool, i64, usize)> = None;
                for r in 0..g.rooms.len() {
                    let mut t = g.clone();
                    if t.play(h, r).is_err() {
                        continue;
                    }
                    let (v, held) = t.tomorrow(None);
                    let k = (held != Some(false), v, r);
                    if best.is_none_or(|b| (k.0, k.1) > (b.0, b.1)) {
                        best = Some(k);
                    }
                }
                match best {
                    Some((_, _, r)) => {
                        let id = g.hand[h].id.clone();
                        g.play(h, r).unwrap();
                        if !quiet {
                            println!("{:>5} 首领 {} 摆在 {}", b, id, r);
                        }
                    }
                    None => {
                        benched.push(g.hand[h].id.clone());
                        break;
                    }
                }
            }
            if std::env::var("GUARD").is_ok() {
                // 像玩家看预演那样：逐件试着收回场上的家具，明天收成变多就收回（一遍）。
                let mut best = g.tomorrow(None).0;
                for r in 0..g.rooms.len() {
                    let mut s = 0;
                    while s < g.rooms[r].furn.len() {
                        let mut t = g.clone();
                        let id = c.furniture[g.rooms[r].furn[s].0].id.clone();
                        if t.take_back(r, s).is_ok() {
                            let v = t.tomorrow(None).0;
                            if v > best * 11 / 10 {
                                benched.push(id);
                                g = t;
                                best = v;
                                continue;
                            }
                        }
                        s += 1;
                    }
                }
            }
            if let Ok(path) = std::env::var("TUNE") {
                // 调数：每晚记一行。明天换 10 个随机种子的收成（看运气占多少），招揽 +1 的收成。
                let noise: Vec<i64> = (0..10).map(|k| g.tomorrow(Some(1000 + k)).0).collect();
                let (base, held) = g.tomorrow(None);
                if std::env::var("DUMP")
                    .ok()
                    .and_then(|x| x.parse::<u32>().ok())
                    == Some(g.day)
                {
                    std::fs::write(
                        format!("{path}.state.json"),
                        serde_json::to_string(&g).unwrap(),
                    )
                    .unwrap();
                }
                let fc = g.forecast();
                let top = fc["list"]
                    .as_array()
                    .and_then(|l| {
                        l.iter()
                            .max_by_key(|e| e["total"].as_i64().unwrap_or(0))
                            .cloned()
                    })
                    .unwrap_or_default();
                let top_rows: Vec<String> = top["steps"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|x| format!("{}@{}", x["row"].as_str().unwrap_or(""), x["room"]))
                    .collect();
                // 收盘凭据来自实战；top 描述此刻布置下的下一天。
                let line = serde_json::json!({"receipt": g.day_receipt, "top": {"kind": top["kind"], "total": top["total"], "rows": top_rows, "path": top["path"]}, "day": g.day, "earned": g.rates.last(), "tier": g.tier, "magic": g.magic,
                    "packs": g.packs, "rooms": (0..g.rooms.len()).filter(|&r| g.usable(r)).count(), "expands": g.expands,
                    "losses": g.losses, "held_total": g.held, "next": base, "next_held": held, "noise": noise,
                    "defense": g.tomorrow_defense(), "kit": dicheng::Game::raid_kit(g.day + 1), "party": dicheng::Game::raid_strength(g.day + 1, 0).0,
                    "furn": g.rooms.iter().map(|r| r.furn.len()).sum::<usize>(), "lv": g.rooms.iter().flat_map(|r| r.furn.iter().map(|f| f.1)).sum::<u32>()});
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .unwrap();
                writeln!(f, "{line}").unwrap();
            }
            g.dawn().unwrap();
            if let Some(r) = &g.raid {
                if std::env::var("RAID").is_ok() {
                    println!(
                        "{:>5} 讨伐 第{}天 目标 {} 属性 {:?} 名单 {:?} 坚定 {}",
                        g.beats,
                        g.day,
                        r.target,
                        r.attr.map(|a| c.tags[a as usize].clone()),
                        g.roster
                            .iter()
                            .map(|&k| c.kinds[k].id.clone())
                            .collect::<Vec<_>>(),
                        dicheng::Game::raid_kit(g.day)
                    );
                }
            }
        }
        g.beat();
        // 此刻已真实入夜，包括触发退休的末日。数值观测不影响机器人或随机流。
        if curve && g.phase == dicheng::Phase::Night {
            let row = serde_json::json!({
                "day": g.day, "earned": g.rates.last(), "held": g.held, "waves": g.wave_no,
                "packs": g.packs, "affordable": (g.day == 4).then(|| affordable_packs(&g)),
                "raid_bounty": g.day_receipt.as_ref().map(|r| r.raid_bounty),
                "retired": g.over.is_some()
            });
            println!("CURVE {row}");
        }
        for f in &g.fx {
            if f.get("exit").is_some() && f["raid"] == true {
                *raid_ends
                    .entry(f["end"].as_str().unwrap_or("?").to_string())
                    .or_insert(0u32) += 1;
            }
            if let Some(m) = f.get("mob").and_then(|m| m.as_str()) {
                let e = mob_hits.entry(m.to_string()).or_insert((0, 0));
                e.0 += 1;
                if f["left"] == 0 {
                    e.1 += 1;
                }
            }
        }
        g.fx.clear();
        if !g.offer.is_empty() {
            let mut k = g
                .offer
                .iter()
                .position(|x| !seen_cards.contains(&x.id))
                .unwrap_or(0);
            if smart {
                let mut bestv = i64::MIN;
                for i in 0..g.offer.len() {
                    let mut t = g.clone();
                    t.pick(i).unwrap();
                    let h = t.hand.len() - 1;
                    let v = match c.card(&t.hand[h].id) {
                        CardKind::Foe(_) => {
                            let _ = t.play(h, 0);
                            run(&t, 400)
                        }
                        CardKind::Pass(_) => 0,
                        _ => smart_room(&t, h).map_or(0, |x| x.1),
                    };
                    if v > bestv {
                        bestv = v;
                        k = i;
                    }
                }
            }
            let id = g.offer[k].id.clone();
            seen_cards.push(id.clone());
            g.pick(k).unwrap();
            if !quiet {
                println!("{:>5} 拿 {}", b, id);
            }
        }
        // 叠卡：先叠到场上，再在仓库里两两叠。
        'stack: loop {
            for h in 0..g.hand.len() {
                for r in 0..g.rooms.len() {
                    for s in (0..g.rooms[r].furn.len()).chain([99]) {
                        if g.stack(h, r, s).is_ok() {
                            continue 'stack;
                        }
                    }
                }
                if g.merge(h).is_ok() {
                    continue 'stack;
                }
            }
            break;
        }
        // 打出仓库里的卡。
        let mut h = 0;
        while h < g.hand.len() {
            let id = g.hand[h].id.clone();
            if benched.contains(&id) {
                h += 1;
                continue;
            }
            match c.card(&id) {
                CardKind::Foe(_) => {
                    if g.play(h, 0).is_ok() {
                        continue;
                    }
                }
                CardKind::Util(u) => {
                    let r = match c.utils[u].as_str() {
                        "expand" => (0..g.rooms.len())
                            .filter(|&r| g.usable(r) && g.rooms[r].extra < c.expand_max)
                            .max_by_key(|&r| g.rooms[r].furn.len()),
                        "upgrade" => (0..g.rooms.len())
                            .filter(|&r| g.usable(r) && !g.rooms[r].furn.is_empty())
                            .max_by_key(|&r| g.rooms[r].furn.len()),
                        _ => Some(0),
                    };
                    if let Some(r) = r {
                        if g.play(h, r).is_ok() {
                            continue;
                        }
                    }
                }
                CardKind::Pass(p) => {
                    if !c.passes[p].block {
                        let mut done = false;
                        'lay: for a in 0..g.rooms.len() {
                            for nb in c.near(a) {
                                if g.open_way(a, nb)
                                    && g.edge(a, nb).is_none()
                                    && g.lay(h, a, nb).is_ok()
                                {
                                    done = true;
                                    break 'lay;
                                }
                            }
                        }
                        if done {
                            continue;
                        }
                    }
                }
                _ => {
                    let pick = if smart && !placed.contains(&id) {
                        best_room(&g, h)
                    } else if smart {
                        if b % 30 == 0 {
                            smart_room(&g, h)
                        } else {
                            None
                        }
                    } else {
                        best_room(&g, h)
                    };
                    if let Some((r, _)) = pick {
                        if g.play(h, r).is_ok() {
                            placed.push(id);
                            continue;
                        }
                    } else if !placed.contains(&id) && matches!(c.card(&id), CardKind::Furn(_)) {
                        // 新卡放不下：从家具最多的房里拿回最低级的一件，腾出位置。
                        let r = (0..g.rooms.len())
                            .filter(|&r| g.usable(r))
                            .max_by_key(|&r| g.rooms[r].furn.len())
                            .unwrap();
                        if let Some(s) =
                            (0..g.rooms[r].furn.len()).min_by_key(|&s| g.rooms[r].furn[s].1)
                        {
                            g.take_back(r, s).unwrap();
                            let h2 = g.hand.iter().position(|x| x.id == id).unwrap();
                            if g.play(h2, r).is_ok() {
                                placed.push(id);
                                h = 0;
                                continue;
                            }
                        }
                    }
                }
            }
            h += 1;
        }
        if g.over.is_some() {
            break;
        }
        // 魔力多了：招揽、扩建满了的房。
        if g.phase == dicheng::Phase::Day {
            if std::env::var("NOEXPAND").is_err() && g.expand_cost() * 3 <= g.magic {
                if let Some(r) = (0..g.rooms.len())
                    .filter(|&r| {
                        g.usable(r)
                            && g.rooms[r].extra < c.expand_max
                            && g.rooms[r].furn.len() >= g.slots(r)
                    })
                    .max_by_key(|&r| g.rooms[r].furn.len())
                {
                    let _ = g.expand(r);
                }
            }
        }
        if g.offer.is_empty() {
            let only: Option<String> = std::env::var("PACK").ok();
            let mut open: Vec<usize> = (0..c.packs.len())
                .filter(|&p| g.pack_open(p) && !g.card_pool(p).is_empty())
                .collect();
            if let Some(o) = &only {
                let f: Vec<usize> = open
                    .iter()
                    .copied()
                    .filter(|&p| &c.packs[p].id == o)
                    .collect();
                if !f.is_empty() {
                    open = f;
                }
            }
            // 每种包各涨各的价：买现价最低的那种（同价轮着买）。
            let _ = next_pack;
            let p = *open
                .iter()
                .min_by_key(|&&p| {
                    (
                        g.pack_price(p),
                        (p + open.len() - next_pack % open.len()) % open.len(),
                    )
                })
                .unwrap();
            let dig = (0..g.rooms.len()).find(|&r| g.can_dig(r));
            if let Some(r) = dig.filter(|_| g.dig_cost() <= g.pack_price(p) * 2) {
                if g.magic >= g.dig_cost() {
                    g.dig(r).unwrap();
                    if !quiet {
                        println!("{:>5} 挖开 {}", b, r);
                    }
                }
            } else if g.magic >= g.pack_price(p) {
                g.buy_pack(p).unwrap();
                next_pack += 1;
            }
        }
        for l in g
            .log
            .iter()
            .filter(|l| l.at > last_log || (last_log == 0 && l.at == 0))
        {
            if l.key == "walk" {
                let rows: Vec<String> = l.args["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string())
                    .filter(|x| x != "tell")
                    .collect();
                if rows.len() >= 3 {
                    let mut k: Vec<String> = Vec::new();
                    for r in rows {
                        if !k.contains(&r) {
                            k.push(r);
                        }
                    }
                    let key = k.join(" ");
                    if !chains.contains_key(&key) {
                        per_tier
                            .entry(g.tier)
                            .or_insert_with(Vec::new)
                            .push((key.clone(), l.args["total"].as_i64().unwrap()));
                    }
                    if let Some(v) = per_tier.get_mut(&g.tier) {
                        if let Some(x) = v.iter_mut().find(|x| x.0 == key) {
                            x.1 = x.1.max(l.args["total"].as_i64().unwrap());
                        }
                    }
                    let e = chains.entry(key).or_insert((0, 0));
                    e.0 += 1;
                    e.1 = e.1.max(l.args["total"].as_i64().unwrap());
                }
            }
            if matches!(
                l.key.as_str(),
                "wave" | "wave_held" | "wave_lost" | "buyout" | "exposed" | "retire" | "night"
            ) && !quiet
            {
                println!("{:>5} {} {}", b, l.key, l.args);
            }
            if l.key == "tier" && !quiet {
                println!("{:>5} 第 {} 档 {}", b, l.args["tier"], l.args["cards"]);
            }
        }
        last_log = g.beats;
        if b % beats_per_min == 0 && !quiet {
            println!(
                "{:>3}分 魔力 {} 累计 {} 最高 {} 走 {} 死 {} 包 {} 档 {} 房 {} 仓 {} 平 {}",
                b / beats_per_min,
                g.magic,
                g.earned,
                g.best,
                g.walks,
                g.deaths,
                g.packs,
                g.tier,
                g.rooms.iter().filter(|r| r.dug).count(),
                g.hand.len(),
                g.flat_count()
            );
        }
    }
    let mut v: Vec<_> = chains.into_iter().collect();
    v.sort_by_key(|x| -(x.1 .0 as i64));
    println!("链 {} 种；最常见：", v.len());
    for (k, (n, best)) in v.iter().take(8) {
        println!("  {:>4} 次 最高 {:>8}  {}", n, best, k);
    }
    for (t, v) in &per_tier {
        let mut v = v.clone();
        v.sort_by_key(|x| -x.1);
        println!(
            "档{} 新链 {} 种，最好：{}",
            t,
            v.len(),
            v.iter()
                .take(3)
                .map(|x| format!("{}={}", x.0, x.1))
                .collect::<Vec<_>>()
                .join(" | ")
        );
    }
    let mut lay = String::new();
    for (r, room) in g.rooms.iter().enumerate().filter(|x| x.1.dug) {
        lay += &format!(
            " [{} {:?} {:?}]",
            r,
            room.rtype.map(|t| &c.room_types[t.0].id),
            room.furn
                .iter()
                .map(|f| format!("{}{}", c.furniture[f.0].id, f.1))
                .collect::<Vec<_>>()
        );
    }
    println!("布局{}", lay);
    println!(
        "城 货架 {:?} 热度 {:?} 告示 {:?} 买断/掉包/收买 {:?}",
        c.goods
            .iter()
            .zip(&g.shelves)
            .map(|(x, s)| format!("{}:{}/{}", x.id, s.real, s.fake))
            .collect::<Vec<_>>(),
        (0..c.tags.len())
            .filter(|&t| g.heat[t] > 0)
            .map(|t| format!("{}={}", c.tags[t], g.heat[t]))
            .collect::<Vec<_>>(),
        (0..c.tags.len() as u8)
            .filter(|&t| g.notice(t))
            .map(|t| c.tags[t as usize].clone())
            .collect::<Vec<_>>(),
        g.deals
    );
    let mobs_on: Vec<String> = g
        .rooms
        .iter()
        .flat_map(|r| r.furn.iter())
        .filter(|f| c.furniture[f.0].hp > 0)
        .map(|f| c.furniture[f.0].id.clone())
        .collect();
    println!("小怪 场上 {:?} 扣点/倒下 {:?}", mobs_on, mob_hits);
    println!("扩建 {} 次 每 {} 拍来人", g.expands, g.arrive_every());
    println!("讨伐结局 {:?}", raid_ends);
    println!(
        "结果 seed={} 累计 {} 最高 {} 档 {} 包 {} 房 {} 天 {} 波 {} 扛住 {} 拍 {}",
        seed,
        g.earned,
        g.best,
        g.tier,
        g.packs,
        g.rooms.iter().filter(|r| r.dug).count(),
        g.day,
        g.wave_no,
        g.held,
        g.beats
    );
}
