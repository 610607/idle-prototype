//! 开局配置（`content/start.json`）：新局从什么开始。
//!
//! 开局的队员、研究从哪个学说起、职业没写职业类时用哪个兜底、随机地图的局用哪个解锁档案、新玩家
//! 站在哪张固定地图上。机制层通过 [`start`] 拿这些，不认识里面的 id；读内容时校验它们都存在
//! （[`Start::check`]）。教学的解锁档案是教学地图自己写的（`maps.json` 的 `unlocks`）。

use super::Content;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// 每个周期开局的队员，各是一个职业类（`classes.json`），一起组成第一支小队。
    pub crew: Vec<String>,
    /// 每个研究池都从它开始（学说图的起点，`doctrines.json`）。
    pub hub_doctrine: String,
    /// 职业没写职业类时用的职业类。
    pub fallback_class: String,
    /// 随机地图的局和没写档案的固定地图用的解锁档案（`unlocks.json` 的 `profiles`，全部开放）。
    pub profile: String,
    /// 新玩家开始的固定地图（`maps.json`）。
    pub tutorial_map: String,
    /// 家（#263）：一直玩下去的那张固定地图（`maps.json` 里 `home: true` 的一张），开局直接进去。
    pub home_map: String,
    /// 没有人驻守时站在总部的守军（`defenders.json`）。
    pub hq_guard: String,
    /// 没有人驻守时一个街区的民兵单位（`defenders.json`）。
    pub militia_unit: String,
}

impl Start {
    pub fn check(&self, c: &Content) -> Vec<String> {
        let mut errs = Vec::new();
        let mut need = |ok: bool, kind: &str, id: &str| {
            if !ok {
                errs.push(format!("start.json: unknown {kind} {id}"));
            }
        };
        for id in &self.crew {
            need(c.classes.contains_key(id), "class", id);
        }
        need(
            c.classes.contains_key(&self.fallback_class),
            "class",
            &self.fallback_class,
        );
        need(
            c.doctrine(&self.hub_doctrine).is_some(),
            "doctrine",
            &self.hub_doctrine,
        );
        for id in [&self.hq_guard, &self.militia_unit] {
            need(c.defenders.contains_key(id), "defender", id);
        }
        need(
            c.map(&self.tutorial_map).is_some(),
            "map",
            &self.tutorial_map,
        );
        need(
            c.map(&self.home_map).is_some_and(|m| m.home),
            "home map",
            &self.home_map,
        );
        if self.crew.is_empty() {
            errs.push("start.json: needs a crew".to_string());
        }
        match c.unlocks.profile(&self.profile) {
            Some(p) if p.all => {}
            Some(_) => errs.push(format!(
                "start.json: profile {} must open everything",
                self.profile
            )),
            None => errs.push(format!(
                "start.json: unknown unlock profile {}",
                self.profile
            )),
        }
        errs
    }
}

/// The start configuration.
pub fn start() -> &'static Start {
    &super::content().start
}
