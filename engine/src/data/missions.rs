//! 任务（#259，家与远征骨架第 4 步）：只有一张小地图的短出门。任务板上每个任务是这里的一条
//! 定义：在哪一档、碰到哪几波敌人、带几个人几件东西、小地图的种子、打赢带回什么、救出谁。
//! 任务板在 `missions.json`，文字在 `locales/<语言>/content.json` 的 `mission.<id>.*`。
//!
//! 小地图本身（逐格走、选入口、摆塔）是小地图战斗（#288）的事；它做好以前，一个任务按
//! “一进去就和所有组同时接触”打一仗（`mech::missions::fight`），和 #288 定下的那个对照
//! 情形一样。

use super::condition::Condition;
use super::Resources;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MissionDef {
    pub id: String,
    /// 什么时候上任务板（任务板开着时，在地图上读）。
    pub when: Condition,
    /// 先做成这个任务才上板。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// 难度档（和大地图格子的档一样算敌人强弱），定义写死（问题 8 已定）。
    pub level: i32,
    /// 敌人强弱再乘这个万分比（和格子的 `danger_bp` 一样；不写是一万）。
    #[serde(default = "ten_thousand")]
    pub danger_bp: i32,
    /// 任务的小地图（`skirmish.json`，#288）：在里面逐格走、接触才打。敌人只写在小地图里，
    /// 这里不再写 `waves`（载入时按小地图的组填上）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    /// 几波敌人，一波一组 id（`characters.json`）。有小地图时由它填，不写。
    #[serde(default)]
    pub waves: Vec<Vec<String>>,
    /// 小地图的种子：写了就是固定的一张（教学的第一个营救任务），不写按局面的随机数给。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// 最多带几个人、几件装备。
    pub party_max: usize,
    #[serde(default)]
    pub items_max: usize,
    /// 大约走几步（任务板上估时用，每步家过 `small_map_step_secs`）。有小地图时实际步数按走的
    /// 算；没有小地图的任务一仗打完就算走了这么多步。
    pub steps: u32,
    /// 打赢带回的资源（进信箱）。
    #[serde(default)]
    pub reward: Resources,
    /// 打赢救出来的人（职业 id，或写了 `recruit_as` 的 NPC），按职业跟着回家进信箱。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rescue: Vec<String>,
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub desc: String,
}

fn ten_thousand() -> i32 {
    10_000
}

impl MissionDef {
    pub fn check(&self, c: &super::Content) -> Vec<String> {
        let at = format!("missions.json {}", self.id);
        let mut errs = Vec::new();
        if let Some(map) = &self.map {
            if c.skirmish(map).is_none() {
                errs.push(format!("{at}: unknown small map {map}"));
            }
        }
        if self.waves.is_empty() || self.waves.iter().any(|w| w.is_empty()) {
            errs.push(format!("{at}: needs waves, none empty"));
        }
        for id in self.waves.iter().flatten() {
            if !c.enemies.contains_key(id) {
                errs.push(format!("{at}: unknown enemy {id}"));
            }
        }
        for who in &self.rescue {
            if c.recruit_class(who).is_none() {
                errs.push(format!(
                    "{at}: rescue {who} is neither a class nor a character with recruit_as"
                ));
            }
        }
        if self.party_max == 0 {
            errs.push(format!("{at}: party_max must be at least one"));
        }
        if self.steps == 0 {
            errs.push(format!("{at}: steps must be at least one"));
        }
        if self.level < 1 {
            errs.push(format!("{at}: level starts at one"));
        }
        if let Some(a) = &self.after {
            if c.mission(a).is_none() || a == &self.id {
                errs.push(format!("{at}: after names no other mission"));
            }
        }
        errs
    }
}
