//! 浏览器将存档当作原始字符串转交，随机数的高位必须保留。
use dicheng::command;
use serde_json::{json, Value};

fn run(args: Value) -> Value {
    let result = command(&args);
    assert_eq!(result["ok"], true, "{result}");
    result["r"].clone()
}

#[test]
fn browser_save_preserves_large_seed_and_replays_the_same_day() {
    let seed = u64::MAX - 17;
    run(json!({"op":"new","seed":seed.to_string()}));
    let room = dicheng::content().entry_lot();
    run(json!({"op":"play","hand":0,"room":room}));
    run(json!({"op":"dawn"}));
    let state = run(json!({"op":"save_json"}));
    let parsed: Value = serde_json::from_str(state.as_str().unwrap()).unwrap();
    assert_eq!(parsed["seed"].as_u64(), Some(seed));
    run(json!({"op":"step","n":54}));
    let expected = run(json!({"op":"save_json"}));
    for saved in [state, parsed] {
        run(json!({"op":"load","state":saved}));
        run(json!({"op":"step","n":54}));
        assert_eq!(run(json!({"op":"save_json"})), expected);
    }
}
