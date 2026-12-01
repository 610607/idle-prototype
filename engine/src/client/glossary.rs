//! 词条（docs/design-v2-one-vocabulary.md“词条卡”）：全游戏一套，网页点开、文字版查到的是
//! 同一份。只告诉玩家“这是什么、它带什么、它读什么、它会碰出什么”，不替他算该选哪个。
//!
//! 全部从内容数据生成：标签读 `tags.json`，反应读 `reactions.json`（这一局在用的行，
//! `mech::reactions::rows`），效果从行里的动词写出来、数字是现在的实际值（当参数传，文字里不写
//! 数字）。不认任何内容 id。界面上反复出现的几个用语（告急、来潮……）是界面自己的词，在这里
//! 列一次。
//!
//! 不进存档，也不进视图：网页按局面的版本号取一次（`Engine::glossary`），文字版的 `term`
//! 和 `info` 读它。

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::data::condition::Qty;
use crate::data::sentence::{Modifier, Of, Outcome, Per, Rel, Sentence};
use crate::data::{
    balance, content, Meet, Occasion, ReactionDef, ReactionRow, SameTag, Tag, TagFamily, TakenMode,
};
use crate::mech::state::GameState;
use crate::t;

/// 一张词条卡。
#[derive(Serialize, Clone, Debug)]
pub struct Term {
    /// `tag.<id>`、`reaction.<id>`、`word.<id>`、`at.<场合>`、`family.<族>`。
    pub id: String,
    /// tag / reaction / word / at / family。
    pub kind: &'static str,
    pub name: String,
    pub icon: String,
    /// 一句说明。
    pub text: String,
    /// 标签的族。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<TagFamily>,
    /// 带着数字的几行：标签自身的效果、用语现在的数。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// 标签、场合的卡：按场合分组的反应表的行。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<RowGroup>,
    /// 反应的卡：它那一行。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<RowView>,
    /// 卡里还能点开的词（词条 id）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub see: Vec<String>,
}

/// 一个场合下的几行。
#[derive(Serialize, Clone, Debug)]
pub struct RowGroup {
    pub at: Occasion,
    /// 场合的名字（“战斗里”“同格”……）。
    pub name: String,
    pub rows: Vec<RowView>,
}

/// 反应表的一行。
#[derive(Serialize, Clone, Debug)]
pub struct RowView {
    /// 反应 id。
    pub id: String,
    /// 它的词条 id。
    pub term: String,
    pub at: Occasion,
    /// 见过（或不用发现）才有名字，之前是“？？？”。
    pub name: String,
    /// 知道它做什么：战斗里的行碰出过（图鉴），城市里的行一直知道。
    pub known: bool,
    /// meet（两个标签相遇）/ give（一边把标签给另一边）/ stack（叠到门槛）。
    pub kind: &'static str,
    /// 这一行点名的标签 id（碰的两个，或叠的那一个）；“同一个标签”的行为空。
    pub tags: Vec<String>,
    /// 哪两样东西怎么碰上（“震荡 碰 侵蚀”“带工坊的建筑挨着带市集的建筑”）。
    pub when: String,
    /// 出什么效果，带现在的数（不知道时为空）。
    pub effects: Vec<String>,
    /// 没碰出过的行：传闻。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rumor: Option<String>,
    /// 一句话写完（文字版和窄屏用）。
    pub line: String,
}

/// 一样东西带什么、读什么。
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct CarryRead {
    /// 带：会挂上、给出的标签（插头）。
    pub writes: Vec<Tag>,
    /// 读：条件里要求、会用掉、因它触发的标签（插座）。
    pub reads: Vec<Tag>,
}

/// 全部词条，加上“读什么”的插座亮不亮要用的事实。
#[derive(Serialize, Clone, Debug, Default)]
pub struct Glossary {
    pub terms: Vec<Term>,
    /// 这一局眼下有人能给的标签（`mech::routine::supplied`）。
    pub supplied: Vec<Tag>,
    /// 条令和建筑带什么、读什么，键是 `doctrine.<id>`、`facility.<id>`（技能、特质、装备的
    /// 在视图里，`reads`/`writes`）。不放进视图：视图的样子不因为界面改动而变。
    pub carries: BTreeMap<String, CarryRead>,
}

impl Glossary {
    pub fn get(&self, id: &str) -> Option<&Term> {
        self.terms.iter().find(|x| x.id == id)
    }

    /// 按 id、去掉前缀的 id 或名字找。
    pub fn find(&self, q: &str) -> Option<&Term> {
        self.get(q).or_else(|| {
            self.terms
                .iter()
                .find(|x| x.name == q || x.id.split_once('.').map(|p| p.1) == Some(q))
        })
    }
}

/// 界面上反复出现的用语（界面自己的词，不是内容）：id 和图标。
const WORDS: [(&str, &str); 6] = [
    ("alert", "alert"),
    ("surge", "surge"),
    ("warden", "garrison"),
    ("threat", "warn"),
    ("trust", "trust"),
    ("med_line", "res-medicine"),
];

fn at_id(at: Occasion) -> &'static str {
    match at {
        Occasion::Target => "target",
        Occasion::Tile => "tile",
        Occasion::Adjacent => "adjacent",
        Occasion::Stacked => "stacked",
    }
}

fn at_icon(at: Occasion) -> &'static str {
    match at {
        Occasion::Target => "trait-resonance",
        Occasion::Tile => "tile-city",
        Occasion::Adjacent => "map",
        Occasion::Stacked => "star",
    }
}

fn family_id(f: TagFamily) -> &'static str {
    match f {
        TagFamily::State => "state",
        TagFamily::Origin => "origin",
    }
}

pub fn at_name(at: Occasion) -> String {
    t!(&format!("glossary.at.{}.name", at_id(at)))
}

/// 万分比写成百分数（去掉多余的零）。
fn pct(bp: i64) -> String {
    if bp % 100 == 0 {
        (bp / 100).to_string()
    } else {
        let s = format!("{:.2}", bp as f64 / 100.0);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// 带正负号的百分数。
fn signed_pct(bp: i64) -> String {
    if bp >= 0 {
        format!("+{}", pct(bp))
    } else {
        format!("-{}", pct(-bp))
    }
}

fn signed(n: i64) -> String {
    if n >= 0 {
        format!("+{n}")
    } else {
        n.to_string()
    }
}

fn tag_names(tags: &[Tag]) -> String {
    tags.iter()
        .map(|t| t.name())
        .collect::<Vec<_>>()
        .join(&t!("glossary.sep"))
}

fn rel(r: Rel) -> String {
    let id = match r {
        Rel::Main => "main",
        Rel::Own => "own",
        Rel::Attacker => "attacker",
        Rel::AllFoes => "all_foes",
        Rel::OtherFoes => "other_foes",
        Rel::AllAllies => "all_allies",
    };
    t!(&format!("glossary.to.{id}"))
}

fn of_text(of: Of) -> String {
    t!(match of {
        Of::MaxHp => "glossary.of.max_hp",
        Of::Atk => "glossary.of.atk",
        Of::Event => "glossary.of.event",
    })
}

/// 一步动词写成一句（带现在的数）。认不出的写动词名。`owner` 是城市里得到产出加成的那座
/// 建筑带的标签（相邻、叠到门槛的行要说清是哪一座）。
fn step_of(o: &Outcome, owner: Option<Tag>) -> String {
    match o {
        Outcome::Set { tags, n: 0, .. } => t!("glossary.do.use_up", tags = tag_names(tags)),
        Outcome::Set { tags, n, .. } => t!("glossary.do.set", tags = tag_names(tags), n = n),
        Outcome::Add {
            q: Qty::Stacks,
            tag: Some(tag),
            n,
            to,
            ..
        } => t!(
            "glossary.do.add_stacks",
            to = rel(*to),
            n = n,
            tag = tag.name()
        ),
        Outcome::Hurt { bp, of, per, to } => {
            let key = if *per == Per::ConsumedStack {
                "glossary.do.hurt_per"
            } else {
                "glossary.do.hurt"
            };
            t!(key, to = rel(*to), pct = pct(*bp as i64), of = of_text(*of))
        }
        Outcome::Heal {
            bp, of, per, to, ..
        } => {
            let key = if *per == Per::ConsumedStack {
                "glossary.do.heal_per"
            } else {
                "glossary.do.heal"
            };
            t!(key, to = rel(*to), pct = pct(*bp as i64), of = of_text(*of))
        }
        Outcome::Convert { to, n } => t!("glossary.do.convert", tag = to.name(), n = n),
        Outcome::ExtraAction {} => t!("glossary.do.extra_action"),
        Outcome::Spread { tag } => t!("glossary.do.spread", tag = tag.name()),
        Outcome::Amplify { n } => t!("glossary.do.amplify", n = n),
        Outcome::Modify(Modifier::Output { bp }) => match owner {
            Some(tag) => t!(
                "glossary.do.output_of",
                tag = tag.name(),
                pct = signed_pct(*bp as i64)
            ),
            None => t!("glossary.do.output", pct = signed_pct(*bp as i64)),
        },
        Outcome::Modify(Modifier::Trust { n }) => {
            t!("glossary.do.trust", n = signed(*n as i64))
        }
        Outcome::Modify(Modifier::Militia { bp }) => {
            t!("glossary.do.militia", pct = signed_pct(*bp as i64))
        }
        o => t!("glossary.do.other", verb = o.spec().name),
    }
}

fn step(o: &Outcome) -> String {
    step_of(o, None)
}

fn effects_of(s: &Sentence) -> Vec<String> {
    let mut v: Vec<String> = s.then.iter().map(step).collect();
    if let Some(n) = s.cost.per_round {
        v.push(t!("glossary.do.per_round", n = n));
    }
    v
}

/// 一行反应：哪两样怎么碰上、出什么，带见没见过。
pub fn row_view(state: &GameState, r: &ReactionDef) -> RowView {
    let at = r.row.occasion();
    let (kind, tags, when, effects): (&'static str, Vec<Tag>, String, Vec<String>) = match &r.row {
        ReactionRow::Target(s) => {
            let (a, b) = r
                .pair()
                .unwrap_or((Tag::states().next().unwrap(), Tag::states().next().unwrap()));
            (
                "meet",
                vec![a, b],
                t!("glossary.when.target", a = a.name(), b = b.name()),
                effects_of(s),
            )
        }
        ReactionRow::Tile(x) | ReactionRow::Adjacent(x) => {
            let tile = at == Occasion::Tile;
            let (tags, when) = match x.meet {
                Meet::Pair(a, b) => (
                    vec![a, b],
                    t!(
                        if tile {
                            "glossary.when.tile_pair"
                        } else {
                            "glossary.when.adjacent_pair"
                        },
                        a = a.name(),
                        b = b.name()
                    ),
                ),
                Meet::Any(SameTag::Same) => (
                    vec![],
                    t!(if tile {
                        "glossary.when.tile_same"
                    } else {
                        "glossary.when.adjacent_same"
                    }),
                ),
            };
            let when = if x.was_this {
                when + &t!("glossary.when.was_this")
            } else {
                when
            };
            if x.give != 0 {
                ("give", tags, when, vec![t!("glossary.do.give", n = x.give)])
            } else {
                let owner = match x.meet {
                    Meet::Pair(a, _) if !tile => Some(a),
                    _ => None,
                };
                (
                    "meet",
                    tags,
                    when,
                    x.then.iter().map(|o| step_of(o, owner)).collect(),
                )
            }
        }
        ReactionRow::Stacked(p) => (
            "stack",
            vec![p.tag],
            t!("glossary.when.stacked", tag = p.tag.name(), n = p.reach),
            p.then.iter().map(|o| step_of(o, Some(p.tag))).collect(),
        ),
    };
    let known = at != Occasion::Target || state.org.codex.get(&r.id).copied().unwrap_or(0) > 0;
    let name = if known {
        r.name.clone()
    } else {
        t!("view.codex.unseen")
    };
    let line = if known {
        t!(
            "glossary.row.known",
            name = name,
            when = when,
            effects = effects.join(&t!("glossary.sep"))
        )
    } else {
        t!("glossary.row.rumor", when = when, text = r.hint)
    };
    RowView {
        id: r.id.clone(),
        term: format!("reaction.{}", r.id),
        at,
        name,
        known,
        kind,
        tags: tags.iter().map(|t| t.id().to_string()).collect(),
        when,
        effects: if known { effects } else { vec![] },
        rumor: (!known).then(|| r.hint.clone()),
        line,
    }
}

/// 这一行和这个标签有没有关系：点了它，或者是“两边同一个标签”而它是归属类（城市里的行）。
fn mentions(r: &ReactionDef, tag: Tag) -> bool {
    match &r.row {
        ReactionRow::Target(_) => r.pair().is_some_and(|(a, b)| a == tag || b == tag),
        ReactionRow::Tile(x) | ReactionRow::Adjacent(x) => match x.meet {
            Meet::Pair(a, b) => a == tag || b == tag,
            Meet::Any(SameTag::Same) => !tag.is_state(),
        },
        ReactionRow::Stacked(p) => p.tag == tag,
    }
}

/// 这一局在用的行，按场合分组，只要 `keep` 留下的。
fn groups(state: &GameState, keep: impl Fn(&ReactionDef) -> bool) -> Vec<RowGroup> {
    Occasion::ALL
        .iter()
        .filter_map(|&at| {
            let rows: Vec<RowView> = crate::mech::reactions::rows(&state.cycle, at)
                .filter(|r| keep(r))
                .map(|r| row_view(state, r))
                .collect();
            (!rows.is_empty()).then(|| RowGroup {
                at,
                name: at_name(at),
                rows,
            })
        })
        .collect()
}

/// 状态类标签带着它本身有什么效果（现在的数）。
fn own_lines(tag: Tag) -> Vec<String> {
    let d = tag.def();
    let mut v = Vec::new();
    if d.backed_by.is_some() {
        v.push(t!("glossary.tag.backed"));
        return v;
    }
    if d.max > 0 {
        v.push(t!("glossary.tag.max", n = d.max));
    }
    if d.num.taken_bp != 0 {
        v.push(match d.taken_mode {
            TakenMode::Add => t!(
                "glossary.tag.taken",
                pct = signed_pct(d.num.taken_bp as i64)
            ),
            TakenMode::Mul => {
                t!(
                    "glossary.tag.taken_hit",
                    pct = signed_pct(d.num.taken_bp as i64)
                )
            }
        });
    }
    if d.num.dealt_bp != 0 {
        v.push(t!(
            "glossary.tag.dealt",
            pct = signed_pct(d.num.dealt_bp as i64)
        ));
    }
    if d.num.dot_bp != 0 {
        v.push(t!("glossary.tag.dot", pct = pct(d.num.dot_bp as i64)));
    }
    if d.dot_decay > 0 {
        v.push(t!("glossary.tag.decay", n = d.dot_decay));
    }
    if d.lose_on_hit > 0 {
        v.push(t!("glossary.tag.lose_on_hit", n = d.lose_on_hit));
    }
    if d.lingers {
        v.push(t!("glossary.tag.lingers"));
    }
    v
}

fn tag_term(state: &GameState, tag: Tag) -> Term {
    let d = tag.def();
    let family = tag.family();
    Term {
        id: format!("tag.{}", tag.id()),
        kind: "tag",
        name: d.name.clone(),
        icon: d.icon.clone(),
        text: d.desc.clone(),
        family: Some(family),
        lines: if tag.is_state() {
            own_lines(tag)
        } else {
            vec![]
        },
        groups: groups(state, |r| mentions(r, tag)),
        row: None,
        see: vec![format!("family.{}", family_id(family))],
    }
}

fn reaction_term(state: &GameState, r: &ReactionDef) -> Term {
    let row = row_view(state, r);
    let mut see: Vec<String> = row.tags.iter().map(|t| format!("tag.{t}")).collect();
    see.dedup();
    see.push(format!("at.{}", at_id(row.at)));
    Term {
        id: row.term.clone(),
        kind: "reaction",
        name: row.name.clone(),
        icon: at_icon(row.at).to_string(),
        text: if row.known {
            row.effects.join(&t!("glossary.sep"))
        } else {
            t!("glossary.rumor", text = r.hint)
        },
        family: None,
        lines: vec![],
        groups: vec![],
        row: Some(row),
        see,
    }
}

fn occasion_term(state: &GameState, at: Occasion) -> Term {
    let id = at_id(at);
    Term {
        id: format!("at.{id}"),
        kind: "at",
        name: at_name(at),
        icon: at_icon(at).to_string(),
        text: t!(&format!("glossary.at.{id}.text")),
        family: None,
        lines: vec![],
        groups: groups(state, |r| r.row.occasion() == at),
        row: None,
        see: vec![],
    }
}

fn family_term(f: TagFamily) -> Term {
    let id = family_id(f);
    let tags: Vec<String> = Tag::all()
        .filter(|t| t.family() == f)
        .map(|t| format!("tag.{}", t.id()))
        .collect();
    Term {
        id: format!("family.{id}"),
        kind: "family",
        name: t!(&format!("glossary.family.{id}.name")),
        icon: tags
            .first()
            .and_then(|x| Tag::named(&x["tag.".len()..]))
            .map(|t| t.def().icon.clone())
            .unwrap_or_default(),
        text: t!(&format!("glossary.family.{id}.text")),
        family: Some(f),
        lines: vec![],
        groups: vec![],
        row: None,
        see: tags,
    }
}

/// 用语现在的数和说明。
fn word_term(state: &GameState, id: &str, icon: &str) -> Term {
    let b = balance();
    let cy = &state.cycle;
    let active = cy.phase == crate::mech::state::Phase::Active;
    let (text, lines, see): (String, Vec<String>, Vec<&str>) = match id {
        "alert" => (
            t!(
                "glossary.word.alert.text",
                restore = b.warden_counter_restore,
                clinic = b.warden_counter_restore_clinic
            ),
            // Between cycles there is no map to count on.
            if active {
                vec![t!(
                    "glossary.word.alert.now",
                    n = crate::mech::world::alert_tiles(state).len()
                )]
            } else {
                vec![]
            },
            vec!["word.warden", "word.surge"],
        ),
        "surge" => {
            let p = cy.pace();
            let mut lines = vec![];
            if p.surge_interval > 0 {
                lines.push(t!(
                    "glossary.word.surge.every",
                    h = p.surge_interval / 3600,
                    m = p.surge_interval % 3600 / 60
                ));
            }
            lines.push(t!("glossary.word.surge.loss", n = b.warden_surge_loss));
            (
                t!("glossary.word.surge.text"),
                lines,
                vec!["word.warden", "word.threat", "word.alert"],
            )
        }
        "warden" => (
            t!(
                "glossary.word.warden.text",
                max = b.warden_max,
                win = b.warden_route_win
            ),
            vec![],
            vec!["word.surge", "word.alert"],
        ),
        "threat" => {
            let r = crate::mech::pressure::reading(state);
            (
                t!("glossary.word.threat.text"),
                if active {
                    vec![t!(
                        "glossary.word.threat.now",
                        n = r.value,
                        level = format!("{:.1}", r.level_bp as f64 / 10_000.0),
                        next = r.next
                    )]
                } else {
                    vec![]
                },
                vec!["word.surge"],
            )
        }
        "trust" => (
            t!(
                "glossary.word.trust.text",
                start = b.trust_start,
                policy = crate::mech::economy::trust_policy(state)
            ),
            vec![],
            vec!["at.stacked"],
        ),
        "med_line" => {
            let m = &state.org.med_line;
            (
                t!("glossary.word.med_line.text"),
                vec![t!(
                    "glossary.word.med_line.now",
                    pct = m.below_pct,
                    reserve = m.reserve
                )],
                vec![],
            )
        }
        _ => (String::new(), vec![], vec![]),
    };
    Term {
        id: format!("word.{id}"),
        kind: "word",
        name: t!(&format!("glossary.word.{id}.name")),
        icon: icon.to_string(),
        text,
        family: None,
        lines,
        groups: vec![],
        row: None,
        see: see.into_iter().map(str::to_string).collect(),
    }
}

/// 全部词条：标签（状态类在前）、反应（这一局在用的行，表里的先后）、场合、族、用语。
pub fn glossary(state: &GameState) -> Glossary {
    let mut terms: Vec<Term> = Tag::all().map(|t| tag_term(state, t)).collect();
    for at in Occasion::ALL {
        terms.extend(
            crate::mech::reactions::rows(&state.cycle, at).map(|r| reaction_term(state, r)),
        );
    }
    terms.extend(Occasion::ALL.iter().map(|&at| occasion_term(state, at)));
    terms.extend([TagFamily::State, TagFamily::Origin].map(family_term));
    terms.extend(WORDS.iter().map(|(id, icon)| word_term(state, id, icon)));
    let supplied: BTreeSet<Tag> = crate::mech::routine::supplied(state);
    let c = content();
    let mut carries = BTreeMap::new();
    for d in &c.doctrines {
        let (writes, reads) = carries_reads(&d.effects);
        carries.insert(format!("doctrine.{}", d.id), CarryRead { writes, reads });
    }
    for f in &c.facilities {
        let (writes, reads) = facility_tags(f);
        carries.insert(format!("facility.{}", f.id), CarryRead { writes, reads });
    }
    Glossary {
        terms,
        supplied: supplied.into_iter().collect(),
        carries,
    }
}

/// 一组句式“带”（会挂上、给出）和“读”（条件里要求、会消耗、因它触发）的标签。
pub fn carries_reads<'a>(rules: impl IntoIterator<Item = &'a Sentence>) -> (Vec<Tag>, Vec<Tag>) {
    let mut w = Vec::new();
    let mut r = Vec::new();
    for s in rules {
        w.extend(s.writes());
        r.extend(s.reads());
    }
    w.sort();
    w.dedup();
    r.sort();
    r.dedup();
    (w, r)
}

/// 一种建筑带的（它的归属类标签、守城时给出去的）和读的（守城句式读的、相邻的行里它碰的
/// 那一边）。按内容里默认在用的行（不含地图才打开的）。
pub fn facility_tags(def: &crate::data::FacilityDef) -> (Vec<Tag>, Vec<Tag>) {
    let (mut w, mut r) = carries_reads(&def.defence);
    w.extend(def.tags.iter().copied());
    for row in content().rows(Occasion::Adjacent).filter(|x| !x.dormant) {
        if let ReactionRow::Adjacent(x) = &row.row {
            if let Meet::Pair(a, b) = x.meet {
                if def.tags.contains(&a) {
                    r.push(b);
                }
            }
        }
    }
    w.sort();
    w.dedup();
    r.sort();
    r.dedup();
    (w, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::api::Engine;
    use crate::mech::intent::Command;

    fn started() -> Engine {
        let mut e = Engine::new(11, 1_700_000_000, "test");
        e.command(&Command::ChooseMap { index: 0 }).unwrap();
        e
    }

    /// 每个标签、每一行在用的反应都有卡；卡里能点的词都查得到；没碰出过的战斗行不露效果。
    #[test]
    fn every_tag_and_row_has_a_card_and_links_resolve() {
        let e = started();
        let g = glossary(&e.state);
        for t in Tag::all() {
            let x = g.get(&format!("tag.{}", t.id())).expect("tag card");
            assert!(!x.name.is_empty() && !x.text.is_empty(), "{}", x.id);
        }
        for r in &content().reactions {
            if r.dormant {
                continue;
            }
            let x = g.get(&format!("reaction.{}", r.id)).expect("row card");
            let row = x.row.as_ref().unwrap();
            if !row.known {
                assert!(row.effects.is_empty() && row.rumor.is_some(), "{}", r.id);
            } else {
                assert!(!row.effects.is_empty(), "{}", r.id);
            }
        }
        for x in &g.terms {
            for s in &x.see {
                assert!(g.get(s).is_some(), "{} -> {s}", x.id);
            }
            for gr in &x.groups {
                for row in &gr.rows {
                    assert!(g.get(&row.term).is_some(), "{}", row.term);
                }
            }
            assert!(!x.name.is_empty(), "{}", x.id);
        }
        // A state tag's card lists the battle rows it meets in; an origin tag's, the city ones.
        let state = g
            .get(&format!("tag.{}", Tag::states().next().unwrap().id()))
            .unwrap();
        assert!(state.groups.iter().all(|x| x.at == Occasion::Target));
        let origin = g
            .get(&format!("tag.{}", Tag::origins().next().unwrap().id()))
            .unwrap();
        assert!(origin.groups.iter().all(|x| x.at != Occasion::Target));
        assert!(!origin.groups.is_empty());
    }

    /// 城市里的行的数是表里现在的数。
    #[test]
    fn city_rows_quote_the_table() {
        let e = started();
        let g = glossary(&e.state);
        for r in content().rows(Occasion::Adjacent).filter(|r| !r.dormant) {
            let ReactionRow::Adjacent(x) = &r.row else {
                continue;
            };
            let row = g
                .get(&format!("reaction.{}", r.id))
                .unwrap()
                .row
                .clone()
                .unwrap();
            for (o, text) in x.then.iter().zip(&row.effects) {
                if let Outcome::Modify(Modifier::Output { bp }) = o {
                    assert!(text.contains(&signed_pct(*bp as i64)), "{text}");
                }
            }
        }
    }
}
