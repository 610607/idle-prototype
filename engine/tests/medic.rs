//! 血量和医疗（docs/design-v2-stage3.md S4 和 S5 的用药线）：血量跨战斗保留，倒下的人留在队里由
//! 其余队友接着打，路过医疗建筑回血，治疗按缺的比例指数收费，用药线在家自动治、守住保留线。

use idle_engine::client::api::Engine;
use idle_engine::data::balance;
use idle_engine::mech::intent::Command;
use idle_engine::mech::medic;
use idle_engine::mech::state::GameState;

const T0: i64 = 1_000_000_000 - 1_000_000_000 % 3600;

fn started(seed: u64) -> Engine {
    let mut e = Engine::new(seed, T0, "test");
    e.state.cycle.unlocks = None;
    e
}

fn squad(s: &GameState) -> u32 {
    s.cycle.squad_at(0).id
}

fn members(s: &GameState) -> Vec<u32> {
    s.cycle.members(squad(s)).collect()
}

fn set_damage(s: &mut GameState, id: u32, damage: i32) {
    s.op_mut(id).unwrap().fighter_mut().damage = damage;
}

fn max_of(s: &GameState, id: u32) -> i32 {
    medic::max_hp(s, s.op(id).unwrap())
}

/// The heal command: partial heals stop at the target; short of medicine, it heals what it can.
#[test]
fn healing_costs_by_the_missing_share_and_stops_where_the_medicine_does() {
    let mut e = started(3);
    let id = members(&e.state)[0];
    let max = max_of(&e.state, id);
    set_damage(&mut e.state, id, max * 8 / 10);
    let h = medic::health(&e.state, id).unwrap();
    let half = max / 2;
    let cost = medic::cost_to(&h, half);
    e.state.cycle.resources[idle_engine::data::Res::get("medicine")] = 1000;
    e.command(&Command::Heal {
        op: id,
        hp: Some(half),
    })
    .unwrap();
    assert_eq!(medic::health(&e.state, id).unwrap().hp, half);
    assert_eq!(
        e.state.cycle.resources[idle_engine::data::Res::get("medicine")],
        1000 - cost
    );
    // From half to full costs less than the same amount healed lower down.
    let h = medic::health(&e.state, id).unwrap();
    assert!(medic::cost_to(&h, max) < cost + medic::heal_cost(max, max / 2, 0));
    // Short of medicine: as far as it goes.
    e.state.cycle.resources[idle_engine::data::Res::get("medicine")] = 3;
    e.command(&Command::Heal { op: id, hp: None }).unwrap();
    let after = medic::health(&e.state, id).unwrap();
    assert!(after.hp > half && after.hp < max, "{}", after.hp);
    assert!(e.state.cycle.resources[idle_engine::data::Res::get("medicine")] <= 3);
    let left = e.state.cycle.resources[idle_engine::data::Res::get("medicine")];
    assert!(medic::cost_to(&after, after.hp + 1) > left);
    // Nothing left to pay with, or nothing to heal: refused.
    e.state.cycle.resources[idle_engine::data::Res::get("medicine")] = 0;
    assert!(e.command(&Command::Heal { op: id, hp: None }).is_err());
    set_damage(&mut e.state, id, 0);
    e.state.cycle.resources[idle_engine::data::Res::get("medicine")] = 100;
    assert!(e.command(&Command::Heal { op: id, hp: None }).is_err());
    // Healing a downed operative stands them up.
    let later = e.state.time + 999;
    let f = e.state.op_mut(id).unwrap().fighter_mut();
    f.down = true;
    f.damage = max;
    f.up_at = later;
    e.command(&Command::Heal { op: id, hp: None }).unwrap();
    let h = medic::health(&e.state, id).unwrap();
    assert!(!h.down && h.hp == max && h.up_at.is_none());
    assert_eq!(
        e.state.cycle.resources[idle_engine::data::Res::get("medicine")],
        100 - balance().heal_full_cost
    );
}
