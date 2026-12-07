//! 反应表覆盖报告（#404 第 3 步）：战斗里“同一目标身上”的行按标签查表后，每行落在哪几对标签上、
//! 哪些标签对还没有行、哪些对上有好几行，写在族上的行展开到了哪些标签。
//!
//! `cargo run --profile fast --example reaction_report`

use idle_engine::data::{content, Tag};
use idle_engine::mech::battle::Book;
use std::collections::BTreeMap;

fn name(k: u32) -> &'static str {
    Tag::all().nth(k as usize).map_or("?", |t| t.id())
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

    // 族：有上级的标签。
    let fams: Vec<Tag> = Tag::all().filter(|t| t.parent().is_some()).collect();
    if fams.is_empty() {
        println!("族：tags.json 里还没有写 parent 的标签");
    } else {
        println!("族：");
        for t in fams {
            println!(
                "  {} 的上级是 {}",
                t.id(),
                t.parent().map_or("?", |p| p.id())
            );
        }
    }

    // 状态标签两两：甲落下、对象带着乙。
    let states: Vec<Tag> = Tag::states().collect();
    let mut missing = Vec::new();
    for &a in &states {
        for &b in &states {
            if a != b && !on.contains_key(&(a.idx() as u32, Some(b.idx() as u32))) {
                missing.push(format!("{}+{}", a.id(), b.id()));
            }
        }
    }
    println!(
        "状态标签两两（{} 种，{} 对）里没有行的：{} 对",
        states.len(),
        states.len() * states.len().saturating_sub(1),
        missing.len()
    );
    for m in missing.chunks(8) {
        println!("  {}", m.join("、"));
    }

    // 同一对上有好几行：一样具体的都会算，族的行让给具体的。
    let many: Vec<_> = on.iter().filter(|(_, v)| v.len() > 1).collect();
    println!("同一对上有好几行的：{} 对", many.len());
    for ((a, b), v) in many {
        let b = b.map_or("任意", name);
        println!("  {}+{}: {}", name(*a), b, v.join("、"));
    }
}
