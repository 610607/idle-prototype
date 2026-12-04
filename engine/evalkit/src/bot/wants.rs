//! 机器人要一座建筑、一条职业顺序或一条政策时，按定义上写的东西挑（产出什么、给什么、有没有
//! 造装备的单子、岗位是不是民兵……），不按内容 id 挑。内容加了一座同样用途的建筑，机器人照样
//! 会用；改了名也不用改机器人。
//!
//! 每种用途按内容里的先后认出所有合得上的定义（`Want::ids`）；测试 `every_want_names_a_building`
//! 查每种用途至少对上一座。现在每种用途正好对上一座，所以和原来写死 id 的清单逐步相同。
use super::Focus;
use idle_engine::data::defs::{Gift, Give, Space, Toward};
use idle_engine::data::sentence::Outcome;
use idle_engine::data::verb::Modifier;
use idle_engine::data::{
    content, FacilityDef, FacilityKind, Occasion, PolicyDef, ReactionRow, Res, ResRole,
};

/// 机器人要一座建筑做什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Want {
    /// 产出通货（招募、建造花的那种资源）。
    Income,
    /// 供电。
    Power,
    /// 能造装备（有造装备的单子）。
    Crafts,
    /// 医疗（守城时给邻格回血、产药）。
    Care,
    /// 产出研究用的资源。
    Intel,
    /// 给整个街区加通货产出（给全街区一个标签，反应表“本街区”的行按它加产出）。
    Trade,
    /// 揭开远处的格子。
    Lookout,
    /// 守备：岗位是守城的职业，自己不带守城句式，整个街区的守军都从它来。
    Guard,
    /// 工事：岗位是守城的职业，守城时给半径以内的守军句式。
    Fortify,
}

/// 资源 `role` 在不在 `out` 里（产出表按资源 id 记）。
fn yields(out: &std::collections::BTreeMap<String, i32>, role: ResRole) -> bool {
    out.get(Res::with(role).id()).is_some_and(|n| *n > 0)
}

/// 给全街区的标签（往哪传 `{"space": "district"}`）在反应表“本街区”的行里给所有建筑加通货产出
/// （不限某一种建筑）。
fn raises_currency(gives: &[Give]) -> bool {
    let currency = Res::with(ResRole::Currency);
    gives.iter().any(|g| {
        let Gift::Cat(tag) = &g.give else {
            return false;
        };
        g.to == Toward::Space(Space::District)
            && content().rows(Occasion::District).any(|r| match &r.row {
                ReactionRow::District(d) => {
                    d.tag == *tag
                        && d.on.is_none()
                        && d.then.iter().any(|o| {
                            matches!(o, Outcome::Modify(Modifier::Output { bp, res })
                                if *bp > 0 && res.is_none_or(|x| x == currency))
                        })
                }
                _ => false,
            })
    })
}

/// 这一职业守不守城（`professions.json` 的 `defends`）。
fn defends(profession: Option<&str>) -> bool {
    profession
        .and_then(|p| content().profession(p))
        .is_some_and(|p| p.defends)
}

impl Want {
    pub(super) fn of(self, f: &FacilityDef) -> bool {
        match self {
            Want::Income => yields(&f.output, ResRole::Currency),
            Want::Power => f.supply > 0,
            Want::Crafts => !f.crafts.is_empty(),
            Want::Care => f.medical,
            Want::Intel => yields(&f.output, ResRole::Research),
            Want::Trade => raises_currency(&f.gives),
            Want::Lookout => f.reveal > 0,
            Want::Guard => {
                f.kind == FacilityKind::Defense
                    && defends(f.profession.as_deref())
                    && f.defence.is_empty()
            }
            Want::Fortify => {
                f.kind == FacilityKind::Defense
                    && defends(f.profession.as_deref())
                    && !f.defence.is_empty()
            }
        }
    }

    /// 合得上的建筑，内容里的先后。
    pub(super) fn ids(self) -> impl Iterator<Item = &'static str> {
        content()
            .facilities
            .iter()
            .filter(move |f| self.of(f))
            .map(|f| f.id.as_str())
    }

    /// 格子上的这座建筑（`usage`，住宅也是一种 usage）合不合这个用途。
    pub(super) fn is(self, usage: &str) -> bool {
        content().facility(usage).is_some_and(|f| self.of(f))
    }
}

/// 各侧重先建什么（一回合建一座，按这个顺序挑第一座能建的）。
pub(super) fn build_order(focus: Focus) -> [Want; 8] {
    use Want::*;
    match focus {
        Focus::Expand => [Income, Power, Crafts, Care, Intel, Trade, Lookout, Guard],
        Focus::Economy => [Income, Crafts, Power, Intel, Trade, Care, Lookout, Guard],
        Focus::Defense => [Guard, Lookout, Care, Income, Power, Crafts, Intel, Trade],
        Focus::Research => [Intel, Income, Power, Crafts, Care, Trade, Lookout, Guard],
    }
}

/// 侧重的街区职业顺序（`set_priority`）：经济侧重按自己建造的先后排这些建筑的职业；研究侧重
/// 把产研究资源的建筑的职业提到最前；都是余下的职业照内容里的先后接在后面。别的侧重不改。
pub(super) fn priority(focus: Focus) -> Option<Vec<String>> {
    let c = content();
    let first: Vec<&str> = match focus {
        Focus::Economy => build_order(focus).into_iter().flat_map(Want::ids).collect(),
        Focus::Research => Want::Intel.ids().collect(),
        Focus::Expand | Focus::Defense => return None,
    };
    let mut out: Vec<String> = Vec::new();
    let profs = first
        .iter()
        .filter_map(|id| c.facility(id)?.profession.as_deref())
        .chain(c.professions.iter().map(|p| p.id.as_str()));
    for p in profs {
        if !out.iter().any(|x| x == p) {
            out.push(p.to_string());
        }
    }
    Some(out)
}

/// 侧重要开的街区政策：经济侧重开给全街区加通货产出的那条（读法同 `Want::Trade`），防守侧重开守城时给守军加标签的那条。
pub(super) fn policy(focus: Focus) -> Option<&'static str> {
    let c = content();
    let pick = |f: &dyn Fn(&PolicyDef) -> bool| c.policies.iter().find(|p| f(p));
    let p = match focus {
        Focus::Economy => pick(&|p| raises_currency(&p.gives)),
        Focus::Defense => pick(&|p| {
            p.defence
                .iter()
                .any(|s| s.does(|o| matches!(o, Outcome::Add { .. })))
        }),
        Focus::Expand | Focus::Research => None,
    };
    p.map(|p| p.id.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每种用途至少对上一座建筑，每个侧重都有职业顺序或政策可用：内容改了以后机器人不会
    /// 悄悄少建一种、少开一条。
    #[test]
    fn every_want_names_a_building() {
        use Want::*;
        for w in [
            Income, Power, Crafts, Care, Intel, Trade, Lookout, Guard, Fortify,
        ] {
            assert!(w.ids().next().is_some(), "{w:?} names no building");
        }
        let all = content().professions.len();
        for f in [Focus::Economy, Focus::Research] {
            assert_eq!(priority(f).map(|p| p.len()), Some(all), "{f:?}");
        }
        assert!(policy(Focus::Economy).is_some());
        assert!(policy(Focus::Defense).is_some());
        assert_ne!(policy(Focus::Economy), policy(Focus::Defense));
    }
}
