//! 摆放灵敏度：读夜里的局面，试所有单步挪动（挪一件家具、对调两间房），
//! 比较明天的预演：总收成变多少、几个人变了、变在哪。每步一行 JSON。
use dicheng::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn sum_rows(fc: &Value) -> BTreeMap<String, i64> {
    let mut m = BTreeMap::new();
    if let Some(o) = fc["rooms"].as_object() {
        for (_, rows) in o {
            for (k, v) in rows.as_object().unwrap() {
                *m.entry(k.clone()).or_default() += v.as_i64().unwrap();
            }
        }
    }
    m
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let tag = std::env::args().nth(2).unwrap_or_default();
    let g: Game = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let fc0 = g.forecast();
    let e0 = fc0["earned"].as_i64().unwrap();
    let l0 = fc0["list"].as_array().unwrap().clone();
    let r0 = sum_rows(&fc0);
    let mut moves: Vec<(String, Game, BTreeSet<usize>)> = Vec::new();
    let n = g.rooms.len();
    for a in 0..n {
        if !g.usable(a) {
            continue;
        }
        for sa in 0..g.rooms[a].furn.len() {
            for b in 0..n {
                if b == a || !g.usable(b) {
                    continue;
                }
                // 挪到空位，或和 b 的第一件对换
                for sb in [99usize, 0] {
                    let sb2 = if sb == 99 { g.rooms[b].furn.len() } else { 0 };
                    if sb == 0 && g.rooms[b].furn.is_empty() {
                        continue;
                    }
                    let mut t = g.clone();
                    if t.move_card(a, sa, b, sb2).is_ok() {
                        let k = if sb == 99 { "move" } else { "swapcard" };
                        moves.push((format!("{k} {a}.{sa}->{b}"), t, [a, b].into()));
                    }
                }
            }
        }
    }
    for a in 0..n {
        for b in a + 1..n {
            let mut t = g.clone();
            if t.swap_room(a, b).is_ok() {
                moves.push((format!("swaproom {a}<->{b}"), t, [a, b].into()));
            }
        }
    }
    println!(
        "{}",
        json!({"base": true, "tag": tag, "earned": e0, "n": l0.len(), "day": g.day, "rooms": (0..n).filter(|&r| g.usable(r)).count(),
            "furn": g.rooms.iter().map(|r| r.furn.len()).sum::<usize>(), "moves": moves.len(),
            "raid": fc0["raid"], "totals": l0.iter().map(|e| e["total"].clone()).collect::<Vec<_>>()})
    );
    for (name, t, touched) in moves {
        let fc = t.forecast();
        let e1 = fc["earned"].as_i64().unwrap();
        let l1 = fc["list"].as_array().unwrap();
        let kinds0: Vec<&str> = l0.iter().map(|e| e["kind"].as_str().unwrap()).collect();
        let kinds1: Vec<&str> = l1.iter().map(|e| e["kind"].as_str().unwrap()).collect();
        let first_kind =
            (0..kinds0.len().max(kinds1.len())).find(|&i| kinds0.get(i) != kinds1.get(i));
        let m = l0.len().min(l1.len());
        // 按到达序号对齐：同一序号、同一种人才算“同一个人”。
        let (mut d_local, mut d_far, mut d_swapped) = (0i64, 0i64, 0i64);
        let (mut n_local, mut n_far, mut n_path, mut n_end, mut n_swapped) = (0, 0, 0, 0, 0);
        let mut why: BTreeMap<String, i64> = BTreeMap::new();
        for i in 0..m {
            let (a, b) = (&l0[i], &l1[i]);
            let d = b["total"].as_i64().unwrap() - a["total"].as_i64().unwrap();
            if a["kind"] != b["kind"] || a["at"] != b["at"] {
                d_swapped += d;
                if d != 0 || a["kind"] != b["kind"] {
                    n_swapped += 1;
                }
                continue;
            }
            let pa: Vec<u64> = a["path"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_u64().unwrap())
                .collect();
            let pb: Vec<u64> = b["path"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_u64().unwrap())
                .collect();
            if pa != pb {
                n_path += 1;
            }
            if a["end"] != b["end"] {
                n_end += 1;
            }
            let local = pa
                .iter()
                .chain(pb.iter())
                .any(|r| touched.contains(&(*r as usize)));
            if d != 0 {
                if local {
                    d_local += d;
                    n_local += 1;
                } else {
                    d_far += d;
                    n_far += 1;
                    let w = if pa != pb {
                        "far_route"
                    } else if b["changed"] != a["changed"] {
                        "far_touched"
                    } else {
                        "far_other"
                    };
                    *why.entry(w.into()).or_default() += d.abs();
                }
            }
            if d != 0 && local {
                let w = if pa != pb {
                    "local_route"
                } else {
                    "local_same_route"
                };
                *why.entry(w.into()).or_default() += d.abs();
            }
        }
        let tail: i64 = l1[m..]
            .iter()
            .map(|e| e["total"].as_i64().unwrap())
            .sum::<i64>()
            - l0[m..]
                .iter()
                .map(|e| e["total"].as_i64().unwrap())
                .sum::<i64>();
        let r1 = sum_rows(&fc);
        let mut drow: Vec<(String, i64)> = r0
            .keys()
            .chain(r1.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|k| {
                (
                    k.clone(),
                    r1.get(k).copied().unwrap_or(0) - r0.get(k).copied().unwrap_or(0),
                )
            })
            .filter(|x| x.1 != 0)
            .collect();
        drow.sort_by_key(|x| -x.1.abs());
        drow.truncate(6);
        let max_one = (0..m)
            .map(|i| (l1[i]["total"].as_i64().unwrap() - l0[i]["total"].as_i64().unwrap()).abs())
            .max()
            .unwrap_or(0);
        println!(
            "{}",
            json!({"tag": tag, "move": name, "earned": e1, "d": e1 - e0, "n0": l0.len(), "n1": l1.len(), "first_kind": first_kind,
                "d_local": d_local, "n_local": n_local, "d_far": d_far, "n_far": n_far, "d_swapped": d_swapped, "n_swapped": n_swapped, "tail": tail,
                "n_path": n_path, "n_end": n_end, "why": why, "rows": drow, "max_one": max_one,
                "raid0": fc0["raid"]["held"], "raid1": fc["raid"]["held"]})
        );
    }
}
