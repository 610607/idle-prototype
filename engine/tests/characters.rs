//! 角色统一格式（#378）：队员、NPC、敌人、守军是同一种角色，每个都有角色块（固定属性、固定特质）
//! 和一个装备槽。没有人物块的角色按定义里写的属性和特质算，和有人物块的人走同一条属性管线。
//!
//! 这个文件是自己的测试程序，叠的内容只影响它。

use idle_engine::data::{self, content};
use idle_engine::mech::unit;

fn setup() {
    let _ = data::overlay(include_str!("overlay/characters.json"));
}

#[test]
fn every_character_has_a_character_block_and_a_gear_slot() {
    setup();
    let c = content();
    assert!(!c.npcs.is_empty());
    for id in c.characters().map(|x| &x.id) {
        let d = c.def(id).unwrap();
        assert!(d.character.is_some(), "{id}: no character block");
        assert_eq!(d.gear_slots(), 1, "{id}: gear slots");
    }
}

#[test]
fn fixed_traits_count_without_a_persona() {
    setup();
    let plain = unit::class_unit("plain_npc", "a");
    let vet = unit::class_unit("veteran_npc", "b");
    // riot_veteran: hp +18, def +4 (traits.json), through the attribute pipeline.
    assert_eq!(vet.max_hp, plain.max_hp + 18);
    assert_eq!(vet.def, plain.def + 4);
    assert_eq!(vet.atk, plain.atk);
    // decoy acts in battle: it comes along as an effect named after the trait; the stat-only
    // riot_veteran does not.
    let from: Vec<String> = vet.effects.iter().map(|(s, _)| s.id.clone()).collect();
    assert!(from.iter().any(|s| s == "decoy"), "{from:?}");
    assert!(!from.iter().any(|s| s == "riot_veteran"), "{from:?}");
    assert!(plain.effects.is_empty());
}

#[test]
fn fixed_attributes_count_without_a_persona() {
    setup();
    let plain = unit::class_unit("plain_npc", "a");
    let strong = unit::class_unit("strong_npc", "c");
    // A strength written in the definition feeds attack (`atk_stat: str`) like a rolled one.
    assert!(strong.atk > plain.atk, "{} vs {}", strong.atk, plain.atk);
    assert_eq!(strong.max_hp, plain.max_hp);
}

#[test]
fn friend_or_foe_goes_by_faction_only() {
    use idle_engine::mech::sides::{faction, stance};
    use idle_engine::rules::sides::Stance;
    setup();
    let c = content();
    // Squad members and defenders are on the player's side.
    // (The overlay's own `*_npc` classes have none.)
    for id in c
        .classes
        .keys()
        .chain(c.defenders.keys())
        .chain(c.npcs.keys())
        .filter(|id| !id.ends_with("_npc"))
    {
        assert_eq!(faction(id).map(|t| t.id()), Some("player"), "{id}");
    }
    assert_eq!(stance("vanguard", "militia"), Stance::Friendly);
    // An enemy written with no faction is hostile to everyone, its own kind too.
    assert_eq!(stance("vanguard", "grey_hound"), Stance::Hostile);
    assert_eq!(stance("grey_hound", "grey_hound"), Stance::Hostile);
}

#[test]
fn joining_goes_by_the_written_condition_else_the_role() {
    use idle_engine::mech::sides::{join, joins};
    use idle_engine::rules::sides::{Join, Seen};
    setup();
    let c = content();
    // Unwritten: squad members follow their squad, enemies and defenders go for anyone hostile.
    for id in c.classes.keys().filter(|id| !id.ends_with("_npc")) {
        assert_eq!(join(id), Join::InParty, "{id}");
    }
    for id in c.enemies.keys().chain(c.defenders.keys()) {
        assert_eq!(join(id), Join::HostileNear, "{id}");
    }
    // NPCs only fight back.
    for id in c.npcs.keys() {
        assert_eq!(join(id), Join::Attacked, "{id}");
    }
    // Written on the character: it wins over the role.
    assert_eq!(join("plain_npc"), Join::Attacked);
    let near = Seen {
        hostile_near: true,
        ..Seen::default()
    };
    assert!(joins("grey_hound", &near));
    assert!(!joins("vanguard", &near));
    assert!(!joins("plain_npc", &near));
    assert!(joins(
        "plain_npc",
        &Seen {
            attacked: true,
            ..near
        }
    ));
}

#[test]
fn a_rescued_npc_comes_home_as_its_class() {
    setup();
    let c = content();
    // Every rescue names someone who can come home as a squad member.
    for m in &c.missions {
        for who in &m.rescue {
            let class = c.recruit_class(who).unwrap_or_else(|| panic!("{who}"));
            assert!(c.classes.contains_key(class), "{who} -> {class}");
        }
    }
    for x in c.npcs.values() {
        assert!(c
            .def(&x.id)
            .unwrap()
            .has_tag(idle_engine::data::defs::cat::NPC));
        assert!(!c
            .def(&x.id)
            .unwrap()
            .has_tag(idle_engine::data::defs::cat::OPERATIVE));
    }
    assert_eq!(c.recruit_class("hostage_medic"), Some("medic"));
    assert_eq!(c.recruit_class("medic"), Some("medic"));
    assert_eq!(c.recruit_class("grey_hound"), None);
}

#[test]
fn every_character_has_one_sheet() {
    use idle_engine::client::view::char_sheet;
    use idle_engine::rules::sides::Join;
    setup();
    let c = content();
    for x in c.characters() {
        let s = char_sheet(&x.id).unwrap_or_else(|| panic!("{}", x.id));
        assert_eq!(s.stats.len(), 9, "{}", x.id);
        assert!(s.hp > 0 || x.backing.is_some(), "{}", x.id);
    }
    let hound = char_sheet("grey_hound").unwrap();
    assert_eq!((hound.kind, hound.join), ("enemy", Join::HostileNear));
    assert!(hound.faction.is_none());
    let hostage = char_sheet("hostage_medic").unwrap();
    assert_eq!((hostage.kind, hostage.join), ("npc", Join::Attacked));
    assert_eq!(hostage.recruit_as.map(|r| r.id), Some("medic".to_string()));
    assert_eq!(char_sheet("veteran_npc").unwrap().traits.len(), 2);
    let strong = char_sheet("strong_npc").unwrap();
    assert!(strong.stats.contains(&90));
    assert!(char_sheet("clinic").is_none());
}
