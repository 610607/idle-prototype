//! 本局套路的视图：把 `mech::routine` 推导出的结果翻成名字和文字。网页的研究面板和文字版的
//! 局面都读它；判断全在机制层，这里只取数、起名字。

use serde::Serialize;

use crate::client::view::{tag_chip, TagChip};
use crate::data::{content, Tag};
use crate::mech::routine::{self, Giver, Kind, Lack, MarkKind, Need, Origin, Routine, Spot};
use crate::mech::state::GameState;
use crate::t;

/// 一个来源：哪样东西、谁带着、在哪。
#[derive(Serialize, Clone, Debug)]
pub struct SourceView {
    /// skill / trait / item / doctrine。
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub icon: String,
    /// 带着它的队员或候选人（学说、仓库里的装备没有）。
    pub who: Option<String>,
    /// squad / roster / stash / held / offer / candidate。
    pub at: String,
    /// 要敌人身上先有这个标签才转得出来。
    pub need: Option<TagChip>,
    /// 先挨上，再转给敌人。
    pub relay: bool,
    /// 拼好的一行（“谁·什么”），文字版和窄屏用。
    pub label: String,
}

/// 反应的一边：哪个标签、我方谁给、哪些敌人自带。
#[derive(Serialize, Clone, Debug)]
pub struct SideView {
    pub tag: TagChip,
    pub givers: Vec<SourceView>,
    /// 我方给的，同一个人的并成一句。
    pub grouped: Vec<String>,
    /// 自带这个标签的敌人（名字）。
    pub foes: Vec<String>,
}

/// 还缺的一样：缺哪个标签（缺的是反应表时为空），和一句话。
#[derive(Serialize, Clone, Debug)]
pub struct LackView {
    pub tag: Option<TagChip>,
    pub text: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct FixView {
    /// 补的是哪个缺口（短句）。
    pub lack: String,
    pub source: SourceView,
}

/// 一条套路（也是图鉴的一项）。
#[derive(Serialize, Clone, Debug)]
pub struct RoutineEntry {
    pub id: String,
    /// 见过才有名字，之前是“？？？”。
    pub name: String,
    pub seen: bool,
    /// 见过是效果，之前是传闻。
    pub text: String,
    pub total: u32,
    pub this_cycle: u32,
    pub a: SideView,
    pub b: SideView,
    pub switch: Vec<SourceView>,
    pub boosts: Vec<SourceView>,
    /// 在加强它的，同一个人（同一处）的并成一句。
    pub boosts_grouped: Vec<String>,
    /// 凑得齐它的小队（名字）。
    pub squads: Vec<String>,
    /// 还缺什么。
    pub lacks: Vec<LackView>,
    pub fixes: Vec<FixView>,
}

#[derive(Serialize, Clone, Debug)]
pub struct MarkView {
    /// complete / boost。
    pub kind: MarkKind,
    pub reaction: String,
    /// “补全：短路”“加强：锁定”（没见过的反应写两个标签）。
    pub label: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct OfferMarks {
    pub id: String,
    pub marks: Vec<MarkView>,
}

#[derive(Serialize, Clone, Debug)]
pub struct CandidateMarks {
    pub id: u32,
    pub marks: Vec<MarkView>,
}

/// 本局套路。
#[derive(Serialize, Clone, Debug, Default)]
pub struct RoutineView {
    /// 反应表开着没有。
    pub open: bool,
    /// 能开反应表的学说（没开时提示去研究它）。
    pub openers: Vec<String>,
    /// 现在的编队凑得齐的。
    pub formed: Vec<RoutineEntry>,
    /// 差一半的：缺什么、谁能补上。
    pub half: Vec<RoutineEntry>,
    /// 其余的反应（图鉴）。
    pub rest: Vec<RoutineEntry>,
    /// 研究三选一的牌上的标记。
    pub offers: Vec<OfferMarks>,
    /// 候选人身上的标记。
    pub candidates: Vec<CandidateMarks>,
}

fn thing_name(kind: Kind, id: &str) -> (String, String) {
    let c = content();
    let pick = |n: Option<(&String, &String)>| {
        n.map(|(a, b)| (a.clone(), b.clone()))
            .unwrap_or_else(|| (id.to_string(), String::new()))
    };
    match kind {
        Kind::Skill => pick(c.skills.get(id).map(|x| (&x.name, &x.icon))),
        Kind::Trait => pick(c.traits.get(id).map(|x| (&x.name, &x.icon))),
        Kind::Item => pick(c.equip(id).map(|x| (&x.name, &x.icon))),
        Kind::Doctrine => pick(c.doctrine(id).map(|x| (&x.name, &x.icon))),
        Kind::Enemy => pick(c.enemies.get(id).map(|x| (&x.name, &x.icon))),
        Kind::Weather => c
            .modifier(id)
            .map(|x| (x.name.clone(), String::new()))
            .unwrap_or_else(|| (id.to_string(), String::new())),
    }
}

/// 东西的名字，要先有什么时带上说明。
fn with_need(name: &str, need: Need) -> String {
    match need {
        Need::Nothing => name.to_string(),
        Need::Tag { tag } => t!("view.routine.need.tag", src = name, tag = tag.name()),
        Need::Taken => t!("view.routine.need.taken", src = name),
    }
}

/// “谁·什么”：`thing` 可以是一样，也可以是同一个人身上的几样。
fn placed(at: &str, who: Option<&str>, thing: &str) -> String {
    let w = who.unwrap_or_default();
    match at {
        "squad" => t!("view.routine.src.squad", who = w, thing = thing),
        "roster" => t!("view.routine.src.roster", who = w, thing = thing),
        "stash" => t!("view.routine.src.stash", thing = thing),
        "held" => t!("view.routine.src.held", thing = thing),
        "offer" => t!("view.routine.src.offer", thing = thing),
        "candidate" => t!("view.routine.src.candidate", who = w, thing = thing),
        _ => thing.to_string(),
    }
}

fn source(state: &GameState, o: &Origin, need: Need) -> SourceView {
    let cy = &state.cycle;
    let (name, icon) = thing_name(o.kind, &o.id);
    let op_name = |id: u32| cy.operative(id).map(|x| x.persona().name.render());
    let (at, who) = match &o.spot {
        Spot::Squad { op, .. } => ("squad", op_name(*op)),
        Spot::Roster { op } => ("roster", op_name(*op)),
        Spot::Stash => ("stash", None),
        Spot::Held => ("held", None),
        Spot::Offer => ("offer", None),
        Spot::Candidate { candidate } => (
            "candidate",
            cy.candidate(*candidate)
                .map(|c| cy.candidate_op(c).persona().name.render()),
        ),
        Spot::Foe => ("foe", None),
    };
    let label = placed(at, who.as_deref(), &with_need(&name, need));
    SourceView {
        kind: o.kind,
        id: o.id.clone(),
        name,
        icon,
        who,
        at: at.to_string(),
        need: match need {
            Need::Tag { tag } => Some(tag_chip(tag)),
            _ => None,
        },
        relay: need == Need::Taken,
        label,
    }
}

/// 同一个人（或同一处）给的几样并成一句：“梁晓光·震击盾撞、警戒掩护”。
fn grouped(givers: &[SourceView]) -> Vec<String> {
    let mut keys: Vec<(&str, Option<&str>)> = Vec::new();
    for g in givers {
        let k = (g.at.as_str(), g.who.as_deref());
        if !keys.contains(&k) {
            keys.push(k);
        }
    }
    keys.into_iter()
        .map(|(at, who)| {
            let things: Vec<String> = givers
                .iter()
                .filter(|g| g.at == at && g.who.as_deref() == who)
                .map(|g| match (&g.need, g.relay) {
                    (Some(t), _) => t!("view.routine.need.tag", src = g.name, tag = t.name),
                    (None, true) => t!("view.routine.need.taken", src = g.name),
                    (None, false) => g.name.clone(),
                })
                .collect();
            placed(at, who, &things.join(&t!("view.routine.sep_things")))
        })
        .collect()
}

fn side(state: &GameState, tag: Tag, givers: &[Giver]) -> SideView {
    let ours: Vec<SourceView> = givers
        .iter()
        .filter(|g| g.from.spot != Spot::Foe)
        .map(|g| source(state, &g.from, g.need))
        .collect();
    SideView {
        tag: tag_chip(tag),
        grouped: grouped(&ours),
        givers: ours,
        foes: givers
            .iter()
            .filter(|g| g.from.spot == Spot::Foe)
            .map(|g| thing_name(g.from.kind, &g.from.id).0)
            .collect(),
    }
}

fn lack_view(l: Lack, openers: &[String]) -> LackView {
    match l {
        Lack::Tag { tag } => LackView {
            tag: Some(tag_chip(tag)),
            text: t!("view.routine.lack.tag", tag = tag.name()),
        },
        Lack::Switch => LackView {
            tag: None,
            text: t!(
                "view.routine.lack.switch",
                names = openers.join(&t!("view.routine.sep"))
            ),
        },
    }
}

/// 一个反应在图鉴里的样子（名字、说明、次数），套路的两边先空着。
fn entry(state: &GameState, id: &str, a: Tag, b: Tag) -> RoutineEntry {
    let c = content();
    let r = c.reaction(id);
    let total = state.org.codex.get(id).copied().unwrap_or(0);
    let seen = total > 0;
    RoutineEntry {
        id: id.to_string(),
        name: match r {
            Some(r) if seen => r.name.clone(),
            _ => t!("view.codex.unseen"),
        },
        seen,
        text: r
            .map(|r| if seen { r.desc.clone() } else { r.hint.clone() })
            .unwrap_or_default(),
        total,
        this_cycle: state.cycle.reactions.get(id).copied().unwrap_or(0),
        a: side(state, a, &[]),
        b: side(state, b, &[]),
        switch: vec![],
        boosts: vec![],
        boosts_grouped: vec![],
        squads: vec![],
        lacks: vec![],
        fixes: vec![],
    }
}

fn routine_entry(state: &GameState, x: &Routine, openers: &[String]) -> RoutineEntry {
    let cy = &state.cycle;
    let boosts: Vec<SourceView> = x
        .boosts
        .iter()
        .map(|o| source(state, o, Need::Nothing))
        .collect();
    RoutineEntry {
        a: side(state, x.a, &x.givers_a),
        b: side(state, x.b, &x.givers_b),
        switch: x
            .switch
            .iter()
            .map(|o| source(state, o, Need::Nothing))
            .collect(),
        boosts_grouped: grouped(&boosts),
        boosts,
        squads: x
            .squads
            .iter()
            .filter_map(|s| cy.squad(*s).map(|s| s.name.render()))
            .collect(),
        lacks: x.lacks.iter().map(|l| lack_view(*l, openers)).collect(),
        fixes: x
            .fixes
            .iter()
            .map(|f| FixView {
                lack: match f.lack {
                    Lack::Tag { tag } => tag.name(),
                    Lack::Switch => t!("view.routine.fix.switch"),
                },
                source: source(state, &f.from, Need::Nothing),
            })
            .collect(),
        ..entry(state, &x.reaction, x.a, x.b)
    }
}

/// 反应的名字：见过的写名字，没见过的写它的两个标签。
pub(crate) fn reaction_name(state: &GameState, id: &str) -> String {
    let c = content();
    let seen = state.org.codex.get(id).copied().unwrap_or(0) > 0;
    match c.reaction(id) {
        Some(r) if seen => r.name.clone(),
        Some(r) => {
            let (a, b) = r.pair();
            t!("view.routine.pair", a = a.name(), b = b.name())
        }
        None => id.to_string(),
    }
}

fn mark(state: &GameState, m: &routine::Mark) -> MarkView {
    let name = reaction_name(state, &m.reaction);
    MarkView {
        kind: m.kind,
        reaction: m.reaction.clone(),
        label: match m.kind {
            MarkKind::Complete => t!("view.routine.mark.complete", name = name),
            MarkKind::Boost => t!("view.routine.mark.boost", name = name),
        },
    }
}

pub fn routine_view(state: &GameState) -> RoutineView {
    let c = content();
    let r = routine::routines(state);
    let openers: Vec<String> = routine::openers()
        .iter()
        .filter_map(|id| c.doctrine(id).map(|d| d.name.clone()))
        .collect();
    let formed: Vec<RoutineEntry> = r
        .formed
        .iter()
        .map(|x| routine_entry(state, x, &openers))
        .collect();
    let half: Vec<RoutineEntry> = r
        .half
        .iter()
        .map(|x| routine_entry(state, x, &openers))
        .collect();
    let rest = c
        .reactions
        .iter()
        .filter(|x| !r.formed.iter().chain(&r.half).any(|y| y.reaction == x.id))
        .map(|x| {
            let (a, b) = x.pair();
            entry(state, &x.id, a, b)
        })
        .collect();
    RoutineView {
        open: r.open,
        openers,
        formed,
        half,
        rest,
        offers: r
            .offers
            .iter()
            .map(|(id, ms)| OfferMarks {
                id: id.clone(),
                marks: ms.iter().map(|m| mark(state, m)).collect(),
            })
            .collect(),
        candidates: r
            .candidates
            .iter()
            .map(|(id, ms)| CandidateMarks {
                id: *id,
                marks: ms.iter().map(|m| mark(state, m)).collect(),
            })
            .collect(),
    }
}
