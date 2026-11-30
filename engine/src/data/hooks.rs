//! 钩子：机制层按名字认的内容 id。
//!
//! 大多数内容只靠数据描述（句式、接口块、类别标签 + 数字），机制层不需要知道它们叫什么。这里
//! 列的是例外：某个 id 背后有专门的一段代码。机制层只通过这些常量引用内容 id
//! （`engine/tests/layers.rs` 拦写死的 id），内容校验（[`check`]）保证它们在内容里都存在，改名
//! 或删掉时会报出来。
//!
//! 能用数据说清的不放这里：谁是民兵看职业的 `defends`，守军的生命和攻击从哪来看定义的
//! `backing`，接地的日志来源是带接地句式的那个设施，驻守涨信任是特质上的地图标记，什么算住宅
//! 看类别标签。留下来的每一项都是“规则要点名一个具体的东西”，各自的理由写在常量上。

use super::Content;

/// Facility whose district retakes more wardenship with a won counter. Kept: the bonus is a
/// rule of the counter-attack command about this one building, not something the building does.
pub const CLINIC: &str = "clinic";
/// 住宅：城区格子默认的建筑。不是设施（没有岗位和产出），只是一个可放置的定义。留着：规则要
/// 知道“拆掉设施以后默认盖回什么”；认一栋楼是不是住宅看类别标签，不看这个 id。
pub const HOUSING: &str = "housing";
/// Doctrine every research pool starts from (the reaction hub). Kept: where the doctrine graph
/// starts is a rule of research.
pub const HUB_DOCTRINE: &str = "react";
/// Class used when a profession names none. Kept: a fallback has to name something.
pub const FALLBACK_CLASS: &str = "vanguard";
/// The crew every cycle starts with. Kept: the start of a cycle is a rule.
pub const START_CREW: [&str; 3] = ["vanguard", "marksman", "medic"];
/// Tags a rule outside the tag table names: grounding turns consumed shock into wardenship,
/// operatives grow from the times they were given shock and erosion, and the text client's
/// sample order names mark. Kept: these rules are about one tag each.
pub const TAG_MARK: &str = "mark";
pub const TAG_SHOCK: &str = "shock";
pub const TAG_EROSION: &str = "erosion";

fn tag(id: &str) -> crate::data::Tag {
    crate::data::Tag::named(id).unwrap_or_else(|| panic!("hook: tag {id} is missing"))
}
pub fn mark() -> crate::data::Tag {
    tag(TAG_MARK)
}
pub fn shock() -> crate::data::Tag {
    tag(TAG_SHOCK)
}
pub fn erosion() -> crate::data::Tag {
    tag(TAG_EROSION)
}
/// Definition ids of the things that are entities without a content definition yet: board tiles,
/// squads, districts, factions (the entity table only needs a name for them).
pub const KIND_TILE: &str = "tile";
pub const KIND_SQUAD: &str = "squad";
pub const KIND_DISTRICT: &str = "district";
pub const KIND_FACTION: &str = "faction";
/// Defenders (`defenders.json`) the surge code puts in: the HQ guard at the HQ, a district's
/// militia unit elsewhere. Kept: who stands where when nobody is garrisoned is a rule of the
/// defence; how strong each is comes from its definition (`backing`).
pub const HQ_GUARD: &str = "hq_guard";
pub const MILITIA_UNIT: &str = "militia";
/// The fixed map a new player starts on (`maps.json`).
pub const TUTORIAL_MAP: &str = "tutorial";
/// Automation rules (规章): each is a piece of code in `mech::sim`.
pub const RULE_AUTO_CLAIM: &str = "auto_claim";
pub const RULE_AUTO_RECRUIT: &str = "auto_recruit";
pub const RULE_AUTO_COUNTER: &str = "auto_counter";
/// 用药线 (`mech::medic::med_line`); `Command::SetMedLine` sets it with its two lines.
pub const RULE_AUTO_MEDICATE: &str = "auto_medicate";
/// 研究队列: draws the next three as soon as the intel covers it (`mech::sim::run_rules`).
pub const RULE_AUTO_RESEARCH: &str = "auto_research";
/// Unlock profiles (`unlocks.json`, `profiles`) the start configurations name: random-map games
/// start with everything open; the tutorial with chapter one's opening only.
pub const PROFILE_DEFAULT: &str = "default";
pub const PROFILE_TUTORIAL: &str = "tutorial";

/// Hooks missing from the content: each one is code that would silently stop working.
pub fn check(c: &Content) -> Vec<String> {
    let mut errs = Vec::new();
    let mut need = |ok: bool, kind: &str, id: &str| {
        if !ok {
            errs.push(format!("hook: {kind} {id} is named by code but missing"));
        }
    };
    for t in [TAG_MARK, TAG_SHOCK, TAG_EROSION] {
        need(crate::data::Tag::named(t).is_some(), "tag", t);
    }
    need(c.facility(CLINIC).is_some(), "facility", CLINIC);
    need(c.def(HOUSING).is_some(), "building", HOUSING);
    need(c.doctrine(HUB_DOCTRINE).is_some(), "doctrine", HUB_DOCTRINE);
    need(
        c.classes.contains_key(FALLBACK_CLASS),
        "class",
        FALLBACK_CLASS,
    );
    for id in START_CREW {
        need(c.classes.contains_key(id), "class", id);
    }
    for id in [HQ_GUARD, MILITIA_UNIT] {
        need(c.defenders.contains_key(id), "defender", id);
    }
    for id in [
        RULE_AUTO_CLAIM,
        RULE_AUTO_RECRUIT,
        RULE_AUTO_COUNTER,
        RULE_AUTO_MEDICATE,
        RULE_AUTO_RESEARCH,
    ] {
        need(c.rule(id).is_some(), "rule", id);
    }
    for id in [PROFILE_DEFAULT, PROFILE_TUTORIAL] {
        need(c.unlocks.profile(id).is_some(), "unlock profile", id);
    }
    need(
        c.unlocks.profile(PROFILE_DEFAULT).is_some_and(|p| p.all),
        "unlock profile (all open)",
        PROFILE_DEFAULT,
    );
    for d in &c.departments.departments {
        for r in &d.rules_on {
            need(c.rule(r).is_some(), "rule (department)", r);
        }
    }
    need(c.map(TUTORIAL_MAP).is_some(), "map", TUTORIAL_MAP);
    errs
}

/// Every content id named here, for the test that keeps other ids out of the mechanics layer.
pub fn all() -> Vec<&'static str> {
    let mut v = vec![
        TAG_MARK,
        TAG_SHOCK,
        TAG_EROSION,
        CLINIC,
        HOUSING,
        HUB_DOCTRINE,
        FALLBACK_CLASS,
        HQ_GUARD,
        MILITIA_UNIT,
        RULE_AUTO_CLAIM,
        RULE_AUTO_RECRUIT,
        RULE_AUTO_COUNTER,
        RULE_AUTO_MEDICATE,
        RULE_AUTO_RESEARCH,
        TUTORIAL_MAP,
    ];
    v.extend(START_CREW);
    v
}
