//! 资源表（`content/resources.json`）：有哪几种资源、各自的性质，以及按表存的数量。
//!
//! 规则要点名某种资源时不写它的 id，而是问表里谁担着某个角色（[`ResRole`]）：花在招募上的
//! 是“通货”，花在研究上的是“研究”，治疗花的是“医疗”，裂隙产出的是“裂隙”。固定的进账和花费
//! （物资点、线索、分解、残留、开局资源……）写成 `balance.json` 里的一组资源（[`Resources`]），
//! 也不用点名。

use super::unlocks::System;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A rule that needs one particular resource names it by its role, not by its id. Each role is
/// held by exactly one line of `resources.json` (checked by [`check`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResRole {
    /// What hiring and drawing new research offers cost; always shown in the stock line.
    Currency,
    /// What a research draw costs.
    Research,
    /// What healing operatives costs (`mech::medic`); what laps of a route burn.
    Healing,
    /// What an owned rift puts out every hour (`balance.json` `rift_yield`).
    Rift,
    /// 血瓶：家里用医疗资源做（`Command::Brew`），作为道具带进小地图，两仗之间喝一瓶回固定的血
    /// （`balance.json` 的 `potion_*`，#288）。
    Potion,
}

/// One line of `resources.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResDef {
    pub id: String,
    pub icon: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<ResRole>,
    /// Kept off the stock line: it has a line of its own, shown once this system is open (or
    /// once there is some of it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aside: Option<System>,
    /// Written out (saves, view) only when it is not zero: the resource came later than the
    /// others and a zero is left out as it was before it existed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub omit_zero: bool,
}

fn defs() -> &'static [ResDef] {
    static DEFS: OnceLock<Vec<ResDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        let defs: Vec<ResDef> = super::parse("resources.json");
        assert!(
            defs.len() <= u8::MAX as usize,
            "resources.json: too many lines"
        );
        defs
    })
}

/// A resource: one line of `resources.json`, known by its place in that file. The order of the
/// file is the order of every per-resource list (income, carry, the stock line).
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Res(u8);

impl Res {
    /// Every resource, in file order.
    pub fn all() -> impl DoubleEndedIterator<Item = Res> + ExactSizeIterator + Clone {
        (0..defs().len() as u8).map(Res)
    }

    pub fn count() -> usize {
        defs().len()
    }

    pub fn named(id: &str) -> Option<Res> {
        defs().iter().position(|d| d.id == id).map(|i| Res(i as u8))
    }

    /// The resource called `id`, which must exist (tests and tools that name one).
    pub fn get(id: &str) -> Res {
        Res::named(id).unwrap_or_else(|| panic!("resources.json: no resource {id}"))
    }

    /// The resource that holds `role` (content validation makes sure there is exactly one).
    pub fn with(role: ResRole) -> Res {
        defs()
            .iter()
            .position(|d| d.roles.contains(&role))
            .map(|i| Res(i as u8))
            .unwrap_or_else(|| panic!("resources.json: no resource is {role:?}"))
    }

    #[inline]
    pub fn idx(self) -> usize {
        self.0 as usize
    }

    pub fn id(self) -> &'static str {
        &defs()[self.idx()].id
    }

    pub fn def(self) -> &'static ResDef {
        &defs()[self.idx()]
    }

    pub fn is(self, role: ResRole) -> bool {
        self.def().roles.contains(&role)
    }

    /// Its name in the active language (`delta.res.<id>`).
    pub fn name(self) -> String {
        crate::l10n::tr(&format!("delta.res.{}", self.id()))
    }

    /// One zero per resource (an income or carry list).
    pub fn zeros() -> Vec<i64> {
        vec![0; Res::count()]
    }
}

/// 写作资源的 id（`"scrap"`）。
impl serde::Serialize for Res {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

impl<'de> serde::Deserialize<'de> for Res {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = String::deserialize(d)?;
        Res::named(&id).ok_or_else(|| serde::de::Error::custom(format!("no resource {id}")))
    }
}

impl std::fmt::Debug for Res {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

/// Problems with the table: every role held by exactly one resource.
pub fn check() -> Vec<String> {
    let mut errs = Vec::new();
    for role in [
        ResRole::Currency,
        ResRole::Research,
        ResRole::Healing,
        ResRole::Rift,
        ResRole::Potion,
    ] {
        let n = defs().iter().filter(|d| d.roles.contains(&role)).count();
        if n != 1 {
            errs.push(format!(
                "resources.json: {n} resources are {role:?} (want exactly one)"
            ));
        }
    }
    for (i, d) in defs().iter().enumerate() {
        if defs()[..i].iter().any(|x| x.id == d.id) {
            errs.push(format!("resources.json: {} twice", d.id));
        }
    }
    errs
}

/// An amount of each resource (a stock, a cost, a reward): one number per line of
/// `resources.json`. Written as an object by resource id, in file order; a resource marked
/// `omit_zero` is left out while it is zero, and a resource left out reads as zero.
#[derive(Clone, PartialEq, Eq)]
pub struct Resources(Vec<i64>);

impl Default for Resources {
    fn default() -> Self {
        Resources(Res::zeros())
    }
}

impl std::fmt::Debug for Resources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(Res::all().map(|r| (r.id(), self[r])))
            .finish()
    }
}

impl std::ops::Index<Res> for Resources {
    type Output = i64;
    #[inline]
    fn index(&self, r: Res) -> &i64 {
        &self.0[r.idx()]
    }
}

impl std::ops::IndexMut<Res> for Resources {
    #[inline]
    fn index_mut(&mut self, r: Res) -> &mut i64 {
        &mut self.0[r.idx()]
    }
}

impl Resources {
    /// `n` of one resource and nothing else.
    pub fn of(r: Res, n: i64) -> Resources {
        let mut out = Resources::default();
        out[r] = n;
        out
    }

    /// The amounts in file order.
    pub fn amounts(&self) -> &[i64] {
        &self.0
    }

    /// Each resource with its amount, in file order.
    pub fn iter(&self) -> impl Iterator<Item = (Res, i64)> + '_ {
        Res::all().map(move |r| (r, self[r]))
    }

    /// The resources that are not zero, in file order.
    pub fn nonzero(&self) -> impl Iterator<Item = (Res, i64)> + '_ {
        self.iter().filter(|(_, n)| *n != 0)
    }

    pub fn covers(&self, cost: &Resources) -> bool {
        self.0.iter().zip(&cost.0).all(|(h, c)| h >= c)
    }

    pub fn sub(&mut self, cost: &Resources) {
        self.0.iter_mut().zip(&cost.0).for_each(|(h, c)| *h -= c);
    }

    pub fn add(&mut self, other: &Resources) {
        self.0.iter_mut().zip(&other.0).for_each(|(h, c)| *h += c);
    }

    /// Each amount through `f`.
    pub fn map(&self, f: impl Fn(i64) -> i64) -> Resources {
        Resources(self.0.iter().map(|&v| f(v)).collect())
    }

    /// Each amount held down to `cap`'s (a stock already above it is left as it is).
    pub fn cap_to(&mut self, before: &Resources, cap: &Resources) {
        for ((now, was), cap) in self.0.iter_mut().zip(&before.0).zip(&cap.0) {
            if *now > *cap {
                *now = (*was).max(*cap);
            }
        }
    }

    /// True when every component is at least half of `cost` (used for "half-affordable" reveals).
    pub fn half_covers(&self, cost: &Resources) -> bool {
        self.0.iter().zip(&cost.0).all(|(h, c)| h * 2 >= *c)
    }

    pub fn is_zero(&self) -> bool {
        self.0.iter().all(|v| *v == 0)
    }

    /// The sum of every amount.
    pub fn total(&self) -> i64 {
        self.0.iter().sum()
    }

    /// `text` with one argument per resource that is not zero, named by the resource's id (the
    /// event texts of fixed rewards: `event.cache` takes `{scrap}` and `{parts}`).
    pub fn args(&self, mut text: crate::l10n::Text) -> crate::l10n::Text {
        for (r, n) in self.nonzero() {
            text = text.arg(r.id(), n);
        }
        text
    }
}

impl Serialize for Resources {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let shown = Res::all().filter(|&r| !(r.def().omit_zero && self[r] == 0));
        let mut m = s.serialize_map(Some(shown.clone().count()))?;
        for r in shown {
            m.serialize_entry(r.id(), &self[r])?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for Resources {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Resources;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object of resource amounts")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut a: A,
            ) -> Result<Resources, A::Error> {
                let mut out = Resources::default();
                while let Some(k) = a.next_key::<String>()? {
                    let r = Res::named(&k)
                        .ok_or_else(|| serde::de::Error::custom(format!("unknown resource {k}")))?;
                    out[r] = a.next_value()?;
                }
                Ok(out)
            }
        }
        d.deserialize_map(V)
    }
}
