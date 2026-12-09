use dicheng::command;
use serde_json::{json, Value};

fn run(query: Value) -> Value {
    let reply = command(&query);
    assert_eq!(reply["ok"], true, "{query}: {reply}");
    reply["r"].clone()
}

#[test]
fn fast_forward_reconstructs_the_full_view_through_nightfall() {
    let night = run(json!({"op": "new", "seed": 7}));
    let entry = night["rooms"]
        .as_array()
        .unwrap()
        .iter()
        .position(|r| r["usable"] == true)
        .unwrap();
    run(json!({"op": "play", "hand": 0, "room": entry}));
    let mut last = run(json!({"op": "dawn"}));
    for _ in 0..500 {
        let mut patch = run(json!({"op": "step", "compact": true, "n": 2}));
        for (i, room) in patch["rooms"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            if room.is_null() {
                *room = last["rooms"][i].clone();
            }
        }
        if patch.get("forecast").is_none() {
            patch["forecast"] = last["forecast"].clone();
        }
        let log = patch["log"].as_array_mut().unwrap();
        log.extend(last["log"].as_array().unwrap().iter().cloned());
        log.truncate(80);
        let mut full = run(json!({"op": "view"}));
        // Reading the view clears the preceding command's animation events.
        full["fx"] = patch["fx"].clone();
        assert_eq!(patch, full, "beat {}", patch["beats"]);
        if patch["day"]["phase"] == "night" {
            return;
        }
        last = patch;
    }
    panic!("day did not end");
}
