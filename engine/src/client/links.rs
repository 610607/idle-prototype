//! 反应图鉴的“现有已知联动”和地块上的标签、反应（docs/design-v2-one-vocabulary.md）。
//!
//! 只列这一局玩家已经知道的东西带着什么标签：开了的和已经建成的建筑、揭开的地块的旧址、手里的
//! 队员和学说、揭开了的敌格上的敌人、这一局的气候。不替玩家算数值收益，也不判断该选哪个：
//! 一条反应的两边各有人带时说“凑得出”，缺一边时说缺哪边，就这么多。
//!
//! 是词条查询（`client::glossary`）的一部分：不进存档、不进视图。

use crate::kernel::geom::Cell;
use serde::Serialize;

use crate::client::glossary::row_view;
use crate::data::refs::RefKind;
use crate::data::{board, content, FacilityDef, Meet, ReactionDef, ReactionRow, SameTag, Tag};
use crate::mech::reactions::With;
use crate::mech::routine::{self, Giver};
use crate::mech::state::GameState;
use crate::t;

/// 带着一个标签的一样东西。
#[derive(Serialize, Clone, Debug)]
pub struct Carrier {
    /// facility（建筑）/ plot（旧址地块）/ district（街区定的政策）/ squad（队员、学说）/ foe（敌人带的）/ foe_gives（敌人会
    /// 挂给我方的）/ weather（这一局的气候给敌人的）。
    pub kind: &'static str,
    pub name: String,
    /// 能点开的词条（建筑）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
    /// 在哪：建成的格子、旧址的格子、敌人所在的格子（可以为空）。
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// 一句话写完（文字版和窄屏用）。
    pub line: String,
    /// 眼下就在：建成的建筑、旧址、手里的队员和学说、敌人自带的、气候。还没建的建筑、敌人
    /// 只会挂给小队的列出来，但不算“有人带”。
    pub now: bool,
}

/// 反应的一边：带这个标签的有谁。
#[derive(Serialize, Clone, Debug)]
pub struct LinkSide {
    /// 标签 id；“两边同一个标签”的同格行没有。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// 这一栏的标题（“带震荡的”）。
    pub name: String,
    pub who: Vec<Carrier>,
}

/// 一条反应眼下的已知联动。
#[derive(Serialize, Clone, Debug)]
pub struct Links {
    pub sides: Vec<LinkSide>,
    /// 每一边眼下都有人带（`Carrier::now`）。
    pub ready: bool,
    /// “现在凑得出” / “还缺：带甲的”。
    pub verdict: String,
}

/// 地块上的一个标签：从哪来。
#[derive(Serialize, Clone, Debug)]
pub struct TileTag {
    pub tag: Tag,
    /// building / plot / foe / foe_gives / weather。
    pub from: &'static str,
    /// 带着它的是谁（建筑名、“曾是诊所”、敌人名、气候名）。
    pub by: String,
}

/// 地块上正在生效的一行反应。
#[derive(Serialize, Clone, Debug)]
pub struct TileRow {
    pub id: String,
    pub term: String,
    pub name: String,
    /// 和谁一起：“脚下的地块”“挨着 C3 的工坊”“街区里叠到几层”。
    pub with: String,
    /// 跟着这一行一起的格子（相邻那一格）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tile: Option<Cell>,
    pub effects: Vec<String>,
    pub line: String,
}

/// 一格的标签和反应（地块详情）。
#[derive(Serialize, Clone, Debug)]
pub struct TileInfo {
    pub tile: Cell,
    pub tags: Vec<TileTag>,
    /// 眼下正在生效的（同格、相邻、叠到门槛）。
    pub active: Vec<TileRow>,
    /// 这一格的标签还能参与的反应（id，表里的先后；已经在生效的、路过的不重复）。
    pub can: Vec<String>,
    /// 路过：小队路过这一格的建筑时它给什么（反应表的路过行；同一种标签一趟只碰一次，碰
    /// 等级最高的那座，这里不管路线，只列这座建筑会给的）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pass: Vec<TileRow>,
    /// 守城：来潮打到这一格或相邻的边界格时，这一格的建筑入场给什么（反应表的守城行；同一种
    /// 标签最多算几座、停工的不算，见 `mech::field::muster`，这里只列这座建筑会给的）。
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub defend: Vec<TileRow>,
}

/// 这一局玩家知道的、带标签的东西，算一次给所有反应用。
pub struct Known {
    /// 开了的或者建成了的建筑，和它建在哪几格。
    facilities: Vec<(&'static FacilityDef, Vec<Cell>)>,
    /// 揭开的地块里带标签的：旧址是什么（设施 id）、带的标签、哪几格。
    plots: Vec<(String, Vec<Tag>, Vec<Cell>)>,
    /// 我方手里能往敌人身上挂的。
    ours: Vec<Giver>,
    /// 揭开了、还没拿下的格子里的敌人：id、带的、会给的、哪几格。
    foes: Vec<(String, Vec<Tag>, Vec<Tag>, Vec<Cell>)>,
    /// 这一局的气候（名字）给敌人开场挂的。
    weather: Option<(String, Vec<Tag>)>,
}

impl Known {
    pub fn of(state: &GameState) -> Known {
        let c = content();
        let cy = &state.cycle;
        let build_open =
            crate::mech::unlocks::system_open(state, crate::data::unlocks::System::Build);
        let mut facilities = Vec::new();
        for f in &c.facilities {
            let built: Vec<Cell> = cy
                .owned_tiles()
                .filter(|&i| cy.facility_on(i) == Some(f.id.as_str()))
                .collect();
            if !built.is_empty()
                || (build_open && crate::mech::unlocks::facility_open(state, &f.id))
            {
                facilities.push((f, built));
            }
        }
        let mut plots: Vec<(String, Vec<Tag>, Vec<Cell>)> = Vec::new();
        let mut foes: Vec<(String, Vec<Tag>, Vec<Tag>, Vec<Cell>)> = Vec::new();
        for (i, t) in cy.tiles() {
            if !t.revealed() {
                continue;
            }
            let tags: Vec<Tag> = cy.plot_tags(i).collect();
            if let (Some(former), false) = (&t.former, tags.is_empty()) {
                match plots.iter_mut().find(|p| &p.0 == former) {
                    Some(p) => p.2.push(i),
                    None => plots.push((former.clone(), tags, vec![i])),
                }
            }
            if cy.is_owned(i) {
                continue;
            }
            for id in t.waves.iter().flatten() {
                let Some(e) = c.enemies.get(id) else {
                    continue;
                };
                match foes.iter_mut().find(|f| &f.0 == id) {
                    Some(f) => {
                        if !f.3.contains(&i) {
                            f.3.push(i);
                        }
                    }
                    None => foes.push((
                        id.clone(),
                        routine::enemy_carries(e),
                        routine::enemy_gives(e),
                        vec![i],
                    )),
                }
            }
        }
        let weather = c
            .modifier(&cy.modifier)
            .filter(|m| !m.enemy_tags.is_empty())
            .map(|m| {
                (
                    RefKind::Modifier.mark(&m.id, &m.name),
                    m.enemy_tags.iter().map(|(t, _)| *t).collect(),
                )
            });
        Known {
            facilities,
            plots,
            ours: routine::our_givers(state),
            foes,
            weather,
        }
    }
}

impl Known {
    /// 开了的或者建成了的建筑（它们有词条卡）。
    pub fn facilities(&self) -> impl Iterator<Item = &'static FacilityDef> + '_ {
        self.facilities.iter().map(|(f, _)| *f)
    }
}

fn labels(tiles: &[Cell]) -> String {
    tiles
        .iter()
        .map(|&i| board::said(i))
        .collect::<Vec<_>>()
        .join(&t!("glossary.sep"))
}

fn carrier(kind: &'static str, name: String, term: Option<String>, detail: String) -> Carrier {
    let line = if detail.is_empty() {
        name.clone()
    } else {
        t!("glossary.link.carrier", name = name, detail = detail)
    };
    Carrier {
        kind,
        name,
        term,
        detail,
        line,
        now: true,
    }
}

fn facility_name(id: &str) -> String {
    content()
        .facility(id)
        .map(|f| RefKind::Facility.mark(id, &f.name))
        .unwrap_or_else(|| id.to_string())
}

fn plot_carrier(former: &str, tiles: &[Cell]) -> Carrier {
    carrier(
        "plot",
        t!("glossary.link.plot", name = facility_name(former)),
        None,
        labels(tiles),
    )
}

/// 带着 `tag` 的东西：建筑、旧址、我方、敌人、气候。
fn carriers(state: &GameState, k: &Known, tag: Tag) -> Vec<Carrier> {
    let mut out = Vec::new();
    for (f, built) in &k.facilities {
        if crate::client::glossary::facility_tags(f).0.contains(&tag) {
            out.push(Carrier {
                now: !built.is_empty(),
                ..carrier(
                    "facility",
                    RefKind::Facility.mark(&f.id, &f.name),
                    Some(format!("facility.{}", f.id)),
                    if built.is_empty() {
                        t!("glossary.link.not_built")
                    } else {
                        t!("glossary.link.built", tiles = labels(built))
                    },
                )
            });
        }
    }
    for (former, tags, tiles) in &k.plots {
        if tags.contains(&tag) {
            out.push(plot_carrier(former, tiles));
        }
    }
    let ours: Vec<_> = k
        .ours
        .iter()
        .filter(|g| g.tag == tag)
        .map(|g| crate::client::routine::source(state, &g.from, g.need))
        .collect();
    for g in crate::client::routine::grouped(&ours) {
        out.push(carrier("squad", g, None, String::new()));
    }
    let c = content();
    for (id, carries, gives, tiles) in &k.foes {
        let name = c
            .enemies
            .get(id)
            .map(|e| RefKind::Enemy.mark(id, &e.name))
            .unwrap_or_else(|| id.clone());
        if carries.contains(&tag) {
            out.push(carrier(
                "foe",
                name,
                None,
                t!("glossary.link.foe_at", tiles = labels(tiles)),
            ));
        } else if gives.contains(&tag) {
            out.push(Carrier {
                now: false,
                ..carrier(
                    "foe_gives",
                    name,
                    None,
                    t!("glossary.link.foe_gives", tiles = labels(tiles)),
                )
            });
        }
    }
    if let Some((name, tags)) = &k.weather {
        if tags.contains(&tag) {
            out.push(carrier(
                "weather",
                name.clone(),
                None,
                t!("glossary.link.weather"),
            ));
        }
    }
    out
}

/// 范围光环读的一方：哪些建筑往几格之内给地块标签 `mark`。
fn mark_side(k: &Known, mark: &str) -> LinkSide {
    let who = k
        .facilities
        .iter()
        .filter(|(f, _)| {
            content()
                .def(&f.id)
                .is_some_and(|d| d.gives_around(mark).is_some())
        })
        .map(|(f, built)| Carrier {
            now: !built.is_empty(),
            ..carrier(
                "facility",
                RefKind::Facility.mark(&f.id, &f.name),
                Some(format!("facility.{}", f.id)),
                if built.is_empty() {
                    t!("glossary.link.not_built")
                } else {
                    t!("glossary.link.built", tiles = labels(built))
                },
            )
        })
        .collect();
    LinkSide {
        tag: None,
        name: t!(
            "glossary.link.side_mark",
            mark = content()
                .plot_mark(mark)
                .map_or_else(|| mark.to_string(), |d| d.name.clone())
        ),
        who,
    }
}

fn tag_side(state: &GameState, k: &Known, tag: Tag) -> LinkSide {
    LinkSide {
        tag: Some(tag.id().to_string()),
        name: t!("glossary.link.side", tag = tag.said()),
        who: carriers(state, k, tag),
    }
}

/// 一条反应眼下的已知联动：两个标签各有谁带（同一个标签、叠到门槛的行只有一栏）。
pub fn links(state: &GameState, k: &Known, r: &ReactionDef) -> Links {
    let pair = |a: Tag, b: Tag| {
        if a == b {
            vec![tag_side(state, k, a)]
        } else {
            vec![tag_side(state, k, a), tag_side(state, k, b)]
        }
    };
    let sides = match &r.row {
        ReactionRow::Target(_) => match r.pair() {
            Some((a, b)) => pair(a, b),
            // 第二段反应：打开它的条令；读一种反应牌的，再加上碰出那种反应的两个标签。
            None => {
                let mut v: Vec<LinkSide> = r
                    .opener()
                    .map(|d| LinkSide {
                        tag: None,
                        name: t!("glossary.link.side_research"),
                        who: vec![Carrier {
                            kind: "squad",
                            name: RefKind::Doctrine.mark(&d.id, &d.name),
                            term: None,
                            detail: String::new(),
                            line: RefKind::Doctrine.mark(&d.id, &d.name),
                            now: state.cycle.holds_doctrine(&d.id),
                        }],
                    })
                    .into_iter()
                    .collect();
                if let [card] = r.card_reads()[..] {
                    if let Some((a, b)) = content().reaction(card.id()).and_then(|x| x.pair()) {
                        v.extend(pair(a, b));
                    }
                }
                v
            }
        },
        ReactionRow::Tile(x) | ReactionRow::Adjacent(x) => match &x.meet {
            &Meet::Pair(a, b) => pair(a, b),
            // 读类别标签的（住宅）：只看有没有给邻格这个标签的建筑。
            Meet::Cat(m) => vec![tag_side(state, k, m.tag)],
            // 两边同一个标签（同格：建筑盖在曾经就是它的地块上）：有哪些旧址。
            Meet::Any(SameTag::Same) => vec![LinkSide {
                tag: None,
                name: t!("glossary.link.side_same"),
                who: k
                    .plots
                    .iter()
                    .filter(|(former, ..)| k.facilities.iter().any(|(f, _)| &f.id == former))
                    .map(|(former, _, tiles)| plot_carrier(former, tiles))
                    .collect(),
            }],
        },
        ReactionRow::Stacked(p) => vec![tag_side(state, k, p.tag)],
        ReactionRow::Met(m) => pair(m.meet[0], m.meet[1]),
        ReactionRow::Doubt(d) => vec![tag_side(state, k, d.who)],
        // 本街区：给全街区这个名字的。和某个标签同名的，就是带这个标签的建筑；否则是给它的政策
        // （哪个街区定了它，它就在）。
        ReactionRow::District(p) => match Tag::named(&p.tag) {
            Some(t) => vec![tag_side(state, k, t)],
            None => vec![LinkSide {
                tag: None,
                name: t!(
                    "glossary.link.side_district",
                    name = crate::client::glossary::given_name(&p.tag)
                ),
                who: content()
                    .policies
                    .iter()
                    .filter(|x| {
                        content()
                            .def(&x.id)
                            .is_some_and(|d| crate::mech::reactions::gives_district(d, &p.tag))
                    })
                    .map(|x| {
                        let name = RefKind::Policy.mark(&x.id, &x.name);
                        Carrier {
                            kind: "district",
                            name: name.clone(),
                            term: None,
                            detail: String::new(),
                            line: name,
                            now: state
                                .cycle
                                .districts()
                                .any(|d| d.policy.as_deref() == Some(x.id.as_str())),
                        }
                    })
                    .collect(),
            }],
        },
        // 路过：只看有没有带这个标签的建筑（路过的小队谁都行）。
        ReactionRow::Pass(p) => vec![tag_side(state, k, p.tag)],
        // 守城：只看有没有带这个标签的建筑（被打的是哪一格都行）；读地块标签的，看有没有给它
        // 的建筑。
        ReactionRow::Defend(p) => match (p.tag, p.mark.as_deref()) {
            (Some(tag), _) => vec![tag_side(state, k, tag)],
            (None, Some(m)) => vec![mark_side(k, m)],
            (None, None) => vec![],
        },
    };
    let has = |s: &LinkSide| s.who.iter().any(|c| c.now);
    let ready = !sides.is_empty() && sides.iter().all(has);
    let verdict = if ready {
        t!(if sides.len() > 1 {
            "glossary.link.ready"
        } else {
            "glossary.link.ready_one"
        })
    } else {
        let lack: Vec<String> = sides
            .iter()
            .filter(|s| !has(s))
            .map(|s| s.name.clone())
            .collect();
        t!("glossary.link.lack", list = lack.join(&t!("glossary.sep")))
    };
    Links {
        sides,
        ready,
        verdict,
    }
}

/// 揭开了的格子各自的标签和反应（没有标签、也没有在生效的行的格子不列）。
pub fn tiles(state: &GameState, k: &Known) -> Vec<TileInfo> {
    let c = content();
    let cy = &state.cycle;
    let mut out = Vec::new();
    for (i, t) in cy.tiles() {
        if !t.revealed() {
            continue;
        }
        let mut tags: Vec<TileTag> = Vec::new();
        if cy.is_owned(i) {
            if let Some(f) = cy.facility_on(i) {
                for &tag in cy.building_tags(i) {
                    tags.push(TileTag {
                        tag,
                        from: "building",
                        by: facility_name(f),
                    });
                }
            }
        }
        for tag in cy.plot_tags(i) {
            tags.push(TileTag {
                tag,
                from: "plot",
                by: t!(
                    "glossary.link.plot",
                    name = facility_name(t.former.as_deref().unwrap_or_default())
                ),
            });
        }
        if !cy.is_owned(i) {
            let mut seen: Vec<&str> = Vec::new();
            for id in t.waves.iter().flatten() {
                if seen.contains(&id.as_str()) {
                    continue;
                }
                seen.push(id);
                let Some(e) = c.enemies.get(id) else {
                    continue;
                };
                for tag in routine::enemy_carries(e) {
                    tags.push(TileTag {
                        tag,
                        from: "foe",
                        by: RefKind::Enemy.mark(id, &e.name),
                    });
                }
                for tag in routine::enemy_gives(e) {
                    tags.push(TileTag {
                        tag,
                        from: "foe_gives",
                        by: RefKind::Enemy.mark(id, &e.name),
                    });
                }
            }
            if t.waves.iter().flatten().next().is_some() {
                if let Some((name, wt)) = &k.weather {
                    for &tag in wt {
                        tags.push(TileTag {
                            tag,
                            from: "weather",
                            by: name.clone(),
                        });
                    }
                }
            }
        }
        let active: Vec<TileRow> = crate::mech::reactions::in_force(cy, i)
            .into_iter()
            .map(|(r, with)| tile_row(state, r, with))
            .collect();
        let pass: Vec<TileRow> = crate::mech::reactions::pass_rows(cy, i)
            .map(|r| tile_row(state, r, With::Pass))
            .collect();
        let defend: Vec<TileRow> = crate::mech::reactions::defend_rows(cy, i)
            .map(|r| tile_row(state, r, With::Defend))
            .collect();
        // 能参与的：这一格带的（敌人会挂给我方的不算：反应在敌人身上起）标签被哪些行点到。
        let mine: Vec<Tag> = tags
            .iter()
            .filter(|x| x.from != "foe_gives")
            .map(|x| x.tag)
            .collect();
        let mut can: Vec<String> = Vec::new();
        for at in crate::data::Occasion::ALL {
            for r in crate::mech::reactions::rows(cy, at) {
                if active
                    .iter()
                    .chain(&pass)
                    .chain(&defend)
                    .any(|a| a.id == r.id)
                    || can.contains(&r.id)
                {
                    continue;
                }
                // “两边同一个标签”的同格行要脚下的地块带着标签（有旧址）。
                if let ReactionRow::Tile(x) = &r.row {
                    if matches!(x.meet, Meet::Any(_)) && cy.plot_tags(i).next().is_none() {
                        continue;
                    }
                }
                if mine
                    .iter()
                    .any(|&tag| crate::client::glossary::mentions(r, tag))
                {
                    can.push(r.id.clone());
                }
            }
        }
        if tags.is_empty() && active.is_empty() {
            continue;
        }
        out.push(TileInfo {
            tile: i,
            tags,
            active,
            can,
            pass,
            defend,
        });
    }
    out
}

fn tile_row(state: &GameState, r: &ReactionDef, with: With) -> TileRow {
    let cy = &state.cycle;
    let v = row_view(state, r);
    let near_name = |n: Cell| cy.facility_on(n).map(facility_name).unwrap_or_default();
    let (with, tile) = match with {
        With::Plot => (t!("glossary.tile.with_plot"), None),
        With::Near { tile, gets: true } => (
            t!(
                "glossary.tile.with_near_gets",
                tile = board::said(tile),
                name = near_name(tile)
            ),
            Some(tile),
        ),
        With::Near { tile, gets: false } => (
            t!(
                "glossary.tile.with_near_gives",
                tile = board::said(tile),
                name = near_name(tile)
            ),
            Some(tile),
        ),
        With::Pass => (t!("glossary.tile.with_pass"), None),
        With::Defend => (t!("glossary.tile.with_defend"), None),
        With::District { district, count } => (
            t!(
                "glossary.tile.with_district",
                name = cy.district(district).said(),
                n = count
            ),
            None,
        ),
    };
    let line = t!(
        "glossary.tile.row",
        name = RefKind::Reaction.mark(&r.id, &v.name),
        with = with,
        effects = v.effects.join(&t!("glossary.sep"))
    );
    TileRow {
        id: v.id,
        term: v.term,
        name: v.name,
        with,
        tile,
        effects: v.effects,
        line,
    }
}
