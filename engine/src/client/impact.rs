//! 研究三选一每张牌“对现在的队伍有什么影响”的视图：把 `mech::impact` 算出的前后读数和原因翻成
//! 文字。网页打开研究页时取（`Engine::research_impact`），文字版接在菜单的牌后面。判断全在机制层。

use serde::Serialize;

use crate::client::routine::reaction_name;
use crate::data::{board, content};
use crate::mech::impact::{self, Change, Combo, Idle, Reading};
use crate::mech::routine::{self, Unmet};
use crate::mech::state::GameState;
use crate::t;

/// 一张牌对一支小队的一句话。
#[derive(Serialize, Clone, Debug)]
pub struct ImpactLine {
    pub squad: String,
    /// 牌上的一句：“一队打 H7：打完掉血 40 → 25”，或者用不上的原因。
    pub text: String,
    /// 变化最明显的读数（没变时没有）。
    pub change: Option<Change>,
    /// 选完以后的对比条：“一队：打完掉血 从 40 到 25”（没变时没有）。
    pub delta: Option<String>,
}

/// 套路上的一句和它说的反应（同一类的几种并成一句，补一半的每种一句）。
#[derive(Serialize, Clone, Debug)]
pub struct ComboLine {
    /// lights / half / boost。
    pub kind: String,
    /// 反应 id。
    pub reactions: Vec<String>,
    /// 反应的名字（没见过的写两个标签）。
    pub names: Vec<String>,
    pub text: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct OfferImpactView {
    pub id: String,
    pub lines: Vec<ImpactLine>,
    pub combos: Vec<ComboLine>,
    /// 对哪支小队都没影响，套路上也没有：牌上要明说“现在的队伍用不上”。
    pub idle: bool,
}

/// 研究三选一每张牌的影响；没有待选的牌时为空。
#[derive(Serialize, Clone, Debug, Default)]
pub struct ImpactView {
    pub offers: Vec<OfferImpactView>,
    /// 一支有人的小队都没有时的一句。
    pub none: Option<String>,
}

fn value(r: Reading, n: i64) -> String {
    match r {
        Reading::Win if n > 0 => t!("view.impact.val.won"),
        Reading::Win => t!("view.impact.val.lost"),
        Reading::Lost => t!("view.impact.val.hp", n = n),
        Reading::HpPct => t!("view.impact.val.pct", n = n),
        Reading::Rounds => t!("view.impact.val.rounds", n = n),
        Reading::Waves => t!("view.impact.val.waves", n = n),
        Reading::Reactions => t!("view.impact.val.times", n = n),
        Reading::Dealt => n.to_string(),
    }
}

fn reading_name(r: Reading) -> String {
    match r {
        Reading::Win => t!("view.impact.reading.win"),
        Reading::Waves => t!("view.impact.reading.waves"),
        Reading::Lost => t!("view.impact.reading.lost"),
        Reading::HpPct => t!("view.impact.reading.hp_pct"),
        Reading::Rounds => t!("view.impact.reading.rounds"),
        Reading::Dealt => t!("view.impact.reading.dealt"),
        Reading::Reactions => t!("view.impact.reading.reactions"),
    }
}

fn idle_text(state: &GameState, squad: &str, tile: &str, why: Idle) -> String {
    match why {
        Idle::NoFight => t!("view.impact.idle.no_fight", squad = squad),
        Idle::Steady => t!("view.impact.idle.steady", squad = squad, tile = tile),
        Idle::Quiet => t!("view.impact.idle.quiet", squad = squad, tile = tile),
        Idle::Unmet(Unmet::Tag { tag }) => {
            t!("view.impact.idle.tag", squad = squad, tag = tag.name())
        }
        Idle::Unmet(Unmet::AnyTag) => t!("view.impact.idle.any_tag", squad = squad),
        Idle::Unmet(Unmet::Pair) => t!("view.impact.idle.pair", squad = squad),
        Idle::Unmet(Unmet::Switch) => {
            let c = content();
            let names: Vec<String> = routine::openers()
                .iter()
                .filter(|id| !state.cycle.holds_doctrine(id))
                .filter_map(|id| c.doctrine(id).map(|d| d.name.clone()))
                .collect();
            t!(
                "view.impact.idle.switch",
                squad = squad,
                names = names.join(&t!("view.routine.sep"))
            )
        }
    }
}

pub fn impact_view(state: &GameState) -> ImpactView {
    let cy = &state.cycle;
    let offers = impact::research(state);
    let none = (!offers.is_empty() && cy.manned_squads().next().is_none())
        .then(|| t!("view.impact.no_squad"));
    let offers = offers
        .into_iter()
        .map(|o| {
            let lines: Vec<ImpactLine> = o
                .squads
                .iter()
                .map(|x| {
                    let squad = cy
                        .squad(x.squad)
                        .map(|s| s.name.render())
                        .unwrap_or_default();
                    let tile = x.tile.map(board::label).unwrap_or_default();
                    let (text, delta) = match (x.change, x.idle) {
                        (Some(c), _) if c.reading == Reading::Win => (
                            t!(
                                if c.better {
                                    "view.impact.change.win"
                                } else {
                                    "view.impact.change.lose"
                                },
                                squad = squad,
                                tile = tile
                            ),
                            Some(t!(
                                "view.impact.delta.win",
                                squad = squad,
                                tile = tile,
                                before = value(c.reading, c.before),
                                after = value(c.reading, c.after)
                            )),
                        ),
                        (Some(c), _) => (
                            t!(
                                "view.impact.change.any",
                                squad = squad,
                                tile = tile,
                                reading = reading_name(c.reading),
                                before = value(c.reading, c.before),
                                after = value(c.reading, c.after)
                            ),
                            Some(t!(
                                "view.impact.delta.any",
                                squad = squad,
                                reading = reading_name(c.reading),
                                before = value(c.reading, c.before),
                                after = value(c.reading, c.after)
                            )),
                        ),
                        (None, Some(why)) => (idle_text(state, &squad, &tile, why), None),
                        (None, None) => (String::new(), None),
                    };
                    ImpactLine {
                        squad,
                        text,
                        change: x.change,
                        delta,
                    }
                })
                .collect();
            let combos = combo_lines(state, &o.combos);
            OfferImpactView {
                idle: combos.is_empty() && lines.iter().all(|l| l.change.is_none()),
                id: o.id,
                lines,
                combos,
            }
        })
        .collect();
    ImpactView { offers, none }
}

/// 套路上的几句：能点亮的并成一句，补一半的每种一句（说补哪个标签），加强的并成一句。
fn combo_lines(state: &GameState, combos: &[Combo]) -> Vec<ComboLine> {
    let sep = t!("view.impact.sep");
    let mut out = Vec::new();
    let group = |kind: &str, key: &str, ids: Vec<&String>| -> Option<ComboLine> {
        if ids.is_empty() {
            return None;
        }
        let names: Vec<String> = ids.iter().map(|id| reaction_name(state, id)).collect();
        Some(ComboLine {
            kind: kind.into(),
            reactions: ids.into_iter().cloned().collect(),
            text: t!(key, names = names.join(&sep)),
            names,
        })
    };
    let lights: Vec<&String> = combos
        .iter()
        .filter_map(|c| match c {
            Combo::Lights { reaction } => Some(reaction),
            _ => None,
        })
        .collect();
    out.extend(group("lights", "view.impact.combo.lights", lights));
    for c in combos {
        if let Combo::Half { reaction, tag } = c {
            let name = reaction_name(state, reaction);
            out.push(ComboLine {
                kind: "half".into(),
                reactions: vec![reaction.clone()],
                text: t!("view.impact.combo.half", name = name, tag = tag.name()),
                names: vec![name],
            });
        }
    }
    let boosts: Vec<&String> = combos
        .iter()
        .filter_map(|c| match c {
            Combo::Boost { reaction } => Some(reaction),
            _ => None,
        })
        .collect();
    out.extend(group("boost", "view.impact.combo.boost", boosts));
    out
}
