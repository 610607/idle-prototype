//! 账本（#273 第二节“单向记账”，#275 第 1 步）：资源余额只在这里读写。
//!
//! 别的系统不直接碰 `Cycle::resources` 和 `Cycle::carry`（`tests/layers.rs` 的
//! `resources_go_through_the_ledger` 拦），只能：
//! - **读**：[`balance`]、[`read`]、[`covers`]。读不改任何东西。
//! - **入账**：[`credit`]，一次性收入（战利品、残留、奖励），超出仓库上限的部分丢掉。
//! - **结算产出**：[`settle`]，经济按当时的每小时产出付一份（带余数，[`pay`]）。
//! - **扣款**：[`try_debit`]、[`try_debit_one`]，够就扣、不够什么都不动；[`debit`] 给已经
//!   自己确认过够付的调用方（治疗按药量算能治多少）。
//! - **开新账 / 置为**：[`open`]、[`set`]，开局、换图、调试场景。
//! - **订阅**：[`due`]（余额 ≥ X）、[`at_most`]（余额 ≤ X），只给长期指令和经济模块用（#273
//!   第 2.5 节）。
//!
//! 同一刻分三个阶段（#273 第 2.5 节，`registry::BEATS` 按这个排）：1 结账和到货（回城的战利品、
//! 来潮的残留、结算），2 交易（长期指令按优先级 `try_debit`），3 发布（和上次发布的状态比，只发
//! 变了的事实；“药不够了”第 4 步才挪到这里，见 `medic::med_line`）。来潮在阶段 1 的到货之后、
//! 结算之前读一次威胁。
//!
//! 现在的结算方式（每个结算间隔按那一刻的速率付一份）原样不变；#275 第 4 步再换成
//! “速率 × 时间、只在写入时结账”。

use crate::data::{Res, Resources};
use crate::mech::state::{Cycle, GameState};

/// 当前余额（只读）。
pub fn balance(cy: &Cycle) -> &Resources {
    &cy.resources
}

/// 一种资源的当前余额。
pub fn read(cy: &Cycle, r: Res) -> i64 {
    cy.resources[r]
}

/// 余额付得起 `cost` 吗。
pub fn covers(cy: &Cycle, cost: &Resources) -> bool {
    cy.resources.covers(cost)
}

/// 入账：加上 `r`，超出仓库上限（`Cycle::storage_cap`）的部分丢掉；已经在上限以上的不会被
/// 扣掉（设计 v2：仓库满了，库存不再涨，分数和威胁也跟着停）。
pub fn credit(state: &mut GameState, r: &Resources) {
    let before = state.cycle.resources.clone();
    let cap = state.cycle.storage_cap();
    state.cycle.resources.add(r);
    state.cycle.resources.cap_to(&before, &cap);
}

/// 结算一份产出：每小时产出 `income`（x10000，`resources.json` 的顺序），一小时结 `per_hour`
/// 次，零头留在余数里（[`pay`]），整数部分按 [`credit`] 入账。
pub fn settle(state: &mut GameState, income: &[i64], per_hour: i64) {
    let whole = pay(&mut state.cycle.carry, income, per_hour);
    let mut r = Resources::default();
    for k in Res::all() {
        r[k] += whole[k.idx()];
    }
    credit(state, &r);
}

/// One settlement's whole resources out of an hourly income (x10000), `per_hour` settlements to
/// the hour. The carry is in 1/10000 of a resource times `per_hour`, so each settlement adds the
/// full hourly rate and an hour's settlements together pay out exactly the hourly amount.
pub fn pay(carry: &mut [i64], income: &[i64], per_hour: i64) -> Vec<i64> {
    let unit = 10_000 * per_hour.max(1);
    let mut out = vec![0; income.len()];
    for k in 0..income.len() {
        let total = carry[k] + income[k];
        out[k] = total / unit;
        carry[k] = total % unit;
    }
    out
}

/// 订阅“余额 ≥ X”到点了吗：`wants` 里有一笔付得起就是到点。现在余额只在结算和收支那几刻变，
/// 所以每一刻的交易阶段问一次，和“到点排进日程”是同一个时刻；第 4 步换成连续账本后，改成按
/// 速率算出最早满足的时刻。
pub fn due(cy: &Cycle, wants: &[Resources]) -> bool {
    wants.iter().any(|w| cy.resources.covers(w))
}

/// 订阅“余额 ≤ X”的条件现在成立吗（发布阶段比较用，边沿由订阅者自己记）。
pub fn at_most(cy: &Cycle, r: Res, n: i64) -> bool {
    cy.resources[r] <= n
}

/// 扣款：付得起就扣掉 `cost` 并返回 true；付不起什么都不动，返回 false。
pub fn try_debit(state: &mut GameState, cost: &Resources) -> bool {
    if !state.cycle.resources.covers(cost) {
        return false;
    }
    state.cycle.resources.sub(cost);
    true
}

/// 扣一种资源：余额至少 `n` 就扣掉并返回 true，否则不动。
pub fn try_debit_one(state: &mut GameState, r: Res, n: i64) -> bool {
    if state.cycle.resources[r] < n {
        return false;
    }
    state.cycle.resources[r] -= n;
    true
}

/// 扣掉调用方已经按 [`read`] 确认付得起的 `n`（治疗按药量先算出能治到多少再扣）。
pub fn debit(state: &mut GameState, r: Res, n: i64) {
    debug_assert!(state.cycle.resources[r] >= n, "ledger: overdraw");
    state.cycle.resources[r] -= n;
}

/// 开新账：余额整个换成 `r`（开局、换图）。余数不动，和原来一样。
pub fn open(cy: &mut Cycle, r: Resources) {
    cy.resources = r;
}

/// 置为：一种资源的余额定成 `n`（调试场景）。
pub fn set(cy: &mut Cycle, r: Res, n: i64) {
    cy.resources[r] = n;
}

/// 先把余额换成 `r`，做完 `f` 再换回原样（场景里“做一件要花钱的事，但不花”）。
pub fn with_balance<T>(
    state: &mut GameState,
    r: Resources,
    f: impl FnOnce(&mut GameState) -> T,
) -> T {
    let before = std::mem::replace(&mut state.cycle.resources, r);
    let out = f(state);
    state.cycle.resources = before;
    out
}
