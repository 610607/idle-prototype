//! 引用的种类（docs/ref-contract.md）：界面上能点开的每一种东西。视图、句子里的提及、词条表都用
//! 这一张表，客户端照种类挑同一个元件、照打开方式决定点了以后做什么。
//!
//! 封闭的枚举，没有兜底：加一种东西就在这里加一项，`open` 和 `id` 不写全编译不过。

use serde::{Deserialize, Serialize};

/// 一种能被提到的东西。`id()` 是它在词条 id（`<种类>.<编号>`）和句子标记里的写法。
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefKind {
    /// 标签（`tags.json`），编号是标签 id。
    Tag,
    /// 反应表的一行（`reactions.json`）。
    Reaction,
    /// 建筑（设施）。
    Facility,
    /// 敌人的一族。
    Kin,
    /// 一种敌人。
    Enemy,
    /// 学说（研究的条令）。
    Doctrine,
    /// 资源（`resources.json`）。
    Res,
    /// 一名队员，编号是队员的实体编号。
    Op,
    /// 一名候选人，编号是候选人编号。
    Candidate,
    /// 一支小队。
    Squad,
    /// 一个街区，编号是街区编号。
    District,
    /// 棋盘上的一格，编号是格子下标。
    Tile,
    /// 一件装备（的种类）。
    Equip,
    /// 特质。
    Trait,
    /// 技能。
    Skill,
    /// 队员的职阶。
    Class,
    /// 居民的职业。
    Profession,
    /// 街区政策。
    Policy,
    /// 特别队员。
    Special,
    /// 规章（自动规则）。
    Rule,
    /// 见习任务。
    Task,
    /// 军械。
    Armory,
    /// 一轮的局面修正。
    Modifier,
    /// 部门。
    Department,
    /// 解锁。
    Unlock,
    /// 固定地图。
    Map,
    /// 任务板上的任务（#259）。
    Mission,
    /// 裂隙的一种。
    Rift,
    /// 界面上反复出现的用语（告急、来潮……）。
    Word,
    /// 反应表的场合。
    At,
    /// 标签的族。
    Family,
}

/// 点了以后做什么。
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Open {
    /// 弹出词条卡。
    Card,
    /// 跳到它自己的面板（队员详情、小队、街区……）。
    Panel,
    /// 镜头飞到棋盘上的那一格。
    Fly,
}

impl RefKind {
    pub const ALL: [RefKind; 31] = [
        RefKind::Tag,
        RefKind::Reaction,
        RefKind::Facility,
        RefKind::Kin,
        RefKind::Enemy,
        RefKind::Doctrine,
        RefKind::Res,
        RefKind::Op,
        RefKind::Candidate,
        RefKind::Squad,
        RefKind::District,
        RefKind::Tile,
        RefKind::Equip,
        RefKind::Trait,
        RefKind::Skill,
        RefKind::Class,
        RefKind::Profession,
        RefKind::Policy,
        RefKind::Special,
        RefKind::Rule,
        RefKind::Task,
        RefKind::Armory,
        RefKind::Modifier,
        RefKind::Department,
        RefKind::Unlock,
        RefKind::Map,
        RefKind::Mission,
        RefKind::Rift,
        RefKind::Word,
        RefKind::At,
        RefKind::Family,
    ];

    pub fn id(self) -> &'static str {
        match self {
            RefKind::Tag => "tag",
            RefKind::Reaction => "reaction",
            RefKind::Facility => "facility",
            RefKind::Kin => "kin",
            RefKind::Enemy => "enemy",
            RefKind::Doctrine => "doctrine",
            RefKind::Res => "res",
            RefKind::Op => "op",
            RefKind::Candidate => "candidate",
            RefKind::Squad => "squad",
            RefKind::District => "district",
            RefKind::Tile => "tile",
            RefKind::Equip => "equip",
            RefKind::Trait => "trait",
            RefKind::Skill => "skill",
            RefKind::Class => "class",
            RefKind::Profession => "profession",
            RefKind::Policy => "policy",
            RefKind::Special => "special",
            RefKind::Rule => "rule",
            RefKind::Task => "task",
            RefKind::Armory => "armory",
            RefKind::Modifier => "modifier",
            RefKind::Department => "department",
            RefKind::Unlock => "unlock",
            RefKind::Map => "map",
            RefKind::Mission => "mission",
            RefKind::Rift => "rift",
            RefKind::Word => "word",
            RefKind::At => "at",
            RefKind::Family => "family",
        }
    }

    pub fn named(id: &str) -> Option<RefKind> {
        RefKind::ALL.into_iter().find(|k| k.id() == id)
    }

    pub fn open(self) -> Open {
        match self {
            RefKind::Op | RefKind::Candidate | RefKind::Squad | RefKind::District => Open::Panel,
            RefKind::Tile => Open::Fly,
            RefKind::Tag
            | RefKind::Reaction
            | RefKind::Facility
            | RefKind::Kin
            | RefKind::Enemy
            | RefKind::Doctrine
            | RefKind::Res
            | RefKind::Equip
            | RefKind::Trait
            | RefKind::Skill
            | RefKind::Class
            | RefKind::Profession
            | RefKind::Policy
            | RefKind::Special
            | RefKind::Rule
            | RefKind::Task
            | RefKind::Armory
            | RefKind::Modifier
            | RefKind::Department
            | RefKind::Mission
            | RefKind::Unlock
            | RefKind::Map
            | RefKind::Rift
            | RefKind::Word
            | RefKind::At
            | RefKind::Family => Open::Card,
        }
    }

    /// 词条 id：`<种类>.<编号>`。
    pub fn term(self, id: &str) -> String {
        format!("{}.{id}", self.id())
    }

    /// `name` 作为对这一样东西的提及（只在 JSON 出口里带标记，见 `l10n::with_refs`）。
    pub fn mark(self, id: impl std::fmt::Display, name: &str) -> String {
        crate::l10n::mark(self.id(), &id.to_string(), name)
    }

    /// 存进 `Text` 的提及（事件）。
    pub fn kept(self, id: impl ToString, shown: impl Into<crate::l10n::Arg>) -> crate::l10n::Arg {
        crate::l10n::mention(self.id(), id, shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_round_trip() {
        for k in RefKind::ALL {
            assert_eq!(RefKind::named(k.id()), Some(k));
            assert_eq!(
                serde_json::to_value(k).unwrap(),
                serde_json::Value::String(k.id().into())
            );
        }
    }
}
