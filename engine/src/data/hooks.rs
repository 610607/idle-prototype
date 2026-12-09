//! 钩子：机制层按名字认的内容 id。
//!
//! 大多数内容只靠数据描述（句式、接口块、类别标签 + 数字），机制层不需要知道它们叫什么。这里
//! 列的是例外：某个 id 背后有专门的一段代码。机制层只通过这些常量引用内容 id
//! （`engine/tests/layers.rs` 拦写死的 id），内容校验（[`check`]）保证它们在内容里都存在，改名
//! 或删掉时会报出来。
//!
//! 能用数据说清的不放这里：谁是民兵看职业的 `defends`，守军的生命和攻击从哪来看定义的
//! `backing`，接地的日志来源是带接地句式的那个设施、导走哪个标签写在接地句式里，标签记到哪个
//! 经历计数写在标签定义上（`received_counter`），驻守涨信任是特质上的地图标记，什么算住宅
//! 看类别标签。留下来的每一项都是“规则要点名一个具体的东西”，各自的理由写在常量上。

use super::Content;

/// 住宅：城区格子默认的建筑。不是设施（没有岗位和产出），只是一个可放置的定义。留着：规则要
/// 知道“拆掉设施以后默认盖回什么”；认一栋楼是不是住宅看类别标签，不看这个 id。
pub const HOUSING: &str = "housing";
/// Definition ids of the things that are entities without a content definition yet: board tiles,
/// squads, factions (the entity table only needs a name for them).
pub const KIND_TILE: &str = "tile";
/// 地块标签：格子上的“是否”标签（`mech::state::Marks` 按这张表的位置存成位）。占领：这一格是
/// 我们的（`Cycle::is_owned`）。规则要按名字认它：占格、弃格、产出、守城都看它。
pub const PLOT_OWNED: &str = "owned";
/// 迷雾：这一格还没揭开（地图开局给每格，侦察、占格、视野把它去掉）。路线、敌情、局面数据都看它。
pub const PLOT_FOG: &str = "fog";
/// 事件留下、存在格子上的地块标签，按存位的顺序（`mech::state::Mark`）。只由内容给出、现算不存
/// 的地块标签（建筑往几格之内给的）不在这里，在内容数据里声明（`world.json` 的 `plot_marks`）。
/// 打下：这一格的敌人清光了，可以占（小地图打赢、地图开局给的、占过的）。
pub const PLOT_CLEARED: &str = "cleared";
pub const PLOT_MARKS: [&str; 3] = [PLOT_OWNED, PLOT_FOG, PLOT_CLEARED];
pub const KIND_SQUAD: &str = "squad";
pub const KIND_FACTION: &str = "faction";
/// Automation rules (规章): each is a piece of code in `mech::sim`.
pub const RULE_AUTO_CLAIM: &str = "auto_claim";
/// 用药线 (`mech::medic::med_line`); `Command::SetMedLine` sets it with its two lines.
pub const RULE_AUTO_MEDICATE: &str = "auto_medicate";
/// 研究队列: draws the next three as soon as the intel covers it (`mech::registry::RULES`).
pub const RULE_AUTO_RESEARCH: &str = "auto_research";

/// 亮（#483）：格子上的“亮”标签（路灯、篝火、闪光的光环给）。怕光、趋光的组读它；第 5 步敌人
/// 走法改成优先表的行以后，行里写标签，这一项就不要了。
pub const TAG_LIT: &str = "lit";
/// 结仇：小队对镇上的人强行动手时给他挂上（`mech::skirmish::provoke`），挂着的组和小队敌对。
pub const TAG_FEUD: &str = "feud";
/// 没钱：镇上的人钱袋空了时带着（`mech::skirmish::tags_of` 按钱袋算，不存）。
pub const TAG_BROKE: &str = "broke";
/// 卖光：做买卖的人货卖完了时带着（同上）。
pub const TAG_SOLD_OUT: &str = "sold_out";
/// 特质组（#561）：`traits.json` 的每个特质是这一组下的一个标签，名字和说明还在 `trait.<id>.*`。
pub const GROUP_TRAIT: &str = "fam_trait";

/// Hooks missing from the content: each one is code that would silently stop working.
pub fn check(c: &Content) -> Vec<String> {
    let mut errs = Vec::new();
    let mut need = |ok: bool, kind: &str, id: &str| {
        if !ok {
            errs.push(format!("hook: {kind} {id} is named by code but missing"));
        }
    };
    need(c.def(HOUSING).is_some(), "building", HOUSING);
    need(c.tags.iter().any(|t| t.id.id() == TAG_LIT), "tag", TAG_LIT);
    for id in [TAG_FEUD, TAG_BROKE, TAG_SOLD_OUT, GROUP_TRAIT] {
        need(c.tags.iter().any(|t| t.id.id() == id), "tag", id);
    }
    for id in [RULE_AUTO_CLAIM, RULE_AUTO_MEDICATE, RULE_AUTO_RESEARCH] {
        need(c.rule(id).is_some(), "rule", id);
    }
    for d in &c.departments.departments {
        for r in &d.rules_on {
            need(c.rule(r).is_some(), "rule (department)", r);
        }
    }
    errs
}

/// Every content id named here, for the test that keeps other ids out of the mechanics layer.
pub fn all() -> Vec<&'static str> {
    vec![
        HOUSING,
        RULE_AUTO_CLAIM,
        RULE_AUTO_MEDICATE,
        RULE_AUTO_RESEARCH,
        TAG_LIT,
        TAG_FEUD,
        TAG_BROKE,
        TAG_SOLD_OUT,
        GROUP_TRAIT,
    ]
}
