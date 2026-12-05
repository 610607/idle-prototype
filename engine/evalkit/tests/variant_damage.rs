//! 加伤害组（#209，`evalkit/src/variant.rs`）：叠加层装上以后，新开的一局里我方小队的攻击正好
//! 乘 1.2，生命不变，民兵不变。叠加层一个进程只能装一次，所以单独一个测试文件。

use evalkit::variant::{Variant, DAMAGE_BP};
use idle_engine::data::ArmoryTarget;
use idle_engine::mech::armory;

#[test]
fn the_damage_variant_lifts_squad_attack_only() {
    Variant::Damage20.install().unwrap();
    let (mut e, _) = evalkit::run::new_game(1, evalkit::run::Persona::parse("greedy").unwrap());
    let before = armory::total_bp(&e.state.cycle.armory, ArmoryTarget::Squad);
    Variant::Damage20.start(&mut e.state);
    let after = armory::total_bp(&e.state.cycle.armory, ArmoryTarget::Squad);
    assert_eq!(before, (10_000, 10_000));
    assert_eq!(after, (10_000, 10_000 + DAMAGE_BP as i64));
    assert_eq!(
        armory::total_bp(&e.state.cycle.armory, ArmoryTarget::Militia),
        (10_000, 10_000)
    );
    // 买不了：已经是最高级。
    assert!(armory::upgrade(&mut e.state, evalkit::variant::DAMAGE_TRACK).is_err());
}
