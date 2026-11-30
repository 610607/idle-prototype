//! 属性表（`content/stats.json`）：队员有哪几项属性，各自在哪条公式里出力。
//!
//! 规则不按名字认属性：生命、防御、速度、研究格数各看表里 `feeds` 列着它的那几项（攻击看职业
//! 的 `atk_stat`）。每条公式的形状（减去多少、除以多少）还写在用它的代码旁边。

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A number of a fighter or an operative that some attributes feed into.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatRole {
    /// Max HP (`mech::attrs`, stage 2).
    Hp,
    /// Defence (`mech::attrs`, stage 2).
    Def,
    /// Speed (`mech::attrs`, stage 2).
    Spd,
    /// How many research offers an operative's persona brings (`mech::operative`).
    Research,
}

/// One line of `stats.json`. Its name is `stat.<id>.name` in the locale.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StatDef {
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feeds: Vec<StatRole>,
}

fn defs() -> &'static [StatDef] {
    static DEFS: OnceLock<Vec<StatDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        let defs: Vec<StatDef> = super::parse("stats.json");
        assert!(defs.len() <= u8::MAX as usize, "stats.json: too many lines");
        defs
    })
}

/// An attribute: one line of `stats.json`, known by its place in that file (as `Tag` is). An
/// operative's attributes are a list in that order.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stat(u8);

impl Stat {
    /// Every attribute, in file order.
    pub fn all() -> impl DoubleEndedIterator<Item = Stat> + ExactSizeIterator + Clone {
        (0..defs().len() as u8).map(Stat)
    }

    pub fn count() -> usize {
        defs().len()
    }

    pub fn named(id: &str) -> Option<Stat> {
        defs()
            .iter()
            .position(|d| d.id == id)
            .map(|i| Stat(i as u8))
    }

    /// The attributes that feed `role`, in file order.
    pub fn feeding(role: StatRole) -> impl Iterator<Item = Stat> + Clone {
        Stat::all().filter(move |s| s.def().feeds.contains(&role))
    }

    #[inline]
    pub fn idx(self) -> usize {
        self.0 as usize
    }

    pub fn id(self) -> &'static str {
        &defs()[self.idx()].id
    }

    pub fn def(self) -> &'static StatDef {
        &defs()[self.idx()]
    }

    pub fn name(self) -> String {
        crate::l10n::tr(&format!("stat.{}.name", self.id()))
    }

    /// Every attribute at `v` (a fighter without a persona).
    pub fn flat(v: i32) -> Vec<i32> {
        vec![v; Stat::count()]
    }
}

impl std::fmt::Debug for Stat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.id())
    }
}

impl Serialize for Stat {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for Stat {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = String::deserialize(d)?;
        Stat::named(&id).ok_or_else(|| serde::de::Error::custom(format!("unknown stat {id}")))
    }
}

/// Problems with the table: ids appear once, every formula is fed by something.
pub fn check() -> Vec<String> {
    let mut errs = Vec::new();
    for (i, d) in defs().iter().enumerate() {
        if defs()[..i].iter().any(|x| x.id == d.id) {
            errs.push(format!("stats.json: {} twice", d.id));
        }
    }
    for role in [
        StatRole::Hp,
        StatRole::Def,
        StatRole::Spd,
        StatRole::Research,
    ] {
        if Stat::feeding(role).next().is_none() {
            errs.push(format!("stats.json: nothing feeds {role:?}"));
        }
    }
    errs
}
