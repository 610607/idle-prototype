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

#[test]
fn watched_turns_and_exit_survive_skip_without_changing_the_day() {
    let v = run(json!({"op":"new","seed":1}));
    let entry = v["rooms"]
        .as_array()
        .unwrap()
        .iter()
        .position(|r| r["usable"] == true)
        .unwrap();
    let v = run(json!({"op":"dig","room":entry - 1}));
    let trip = v["forecast"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| {
            p["outward"]
                .as_array()
                .is_some_and(|rooms| rooms.len() >= 2)
        })
        .unwrap();
    let id = trip["id"].as_u64().unwrap();
    let dusk = run(json!({"op":"save_json"}));
    let mut at_night = Value::Null;
    let mut reference = Vec::new();

    for skip in [false, true] {
        run(json!({"op":"load","state":dusk}));
        run(json!({"op":"dawn"}));
        let mut events = Vec::new();
        loop {
            let op = if skip { "next_event" } else { "step" };
            let v = run(json!({"op":op,"watch":id,"n":1,"compact":true}));
            for field in ["watched_fx", "fx"] {
                for event in v[field].as_array().into_iter().flatten() {
                    if event["turn"] == id || event["exit"] == id {
                        events.push(event.clone());
                    }
                }
            }
            if v["day"]["phase"] == "night" {
                break;
            }
        }
        let saved = run(json!({"op":"save_json"}));
        if skip {
            assert_eq!(events, reference);
            assert_eq!(saved, at_night);
        } else {
            let turns: Vec<_> = events.iter().filter(|e| e["turn"] == id).collect();
            let outward = trip["outward"].as_array().unwrap();
            assert_eq!(turns.len(), outward.len() - 1);
            for (turn, edge) in turns.iter().zip(outward.windows(2)) {
                assert_eq!(turn["from"], edge[0]);
                assert_eq!(turn["to"], edge[1]);
            }
            let exit = events.last().unwrap();
            assert_eq!(exit["exit"], id);
            assert_eq!(exit["end"], trip["end"]);
            assert_eq!(exit["room"], trip["endRoom"]);
            assert_eq!(exit["total"], trip["total"]);
            reference = events;
            at_night = saved;
        }
    }
}
