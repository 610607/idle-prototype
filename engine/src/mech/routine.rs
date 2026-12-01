//! 本局套路：按这一局实际拥有的东西，推导哪些标签反应凑得齐、哪些只差一半、谁能补上。
//!
//! 全部从数据推导：谁能往敌人身上挂哪个标签，读的是技能、特质、装备、学说的句式
//! （`data::sentence`）里“挂标签”“转化”“转手”的结果；反应要的两个标签读反应表的 `pair`；
//! “反应表开着”读规则开关 `tag_reactions`；“加强”读句式里读到的标签和 `chain_reactions`。
//! 不认任何内容 id。只读，不改局面。
//!
//! 战斗里反应只在敌人身上发生（`mech/effects.rs` 的 `tag_reactions`），所以这里只算“落到
//! 敌人身上的标签”。敌人自己带的标签（开场自带、技能挂给自己）也算半边：我方挂上另一半就会
//! 起反应。

use std::collections::BTreeSet;

use serde::Serialize;

use crate::data::condition::Qty;
use crate::data::sentence::{Check, Outcome, Rel, Sentence, Switch, When, Who};
use crate::data::{content, Tag};
use crate::mech::query::Post;
use crate::mech::state::{GameState, Operative};

/// 一样东西在这一局的什么位置。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum Spot {
    /// 编队里的队员。
    Squad { squad: u32, op: u32 },
    /// 不在编队里的队员（板凳上或驻守中）。
    Roster { op: u32 },
    /// 仓库里的装备。
    Stash,
    /// 这一局持有的学说。
    Held,
    /// 研究三选一的牌。
    Offer,
    /// 候选人。
    Candidate { candidate: u32 },
    /// 敌人自带。
    Foe,
}

/// 来源是哪一种定义。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Skill,
    Trait,
    Item,
    Doctrine,
    Enemy,
    /// 这一局的异界气候（地图修正）给敌人开场挂的。
    Weather,
}

/// 一个来源：哪样东西（种类 + 定义 id），在哪。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Origin {
    pub kind: Kind,
    pub id: String,
    pub spot: Spot,
}

/// 挂上之前要先有什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "need", rename_all = "snake_case")]
pub enum Need {
    /// 直接挂。
    Nothing,
    /// 敌人身上先有这个标签（它落下、被消耗或发作时转出来）。
    Tag { tag: Tag },
    /// 先被敌人挂到自己身上，再转给敌人。
    Taken,
}

/// 能往敌人身上挂某个标签的一个来源。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Giver {
    pub tag: Tag,
    pub from: Origin,
    pub need: Need,
}

/// 还缺的一样。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "lack", rename_all = "snake_case")]
pub enum Lack {
    /// 缺一个能往敌人身上挂这个标签的来源。
    Tag { tag: Tag },
    /// 反应表没开（没有带 `tag_reactions` 开关的东西）。
    Switch,
}

/// 现成的、能补上一样缺口的东西。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fix {
    pub lack: Lack,
    pub from: Origin,
}

/// 一条套路：一个反应，以及这一局谁给它的两个标签、谁开反应表、谁在加强它。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Routine {
    /// 反应 id。
    pub reaction: String,
    pub a: Tag,
    pub b: Tag,
    /// 给 `a`、`b` 的来源（我方的在前，敌人自带的在后）。
    pub givers_a: Vec<Giver>,
    pub givers_b: Vec<Giver>,
    /// 开反应表的来源。
    pub switch: Vec<Origin>,
    /// 在加强它的东西（学说、特质、装备）：读它的两个标签之一，或让反应连锁。
    pub boosts: Vec<Origin>,
    /// 凑得齐它的小队（成形的）；差一半的是最接近的那一支。
    pub squads: Vec<u32>,
    /// 还缺什么（成形的为空）。
    pub lacks: Vec<Lack>,
    /// 现有的未编队队员、仓库装备、研究的牌、候选人里能补上缺口的。
    pub fixes: Vec<Fix>,
    /// 这支小队能让敌人身上出现的标签（判断“要先有”的来源用得上用不上）。
    #[serde(skip)]
    pub reach: BTreeSet<Tag>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    /// 拿到它，这条差一半的套路就成形了。
    Complete,
    /// 它会加强一条已经成形的套路。
    Boost,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Mark {
    pub kind: MarkKind,
    pub reaction: String,
}

/// 这一局的套路。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Routines {
    /// 反应表开着没有：编队里或学说里有带 `tag_reactions` 开关的东西。
    pub open: bool,
    /// 现在的编队凑得齐的，按反应表的顺序。
    pub formed: Vec<Routine>,
    /// 我方能给其中一个标签、还没成形的，按反应表的顺序。
    pub half: Vec<Routine>,
    /// 研究三选一的牌各自的标记（学说 id）。
    pub offers: Vec<(String, Vec<Mark>)>,
    /// 候选人各自的标记（候选编号）。
    pub candidates: Vec<(u32, Vec<Mark>)>,
}

// ---------------------------------------------------------------------------
// 从句式读出“往敌人身上挂什么”
// ---------------------------------------------------------------------------

/// 句式的主对象是不是敌人（从持有者这一方看）。
fn main_is_foe(s: &Sentence) -> bool {
    match s.who {
        Who::Ordered { ally } => !ally,
        Who::Foes => true,
        // 自己命中的、标签落下/被消耗/发作的那个单位：战斗只对敌人身上的标签响应。
        Who::Event => matches!(
            s.when,
            When::OwnHit | When::TagLanded | When::TagConsumed | When::TagTick
        ),
        Who::Own | Who::Side | Who::Any => false,
    }
}

/// 句式点名的事件标签（“落下/被消耗/发作的是这个标签时”）。
fn event_tag(s: &Sentence) -> Option<Tag> {
    s.conds.iter().find_map(|c| match c {
        Check::EventTag { tag } => Some(*tag),
        _ => None,
    })
}

/// 这条句式（我方单位持有）会往敌人身上挂哪些标签、挂之前要先有什么。
pub fn foe_tags(s: &Sentence) -> Vec<(Tag, Need)> {
    let need = match (s.when, event_tag(s)) {
        (When::TagLanded | When::TagConsumed | When::TagTick, Some(tag)) => Need::Tag { tag },
        _ => Need::Nothing,
    };
    let mut out = Vec::new();
    for o in &s.then {
        match o {
            Outcome::Add {
                q: Qty::Stacks,
                tag: Some(tag),
                to,
                ..
            } => {
                let foe = match to {
                    Rel::AllFoes | Rel::OtherFoes | Rel::Attacker => true,
                    Rel::Main => main_is_foe(s),
                    Rel::Own | Rel::AllAllies => false,
                };
                if foe {
                    out.push((*tag, need));
                }
            }
            Outcome::Convert { to, .. } => {
                if let Some(from) = event_tag(s) {
                    out.push((*to, Need::Tag { tag: from }));
                }
            }
            Outcome::Switch(Switch::Absorb { tag }) => out.push((*tag, Need::Taken)),
            _ => {}
        }
    }
    out
}

/// 敌人的这条句式会给它自己（或它的同伴）挂哪些标签。
fn self_tags(s: &Sentence) -> Vec<Tag> {
    s.then
        .iter()
        .filter_map(|o| match o {
            Outcome::Add {
                q: Qty::Stacks,
                tag: Some(tag),
                to,
                ..
            } => {
                let own = match to {
                    Rel::Own | Rel::AllAllies => true,
                    Rel::Main => matches!(s.who, Who::Ordered { ally: true } | Who::Own),
                    _ => false,
                };
                own.then_some(*tag)
            }
            _ => None,
        })
        .collect()
}

/// 敌人的这条句式会给我方挂哪些标签（“转手”要先挨上）。
fn hostile_tags(s: &Sentence) -> Vec<Tag> {
    s.then
        .iter()
        .filter_map(|o| match o {
            Outcome::Add {
                q: Qty::Stacks,
                tag: Some(tag),
                to,
                ..
            } => {
                let ours = match to {
                    Rel::AllFoes | Rel::OtherFoes | Rel::Attacker => true,
                    Rel::Main => main_is_foe(s),
                    _ => false,
                };
                ours.then_some(*tag)
            }
            _ => None,
        })
        .collect()
}

fn opens_reactions(s: &Sentence) -> bool {
    s.does(|o| *o == Outcome::Switch(Switch::TagReactions))
}

/// 能开反应表的学说（带 `tag_reactions` 开关的），按内容顺序。
pub fn openers() -> Vec<String> {
    content()
        .doctrines
        .iter()
        .filter(|d| d.effects.iter().any(opens_reactions))
        .map(|d| d.id.clone())
        .collect()
}

/// 这条句式读敌人身上的哪些标签（要对象带着、因它落下/被消耗/发作而触发、消耗它、按它加成）。
/// 和 `Sentence::reads` 不同，读自己身上的（自己带着、自己被挂上、按自己的层数、转手、减伤）
/// 不算：那和敌人身上起不起反应无关。
fn foe_reads(s: &Sentence) -> BTreeSet<Tag> {
    use crate::data::sentence::Per;
    let mut v = BTreeSet::new();
    if s.when == When::Tagged {
        return v;
    }
    let mut named = false;
    for c in &s.conds {
        match c {
            Check::TargetHasTag { tag } => {
                v.insert(*tag);
            }
            Check::EventTag { tag } => {
                named = true;
                v.insert(*tag);
            }
            Check::Pair { a, b } => v.extend([*a, *b]),
            Check::AnyTagReached { .. } => v.extend(Tag::stacking()),
            _ => {}
        }
    }
    for o in &s.then {
        match o {
            Outcome::Damage { consume, bonus, .. } => {
                v.extend(consume.iter().chain(bonus).map(|b| b.tag));
            }
            Outcome::Spread { tag } => {
                v.insert(*tag);
            }
            Outcome::Amplify { .. }
            | Outcome::Switch(Switch::Overflow)
            | Outcome::Heal {
                per: Per::ConsumedStack,
                ..
            }
            | Outcome::Hurt {
                per: Per::ConsumedStack,
                ..
            } => v.extend(Tag::stacking()),
            _ => {}
        }
    }
    if s.when == When::TagConsumed && !named {
        v.extend(Tag::stacking());
    }
    v
}

/// 这条句式加强哪两个标签的反应：读到敌人身上其中一个，或让反应连锁。开反应表的不算。
fn boosts_pair(s: &Sentence, a: Tag, b: Tag) -> bool {
    if opens_reactions(s) {
        return false;
    }
    if s.does(|o| *o == Outcome::Switch(Switch::ChainReactions)) {
        return true;
    }
    let r = foe_reads(s);
    r.contains(&a) || r.contains(&b)
}

// ---------------------------------------------------------------------------
// 一样东西带的句式
// ---------------------------------------------------------------------------

/// 一样东西（带位置）和它的句式。
struct Thing<'a> {
    from: Origin,
    rules: Vec<&'a Sentence>,
}

fn doctrine(id: &str, spot: Spot) -> Option<Thing<'static>> {
    let d = content().doctrine(id)?;
    Some(Thing {
        from: Origin {
            kind: Kind::Doctrine,
            id: d.id.clone(),
            spot,
        },
        rules: d.effects.iter().collect(),
    })
}

fn item(id: &str, spot: Spot) -> Option<Thing<'static>> {
    let d = content().equip(id)?;
    Some(Thing {
        from: Origin {
            kind: Kind::Item,
            id: d.id.clone(),
            spot,
        },
        rules: d.effects.iter().collect(),
    })
}

/// 一名队员身上的东西：职业技能、特质（含经历特质）、装备。
fn carried(op: &Operative, worn: Option<&str>, spot: Spot) -> Vec<Thing<'static>> {
    let c = content();
    let mut out = Vec::new();
    if let Some(class) = c.classes.get(op.class()) {
        for id in &class.skills {
            if let Some(sk) = c.skills.get(id) {
                out.push(Thing {
                    from: Origin {
                        kind: Kind::Skill,
                        id: id.clone(),
                        spot: spot.clone(),
                    },
                    rules: vec![&sk.rule],
                });
            }
        }
    }
    let p = op.persona();
    for id in p.traits.iter().chain(p.exp_traits.iter()) {
        if let Some(t) = c.traits.get(id) {
            out.push(Thing {
                from: Origin {
                    kind: Kind::Trait,
                    id: id.clone(),
                    spot: spot.clone(),
                },
                rules: t.effects.iter().collect(),
            });
        }
    }
    if let Some(eq) = worn {
        out.extend(item(eq, spot));
    }
    out
}

fn givers_of(things: &[Thing]) -> Vec<Giver> {
    let mut out = Vec::new();
    for th in things {
        for s in &th.rules {
            for (tag, need) in foe_tags(s) {
                let g = Giver {
                    tag,
                    from: th.from.clone(),
                    need,
                };
                if !out.contains(&g) {
                    out.push(g);
                }
            }
        }
    }
    out
}

fn switches_of(things: &[Thing]) -> Vec<Origin> {
    things
        .iter()
        .filter(|th| th.rules.iter().any(|s| opens_reactions(s)))
        .map(|th| th.from.clone())
        .collect()
}

/// 还会碰上的敌人（地图上还没拿下的格子里的）自带的标签：开场自带的、技能挂给自己的。
/// 按敌人 id 的顺序。
fn foe_givers(state: &GameState) -> Vec<Giver> {
    let c = content();
    let cy = &state.cycle;
    let met: BTreeSet<&str> = cy
        .tiles()
        .filter(|(i, _)| !cy.is_owned(*i))
        .flat_map(|(_, t)| t.waves.iter().flatten())
        .map(String::as_str)
        .collect();
    let mut out = Vec::new();
    for (id, e) in c.enemies.iter().filter(|(id, _)| met.contains(id.as_str())) {
        let mut tags: Vec<Tag> = e.start_tags.iter().map(|(t, _)| *t).collect();
        for s in &e.skills {
            if let Some(sk) = c.skills.get(s) {
                tags.extend(self_tags(&sk.rule));
            }
        }
        tags.sort();
        tags.dedup();
        for tag in tags {
            out.push(Giver {
                tag,
                from: Origin {
                    kind: Kind::Enemy,
                    id: id.clone(),
                    spot: Spot::Foe,
                },
                need: Need::Nothing,
            });
        }
    }
    if let Some(m) = c.modifier(&cy.modifier) {
        for (tag, _) in &m.enemy_tags {
            out.push(Giver {
                tag: *tag,
                from: Origin {
                    kind: Kind::Weather,
                    id: m.id.clone(),
                    spot: Spot::Foe,
                },
                need: Need::Nothing,
            });
        }
    }
    out
}

/// 敌人会往我方身上挂的标签、气候给我方开场挂的标签（“转手”的前提）。
fn taken_tags(state: &GameState) -> BTreeSet<Tag> {
    let c = content();
    let mut set: BTreeSet<Tag> = c
        .enemies
        .values()
        .flat_map(|e| &e.skills)
        .filter_map(|s| c.skills.get(s))
        .flat_map(|sk| hostile_tags(&sk.rule))
        .collect();
    if let Some(m) = c.modifier(&state.cycle.modifier) {
        set.extend(m.ally_tags.iter().map(|(t, _)| *t));
    }
    set
}

// ---------------------------------------------------------------------------
// 一支小队凑得出什么
// ---------------------------------------------------------------------------

/// 一支小队（连同学说和敌人自带的）手里的东西。
struct Pool {
    squad: Option<u32>,
    ours: Vec<Giver>,
    switch: Vec<Origin>,
    /// 能读来判断“加强”的东西：学说、成员的特质和装备。
    boosters: Vec<Thing<'static>>,
    /// 敌人身上能出现的标签（我方能挂的、敌人自带的，按“要先有”反复推到不变）。
    on_foes: BTreeSet<Tag>,
}

fn usable(g: &Giver, on_foes: &BTreeSet<Tag>, taken: &BTreeSet<Tag>) -> bool {
    match g.need {
        Need::Nothing => true,
        Need::Tag { tag } => on_foes.contains(&tag),
        Need::Taken => taken.contains(&g.tag),
    }
}

/// 敌人身上能出现的标签：从直接挂的开始，“要先有”的条件满足了再加，直到不变。
fn reach(ours: &[Giver], foes: &[Giver], taken: &BTreeSet<Tag>) -> BTreeSet<Tag> {
    let mut set: BTreeSet<Tag> = foes.iter().map(|g| g.tag).collect();
    loop {
        let before = set.len();
        for g in ours {
            if usable(g, &set, taken) {
                set.insert(g.tag);
            }
        }
        if set.len() == before {
            return set;
        }
    }
}

struct World {
    foes: Vec<Giver>,
    taken: BTreeSet<Tag>,
}

impl Pool {
    fn new(squad: Option<u32>, things: Vec<Thing<'static>>, w: &World) -> Pool {
        let ours = givers_of(&things);
        let switch = switches_of(&things);
        let on_foes = reach(&ours, &w.foes, &w.taken);
        let boosters = things
            .into_iter()
            .filter(|th| th.from.kind != Kind::Skill)
            .collect();
        Pool {
            squad,
            ours,
            switch,
            boosters,
            on_foes,
        }
    }

    /// 我方给 `tag` 的、现在用得上的来源。
    fn ours_for(&self, tag: Tag, w: &World) -> Vec<Giver> {
        self.ours
            .iter()
            .filter(|g| g.tag == tag && usable(g, &self.on_foes, &w.taken))
            .cloned()
            .collect()
    }

    fn foes_for(&self, tag: Tag, w: &World) -> Vec<Giver> {
        w.foes.iter().filter(|g| g.tag == tag).cloned().collect()
    }

    /// 这一对标签：缺什么；我方至少能给其中一个时才算“有一半”。
    fn lacks(&self, a: Tag, b: Tag, w: &World) -> (Vec<Lack>, bool) {
        let oa = !self.ours_for(a, w).is_empty();
        let ob = !self.ours_for(b, w).is_empty();
        let mut lacks = Vec::new();
        for (t, ours) in [(a, oa), (b, ob)] {
            if !ours && self.foes_for(t, w).is_empty() {
                lacks.push(Lack::Tag { tag: t });
            }
        }
        if self.switch.is_empty() {
            lacks.push(Lack::Switch);
        }
        (lacks, oa || ob)
    }
}

/// 一样东西能补上哪些缺口（按这支小队的局面判断“要先有”）。
fn fills(th: &Thing, lacks: &[Lack], pool: &Pool, w: &World) -> Vec<Lack> {
    let gs = givers_of(std::slice::from_ref(th));
    let opens = !switches_of(std::slice::from_ref(th)).is_empty();
    lacks
        .iter()
        .copied()
        .filter(|l| match l {
            Lack::Tag { tag } => gs
                .iter()
                .any(|g| g.tag == *tag && usable(g, &pool.on_foes, &w.taken)),
            Lack::Switch => opens,
        })
        .collect()
}

/// 不在小队里、但这一局手边有的东西，按“未编队队员、仓库、研究的牌、候选人”的顺序。
fn spare(state: &GameState) -> Vec<Thing<'static>> {
    let cy = &state.cycle;
    let mut out = Vec::new();
    for op in cy.operatives() {
        if matches!(cy.post(op), Post::Squad { .. }) {
            continue;
        }
        out.extend(carried(op, cy.equipment(op), Spot::Roster { op: op.id.0 }));
    }
    let mut seen = BTreeSet::new();
    for id in cy.inventory() {
        if seen.insert(id.to_string()) {
            out.extend(item(id, Spot::Stash));
        }
    }
    out.extend(offers(state));
    for (cand, op) in cy.candidate_ops() {
        out.extend(carried(op, None, Spot::Candidate { candidate: cand.id }));
    }
    out
}

fn offers(state: &GameState) -> Vec<Thing<'static>> {
    state
        .cycle
        .research_offers
        .iter()
        .filter_map(|id| doctrine(id, Spot::Offer))
        .collect()
}

fn dedup_origins(v: &mut Vec<Origin>) {
    let mut out: Vec<Origin> = Vec::new();
    for o in v.drain(..) {
        if !out.contains(&o) {
            out.push(o);
        }
    }
    *v = out;
}

fn dedup_givers(v: &mut Vec<Giver>) {
    let mut out: Vec<Giver> = Vec::new();
    for g in v.drain(..) {
        if !out.contains(&g) {
            out.push(g);
        }
    }
    *v = out;
}

/// 这一局的套路。
pub fn routines(state: &GameState) -> Routines {
    let c = content();
    let cy = &state.cycle;
    let w = World {
        foes: foe_givers(state),
        taken: taken_tags(state),
    };
    let held_ids: Vec<String> = cy.doctrines().map(str::to_string).collect();
    let pool_of = |squad: Option<u32>| {
        let mut things: Vec<Thing<'static>> = held_ids
            .iter()
            .filter_map(|id| doctrine(id, Spot::Held))
            .collect();
        if let Some(sq) = squad {
            for op in cy.member_ops(sq) {
                things.extend(carried(
                    op,
                    cy.equipment(op),
                    Spot::Squad {
                        squad: sq,
                        op: op.id.0,
                    },
                ));
            }
        }
        Pool::new(squad, things, &w)
    };
    let mut pools: Vec<Pool> = cy.manned_squads().map(|s| pool_of(Some(s.id))).collect();
    if pools.is_empty() {
        pools.push(pool_of(None));
    }
    let spare = spare(state);

    let mut out = Routines {
        open: pools.iter().any(|p| !p.switch.is_empty()),
        ..Routines::default()
    };
    for (r, a, b) in c.pairs() {
        let judged: Vec<(&Pool, Vec<Lack>, bool)> = pools
            .iter()
            .map(|p| {
                let (l, some) = p.lacks(a, b, &w);
                (p, l, some)
            })
            .collect();
        let formed: Vec<&Pool> = judged
            .iter()
            .filter(|(_, l, some)| l.is_empty() && *some)
            .map(|(p, _, _)| *p)
            .collect();
        let routine = |ps: &[&Pool], lacks: Vec<Lack>| {
            let mut ga = Vec::new();
            let mut gb = Vec::new();
            let mut switch = Vec::new();
            let mut boosts = Vec::new();
            for p in ps {
                ga.extend(p.ours_for(a, &w));
                gb.extend(p.ours_for(b, &w));
                switch.extend(p.switch.iter().cloned());
                for th in &p.boosters {
                    if th.rules.iter().any(|s| boosts_pair(s, a, b)) {
                        boosts.push(th.from.clone());
                    }
                }
            }
            if let Some(p) = ps.first() {
                ga.extend(p.foes_for(a, &w));
                gb.extend(p.foes_for(b, &w));
            }
            dedup_givers(&mut ga);
            dedup_givers(&mut gb);
            dedup_origins(&mut switch);
            dedup_origins(&mut boosts);
            // 已经是给标签的来源的，不再算“加强”。
            boosts.retain(|o| !ga.iter().chain(&gb).any(|g| g.from == *o));
            Routine {
                reaction: r.id.clone(),
                a,
                b,
                givers_a: ga,
                givers_b: gb,
                switch,
                boosts,
                squads: ps.iter().filter_map(|p| p.squad).collect(),
                lacks,
                fixes: Vec::new(),
                reach: ps.iter().flat_map(|p| p.on_foes.iter().copied()).collect(),
            }
        };
        if !formed.is_empty() {
            out.formed.push(routine(&formed, Vec::new()));
            continue;
        }
        // 差一半：我方能给其中一个标签的小队里，缺得最少的那一支（同样少取前面的）。
        let Some((p, lacks, _)) = judged
            .iter()
            .filter(|(_, _, some)| *some)
            .min_by_key(|(_, l, _)| l.len())
        else {
            continue;
        };
        let mut x = routine(&[*p], lacks.clone());
        for th in &spare {
            for lack in fills(th, lacks, p, &w) {
                x.fixes.push(Fix {
                    lack,
                    from: th.from.clone(),
                });
            }
        }
        out.half.push(x);
    }

    // 研究的牌和候选人的标记。
    let mark_for = |things: &[Thing]| -> Vec<Mark> {
        let mine = |o: &Origin| things.iter().any(|th| th.from == *o);
        let mut m = Vec::new();
        for x in &out.half {
            let filled = |l: &Lack| x.fixes.iter().any(|f| f.lack == *l && mine(&f.from));
            if !x.lacks.is_empty() && x.lacks.iter().all(filled) {
                m.push(Mark {
                    kind: MarkKind::Complete,
                    reaction: x.reaction.clone(),
                });
            }
        }
        for x in &out.formed {
            let gives = things
                .iter()
                .flat_map(|th| &th.rules)
                .flat_map(|s| foe_tags(s))
                .any(|(t, need)| {
                    (t == x.a || t == x.b)
                        && match need {
                            Need::Tag { tag } => x.reach.contains(&tag),
                            Need::Nothing | Need::Taken => true,
                        }
                });
            let reads = things
                .iter()
                .filter(|th| th.from.kind != Kind::Skill)
                .flat_map(|th| &th.rules)
                .any(|s| boosts_pair(s, x.a, x.b));
            if reads || gives {
                m.push(Mark {
                    kind: MarkKind::Boost,
                    reaction: x.reaction.clone(),
                });
            }
        }
        m
    };
    out.offers = offers(state)
        .iter()
        .map(|th| (th.from.id.clone(), mark_for(std::slice::from_ref(th))))
        .collect();
    out.candidates = cy
        .candidate_ops()
        .map(|(cand, op)| {
            let things = carried(op, None, Spot::Candidate { candidate: cand.id });
            (cand.id, mark_for(&things))
        })
        .collect();
    out
}

/// 这一局我方手里能往敌人身上挂标签的来源：编队和未编队的队员身上的技能、特质、装备，持有的
/// 学说（反应图鉴的“现有已知联动”，docs/design-v2-one-vocabulary.md）。不含仓库、研究的牌和
/// 候选人：那些还不在手里。只说谁带，不判断凑不凑得齐。
pub fn our_givers(state: &GameState) -> Vec<Giver> {
    let cy = &state.cycle;
    let mut things: Vec<Thing<'static>> = cy
        .doctrines()
        .filter_map(|id| doctrine(id, Spot::Held))
        .collect();
    for op in cy.operatives() {
        let spot = match cy.post(op) {
            Post::Squad { squad } => Spot::Squad { squad, op: op.id.0 },
            _ => Spot::Roster { op: op.id.0 },
        };
        things.extend(carried(op, cy.equipment(op), spot));
    }
    givers_of(&things)
}

/// 一种敌人自带的标签：开场自带的、技能挂给自己（或同伴）的。
pub fn enemy_carries(e: &crate::data::EnemyDef) -> Vec<Tag> {
    let c = content();
    let mut tags: Vec<Tag> = e.start_tags.iter().map(|(t, _)| *t).collect();
    for s in &e.skills {
        if let Some(sk) = c.skills.get(s) {
            tags.extend(self_tags(&sk.rule));
        }
    }
    tags.sort();
    tags.dedup();
    tags
}

/// 一种敌人会挂到我方身上的标签。
pub fn enemy_gives(e: &crate::data::EnemyDef) -> Vec<Tag> {
    let c = content();
    let mut tags: Vec<Tag> = e
        .skills
        .iter()
        .filter_map(|s| c.skills.get(s))
        .flat_map(|sk| hostile_tags(&sk.rule))
        .collect();
    tags.sort();
    tags.dedup();
    tags
}

/// 这一局眼下有人能给的标签（“读什么”的插座亮不亮，docs/design-v2-one-vocabulary.md）：
///
/// - 状态类：编成的小队（连同持有的学说）能让敌人身上出现的（按“要先有”推到不变，含还会碰上
///   的敌人自带的、气候给的），队里的东西会挂到自己人身上的，敌人会挂到我方身上的。
/// - 归属类：自己的地上正在用的建筑带的、地块带的。
/// - 路过：自己的地上正在用的建筑路过时给的状态类标签（反应表的路过行）。
///
/// 只说“有没有”，不评价该不该选。只读。
pub fn supplied(state: &GameState) -> BTreeSet<Tag> {
    let cy = &state.cycle;
    let w = World {
        foes: foe_givers(state),
        taken: taken_tags(state),
    };
    let held: Vec<String> = cy.doctrines().map(str::to_string).collect();
    let mut out: BTreeSet<Tag> = w.taken.clone();
    out.extend(w.foes.iter().map(|g| g.tag));
    let mut squads: Vec<Option<u32>> = cy.manned_squads().map(|s| Some(s.id)).collect();
    if squads.is_empty() {
        squads.push(None);
    }
    for sq in squads {
        let mut things: Vec<Thing<'static>> = held
            .iter()
            .filter_map(|id| doctrine(id, Spot::Held))
            .collect();
        if let Some(sq) = sq {
            for op in cy.member_ops(sq) {
                things.extend(carried(
                    op,
                    cy.equipment(op),
                    Spot::Squad {
                        squad: sq,
                        op: op.id.0,
                    },
                ));
            }
        }
        out.extend(
            things
                .iter()
                .flat_map(|th| &th.rules)
                .flat_map(|s| s.writes()),
        );
        out.extend(Pool::new(sq, things, &w).on_foes);
    }
    for i in cy.owned_tiles() {
        out.extend(cy.plot_tags(i));
        if !cy.is_alert(i) {
            out.extend(cy.building_tags(i).iter().copied());
        }
        // 路过: what a building of ours gives a squad passing it.
        for r in crate::mech::reactions::pass_rows(cy, i) {
            if let crate::data::ReactionRow::Pass(p) = &r.row {
                out.extend(p.give.map(|g| g.tag));
            }
        }
    }
    out
}

/// 一条学说放进某支小队，为什么起不了作用（研究三选一的“用不上”，`mech::impact`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Unmet {
    /// 它读敌人身上的这个标签，队里没人能挂上（连同学说和敌人自带的也凑不出来）。
    Tag { tag: Tag },
    /// 它要敌人身上先有标签，队里没人能往敌人身上挂任何标签。
    AnyTag,
    /// 它加强反应，反应表没开。
    Switch,
    /// 它开反应表（或让反应连锁），队里凑不齐任何一种反应的两个标签。
    Pair,
}

/// 学说 `id` 加到小队 `squad`（连同已有的学说）里以后，按句式判断它缺什么才起得了作用；不缺
/// 或判断不出时没有。只读。
pub fn unmet(state: &GameState, squad: u32, id: &str) -> Option<Unmet> {
    let c = content();
    let d = c.doctrine(id)?;
    let cy = &state.cycle;
    let w = World {
        foes: foe_givers(state),
        taken: taken_tags(state),
    };
    let mut things: Vec<Thing<'static>> = cy
        .doctrines()
        .filter_map(|h| doctrine(h, Spot::Held))
        .collect();
    things.extend(doctrine(id, Spot::Offer));
    for op in cy.member_ops(squad) {
        things.extend(carried(
            op,
            cy.equipment(op),
            Spot::Squad { squad, op: op.id.0 },
        ));
    }
    let pool = Pool::new(Some(squad), things, &w);
    let formed = || {
        c.pairs().any(|(_, a, b)| {
            let (l, some) = pool.lacks(a, b, &w);
            l.is_empty() && some
        })
    };
    let opens = d.effects.iter().any(opens_reactions);
    let chains = d
        .effects
        .iter()
        .any(|s| s.does(|o| *o == Outcome::Switch(Switch::ChainReactions)));
    // 我方能往敌人身上挂的标签（“要先有”的满足了才算）。
    let ours = pool.ours.iter().any(|g| usable(g, &pool.on_foes, &w.taken));
    let closed = pool.switch.is_empty();
    if opens || chains {
        if !ours {
            return Some(Unmet::AnyTag);
        }
        if closed {
            return Some(Unmet::Switch);
        }
        return (!formed()).then_some(Unmet::Pair);
    }
    let reads: BTreeSet<Tag> = d.effects.iter().flat_map(foe_reads).collect();
    if reads.is_empty() {
        return None;
    }
    // 读任何一种标签（消耗、溢出这类）：没人挂就是缺标签；有人挂但反应表没开，多半没有东西
    // 去消耗它们。
    if reads.len() >= Tag::stacking().count() {
        return if !ours {
            Some(Unmet::AnyTag)
        } else if closed {
            Some(Unmet::Switch)
        } else {
            None
        };
    }
    if reads.iter().any(|t| pool.on_foes.contains(t)) {
        return None;
    }
    reads.into_iter().next().map(|tag| Unmet::Tag { tag })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::sentence::Cost;
    use crate::mech::sim::{choose_map, new_game};

    fn started(seed: u64) -> GameState {
        let mut s = new_game(seed, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        choose_map(&mut s, 0).unwrap();
        s
    }

    fn tag(id: &str) -> Tag {
        Tag::named(id).unwrap()
    }

    #[test]
    fn reads_what_a_sentence_puts_on_foes() {
        let hit = Sentence {
            when: When::Ordered,
            conds: vec![],
            who: Who::Ordered { ally: false },
            then: vec![Outcome::Add {
                q: Qty::Stacks,
                tag: Some(tag("shock")),
                n: 1,
                bp: 0,
                of: None,
                per: Default::default(),
                to: Rel::Main,
            }],
            cost: Cost::default(),
        };
        assert_eq!(foe_tags(&hit), vec![(tag("shock"), Need::Nothing)]);
        let on_ally = Sentence {
            who: Who::Ordered { ally: true },
            ..hit.clone()
        };
        assert!(
            foe_tags(&on_ally).is_empty(),
            "a buff on a friend is not a half"
        );
        let turn = Sentence::transmute(When::TagConsumed, tag("shock"), tag("mark"), 1);
        assert_eq!(
            foe_tags(&turn),
            vec![(tag("mark"), Need::Tag { tag: tag("shock") })]
        );
    }

    /// 编队里的人给了两个标签、反应表开着，这个反应就成形；给的人和学说都点到名。
    #[test]
    fn a_squad_with_both_halves_forms_the_routine() {
        let mut s = started(5);
        let c = content();
        let hub = c
            .doctrines
            .iter()
            .find(|d| d.effects.iter().any(opens_reactions))
            .unwrap()
            .id
            .clone();
        s.cycle.set_doctrines([hub.as_str()]);
        let r = routines(&s);
        for x in &r.formed {
            assert!(x.lacks.is_empty());
            assert!(!x.switch.is_empty());
            assert!(!x.squads.is_empty());
            let ours = |gs: &[Giver]| gs.iter().any(|g| g.from.spot != Spot::Foe);
            assert!(ours(&x.givers_a) || ours(&x.givers_b), "{}", x.reaction);
        }
        for x in &r.half {
            assert!(!x.lacks.is_empty(), "{}", x.reaction);
        }
        // Without the switch nothing forms, and everything near says so.
        s.cycle.set_doctrines([]);
        let r = routines(&s);
        assert!(r.formed.is_empty());
        assert!(r.half.iter().all(|x| x.lacks.contains(&Lack::Switch)));
        assert!(!r.open);
    }

    /// 研究的牌能开反应表时，差一半里“只缺开关”的那几条会点它的名，牌上也有“补全”。
    #[test]
    fn an_offer_that_opens_the_table_completes_the_routines_that_only_lack_it() {
        let mut s = started(5);
        let c = content();
        let hub = c
            .doctrines
            .iter()
            .find(|d| d.effects.iter().any(opens_reactions))
            .unwrap()
            .id
            .clone();
        s.cycle.set_doctrines([]);
        s.cycle.research_offers = vec![hub.clone()];
        let r = routines(&s);
        let only_switch: Vec<&Routine> = r
            .half
            .iter()
            .filter(|x| x.lacks == vec![Lack::Switch])
            .collect();
        for x in &only_switch {
            assert!(x
                .fixes
                .iter()
                .any(|f| f.from.spot == Spot::Offer && f.from.id == hub));
        }
        let marks = &r.offers.iter().find(|(id, _)| *id == hub).unwrap().1;
        assert_eq!(
            marks
                .iter()
                .filter(|m| m.kind == MarkKind::Complete)
                .count(),
            only_switch.len()
        );
    }
}
