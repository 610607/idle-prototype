//! 研究三选一的每张牌对现在的队伍有什么影响（预演组，只读）：在局面的副本上假装学了它，对每支
//! 有人的小队打一场它眼下要打的仗，比较前后；再按本局套路（`mech::routine`）说它能补上或加强
//! 哪种反应；对哪支小队都没影响时，说缺什么。
//!
//! 每支小队打哪一仗：挂着路线的（下一趟要走的，跑一趟的优先），上一趟停下的那一格（墙），没停过就是路线上第一
//! 个要打的格；都没有就是领地边上派得出去的格子里最难打的一格（下一堵墙，学说的差别在那里才
//! 看得出）；再没有就是上一趟打的最后一格。打的时候人人满血、
//! 不带上一场留下的标签，只看学说本身。战斗是确定的，所以一场就是结论。
//!
//! 只在有待选的牌时算，不进视图（客户端单独取，像本局套路）。

use crate::kernel::geom::Cell;
use serde::Serialize;

use crate::data::board;
use crate::data::sentence::Sentence;
use crate::mech::battle;
use crate::mech::battle::report::{BattleReport, Side, UnitSpec};
use crate::mech::routes;
use crate::mech::routine::{self, Lack, MarkKind, Spot, Unmet};
use crate::mech::state::GameState;

/// 一场仗的读数。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fight {
    pub won: bool,
    pub waves_cleared: u8,
    pub total_waves: u8,
    /// 我方打完剩下的血，百分比。
    pub hp_pct: i32,
    /// 我方掉的血（各人生命上限减打完剩下的，加起来）。学说加了生命上限时，比百分比准。
    pub lost: i32,
    /// 我方打出的伤害。
    pub dealt: i32,
    pub rounds: u32,
    /// 起了几次反应。
    pub reactions: u32,
}

impl Fight {
    fn of(r: &BattleReport) -> Fight {
        let ally = || r.units.iter().filter(|u| u.side == Side::Ally);
        let (hp, max) = ally().fold((0, 0), |a, u| (a.0 + u.hp.max(0), a.1 + u.max_hp));
        Fight {
            won: r.won(),
            waves_cleared: r.waves_cleared,
            total_waves: r.total_waves,
            hp_pct: if max > 0 { hp * 100 / max } else { 0 },
            lost: max - hp,
            dealt: ally().map(|u| u.dealt).sum(),
            rounds: r.rounds,
            reactions: r.reactions.iter().map(|(_, n)| *n).sum(),
        }
    }
}

/// 变化最明显的那一项读数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// 打不打得赢（前后的值是 0 或 1）。
    Win,
    /// 打不赢时能打掉几波。
    Waves,
    /// 打完掉的血。
    Lost,
    /// 打完剩下的血，百分比（掉的血一样、生命上限变了时）。
    HpPct,
    /// 打几个回合。
    Rounds,
    /// 打出的伤害。
    Dealt,
    /// 起了几次反应。
    Reactions,
}

/// 变了的那一项：前后的值，和变好还是变坏。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub reading: Reading,
    pub before: i64,
    pub after: i64,
    pub better: bool,
}

/// 两场之间变化最明显的读数：输赢变了先说输赢；都输时打掉的波数变了先说波数；其余的（掉血、
/// 回合、伤害、反应次数）挑变化比例最大的一项（同样大取前面的）。都没变时没有。剩下的血看掉了
/// 多少、不看百分比：加生命上限的学说会让百分比变低；只有别的都没变时才看百分比。
///
/// `gain` 为真时这次改动只加不减（[`pure_gain`]）：只从变好的读数里挑，一项都没变好就没有头条。
/// 只加不减的改动在确定的战斗里也会让某一项读数偶然变差（多扛几下、出手的先后挪了一格，打出的
/// 伤害反而少了），那是次要读数的抖动，不是这次改动的方向，报成“变差”会误导（issue 5）。
pub fn headline(a: &Fight, b: &Fight, gain: bool) -> Option<Change> {
    let ch = |reading, before: i64, after: i64, up_is_good: bool| {
        (before != after)
            .then_some(Change {
                reading,
                before,
                after,
                better: (after > before) == up_is_good,
            })
            .filter(|c| !gain || c.better)
    };
    if a.won != b.won {
        return ch(Reading::Win, a.won as i64, b.won as i64, true);
    }
    if !a.won && a.waves_cleared != b.waves_cleared {
        return ch(
            Reading::Waves,
            a.waves_cleared as i64,
            b.waves_cleared as i64,
            true,
        );
    }
    let mut rest = vec![
        ch(Reading::Dealt, a.dealt as i64, b.dealt as i64, true),
        ch(
            Reading::Reactions,
            a.reactions as i64,
            b.reactions as i64,
            true,
        ),
    ];
    // Won: the sooner the better. Lost: holding out longer is better. The blood lost counts while
    // somebody is left standing (a wiped squad lost all of it, more with more health).
    rest.insert(
        0,
        ch(Reading::Rounds, a.rounds as i64, b.rounds as i64, !a.won),
    );
    let standing = a.hp_pct > 0 && b.hp_pct > 0;
    if a.won || standing {
        rest.insert(0, ch(Reading::Lost, a.lost as i64, b.lost as i64, false));
    }
    // Largest relative change, in basis points of the reading before.
    let size = |c: &Change| (c.after - c.before).abs() * 10_000 / c.before.abs().max(1);
    rest.into_iter()
        .flatten()
        .fold(None, |best: Option<Change>, c| match best {
            Some(b) if size(&b) >= size(&c) => Some(b),
            _ => Some(c),
        })
        .or_else(|| ch(Reading::HpPct, a.hp_pct as i64, b.hp_pct as i64, true))
}

/// 一组句式（学说、装备、特质的效果）是不是“只加不减”：每一句都没有代价、只对自己这边，做的
/// 每一步都是给自己这边加东西——属性只加不减、自己出手的伤害修正为正、给自己人治疗、给自己人加
/// 护盾。挂标签、转化、开关规则这类会和别的东西碰出不同结果的，不算（说不准是加是减）。只读
/// 句式的结构，不认内容 id。
pub fn pure_gain(effects: &[Sentence]) -> bool {
    use crate::data::condition::Qty;
    use crate::data::sentence::{Cost, Modifier, Outcome, Rel, Who};
    let ours = |r: &Rel| matches!(r, Rel::Main | Rel::Own | Rel::AllAllies);
    let step = |o: &Outcome| match o {
        Outcome::Modify(Modifier::Stats {
            hp,
            atk,
            def,
            spd,
            pp,
        }) => {
            let v = [*hp, *atk, *def, *spd, *pp];
            v.iter().all(|x| *x >= 0) && v.iter().any(|x| *x > 0)
        }
        Outcome::Modify(Modifier::Damage { bp, .. }) => *bp > 0,
        Outcome::Heal { bp, to, .. } => *bp > 0 && ours(to),
        Outcome::Add {
            q: Qty::Shield,
            n,
            bp,
            to,
            ..
        } => *n >= 0 && *bp >= 0 && (*n > 0 || *bp > 0) && ours(to),
        _ => false,
    };
    !effects.is_empty()
        && effects.iter().all(|s| {
            matches!(s.who, Who::Own | Who::Side)
                && s.cost == Cost::default()
                && !s.then.is_empty()
                && s.then.iter().all(step)
        })
}

/// 对一支小队没影响的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "idle", rename_all = "snake_case")]
pub enum Idle {
    /// 找不到它要打的仗。
    NoFight,
    /// 按句式缺一样东西（`routine::unmet`）。
    Unmet(Unmet),
    /// 这一仗本来就拿得下，读数一点没变。
    Steady,
    /// 这一仗里它没起作用。
    Quiet,
    /// 只加不减的改动，这一仗的读数有变化，但没有一项变好（次要读数的抖动，不报成变差）。
    NoGain,
}

/// 一张牌对一支小队的影响。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SquadImpact {
    pub squad: u32,
    /// 拿来比的那一仗打哪一格。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Cell>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<Fight>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<Fight>,
    /// 变化最明显的读数；没变时没有，原因在 `idle`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle: Option<Idle>,
}

/// 套路上的影响。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Combo {
    /// 拿到它能多点亮一种反应（它补的是反应表的开关，或者两半都有了只差它）。
    Lights { reaction: String },
    /// 它补上这种反应缺的那一半（这个标签）。
    Half {
        reaction: String,
        tag: crate::data::Tag,
    },
    /// 它加强一种已经成形的反应。
    Boost { reaction: String },
}

/// 一张牌的影响。
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OfferImpact {
    /// 学说 id。
    pub id: String,
    /// 每支有人的小队，按小队编号。
    pub squads: Vec<SquadImpact>,
    pub combos: Vec<Combo>,
}

/// 研究三选一每张牌的影响，按牌的顺序；没有待选的牌时为空。不动 `state`。
pub fn research(state: &GameState) -> Vec<OfferImpact> {
    let cy = &state.cycle;
    if cy.research_offers.is_empty() {
        return vec![];
    }
    let fight = |st: &GameState, tile: Cell, party: &[UnitSpec]| {
        Fight::of(&battle::simulate(&routes::route_battle(
            st, party, tile, false,
        )))
    };
    // Each squad's fight and how it goes now. Of several candidates (the squad has nothing set),
    // the hardest: the next wall, where a doctrine shows.
    let mut squads: Vec<(u32, Option<Cell>, Vec<UnitSpec>)> = Vec::new();
    let mut before: Vec<Option<Fight>> = Vec::new();
    for s in cy.manned_squads() {
        let party: Vec<UnitSpec> = cy
            .squad_fighters(s.id)
            .map(|o| crate::mech::unit::fielded(cy, o))
            .collect();
        let hardest = targets(state, s.id)
            .into_iter()
            .map(|t| (t, fight(state, t, &party)))
            .min_by_key(|(t, f)| {
                (
                    f.won,
                    f.waves_cleared,
                    std::cmp::Reverse(f.lost),
                    std::cmp::Reverse(f.rounds),
                    *t,
                )
            });
        squads.push((s.id, hardest.as_ref().map(|h| h.0), party));
        before.push(hardest.map(|h| h.1));
    }
    let r = routine::routines(state);
    cy.research_offers
        .iter()
        .map(|id| {
            let mut copy = state.scratch();
            copy.trace = None;
            copy.cycle.hold_doctrine(id);
            let gain = crate::data::content()
                .def(id)
                .is_some_and(|d| pure_gain(&d.given_passives().cloned().collect::<Vec<_>>()));
            let squads = squads
                .iter()
                .zip(&before)
                .map(|((sq, tile, party), b)| {
                    let after = tile.map(|t| fight(&copy, t, party));
                    let change = match (b, &after) {
                        (Some(b), Some(a)) => headline(b, a, gain),
                        _ => None,
                    };
                    let idle = match (&change, b) {
                        (Some(_), _) => None,
                        (None, None) => Some(Idle::NoFight),
                        // Readings moved, none for the better: a pure gain says so, not "worse".
                        (None, Some(b)) if gain && after.as_ref().is_some_and(|a| a != b) => {
                            Some(Idle::NoGain)
                        }
                        (None, Some(b)) => Some(
                            routine::unmet(state, *sq, id)
                                .map(Idle::Unmet)
                                .unwrap_or(if b.won { Idle::Steady } else { Idle::Quiet }),
                        ),
                    };
                    SquadImpact {
                        squad: *sq,
                        tile: *tile,
                        before: b.clone(),
                        after,
                        change,
                        idle,
                    }
                })
                .collect();
            OfferImpact {
                id: id.clone(),
                squads,
                combos: combos(&r, id),
            }
        })
        .collect()
}

/// 这张牌在本局套路上的影响：补全差一半的（缺的是标签就说补上哪一半），加强成形的。
fn combos(r: &routine::Routines, id: &str) -> Vec<Combo> {
    let Some((_, marks)) = r.offers.iter().find(|(o, _)| o == id) else {
        return vec![];
    };
    marks
        .iter()
        .map(|m| match m.kind {
            MarkKind::Boost => Combo::Boost {
                reaction: m.reaction.clone(),
            },
            MarkKind::Complete => {
                let tag = r
                    .half
                    .iter()
                    .find(|x| x.reaction == m.reaction)
                    .and_then(|x| {
                        x.fixes.iter().find_map(|f| match f.lack {
                            Lack::Tag { tag } if f.from.spot == Spot::Offer && f.from.id == id => {
                                Some(tag)
                            }
                            _ => None,
                        })
                    });
                match tag {
                    Some(tag) => Combo::Half {
                        reaction: m.reaction.clone(),
                        tag,
                    },
                    None => Combo::Lights {
                        reaction: m.reaction.clone(),
                    },
                }
            }
        })
        .collect()
}

/// 一格挨着自己没告急的地（出击 1 趟一步就到）。
fn next_door(cy: &crate::mech::state::Cycle, i: Cell) -> bool {
    !cy.is_owned(i) && board::neighbors(i).any(|n| cy.is_owned(n) && !cy.is_alert(n))
}

/// 一格眼下有没有仗可打：没清掉、看得见、有敌人。
fn fightable(state: &GameState, i: Cell) -> bool {
    let cy = &state.cycle;
    let t = cy.tile(i);
    !routes::cleared(cy, i) && t.revealed() && !t.waves.is_empty()
}

/// 小队 `squad` 眼下可能要打的仗在哪几格（见文件头）：路线是一格；什么都没定时是领地
/// 边上派得出去的每一格（`research` 取其中最难的一场）；再没有就是上一趟打的最后一格。
pub fn targets(state: &GameState, squad: u32) -> Vec<Cell> {
    let cy = &state.cycle;
    let Some(s) = cy.squad(squad) else {
        return vec![];
    };
    let route = s.next_route();
    if !route.is_empty() {
        let wall = s
            .trip
            .as_ref()
            .or(s.last.as_ref())
            .and_then(|t| t.stopped_at)
            .filter(|&t| fightable(state, t));
        if let Some(t) = wall.or_else(|| route.iter().copied().find(|&t| fightable(state, t))) {
            return vec![t];
        }
    }
    let next: Vec<Cell> = board::all()
        .filter(|&i| fightable(state, i) && next_door(cy, i))
        .collect();
    if !next.is_empty() {
        return next;
    }
    s.trip
        .as_ref()
        .or(s.last.as_ref())
        .and_then(|t| t.inputs.last())
        .map(|(t, _)| *t)
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mech::sim::{choose_map, new_game};

    fn started(seed: u64) -> GameState {
        let mut s = new_game(seed, 1_000_000_000 - 1_000_000_000 % 3600, "test");
        choose_map(&mut s, 0).unwrap();
        s
    }

    #[test]
    fn nothing_to_say_without_offers() {
        let s = started(3);
        assert!(research(&s).is_empty());
    }

    /// 每张牌、每支有人的小队都有一句：要么有变化，要么说为什么没有；算的时候不动局面。
    #[test]
    fn every_offer_says_something_for_every_squad() {
        let mut shown = 0;
        for seed in 0..4u64 {
            let mut s = started(seed);
            s.cycle.research_offers = crate::data::content()
                .doctrines
                .iter()
                .map(|d| d.id.clone())
                .collect();
            let before = serde_json::to_string(&s.cycle.held_doctrines()).unwrap();
            let out = research(&s);
            assert_eq!(out.len(), s.cycle.research_offers.len());
            let manned = s.cycle.manned_squads().count();
            for o in &out {
                assert_eq!(o.squads.len(), manned, "{}", o.id);
                for x in &o.squads {
                    assert!(x.change.is_some() != x.idle.is_some(), "{}: {x:?}", o.id);
                }
            }
            assert_eq!(
                serde_json::to_string(&s.cycle.held_doctrines()).unwrap(),
                before
            );
            // A flat stat doctrine shows on the numbers (where the hardest fight is not already
            // a walkover: with the reactions always on, some starts have none that is close).
            let stats = crate::data::content()
                .doctrines
                .iter()
                .find(|d| {
                    crate::data::content()
                        .def(&d.id)
                        .unwrap()
                        .given_passives()
                        .all(|e| crate::mech::attrs::Mod::of_effect(e).is_some())
                })
                .unwrap();
            let o = out.iter().find(|o| o.id == stats.id).unwrap();
            shown += o.squads.iter().any(|x| x.change.is_some()) as u32;
        }
        assert!(
            shown >= 2,
            "a stat doctrine shows on the numbers: {shown} of 4"
        );
    }

    /// 只加不减（按句式认出来的，不点名）的学说放进研究三选一：在几局随机地图和每个内置场景
    /// 上，每支小队、它眼下可能要打的每一格，头条都不是“变差”（issue 5：选了纯增益条令，对比条
    /// 却标红）。也照查只加不减的装备给空着手的人穿上。
    #[test]
    fn a_pure_gain_is_never_reported_worse() {
        let c = crate::data::content();
        let gains: Vec<String> = c
            .doctrines
            .iter()
            .filter(|d| {
                pure_gain(
                    &crate::data::content()
                        .def(&d.id)
                        .unwrap()
                        .given_passives()
                        .cloned()
                        .collect::<Vec<_>>(),
                )
            })
            .map(|d| d.id.clone())
            .collect();
        // Every flat stat doctrine with no minus in it is one (the classifier reads structure).
        for d in &c.doctrines {
            let flat = crate::data::content()
                .def(&d.id)
                .unwrap()
                .given_passives()
                .all(|e| {
                    matches!(crate::mech::attrs::Mod::of_effect(e),
                    Some(crate::mech::attrs::Mod::Add { hp, atk, def, spd, pp })
                        if [hp, atk, def, spd, pp].iter().all(|x| *x >= 0))
                });
            if flat {
                assert!(gains.contains(&d.id), "{} is a flat gain", d.id);
            }
        }
        assert!(gains.len() >= 3, "{gains:?}");
        let items: Vec<&str> = c
            .equipment
            .iter()
            .filter(|e| {
                pure_gain(
                    &crate::data::content()
                        .def(&e.id)
                        .unwrap()
                        .given_passives()
                        .cloned()
                        .collect::<Vec<_>>(),
                )
            })
            .map(|e| e.id.as_str())
            .collect();
        let mut states: Vec<(String, GameState)> = (0..6u64)
            .map(|seed| (format!("seed {seed}"), started(seed)))
            .collect();
        for name in crate::data::scene::names() {
            let s = crate::mech::scene::build_named(name, 1_000_000_000, "test").unwrap();
            states.push((name.to_string(), s));
        }
        let mut compared = 0;
        for (name, mut s) in states {
            if s.cycle.map.is_none() {
                continue;
            }
            // Through the card itself (what the client shows).
            s.cycle.research_offers = gains.clone();
            for o in research(&s) {
                for x in &o.squads {
                    if let Some(ch) = x.change {
                        assert!(ch.better, "{name}: {} reported worse: {x:?}", o.id);
                    }
                }
            }
            // Every fight a squad may face, not only the hardest one the card compares.
            let cy = &s.cycle;
            for sq in cy.manned_squads() {
                let party: Vec<UnitSpec> = cy
                    .squad_fighters(sq.id)
                    .map(|o| crate::mech::unit::fielded(cy, o))
                    .collect();
                for t in targets(&s, sq.id) {
                    let fight = |st: &GameState, party: &[UnitSpec]| {
                        Fight::of(&battle::simulate(&routes::route_battle(
                            st, party, t, false,
                        )))
                    };
                    let before = fight(&s, &party);
                    for id in &gains {
                        let mut copy = s.clone();
                        copy.cycle.hold_doctrine(id);
                        let after = fight(&copy, &party);
                        if let Some(ch) = headline(&before, &after, true) {
                            assert!(ch.better, "{name} {id} at {t}: {ch:?}");
                        }
                        compared += 1;
                    }
                    // A pure-gain item on whoever has empty hands.
                    for item in &items {
                        let mut copy = s.clone();
                        let Some(op) = copy
                            .cycle
                            .member_ops(sq.id)
                            .find(|o| copy.cycle.equipment(o).is_none())
                            .map(|o| o.id.0)
                        else {
                            continue;
                        };
                        let it = copy.cycle.stash(item);
                        assert!(copy.cycle.equip(op, Some(it)).is_ok());
                        let p2: Vec<UnitSpec> = copy
                            .cycle
                            .squad_fighters(sq.id)
                            .map(|o| crate::mech::unit::fielded(&copy.cycle, o))
                            .collect();
                        let after = fight(&copy, &p2);
                        if let Some(ch) = headline(&before, &after, true) {
                            assert!(ch.better, "{name} {item} at {t}: {ch:?}");
                        }
                        compared += 1;
                    }
                }
            }
        }
        assert!(compared > 50, "{compared}");
    }

    /// issue 5 的原样：研究页的复合护板那一类（只加生命和防御），对比条不报变差。没有守卫时，同一
    /// 对读数里会挑出一项变差的次要读数。
    #[test]
    fn the_guard_drops_a_worse_minor_reading() {
        let wiped = Fight {
            won: false,
            waves_cleared: 0,
            total_waves: 1,
            hp_pct: 0,
            lost: 300,
            dealt: 259,
            rounds: 8,
            reactions: 0,
        };
        let sturdier = Fight {
            dealt: 218,
            rounds: 9,
            lost: 340,
            ..wiped.clone()
        };
        assert!(!headline(&wiped, &sturdier, false).unwrap().better);
        let c = headline(&wiped, &sturdier, true).unwrap();
        assert!(c.better);
        assert_eq!(c.reading, Reading::Rounds);
        let only_worse = Fight {
            rounds: 8,
            ..sturdier.clone()
        };
        assert_eq!(headline(&wiped, &only_worse, true), None);
    }

    #[test]
    fn the_headline_is_the_win_first() {
        let lost = Fight {
            won: false,
            waves_cleared: 1,
            total_waves: 2,
            hp_pct: 0,
            lost: 100,
            dealt: 40,
            rounds: 9,
            reactions: 0,
        };
        let won = Fight {
            won: true,
            hp_pct: 30,
            lost: 70,
            waves_cleared: 2,
            ..lost.clone()
        };
        assert_eq!(headline(&lost, &won, false).unwrap().reading, Reading::Win);
        assert!(headline(&lost, &won, false).unwrap().better);
        assert_eq!(headline(&won, &won, false), None);
        let more = Fight {
            lost: 50,
            ..won.clone()
        };
        let c = headline(&won, &more, false).unwrap();
        assert_eq!((c.reading, c.before, c.after), (Reading::Lost, 70, 50));
        assert!(c.better);
    }
}
