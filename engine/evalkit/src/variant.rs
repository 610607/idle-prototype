//! 对照组（#209）：同一个开局，开或关一样东西，看打法的分布变不变。只在评估工具里，不改内容。
//!
//! - `base`：现在的内容。
//! - `damage20`：开局给我方小队一条常驻的“攻击 +20%”。做法是用测试叠加层（`data::overlay`）
//!   加一条只有一级、买不了的军械（只加攻击、只给小队，和其余几条军械相乘），开局就是这一级。
//!   军械等级进分数，所以这一组的分数多 `score.armory_level` 一分，可以忽略。
//! - `no_carriage`：不带塔随队（打法里“造拖架、装上、让塔进队”这一类行动关掉）。
//!
//! 叠加层要在内容第一次用到之前装上（[`Variant::install`]），所以一个进程只跑一个组。

use idle_engine::mech::state::{GameState, Track};

/// 加伤害组那条军械的 id。
pub const DAMAGE_TRACK: &str = "eval_damage20";
/// 加伤害组的攻击加成（基点）。
pub const DAMAGE_BP: i32 = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant {
    #[default]
    Base,
    Damage20,
    NoCarriage,
}

impl Variant {
    pub const ALL: [Variant; 3] = [Variant::Base, Variant::Damage20, Variant::NoCarriage];

    pub fn name(self) -> &'static str {
        match self {
            Variant::Base => "base",
            Variant::Damage20 => "damage20",
            Variant::NoCarriage => "no_carriage",
        }
    }

    pub fn parse(s: &str) -> Option<Variant> {
        Variant::ALL.into_iter().find(|v| v.name() == s)
    }

    /// 内容第一次用到之前调：加伤害组装上叠加层，别的组什么都不做。
    pub fn install(self) -> Result<(), String> {
        match self {
            Variant::Damage20 => idle_engine::data::overlay(&damage_overlay()),
            _ => Ok(()),
        }
    }

    /// 新开的一局：加伤害组把那条军械定在一级。
    pub fn start(self, state: &mut GameState) {
        if self == Variant::Damage20 {
            state.cycle.armory.insert(
                DAMAGE_TRACK.into(),
                Track {
                    level: 1,
                    breaks: 0,
                },
            );
        }
    }

    /// 打法能不能带塔随队。
    pub fn marches(self) -> bool {
        self != Variant::NoCarriage
    }
}

fn damage_overlay() -> String {
    serde_json::json!({
        "armory": [{
            "id": DAMAGE_TRACK,
            "icon": "atk",
            "target": "squad",
            "cost": {},
            "growth_bp": 10000,
            "atk_bp": DAMAGE_BP,
            "every": 1,
            "breakthrough": {},
            "breakthrough_step_bp": 10000,
            "breakthrough_bp": 0,
            "max": 1
        }]
    })
    .to_string()
}
