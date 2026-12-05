//! 战斗句式的读写足迹（#215 算子化，`data/footprint.rs`）：每条句式读什么、写什么，以及同一个
//! 时机里“先后会影响结果”的句式对（一方写的量另一方读或写）。
//!
//! ```text
//! cargo run --profile fast --example footprints            # 摘要
//! cargo run --profile fast --example footprints -- --all   # 连每条句式的足迹
//! ```

use idle_engine::data::footprint::{battle_sentences, Field};
use idle_engine::data::grammar::Touches;
use std::collections::BTreeMap;

fn main() {
    let all = std::env::args().any(|a| a == "--all");
    let list = battle_sentences();
    let mut by_when: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let fps: Vec<_> = list.iter().map(|(_, s)| s.footprint()).collect();
    for (i, (_, s)) in list.iter().enumerate() {
        by_when.entry(format!("{:?}", s.when)).or_default().push(i);
    }
    println!("battle sentences: {}", list.len());
    let mut writes: BTreeMap<Field, usize> = BTreeMap::new();
    let mut reads: BTreeMap<Field, usize> = BTreeMap::new();
    for fp in &fps {
        for f in &fp.writes {
            *writes.entry(*f).or_default() += 1;
        }
        for f in &fp.reads {
            *reads.entry(*f).or_default() += 1;
        }
    }
    println!("written by: {writes:?}");
    println!("read by:    {reads:?}");
    println!("\nby moment (sentences, pairs whose order matters / all pairs):");
    for (when, ix) in &by_when {
        let mut clash = 0;
        let mut pairs = 0;
        for (a, &i) in ix.iter().enumerate() {
            for &j in &ix[a + 1..] {
                pairs += 1;
                if fps[i].clashes(&fps[j]) {
                    clash += 1;
                }
            }
        }
        println!("  {when}: {} sentences, {clash}/{pairs}", ix.len());
    }
    if all {
        println!();
        for ((src, s), fp) in list.iter().zip(&fps) {
            println!(
                "{src} [{:?}] reads {:?} writes {:?}",
                s.when, fp.reads, fp.writes
            );
        }
    }
}
