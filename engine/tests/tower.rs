//! 建筑随队（docs/design-v2-tag-flow-impl.md 第 4 节，5c）：一座能出战、有装备槽的建筑装上
//! 向上一层给“可行进”的装备，就能摆进小队。引擎里没有为它们写的代码，这里只按接口块找：
//! 有可出战块、可放置、声明了装备槽的定义（塔）；可装配、向上一层给 `cat::MOBILE` 的定义（拖架）。

use idle_engine::client::api::Engine;
use idle_engine::client::{refs, textui};
use idle_engine::data::content;
use idle_engine::data::defs::{cat, Gift, Reach, Toward};
use idle_engine::data::refs::RefKind;
use idle_engine::data::Row;
use idle_engine::kernel::entity::EntityId;
use idle_engine::kernel::geom::Cell;
use idle_engine::l10n;
use idle_engine::mech::battle::report::Deploy;
use idle_engine::mech::intent::Command;
use idle_engine::mech::query::Built;
use idle_engine::mech::state::Terrain;
use idle_engine::mech::{economy, field, unit};

const T0: i64 = 1_760_000_000;

/// The building that can fight and declares a gear slot.
fn tower() -> String {
    let all: Vec<String> = content()
        .defs
        .values()
        .filter(|d| d.fighter.is_some() && d.placeable.is_some() && d.gear_slots() > 0)
        .map(|d| d.id.clone())
        .collect();
    assert!(!all.is_empty(), "a building that can fight has a gear slot");
    all[0].clone()
}

/// The thing that, fitted, gives its host “marches”.
fn carriage() -> String {
    content()
        .defs
        .values()
        .find(|d| {
            d.fitting.is_some()
                && d.gives.iter().any(|g| {
                    matches!(&g.give, Gift::Cat(c) if c == cat::MOBILE)
                        && g.to == Toward::Up(Reach::Steps(1))
                })
        })
        .map(|d| d.id.clone())
        .expect("something gives marching one level up")
}

struct Game {
    e: Engine,
    tile: Cell,
    tower: u32,
    squad: u32,
}

/// A game with the tower standing staffed on a city tile of ours, a carriage in the stash.
fn game() -> Game {
    let mut e = Engine::new(4, T0, "test");
    e.state.cycle.unlocks = None;
    let cy = &mut e.state.cycle;
    let hq = idle_engine::data::board::hq();
    let tile = idle_engine::data::board::neighbors(hq)
        .find(|t| cy.tile(*t).terrain == Terrain::City && cy.district_of(*t).is_some())
        .expect("a city tile next to headquarters");
    cy.annex(tile);
    cy.tile_mut(tile).warden = 100;
    cy.build(tile, &tower());
    let d = cy.district_of(tile).unwrap();
    cy.district_mut(d).population = 40;
    cy.stash(&carriage());
    let tower = cy.building_entity(tile).unwrap().id.0;
    let squad = cy.squad_at(0).id;
    Game {
        e,
        tile,
        tower,
        squad,
    }
}

impl Game {
    /// The slot of the squad's first member (the tower takes it; that one goes to the bench).
    fn first_slot(&self) -> u16 {
        self.e.state.cycle.spots(self.squad)[0].slot
    }

    fn fit(&mut self) {
        self.e
            .command(&Command::Equip {
                op: self.tower,
                item: Some(carriage()),
            })
            .unwrap();
    }

    fn march(&mut self) -> Result<(), String> {
        let slot = self.first_slot();
        self.e.command(&Command::Arrange {
            squad: self.squad,
            op: self.tower,
            slot,
        })
    }

    fn withdraw(&mut self) {
        let members: Vec<u32> = self
            .e
            .state
            .cycle
            .members(self.squad)
            .filter(|m| *m != self.tower)
            .collect();
        self.e
            .command(&Command::SetSquad {
                squad: self.squad,
                members,
            })
            .unwrap();
    }

    /// Whether the tower stands with the defenders of its own tile.
    fn defends(&self) -> Option<idle_engine::mech::battle::report::UnitSpec> {
        let calc = economy::calc(&self.e.state);
        let (line, _) = field::defenders(&self.e.state, &calc, self.tile, None);
        line.units().iter().find(|u| u.def_id == tower()).cloned()
    }
}

#[test]
fn text_board_mentions_the_tower_in_the_squad() {
    let mut g = game();
    g.fit();
    g.march().unwrap();
    let board = l10n::with_refs(|| textui::board(&mut g.e, T0 - 1, &textui::Options::default()));
    let term = RefKind::Facility.term(&tower());
    assert!(board
        .lines()
        .any(|line| line.contains(&format!("#{}", g.tower))
            && refs::segs(&g.e.state, line, &mut Vec::new())
                .iter()
                .any(|seg| seg.r.as_ref().is_some_and(|r| r.term == term))));
}

#[test]
fn it_marches_only_on_a_carriage() {
    let mut g = game();
    assert!(
        g.defends().is_some(),
        "at home it stands with the defenders"
    );
    assert!(g.march().is_err(), "a building does not march by itself");
    g.fit();
    g.march().unwrap();
    let cy = &g.e.state.cycle;
    assert!(cy.members(g.squad).any(|m| m == g.tower));
    let e = cy.fighter(g.tower).unwrap();
    let u = unit::fielded(cy, e);
    assert_eq!(u.deploy, Deploy::Field, "in a lineup it takes the field");
    assert_eq!(u.row, Row::Front, "where the lineup puts it");
}

#[test]
fn in_the_squad_its_tile_is_without_it_and_kept_for_it() {
    let mut g = game();
    g.fit();
    // What it gives the tiles around (范围光环) is there while it stands, gone while it marches.
    let from_it = |g: &Game| {
        g.e.state
            .cycle
            .given_marks(g.tile)
            .iter()
            .filter(|(_, t)| *t == g.tile)
            .count()
    };
    let around = from_it(&g);
    g.march().unwrap();
    assert_eq!(from_it(&g), 0, "it gave {around} here before it marched");
    let cy = &g.e.state.cycle;
    assert_eq!(cy.building(g.tile), Built::Empty);
    assert!(cy.building_tags(g.tile).is_empty());
    assert_eq!(cy.held(g.tile), Some(EntityId(g.tower)));
    let calc = economy::calc(&g.e.state);
    assert!(calc.facilities.iter().all(|f| f.tile != g.tile));
    assert!(g.defends().is_none(), "it defends nothing from the squad");
    // Nothing else goes on the kept place.
    for cmd in [
        Command::Build {
            tile: g.tile,
            facility: None,
        },
        Command::PinBuilding {
            tile: g.tile,
            on: true,
        },
        Command::StoreBuilding { tile: g.tile },
        Command::PlaceBuilding {
            tile: g.tile,
            facility: tower(),
        },
        Command::MoveBuilding {
            from: g.tile,
            to: idle_engine::data::board::hq(),
        },
        Command::MoveBuilding {
            from: idle_engine::data::board::hq(),
            to: g.tile,
        },
    ] {
        assert!(g.e.command(&cmd).is_err(), "{cmd:?}");
    }
    // 自动摆放 leaves it alone too.
    let d = g.e.state.cycle.district_of(g.tile).unwrap();
    let _ = g.e.command(&Command::AutoLayout { district: d });
    assert_eq!(g.e.state.cycle.building(g.tile), Built::Empty);
    assert_eq!(g.e.state.cycle.held(g.tile), Some(EntityId(g.tower)));
}

#[test]
fn the_carriage_stays_on_while_it_is_in_the_squad() {
    let mut g = game();
    g.fit();
    g.march().unwrap();
    let err =
        g.e.command(&Command::Equip {
            op: g.tower,
            item: None,
        })
        .unwrap_err();
    assert!(!err.is_empty());
    let cy = &g.e.state.cycle;
    let e = cy.fighter(g.tower).unwrap();
    assert_eq!(cy.equipment(e), Some(carriage().as_str()));
    assert!(cy.members(g.squad).any(|m| m == g.tower));
    // Withdrawn, it can take it off.
    g.withdraw();
    g.e.command(&Command::Equip {
        op: g.tower,
        item: None,
    })
    .unwrap();
}

#[test]
fn withdrawn_it_goes_home_with_its_wounds() {
    let mut g = game();
    g.fit();
    g.march().unwrap();
    // What a trip left it with.
    {
        let e = g.e.state.cycle.fighter_mut(g.tower).unwrap();
        e.state.fighter.as_mut().unwrap().damage = 1;
    }
    g.withdraw();
    let cy = &g.e.state.cycle;
    assert_eq!(cy.building(g.tile), Built::Facility(&tower()));
    assert_eq!(cy.held(g.tile), None);
    assert_eq!(cy.building_entity(g.tile).unwrap().id.0, g.tower);
    let u = g.defends().expect("back home it defends again");
    assert_eq!(u.damage, 1, "with the wounds it came back with");
}

#[test]
fn a_tile_given_up_meanwhile_keeps_nothing_and_it_goes_to_the_depot() {
    let mut g = game();
    g.fit();
    g.march().unwrap();
    g.e.state.cycle.cede(g.tile);
    assert_eq!(g.e.state.cycle.held(g.tile), None);
    g.withdraw();
    let cy = &g.e.state.cycle;
    assert!(cy.depot().any(|(e, _)| e.0 == g.tower));
}

/// 条件读数（#127）：`marching` 数小队里站着的不是人的东西，`holds` 认装在身上的东西，
/// `stacks` 加 `of: roster` 在地图上读留到下一仗的层数。读的都是接口和容器，不认塔。
#[test]
fn conditions_read_marching_holds_and_lingering_stacks() {
    use idle_engine::data::unlocks::Condition;
    use idle_engine::mech::measure;
    let cond = |j: &str| serde_json::from_str::<Condition>(j).unwrap();
    let marching = cond(r#"{"read":"marching","at_least":1}"#);
    let holds = cond(&format!(
        r#"{{"read":"holds","id":"{}","at_least":1}}"#,
        carriage()
    ));
    let mut g = game();
    assert!(!measure::holds(&g.e.state, &marching));
    assert!(
        !measure::holds(&g.e.state, &holds),
        "in the stash is not held"
    );
    g.fit();
    assert!(measure::holds(&g.e.state, &holds));
    g.march().unwrap();
    assert!(measure::holds(&g.e.state, &marching));
    g.withdraw();
    assert!(!measure::holds(&g.e.state, &marching));

    let tag = idle_engine::data::Tag::named("erosion").unwrap();
    let stacks = cond(r#"{"read":"stacks","of":"roster","tag":"erosion","at_least":2}"#);
    assert!(!measure::holds(&g.e.state, &stacks));
    let id = g.e.state.cycle.roster_ids()[0];
    let f = g.e.state.cycle.fighter_mut(id).unwrap();
    f.state.fighter.as_mut().unwrap().tags.push((tag, 2));
    assert!(measure::holds(&g.e.state, &stacks));
}
