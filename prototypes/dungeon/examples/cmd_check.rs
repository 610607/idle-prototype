//! 命令冒烟：开局在夜里、天亮、走拍到入夜、夜里放和压传闻、挪卡、一局走完。
use dicheng::command;
use serde_json::{json, Value};

fn run(v: Value) -> Value {
    let r = command(&v);
    if !r["ok"].as_bool().unwrap() {
        println!("{} -> {}", v, r["err"]);
    }
    r
}

fn main() {
    let v = run(json!({"op": "new", "seed": 3}));
    println!("day {} wave {}", v["r"]["day"], v["r"]["wave"]);
    run(json!({"op": "step", "n": 5}));
    run(json!({"op": "play", "hand": 0, "room": 5}));
    run(json!({"op": "dawn"}));
    let mut n = 0;
    loop {
        let v = run(json!({"op": "step", "n": 10}));
        n += 10;
        if v["r"]["day"]["phase"] == "night" {
            println!(
                "入夜 第 {} 天 走了 {} 拍 魔力 {} 传闻 {}",
                v["r"]["day"]["no"],
                n,
                v["r"]["magic"],
                v["r"]["pool"].as_array().unwrap().len()
            );
            break;
        }
    }
    let v = run(json!({"op": "plant", "room": 5, "attr": "blade"}));
    println!("放传闻后 {} 价 {}", v["r"]["pool"], v["r"]["rumor_cost"]);
    run(json!({"op": "hush", "k": 0}));
    run(json!({"op": "dawn"}));
    run(json!({"op": "plant", "room": 5, "attr": "blade"}));
    for _ in 0..40 {
        run(json!({"op": "step", "n": 100000}));
        let v = run(json!({"op": "view"}));
        if !v["r"]["over"].is_null() {
            println!("over {} day {}", v["r"]["over"], v["r"]["day"]);
            break;
        }
        run(json!({"op": "dawn"}));
    }
}
