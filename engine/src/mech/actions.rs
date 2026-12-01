//! 玩家操作的旧路径（docs/design-v2-decouple.md 第 8 步）。操作已经按系统拆开：领地在
//! [`territory`](crate::mech::territory)，人员在 [`roster`](crate::mech::roster)，小队在
//! [`squads`](crate::mech::squads)，穿戴和封存在 [`stash`](crate::mech::stash)，政策和岗位优先在
//! [`economy`](crate::mech::economy)，建造在 [`layout`](crate::mech::layout)，能占的格、告急的格、
//! 占后边境在 [`world`](crate::mech::world)。这里只留转发，让评估工具和客户端的路径不变；第 13 步删。

pub use crate::mech::cost::spend;
pub use crate::mech::economy::{
    policy_check, policy_offered, set_policy, set_priority, trust_policy,
};
pub use crate::mech::layout::build;
pub use crate::mech::roster::{
    carry, customize, customize_cost, customize_unlocked, dismiss, garrison, hire, hire_cost, lock,
    pool_cap, retire, set_gambits, unassign,
};
pub use crate::mech::squads::{assault, dispatch, set_route, set_squad};
pub use crate::mech::stash::{equip, receive_item, seal, sealed_slots};
pub use crate::mech::territory::{abandon, claim, claim_with, counter, set_dial};
pub use crate::mech::wiring::ActResult;
pub use crate::mech::world::{alert_tiles, border_after_claim, claimable_tiles, is_landmark};
