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
//! 变了的事实，比如“药不够了”）。来潮在阶段 1 的到货之后、
//! 结算之前读一次威胁。
//!
//! 怎么算（#273 第 2.4 节，#275 第 4 步）：每种资源记余额、余数（`Cycle::carry`）、速率
//! （`Cycle::rate`）和上次结账的时刻（`Cycle::ledger_at`，扣掉暂停）。结账 [`sync`] 把
//! `余数 + 速率 × 经过的秒数` 里的整数部分加进余额，到仓库上限就停在上限、余数清零。每次写入
//! （入账、扣款、记速率）前先结账，所以无论多久结一次，结果都和“每秒累加一次”一样。速率是
//! 经济算出的每小时产出，在每一刻的末尾和每次推进开头重记（`registry::refresh_rate`）。
//!
//! 订阅（[`due`]）到点的时刻由 `registry::SYNC` 这个时钟步骤按速率算出来（[`ready_at`]），时钟停在那
//! 一刻，规章在交易阶段醒。

use crate::data::{Res, Resources};
use crate::mech::state::{Cycle, GameState, Phase};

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
    sync(state);
    let before = state.cycle.resources.clone();
    let cap = state.cycle.storage_cap();
    state.cycle.resources.add(r);
    state.cycle.resources.cap_to(&before, &cap);
}

/// 结账到现在：从上次结账起按速率累积的整数部分加进余额（到仓库上限为止，到了余数清零），
/// 余数留下。局还没开始或已经结束时不累积，只把时刻挪到现在。
pub fn sync(state: &mut GameState) {
    let now = state.time - state.cycle.paused_secs;
    let dt = now - state.cycle.ledger_at;
    state.cycle.ledger_at = now;
    if dt <= 0 || state.cycle.phase != Phase::Active {
        return;
    }
    let unit = unit(&state.cycle);
    let cap = state.cycle.storage_cap();
    let cy = &mut state.cycle;
    for k in Res::all() {
        let i = k.idx();
        let rate = cy.rate[i].max(0);
        if rate == 0 {
            continue;
        }
        let have = cy.resources[k];
        if have >= cap[k] {
            cy.carry[i] = 0;
            continue;
        }
        let acc = cy.carry[i] + rate * dt;
        let whole = acc / unit;
        if have + whole >= cap[k] {
            cy.resources[k] = cap[k];
            cy.carry[i] = 0;
        } else {
            cy.resources[k] = have + whole;
            cy.carry[i] = acc % unit;
        }
    }
}

/// 记速率：先结账，再把每小时产出换成 `income`（x10000，经济现在算出的，`registry::RATE`）。
pub fn set_rate(state: &mut GameState, income: Vec<i64>) {
    sync(state);
    state.cycle.rate = income;
}

/// 一整个资源在余数里是多少：1/10000 × 地图节奏一小时的秒数。
fn unit(cy: &Cycle) -> i64 {
    10_000 * crate::mech::pace::of(cy).hour_secs().max(1)
}

/// 照现在的速率，余额最早什么时候付得起 `want`（扣掉暂停的时刻，和 `ledger_at` 一样）；已经
/// 付得起是上次结账那一刻；速率为零或超过仓库上限的永远付不起，是 None。
pub fn ready_at(cy: &Cycle, want: &Resources) -> Option<i64> {
    let unit = unit(cy);
    let cap = cy.storage_cap();
    let mut at = cy.ledger_at;
    for k in Res::all() {
        let need = want[k] - cy.resources[k];
        if need <= 0 {
            continue;
        }
        let rate = cy.rate[k.idx()];
        if rate <= 0 || want[k] > cap[k] {
            return None;
        }
        let short = need * unit - cy.carry[k.idx()];
        at = at.max(cy.ledger_at + (short + rate - 1) / rate);
    }
    Some(at)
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
    sync(state);
    if !state.cycle.resources.covers(cost) {
        return false;
    }
    state.cycle.resources.sub(cost);
    true
}

/// 扣一种资源：余额至少 `n` 就扣掉并返回 true，否则不动。
pub fn try_debit_one(state: &mut GameState, r: Res, n: i64) -> bool {
    sync(state);
    if state.cycle.resources[r] < n {
        return false;
    }
    state.cycle.resources[r] -= n;
    true
}

/// 扣掉调用方已经按 [`read`] 确认付得起的 `n`（治疗按药量先算出能治到多少再扣）。
pub fn debit(state: &mut GameState, r: Res, n: i64) {
    sync(state);
    debug_assert!(state.cycle.resources[r] >= n, "ledger: overdraw");
    state.cycle.resources[r] -= n;
}

/// 开新账：余额整个换成 `r`，余数和速率清零，从这一局开始的时刻记（开局、换图）。速率在
/// 下一次推进开头记上。
pub fn open(cy: &mut Cycle, r: Resources) {
    cy.resources = r;
    cy.carry = Res::zeros();
    cy.rate = Res::zeros();
    cy.ledger_at = cy.started_at - cy.paused_secs;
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
