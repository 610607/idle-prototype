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

use crate::kernel::geom::Cell;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::data::condition::Qty;
use crate::data::refs::{Open, RefKind};
use crate::data::sentence::{Modifier, Of, Outcome, Per, Rel, Sentence};
use crate::data::{
    balance, content, Meet, Occasion, ReactionDef, ReactionRow, SameTag, Tag, TagFamily, TakenMode,
};
use crate::mech::state::GameState;
use crate::t;

/// 一张词条卡。每种能被引用的东西（`data::refs::RefKind`）按“种类 + 编号”都查得到一张
/// （docs/ref-contract.md）；点开不是卡片的（队员、小队、街区、格子）也有一张，写明打开方式。
#[derive(Serialize, Clone, Debug)]
pub struct Term {
    /// 词条 id：`<种类>.<编号>`（`RefKind::term`）。
    pub id: String,
    pub kind: RefKind,
    /// 点了以后做什么：卡片、跳到面板、镜头飞到格子。
    pub open: Open,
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
    /// 反应的卡：眼下这一局谁带着它要的标签（`client::links`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<crate::client::links::Links>,
}

/// 没碰出过的战斗行的真名和效果：只给网页在回放到它的那一刻揭晓用（引擎要等这一趟回来结算
/// 才记进图鉴）。文字版没有回放，不读它。
#[derive(Serialize, Clone, Debug)]
pub struct Reveal {
    pub name: String,
    pub effects: Vec<String>,
    pub line: String,
}

/// 一个场合下的几行。“战斗里”分两组：基本表（本来就有的），和研究加的（第二段反应，
/// `research` 为真，名字是“战斗里 · 研究加的”）。
#[derive(Serialize, Clone, Debug)]
pub struct RowGroup {
    pub at: Occasion,
    /// 场合的名字（“战斗里”“同格”……）。
    pub name: String,
    /// 研究加的行（第二段反应）。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub research: bool,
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
    /// 没碰出过时：真名和效果（见 [`Reveal`]）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reveal: Option<Reveal>,
    /// 研究加的行（第二段反应）：打开它的条令的词条 id（`doctrine.<id>`）和名字，持有没有。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<RowBy>,
    /// 基本表的行打出后留下的反应牌（标签 id，和行同名）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    /// 这一局碰出过几次：战斗里的行是这一局打出的次数，路过、守城的行是生效的次数；同格、
    /// 相邻、叠到门槛的行是眼下有几处正在生效（收束前的整张反应表读它）。
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub hits: u32,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

thread_local! {
    /// 城市里的行眼下有几处在生效，按局面的版本号算一次（每张标签卡都列一遍行，不重算）。
    static CITY_HITS: std::cell::RefCell<Option<((u64, i64), BTreeMap<String, u32>)>> =
        const { std::cell::RefCell::new(None) };
}

/// 城市里的行（同格、相邻、叠到门槛、本街区）眼下有几处在生效：相邻的一对算一处，叠到门槛、
/// 本街区的一个街区算一处。
fn city_hits(state: &GameState) -> BTreeMap<String, u32> {
    let key = (state.revision, state.time);
    if let Some(m) = CITY_HITS.with(|c| {
        c.borrow()
            .as_ref()
            .filter(|(k, _)| *k == key)
            .map(|(_, m)| m.clone())
    }) {
        return m;
    }
    use crate::mech::reactions::With;
    let cy = &state.cycle;
    let mut m: BTreeMap<String, u32> = BTreeMap::new();
    let mut districts: BTreeSet<(String, u16)> = BTreeSet::new();
    if cy.phase == crate::mech::state::Phase::Active {
        for (i, _) in cy.tiles() {
            let i = i as Cell;
            if !cy.is_owned(i) {
                continue;
            }
            for (r, with) in crate::mech::reactions::in_force(cy, i) {
                let one = match with {
                    With::Near { gets: false, .. } => false,
                    With::District { district, .. } => districts.insert((r.id.clone(), district)),
                    _ => true,
                };
                if one {
                    *m.entry(r.id.clone()).or_insert(0) += 1;
                }
            }
        }
    }
    if cy.phase == crate::mech::state::Phase::Active {
        for d in cy.districts() {
            for r in crate::mech::reactions::district_rows(cy, d.id) {
                *m.entry(r.id.clone()).or_insert(0) += 1;
            }
        }
    }
    CITY_HITS.with(|c| *c.borrow_mut() = Some((key, m.clone())));
    m
}

fn hits_of(state: &GameState, r: &ReactionDef) -> u32 {
    let cy = &state.cycle;
    match r.row.occasion() {
        Occasion::Target => cy.reactions.get(&r.id).copied().unwrap_or(0),
        Occasion::Pass | Occasion::Defend => cy.rows_hit.get(&r.id).copied().unwrap_or(0),
        Occasion::Tile | Occasion::Adjacent | Occasion::Stacked | Occasion::District => {
            city_hits(state).get(&r.id).copied().unwrap_or(0)
        }
        // 小地图上的事记在小地图的聊天里，不计数。
        Occasion::Met => 0,
    }
}

/// “挨着”的一行做什么，一步一句。
fn met_effects(m: &crate::data::skirmish::MetRow) -> Vec<String> {
    use crate::data::skirmish::{MetStep, MetWho};
    let who = |w: &MetWho| match w {
        MetWho::A => m.meet[0].said(),
        MetWho::B => m.meet[1].said(),
    };
    let names = |tags: &[Tag]| {
        tags.iter()
            .map(|t| t.said())
            .collect::<Vec<_>>()
            .join(&t!("glossary.sep"))
    };
    m.then
        .iter()
        .map(|s| match s {
            MetStep::Gain { who: w, tags } => {
                t!("glossary.do.met_gain", who = who(w), tags = names(tags))
            }
            MetStep::Lose { who: w, tags } => {
                t!("glossary.do.met_lose", who = who(w), tags = names(tags))
            }
            MetStep::Leave { who: w } => t!("glossary.do.met_leave", who = who(w)),
        })
        .collect()
}

/// 研究加的行由哪条条令打开。
#[derive(Serialize, Clone, Debug)]
pub struct RowBy {
    pub doctrine: String,
    pub name: String,
    pub held: bool,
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
    /// 揭开了的格子各自带的标签、正在生效的反应、还能参与的反应（地块详情）。
    pub tiles: Vec<crate::client::links::TileInfo>,
    /// 引用契约补上的种类（docs/ref-contract.md）：资源、学说、敌人、装备、特质、技能……，和
    /// 局面里的东西（队员、候选人、小队、街区、格子）指路的卡。网页按老种类表读 `terms`，迁到
    /// 引用契约之前先分开放；按 id 查（`get`、`lookup`）两边都查。
    pub more: Vec<Term>,
}

impl Glossary {
    /// 全部词条：`terms` 和 `more`。
    pub fn all(&self) -> impl Iterator<Item = &Term> + Clone {
        self.terms.iter().chain(&self.more)
    }

    pub fn get(&self, id: &str) -> Option<&Term> {
        self.all().find(|x| x.id == id)
    }

    /// 按“种类 + 编号”找（引用 `client::refs::Ref` 指的那一张）。
    pub fn lookup(&self, kind: RefKind, id: &str) -> Option<&Term> {
        self.get(&kind.term(id))
    }

    /// 叫这个名字的全部词条（跨种类重名时不止一张）。
    pub fn named(&self, name: &str) -> Vec<&Term> {
        self.all().filter(|x| x.name == name).collect()
    }

    /// 按 id、去掉前缀的 id 或名字找（有歧义时取第一张；要准的用 [`Glossary::lookup`]）。
    pub fn find(&self, q: &str) -> Option<&Term> {
        self.get(q).or_else(|| {
            self.all()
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

pub(crate) fn at_id(at: Occasion) -> &'static str {
    match at {
        Occasion::Target => "target",
        Occasion::Tile => "tile",
        Occasion::Adjacent => "adjacent",
        Occasion::Stacked => "stacked",
        Occasion::Pass => "pass",
        Occasion::Defend => "defend",
        Occasion::District => "district",
        Occasion::Met => "met",
    }
}

use crate::client::refs::at_icon;

/// 用语的图标（不是用语时为 `None`）。
pub(crate) fn word_icon(id: &str) -> Option<&'static str> {
    WORDS.iter().find(|(w, _)| *w == id).map(|(_, i)| *i)
}

pub(crate) fn family_id(f: TagFamily) -> &'static str {
    match f {
        TagFamily::State => "state",
        TagFamily::Reaction => "reaction",
        TagFamily::Origin => "origin",
        TagFamily::Group => "group",
    }
}

pub fn at_name(at: Occasion) -> String {
    t!(&format!("glossary.at.{}.name", at_id(at)))
}

/// 万分比写成百分数（去掉多余的零）。
pub(crate) fn pct(bp: i64) -> String {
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
        .map(|t| t.said())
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
        Of::Def => "glossary.of.def",
        Of::Atk => "glossary.of.atk",
        Of::Event => "glossary.of.event",
    })
}

/// 一步动词写成一句（带现在的数）。认不出的写动词名。`owner` 是城市里得到产出加成的那座
/// 建筑带的标签（相邻、叠到门槛的行要说清是哪一座）。
fn step_of(o: &Outcome, owner: Option<Tag>) -> String {
    match o {
        Outcome::Set {
            q: Qty::Shield,
            bp,
            of: Some(of),
            ..
        } => t!(
            "glossary.do.set_shield",
            pct = pct(*bp as i64),
            of = of_text(*of)
        ),
        Outcome::Add {
            q: Qty::Shield,
            bp,
            of: Some(of),
            ..
        } => t!(
            "glossary.do.add_shield",
            pct = pct(*bp as i64),
            of = of_text(*of)
        ),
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
            tag = tag.said()
        ),
        Outcome::Add {
            q: Qty::Def,
            bp,
            to,
            ..
        } => t!(
            "glossary.do.add_def",
            to = rel(*to),
            pct = signed_pct(*bp as i64)
        ),
        Outcome::Interrupt {} => t!("glossary.do.interrupt"),
        Outcome::Echo {} => t!("glossary.do.echo"),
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
        Outcome::Convert { to, n } => t!("glossary.do.convert", tag = to.said(), n = n),
        Outcome::ExtraAction {} => t!("glossary.do.extra_action"),
        Outcome::Spread { tag } => t!("glossary.do.spread", tag = tag.said()),
        Outcome::Amplify { n } => t!("glossary.do.amplify", n = n),
        Outcome::Modify(Modifier::Output { bp, res: Some(res) }) => t!(
            "glossary.do.output_res",
            res = res.name(),
            pct = signed_pct(*bp as i64)
        ),
        Outcome::Modify(Modifier::Output { bp, res: None }) => match owner {
            Some(tag) => t!(
                "glossary.do.output_of",
                tag = tag.said(),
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
        Outcome::Modify(Modifier::Talent { bp }) => {
            t!("glossary.do.talent", pct = signed_pct(*bp as i64))
        }
        Outcome::Switch(crate::data::sentence::Switch::Cohabit) => t!("glossary.do.cohabit"),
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
    if let Some(n) = s.cost.per_target {
        v.push(t!("glossary.do.per_target", n = n));
    }
    v
}

/// 敌人带进战斗的规则（族的、自己独有的），一条写成一句：什么时候、对自己做什么（带现在的
/// 数）。预演、敌格、词条卡都读它。
/// `kin`: which rules to tell — the kin's (`Some(true)`), its own (`Some(false)`) or both.
pub fn enemy_rules(e: &crate::data::EnemyDef, kin: Option<bool>) -> Vec<String> {
    use crate::data::sentence::When;
    e.rules()
        .filter(|(k, _)| kin.is_none_or(|want| *k == want))
        .map(|(_, s)| {
            let when = match s.when {
                When::Enter => "enter",
                When::RoundStart => "round_start",
                When::ShieldBroken => "shield_broken",
                _ => "other",
            };
            let steps: Vec<String> = s
                .then
                .iter()
                .map(|o| match o {
                    Outcome::Set { tags, n: 0, .. } if !tags.is_empty() => {
                        t!("glossary.do.clear_own", tags = tag_names(tags))
                    }
                    o => step(o),
                })
                .collect();
            t!(
                &format!("glossary.rule.{when}"),
                list = steps.join(&t!("glossary.sep_clause"))
            )
        })
        .collect()
}

/// 战斗行在“什么碰什么”之外还要的条件，接在后面（现在只有目标的生命，比如点杀的“生命低于
/// 三成”）；数从内容里读，文字里不写。
fn extra_when(s: &Sentence) -> String {
    use crate::data::condition::{Cmp, Condition, Whom};
    let mut out = String::new();
    for c in &s.conds {
        let crate::data::sentence::Check::General(g) = c else {
            continue;
        };
        for x in g.walk() {
            let Condition::Read(r) = x else { continue };
            if let Some(w) = position_when(r) {
                out += &w;
                continue;
            }
            if r.q != Qty::HpPct || r.of != Some(Whom::Target) {
                continue;
            }
            let key = match r.cmp {
                Cmp::Below => "glossary.when.target_hp_below",
                Cmp::AtMost => "glossary.when.target_hp_at_most",
                Cmp::AtLeast => "glossary.when.target_hp_at_least",
                Cmp::Above => "glossary.when.target_hp_above",
            };
            out += &t!(key, pct = r.n);
        }
    }
    out
}

/// 和站位有关的条件（读排、读列，或者读同列的、相邻的人），没有就是 `None`。数从内容里读。
fn position_when(r: &crate::data::condition::Reading) -> Option<String> {
    use crate::data::condition::Whom;
    use crate::mech::query::LINEUP;
    let who = |w: Option<Whom>| {
        t!(match w {
            Some(Whom::Target) => "glossary.who.target",
            Some(Whom::Allies) => "glossary.who.allies",
            Some(Whom::Foes) => "glossary.who.foes",
            Some(Whom::SameColumn) => "glossary.who.same_column",
            Some(Whom::Adjacent) => "glossary.who.adjacent",
            _ => "glossary.who.self",
        })
    };
    let near = matches!(r.of, Some(Whom::SameColumn | Whom::Adjacent));
    Some(match r.q {
        Qty::Row => match (r.cmp.test(0, r.n), r.cmp.test(1, r.n)) {
            (true, false) => t!("glossary.when.front", who = who(r.of)),
            (false, true) => t!("glossary.when.back", who = who(r.of)),
            _ => return None,
        },
        Qty::Column => {
            let cols: Vec<String> = (0..LINEUP.h)
                .filter(|c| r.cmp.test(*c, r.n))
                .map(|c| (c + 1).to_string())
                .collect();
            t!(
                "glossary.when.column",
                who = who(r.of),
                list = cols.join(&t!("glossary.sep"))
            )
        }
        Qty::Stacks if near => t!(
            "glossary.when.near_tag",
            who = who(r.of),
            tag = r.tag.map(|t| t.said()).unwrap_or_default()
        ),
        Qty::HpPct if near && matches!(r.cmp, crate::data::condition::Cmp::Below) => {
            t!("glossary.when.near_hp_below", who = who(r.of), pct = r.n)
        }
        _ if near => t!("glossary.when.near", who = who(r.of)),
        _ => return None,
    })
}

/// 一行反应：哪两样怎么碰上、出什么，带见没见过。
pub fn row_view(state: &GameState, r: &ReactionDef) -> RowView {
    let at = r.row.occasion();
    let (kind, tags, when, effects): (&'static str, Vec<Tag>, String, Vec<String>) = match &r.row {
        ReactionRow::Target(s) => match r.pair() {
            Some((a, b)) => (
                "meet",
                vec![a, b],
                t!("glossary.when.target", a = a.said(), b = b.said()) + &extra_when(s),
                effects_of(s),
            ),
            // 第二段反应：读反应牌。
            None => {
                let cards = r.card_reads();
                let when = if cards.len() == Tag::cards().len() {
                    t!("glossary.when.any_card")
                } else {
                    t!("glossary.when.card", card = card_names(state, &cards))
                };
                ("meet", cards, when + &extra_when(s), effects_of(s))
            }
        },
        ReactionRow::Tile(x) | ReactionRow::Adjacent(x) => {
            let tile = at == Occasion::Tile;
            let (tags, when) = match &x.meet {
                &Meet::Pair(a, b) => (
                    vec![a, b],
                    t!(
                        if tile {
                            "glossary.when.tile_pair"
                        } else {
                            "glossary.when.adjacent_pair"
                        },
                        a = a.said(),
                        b = b.said()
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
                Meet::Cat(m) => (
                    vec![m.tag],
                    t!(
                        "glossary.when.adjacent_cat",
                        a = t!(&format!("cat.{}.name", m.cat)),
                        b = m.tag.said()
                    ),
                ),
            };
            let when = if x.was_this {
                when + &t!("glossary.when.was_this")
            } else {
                when
            };
            let when = if x.by_level {
                when + &t!("glossary.when.by_level")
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
        ReactionRow::District(p) => {
            let when = t!("glossary.when.district", tag = given_name(&p.tag));
            let when = if p.by_level {
                when + &t!("glossary.when.by_level")
            } else {
                when
            };
            (
                "meet",
                Tag::named(&p.tag).into_iter().collect(),
                when,
                p.then
                    .iter()
                    .map(|o| match (o, &p.on) {
                        (Outcome::Modify(Modifier::Output { bp, res: None }), Some(f)) => t!(
                            "glossary.do.output_on",
                            facility = crate::data::content()
                                .facility(f)
                                .map(|x| RefKind::Facility.mark(f, &x.name))
                                .unwrap_or_default(),
                            pct = signed_pct(*bp as i64)
                        ),
                        _ => step_of(o, None),
                    })
                    .collect(),
            )
        }
        ReactionRow::Stacked(p) => (
            "stack",
            vec![p.tag],
            t!("glossary.when.stacked", tag = p.tag.said(), n = p.reach),
            p.then.iter().map(|o| step_of(o, Some(p.tag))).collect(),
        ),
        ReactionRow::Pass(p) => {
            let mut tags = vec![p.tag];
            tags.extend(p.give.map(|g| g.tag));
            (
                "give",
                tags,
                t!("glossary.when.pass", tag = p.tag.said()),
                pass_effects(p),
            )
        }
        ReactionRow::Defend(p) => {
            let mut tags: Vec<Tag> = p.tag.into_iter().collect();
            tags.extend(p.give.map(|g| g.tag));
            let when = match (p.tag, p.mark.as_deref()) {
                (Some(tag), _) => t!("glossary.when.defend", tag = tag.said()),
                (None, Some(m)) => t!(
                    "glossary.when.defend_mark",
                    mark = crate::data::content()
                        .plot_mark(m)
                        .map_or_else(|| m.to_string(), |d| d.name.clone())
                ),
                (None, None) => String::new(),
            };
            ("give", tags, when, defend_effects(p))
        }
        ReactionRow::Met(m) => {
            let [a, b] = m.meet;
            let mut tags = vec![a, b];
            tags.dedup();
            (
                "meet",
                tags,
                t!("glossary.when.met", a = a.said(), b = b.said()),
                met_effects(m),
            )
        }
    };
    let known = at != Occasion::Target || state.org.codex.get(&r.id).copied().unwrap_or(0) > 0;
    let name = if known {
        r.name.clone()
    } else {
        t!("view.codex.unseen")
    };
    let known_line = t!(
        "glossary.row.known",
        name = r.name,
        when = when,
        effects = effects.join(&t!("glossary.sep"))
    );
    // 研究加的行：写明是哪条条令加的。
    let by = r
        .opener()
        .map(|d| t!("glossary.row.by", name = d.name))
        .unwrap_or_default();
    let known_line = known_line + &by;
    let (line, reveal) = if known {
        (known_line, None)
    } else {
        (
            t!("glossary.row.rumor", when = when, text = r.hint) + &by,
            Some(Reveal {
                name: r.name.clone(),
                effects: effects.clone(),
                line: known_line,
            }),
        )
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
        reveal,
        by: r.opener().map(|d| RowBy {
            doctrine: format!("doctrine.{}", d.id),
            name: d.name.clone(),
            held: state.cycle.holds_doctrine(&d.id),
        }),
        card: (!r.dormant)
            .then(|| Tag::card_of(&r.id))
            .flatten()
            .map(|t| t.id().to_string()),
        hits: hits_of(state, r),
    }
}

/// 反应牌的名字：见过那条反应的写名字，没见过的写“？？？”（牌和反应同名，不能先露出来）。
fn card_name(state: &GameState, t: Tag) -> String {
    if state.org.codex.get(t.id()).copied().unwrap_or(0) > 0 {
        t.name()
    } else {
        t!("view.codex.unseen")
    }
}

fn card_names(state: &GameState, cards: &[Tag]) -> String {
    cards
        .iter()
        .map(|t| card_name(state, *t))
        .collect::<Vec<_>>()
        .join(&t!("glossary.sep"))
}

/// 路过的行出什么：给的标签（给谁）、当场得到的。
pub fn pass_effects(p: &crate::data::PassRow) -> Vec<String> {
    use crate::data::sentence::Switch;
    use crate::data::GiftTo;
    let mut v = Vec::new();
    if let Some(g) = &p.give {
        v.push(match g.to {
            GiftTo::Squad => t!("glossary.do.give_squad", n = g.n, tag = g.tag.said()),
            GiftTo::Foe => t!("glossary.do.give_foe", n = g.n, tag = g.tag.said()),
        });
    }
    for o in &p.then {
        match o {
            Outcome::Heal { .. } => {
                v.push(step(o));
                v.push(t!("glossary.do.stand_up"));
            }
            Outcome::Switch(Switch::Bank) => v.push(t!("glossary.do.bank")),
            o => v.push(step(o)),
        }
    }
    v
}

/// 守城的行出什么：开场给的标签（给哪一边）、每打完一波替守军做的、守住时多拿的。
pub fn defend_effects(p: &crate::data::DefendRow) -> Vec<String> {
    use crate::data::sentence::Switch;
    use crate::data::DefendTo;
    let mut v = Vec::new();
    if let Some(g) = &p.give {
        v.push(match g.to {
            DefendTo::Defenders => {
                t!("glossary.do.defend_defenders", n = g.n, tag = g.tag.said())
            }
            DefendTo::Foes => t!("glossary.do.defend_foes", n = g.n, tag = g.tag.said()),
        });
    }
    let mut between = Vec::new();
    for o in &p.then {
        match o {
            Outcome::Heal { bp, of, .. } => between.push(t!(
                "glossary.do.defend_heal",
                pct = pct(*bp as i64),
                of = of_text(*of)
            )),
            Outcome::Set { tags, n: 0, .. } => {
                between.push(t!("glossary.do.defend_clear", tags = tag_names(tags)))
            }
            Outcome::Switch(Switch::Spoils) => v.push(t!("glossary.do.spoils")),
            Outcome::Modify(crate::data::sentence::Modifier::Surge { bp }) => {
                v.push(t!("glossary.do.surge", pct = signed_pct(*bp as i64)))
            }
            o => v.push(step(o)),
        }
    }
    if !between.is_empty() {
        v.push(t!(
            "glossary.do.between_waves",
            list = between.join(&t!("glossary.sep_clause"))
        ));
    }
    v
}

/// 给全街区的名字怎么念：和某个标签同名就是那个标签，否则是类别标签的名字。
pub(crate) fn given_name(name: &str) -> String {
    match Tag::named(name) {
        Some(t) => t.said(),
        None => t!(&format!("cat.{name}.name")),
    }
}

/// 这一行和这个标签有没有关系：点了它，或者是“两边同一个标签”而它是归属类（城市里的行）。
pub(crate) fn mentions(r: &ReactionDef, tag: Tag) -> bool {
    match &r.row {
        ReactionRow::Target(_) => {
            r.pair().is_some_and(|(a, b)| a == tag || b == tag)
                || r.card_reads().contains(&tag)
                || (!r.dormant && Tag::card_of(&r.id) == Some(tag))
        }
        ReactionRow::Tile(x) | ReactionRow::Adjacent(x) => match &x.meet {
            &Meet::Pair(a, b) => a == tag || b == tag,
            Meet::Any(SameTag::Same) => !tag.is_state(),
            Meet::Cat(m) => m.tag == tag,
        },
        ReactionRow::Stacked(p) => p.tag == tag,
        ReactionRow::District(p) => p.tag == tag.id(),
        ReactionRow::Pass(p) => {
            p.tag == tag
                || p.give.is_some_and(|g| g.tag == tag)
                || p.then
                    .iter()
                    .any(|o| matches!(o, Outcome::Set { tags, .. } if tags.contains(&tag)))
        }
        ReactionRow::Defend(p) => {
            p.tag == Some(tag)
                || p.give.is_some_and(|g| g.tag == tag)
                || p.then
                    .iter()
                    .any(|o| matches!(o, Outcome::Set { tags, .. } if tags.contains(&tag)))
        }
        ReactionRow::Met(m) => {
            use crate::data::skirmish::MetStep;
            m.meet.contains(&tag)
                || m.then.iter().any(|s| match s {
                    MetStep::Gain { tags, .. } | MetStep::Lose { tags, .. } => tags.contains(&tag),
                    MetStep::Leave { .. } => false,
                })
        }
    }
}

/// 这一局在用的行，按场合分组，只要 `keep` 留下的。“战斗里”的基本表和研究加的分成两组。
fn groups(state: &GameState, keep: impl Fn(&ReactionDef) -> bool) -> Vec<RowGroup> {
    Occasion::ALL
        .iter()
        .flat_map(|&at| [(at, false), (at, true)])
        .filter_map(|(at, research)| {
            let rows: Vec<RowView> = crate::mech::reactions::rows(&state.cycle, at)
                .filter(|r| r.by_research() == research && keep(r))
                .map(|r| row_view(state, r))
                .collect();
            (!rows.is_empty()).then(|| RowGroup {
                at,
                name: if research {
                    t!("glossary.at.target.research", at = at_name(at))
                } else {
                    at_name(at)
                },
                research,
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
    if d.lingers() {
        v.push(t!("glossary.tag.lingers"));
    } else if d.lasts == Some(crate::data::Lasts::Trip) {
        v.push(t!("glossary.tag.trip"));
    }
    v
}

fn tag_term(state: &GameState, tag: Tag) -> Term {
    let d = tag.def();
    let family = tag.family();
    let mut see = vec![format!("family.{}", family_id(family))];
    // 反应牌：名字跟着它的反应，没碰出过之前不露；卡上能点到它的反应。
    let name = if tag.is_card() {
        see.push(format!("reaction.{}", tag.id()));
        card_name(state, tag)
    } else {
        d.name.clone()
    };
    Term {
        id: format!("tag.{}", tag.id()),
        kind: RefKind::Tag,
        open: RefKind::Tag.open(),
        name,
        icon: d.icon.clone(),
        text: d.desc.clone(),
        family: Some(family),
        lines: match family {
            TagFamily::State => own_lines(tag),
            TagFamily::Reaction => card_lines(state, tag),
            TagFamily::Origin | TagFamily::Group => vec![],
        },
        groups: groups(state, |r| mentions(r, tag)),
        row: None,
        see,
        links: None,
    }
}

/// 反应牌的几行：留多久（持有「余波」一类开关时多留一回合）。
fn card_lines(state: &GameState, _tag: Tag) -> Vec<String> {
    let mut v = vec![t!("glossary.tag.round")];
    let longer: Vec<String> = state
        .cycle
        .doctrines()
        .filter_map(|id| content().doctrine(id))
        .filter(|d| {
            given(&d.id).any(|s| {
                s.does(|o| *o == Outcome::Switch(crate::data::sentence::Switch::Afterglow))
            })
        })
        .map(|d| d.name.clone())
        .collect();
    if !longer.is_empty() {
        v.push(t!(
            "glossary.tag.round_longer",
            by = longer.join(&t!("glossary.sep"))
        ));
    }
    v
}

fn reaction_term(state: &GameState, k: &crate::client::links::Known, r: &ReactionDef) -> Term {
    let row = row_view(state, r);
    let mut see: Vec<String> = row.tags.iter().map(|t| format!("tag.{t}")).collect();
    see.dedup();
    see.push(format!("at.{}", at_id(row.at)));
    Term {
        id: row.term.clone(),
        kind: RefKind::Reaction,
        open: RefKind::Reaction.open(),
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
        links: Some(crate::client::links::links(state, k, r)),
    }
}

fn occasion_term(state: &GameState, at: Occasion) -> Term {
    let id = at_id(at);
    Term {
        id: format!("at.{id}"),
        kind: RefKind::At,
        open: RefKind::At.open(),
        name: at_name(at),
        icon: at_icon(at).to_string(),
        text: t!(
            &format!("glossary.at.{id}.text"),
            max = balance().defend_layers_max
        ),
        family: None,
        lines: vec![],
        groups: groups(state, |r| r.row.occasion() == at),
        row: None,
        see: vec![],
        links: None,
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
        kind: RefKind::Family,
        open: RefKind::Family.open(),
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
        links: None,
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
            let mut lines = vec![t!(
                "glossary.word.med_line.now",
                pct = m.below_pct,
                reserve = m.reserve
            )];
            let rest = state.cycle.pace().rest_bp;
            if rest > 0 {
                lines.push(t!("glossary.word.med_line.rest", pct = pct(rest)));
            }
            (t!("glossary.word.med_line.text"), lines, vec![])
        }
        _ => (String::new(), vec![], vec![]),
    };
    Term {
        id: format!("word.{id}"),
        kind: RefKind::Word,
        open: RefKind::Word.open(),
        name: t!(&format!("glossary.word.{id}.name")),
        icon: icon.to_string(),
        text,
        family: None,
        lines,
        groups: vec![],
        row: None,
        see: see.into_iter().map(str::to_string).collect(),
        links: None,
    }
}

/// 全部词条：标签（状态类在前）、反应（这一局在用的行，表里的先后）、场合、族、用语。
pub fn glossary(state: &GameState) -> Glossary {
    let known = crate::client::links::Known::of(state);
    let mut terms: Vec<Term> = Tag::all().map(|t| tag_term(state, t)).collect();
    for at in Occasion::ALL {
        terms.extend(
            crate::mech::reactions::rows(&state.cycle, at).map(|r| reaction_term(state, &known, r)),
        );
    }
    terms.extend(Occasion::ALL.iter().map(|&at| occasion_term(state, at)));
    terms.extend([TagFamily::State, TagFamily::Reaction, TagFamily::Origin].map(family_term));
    terms.extend(WORDS.iter().map(|(id, icon)| word_term(state, id, icon)));
    terms.extend(known.facilities().map(facility_term));
    terms.extend(content().kins.iter().map(kin_term));
    let have: BTreeSet<String> = terms.iter().map(|x| x.id.clone()).collect();
    let more: Vec<Term> = more_terms(state)
        .into_iter()
        .filter(|x| !have.contains(&x.id))
        .collect();
    let supplied: BTreeSet<Tag> = crate::mech::routine::supplied(state);
    let c = content();
    let mut carries = BTreeMap::new();
    for d in &c.doctrines {
        let (writes, mut reads) = carries_reads(given(&d.id));
        // 打开第二段反应的条令读那一行读的反应牌。
        for s in given(&d.id) {
            for o in &s.then {
                if let Outcome::Switch(crate::data::sentence::Switch::OpenRow { row }) = o {
                    reads.extend(row.def().card_reads());
                }
            }
        }
        reads.sort();
        reads.dedup();
        carries.insert(format!("doctrine.{}", d.id), CarryRead { writes, reads });
    }
    for f in &c.facilities {
        let (writes, reads) = facility_tags(f);
        carries.insert(format!("facility.{}", f.id), CarryRead { writes, reads });
    }
    Glossary {
        terms,
        more,
        supplied: supplied.into_iter().collect(),
        carries,
        tiles: crate::client::links::tiles(state, &known),
    }
}

/// 一张只有名字、说明和几行的卡（内容里的东西），或一张指路的卡（局面里的东西）。
fn plain_term(kind: RefKind, id: &str, name: String, icon: String, text: String) -> Term {
    Term {
        id: kind.term(id),
        kind,
        open: kind.open(),
        name,
        icon,
        text,
        family: None,
        lines: vec![],
        groups: vec![],
        row: None,
        see: vec![],
        links: None,
    }
}

fn tag_terms(tags: &[Tag]) -> Vec<String> {
    tags.iter().map(|t| RefKind::Tag.term(t.id())).collect()
}

/// 资源的卡：是什么、从哪来、用在哪（从内容和数值表读，不认资源 id）。
fn res_term(r: crate::data::Res) -> Term {
    use crate::data::ResRole;
    let c = content();
    let b = balance();
    let sep = t!("glossary.sep");
    let mut lines = Vec::new();
    let mut see = Vec::new();
    let names = |fs: Vec<&crate::data::FacilityDef>, see: &mut Vec<String>| -> String {
        see.extend(fs.iter().map(|f| RefKind::Facility.term(&f.id)));
        fs.iter()
            .map(|f| f.name.clone())
            .collect::<Vec<_>>()
            .join(&sep)
    };
    let makes: Vec<&crate::data::FacilityDef> = c
        .facilities
        .iter()
        .filter(|f| f.output.get(r.id()).is_some_and(|n| *n > 0))
        .collect();
    if !makes.is_empty() {
        lines.push(t!(
            "glossary.res.from_facilities",
            list = names(makes, &mut see)
        ));
    }
    if r.is(ResRole::Rift) {
        lines.push(t!("glossary.res.from_rift"));
    }
    if b.loot_city[r] > 0 || b.loot_rift[r] > 0 {
        lines.push(t!("glossary.res.from_loot"));
    }
    for (role, key) in [
        (ResRole::Currency, "glossary.res.use_hire"),
        (ResRole::Research, "glossary.res.use_research"),
        (ResRole::Healing, "glossary.res.use_heal"),
    ] {
        if r.is(role) {
            lines.push(t!(key));
        }
    }
    let builds: Vec<&crate::data::FacilityDef> =
        c.facilities.iter().filter(|f| f.cost[r] > 0).collect();
    if !builds.is_empty() {
        lines.push(t!("glossary.res.use_build", list = names(builds, &mut see)));
    }
    let crafts: Vec<String> = c
        .facilities
        .iter()
        .flat_map(|f| &f.crafts)
        .filter(|x| x.cost[r] > 0)
        .filter_map(|x| c.equip(&x.item))
        .map(|e| {
            see.push(RefKind::Equip.term(&e.id));
            e.name.clone()
        })
        .collect();
    if !crafts.is_empty() {
        lines.push(t!("glossary.res.use_craft", list = crafts.join(&sep)));
    }
    see.sort();
    see.dedup();
    Term {
        lines,
        see,
        ..plain_term(
            RefKind::Res,
            r.id(),
            r.name(),
            r.def().icon.clone(),
            t!(&format!("glossary.res.{}.text", r.id())),
        )
    }
}

/// 视图和句子会引用到的其余种类：内容里的东西给一张说明卡，局面里的东西（队员、候选人、小队、
/// 街区、格子）给一张指路的卡（`open` 是面板或镜头）。
fn more_terms(state: &GameState) -> Vec<Term> {
    let c = content();
    let cy = &state.cycle;
    let mut v: Vec<Term> = Vec::new();
    // 这一局没开的建筑也给一张（视图里的旧址、库房会指到它）。
    v.extend(c.facilities.iter().map(facility_term));
    for e in c.enemies.values() {
        let kin = e.kin.as_deref().and_then(|k| c.kin(k));
        let mut t = plain_term(
            RefKind::Enemy,
            &e.id,
            e.name.clone(),
            e.icon.clone(),
            kin.map(|k| t!("glossary.enemy.kin", kin = k.name))
                .unwrap_or_default(),
        );
        t.lines = enemy_rules(e, None);
        t.see = kin.map(|k| RefKind::Kin.term(&k.id)).into_iter().collect();
        t.see.extend(tag_terms(&e.writes()));
        v.push(t);
    }
    for d in &c.doctrines {
        let (w, r) = carries_reads(given(&d.id));
        let mut t = plain_term(
            RefKind::Doctrine,
            &d.id,
            d.name.clone(),
            d.icon.clone(),
            d.desc_said(),
        );
        t.see = tag_terms(&w);
        t.see.extend(tag_terms(&r));
        t.see.dedup();
        v.push(t);
    }
    v.extend(crate::data::Res::all().map(res_term));
    for e in &c.equipment {
        let mut t = plain_term(
            RefKind::Equip,
            &e.id,
            e.name.clone(),
            e.icon.clone(),
            e.desc.clone(),
        );
        let (w, r) = carries_reads(given(&e.id));
        t.see = tag_terms(&w);
        t.see.extend(tag_terms(&r));
        t.see.dedup();
        v.push(t);
    }
    for x in c.traits.values() {
        let mut t = plain_term(
            RefKind::Trait,
            &x.id,
            x.name.clone(),
            x.icon.clone(),
            x.desc.clone(),
        );
        t.see = tag_terms(&x.writes());
        t.see.extend(tag_terms(&x.reads()));
        t.see.dedup();
        v.push(t);
    }
    for x in c.skills.values() {
        let mut t = plain_term(
            RefKind::Skill,
            &x.id,
            x.name.clone(),
            x.icon.clone(),
            x.desc.clone(),
        );
        t.see = tag_terms(&x.writes());
        t.see.extend(tag_terms(&x.reads()));
        t.see.dedup();
        v.push(t);
    }
    for x in c.classes.values() {
        let skills: Vec<&crate::data::SkillDef> = c
            .def(&x.id)
            .into_iter()
            .flat_map(|d| d.skills())
            .filter_map(|s| c.skills.get(s))
            .collect();
        let mut t = plain_term(
            RefKind::Class,
            &x.id,
            x.name.clone(),
            x.icon.clone(),
            t!(
                "glossary.class.skills",
                list = skills
                    .iter()
                    .map(|s| s.name.clone())
                    .collect::<Vec<_>>()
                    .join(&t!("glossary.sep"))
            ),
        );
        t.see = skills.iter().map(|s| RefKind::Skill.term(&s.id)).collect();
        v.push(t);
    }
    for x in &c.professions {
        let class = c.classes.get(&x.class);
        let mut t = plain_term(
            RefKind::Profession,
            &x.id,
            x.name.clone(),
            x.icon.clone(),
            class
                .map(|k| t!("glossary.profession.class", class = k.name))
                .unwrap_or_default(),
        );
        t.see = class
            .map(|k| RefKind::Class.term(&k.id))
            .into_iter()
            .collect();
        v.push(t);
    }
    for x in &c.policies {
        v.push(plain_term(
            RefKind::Policy,
            &x.id,
            x.name.clone(),
            "policy".into(),
            x.desc.clone(),
        ));
    }
    for x in &c.specials {
        let icon = c
            .classes
            .get(&x.class)
            .map(|k| k.icon.clone())
            .unwrap_or_default();
        v.push(plain_term(
            RefKind::Special,
            &x.id,
            x.name.clone(),
            icon,
            x.hint.clone(),
        ));
    }
    for x in &c.rules {
        v.push(plain_term(
            RefKind::Rule,
            &x.id,
            x.name.clone(),
            x.icon.clone(),
            x.desc.clone(),
        ));
    }
    for x in &c.tasks {
        v.push(plain_term(
            RefKind::Task,
            &x.id,
            x.name.clone(),
            String::new(),
            x.desc.clone(),
        ));
    }
    for x in &c.armory {
        v.push(plain_term(
            RefKind::Armory,
            &x.id,
            x.name.clone(),
            x.icon.clone(),
            x.desc.clone(),
        ));
    }
    for x in &c.modifiers {
        v.push(plain_term(
            RefKind::Modifier,
            &x.id,
            x.name.clone(),
            String::new(),
            x.desc.clone(),
        ));
    }
    for x in &c.departments.departments {
        v.push(plain_term(
            RefKind::Department,
            &x.id,
            x.name.clone(),
            String::new(),
            x.desc.clone(),
        ));
    }
    for x in &c.missions {
        v.push(plain_term(
            RefKind::Mission,
            &x.id,
            x.name.clone(),
            "route".to_string(),
            x.desc.clone(),
        ));
    }
    for x in &c.unlocks.unlocks {
        v.push(plain_term(
            RefKind::Unlock,
            &x.id,
            x.name.clone(),
            String::new(),
            x.hint.clone(),
        ));
    }
    for x in &c.maps {
        v.push(plain_term(
            RefKind::Map,
            &x.id,
            t!(&format!("map.{}.name", x.id)),
            "map".into(),
            String::new(),
        ));
    }
    for x in &c.rift_kinds {
        v.push(plain_term(
            RefKind::Rift,
            &x.id,
            x.name.clone(),
            x.icon.clone(),
            t!("glossary.rift.resident", name = x.resident),
        ));
    }
    // 局面里的东西：指路的卡，名字、图标和打开方式和引用一样（`client::refs`）。
    let pointer = |kind: RefKind, id: String| -> Option<Term> {
        let r = crate::client::refs::resolve(state, kind, &id)?;
        Some(plain_term(
            kind,
            &id,
            r.name,
            r.icon,
            t!(&format!("glossary.open.{}", kind.id())),
        ))
    };
    let mut ids: Vec<(RefKind, String)> = Vec::new();
    ids.extend(cy.operatives().map(|o| (RefKind::Op, o.id.0.to_string())));
    // 出门做任务、放在一边的人也有名片（小地图上点队员看详情）。
    if let Some(e) = cy.errand.as_ref() {
        ids.extend(
            cy.aside(e.holds, &e.party)
                .0
                .into_iter()
                .map(|o| (RefKind::Op, o.id.0.to_string())),
        );
    }
    ids.extend(
        cy.candidates()
            .map(|x| (RefKind::Candidate, x.id.to_string())),
    );
    ids.extend(cy.squads().map(|x| (RefKind::Squad, x.id.to_string())));
    ids.extend(
        cy.districts()
            .map(|x| (RefKind::District, x.id.to_string())),
    );
    ids.extend((0..crate::data::board::tiles() as Cell).map(|i| (RefKind::Tile, i.to_string())));
    v.extend(ids.into_iter().filter_map(|(k, id)| pointer(k, id)));
    v
}

/// 敌人一族的卡（阶段 6“图鉴的第一层”）：惯用的标签，第一层的行为规则，这一族有哪些敌人。
fn kin_term(k: &crate::data::KinDef) -> Term {
    let c = content();
    let members: Vec<&crate::data::EnemyDef> = c
        .enemies
        .values()
        .filter(|e| e.kin.as_deref() == Some(k.id.as_str()))
        .collect();
    let mut lines = vec![t!("glossary.kin.uses", tags = tag_names(&k.uses))];
    if let Some(e) = members.iter().find(|e| !e.kin_effects.is_empty()) {
        lines.push(t!(
            "glossary.kin.layer",
            n = 1,
            list = enemy_rules(e, Some(true)).join(&t!("glossary.sep"))
        ));
    }
    lines.push(t!(
        "glossary.kin.members",
        list = members
            .iter()
            .map(|e| e.name.clone())
            .collect::<Vec<_>>()
            .join(&t!("glossary.sep_list"))
    ));
    Term {
        id: format!("kin.{}", k.id),
        kind: RefKind::Kin,
        open: RefKind::Kin.open(),
        name: k.name.clone(),
        icon: k.icon.clone(),
        text: k.desc.clone(),
        family: None,
        lines,
        groups: vec![],
        row: None,
        see: k.uses.iter().map(|t| format!("tag.{}", t.id())).collect(),
        links: None,
    }
}

/// 建筑的卡：名字、说明，带什么、读什么（卡里能接着点开的标签）。只给这一局开了的或者建成了的。
fn facility_term(f: &crate::data::FacilityDef) -> Term {
    let (w, r) = facility_tags(f);
    let mut see: Vec<String> = w
        .iter()
        .chain(&r)
        .map(|t| format!("tag.{}", t.id()))
        .collect();
    see.dedup();
    Term {
        id: format!("facility.{}", f.id),
        kind: RefKind::Facility,
        open: RefKind::Facility.open(),
        name: f.name.clone(),
        icon: f.icon.clone(),
        text: f.desc.clone(),
        family: None,
        lines: vec![],
        groups: vec![],
        row: None,
        see,
        links: None,
    }
}

/// 一组句式“带”（会挂上、给出）和“读”（条件里要求、会消耗、因它触发）的标签。
/// The passives a definition gives away (an item to its host, a doctrine to the squads), as the
/// definition table has them.
fn given(id: &str) -> impl Iterator<Item = &'static Sentence> {
    content()
        .def(id)
        .into_iter()
        .flat_map(|d| d.given_passives())
}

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

/// 一种建筑带的（它的归属类标签、守城句式和守城入场时给出去的、路过时给的）和读的（守城句式读的、相邻的行里它碰的
/// 那一边）。按内容里默认在用的行（不含地图才打开的）。
pub fn facility_tags(def: &crate::data::FacilityDef) -> (Vec<Tag>, Vec<Tag>) {
    let (mut w, mut r) = carries_reads(&def.defence);
    w.extend(def.tags.iter().copied());
    // 路过时给出去的状态标签。
    for row in content().rows(Occasion::Pass).filter(|x| !x.dormant) {
        if let ReactionRow::Pass(p) = &row.row {
            if def.tags.contains(&p.tag) {
                w.extend(p.give.map(|g| g.tag));
            }
        }
    }
    // 守城时给出去的状态标签：带着归属类标签入场的，和它往几格之内给的地块标签被读到的。
    let gives_mark = |m: &str| {
        content()
            .def(&def.id)
            .is_some_and(|d| d.gives_around(m).is_some())
    };
    for row in content().rows(Occasion::Defend).filter(|x| !x.dormant) {
        if let ReactionRow::Defend(p) = &row.row {
            if p.tag.is_some_and(|t| def.tags.contains(&t))
                || p.mark.as_deref().is_some_and(gives_mark)
            {
                w.extend(p.give.map(|g| g.tag));
            }
        }
    }
    for row in content().rows(Occasion::Adjacent).filter(|x| !x.dormant) {
        if let ReactionRow::Adjacent(x) = &row.row {
            if let Meet::Pair(a, b) = &x.meet {
                if def.tags.contains(a) {
                    r.push(*b);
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

    /// 站位的条件有字：排、列、同一列的、挨着站的（第 2c 步；正式内容还没有用到）。
    #[test]
    fn position_conditions_have_words() {
        let read = |json: &str| {
            let c: crate::data::condition::Condition = serde_json::from_str(json).unwrap();
            let crate::data::condition::Condition::Read(r) = c else {
                unreachable!()
            };
            position_when(&r).unwrap()
        };
        let me = t!("glossary.who.self");
        assert_eq!(
            read(r#"{"read":"row","of":"self","at_most":0}"#),
            t!("glossary.when.front", who = me.clone())
        );
        assert_eq!(
            read(r#"{"read":"column","of":"self","at_least":1}"#),
            t!(
                "glossary.when.column",
                who = me,
                list = ["2", "3"].join(&t!("glossary.sep"))
            )
        );
        assert_eq!(
            read(r#"{"read":"hp_pct","of":"same_column","below":50}"#),
            t!(
                "glossary.when.near_hp_below",
                who = t!("glossary.who.same_column"),
                pct = 50
            )
        );
        let shock = crate::data::Tag::named("shock").unwrap();
        assert_eq!(
            read(r#"{"read":"stacks","of":"adjacent","tag":"shock","at_least":1}"#),
            t!(
                "glossary.when.near_tag",
                who = t!("glossary.who.adjacent"),
                tag = shock.said()
            )
        );
    }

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
        for x in g.all() {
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
        // A state tag's card lists the battle rows it meets in, and the rows that give it
        // (passing, defending); an origin tag's, the city ones.
        let state = g
            .get(&format!("tag.{}", Tag::states().next().unwrap().id()))
            .unwrap();
        assert!(state.groups.iter().any(|x| x.at == Occasion::Target));
        assert!(state
            .groups
            .iter()
            .all(|x| matches!(x.at, Occasion::Target | Occasion::Pass | Occasion::Defend)));
        let origin = g
            .get(&format!("tag.{}", Tag::origins().next().unwrap().id()))
            .unwrap();
        assert!(origin.groups.iter().all(|x| x.at != Occasion::Target));
        assert!(!origin.groups.is_empty());
    }

    /// 没碰出过的战斗行带着真名（给网页回放时揭晓），文字版的词条、图鉴和 `info` 都不露它。
    #[test]
    fn unfound_rows_carry_the_name_only_for_the_replay() {
        let mut e = started();
        let g = glossary(&e.state);
        let hidden: Vec<&ReactionDef> =
            crate::mech::reactions::rows(&e.state.cycle, Occasion::Target)
                .filter(|r| e.state.org.codex.get(&r.id).copied().unwrap_or(0) == 0)
                .collect();
        assert!(!hidden.is_empty());
        for r in &hidden {
            let row = g
                .get(&format!("reaction.{}", r.id))
                .unwrap()
                .row
                .clone()
                .unwrap();
            assert!(!row.known);
            let rv = row.reveal.expect("reveal");
            assert_eq!(rv.name, r.name);
            assert!(!rv.effects.is_empty());
        }
        for x in &g.terms {
            if let Some(row) = &x.row {
                assert_eq!(row.known, row.reveal.is_none(), "{}", x.id);
            }
        }
        // The glossary part of `info` (the command list after it uses everyday words).
        let info = crate::client::textui::info(&mut e);
        let from = info.find(&t!("cli.info.glossary")).unwrap();
        let to = info.find(&t!("cli.info.commands")).unwrap_or(info.len());
        let text = info[from..to].to_string()
            + &crate::client::textui::term(&mut e, &t!("cli.term.codex_word"));
        let text = hidden.iter().fold(text, |s, r| {
            s + &crate::client::textui::term(&mut e, &format!("reaction.{}", r.id))
        });
        // A rumour may hint at the name by itself (锈穿); that is the content's own wording.
        let text = hidden.iter().fold(text, |s, r| s.replace(&r.hint, ""));
        for r in &hidden {
            assert!(!text.contains(&r.name), "{} leaks", r.id);
        }
    }

    /// 带生命条件的战斗行（点杀：〔锁定〕落下、目标生命低于几成），点开的卡上写明条件和数；数是
    /// 内容里的，没碰出过时也写（不露名字）。
    #[test]
    fn a_row_with_a_health_condition_says_it_with_the_number() {
        use crate::data::condition::{Condition, Qty, Whom};
        let mut e = started();
        let r = content()
            .reactions
            .iter()
            .find(|r| {
                r.in_battle().is_some_and(|s| {
                    s.conds.iter().any(|c| {
                        matches!(c, crate::data::sentence::Check::General(g) if g.walk().iter().any(|x| matches!(x, Condition::Read(r) if r.q == Qty::HpPct && r.of == Some(Whom::Target))))
                    })
                })
            })
            .expect("a battle row reading the target's health");
        let pct = r
            .in_battle()
            .unwrap()
            .conds
            .iter()
            .find_map(|c| match c {
                crate::data::sentence::Check::General(g) => {
                    g.walk().into_iter().find_map(|x| match x {
                        Condition::Read(r) if r.q == Qty::HpPct => Some(r.n),
                        _ => None,
                    })
                }
                _ => None,
            })
            .unwrap();
        let said = t!("glossary.when.target_hp_below", pct = pct);
        assert!(row_view(&e.state, r).when.contains(&said), "unseen");
        e.state.org.codex.insert(r.id.clone(), 1);
        let row = row_view(&e.state, r);
        assert!(row.known && row.when.contains(&said), "{}", row.when);
        let card = crate::client::textui::term(&mut e, &format!("reaction.{}", r.id));
        assert!(card.contains(&said), "{card}");
    }

    /// 图鉴的计数（视图里的 `CodexTally`，网页和文字版都读它）和图鉴里“战斗里”两组的行对得上。
    #[test]
    fn the_codex_tally_counts_the_battle_groups_apart() {
        let e = Engine::scene("midgame", 1_700_000_000, "test").unwrap();
        let g = glossary(&e.state);
        let rows = |research: bool| -> Vec<&RowView> {
            g.terms
                .iter()
                .filter(|x| x.kind == RefKind::At)
                .flat_map(|x| &x.groups)
                .filter(|gr| gr.at == Occasion::Target && gr.research == research)
                .flat_map(|gr| &gr.rows)
                .collect()
        };
        let (base, added) = (rows(false), rows(true));
        let f = crate::client::view::codex_tally(&e.state);
        assert_eq!(f.total, base.len());
        assert_eq!(f.found, base.iter().filter(|r| r.known).count());
        assert_eq!(f.research_total, added.len());
        assert_eq!(f.research_found, added.iter().filter(|r| r.known).count());
        assert!(f.total > 0 && f.found < f.total);
    }

    /// 每条反应都有联动：战斗行两边（或同一个标签一边），城市行按它的形状；“凑得出”只在每边
    /// 都有眼下就在的东西时说。
    #[test]
    fn every_reaction_lists_its_links() {
        let e = started();
        let g = glossary(&e.state);
        for x in g.terms.iter().filter(|x| x.kind == RefKind::Reaction) {
            let l = x.links.as_ref().expect("links");
            assert!(!l.sides.is_empty(), "{}", x.id);
            assert_eq!(
                l.ready,
                l.sides.iter().all(|s| s.who.iter().any(|c| c.now)),
                "{}",
                x.id
            );
            assert!(!l.verdict.is_empty());
        }
    }

    /// 地块详情里相邻场合“得到”的行，和视图里这一格的邻格联动一一对上。
    #[test]
    fn tile_rows_match_the_view_links() {
        use crate::mech::reactions::{in_force, With};
        let mut e = Engine::scene("midgame", 1_700_000_000, "test").unwrap();
        let v = e.view();
        let g = glossary(&e.state);
        let cy = &e.state.cycle;
        let mut seen_links = 0;
        for tv in &v.tiles {
            let has_output = cy
                .facility_on(tv.i)
                .and_then(|f| content().facility(f))
                .is_some_and(|d| !d.output.is_empty());
            if !has_output {
                continue;
            }
            let gets = in_force(cy, tv.i)
                .iter()
                .filter(|(_, w)| matches!(w, With::Near { gets: true, .. }))
                .count();
            assert_eq!(gets, tv.links.len(), "{}", tv.r#ref.name);
            seen_links += gets;
            let info = g.tiles.iter().find(|x| x.tile == tv.i);
            assert_eq!(
                info.map_or(0, |x| x.active.len()),
                in_force(cy, tv.i).len(),
                "{}",
                tv.r#ref.name
            );
        }
        let _ = seen_links;
        // Every revealed plot with an old use shows its tag on the tile.
        for (i, t) in e.state.cycle.tiles() {
            if t.revealed() && e.state.cycle.plot_tags(i).next().is_some() {
                let x = g.tiles.iter().find(|x| x.tile == i).expect("tile info");
                assert!(x.tags.iter().any(|tt| tt.from == "plot"));
            }
        }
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
                if let Outcome::Modify(Modifier::Output { bp, .. }) = o {
                    assert!(text.contains(&signed_pct(*bp as i64)), "{text}");
                }
            }
        }
    }
}
