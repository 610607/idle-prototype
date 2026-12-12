//! 夜里预演明天对不对：预演的名单和路线要和真的走一天一样。
use dicheng::*;
use serde_json::{json, Value};

fn run(v: Value) -> Value {
    let r = command(&v);
    assert!(r["ok"].as_bool().unwrap_or(false), "{v} -> {}", r["err"]);
    r["r"].clone()
}

fn main() {
    run(
        json!({"op": "new", "seed": std::env::args().nth(1).and_then(|x| x.parse::<u64>().ok()).unwrap_or(7)}),
    );
    let mut ok = 0;
    for day in 0..14 {
        let v = run(json!({"op": "view"}));
        let fc = v["forecast"].clone();
        if !v["over"].is_null() {
            break;
        }
        // 夜里买包、放卡，让局面变化。
        let _ = command(&json!({"op": "pack", "pack": 0}));
        let _ = command(&json!({"op": "pick", "k": 0}));
        for _ in 0..3 {
            let _ = command(&json!({"op": "pack", "pack": 0}));
            let _ = command(&json!({"op": "pick", "k": 0}));
        }
        let _ = command(&json!({"op": "dig", "room": 4}));
        let _ = command(&json!({"op": "dig", "room": 6}));
        for _ in 0..6 {
            for r in 0..30 {
                if command(&json!({"op": "play", "hand": 0, "room": r}))["ok"] == true {
                    break;
                }
            }
        }
        let t0 = std::time::Instant::now();
        let _ = run(json!({"op": "unlay", "a": 0, "b": 0}));
        let dt = t0.elapsed();
        let v = run(json!({"op": "view"}));
        let fc2 = v["forecast"].clone();
        run(json!({"op": "dawn"}));
        let mut dfc = Value::Null;
        let mut real_held: Option<bool> = None;
        let mut inside60: Vec<u64> = Vec::new();
        // 真走一天，记下每个人进的房。
        let mut paths: std::collections::BTreeMap<u64, Vec<u64>> = Default::default();
        let mut kinds: Vec<(u64, String)> = Vec::new();
        for b in 0..600 {
            if b == 60 {
                let dv = run(json!({"op": "unlay", "a": 0, "b": 0}));
                dfc = dv["forecast"].clone();
                inside60 = dv["advs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| a["id"].as_u64().unwrap())
                    .collect();
            }
            let v = run(json!({"op": "step"}));
            for f in v["fx"].as_array().into_iter().flatten() {
                if let Some(h) = f["held"].as_bool() {
                    real_held = Some(h);
                }
            }
            for a in v["advs"].as_array().into_iter().flatten() {
                let id = a["id"].as_u64().unwrap();
                if !kinds.iter().any(|x| x.0 == id) {
                    kinds.push((id, a["kind"].as_str().unwrap_or("").into()));
                }
                if let Some(r) = a["room"].as_u64() {
                    let p = paths.entry(id).or_default();
                    if p.last() != Some(&r) {
                        p.push(r);
                    }
                }
            }
            if v["day"]["phase"] == "night" || !v["over"].is_null() {
                break;
            }
        }
        let list = fc2["list"].as_array().cloned().unwrap_or_default();
        let fk: Vec<String> = list
            .iter()
            .map(|e| e["kind"].as_str().unwrap().to_string())
            .collect();
        let rk: Vec<String> = kinds.iter().map(|x| x.1.clone()).collect();
        let fp: Vec<Value> = list.iter().map(|e| e["path"].clone()).collect();
        let rp: Vec<Value> = kinds
            .iter()
            .map(|x| json!(paths.get(&x.0).cloned().unwrap_or_default()))
            .collect();
        // 白天预演：从第 60 拍起剩下的人（含已在里面的）应和实际名单的尾巴一致。
        let dk: Vec<String> = dfc["list"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| e["kind"].as_str().unwrap().to_string())
            .collect();
        let first = inside60
            .iter()
            .filter_map(|id| kinds.iter().position(|x| x.0 == *id))
            .min()
            .unwrap_or(kinds.len());
        let dfrom = dfc["from"].clone();
        let day_ok = dfrom == json!(60) && dk == rk[first..];
        let same = fk == rk && fp == rp;
        if !day_ok {
            println!("  白天预演不对 from {dfrom} {dk:?} {:?}", &rk[first..]);
        }
        let raid_ok = fc2["raid"]["held"]
            .as_bool()
            .is_none_or(|h| Some(h) == real_held);
        if !raid_ok {
            println!("  讨伐不对 预演 {} 实际 {:?}", fc2["raid"], real_held);
        }
        if same && day_ok && raid_ok {
            ok += 1;
        }
        let changed = list.iter().filter(|e| !e["changed"].is_null()).count();
        println!(
            "{:?} 第 {} 天 预演 {} 人（买包前 {} 人） 改道 {} 标记 {} 叫来 {} 一致 {}",
            dt,
            day + 1,
            fk.len(),
            fc["list"].as_array().map_or(0, |x| x.len()),
            changed,
            fc2["marks"].as_array().map_or(0, |x| x.len()),
            fc2["called"].as_array().map_or(0, |x| x.len()),
            same
        );
        if !same {
            println!("  预演 {fk:?}\n  实际 {rk:?}\n  {fp:?}\n  {rp:?}");
        }
        if let Some(e) = list.iter().find(|e| !e["changed"].is_null()) {
            println!("  例 {}", e);
        }
    }
    println!("一致 {ok}");
}
