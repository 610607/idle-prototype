//! 反应表覆盖报告（#404 第 3 步、#456）：战斗里“同一目标身上”的行按标签查表后，每行落在哪几对标签上、
//! 每个族下有哪些标签、按族对看哪些标签对还没有行、哪些对上有好几行。
//!
//! `cargo run --profile fast --example reaction_report`

use idle_engine::data::{content, Tag};
use idle_engine::mech::battle::Book;
use std::collections::BTreeMap;

fn name(k: u32) -> &'static str {
    Tag::every().nth(k as usize).map_or("?", |t| t.id())
}

fn main() {
    let c = content();
    let book = Book::of_content();
    let t = book.table;
    println!(
        "战斗反应表（同一目标身上）：{} 行，展开后 {} 对",
        t.rows(),
        t.entries()
    );

    // 每行在哪几对上。
    let mut on: BTreeMap<(u32, Option<u32>), Vec<&str>> = BTreeMap::new();
    for n in 0..t.rows() {
        let id = &c.reactions[book.target_rows[n as usize] as usize].id;
        let pairs: Vec<String> = t
            .pairs_of(n)
            .map(|(a, b)| {
                on.entry((a, b)).or_default().push(id);
                match b {
                    Some(b) => format!("{}+{}", name(a), name(b)),
                    None => format!("{}+任意", name(a)),
                }
            })
            .collect();
        let pairs = if pairs.is_empty() {
            "（没有可查的标签，每次都看）".to_string()
        } else {
            pairs.join("、")
        };
        println!("  {id}: {pairs}");
    }

    // 族：每个族下有哪些标签。
    println!("族：");
    for g in Tag::groups() {
        let kids: Vec<&str> = Tag::all()
            .filter(|t| t.parent() == Some(g))
            .map(|t| t.id())
            .collect();
        println!("  {}（{}）: {}", g.id(), g.def().name, kids.join("、"));
    }
    let orphans: Vec<&str> = Tag::all()
        .filter(|t| t.parent().is_none())
        .map(|t| t.id())
        .collect();
    if !orphans.is_empty() {
        println!("  没有族的：{}", orphans.join("、"));
    }

    // 按族对看覆盖：甲落下、对象带着乙（同一个标签不算一对）；乙写“任意”的行也算盖住。
    // 只看挂得上的族（战斗身上的标签）。
    let covered = |a: Tag, b: Tag| {
        on.contains_key(&(a.idx() as u32, Some(b.idx() as u32)))
            || on.contains_key(&(a.idx() as u32, None))
    };
    let held: Vec<Tag> = Tag::groups()
        .filter(|g| g.held_in().next().is_some())
        .collect();
    println!("按族对的覆盖（甲落下、对象带着乙）：");
    for &ga in &held {
        for &gb in &held {
            let mut pairs = 0;
            let mut missing = Vec::new();
            for a in ga.held_in() {
                for b in gb.held_in().filter(|&b| b != a) {
                    pairs += 1;
                    if !covered(a, b) {
                        missing.push(format!("{}+{}", a.id(), b.id()));
                    }
                }
            }
            println!(
                "  {}×{}：{} 对，有行 {}，没行 {}",
                ga.def().name,
                gb.def().name,
                pairs,
                pairs - missing.len(),
                missing.len()
            );
            for m in missing.chunks(8) {
                println!("    {}", m.join("、"));
            }
        }
    }

    // 同一对上有好几行：一样具体的都会算，族的行让给具体的。
    let many: Vec<_> = on.iter().filter(|(_, v)| v.len() > 1).collect();
    println!("同一对上有好几行的：{} 对", many.len());
    for ((a, b), v) in many {
        let b = b.map_or("任意", name);
        println!("  {}+{}: {}", name(*a), b, v.join("、"));
    }
}
