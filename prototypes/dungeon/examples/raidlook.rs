use dicheng::*;
fn main() {
    for p in std::env::args().skip(1) {
        let g: Game = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let fc = g.forecast();
        let sq = fc["squads"].as_array().unwrap();
        let raid = sq.last().unwrap();
        let n = g.reachable().len();
        println!(
            "{} 天{} 可达 {} 讨伐走过 {} 人 {:?} raid {}",
            p,
            g.day,
            n,
            raid["visited"].as_array().unwrap().len(),
            raid["kinds"],
            fc["raid"]
        );
        for e in fc["list"].as_array().unwrap() {
            if e["raid"].as_bool() == Some(true) {
                let rows: Vec<String> = e["steps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| format!("{}@{}", s["row"].as_str().unwrap(), s["room"]))
                    .collect();
                println!(
                    "  {} {} path {} rows {}",
                    e["kind"],
                    e["end"],
                    e["path"],
                    rows.join(" ")
                );
            }
        }
    }
}
