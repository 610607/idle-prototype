//! 角色的敌友（#378）：两个角色是敌是友，只看各自定义里的阵营标签（`tags.json` 里 `of` 是
//! `faction` 的）和 `world.json` 的阵营关系表，读法在规则层（`rules::sides`）。不问它是队员、
//! 敌人还是 NPC。参战条件（什么时候加入一场战斗）也在这里读，同样只看定义。

use crate::data::{content, CharTag, Tag};
use crate::rules::sides::{self, Join, Seen, Stance};

/// 一个角色定义的阵营（没有写就是 `None`：见谁都敌对）。
pub fn faction(def: &str) -> Option<Tag> {
    let c = content();
    c.def(def)?
        .character
        .as_ref()?
        .labels
        .iter()
        .copied()
        .find(|t| c.tags[t.idx()].of == Some(CharTag::Faction))
}

/// 两个角色定义之间的态度。
pub fn stance(a: &str, b: &str) -> Stance {
    sides::stance(
        faction(a).as_ref(),
        faction(b).as_ref(),
        &content().relations,
    )
}

/// 一个角色定义的参战条件（不是角色的定义，比如设施，不参战）。
pub fn join(def: &str) -> Join {
    content()
        .def(def)
        .and_then(|d| d.character.as_ref())
        .map_or(Join::Never, |c| c.join)
}

/// 处境是 `seen` 的这个角色该不该加入战斗。
pub fn joins(def: &str, seen: &Seen) -> bool {
    sides::joins(join(def), seen)
}

/// 两个阵营标签之间的态度（没有写阵营的一方见谁都敌对）。
pub fn between(a: Option<Tag>, b: Option<Tag>) -> Stance {
    sides::stance(a.as_ref(), b.as_ref(), &content().relations)
}

/// 两个都写了阵营、而且敌对：小地图上两组挨上会互打（没写阵营的组不和别的组打）。
pub fn feud(a: Option<Tag>, b: Option<Tag>) -> bool {
    a.is_some() && b.is_some() && between(a, b) == Stance::Hostile
}
