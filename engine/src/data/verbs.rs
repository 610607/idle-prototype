//! 动词总表（#560，docs/tags.md“还要做的”第 2 条）：反应表里每一种场合用得到的动词都登记在
//! 这一张表里，按动的是什么分（标签、数、位置、认知、行动、规则），写明要对方有什么（血、钱、
//! 货）和哪些场合收它。读入时查：反应表每一行用的动词都在表里，而且这个场合收它。
//!
//! 执行还在各自的地方（战斗的 `battle/verbs.rs`，小镇碰面的 `mech::skirmish`），以后并成一处时
//! 照这张表的“要什么”跳过不满足的行。

use super::skirmish::MetStep;
use super::{Occasion, ReactionRow};

/// 动的是什么。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Moves {
    /// 得到、失去、叠层、转给别人。
    Tag,
    /// 伤、治、付钱、交货、改一个量。
    Number,
    /// 离开、换位置。
    Place,
    /// 认定、改主意。
    Belief,
    /// 多一次行动、打断、晃一下、挡刀。
    Act,
    /// 常驻修正、规则开关（不执行，由规则去读）。
    Rule,
}

/// 要对方有什么才做得成。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Needs {
    Nothing,
    /// 血（战斗单位、小地图上的人）。
    Hp,
    /// 钱袋。
    Purse,
    /// 货。
    Goods,
}

/// 表里一行。
#[derive(Copy, Clone, Debug)]
pub struct Word {
    /// 表里写的名字（`verb` 的值；格子、道具、听到不一样的那几种行是字段名）。
    pub name: &'static str,
    pub moves: Moves,
    pub needs: Needs,
    /// 哪些场合的行收它。
    pub at: &'static [Occasion],
}

/// 句式（`do` 写成 `sentence::Outcome`）的场合：战斗和旧家地图。
const SENTENCE: &[Occasion] = &[
    Occasion::Target,
    Occasion::Tile,
    Occasion::Adjacent,
    Occasion::Pass,
    Occasion::Defend,
    Occasion::Carry,
];

const fn w(name: &'static str, moves: Moves, needs: Needs, at: &'static [Occasion]) -> Word {
    Word {
        name,
        moves,
        needs,
        at,
    }
}

/// 动词总表。句式动词的名字和 [`super::verb::VERBS`] 一一对上（测试拦着）。
pub const WORDS: &[Word] = &[
    // 句式动词（`verb::VERBS`）
    w("add", Moves::Number, Needs::Nothing, SENTENCE),
    w("set", Moves::Number, Needs::Nothing, SENTENCE),
    w("convert", Moves::Tag, Needs::Nothing, SENTENCE),
    w("hurt", Moves::Number, Needs::Hp, SENTENCE),
    w("heal", Moves::Number, Needs::Hp, SENTENCE),
    w("emit", Moves::Act, Needs::Nothing, SENTENCE),
    w("transfer", Moves::Tag, Needs::Nothing, SENTENCE),
    w("modify", Moves::Rule, Needs::Nothing, SENTENCE),
    w("switch", Moves::Rule, Needs::Nothing, SENTENCE),
    w("damage", Moves::Number, Needs::Hp, SENTENCE),
    w("guard", Moves::Act, Needs::Hp, SENTENCE),
    w("extra_action", Moves::Act, Needs::Nothing, SENTENCE),
    w("spread", Moves::Tag, Needs::Nothing, SENTENCE),
    w("amplify", Moves::Tag, Needs::Nothing, SENTENCE),
    // 离开：战斗里离场，小镇里被押走。
    w(
        "leave",
        Moves::Place,
        Needs::Nothing,
        &[
            Occasion::Target,
            Occasion::Tile,
            Occasion::Adjacent,
            Occasion::Pass,
            Occasion::Defend,
            Occasion::Met,
            Occasion::Saw,
        ],
    ),
    w("swap", Moves::Place, Needs::Nothing, SENTENCE),
    w("interrupt", Moves::Act, Needs::Nothing, SENTENCE),
    w("echo", Moves::Act, Needs::Nothing, SENTENCE),
    // 小镇碰面
    w(
        "gain",
        Moves::Tag,
        Needs::Nothing,
        &[Occasion::Met, Occasion::Saw],
    ),
    w(
        "lose",
        Moves::Tag,
        Needs::Nothing,
        &[Occasion::Met, Occasion::Saw],
    ),
    w(
        "pay",
        Moves::Number,
        Needs::Purse,
        &[Occasion::Met, Occasion::Saw],
    ),
    w(
        "hand",
        Moves::Number,
        Needs::Goods,
        &[Occasion::Met, Occasion::Saw],
    ),
    // 给标签：路过、守城、开打时的格子（行里写 `give`）
    w(
        "give",
        Moves::Tag,
        Needs::Nothing,
        &[
            Occasion::Tile,
            Occasion::Adjacent,
            Occasion::Pass,
            Occasion::Defend,
            Occasion::Ground,
        ],
    ),
    // 放下、待机、听到不一样
    w("daze", Moves::Act, Needs::Nothing, &[Occasion::Put]),
    w("mend", Moves::Number, Needs::Hp, &[Occasion::Rest]),
    w("keep", Moves::Belief, Needs::Nothing, &[Occasion::Doubt]),
];

/// 表里叫这个名字的一行。
pub fn word(name: &str) -> Option<&'static Word> {
    WORDS.iter().find(|x| x.name == name)
}

/// 一行反应用了哪些动词（按表里的名字）。
pub fn used(row: &ReactionRow) -> Vec<&'static str> {
    let steps = |s: &[super::sentence::Outcome]| -> Vec<&'static str> {
        s.iter().map(|o| o.spec().name).collect()
    };
    match row {
        ReactionRow::Target(s) => steps(&s.then),
        ReactionRow::Carry(x) => steps(&x.sentence.then),
        ReactionRow::Tile(t) | ReactionRow::Adjacent(t) => {
            let mut v = steps(&t.then);
            if t.give != 0 {
                v.push("give");
            }
            v
        }
        ReactionRow::Pass(p) => {
            let mut v = steps(&p.then);
            if p.give.is_some() {
                v.push("give");
            }
            v
        }
        ReactionRow::Defend(d) => {
            let mut v = steps(&d.then);
            if d.give.is_some() {
                v.push("give");
            }
            v
        }
        ReactionRow::Met(m) | ReactionRow::Saw(crate::data::skirmish::SawRow(m)) => m
            .then
            .iter()
            .map(|s| match s {
                MetStep::Gain { .. } => "gain",
                MetStep::Lose { .. } => "lose",
                MetStep::Leave { .. } => "leave",
                MetStep::Pay { .. } => "pay",
                MetStep::Hand { .. } => "hand",
            })
            .collect(),
        ReactionRow::Doubt(d) => {
            if d.keep {
                vec!["keep"]
            } else {
                vec![]
            }
        }
        ReactionRow::Ground(_) => vec!["give"],
        ReactionRow::Put(_) => vec!["daze"],
        ReactionRow::Rest(_) => vec!["mend"],
    }
}

/// 读入时查：每一行用的动词都在表里，这个场合也收它。
pub fn problems(rows: &[super::ReactionDef]) -> Vec<String> {
    let mut errs = Vec::new();
    for r in rows {
        let at = r.row.occasion();
        for name in used(&r.row) {
            match word(name) {
                None => errs.push(format!(
                    "reactions.json {}: verb {name} is not in data::verbs",
                    r.id
                )),
                Some(x) if !x.at.contains(&at) => errs.push(format!(
                    "reactions.json {}: {at:?} does not take verb {name}",
                    r.id
                )),
                _ => {}
            }
        }
    }
    errs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sentence_verb_is_in_the_table() {
        for v in super::super::verb::VERBS.iter() {
            assert!(word(v.name).is_some(), "{} is not in data::verbs", v.name);
        }
        let mut names: Vec<_> = WORDS.iter().map(|x| x.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), WORDS.len(), "a verb is in the table twice");
    }
}
