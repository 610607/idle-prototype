//! 角色的敌友（#378）：两个角色是敌是友，只看各自定义里的阵营标签（`tags.json` 里 `of` 是
//! `faction` 的）和 `world.json` 的阵营关系表，读法在规则层（`rules::sides`）。不问它是队员、
//! 敌人还是 NPC。

use crate::data::{content, CharTag, Tag};
use crate::rules::sides::{self, Stance};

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
